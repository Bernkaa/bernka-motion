//! Thread render pratinjau, cache frame, dan keluaran audio.
use bm_core::Project;
use bm_media::{disk::DiskCache, MediaStore};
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
    /// Sedang diputar: frame di depan disiapkan selama pemutaran.
    pub ahead: Option<Ahead>,
    /// Gambar untuk petak viewer lain.
    pub side: Vec<(Arc<Project>, FrameKey)>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Ahead {
    pub a: i64,
    pub z: i64,
    pub fps: f64,
    pub looping: bool,
    /// Semua frame ditampilkan walau lebih lambat dari waktu sebenarnya.
    pub every: bool,
    /// Hanya kelipatan ini yang ditampilkan (Skip + 1).
    pub step: i64,
    /// Disiapkan saat aplikasi diam, bukan saat memutar.
    pub idle: bool,
}
impl Ahead {
    fn len(&self) -> i64 { (self.z - self.a + 1).max(1) }
    /// Berapa langkah lagi `f` diputar bila sekarang di `cur`.
    fn dist(&self, cur: i64, f: i64) -> i64 { (f - cur).rem_euclid(self.len()) }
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
    pub disk: DiskCache,
    /// Frame yang sudah ada di disk untuk komposisi terakhir.
    ondisk: Mutex<(Option<FrameKey>, Vec<i64>)>,
    pub content: ContentCache,
    pub limit: AtomicUsize,
    pub error: Mutex<Option<String>>,
    pub ms: AtomicU64,
    /// Nilai tengah waktu per frame (mikrodetik) saat memutar. Lompatan posisi video yang sesekali lambat tidak ikut menentukan.
    avg: AtomicU64,
    times: Mutex<std::collections::VecDeque<u64>>,
    pub busy: AtomicBool,
}
impl Engine {
    pub fn start(ctx: egui::Context, limit: usize, disk: u64) -> Arc<Engine> {
        let _ = bm_media::mogrt::DIR.set(crate::config_dir().join("Template Media"));
        bm_media::enable_sampling();
        let e = Arc::new(Engine { req: Mutex::new(None), cv: Condvar::new(), frames: Mutex::default(), media: MediaStore::default(), disk: DiskCache::open(&crate::state::cache_dir(), disk), ondisk: Mutex::default(), content: ContentCache::default(), limit: AtomicUsize::new(limit), error: Mutex::new(None), ms: AtomicU64::new(0), avg: AtomicU64::new(0), times: Mutex::default(), busy: AtomicBool::new(false) });
        let w = e.clone();
        std::thread::Builder::new().name("render".into()).stack_size(32 << 20).spawn(move || w.work(ctx)).expect("thread render");
        e
    }
    pub fn request(&self, r: Req) {
        let mut g = self.req.lock().unwrap();
        if g.as_ref().is_some_and(|o| o.key == r.key && o.ahead == r.ahead && o.side.iter().map(|s| s.1).eq(r.side.iter().map(|s| s.1))) {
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
    /// Frame siap yang paling dekat sebelum `k`, paling jauh `back` frame ke belakang.
    pub fn near(&self, k: &FrameKey, back: i64) -> Option<(FrameKey, Arc<egui::ColorImage>)> {
        (0..=back.min(k.frame)).find_map(|d| { let q = FrameKey { frame: k.frame - d, ..*k }; self.get(&q).map(|i| (q, i)) })
    }
    /// Frame yang sudah siap untuk komposisi dan revisi ini.
    pub fn cached(&self, k: FrameKey) -> Vec<i64> {
        let mut v: Vec<i64> = self.frames.lock().unwrap().m.keys().filter(|x| x.rev == k.rev && x.comp == k.comp && x.res == k.res).map(|x| x.frame).collect();
        v.sort_unstable();
        v
    }
    /// Frame di disk untuk komposisi dan revisi ini, terurut.
    pub fn on_disk(&self, k: FrameKey) -> Vec<i64> {
        let g = self.ondisk.lock().unwrap();
        if g.0 == Some(FrameKey { frame: 0, ..k }) { g.1.clone() } else { vec![] }
    }
    pub fn clear(&self) {
        *self.frames.lock().unwrap() = Frames::default();
        self.content.clear();
        self.media.clear();
    }
    pub fn bytes(&self) -> usize {
        self.frames.lock().unwrap().bytes
    }
    /// Semua yang muat di memori sudah siap.
    pub fn ready(&self, r: &Req) -> bool {
        self.next(r).is_none()
    }
    fn next(&self, r: &Req) -> Option<FrameKey> {
        let f = self.frames.lock().unwrap();
        if !f.m.contains_key(&r.key) {
            return Some(r.key);
        }
        if let Some(s) = r.side.iter().find(|s| !f.m.contains_key(&s.1)) { return Some(s.1) }
        let p = r.ahead?;
        let (cur, n) = (r.key.frame.clamp(p.a, p.z), p.len());
        let sz = f.m.get(&r.key).map_or(0, |i| i.0.pixels.len() * 4).max(1);
        // Yang muat di memori; frame yang sudah lewat diganti oleh yang akan datang.
        let room = (self.limit.load(Relaxed) / sz) as i64 - 2;
        let n = n.min(room.max(4).saturating_mul(p.step.max(1)));
        let n = if p.looping { n } else { n.min(p.z - cur + 1) };
        let at = |d: i64| FrameKey { frame: p.a + (cur - p.a + d) % p.len(), ..r.key };
        let on = |d: i64| p.step <= 1 || (at(d).frame - p.a) % p.step == 0;
        let has = |d: i64| !on(d) || f.m.contains_key(&at(d));
        // Render lebih lambat daripada pemutaran: lompati beberapa frame supaya gambarnya tetap mengikuti waktu.
        let cost = self.avg.load(Relaxed) as f64 / 1e6 * p.fps / p.step.max(1) as f64;
        if !p.every && cost > 0.9 {
            let gap = (cost * 1.1).ceil() as i64;
            let lead = (cost * 1.2).ceil() as i64;
            if let Some(d) = (lead..n.min(lead + gap * 40)).find(|d| (0..gap).all(|b| *d - b < 0 || !has(d - b)) && !(1..gap).any(|b| has(d + b))) { return Some(at(d)) }
        }
        (1..n).find(|d| !has(*d)).map(at)
    }
    fn put(&self, k: FrameKey, i: egui::ColorImage, play: Option<(Ahead, i64)>) {
        let mut f = self.frames.lock().unwrap();
        f.tick += 1;
        let t = f.tick;
        f.bytes += i.pixels.len() * 4;
        f.m.insert(k, (Arc::new(i), t));
        let lim = self.limit.load(Relaxed);
        while f.bytes > lim && f.m.len() > 1 {
            // Saat memutar, yang dibuang adalah frame yang paling lama lagi diputar.
            let far = |q: &FrameKey| play.map_or(0, |(p, cur)| if (q.comp, q.res) == (k.comp, k.res) { -p.dist(cur, q.frame) } else { i64::MIN });
            let Some(o) = f.m.iter().min_by_key(|e| (e.0.rev == k.rev, far(e.0), e.1 .1)).map(|e| *e.0) else { break };
            if let Some(x) = f.m.remove(&o) {
                f.bytes -= x.0.pixels.len() * 4;
            }
        }
    }
    fn pace(&self, d: std::time::Duration) {
        let mut q = self.times.lock().unwrap();
        q.push_back(d.as_micros() as u64);
        if q.len() > 9 { q.pop_front(); }
        let mut v: Vec<u64> = q.iter().copied().collect();
        v.sort_unstable();
        self.avg.store(if v.len() < 3 { v[0].min(20_000) } else { v[v.len() / 2] }, Relaxed);
    }
    fn work(&self, ctx: egui::Context) {
        std::thread::scope(|sc| {
            // Kompresi dan penulisan disk tidak boleh menahan render; antrean penuh berarti frame dilewati.
            let (tx, rx) = std::sync::mpsc::sync_channel::<(u128, FrameKey, usize, usize, Vec<u8>)>(8);
            let me = &self;
            sc.spawn(move || {
                for (k, f, w, h, d) in rx {
                    me.disk.put(k, w, h, &d);
                    let mut g = me.ondisk.lock().unwrap();
                    if g.0 == Some(FrameKey { frame: 0, ..f }) {
                        if let Err(i) = g.1.binary_search(&f.frame) {
                            g.1.insert(i, f.frame);
                        }
                    }
                }
            });
            self.render_loop(ctx, tx)
        })
    }
    #[allow(clippy::type_complexity)]
    fn render_loop(&self, ctx: egui::Context, tx: std::sync::mpsc::SyncSender<(u128, FrameKey, usize, usize, Vec<u8>)>) {
        let mut ckey: Option<(FrameKey, u128)> = None;
        // Pembuangan memakai posisi putar terbaru, bukan saat render dimulai.
        let play = |r: &Req| { let g = self.req.lock().unwrap(); let q = g.as_ref().filter(|q| q.key.comp == r.key.comp).unwrap_or(r); q.ahead.map(|a| (a, q.key.frame)) };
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
            let base = FrameKey { frame: 0, ..k };
            let proj = if k.rev == r.key.rev { &r.proj } else { r.side.iter().find(|s| s.1 == k).map_or(&r.proj, |s| &s.0) };
            // Tampilan 3D lain tidak disimpan ke disk.
            let disk = self.disk.on() && proj.comp(k.comp).is_none_or(|c| c.eye.is_none());
            if disk && ckey.is_none_or(|c| c.0 != base) {
                let h = self.disk.comp_key(proj, k.comp);
                let n = proj.comp(k.comp).map_or(0, |c| c.frames());
                *self.ondisk.lock().unwrap() = (Some(base), (0..n).filter(|f| self.disk.has(DiskCache::frame_key(h, *f, k.res))).collect());
                ckey = Some((base, h));
            }
            let dk = ckey.filter(|c| disk && c.0 == base).map(|c| DiskCache::frame_key(c.1, k.frame, k.res));
            if let Some((w, h, d)) = dk.and_then(|d| self.disk.get(d)) {
                self.ms.store(t0.elapsed().as_millis() as u64, Relaxed);
                self.put(k, egui::ColorImage { size: [w, h], pixels: premul_pixels(&d) }, play(&r));
                self.pace(t0.elapsed());
                ctx.request_repaint();
                continue;
            }
            let faults = bm_render::fx::FAULTS.load(Relaxed);
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut rn = Renderer::new(proj, &self.media, &self.content).with_gpu();
                rn.guides = true;
                let fps = proj.comp(k.comp).map_or(25., |c| c.fps);
                let (w, h, d) = rn.frame_rgba8(k.comp, k.frame as f64 / fps, k.res as f32 / 1000., false, true);
                let img = egui::ColorImage { size: [w, h], pixels: premul_pixels(&d) };
                // Frame yang cepat dirender tidak perlu disimpan.
                if let Some(dk) = dk.filter(|_| t0.elapsed().as_millis() > 25 && faults == bm_render::fx::FAULTS.load(Relaxed) && self.media.errors.lock().unwrap().is_empty()) {
                    let _ = tx.try_send((dk, k, w, h, d));
                }
                img
            }));
            self.ms.store(t0.elapsed().as_millis() as u64, Relaxed);
            let img = res.unwrap_or_else(|_| {
                *self.error.lock().unwrap() = Some(format!("Frame {} gagal dirender. Proyek tetap aman.", k.frame));
                egui::ColorImage::new([1, 1], egui::Color32::TRANSPARENT)
            });
            self.put(k, img, play(&r));
            self.pace(t0.elapsed());
            if r.ahead.is_some_and(|a| a.idle) && k != r.key { ctx.request_repaint_after(std::time::Duration::from_millis(120)) } else { ctx.request_repaint() }
        }
    }
}

fn premul_pixels(d: &[u8]) -> Vec<egui::Color32> {
    d.chunks_exact(4).map(|p| egui::Color32::from_rgba_premultiplied(p[0], p[1], p[2], p[3])).collect()
}

/// Suara komposisi dalam potongan, supaya bagian yang sudah siap langsung terdengar.
pub type Mix = Arc<Vec<Arc<Vec<[f32; 2]>>>>;
const CHUNK: usize = 1 << 17;
impl AudioShared {
    /// Campur suara komposisi `id` di latar, mulai dari detik `from`. Campuran lama tetap terdengar sampai diganti.
    pub fn mix(self: &Arc<Self>, p: Arc<Project>, e: Arc<Engine>, id: u64, dur: f64, rate: u32, from: f64, fresh: bool) {
        let me = self.job.fetch_add(1, SeqCst) + 1;
        let n = ((dur * rate as f64) as usize).div_ceil(CHUNK).max(1);
        {
            let mut d = self.data.lock().unwrap();
            if fresh || d.len() != n { *d = Arc::new(vec![Arc::default(); n]) }
        }
        let sh = self.clone();
        let _ = std::thread::Builder::new().name("suara".into()).stack_size(16 << 20).spawn(move || {
            let r = Renderer::new(&p, &e.media, &e.content);
            let first = ((from * rate as f64) as usize / CHUNK).min(n - 1);
            for k in 0..n {
                let i = (first + k) % n;
                if sh.job.load(SeqCst) != me { return }
                let v = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| r.audio(id, (i * CHUNK) as f64 / rate as f64, CHUNK, rate))).unwrap_or_default();
                let mut d = sh.data.lock().unwrap();
                if sh.job.load(SeqCst) != me { return }
                if let Some(s) = Arc::make_mut(&mut d).get_mut(i) { *s = Arc::new(v) }
            }
        });
    }
    pub fn silence(&self) {
        self.job.fetch_add(1, SeqCst);
        self.play.store(false, Relaxed);
        *self.data.lock().unwrap() = Default::default();
    }
}
#[derive(Default)]
pub struct AudioShared {
    pub data: Mutex<Mix>,
    /// Campuran yang sedang berlaku; pekerjaan lama berhenti sendiri bila angkanya berubah.
    pub job: AtomicU64,
    /// Puncak kiri dan kanan yang terakhir berbunyi, dalam seperseribu.
    pub peak: [AtomicU64; 2],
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
    /// Nama perangkat keluaran yang terpasang.
    #[cfg(feature = "audio")]
    pub fn devices() -> Vec<String> {
        use cpal::traits::{DeviceTrait, HostTrait};
        cpal::default_host().output_devices().map(|d| d.filter_map(|d| d.name().ok()).collect()).unwrap_or_default()
    }
    #[cfg(not(feature = "audio"))]
    pub fn devices() -> Vec<String> { vec![] }
    #[cfg(feature = "audio")]
    pub fn new(name: &str) -> Self {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let sh = Arc::new(AudioShared::default());
        let none = |sh| AudioOut { sh, rate: 48_000, _stream: None };
        let host = cpal::default_host();
        let own = (!name.is_empty()).then(|| host.output_devices().ok()?.find(|d| d.name().is_ok_and(|n| n == name))).flatten();
        let Some(dev) = own.or_else(|| host.default_output_device()) else { return none(sh) };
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
            let mut top = [0f32; 2];
            for i in 0..n {
                let v = d.get((p + i) / CHUNK).and_then(|d| d.get((p + i) % CHUNK)).copied().unwrap_or([0.; 2]);
                for c in 0..2 { top[c] = top[c].max(v[c].abs()) }
                for c in 0..ch {
                    out(i, c, if m && c < 2 { v[c].clamp(-1., 1.) } else { 0. });
                }
            }
            for c in 0..2 { s.peak[c].store((top[c] * 1000.) as u64, Relaxed) }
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
    pub fn new(_: &str) -> Self {
        AudioOut { sh: Arc::default(), rate: 48_000 }
    }
}
