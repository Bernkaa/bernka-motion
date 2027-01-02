//! Media: impor berkas, decode gambar/video/audio, dan ekspor.
//! Video dan audio terkompresi ditangani proses FFmpeg terpisah; gambar, WAV, GIF, dan PNG ditangani langsung.
pub mod backup;
pub mod disk;
pub mod export;
pub mod ffmpeg;
pub mod gltf;
pub mod obj;
pub mod mogrt;
pub mod pdf;
mod psdfx;
pub mod psd;
pub mod aep;
pub mod svg;
pub mod template;

use bm_core::{Footage, FootageKind};
use bm_render::{Audio, Buf, Media};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const IMAGE_EXT: &[&str] = &["png", "jpg", "jpeg", "webp", "bmp", "tif", "tiff", "tga", "hdr", "exr"];
pub const VIDEO_EXT: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v", "mpg", "mpeg", "ts", "wmv", "flv", "gif"];
pub const AUDIO_EXT: &[&str] = &["wav", "mp3", "aac", "m4a", "flac", "ogg", "opus", "wma", "aif", "aiff"];

/// Berkas yang menjadi komposisi berisi banyak layer.
pub const MODEL_EXT: &[&str] = &["glb", "gltf", "obj", "stl"];
/// Model 3D: masuk sebagai footage, bukan komposisi.
pub fn is_model(p: &Path) -> bool {
    MODEL_EXT.contains(&ext(p).as_str())
}
pub fn model(p: &Path) -> Result<bm_render::mesh::Model, String> {
    if matches!(ext(p).as_str(), "obj" | "stl") { obj::load(p) } else { gltf::load(p) }
}
pub const SCENE_EXT: &[&str] = &["svg", "svgz", "ai", "pdf", "psd", "psb", "aep", "aepx", "mogrt"];
pub fn is_scene(p: &Path) -> bool {
    SCENE_EXT.contains(&ext(p).as_str())
}
/// Impor berkas berlapis sebagai komposisi.
pub fn scene(p: &Path) -> Result<svg::Scene, String> {
    if ext(p) == "mogrt" { mogrt::import(p) } else if ext(p).starts_with("aep") { aep::import(p) } else if ext(p).starts_with("svg") { svg::import(p) } else if matches!(ext(p).as_str(), "ai" | "pdf") { pdf::import(p) } else { psd::import(p) }
}

fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}

/// Hidupkan `sampleImage` pada ekspresi. Cukup sekali di awal program.
pub fn enable_sampling() {
    use bm_render::{ContentCache, Renderer};
    static M: std::sync::LazyLock<(MediaStore, ContentCache)> = std::sync::LazyLock::new(|| (MediaStore { limit: 256 << 20, ..Default::default() }, ContentCache::default()));
    Renderer::enable_bounds();
    let _ = bm_core::expr::SAMPLER.set(Box::new(|p, c, l, q, r, post, t| Renderer::new(p, &M.0, &M.1).sample_layer(c, l, q, r, post, t)));
}
/// Baca metadata berkas menjadi footage.
pub fn probe(path: &Path) -> Result<Footage, String> {
    let e = ext(path);
    let ps = path.to_string_lossy().to_string();
    if !path.is_file() {
        return Err(format!("Berkas tidak ditemukan: {ps}"));
    }
    if IMAGE_EXT.contains(&e.as_str()) {
        let (w, h) = image::ImageReader::open(path).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string())?.into_dimensions().map_err(|e| format!("Gambar tidak bisa dibaca: {e}"))?;
        return Ok(Footage { path: ps, kind: FootageKind::Image, w, h, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() });
    }
    if is_model(path) {
        let z = model(path)?.size();
        return Ok(Footage { path: ps, kind: FootageKind::Model, w: z[0].round().max(1.) as u32, h: z[1].round().max(1.) as u32, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() });
    }
    if e == "psd" || e == "psb" {
        let p = psd::read(path)?;
        return Ok(Footage { path: ps, kind: FootageKind::Psd { layer: None }, w: p.w as u32, h: p.h as u32, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() });
    }
    if e == "wav" {
        if let Ok(r) = hound::WavReader::open(path) {
            let dur = r.duration() as f64 / r.spec().sample_rate as f64;
            return Ok(Footage { path: ps, kind: FootageKind::Audio, w: 0, h: 0, fps: 0., dur, has_audio: true, rate: 1., loops: 1, proxy: None, interp: Default::default() });
        }
    }
    if VIDEO_EXT.contains(&e.as_str()) || AUDIO_EXT.contains(&e.as_str()) {
        return ffmpeg::probe(path);
    }
    Err(format!("Format .{e} belum didukung"))
}

/// Kumpulkan urutan gambar bernomor yang memuat `path` (mis. shot_0001.png, shot_0002.png, ...).
pub fn find_sequence(path: &Path) -> Vec<String> {
    let (Some(dir), Some(stem)) = (path.parent(), path.file_stem().and_then(|s| s.to_str())) else { return vec![] };
    let digits = stem.chars().rev().take_while(char::is_ascii_digit).count();
    if digits == 0 {
        return vec![];
    }
    let (prefix, e) = (&stem[..stem.len() - digits], ext(path));
    let mut v: Vec<(u64, String)> = std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|f| {
        let p = f.path();
        let s = p.file_stem()?.to_str()?;
        let n = s.strip_prefix(prefix)?;
        (ext(&p) == e && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).then(|| Some((n.parse().ok()?, p.to_string_lossy().to_string())))?
    }).collect();
    v.sort();
    if v.len() < 2 { vec![] } else { v.into_iter().map(|x| x.1).collect() }
}
pub fn sequence(path: &Path, fps: f64) -> Result<Footage, String> {
    let files = find_sequence(path);
    if files.is_empty() {
        return Err("Tidak ada urutan gambar bernomor".into());
    }
    let mut f = probe(path)?;
    f.dur = files.len() as f64 / fps;
    f.fps = fps;
    f.path = files[0].clone();
    f.kind = FootageKind::Sequence { files };
    Ok(f)
}

/// `raw`: warna tidak dikalikan alpha, supaya alpha bisa ditafsirkan ulang.
fn load_image(p: &str, raw: bool) -> Result<Buf, String> {
    let i = image::ImageReader::open(p).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string())?.decode().map_err(|e| e.to_string())?;
    // Berkas lebih dari 8 bit dibaca utuh. EXR dan HDR berisi cahaya linear, jadi dikodekan dulu.
    let light = matches!(i.color(), image::ColorType::Rgb32F | image::ColorType::Rgba32F);
    if light || i.color().bytes_per_pixel() / i.color().channel_count() > 1 {
        let i = i.into_rgba32f();
        let mut b = Buf::new(i.width() as usize, i.height() as usize, 1.);
        // EXR menyimpan warna premultiplied.
        let pre = light && ext(Path::new(p)) == "exr";
        for (o, q) in b.px.iter_mut().zip(i.pixels()) {
            let a = if q[3].is_finite() { q[3].clamp(0., 1.) } else { 0. };
            let k = if pre && a > 0. { 1. / a } else { 1. };
            *o = [0, 1, 2, 3].map(|c| if c == 3 { a } else { let v = if q[c].is_finite() { (q[c] * k).clamp(-64., 65_504.) } else { 0. }; (if light { bm_render::view::enc(v) } else { v }) * if raw { 1. } else { a } });
        }
        return Ok(b);
    }
    let i = i.into_rgba8();
    if raw { let mut b = Buf::new(i.width() as usize, i.height() as usize, 1.); for (o, q) in b.px.iter_mut().zip(i.pixels()) { *o = q.0.map(|v| v as f32 / 255.) } return Ok(b) }
    Ok(Buf::from_rgba8(i.width() as usize, i.height() as usize, &i))
}

#[derive(Default)]
struct Cache {
    m: HashMap<(String, i64), (Arc<Buf>, u64)>,
    tick: u64,
    bytes: usize,
}
/// Penyimpanan media dengan cache frame LRU; aman dipakai beberapa thread.
pub struct MediaStore {
    cache: Mutex<Cache>,
    audio: Mutex<HashMap<String, Option<Arc<Audio>>>>,
    readers: Mutex<HashMap<String, ffmpeg::Reader>>,
    models: Mutex<HashMap<String, Option<Arc<bm_render::mesh::Model>>>>,
    /// PSD terakhir yang dibuka; layernya biasanya dibaca berurutan.
    psd: Mutex<Option<(String, Arc<psd::Psd>)>>,
    /// Kesalahan pertama per berkas, untuk ditampilkan di GUI.
    pub errors: Mutex<HashMap<String, String>>,
    proxies: Mutex<HashMap<String, Option<(u32, u32)>>>,
    /// Kanal tambahan beberapa OpenEXR terakhir.
    aux: Mutex<Vec<(String, Option<Arc<bm_render::Aux>>)>>,
    pub limit: usize,
}
impl Default for MediaStore {
    fn default() -> Self {
        MediaStore { cache: Mutex::default(), audio: Mutex::default(), readers: Mutex::default(), psd: Mutex::default(), models: Mutex::default(), errors: Mutex::default(), aux: Mutex::default(), proxies: Mutex::default(), limit: 640 << 20 }
    }
}
impl MediaStore {
    fn proxy_size(&self, p: &str) -> Option<(u32, u32)> {
        *self.proxies.lock().unwrap().entry(p.into()).or_insert_with(|| ffmpeg::probe(Path::new(p)).ok().filter(|f| f.w > 0).map(|f| (f.w, f.h)))
    }
    pub fn clear(&self) {
        self.proxies.lock().unwrap().clear();
        *self.cache.lock().unwrap() = Cache::default();
        self.audio.lock().unwrap().clear();
        self.readers.lock().unwrap().clear();
        *self.psd.lock().unwrap() = None;
        self.models.lock().unwrap().clear();
        self.aux.lock().unwrap().clear();
        self.errors.lock().unwrap().clear();
    }
    fn get(&self, k: &(String, i64)) -> Option<Arc<Buf>> {
        let mut c = self.cache.lock().unwrap();
        c.tick += 1;
        let t = c.tick;
        c.m.get_mut(k).map(|e| {
            e.1 = t;
            e.0.clone()
        })
    }
    fn put(&self, k: (String, i64), b: Arc<Buf>) {
        let mut c = self.cache.lock().unwrap();
        c.tick += 1;
        let t = c.tick;
        c.bytes += b.px.len() * 16;
        if let Some(o) = c.m.insert(k, (b, t)) {
            c.bytes -= o.0.px.len() * 16;
        }
        while c.bytes > self.limit && c.m.len() > 1 {
            let Some(k) = c.m.iter().min_by_key(|e| e.1 .1).map(|e| e.0.clone()) else { break };
            if let Some(o) = c.m.remove(&k) {
                c.bytes -= o.0.px.len() * 16;
            }
        }
    }
    fn psd_layer(&self, path: &str, layer: Option<u32>) -> Result<Buf, String> {
        let mut g = self.psd.lock().unwrap();
        if g.as_ref().is_none_or(|p| p.0 != path) {
            *g = None;
            *g = Some((path.into(), Arc::new(psd::read(Path::new(path))?)));
        }
        let Some((_, p)) = g.clone() else { return Err("PSD tidak terbaca".into()) };
        drop(g);
        match layer { Some(i) if i & psd::MASK != 0 => p.mask_image((i & !psd::MASK) as usize), Some(i) => p.pixels(i as usize), None => p.composite() }
    }
    fn fail(&self, path: &str, e: String) {
        self.errors.lock().unwrap().entry(path.into()).or_insert(e);
    }
}
/// Semua kanal OpenEXR beserta metadata teksnya.
pub fn load_aux(p: &str) -> Result<bm_render::Aux, String> {
    use exr::prelude::*;
    let i = read_all_flat_layers_from_file(p).map_err(|e| e.to_string())?;
    let win = i.attributes.display_window;
    let (w, h) = (win.size.0, win.size.1);
    if w == 0 || h == 0 || w * h > 1 << 28 { return Err("ukuran gambar tidak wajar".into()) }
    let (mut ch, mut meta) = (vec![], vec![]);
    let mut put = |a: &std::collections::HashMap<Text, attribute::AttributeValue>| for (k, v) in a { if let attribute::AttributeValue::Text(t) = v { let q = (k.to_string(), t.to_string()); if !meta.contains(&q) { meta.push(q) } } };
    put(&i.attributes.other);
    for l in &i.layer_data {
        put(&l.attributes.other);
        let pre = l.attributes.layer_name.as_ref().map(|n| n.to_string()).unwrap_or_default();
        let (dx, dy) = (l.attributes.layer_position.0 - win.position.0, l.attributes.layer_position.1 - win.position.1);
        for c in &l.channel_data.list {
            // Hanya kanal beresolusi penuh.
            if c.sampling != Vec2(1, 1) { continue }
            let n = c.name.to_string();
            let name = if pre.is_empty() || n.starts_with(&pre) { n } else { format!("{pre}.{n}") };
            let mut d = vec![0f32; w * h];
            for (k, v) in c.sample_data.values_as_f32().enumerate() {
                let (x, y) = ((k % l.size.0) as i32 + dx, (k / l.size.0) as i32 + dy);
                if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h { d[y as usize * w + x as usize] = v }
            }
            ch.push((name, d));
        }
    }
    Ok(bm_render::Aux { w, h, ch, meta })
}
/// Terapkan Interpret Footage pada satu frame.
fn read_as(b: &Buf, q: &bm_core::Interp2, second: bool, raw: bool) -> Buf {
    let mut o = b.clone();
    let m = q.matte.map(|v| v as f32);
    if q.alpha > 0 || q.invert {
        for p in &mut o.px {
            let a = p[3];
            // Warna apa adanya dari berkas.
            let c = if raw { [p[0], p[1], p[2]] } else if a > 1e-6 { [p[0] / a, p[1] / a, p[2] / a] } else { [0.; 3] };
            let a = if q.alpha == 2 { 1. } else if q.invert { 1. - a } else { a };
            *p = if q.alpha == 1 { [0, 1, 2, 3].map(|i| if i == 3 { a } else { (c[i] - m[i] * (1. - a)).max(0.) }) } else { [c[0] * a, c[1] * a, c[2] * a, a] };
        }
    }
    if q.field > 0 && o.h > 2 {
        // Satu field mengisi seluruh gambar; baris di antaranya rata-rata tetangganya.
        let keep = usize::from((q.field == 2) != second);
        let (w, h) = (o.w, o.h);
        for y in (0..h).filter(|y| y % 2 != keep) {
            let (u, d) = (if y == 0 { y + 1 } else { y - 1 }, if y + 1 < h { y + 1 } else { y - 1 });
            for x in 0..w { let (a, b) = (o.px[u * w + x], o.px[d * w + x]); o.px[y * w + x] = [0, 1, 2, 3].map(|i| (a[i] + b[i]) / 2.) }
        }
    }
    if (q.par - 1.).abs() > 1e-4 {
        let w = ((o.w as f64 * q.par).round() as usize).clamp(1, 32_768);
        let mut r = Buf::new(w, o.h, o.scale);
        let k = o.w as f32 / w as f32;
        for y in 0..o.h { for x in 0..w {
            let p = ((x as f32 + 0.5) * k - 0.5).clamp(0., o.w as f32 - 1.);
            let (i, f) = (p as usize, p.fract());
            let (a, b) = (o.px[y * o.w + i], o.px[y * o.w + (i + 1).min(o.w - 1)]);
            r.px[y * w + x] = [0, 1, 2, 3].map(|c| a[c] + (b[c] - a[c]) * f);
        } }
        return r;
    }
    o
}
impl MediaStore {
    fn frame_raw(&self, f: &Footage, t: f64, s: f32) -> Option<Arc<Buf>> {
        if let Some((p, true)) = &f.proxy {
            // Proxy berisi klip yang sama dalam ukuran kecil; bila hilang, kembali ke aslinya.
            if !self.errors.lock().unwrap().contains_key(p) {
                if let Some((w, h)) = self.proxy_size(p) {
                    let q = Footage { path: p.clone(), kind: FootageKind::Video, w, h, proxy: None, interp: Default::default(), ..f.clone() };
                    if let Some(b) = self.frame_raw(&q, t, 1.) { let mut b = (*b).clone(); b.scale = w as f32 / f.w as f32; return Some(Arc::new(b)) }
                }
            }
        }
        // Hanya video yang dibaca lebih kecil; gambar diam cukup dibuka sekali.
        let s = if f.kind != FootageKind::Video || s > 0.5 { 1. } else if s > 0.25 { 0.5 } else { 0.25 };
        let all = (f.dur * f.fps).round().max(1.) as i64;
        let n = (all / f.loops.max(1) as i64).max(1);
        let i = ((t * f.fps + 1e-3).floor() as i64).clamp(0, all - 1) % n;
        let (mut path, idx) = match &f.kind {
            FootageKind::Image => (f.path.clone(), 0),
            FootageKind::Sequence { files } => (files.get(i as usize)?.clone(), 0),
            FootageKind::Video => (f.path.clone(), i),
            FootageKind::Psd { layer } => (f.path.clone(), -1 - layer.map_or(0, |l| l as i64 + 1)),
            FootageKind::Audio | FootageKind::Model => return None,
        };
        if s < 1. { path = format!("{path}|{s}") }
        let k = (path, idx);
        if let Some(b) = self.get(&k) {
            return Some(b);
        }
        if self.errors.lock().unwrap().contains_key(&f.path) || self.errors.lock().unwrap().contains_key(&k.0) {
            return None;
        }
        if f.kind != FootageKind::Video {
            return match if let FootageKind::Psd { layer } = f.kind { self.psd_layer(&k.0, layer) } else { load_image(&k.0, false) } {
                Ok(b) => {
                    let b = Arc::new(b);
                    self.put(k, b.clone());
                    Some(b)
                }
                Err(e) => {
                    self.fail(&k.0, e);
                    None
                }
            };
        }
        let mut rs = self.readers.lock().unwrap();
        if let Some(b) = self.get(&k) {
            return Some(b);
        }
        if rs.len() > 24 && !rs.contains_key(&k.0) {
            rs.clear();
        }
        let r = rs.entry(k.0.clone()).or_insert_with(|| ffmpeg::Reader::new(f, s));
        match r.read(i) {
            Ok(b) => {
                let b = Arc::new(b);
                self.put(k, b.clone());
                Some(b)
            }
            Err(e) => {
                self.fail(&f.path, e);
                None
            }
        }
    }
}
impl Media for MediaStore {
    fn aux(&self, f: &Footage, t: f64) -> Option<Arc<bm_render::Aux>> {
        let p = match &f.kind { FootageKind::Image => f.path.clone(), FootageKind::Sequence { files } => files.get(((t * f.fps + 1e-3).floor().max(0.) as usize) % files.len().max(1))?.clone(), _ => return None };
        if ext(Path::new(&p)) != "exr" { return None }
        let mut g = self.aux.lock().unwrap();
        if let Some(a) = g.iter().find(|a| a.0 == p) { return a.1.clone() }
        // Berkas rusak tidak boleh menghentikan aplikasi.
        let a = std::panic::catch_unwind(|| load_aux(&p)).ok().and_then(Result::ok).map(Arc::new);
        if g.len() > 3 { g.remove(0); }
        g.push((p, a.clone()));
        a
    }
    fn frame(&self, f: &Footage, t: f64) -> Option<Arc<Buf>> {
        self.frame_small(f, t, 1.)
    }
    fn frame_small(&self, f: &Footage, t: f64, s: f32) -> Option<Arc<Buf>> {
        let q = &f.interp;
        if q.plain() { return self.frame_raw(f, t, s) }
        // Proxy sudah berupa gambar biasa; hanya bentuk pikselnya yang masih perlu diluruskan.
        let s = if q.field > 0 { 1. } else { s };
        let p = f.fps * t + 1e-3;
        let second = q.field > 0 && f.fps > 0. && p.fract() >= 0.5;
        let n = if f.fps > 0. { p.floor() as i64 } else { 0 };
        let raw = matches!(f.kind, FootageKind::Image | FootageKind::Sequence { .. }) && (q.alpha > 0 || q.invert);
        let k = (format!("{}|{:?}|{:?}|{s}|{second}|{}", f.path, q, f.kind == FootageKind::Video, if let FootageKind::Psd { layer } = f.kind { layer.map_or(-1, |l| l as i64) } else { 0 }), n);
        if let Some(b) = self.get(&k) { return Some(b) }
        let b = if raw {
            let path = if let FootageKind::Sequence { files } = &f.kind { files.get((n.max(0) as usize) % files.len().max(1))?.clone() } else { f.path.clone() };
            match load_image(&path, true) { Ok(b) => Arc::new(b), Err(e) => { self.fail(&f.path, e); return None } }
        } else { self.frame_raw(f, t, s)? };
        let b = Arc::new(read_as(&b, q, second, raw));
        self.put(k, b.clone());
        Some(b)
    }
    fn model(&self, f: &Footage) -> Option<Arc<bm_render::mesh::Model>> {
        let mut m = self.models.lock().unwrap();
        if let Some(a) = m.get(&f.path) {
            return a.clone();
        }
        let r = model(Path::new(&f.path));
        if let Err(e) = &r {
            self.fail(&f.path, e.clone());
        }
        let a = r.ok().map(Arc::new);
        // Urutan model yang panjang tidak boleh menghabiskan memori.
        if m.len() >= 160 { m.clear() }
        m.insert(f.path.clone(), a.clone());
        a
    }
    fn audio(&self, f: &Footage) -> Option<Arc<Audio>> {
        let mut m = self.audio.lock().unwrap();
        if let Some(a) = m.get(&f.path) {
            return a.clone();
        }
        let r = load_audio(Path::new(&f.path));
        if let Err(e) = &r {
            self.fail(&f.path, e.clone());
        }
        let a = r.ok().map(Arc::new);
        m.insert(f.path.clone(), a.clone());
        a
    }
}

fn load_audio(p: &Path) -> Result<Audio, String> {
    if ext(p) == "wav" {
        if let Ok(mut r) = hound::WavReader::open(p) {
            let s = r.spec();
            let v: Result<Vec<f32>, _> = match s.sample_format {
                hound::SampleFormat::Float => r.samples::<f32>().collect(),
                hound::SampleFormat::Int => { let k = 1. / (1i64 << (s.bits_per_sample - 1)) as f32; r.samples::<i32>().map(|x| x.map(|x| x as f32 * k)).collect() }
            };
            let v = v.map_err(|e| e.to_string())?;
            let c = s.channels.max(1) as usize;
            return Ok(Audio { rate: s.sample_rate, data: v.chunks_exact(c).map(|x| [x[0], x[if c > 1 { 1 } else { 0 }]]).collect() });
        }
    }
    ffmpeg::decode_audio(p)
}

/// Cari berkas yang hilang di folder proyek (dan subfoldernya) menurut nama.
pub fn relink(p: &mut bm_core::Project, dir: &Path) -> usize {
    let mut found: HashMap<std::ffi::OsString, PathBuf> = HashMap::new();
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((d, n)) = stack.pop() {
        for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let q = f.path();
            if q.is_dir() && n < 4 { stack.push((q, n + 1)) } else if let Some(k) = q.file_name() { found.insert(k.into(), q.clone()); }
        }
    }
    let fix = |s: &str| -> Option<String> {
        if Path::new(s).is_file() { return None }
        // Pisahkan nama berkas dari jalur Windows maupun Unix.
        let n = s.rsplit(['/', '\\']).next()?;
        found.get(std::ffi::OsStr::new(n)).map(|q| q.to_string_lossy().to_string())
    };
    let mut n = 0;
    for id in p.items.iter().filter(|i| matches!(i.kind, bm_core::ItemKind::Footage(_))).map(|i| i.id).collect::<Vec<_>>() {
        let Some(f) = p.footage(id) else { continue };
        let mut f = f.clone();
        let mut ch = false;
        if let Some(q) = fix(&f.path) { f.path = q; ch = true }
        if let FootageKind::Sequence { files } = &mut f.kind {
            for s in files { if let Some(q) = fix(s) { *s = q; ch = true } }
        }
        if ch {
            n += 1;
            if let Some(i) = p.item_mut(id) { i.kind = bm_core::ItemKind::Footage(f) }
        }
    }
    n
}
#[cfg(test)]
mod interpret_tests {
    use super::*;
    #[test]
    fn tafsir_alpha_field_dan_bentuk_piksel() {
        let d = std::env::temp_dir().join(format!("bm-tafsir-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("a.png");
        // Warna merah setengah tembus pandang yang sudah dikalikan alpha.
        image::save_buffer(&p, &[128, 0, 0, 128].repeat(16), 4, 4, image::ColorType::Rgba8).unwrap();
        let m = MediaStore::default();
        let f = probe(&p).unwrap();
        let see = |q: bm_core::Interp2| m.frame(&Footage { interp: q, ..f.clone() }, 0.).unwrap();
        let n = |b: &Buf| b.px[5];
        let near = |a: [f32; 4], b: [f32; 4]| assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01), "{a:?} {b:?}");
        let q = bm_core::Interp2::default();
        near(n(&see(q.clone())), [0.25, 0., 0., 0.5]);
        near(n(&see(bm_core::Interp2 { alpha: 1, ..q.clone() })), [0.5, 0., 0., 0.5]);
        near(n(&see(bm_core::Interp2 { alpha: 2, ..q.clone() })), [0.5, 0., 0., 1.]);
        let w = see(bm_core::Interp2 { par: 1.5, ..q.clone() });
        assert_eq!((w.w, w.h), (6, 4));
        // Field: baris genap merah, baris ganjil biru.
        let px: Vec<u8> = (0..16).flat_map(|i| if i / 4 % 2 == 0 { [255, 0, 0, 255] } else { [0, 0, 255, 255] }).collect();
        let b = Buf::from_rgba8(4, 4, &px);
        let u = |field, second| read_as(&b, &bm_core::Interp2 { field, ..q.clone() }, second, false);
        for (f, s, c) in [(1, false, 0), (1, true, 2), (2, false, 2), (2, true, 0)] { assert!(u(f, s).px.iter().all(|p| p[c] > 0.99 && p[2 - c] < 0.01), "{f} {s}") }
        std::fs::remove_dir_all(d).unwrap();
    }
}
