//! Thread render pratinjau, cache frame, dan keluaran audio.
use bm_core::Project;
use bm_media::MediaStore;
use bm_render::{ContentCache, Renderer};
use eframe::egui;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::*};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct FrameKey {
    pub rev: u64,
    pub comp: u64,
    pub frame: i64,
    /// Skala x1000.
    pub res: u32,
}
#[derive(Clone)]
pub struct Req {
    pub proj: Arc<Project>,
    pub key: FrameKey,
    /// Rentang frame yang disiapkan di muka (RAM preview).
    pub ahead: Option<(i64, i64)>,
}
#[derive(Default)]
struct Frames {
    m: HashMap<FrameKey, (Arc<egui::ColorImage>, u64)>,
    bytes: usize,
    tick: u64,
}
pub struct Engine {
    req: Mutex<Option<Req>>,
    cv: Condvar,
    frames: Mutex<Frames>,
    pub media: MediaStore,
    pub content: ContentCache,
    pub limit: AtomicUsize,
    pub error: Mutex<Option<String>>,
    pub ms: AtomicU64,
    pub busy: AtomicBool,
}
impl Engine {
    pub fn start(ctx: egui::Context, limit: usize) -> Arc<Engine> {
        let e = Arc::new(Engine { req: Mutex::new(None), cv: Condvar::new(), frames: Mutex::default(), media: MediaStore::default(), content: ContentCache::default(), limit: AtomicUsize::new(limit), error: Mutex::new(None), ms: AtomicU64::new(0), busy: AtomicBool::new(false) });
        let w = e.clone();
        std::thread::Builder::new().name("render".into()).stack_size(32 << 20).spawn(move || w.work(ctx)).expect("thread render");
        e
    }
    pub fn request(&self, r: Req) {
        let mut g = self.req.lock().unwrap();
        if g.as_ref().is_some_and(|o| o.key == r.key && o.ahead == r.ahead) {
            return;
        }
        *g = Some(r);
        self.cv.notify_one();
    }
    pub fn get(&self, k: &FrameKey) -> Option<Arc<egui::ColorImage>> {
        let mut f = self.frames.lock().unwrap();
        f.tick += 1;
        let t = f.tick;
        f.m.get_mut(k).map(|e| {
            e.1 = t;
            e.0.clone()
        })
    }
    /// Frame yang sudah siap untuk komposisi dan revisi ini.
    pub fn cached(&self, k: FrameKey) -> Vec<i64> {
        let mut v: Vec<i64> = self.frames.lock().unwrap().m.keys().filter(|x| x.rev == k.rev && x.comp == k.comp && x.res == k.res).map(|x| x.frame).collect();
        v.sort_unstable();
        v
    }
    pub fn clear(&self) {
        *self.frames.lock().unwrap() = Frames::default();
        self.content.clear();
        self.media.clear();
    }
    pub fn bytes(&self) -> usize {
        self.frames.lock().unwrap().bytes
    }
    fn next(&self, r: &Req) -> Option<FrameKey> {
        let f = self.frames.lock().unwrap();
        if !f.m.contains_key(&r.key) {
            return Some(r.key);
        }
        let (a, z) = r.ahead?;
        let sz = f.m.get(&r.key).map_or(0, |i| i.0.pixels.len() * 4);
        // Berhenti sebelum cache penuh supaya frame awal tidak terbuang.
        if f.bytes + 2 * sz > self.limit.load(Relaxed) {
            return None;
        }
        let c = r.key.frame.clamp(a, z);
        (c..=z).chain(a..c).map(|frame| FrameKey { frame, ..r.key }).find(|k| !f.m.contains_key(k))
    }
    fn put(&self, k: FrameKey, i: egui::ColorImage) {
        let mut f = self.frames.lock().unwrap();
        f.tick += 1;
        let t = f.tick;
        f.bytes += i.pixels.len() * 4;
        f.m.insert(k, (Arc::new(i), t));
        let lim = self.limit.load(Relaxed);
        while f.bytes > lim && f.m.len() > 1 {
            let Some(o) = f.m.iter().min_by_key(|e| (e.0.rev == k.rev, e.1 .1)).map(|e| *e.0) else { break };
            if let Some(x) = f.m.remove(&o) {
                f.bytes -= x.0.pixels.len() * 4;
            }
        }
    }
    fn work(&self, ctx: egui::Context) {
        loop {
            let (r, k) = {
                let mut g = self.req.lock().unwrap();
                loop {
                    if let Some(r) = g.clone() {
                        if let Some(k) = self.next(&r) {
                            break (r, k);
                        }
                    }
                    self.busy.store(false, Relaxed);
                    g = self.cv.wait(g).unwrap();
                }
            };
            self.busy.store(true, Relaxed);
            let t0 = std::time::Instant::now();
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let rn = Renderer::new(&r.proj, &self.media, &self.content);
                let fps = r.proj.comp(k.comp).map_or(25., |c| c.fps);
                let b = rn.frame(k.comp, k.frame as f64 / fps, k.res as f32 / 1000., false);
                let d: Vec<egui::Color32> = b.px.iter().map(|p| {
                    let f = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u8;
                    egui::Color32::from_rgba_premultiplied(f(p[0]), f(p[1]), f(p[2]), f(p[3]))
                }).collect();
                egui::ColorImage { size: [b.w, b.h], pixels: d }
            }));
            self.ms.store(t0.elapsed().as_millis() as u64, Relaxed);
            let img = res.unwrap_or_else(|_| {
                *self.error.lock().unwrap() = Some(format!("Frame {} gagal dirender. Proyek tetap aman.", k.frame));
                egui::ColorImage::new([1, 1], egui::Color32::TRANSPARENT)
            });
            self.put(k, img);
            ctx.request_repaint();
        }
    }
}

#[derive(Default)]
pub struct AudioShared {
    pub data: Mutex<Arc<Vec<[f32; 2]>>>,
    /// Posisi sampel berikutnya.
    pub pos: AtomicUsize,
    pub play: AtomicBool,
    pub mute: AtomicBool,
}
pub struct AudioOut {
    pub sh: Arc<AudioShared>,
    pub rate: u32,
    #[cfg(feature = "audio")]
    _stream: Option<cpal::Stream>,
}
impl AudioOut {
    #[cfg(feature = "audio")]
    pub fn new() -> Self {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let sh = Arc::new(AudioShared::default());
        let none = |sh| AudioOut { sh, rate: 48_000, _stream: None };
        let Some(dev) = cpal::default_host().default_output_device() else { return none(sh) };
        let Ok(cfg) = dev.default_output_config() else { return none(sh) };
        let (rate, ch) = (cfg.sample_rate().0, cfg.channels().max(1) as usize);
        let s = sh.clone();
        let fill = move |mut out: Box<dyn FnMut(usize, usize, f32) + '_>, n: usize| {
            if !s.play.load(Relaxed) {
                return;
            }
            let d = s.data.lock().map(|d| d.clone()).unwrap_or_default();
            let p = s.pos.fetch_add(n, Relaxed);
            let m = !s.mute.load(Relaxed);
            for i in 0..n {
                let v = d.get(p + i).copied().unwrap_or([0.; 2]);
                for c in 0..ch {
                    out(i, c, if m && c < 2 { v[c].clamp(-1., 1.) } else { 0. });
                }
            }
        };
        let err = |_| {};
        let sc: cpal::StreamConfig = cfg.clone().into();
        let st = match cfg.sample_format() {
            cpal::SampleFormat::F32 => dev.build_output_stream(&sc, move |o: &mut [f32], _| { o.fill(0.); let n = o.len() / ch; fill(Box::new(|i, c, v| o[i * ch + c] = v), n) }, err, None),
            cpal::SampleFormat::I16 => dev.build_output_stream(&sc, move |o: &mut [i16], _| { o.fill(0); let n = o.len() / ch; fill(Box::new(|i, c, v| o[i * ch + c] = (v * 32767.) as i16), n) }, err, None),
            cpal::SampleFormat::I32 => dev.build_output_stream(&sc, move |o: &mut [i32], _| { o.fill(0); let n = o.len() / ch; fill(Box::new(|i, c, v| o[i * ch + c] = (v as f64 * 2_147_483_647.) as i32), n) }, err, None),
            _ => return none(sh),
        };
        let st = st.ok().filter(|s| s.play().is_ok());
        AudioOut { sh, rate, _stream: st }
    }
    #[cfg(not(feature = "audio"))]
    pub fn new() -> Self {
        AudioOut { sh: Arc::default(), rate: 48_000 }
    }
}
