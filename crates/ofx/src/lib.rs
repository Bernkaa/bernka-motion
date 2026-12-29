//! Dukungan plugin OpenFX.
//!
//! Berkas plugin tidak pernah dimuat di dalam aplikasi. Program kecil `bernka-ofx` yang memuatnya,
//! dan modul ini berbicara dengannya lewat pipa. Bila plugin rusak atau macet, hanya program itu yang berhenti.
use bm_core::eval::Params;
use bm_core::registry::{self, Def, GSpec, PKind, PSpec};
use bm_core::{Group, Value};
use bm_ofx_host::*;
use bm_render::fx::{self, Ctx};
use bm_render::Buf;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{mpsc, Arc, Mutex, RwLock};
use std::time::Duration;

const EXE: &str = if cfg!(windows) { "bernka-ofx.exe" } else { "bernka-ofx" };
/// Plugin yang diam lebih lama dari ini dianggap macet.
const PATIENCE: Duration = Duration::from_secs(120);
const SCAN_PATIENCE: Duration = Duration::from_secs(45);
/// Proses menganggur yang dipertahankan per berkas.
const SPARE: usize = 3;

struct Plug {
    file: PathBuf,
    desc: PluginDesc,
}
static PLUGS: RwLock<BTreeMap<String, Arc<Plug>>> = RwLock::new(BTreeMap::new());
static IDLE: Mutex<BTreeMap<PathBuf, Vec<Conn>>> = Mutex::new(BTreeMap::new());
/// Kegagalan per berkas; yang terlalu sering rusak dihentikan sampai aplikasi dibuka lagi.
static CRASH: Mutex<BTreeMap<PathBuf, u32>> = Mutex::new(BTreeMap::new());
static ERRORS: Mutex<BTreeMap<String, String>> = Mutex::new(BTreeMap::new());
const TIRED: u32 = 4;

/// Pesan galat baru sejak panggilan terakhir: (nama plugin, pesan).
pub fn take_errors() -> Vec<(String, String)> {
    std::mem::take(&mut *ERRORS.lock().unwrap()).into_iter().collect()
}
fn exe() -> PathBuf {
    if let Some(p) = std::env::var_os("BERNKA_OFX") { return p.into() }
    let me = std::env::current_exe().unwrap_or_default();
    // Saat uji, program ini berada satu atau dua folder di atas berkas uji.
    me.ancestors().skip(1).take(5).map(|d| d.join(EXE)).find(|p| p.is_file()).unwrap_or_else(|| me.with_file_name(EXE))
}
struct Conn {
    kid: Child,
    to: ChildStdin,
    from: mpsc::Receiver<std::io::Result<(serde_json::Value, Vec<f32>)>>,
}
impl Drop for Conn {
    fn drop(&mut self) {
        let _ = self.kid.kill();
        let _ = self.kid.wait();
    }
}
impl Conn {
    fn open(mode: &str, file: &Path) -> Result<Conn, String> {
        let mut c = Command::new(exe());
        c.arg(mode).arg(file).stdin(Stdio::piped()).stdout(Stdio::piped());
        c.stderr(if std::env::var_os("BERNKA_OFX_JEJAK").is_some() { Stdio::inherit() } else { Stdio::null() });
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
        let mut kid = c.spawn().map_err(|e| format!("{EXE} tidak bisa dijalankan: {e}"))?;
        let (Some(to), Some(mut out)) = (kid.stdin.take(), kid.stdout.take()) else { return Err("pipa plugin tidak tersedia".into()) };
        let (tx, from) = mpsc::channel();
        std::thread::spawn(move || loop {
            let r = recv(&mut out);
            let bad = r.is_err();
            if tx.send(r).is_err() || bad { break }
        });
        Ok(Conn { kid, to, from })
    }
    fn hear<T: serde::de::DeserializeOwned>(&mut self, wait: Duration) -> Result<(T, Vec<f32>), String> {
        match self.from.recv_timeout(wait) {
            Ok(Ok((v, px))) => Ok((serde_json::from_value(v).map_err(|e| format!("jawaban plugin rusak: {e}"))?, px)),
            Err(mpsc::RecvTimeoutError::Timeout) => Err("plugin macet dan sudah dihentikan".into()),
            _ => Err("plugin berhenti mendadak".into()),
        }
    }
    fn tell(&mut self, a: &Ask, px: &[f32]) -> Result<(), String> {
        send(&mut self.to, a, bytes(px)).map_err(|_| "plugin berhenti mendadak".into())
    }
}
/// Pakai proses yang menganggur atau buka yang baru; tidak pernah menunggu, supaya efek bersarang tidak saling mengunci.
fn with_conn<R>(file: &Path, f: impl FnOnce(&mut Conn) -> Result<R, String>) -> Result<R, String> {
    if CRASH.lock().unwrap().get(file).is_some_and(|n| *n >= TIRED) { return Err("dimatikan karena berkali-kali rusak. Buka ulang aplikasi untuk mencoba lagi".into()) }
    let c = IDLE.lock().unwrap().get_mut(file).and_then(|v| v.pop());
    let mut c = match c {
        Some(c) => c,
        None => {
            let mut c = Conn::open("run", file)?;
            c.hear::<Result<(), String>>(SCAN_PATIENCE)?.0?;
            c
        }
    };
    match f(&mut c) {
        Ok(r) => {
            let mut g = IDLE.lock().unwrap();
            let v = g.entry(file.into()).or_default();
            if v.len() < SPARE { v.push(c) }
            Ok(r)
        }
        Err(e) => {
            *CRASH.lock().unwrap().entry(file.into()).or_default() += 1;
            Err(e)
        }
    }
}
/// Tutup semua proses plugin yang menganggur, misalnya sebelum memindai ulang.
pub fn close_all() {
    IDLE.lock().unwrap().clear();
    CRASH.lock().unwrap().clear();
}

// ---------- Pencarian dan pemindaian ----------
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Found {
    pub file: PathBuf,
    stamp: (u64, u64),
    pub scan: Result<Scan, String>,
}
#[derive(Default, Serialize, Deserialize)]
struct Cache {
    key: String,
    files: Vec<Found>,
}
/// Folder tempat plugin OpenFX dicari.
pub fn folders() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var_os("OFX_PLUGIN_PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if cfg!(windows) {
        let c = std::env::var_os("CommonProgramFiles").map_or_else(|| PathBuf::from(r"C:\Program Files\Common Files"), PathBuf::from);
        v.push(c.join("OFX").join("Plugins"));
    } else if cfg!(target_os = "macos") { v.push("/Library/OFX/Plugins".into()) } else { v.push("/usr/OFX/Plugins".into()) }
    v.push(own_folder());
    v.retain(|p| !p.as_os_str().is_empty());
    v
}
fn base(win: &str, xdg: &str, home: &str) -> PathBuf {
    let b = if cfg!(windows) { std::env::var_os(win).map(PathBuf::from) } else { std::env::var_os(xdg).map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(home))) };
    b.unwrap_or_else(std::env::temp_dir).join("BernkaMotion")
}
/// Folder plugin milik aplikasi, bisa diisi tanpa hak admin.
pub fn own_folder() -> PathBuf {
    base("APPDATA", "XDG_CONFIG_HOME", ".config").join("Plugins")
}
pub fn cache_file() -> PathBuf {
    base("LOCALAPPDATA", "XDG_CACHE_HOME", ".cache").join("plugin-ofx.json")
}
const ARCH: &str = if cfg!(windows) { "Win64" } else if cfg!(target_os = "macos") { "MacOS" } else { "Linux-x86-64" };
fn search(d: &Path, deep: u32, out: &mut Vec<PathBuf>) {
    let mut v: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect();
    v.sort();
    let ofx = |p: &Path| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ofx")) && p.is_file();
    for p in v {
        let n = p.file_name().map_or(String::new(), |n| n.to_string_lossy().to_lowercase());
        // Awalan @ berarti dimatikan oleh pengguna, kebiasaan yang sama di aplikasi lain.
        if n.starts_with('@') { continue }
        if n.ends_with(".ofx.bundle") { search(&p.join("Contents").join(ARCH), 0, out) } else if ofx(&p) { out.push(p) } else if deep > 0 && p.is_dir() { search(&p, deep - 1, out) }
    }
}
fn stamp(f: &Path) -> (u64, u64) {
    let m = std::fs::metadata(f).ok();
    (m.as_ref().map_or(0, |m| m.len()), m.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()))
}
fn cache_key() -> String {
    format!("{VERSION}-{}", env!("CARGO_PKG_VERSION"))
}
fn examine(f: &Path) -> Result<Scan, String> {
    let mut c = Conn::open("scan", f)?;
    c.hear::<Result<Scan, String>>(SCAN_PATIENCE)?.0
}
/// Daftarkan plugin yang sudah pernah dipindai dan kembalikan sisanya. Cepat, boleh dipanggil saat aplikasi dibuka.
pub fn quick(cache: &Path, dirs: &[PathBuf]) -> (Vec<Found>, Vec<PathBuf>) {
    let _ = fx::PLUGIN.set(draw);
    let mut files = vec![];
    for d in dirs { search(d, 5, &mut files) }
    let mut seen = std::collections::HashSet::new();
    files.retain(|f| seen.insert(f.clone()));
    let old: Cache = std::fs::read(cache).ok().and_then(|s| serde_json::from_slice(&s).ok()).filter(|c: &Cache| c.key == cache_key()).unwrap_or_default();
    let (mut ok, mut left) = (vec![], vec![]);
    for f in files {
        match old.files.iter().find(|o| o.file == f && o.stamp == stamp(&f)) { Some(o) => ok.push(o.clone()), None => left.push(f) }
    }
    adopt(&ok);
    (ok, left)
}
/// Pindai berkas yang belum dikenal, satu proses per berkas, lalu simpan hasilnya.
pub fn scan(cache: &Path, mut known: Vec<Found>, left: &[PathBuf]) -> Vec<Found> {
    if left.is_empty() { return known }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = Mutex::new(vec![]);
    std::thread::scope(|s| for _ in 0..left.len().min(4) {
        s.spawn(|| while let Some(f) = left.get(next.fetch_add(1, Relaxed)) {
            let st = stamp(f);
            out.lock().unwrap().push(Found { file: f.clone(), stamp: st, scan: examine(f) });
        });
    });
    known.extend(out.into_inner().unwrap());
    known.sort_by(|a, b| a.file.cmp(&b.file));
    adopt(&known);
    let c = Cache { key: cache_key(), files: known };
    if let (Some(d), Ok(j)) = (cache.parent(), serde_json::to_vec(&c)) {
        let _ = std::fs::create_dir_all(d);
        let t = cache.with_extension("tmp~");
        if std::fs::write(&t, j).is_ok() { let _ = std::fs::rename(&t, cache); }
    }
    c.files
}
/// Periksa bahwa program pemuat plugin ada dan menjawab.
pub fn host_ok() -> Result<(), String> {
    match examine(Path::new("tidak-ada.ofx")) { Err(e) if e.starts_with("tidak bisa dimuat") => Ok(()), Err(e) => Err(e), Ok(_) => Ok(()) }
}
/// Pencarian lengkap sekaligus, untuk baris perintah.
pub fn init() -> Vec<Found> {
    let c = cache_file();
    let (k, left) = quick(&c, &folders());
    scan(&c, k, &left)
}
/// Efek plugin di proyek yang tidak terpasang di komputer ini.
pub fn missing(p: &bm_core::Project) -> Vec<String> {
    let mut v: Vec<String> = p.comps().flat_map(|(_, _, c)| &c.layers).flat_map(|l| l.effects()).filter(|g| g.kind.starts_with(registry::PLUGIN) && registry::group_spec(&g.kind).is_none()).map(|g| g.name.clone()).collect();
    v.sort();
    v.dedup();
    v
}
fn adopt(v: &[Found]) {
    let mut specs = vec![];
    let mut g = PLUGS.write().unwrap();
    for f in v {
        for d in f.scan.iter().flat_map(|s| &s.plugins) {
            let kind = format!("{}{}", registry::PLUGIN, d.id);
            if g.get(&kind).is_some_and(|p| p.desc.version > d.version) { continue }
            specs.push(spec(&kind, d));
            g.insert(kind, Arc::new(Plug { file: f.file.clone(), desc: d.clone() }));
        }
    }
    drop(g);
    registry::register(specs);
}

// ---------- Parameter ----------
fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}
/// Clip yang diisi gambar layer itu sendiri.
fn main_clip(d: &PluginDesc) -> Option<&str> {
    let has = |n: &str| d.clips.iter().find(|c| c.name == n).map(|c| c.name.as_str());
    // Plugin bergaya Merge memakai A sebagai latar depan; layer ini menjadi latar depannya.
    has("Source").or(has("SourceFrom")).or(has("A")).or_else(|| d.clips.iter().find(|c| !c.mask).map(|c| c.name.as_str()))
}
fn is_abs(p: &ParamDesc) -> bool {
    p.ty.ends_with("2D") && p.sub == "XYAbsolute"
}
/// Kurva yang bisa disunting di sini: jangkauan 0..1 dengan bawaan garis lurus.
fn editable(p: &ParamDesc, i: usize) -> bool {
    p.range == [0., 1.] && p.curves.get(i).is_some_and(|c| c.iter().all(|q| (q[0] - q[1]).abs() < 1e-6))
}
fn spec(kind: &str, d: &PluginDesc) -> GSpec {
    let mut v: Vec<PSpec> = vec![];
    let mut put = |key: &str, label: &str, kind: PKind, def: Def| {
        if !v.iter().any(|p| p.key == key) { v.push(PSpec { key: leak(key), label: leak(if label.is_empty() { key } else { label }), kind, def }) }
    };
    let main = main_clip(d);
    for c in d.clips.iter().filter(|c| Some(c.name.as_str()) != main) {
        put(&format!("clip:{}", c.name), &format!("{} Layer", if c.label.is_empty() { &c.name } else { &c.label }), PKind::Layer, Def::N(0.));
    }
    for p in d.params.iter().filter(|p| !p.secret) {
        let n = |i: usize| p.def.get(i).copied().unwrap_or(0.);
        let lim = |v: &[f64], d: f64| v.first().copied().filter(|v| v.abs() < 1e6).unwrap_or(d);
        let (lo, hi) = (lim(&p.min, -1e6), lim(&p.max, 1e6));
        let span = (lim(&p.dmax, hi) - lim(&p.dmin, lo)).abs();
        let step = if p.ty.starts_with("Integer") || span > 1000. { 1. } else if span > 150. { 0.5 } else if span > 15. { 0.1 } else if span > 1.5 { 0.01 } else { 0.005 };
        match p.ty.as_str() {
            "Double" if p.sub == "Angle" => put(&p.name, &p.label, PKind::Angle, Def::N(n(0))),
            "Double" | "Integer" => put(&p.name, &p.label, PKind::Num(lo, hi, step), Def::N(n(0))),
            "Boolean" => put(&p.name, &p.label, PKind::Check, Def::N(n(0))),
            "Choice" if !p.choices.is_empty() => {
                let o: Vec<&'static str> = p.choices.iter().map(|s| leak(s)).collect();
                put(&p.name, &p.label, PKind::Choice(Box::leak(o.into_boxed_slice())), Def::N(n(0)))
            }
            "RGB" => put(&p.name, &p.label, PKind::Color, Def::C(n(0), n(1), n(2))),
            "RGBA" => put(&p.name, &p.label, PKind::Color, Def::C4(n(0), n(1), n(2), n(3))),
            "Double2D" | "Integer2D" if is_abs(p) => put(&p.name, &p.label, PKind::Point, if p.normalised { Def::Rel(n(0), 1. - n(1)) } else { Def::Rel(n(0) / 1920., 1. - n(1) / 1080.) }),
            "Double2D" | "Integer2D" => put(&p.name, &p.label, PKind::Pair(lo, hi, step), if p.normalised { Def::Rel(n(0), n(1)) } else { Def::P2(n(0), n(1)) }),
            "Double3D" | "Integer3D" => put(&p.name, &p.label, PKind::Point3, Def::P3(n(0), n(1), n(2))),
            "String" if p.sub != "Label" => put(&p.name, &p.label, if p.sub == "FilePath" { PKind::File(FILES) } else { PKind::Text }, Def::T(leak(&p.text))),
            "Parametric" => for i in 0..p.curves.len() { if editable(p, i) { put(&format!("{}#{i}", p.name), &if p.curves.len() > 1 { format!("{} {}", p.label, i + 1) } else { p.label.clone() }, PKind::Curve, Def::Curve) } },
            "PushButton" => put(&p.name, &p.label, PKind::Button, Def::N(0.)),
            _ => {}
        }
    }
    let cat = d.group.replace('\\', "/");
    GSpec { kind: leak(kind), label: leak(&d.label), cat: leak(&format!("OpenFX: {}", if cat.is_empty() { "Lainnya" } else { &cat })), props: Box::leak(v.into_boxed_slice()) }
}
const FILES: &[&str] = &["cube", "3dl", "lut", "csp", "vf", "txt", "csv", "dat", "xml", "json", "ocio", "png", "jpg", "jpeg", "tif", "tiff", "exr", "glsl", "frag"];
fn values(d: &PluginDesc, p: &Params, h: f64) -> Vals {
    let mut o = Vals::new();
    for q in d.params.iter().filter(|q| !q.secret && q.ty != "PushButton") {
        if q.ty == "Parametric" {
            let mut c = q.curves.clone();
            for (i, c) in c.iter_mut().enumerate() { if let Some(Value::Curve(v)) = p.group.prop(&format!("{}#{i}", q.name)).map(|_| p.get(&format!("{}#{i}", q.name))) { *c = v } }
            o.insert(q.name.clone(), Val::C(c));
            continue;
        }
        if p.group.prop(&q.name).is_none() { continue }
        let v = p.get(&q.name);
        o.insert(q.name.clone(), match q.ty.as_str() {
            "String" => Val::S(v.text().into()),
            "RGB" => Val::N(v.color()[..3].to_vec()),
            "RGBA" => Val::N(v.color().to_vec()),
            "Double2D" | "Integer2D" => { let v = v.v2(); Val::N(vec![v[0], if is_abs(q) { h - v[1] } else { v[1] }]) }
            "Double3D" | "Integer3D" => Val::N(v.v3().to_vec()),
            _ => Val::N(vec![v.num()]),
        });
    }
    o
}

// ---------- Render ----------
fn rect(b: &Buf, h: i32) -> Rect {
    [b.ox, h - b.oy - b.h as i32, b.ox + b.w as i32, h - b.oy]
}
/// Balik baris: OpenFX menghitung dari bawah.
fn flip(b: &Buf) -> Vec<f32> {
    let mut v = Vec::with_capacity(b.px.len() * 4);
    for r in b.px.chunks_exact(b.w.max(1)).rev() { for q in r { v.extend(q) } }
    v
}
fn unflip(r: Rect, px: &[f32], h: i32, s: f32) -> Buf {
    let (w, n) = ((r[2] - r[0]).max(0) as usize, (r[3] - r[1]).max(0) as usize);
    let mut b = Buf::new(w, n, s);
    (b.ox, b.oy) = (r[0], h - r[3]);
    for (y, d) in b.px.chunks_exact_mut(w.max(1)).enumerate() {
        let a = (n - 1 - y) * w * 4;
        for (d, s) in d.iter_mut().zip(px[a..a + w * 4].chunks_exact(4)) { d.copy_from_slice(s) }
    }
    b
}
/// Samakan skala gambar layer lain dengan skala render ini.
fn rescale(b: Arc<Buf>, s: f32) -> Arc<Buf> {
    if (b.scale / s - 1.).abs() < 1e-4 { return b }
    let k = s / b.scale;
    let (x0, y0) = ((b.ox as f32 * k).floor() as i32, (b.oy as f32 * k).floor() as i32);
    let (x1, y1) = (((b.ox + b.w as i32) as f32 * k).ceil() as i32, ((b.oy + b.h as i32) as f32 * k).ceil() as i32);
    let mut o = Buf::new((x1 - x0).max(1) as usize, (y1 - y0).max(1) as usize, s);
    (o.ox, o.oy) = (x0, y0);
    // Pengecilan memakai rata-rata beberapa sampel supaya tidak bergerigi.
    let n = (1. / k).ceil().clamp(1., 8.) as i32;
    o.map(|x, y, _| {
        let mut a = [0f32; 4];
        for j in 0..n { for i in 0..n {
            let f = |v: usize, o: i32, i: i32, b: i32| ((v as i32 + o) as f32 + (i as f32 + 0.5) / n as f32) / k - b as f32;
            let q = b.sample(f(x, x0, i, b.ox), f(y, y0, j, b.oy));
            for c in 0..4 { a[c] += q[c] }
        } }
        a.map(|v| v / (n * n) as f32)
    });
    Arc::new(o)
}
struct Scene<'a, 'b, 'r> {
    d: &'a PluginDesc,
    b: &'a Buf,
    p: &'a Params<'a>,
    cx: &'a Ctx<'b, 'r>,
    main: Option<&'a str>,
}
impl Scene<'_, '_, '_> {
    fn h(&self) -> i32 {
        (self.cx.size[1] as f32 * self.b.scale).round() as i32
    }
    fn frame(&self) -> f64 {
        // Waktu dalam frame, dihitung dari awal layer, dibulatkan supaya frame yang sama selalu bernilai sama.
        ((self.cx.t - self.cx.layer.start) * self.cx.comp.fps * 1e4).round() / 1e4
    }
    fn comp_time(&self, f: f64) -> f64 {
        self.cx.t + (f - self.frame()) / self.cx.comp.fps.max(1e-6)
    }
    fn image(&self, clip: &str, f: f64) -> Option<Arc<Buf>> {
        let (cx, s, t) = (self.cx, self.b.scale, self.comp_time(f));
        if Some(clip) == self.main {
            if !cx.layer.active(t) { return None }
            let mut b = (*rescale(cx.r.layer_content(cx.comp, cx.layer, t, s, cx.depth + 1, Some(cx.index))?, s)).clone();
            // Teks dan shape berpusat di titik nol; samakan dengan bidang yang dilihat efek.
            if matches!(cx.layer.kind, bm_core::LayerKind::Shape | bm_core::LayerKind::Text) {
                b.ox += (cx.size[0] as f32 / 2. * s).round() as i32;
                b.oy += (cx.size[1] as f32 / 2. * s).round() as i32;
            }
            return Some(Arc::new(b));
        }
        let id = self.p.group.prop(&format!("clip:{clip}")).map(|_| self.p.n(&format!("clip:{clip}")))? as u64;
        let l = cx.comp.layer(id).filter(|l| l.id != cx.layer.id && l.active(t))?;
        cx.r.layer_content(cx.comp, l, t, s, cx.depth + 1, None).map(|b| rescale(b, s))
    }
    fn job(&self) -> (Job, HashMap<String, Arc<Buf>>) {
        let (cx, h) = (self.cx, self.h());
        let now = self.frame();
        let mut clips = vec![];
        let mut held = HashMap::new();
        for c in &self.d.clips {
            if Some(c.name.as_str()) == self.main { clips.push((c.name.clone(), rect(self.b, h))); continue }
            if let Some(b) = self.image(&c.name, now) { clips.push((c.name.clone(), rect(&b, h))); held.insert(c.name.clone(), b); }
        }
        let moving = self.p.group.items.iter().filter_map(|n| if let bm_core::Node::Prop(p) = n { (p.animated() || p.expr.is_some()).then(|| p.key.split('#').next().unwrap_or("").to_string()) } else { None }).collect();
        let j = Job {
            plugin: self.d.id.clone(), uid: self.p.group.uid, time: now, scale: self.b.scale as f64, size: cx.size, fps: cx.comp.fps, dur: ((cx.layer.tout - cx.layer.start) * cx.comp.fps).round().max(1.),
            params: values(self.d, self.p, cx.size[1]), moving, clips,
        };
        (j, held)
    }
    /// Layani permintaan plugin sampai jawabannya datang.
    fn talk(&self, c: &mut Conn, ask: &Ask, held: &HashMap<String, Arc<Buf>>) -> Result<(Reply, Vec<f32>), String> {
        let (now, h) = (self.frame(), self.h());
        c.tell(ask, &[])?;
        loop {
            let (r, px) = c.hear::<Reply>(PATIENCE)?;
            match r {
                Reply::Image { clip, time } => {
                    let b = if time == now && Some(clip.as_str()) == self.main { c.tell(&Ask::Image(Some(rect(self.b, h))), &flip(self.b))?; continue } else if time == now && held.contains_key(&clip) { held.get(&clip).cloned() } else { self.image(&clip, time) };
                    match b { Some(b) => c.tell(&Ask::Image(Some(rect(&b, h))), &flip(&b))?, None => c.tell(&Ask::Image(None), &[])? }
                }
                Reply::Params { time } => {
                    let p = self.cx.r.params(self.cx.comp, self.cx.layer, self.p.group, self.comp_time(time));
                    c.tell(&Ask::Params(values(self.d, &p, self.cx.size[1])), &[])?;
                }
                r => return Ok((r, px)),
            }
        }
    }
}
fn note(d: &PluginDesc, e: String) {
    fx::FAULTS.fetch_add(1, Relaxed);
    ERRORS.lock().unwrap().insert(d.label.clone(), e);
}
fn plug(kind: &str) -> Option<Arc<Plug>> {
    PLUGS.read().unwrap().get(kind).cloned()
}
fn draw(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let Some(q) = plug(&p.group.kind) else {
        fx::FAULTS.fetch_add(1, Relaxed);
        return b;
    };
    if b.scale <= 0. { return b }
    let r = {
        let sc = Scene { d: &q.desc, b: &b, p, cx, main: main_clip(&q.desc) };
        let (job, held) = sc.job();
        with_conn(&q.file, |c| {
            let (r, px) = sc.talk(c, &Ask::Render(job), &held)?;
            Ok(match r {
                Reply::Done(r) if (r[2] - r[0]).max(0) as usize * (r[3] - r[1]).max(0) as usize * 4 == px.len() => Ok(Some(unflip(r, &px, sc.h(), b.scale))),
                // Identitas: gambar masuk diteruskan apa adanya.
                Reply::Same { clip, time } if Some(clip.as_str()) == sc.main && time == sc.frame() => Ok(None),
                Reply::Same { clip, time } => Ok(sc.image(&clip, time).map(|b| (*b).clone())),
                Reply::Fail(e) => Err(e),
                _ => Err("jawaban plugin tidak lengkap".into()),
            })
        }).and_then(|r| r)
    };
    match r {
        Ok(Some(o)) if o.w > 0 && o.h > 0 => o,
        Ok(Some(_)) => Buf { w: 1, h: 1, px: vec![[0.; 4]], ..b },
        Ok(None) => b,
        Err(e) => { note(&q.desc, e); b }
    }
}
/// Beri tahu plugin bahwa pengguna mengubah atau menekan parameter `key`.
/// Mengembalikan nilai parameter lain yang ikut diubah plugin.
pub fn changed(g: &Group, p: &Params, cx: &Ctx, key: &str) -> Result<Vec<(String, Value)>, String> {
    let q = plug(&g.kind).ok_or("plugin tidak terpasang")?;
    let b = cx.r.layer_content(cx.comp, cx.layer, cx.t, 0.5, 0, Some(cx.index)).map(|b| (*b).clone()).unwrap_or_else(|| Buf::new(1, 1, 0.5));
    let sc = Scene { d: &q.desc, b: &b, p, cx, main: main_clip(&q.desc) };
    let (job, held) = sc.job();
    let name = key.split('#').next().unwrap_or(key).to_string();
    let (r, _) = with_conn(&q.file, |c| sc.talk(c, &Ask::Changed(job, name), &held))?;
    let v = match r { Reply::Changed(v) => v, Reply::Fail(e) => return Err(e), _ => return Err("jawaban plugin tidak lengkap".into()) };
    let mut o = vec![];
    for (k, v) in v {
        let Some(d) = q.desc.params.iter().find(|p| p.name == k && !p.secret) else { continue };
        let at = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(0.);
        match v {
            Val::S(s) => o.push((k, Value::Text(s))),
            Val::C(c) => for (i, c) in c.into_iter().enumerate() { if editable(d, i) { o.push((format!("{k}#{i}"), Value::Curve(c))) } },
            Val::N(n) => o.push((k, match d.ty.as_str() {
                "RGB" => Value::Color([at(&n, 0), at(&n, 1), at(&n, 2), 1.]),
                "RGBA" => Value::Color([at(&n, 0), at(&n, 1), at(&n, 2), at(&n, 3)]),
                "Double2D" | "Integer2D" => Value::V2([at(&n, 0), if is_abs(d) { cx.size[1] - at(&n, 1) } else { at(&n, 1) }]),
                "Double3D" | "Integer3D" => Value::V3([at(&n, 0), at(&n, 1), at(&n, 2)]),
                _ => Value::Num(at(&n, 0)),
            })),
        }
    }
    Ok(o)
}
/// Keterangan plugin untuk ditampilkan di antarmuka.
pub fn describe(kind: &str) -> Option<(PathBuf, PluginDesc)> {
    plug(kind).map(|p| (p.file.clone(), p.desc.clone()))
}
