//! Renderer Bernka Motion. Murni fungsi dari (proyek, komposisi, waktu) → piksel,
//! sehingga pratinjau, ekspor, dan CLI selalu menghasilkan gambar yang sama.
pub mod beat;
pub mod blend;
pub mod buf;
mod fx8;
pub use fx8::ocio_proc;
mod fx9;
mod fx10;
mod fx11;
mod fx16;
mod fx17;
mod styles;
pub use fx11::{crypto_hash, trace};
/// Efek yang ditambahkan di 1.5.
pub fn is_new(k: &str) -> bool { fx9::NEW.contains(&k) || fx17::NEW.contains(&k) || k.starts_with("fx.ch_") || k.starts_with("fx.vr_") }
mod paint;
mod fill;
pub mod view;
pub mod lut;
pub mod ocio;
pub use fx3::twitches;
pub mod formula;
pub mod fx;
mod fx5;
mod fx6;
mod fx7;
pub mod fx2;
pub mod fx3;
mod fx4;
mod flare;
pub mod sync;
pub mod geo;
#[cfg(feature = "gpu")]
pub mod gpu;
pub mod key;
pub mod mesh;
pub mod pool;
pub mod puppet;
pub mod retime;
pub mod space;
pub mod speed;
pub mod text;
pub mod track;
pub mod vector;
pub mod vfx;

pub use buf::Buf;
use bm_core::eval::{camera_view, layer_matrix, CameraView, Params};
use bm_core::{Comp, Footage, FrameBlend, Group, ItemKind, Layer, LayerKind, MatteMode, Project, Value};
use buf::{luma, mix, mul, Px};
use glam::{DMat3, DMat4, DVec3, DVec4};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tiny_skia::{FillRule, LineJoin, Stroke, Transform};

pub struct Audio {
    pub rate: u32,
    pub data: Vec<[f32; 2]>,
}
/// Sumber piksel dan suara dari luar proyek (berkas).
/// Lama render tiap layer dan efek untuk kolom Render Time; hanya diukur bila kolomnya tampil.
pub mod timing {
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::Mutex;
    use std::time::Instant;
    pub static ON: AtomicBool = AtomicBool::new(false);
    static MS: Mutex<Option<HashMap<(u64, Option<u64>), f32>>> = Mutex::new(None);
    pub fn start() -> Option<Instant> { ON.load(Relaxed).then(Instant::now) }
    /// `fx` = uid efek; `None` = layer utuh.
    pub(crate) fn stop(t: Option<Instant>, layer: u64, fx: Option<u64>) {
        if let Some(t) = t { MS.lock().unwrap().get_or_insert_default().insert((layer, fx), t.elapsed().as_secs_f32() * 1000.); }
    }
    pub fn of(layer: u64, fx: Option<u64>) -> Option<f32> { MS.lock().unwrap().as_ref()?.get(&(layer, fx)).copied() }
}
pub trait Media: Sync {
    fn frame(&self, f: &Footage, t: f64) -> Option<Arc<Buf>>;
    /// Frame untuk pratinjau: boleh lebih kecil daripada aslinya, paling kecil `s` kali. Skalanya tertulis di hasilnya.
    fn frame_small(&self, f: &Footage, t: f64, _s: f32) -> Option<Arc<Buf>> {
        self.frame(f, t)
    }
    fn audio(&self, f: &Footage) -> Option<Arc<Audio>>;
    fn model(&self, _: &Footage) -> Option<Arc<mesh::Model>> {
        None
    }
    /// Kanal tambahan berkas OpenEXR: kedalaman, ID objek, Cryptomatte.
    fn aux(&self, _: &Footage, _: f64) -> Option<Arc<Aux>> {
        None
    }
}
/// Semua kanal sebuah gambar apa adanya, beserta metadatanya.
pub struct Aux {
    pub w: usize,
    pub h: usize,
    pub ch: Vec<(String, Vec<f32>)>,
    pub meta: Vec<(String, String)>,
}
/// Tanpa media sama sekali; dipakai test dan sebagai cadangan.
pub struct NoMedia;
impl Media for NoMedia {
    fn frame(&self, _: &Footage, _: f64) -> Option<Arc<Buf>> {
        None
    }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> {
        None
    }
}

/// Cache hasil layer (sebelum transform) yang isinya tidak berubah antar frame.
#[allow(clippy::type_complexity)]
pub struct ContentCache {
    m: Mutex<(HashMap<u64, (Arc<Buf>, u64)>, u64, usize)>,
    /// Versi setengah resolusi per buffer; hilang bersama buffer asalnya.
    mips: Mutex<HashMap<usize, (std::sync::Weak<Buf>, Arc<Buf>)>>,
    flows: retime::FlowCache,
    poses: Mutex<Vec<(usize, u64, Arc<mesh::Posed>, std::sync::Weak<mesh::Model>)>>,
    #[allow(clippy::type_complexity)]
    made: Mutex<Vec<(u64, Option<Arc<Buf>>, Option<Arc<mesh::Model>>)>>,
    /// Pose yang sudah digandakan atau dilengkungkan: (nilai efek, pose asal, hasil).
    copies: Mutex<Vec<(u64, Arc<mesh::Posed>, Arc<mesh::Posed>)>>,
    pads: Mutex<HashMap<(usize, usize), (std::sync::Weak<Buf>, Arc<Buf>)>>,
    pub limit: usize,
}
impl Default for ContentCache {
    fn default() -> Self {
        ContentCache { m: Mutex::default(), mips: Mutex::default(), flows: Default::default(), poses: Mutex::default(), pads: Mutex::default(), made: Mutex::default(), copies: Mutex::default(), limit: 768 << 20 }
    }
}
impl ContentCache {
    /// Aliran gerak `a` ke `b` dan sebaliknya.
    pub(crate) fn flow(&self, a: &Arc<Buf>, b: &Arc<Buf>) -> Arc<(bm_vision::dense::Flow, bm_vision::dense::Flow)> {
        self.flows.get(a, b)
    }
    fn get(&self, k: u64) -> Option<Arc<Buf>> {
        let mut g = self.m.lock().unwrap();
        g.1 += 1;
        let n = g.1;
        g.0.get_mut(&k).map(|e| {
            e.1 = n;
            e.0.clone()
        })
    }
    fn put(&self, k: u64, b: Arc<Buf>) {
        let mut g = self.m.lock().unwrap();
        let sz = b.px.len() * 16;
        if sz > self.limit / 2 {
            return;
        }
        g.1 += 1;
        let n = g.1;
        if let Some(o) = g.0.insert(k, (b, n)) {
            g.2 -= o.0.px.len() * 16;
        }
        g.2 += sz;
        while g.2 > self.limit {
            let Some(old) = g.0.iter().min_by_key(|e| e.1 .1).map(|e| *e.0) else { break };
            if let Some(o) = g.0.remove(&old) {
                g.2 -= o.0.px.len() * 16;
            }
        }
    }
    pub fn clear(&self) {
        *self.m.lock().unwrap() = Default::default();
        self.mips.lock().unwrap().clear();
        self.flows.clear();
        self.poses.lock().unwrap().clear();
        self.pads.lock().unwrap().clear();
        self.made.lock().unwrap().clear();
    }
    /// Pose model pada waktu tertentu; beberapa pose terakhir disimpan.
    fn pose(&self, m: &Arc<mesh::Model>, t: f64) -> Arc<mesh::Posed> {
        let t = if m.dur > 0. { t.rem_euclid(m.dur as f64) } else { 0. };
        let (k, b) = (Arc::as_ptr(m) as usize, t.to_bits());
        if let Some(p) = self.poses.lock().unwrap().iter().find(|p| p.0 == k && p.1 == b && p.3.strong_count() > 0) {
            return p.2.clone();
        }
        let p = Arc::new(m.pose(t));
        let mut v = self.poses.lock().unwrap();
        v.retain(|p| p.3.strong_count() > 0);
        if v.len() >= 12 {
            v.remove(0);
        }
        v.push((k, b, p.clone(), Arc::downgrade(m)));
        p
    }
    fn padded(&self, b: &Arc<Buf>, m: usize) -> Arc<Buf> {
        let k = (Arc::as_ptr(b) as usize, m);
        if let Some((w, h)) = self.pads.lock().unwrap().get(&k) {
            if w.upgrade().is_some_and(|x| Arc::ptr_eq(&x, b)) {
                return h.clone();
            }
        }
        let h = Arc::new(b.pad(m));
        let mut p = self.pads.lock().unwrap();
        p.retain(|_, v| v.0.strong_count() > 0);
        p.insert(k, (Arc::downgrade(b), h.clone()));
        h
    }
    /// Setengah resolusi dari `b`, dihitung sekali selama `b` masih dipakai.
    fn half(&self, b: &Arc<Buf>) -> Arc<Buf> {
        let k = Arc::as_ptr(b) as usize;
        if let Some((w, h)) = self.mips.lock().unwrap().get(&k) {
            if w.upgrade().is_some_and(|x| Arc::ptr_eq(&x, b)) {
                return h.clone();
            }
        }
        let h = Arc::new(half_aligned(b));
        let mut m = self.mips.lock().unwrap();
        m.retain(|_, v| v.0.strong_count() > 0);
        m.insert(k, (Arc::downgrade(b), h.clone()));
        h
    }
}

#[derive(Default)]
struct Hasher(u64);
impl Hasher {
    fn u(&mut self, v: u64) {
        self.0 = bm_core::noise::hash(self.0 ^ v);
    }
    fn s(&mut self, s: &str) {
        for c in s.as_bytes().chunks(8) {
            let mut b = [0u8; 8];
            b[..c.len()].copy_from_slice(c);
            self.u(u64::from_le_bytes(b));
        }
        self.u(s.len() as u64);
    }
    fn v(&mut self, v: &Value) {
        match v {
            Value::Text(s) => self.s(s),
            Value::Path(p) => p.pts.iter().for_each(|q| [q.p, q.i, q.o].iter().flatten().for_each(|x| self.u(x.to_bits()))),
            Value::Curve(c) => c.iter().flatten().for_each(|x| self.u(x.to_bits())),
            Value::Data(d) => self.u(d.stamp),
            v => v.comps().iter().for_each(|x| self.u(x.to_bits())),
        }
    }
}

pub struct Renderer<'r> {
    pub proj: &'r Project,
    pub media: &'r dyn Media,
    pub cache: &'r ContentCache,
    /// Guide Layer ikut digambar (pratinjau saja).
    pub guides: bool,
    pub motion_blur: bool,
    #[cfg(feature = "gpu")]
    pub gpu: Option<&'r gpu::Gpu>,
}
const MAX_DEPTH: u32 = 12;

/// Cahaya yang sudah dievaluasi untuk satu frame.
struct Light {
    kind: usize,
    col: [f32; 3],
    pos: DVec3,
    dir: DVec3,
    cone: (f64, f64),
    radius: f64,
    /// Falloff: jenis, radius, jarak.
    fall: [f32; 3],
    /// Gelap dan lebar tepi lembut bayangan; `None` = tidak menjatuhkan bayangan.
    shadow: Option<(f32, f32)>,
}
impl Light {
    /// Arah menuju cahaya dari `w` dan kuatnya (kerucut dan jarak).
    fn reach(&self, w: DVec3) -> (DVec3, f32) {
        let to = if self.kind == 3 { -self.dir } else { self.pos - w };
        let dist = to.length();
        let u = to.normalize_or_zero();
        let mut k = 1.;
        if self.kind == 2 {
            k = buf::smooth(self.cone.1 as f32, self.cone.0.max(self.cone.1 + 1e-4) as f32, (-u).dot(self.dir) as f32);
        }
        if self.radius > 0. && self.kind != 3 {
            k *= (1. - (dist / self.radius) as f32).max(0.).powi(2);
        }
        if self.fall[0] > 0. && self.kind != 3 {
            // Penuh sampai Radius, lalu memudar: halus sepanjang Distance, atau menurut kuadrat jaraknya.
            let (r, d) = (self.fall[1] as f64, (self.fall[2] as f64).max(1.));
            k *= if dist <= r { 1. } else if self.fall[0] < 1.5 { 1. - buf::smooth(0., 1., ((dist - r) / d).min(1.) as f32) } else { (r.max(1.) / dist).powi(2).min(1.) as f32 };
        }
        (u, k)
    }
}

/// Ukuran dan letak gambar, sama artinya dengan bidang di [`Buf`].
#[derive(Clone, Copy, Debug)]
pub struct Dim {
    pub w: usize,
    pub h: usize,
    pub ox: i32,
    pub oy: i32,
    pub scale: f32,
}
impl Dim {
    pub fn of(b: &Buf) -> Dim {
        Dim { w: b.w, h: b.h, ox: b.ox, oy: b.oy, scale: b.scale }
    }
}
/// Sumber gambar untuk [`Plan`]: buffer CPU atau GPU.
trait Img: Clone {
    fn dim(&self) -> Dim;
    fn half(&self, r: &Renderer) -> Self;
    /// Kabur di luar fokus dengan garis tengah `k` piksel.
    fn defocus(&self, k: f32, iris: Option<[f32; 8]>) -> Self;
}
impl Img for Arc<Buf> {
    fn dim(&self) -> Dim {
        Dim::of(self)
    }
    fn half(&self, r: &Renderer) -> Self {
        r.cache.half(self)
    }
    fn defocus(&self, k: f32, iris: Option<[f32; 8]>) -> Self {
        if let Some(i) = iris { return Arc::new(lens(&self.pad(k as usize + 2), k, i)) }
        Arc::new(buf::gauss(&self.pad((k * 1.5) as usize + 1), k / 2., k / 2., false))
    }
}

/// Bicubic Catmull-Rom; lebih tajam daripada bilinear saat gambar diperbesar.
fn cubic(b: &Buf, x: f32, y: f32) -> Px {
    let (x, y) = (x - 0.5, y - 0.5);
    let (i, j) = (x.floor(), y.floor());
    let w = |t: f32| [((-0.5 * t + 1.) * t - 0.5) * t, (1.5 * t - 2.5) * t * t + 1., ((-1.5 * t + 2.) * t + 0.5) * t, (0.5 * t - 0.5) * t * t];
    let (wx, wy) = (w(x - i), w(y - j));
    let mut a = [0f32; 4];
    for (n, wy) in wy.iter().enumerate() { for (m, wx) in wx.iter().enumerate() { let (q, k) = (b.get(i as i32 + m as i32 - 1, j as i32 + n as i32 - 1), wx * wy); for c in 0..4 { a[c] += q[c] * k } } }
    let al = a[3].clamp(0., 1.);
    [a[0].max(0.), a[1].max(0.), a[2].max(0.), al]
}
struct Scene {
    cam: CameraView,
    lights: Vec<Light>,
    cast: Option<space::Casters>,
}

/// Satu sampel gerak: homografi balik, dan matriks dunia untuk pencahayaan.
struct Step {
    inv: DMat3,
    /// Baris ketiga homografi maju; positif berarti di depan kamera.
    front: DVec3,
    m: DMat4,
    nrm: DVec3,
    lv: usize,
}
/// Rencana gambar satu layer. Dipakai jalur CPU dan GPU supaya hasilnya sama.
struct Plan<'a, I> {
    x: i32,
    y: i32,
    w: usize,
    h: usize,
    scale: f32,
    weight: f32,
    steps: Vec<Step>,
    mips: Vec<I>,
    shade: Option<Material>,
    scene: &'a Scene,
    /// Layer ini, bila menerima bayangan.
    me: Option<u64>,
    /// 0 halus biasa, 1 Draft (titik terdekat), 2 Bicubic.
    filter: u8,
}
impl<I: Img> Plan<'_, I> {
    /// Pergeseran piksel utuh bila layer tampil 1:1 tanpa rotasi, skala, atau perspektif.
    fn exact(&self) -> Option<(i32, i32)> {
        let (s, b) = (&self.steps[0], self.mips[self.steps[0].lv].dim());
        if self.shade.is_some() || self.filter == 1 {
            return None;
        }
        let k = b.scale as f64;
        let c = s.inv.to_cols_array().map(|v| v / s.inv.z_axis.z);
        let e = 1e-4 / self.w.max(self.h) as f64;
        if c[2].abs() > e || c[5].abs() > e || (c[1] * k).abs() > e || (c[3] * k).abs() > e || (c[0] * k - 1.).abs() > e || (c[4] * k - 1.).abs() > e {
            return None;
        }
        let (x, y) = (c[6] * k - b.ox as f64 + self.x as f64, c[7] * k - b.oy as f64 + self.y as f64);
        ((x - x.round()).abs() < 2e-3 && (y - y.round()).abs() < 2e-3).then_some((x.round() as i32, y.round() as i32))
    }
}
impl Plan<'_, Arc<Buf>> {
    fn at(&self, s: &Step, x: usize, y: usize) -> Px {
        let v = s.inv * DVec3::new(x as f64 + 0.5 + self.x as f64, y as f64 + 0.5 + self.y as f64, 1.);
        if v.z.abs() < 1e-12 {
            return [0.; 4];
        }
        let (u, w) = (v.x / v.z, v.y / v.z);
        // Titik yang diproyeksikan dari belakang kamera dibuang.
        if s.front.dot(DVec3::new(u, w, 1.)) <= 1e-6 {
            return [0.; 4];
        }
        let b = &self.mips[s.lv];
        let k = b.scale as f64;
        let (u1, w1) = ((u * k - b.ox as f64) as f32, (w * k - b.oy as f64) as f32);
        let q = match self.filter { 0 => b.sample(u1, w1), 1 => b.get(u1.floor() as i32, w1.floor() as i32), _ => cubic(b, u1, w1) };
        match &self.shade {
            Some(mt) if q[3] > 0. => light(q, self.scene, mt, s.m.transform_point3(DVec3::new(u, w, 0.)), s.nrm, self.me),
            _ => q,
        }
    }
    /// Pembaca baris sampel pertama; hanya piksel yang berisi yang dilaporkan.
    fn sampler(&self) -> impl Fn(usize, &mut dyn FnMut(usize, Px)) + Sync + '_ {
        let ex = self.exact();
        move |y, f| {
            let s = &self.steps[0];
            if let Some((dx, dy)) = ex {
                let b = &self.mips[s.lv];
                let j = y as i32 + dy;
                if j < 0 || j >= b.h as i32 {
                    return;
                }
                let (a, z) = ((-dx).max(0), (b.w as i32 - dx).min(self.w as i32));
                let r = &b.px[j as usize * b.w..(j as usize + 1) * b.w];
                for x in a..z {
                    let q = r[(x + dx) as usize];
                    if q[3] > 0. || q[0] > 0. {
                        f(x as usize, q);
                    }
                }
                return;
            }
            for x in 0..self.w {
                let q = self.at(s, x, y);
                if q[3] > 0. || q[0] > 0. {
                    f(x, q);
                }
            }
        }
    }
    fn raster(&self) -> Buf {
        let mut o = Buf::at(self.w, self.h, self.x, self.y, self.scale);
        if self.steps.len() == 1 {
            let row = self.sampler();
            o.px.par_chunks_mut(self.w).enumerate().for_each(|(y, r)| row(y, &mut |x, q| r[x] = q));
            return o;
        }
        o.map(|x, y, _| {
            let mut a = [0f32; 4];
            for s in &self.steps {
                let q = self.at(s, x, y);
                for i in 0..4 {
                    a[i] += q[i];
                }
            }
            mul(a, self.weight)
        });
        o
    }
}
/// Setengah resolusi dengan offset yang tetap jatuh di piksel utuh.
fn half_aligned(b: &Buf) -> Buf {
    let (nx, ny) = (b.ox - b.ox.rem_euclid(2), b.oy - b.oy.rem_euclid(2));
    let mut n = if (nx, ny) != (b.ox, b.oy) { b.window(nx, ny, b.w + (b.ox - nx) as usize, b.h + (b.oy - ny) as usize).half() } else { b.half() };
    (n.ox, n.oy) = (nx / 2, ny / 2);
    n
}

impl<'r> Renderer<'r> {
    /// Hidupkan `sourceRectAtTime` untuk teks dan shape. Aman dipanggil berulang.
    pub fn enable_bounds() {
        let _ = bm_core::expr::BOUNDS.set(|p, comp, layer, t| {
            let (c, l) = (p.comp(comp)?, p.comp(comp)?.layer(layer)?);
            let g = |k: &str| l.root.child(k).map(|group| bm_core::eval::Params { proj: p, comp: c, layer: l, group, t });
            let d = match l.kind { LayerKind::Text => text::draws(&g("text")?, l.root.child("animators"))?, LayerKind::Shape => vector::shape_draws(&g("contents")?), _ => return None };
            let b = vector::bounds(&d)?;
            Some([b.left() as f64, b.top() as f64, b.width() as f64, b.height() as f64])
        });
    }
    /// Rata-rata warna (tidak premultiplied) di sekitar titik `p` pada layer, untuk `sampleImage`.
    pub fn sample_layer(&self, comp: u64, layer: u64, p: [f64; 2], r: [f64; 2], post: bool, t: f64) -> [f64; 4] {
        let Some((c, l)) = self.proj.comp(comp).and_then(|c| Some((c, c.layer(layer)?))) else { return [0.; 4] };
        let Some(b) = self.layer_content(c, l, t, 1., 0, if post { None } else { Some(0) }) else { return [0.; 4] };
        let g = |v: f64, r: f64, o: i32| (((v - r).floor() as i32).max(-100_000) - o, ((v + r).ceil() as i32).min(100_000) - o);
        let ((x0, x1), (y0, y1)) = (g(p[0], r[0].abs().min(400.), b.ox), g(p[1], r[1].abs().min(400.), b.oy));
        let (mut s, mut n) = ([0f64; 4], 0f64);
        for y in y0..y1.max(y0 + 1) { for x in x0..x1.max(x0 + 1) { let q = b.get(x, y); for i in 0..4 { s[i] += q[i] as f64 } n += 1. } }
        let a = s[3];
        if a <= 0. { [0.; 4] } else { [s[0] / a, s[1] / a, s[2] / a, a / n] }
    }
    pub fn new(proj: &'r Project, media: &'r dyn Media, cache: &'r ContentCache) -> Self {
        Self::enable_bounds();
        Renderer { proj, media, cache, motion_blur: true, guides: false, #[cfg(feature = "gpu")] gpu: None }
    }
    /// Pakai GPU bila tersedia dan sudah lolos pemeriksaan di mesin ini.
    pub fn with_gpu(mut self) -> Self {
        #[cfg(feature = "gpu")]
        {
            self.gpu = gpu::shared();
        }
        self
    }
    /// Frame RGBA8 siap tampil (`premul`) atau siap tulis ke berkas. GPU lebih dulu, CPU sebagai cadangan.
    pub fn frame_rgba8(&self, cid: u64, t: f64, scale: f32, bg: bool, premul: bool) -> (usize, usize, Vec<u8>) {
        #[cfg(feature = "gpu")]
        if let Some(r) = self.gpu.filter(|_| self.proj.color.plain()).and_then(|g| self.gpu_frame(g, cid, t, scale, bg, premul)) {
            return r;
        }
        let b = self.shown(cid, t, scale, bg);
        let v = if premul {
            let mut o = vec![0u8; b.px.len() * 4];
            o.par_chunks_exact_mut(4).zip(b.px.par_iter()).for_each(|(o, p)| (0..4).for_each(|k| o[k] = (p[k].clamp(0., 1.) * 255. + 0.5) as u8));
            o
        } else {
            b.to_rgba8()
        };
        (b.w, b.h, v)
    }
    /// Frame titik mengambang tanpa view transform, memakai GPU bila bisa.
    pub fn frame_f32(&self, cid: u64, t: f64, scale: f32, bg: bool) -> Buf {
        #[cfg(feature = "gpu")]
        if let Some(b) = self.gpu.and_then(|g| self.gpu_float(g, cid, t, scale)) {
            return self.backed(cid, b, bg);
        }
        self.frame(cid, t, scale, bg)
    }
    /// Seperti `frame_f32`, sudah melewati view transform proyek.
    pub fn shown(&self, cid: u64, t: f64, scale: f32, bg: bool) -> Buf {
        let mut b = self.frame_f32(cid, t, scale, bg);
        view::apply(&self.proj.color, &mut b);
        b
    }
    fn backed(&self, cid: u64, mut b: Buf, bg: bool) -> Buf {
        if let (true, Some(c)) = (bg, self.proj.comp(cid)) {
            let k = [c.bg[0] as f32, c.bg[1] as f32, c.bg[2] as f32, 1.];
            b.map(|_, _, p| view::lay(&self.proj.color, bm_core::Blend::Normal, k, p, 0.));
        }
        b
    }
    /// Frame komposisi pada resolusi `scale`; latar transparan bila `bg` salah.
    pub fn frame(&self, cid: u64, t: f64, scale: f32, bg: bool) -> Buf {
        let Some(c) = self.proj.comp(cid) else { return Buf::new(1, 1, 1.) };
        self.backed(cid, self.comp(c, t, scale, 0), bg)
    }
    pub fn params<'a>(&self, c: &'a Comp, l: &'a Layer, g: &'a Group, t: f64) -> Params<'a>
    where
        'r: 'a,
    {
        Params { proj: self.proj, comp: c, layer: l, group: g, t }
    }

    fn comp_size(c: &Comp, s: f32) -> (usize, usize) {
        (((c.w as f32 * s).round() as usize).max(1), ((c.h as f32 * s).round() as usize).max(1))
    }
    fn scene(&self, c: &Comp, t: f64, s: f32, depth: u32) -> Scene {
        let lights = self.lights(c, t);
        Scene { cam: camera_view(self.proj, c, t), cast: self.casters(c, t, s, &lights, depth), lights }
    }
    fn comp(&self, c: &Comp, t: f64, s: f32, depth: u32) -> Buf {
        let (w, h) = Self::comp_size(c, s);
        let mut canvas = Buf::new(w, h, s);
        if depth > MAX_DEPTH {
            return canvas;
        }
        if let Some(f) = bm_core::flat::flatten(self.proj, c, t) {
            return self.comp(&f, t, s, depth);
        }
        let sc = self.scene(c, t, s, depth);
        for r in self.order(c, t, s, &sc, depth) {
            if r.deep {
                self.space(&mut canvas, c, &r.layers, t, &sc, depth);
                continue;
            }
            for l in r.layers {
                self.draw(&mut canvas, c, l, t, &sc, depth);
            }
        }
        canvas
    }
    fn lights(&self, c: &Comp, t: f64) -> Vec<Light> {
        c.layers.iter().filter(|l| l.kind == LayerKind::Light && l.visible && l.active(t)).filter_map(|l| {
            let p = self.params(c, l, l.root.child("light")?, t);
            let m = layer_matrix(self.proj, c, l, t);
            let (k, col) = (p.f("intensity") / 100., p.c("color"));
            let cone = (p.n("cone") / 2.).to_radians();
            Some(Light {
                kind: p.i("type"),
                col: [col[0] * k, col[1] * k, col[2] * k],
                pos: m.transform_point3(DVec3::ZERO),
                dir: m.transform_vector3(DVec3::Z).normalize_or_zero(),
                cone: ((cone * (1. - p.n("feather") / 100.)).cos(), cone.cos()),
                radius: p.n("radius"),
                fall: [p.f("falloff"), p.f("f_radius"), p.f("f_dist")],
                shadow: (p.b("shadows") && p.i("type") != 0).then(|| (p.f("darkness") / 100., p.f("diffusion"))),
            })
        }).collect()
    }
    fn depth(&self, c: &Comp, l: &Layer, t: f64, sc: &Scene) -> f64 {
        let a = self.params(c, l, l.transform(), t).get("anchor").v3();
        let w = layer_matrix(self.proj, c, l, t).transform_point3(DVec3::from_array(a));
        sc.cam.view.transform_point3(w).z
    }
    /// Homografi bidang layer (piksel layer) → piksel kanvas.
    fn homography(&self, m: DMat4, l: &Layer, cam: &CameraView, s: f64) -> DMat3 {
        let k = if l.three_d {
            let v = cam.view * m;
            let (z, cx, cy) = (cam.zoom, cam.center[0], cam.center[1]);
            let f = |q: DVec4| DVec3::new(z * q.x + cx * q.z, z * q.y + cy * q.z, q.z);
            DMat3::from_cols(f(v.x_axis), f(v.y_axis), f(v.w_axis))
        } else {
            let f = |q: DVec4, w: f64| DVec3::new(q.x, q.y, w);
            DMat3::from_cols(f(m.x_axis, 0.), f(m.y_axis, 0.), f(m.w_axis, 1.))
        };
        DMat3::from_diagonal(DVec3::new(s, s, 1.)) * k
    }

    fn draw(&self, canvas: &mut Buf, c: &Comp, l: &Layer, t: f64, sc: &Scene, depth: u32) {
        let op = self.params(c, l, l.transform(), t).f("opacity") / 100.;
        let s = canvas.scale;
        if op <= 0. && l.blend != bm_core::Blend::StencilAlpha && l.blend != bm_core::Blend::StencilLuma {
            return;
        }
        if l.adjustment {
            return self.adjust(canvas, c, l, t, sc, depth, op);
        }
        if l.quality == 2 { return self.wire(canvas, c, l, t, sc) }
        use bm_core::Blend::*;
        let col = &self.proj.color;
        let full = matches!(l.blend, StencilAlpha | StencilLuma);
        let Some(plan) = self.plan(c, l, t, s, sc, (canvas.w, canvas.h), |k| self.layer_content(c, l, t, k, depth, None)) else { return };
        if l.matte.is_none() && !full && !l.keep && plan.steps.len() == 1 {
            // Jalur umum: ambil sampel dan tumpuk sekaligus, tanpa buffer perantara.
            let (m, seed, (px, py, pw, ph)) = (l.blend, l.id, (plan.x as usize, plan.y as usize, plan.w, plan.h));
            let row = plan.sampler();
            canvas.px.par_chunks_mut(canvas.w).skip(py).take(ph).enumerate().for_each(|(y, r)| {
                row(y, &mut |x, q: Px| {
                    let d = &mut r[px + x];
                    let q = mul(q, op);
                    *d = view::lay(col, m, *d, q, if m == Dissolve { bm_core::noise::rnd(seed, (y * 65_537 + x) as u64) as f32 } else { 0. });
                });
                debug_assert!(pw <= r.len());
            });
            return;
        }
        let mut img = plan.raster();
        if let Some(m) = l.matte {
            self.matte(&mut img, c, m, t, s, sc, depth, (canvas.w, canvas.h));
        }
        if full {
            // Stencil memengaruhi seluruh kanvas, termasuk di luar layer.
            let (ox, oy) = (img.ox, img.oy);
            let m = l.blend;
            canvas.map(|x, y, d| blend::blend(m, d, mul(img.get(x as i32 - ox, y as i32 - oy), op), 0.));
            return;
        }
        let (m, iw, ox, oy, w) = (l.blend, img.w, img.ox as usize, img.oy as usize, canvas.w);
        let seed = l.id;
        canvas.px.par_chunks_mut(w).skip(oy).zip(img.px.par_chunks(iw)).enumerate().for_each(|(y, (row, src))| {
            for (x, (d, q)) in row[ox..ox + iw].iter_mut().zip(src).enumerate() {
                let q = &if l.keep { mul(*q, d[3].clamp(0., 1.)) } else { *q };
                if q[3] > 0. || q[0] > 0. {
                    let r = if m == Dissolve { bm_core::noise::rnd(seed, (y * 65_537 + x) as u64) as f32 } else { 0. };
                    *d = view::lay(col, m, *d, mul(*q, op), r);
                }
            }
        });
    }

    /// Quality Wireframe: hanya kotak layer dengan diagonalnya.
    fn wire(&self, canvas: &mut Buf, c: &Comp, l: &Layer, t: f64, sc: &Scene) {
        let s = self.proj.layer_size(c, l);
        let h = self.homography(layer_matrix(self.proj, c, l, t), l, &sc.cam, canvas.scale as f64);
        let q: Vec<[f64; 2]> = [[0., 0.], [s[0], 0.], s, [0., s[1]]].iter().filter_map(|p| apply(h, *p)).collect();
        if q.len() < 4 { return }
        let g = |a: [f64; 2], b: [f64; 2], cv: &mut Buf| {
            let n = ((a[0] - b[0]).abs().max((a[1] - b[1]).abs()).ceil() as usize).clamp(1, 20_000);
            for i in 0..=n { let u = i as f64 / n as f64; let (x, y) = ((a[0] + (b[0] - a[0]) * u) as i64, (a[1] + (b[1] - a[1]) * u) as i64); if x >= 0 && y >= 0 && x < cv.w as i64 && y < cv.h as i64 { let w = cv.w; cv.px[y as usize * w + x as usize] = [0.75, 0.75, 0.75, 1.] } }
        };
        for i in 0..4 { g(q[i], q[(i + 1) % 4], canvas) }
        g(q[0], q[2], canvas);
        g(q[1], q[3], canvas);
    }
    #[allow(clippy::too_many_arguments)]
    fn matte(&self, img: &mut Buf, c: &Comp, m: bm_core::Matte, t: f64, s: f32, sc: &Scene, depth: u32, size: (usize, usize)) {
        let src = c.layer(m.layer).filter(|x| x.active(t)).and_then(|x| {
            let mut b = self.placed(c, x, t, s, sc, depth, size)?;
            let o = self.params(c, x, x.transform(), t).f("opacity") / 100.;
            b.px.par_iter_mut().for_each(|p| *p = mul(*p, o));
            Some(b)
        });
        let (ox, oy) = (img.ox, img.oy);
        img.map(|x, y, p| {
            let q = src.as_ref().map_or([0.; 4], |b| b.get(x as i32 + ox - b.ox, y as i32 + oy - b.oy));
            mul(p, match m.mode { MatteMode::Alpha => q[3], MatteMode::AlphaInv => 1. - q[3], MatteMode::Luma => luma(q).min(1.), MatteMode::LumaInv => 1. - luma(q).min(1.) })
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn adjust(&self, canvas: &mut Buf, c: &Comp, l: &Layer, t: f64, sc: &Scene, depth: u32, op: f32) {
        if !l.fx_on || !l.effects().any(|e| e.enabled) {
            return;
        }
        let Some(mut cov) = self.placed(c, l, t, canvas.scale, sc, depth, (canvas.w, canvas.h)) else { return };
        if let Some(m) = l.matte {
            self.matte(&mut cov, c, m, t, canvas.scale, sc, depth, (canvas.w, canvas.h));
        }
        let fx = self.effects(canvas.clone(), c, l, t, depth, 0..usize::MAX);
        let bm = l.blend;
        canvas.map(|x, y, d| {
            let k = cov.get(x as i32 - cov.ox, y as i32 - cov.oy)[3] * op;
            if k <= 0. {
                return d;
            }
            let q = fx.get(x as i32 - fx.ox, y as i32 - fx.oy);
            mix(d, if bm == bm_core::Blend::Normal { q } else { view::lay(&self.proj.color, bm, d, q, 0.) }, k)
        });
    }

    /// Semua yang dibutuhkan untuk menggambar layer ke kanvas: isi, matriks per sampel gerak, batas, dan bahan.
    #[allow(clippy::too_many_arguments)]
    fn plan<'a, I: Img>(&self, c: &Comp, l: &Layer, t: f64, s: f32, sc: &'a Scene, (cw, ch): (usize, usize), get: impl FnOnce(f32) -> Option<I>) -> Option<Plan<'a, I>> {
        let m = layer_matrix(self.proj, c, l, t);
        let h = self.homography(m, l, &sc.cam, s as f64);
        // Skala raster konten vektor mengikuti ukuran tampil di layar.
        let size = self.proj.layer_size(c, l);
        let vector = matches!(l.kind, LayerKind::Shape | LayerKind::Text);
        let a = if vector { [0., 0.] } else { [size[0] / 2., size[1] / 2.] };
        let want = if vector {
            let d = density(h, a).max(1e-3);
            // Dibulatkan ke 1/8 oktaf supaya cache terpakai selama animasi skala halus.
            (2f64.powf((d.log2() * 8.).ceil() / 8.) as f32).clamp(0.05, 8.)
        } else if s < 0.99 && matches!(l.kind, LayerKind::Item(i) if self.proj.footage(i).is_some_and(|f| f.kind == bm_core::FootageKind::Video)) {
            // Pratinjau: video cukup dibaca sebesar yang tampak di layar.
            let d = density(h, a) as f32 * 0.95;
            if d <= 0.25 { 0.25 } else if d <= 0.5 { 0.5 } else { 1. }
        } else {
            s
        };
        let mut src = get(want)?;
        if src.dim().w == 0 || src.dim().h == 0 {
            return None;
        }
        if let (Some((focus, ap)), true) = (sc.cam.dof, l.three_d) {
            let z = self.depth(c, l, t, sc);
            if z > 1. {
                // Lingkaran kabur dalam piksel layar, lalu dikembalikan ke piksel buffer.
                let r = (ap * (z - focus).abs() / z * 0.5) as f32 * s;
                let k = r * src.dim().scale / density(h, a).max(1e-3) as f32;
                if k > 0.3 {
                    src = src.defocus(k.min(200.), sc.cam.iris);
                }
            }
        }
        let mut hs = vec![h];
        let mut ms = vec![m];
        if self.motion_blur && c.motion_blur && l.motion_blur {
            let sh = c.shutter / 360. / c.fps;
            let at = |f: f64| {
                let tt = t + (f - 0.5) * sh + c.phase / 360. / c.fps;
                let m = layer_matrix(self.proj, c, l, tt);
                let cam = if l.three_d { camera_view(self.proj, c, tt) } else { sc.cam };
                (self.homography(m, l, &cam, s as f64), m)
            };
            let corners = corners(src.dim());
            let mv = [0., 0.5].iter().map(|f| {
                let (p, q) = (at(*f).0, at(f + 0.5).0);
                corners.iter().map(|k| match (apply(p, *k), apply(q, *k)) { (Some(a), Some(b)) => (a[0] - b[0]).hypot(a[1] - b[1]), _ => 0. }).fold(0., f64::max)
            }).sum::<f64>();
            if mv > 0.4 {
                let n = ((mv / 1.5).ceil() as usize).clamp(3, (c.mb_samples.max(2) as usize) * 4);
                (hs, ms) = (0..n).map(|i| at((i as f64 + 0.5) / n as f64)).unzip();
            }
        }
        // Batas gabungan semua sampel.
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for h in &hs {
            for k in corners(src.dim()) {
                match apply(*h, k) {
                    Some(q) => {
                        x0 = x0.min(q[0]);
                        y0 = y0.min(q[1]);
                        x1 = x1.max(q[0]);
                        y1 = y1.max(q[1]);
                    }
                    // Sebagian layer di belakang kamera: pakai seluruh kanvas.
                    None => (x0, y0, x1, y1) = (0., 0., cw as f64, ch as f64),
                }
            }
        }
        let (x0, y0) = ((x0 - 1.).floor().max(0.), (y0 - 1.).floor().max(0.));
        let (x1, y1) = ((x1 + 1.).ceil().min(cw as f64), (y1 + 1.).ceil().min(ch as f64));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let lit = l.three_d && !sc.lights.is_empty();
        let mat = l.root.child("material").map(|g| self.params(c, l, g, t)).filter(|p| lit && p.b("lights"));
        let shade = mat.map(|p| Material { amb: p.f("ambient") / 100., dif: p.f("diffuse") / 100., spec: p.f("specular") / 100., shin: p.f("shininess") });
        // Tingkat resolusi dibuat sekali lalu dipakai bersama semua sampel gerak.
        let mut mips = vec![src];
        let steps: Vec<Step> = hs.iter().zip(&ms).filter_map(|(h, m)| {
            let inv = h.inverse();
            if !inv.is_finite() {
                return None;
            }
            // Turunkan resolusi sumber bila tampil jauh lebih kecil (hindari alias).
            let (mut n, mut d) = (0, density(*h, a) / mips[0].dim().scale as f64);
            while d < 0.6 && l.quality != 1 && mips[n].dim().w.min(mips[n].dim().h) > 2 {
                if n + 1 == mips.len() {
                    mips.push(mips[n].half(self));
                }
                n += 1;
                d *= 2.;
            }
            let nrm = m.transform_vector3(DVec3::X).cross(m.transform_vector3(DVec3::Y)).normalize_or_zero();
            Some(Step { inv, front: h.row(2), m: *m, nrm, lv: n })
        }).collect();
        if steps.is_empty() {
            return None;
        }
        Some(Plan { x: x0 as i32, y: y0 as i32, w: (x1 - x0) as usize, h: (y1 - y0) as usize, scale: s, weight: 1. / hs.len() as f32, steps, mips, shade, scene: sc, me: l.root.child("material").filter(|g| self.params(c, l, g, t).b("accept")).map(|_| l.id), filter: if l.quality == 1 { 1 } else if l.bicubic { 2 } else { 0 } })
    }
    /// Layer yang sudah ditransformasi ke ruang kanvas, terpotong ke batas kanvas.
    fn placed(&self, c: &Comp, l: &Layer, t: f64, s: f32, sc: &Scene, depth: u32, size: (usize, usize)) -> Option<Buf> {
        if let Some(m) = self.model_of(c, l, t, s, depth) {
            return Some(self.model_layer(c, l, &m, t, s, sc, size)?.0);
        }
        Some(self.plan(c, l, t, s, sc, size, |k| self.layer_content(c, l, t, k, depth, None))?.raster())
    }

    /// Nilai yang menentukan isi layer pada `t`; `None` bila tidak aman di-cache.
    fn fingerprint(&self, c: &Comp, l: &Layer, t: f64, s: f32, fx: usize) -> Option<u64> {
        let mut h = Hasher(l.id);
        h.u(fx as u64);
        h.u(s.to_bits() as u64);
        h.u(l.fx_on as u64);
        match &l.kind {
            LayerKind::Item(i) => match &self.proj.item(*i)?.kind {
                ItemKind::Footage(f) => {
                    h.s(&f.path);
                    if let bm_core::FootageKind::Psd { layer } = f.kind {
                        h.u(layer.map_or(0, |l| l as u64 + 1));
                    }
                    if f.dur > 0. && l.frame_blend != FrameBlend::Off {
                        h.u(l.frame_blend as u64);
                        h.u(self.source_time(c, l, t).to_bits());
                        h.u(self.source_time(c, l, t + 1. / c.fps).to_bits());
                    } else if f.dur > 0. {
                        h.u((self.source_time(c, l, t) * f.fps.max(1.) + 1e-3).floor() as i64 as u64);
                    }
                }
                _ => return None,
            },
            _ => h.u(1),
        }
        if l.adjustment {
            return None;
        }
        for g in l.root.groups().filter(|g| matches!(g.kind.as_str(), "source" | "contents" | "text" | "animators" | "masks")) {
            self.hash_group(c, l, g, t, &mut h)?;
        }
        for g in l.effects().take(fx) {
            self.hash_group(c, l, g, t, &mut h)?;
        }
        Some(h.0)
    }
    fn hash_group(&self, c: &Comp, l: &Layer, g: &Group, t: f64, h: &mut Hasher) -> Option<()> {
        h.s(&g.kind);
        h.u(g.enabled as u64);
        if !g.enabled {
            return Some(());
        }
        // Matte dari layer lain bisa berubah tanpa nilai efek ini berubah.
        if g.kind == "opt.mask" && g.prop("matte").is_some_and(|p| p.value.num() > 0.) { return None }
        if fx::time_dependent(&g.kind) && l.fx_on {
            return None;
        }
        if g.kind == "shape.wiggle" || (g.kind == "animator" && g.prop("wiggle").is_some_and(|p| p.animated() || p.expr.is_some() || p.value.num() > 0.)) {
            h.u(l.local(t).to_bits());
        }
        // Huruf acak dan kursor berkedip berubah sendiri seiring waktu.
        if g.kind == "text" && ["scramble", "cursor"].iter().any(|k| g.prop(k).is_some_and(|p| p.animated() || p.expr.is_some() || p.value.num() > 0.)) { h.u(l.local(t).to_bits()) }
        for n in &g.items {
            match n {
                bm_core::Node::Prop(p) => h.v(&bm_core::eval_prop(self.proj, c, l, p, t)),
                bm_core::Node::Group(x) => self.hash_group(c, l, x, t, h)?,
            }
        }
        Some(())
    }
    /// Waktu sumber footage/komposisi, termasuk time remap.
    pub fn source_time(&self, c: &Comp, l: &Layer, t: f64) -> f64 {
        if l.remap {
            if let Some(g) = l.root.child("remap") {
                return self.params(c, l, g, t).n("time");
            }
        }
        let lt = l.local(t);
        if l.stretch < 0. {
            // Mundur: waktu lokal negatif dihitung dari ujung sumber.
            if let LayerKind::Item(i) = l.kind {
                return self.proj.item_size(i).map_or(lt, |s| s.1 + lt);
            }
        }
        lt
    }

    /// Isi layer dalam ruang layer: sumber → mask → efek. `until` membatasi jumlah efek.
    pub fn layer_content(&self, c: &Comp, l: &Layer, mut t: f64, s: f32, depth: u32, until: Option<usize>) -> Option<Arc<Buf>> {
        if depth > MAX_DEPTH {
            return None;
        }
        t = self.posterized(c, l, t);
        let all = l.effects().count();
        let key = if until.is_none() { self.fingerprint(c, l, t, s, all) } else { None };
        if let Some(b) = key.and_then(|k| self.cache.get(k)) {
            return Some(b);
        }
        // Bila hanya efek belakang yang berubah tiap frame, bagian depannya tetap di-cache.
        let head = if key.is_none() && until.is_none() && l.fx_on && !l.adjustment { l.effects().position(|e| e.enabled && fx::time_dependent(&e.kind)).unwrap_or(0) } else { 0 };
        let hkey = if head > 0 { self.fingerprint(c, l, t, s, head) } else { None };
        if let Some(b) = hkey.and_then(|k| self.cache.get(k)) {
            return Some(Arc::new(self.effects((*b).clone(), c, l, t, depth, head..all)));
        }
        let clock = timing::start().filter(|_| until.is_none());
        let mut b = self.source(c, l, t, s, depth)?;
        if l.masks().any(|m| m.enabled) {
            b = Arc::new(self.masks((*b).clone(), c, l, t));
        }
        if l.fx_on && !l.adjustment && l.effects().any(|e| e.enabled && !e.kind.ends_with("ctl")) {
            let src = Arc::try_unwrap(b).unwrap_or_else(|b| (*b).clone());
            if let Some(k) = hkey {
                let h = Arc::new(self.effects(src, c, l, t, depth, 0..head));
                self.cache.put(k, h.clone());
                let b = Arc::new(self.effects((*h).clone(), c, l, t, depth, head..all));
                timing::stop(clock, l.id, None);
                return Some(b);
            }
            b = Arc::new(self.effects(src, c, l, t, depth, 0..until.unwrap_or(all)));
        }
        timing::stop(clock, l.id, None);
        if let Some(k) = key {
            // Footage tanpa olahan sudah di-cache oleh modul media.
            if !matches!(l.kind, LayerKind::Item(_)) || l.masks().next().is_some() || l.effects().next().is_some() {
                self.cache.put(k, b.clone());
            }
        }
        Some(b)
    }
    /// Waktu di dalam komposisi bersarang; `None` di luar durasinya.
    fn nested_time(&self, c: &Comp, l: &Layer, x: &Comp, t: f64) -> Option<f64> {
        let mut st = self.source_time(c, l, t);
        if x.keep_fps { st = ((st * x.fps + 1e-3).floor() + 1e-6) / x.fps }
        // Tepat di ujung durasi tetap menampilkan frame terakhir.
        (-1e-6..x.dur + 1e-6).contains(&st).then(|| st.min(x.dur - 0.5 / x.fps).max(0.))
    }
    fn posterized(&self, c: &Comp, l: &Layer, t: f64) -> f64 {
        match fx::posterize_fps(l, |g| self.params(c, l, g, t).n("fps")).filter(|_| l.fx_on) {
            Some(f) => l.to_comp((l.local(t) * f.max(0.1) + 1e-6).floor() / f.max(0.1)),
            None => t,
        }
    }
    /// Footage pada waktu pecahan: campuran atau gerak antara dua frame sumber.
    fn retimed(&self, c: &Comp, l: &Layer, f: &Footage, t: f64, st: f64, s: f32) -> Option<Arc<Buf>> {
        let last = (f.dur * f.fps).round().max(1.) as i64 - 1;
        let get = |i: i64| self.media.frame_small(f, i.clamp(0, last) as f64 / f.fps + 1e-6, s);
        let pos = (st * f.fps).max(0.);
        // Banyaknya frame sumber yang terlewati dalam satu frame komposisi.
        let step = (self.source_time(c, l, t + 1. / c.fps) - st) * f.fps;
        if step.abs() > 1.5 {
            let (a, z) = if step > 0. { (pos, pos + step) } else { (pos + step, pos) };
            let v: Vec<_> = (a.floor() as i64..=(z.ceil() as i64 - 1).min(a.floor() as i64 + 31)).filter(|i| (0..=last).contains(i)).filter_map(|i| Some((get(i)?, ((i + 1) as f64).min(z) as f32 - (i as f64).max(a) as f32))).filter(|x| x.1 > 1e-3).collect();
            return if v.is_empty() { get(pos as i64) } else { retime::blend(&v).map(Arc::new) };
        }
        let (i, u) = ((pos + 1e-4).floor() as i64, (pos - (pos + 1e-4).floor()).max(0.) as f32);
        let a = get(i)?;
        if u < 0.02 || i >= last {
            return Some(a);
        }
        let b = get(i + 1)?;
        if u > 0.98 {
            return Some(b);
        }
        Some(Arc::new(if l.frame_blend == FrameBlend::Motion { retime::between(&self.cache.flows, &a, &b, u) } else { retime::blend(&[(a, 1. - u), (b, u)])? }))
    }
    /// Isi layer sebelum mask dan efek.
    fn source(&self, c: &Comp, l: &Layer, t: f64, s: f32, depth: u32) -> Option<Arc<Buf>> {
        let grp = |k: &str| l.root.child(k).map(|g| self.params(c, l, g, t));
        Some(match &l.kind {
            LayerKind::Item(i) => match &self.proj.item(*i)?.kind {
                ItemKind::Footage(f) => {
                    let st = self.source_time(c, l, t);
                    if f.dur > 0. && !(-1e-6..f.dur + 1e-6).contains(&st) {
                        return None;
                    }
                    if l.frame_blend != FrameBlend::Off && f.fps > 0. {
                        self.retimed(c, l, f, t, st, s)?
                    } else {
                        self.media.frame_small(f, st.max(0.), s)?
                    }
                }
                ItemKind::Comp(x) => {
                    let own = bm_core::essential::apply(self.proj, c, l, x, t);
                    let x = own.as_ref().unwrap_or(x);
                    let st = self.nested_time(c, l, x, t)?;
                    if let Some((p, true, at)) = &x.proxy {
                        let f = Footage { path: p.clone(), kind: bm_core::FootageKind::Video, w: x.w, h: x.h, fps: x.fps, dur: x.dur, has_audio: false, rate: 1., loops: 1, proxy: Some((p.clone(), true)), interp: Default::default() };
                        if st >= *at { if let Some(b) = self.media.frame_small(&f, st - at, 1.) { return Some(b) } }
                    }
                    Arc::new(self.comp(x, st, if x.keep_res { 1. } else { s }, depth + 1))
                }
                ItemKind::Folder => return None,
            },
            LayerKind::Solid => {
                let g = grp("source")?;
                let (z, k) = (g.v2("size"), if l.adjustment { [1.; 4] } else { g.c("color") });
                let (w, h) = ((z[0] as f32 * s).round().clamp(1., 16_000.) as usize, (z[1] as f32 * s).round().clamp(1., 16_000.) as usize);
                let mut b = Buf::new(w, h, s);
                b.px.fill(buf::premul(k, 1.));
                Arc::new(b)
            }
            LayerKind::Shape => Arc::new(vector::raster(&vector::shape_draws(&grp("contents")?), s)?),
            LayerKind::Text => Arc::new(text::render(&grp("text")?, l.root.child("animators"), s)?),
            _ => return None,
        })
    }
    fn effects(&self, mut b: Buf, c: &Comp, l: &Layer, t: f64, depth: u32, which: std::ops::Range<usize>) -> Buf {
        let size = self.proj.layer_size(c, l);
        // Teks dan shape berpusat di titik nol; efek melihatnya di tengah bidang seukuran komposisi.
        let off = if matches!(l.kind, LayerKind::Shape | LayerKind::Text) { [size[0] / 2., size[1] / 2.].map(|v| (v as f32 * b.scale).round() as i32) } else { [0; 2] };
        b.ox += off[0];
        b.oy += off[1];
        for (i, g) in l.effects().enumerate() {
            if !which.contains(&i) {
                continue;
            }
            if g.enabled && b.w > 0 && b.h > 0 {
                let clock = timing::start();
                b = fx::apply(b, &self.params(c, l, g, t), &fx::Ctx { r: self, comp: c, layer: l, t, size, depth, index: i });
                timing::stop(clock, l.id, Some(g.uid));
            }
        }
        b.ox -= off[0];
        b.oy -= off[1];
        b
    }
    fn masks(&self, mut b: Buf, c: &Comp, l: &Layer, t: f64) -> Buf {
        if let Some(a) = self.mask_alpha(Dim::of(&b), c, l, t) {
            b.px.par_iter_mut().zip(a).for_each(|(p, a)| *p = mul(*p, a));
        }
        b
    }
    /// Cakupan satu mask (urutan ke-`i`) untuk rujukan mask sebuah efek; mode None pun dihitung.
    pub(crate) fn one_mask(&self, mut b: Dim, cx: &fx::Ctx, i: usize) -> Option<Vec<f32>> {
        let mut l = cx.layer.clone();
        let g = l.root.child_mut("masks")?;
        let mut m = g.items.iter().filter_map(|n| match n { bm_core::Node::Group(g) => Some(g.clone()), _ => None }).nth(i)?;
        m.enabled = true;
        m.prop_mut("mode")?.value = bm_core::Value::Num(0.);
        m.prop_mut("mode")?.keys.clear();
        g.items = vec![bm_core::Node::Group(m)];
        // Efek pada teks dan shape melihat gambar yang sudah digeser ke tengah bidang.
        if matches!(l.kind, LayerKind::Shape | LayerKind::Text) { for (o, z) in [(&mut b.ox, cx.size[0]), (&mut b.oy, cx.size[1])] { *o -= (z as f32 / 2. * b.scale).round() as i32 } }
        self.mask_alpha(b, cx.comp, &l, cx.t)
    }
    /// Cakupan gabungan semua mask pada bidang `b`.
    fn mask_alpha(&self, b: Dim, c: &Comp, l: &Layer, t: f64) -> Option<Vec<f32>> {
        let mut acc: Option<Vec<f32>> = None;
        for g in l.masks().filter(|g| g.enabled) {
            let p = self.params(c, l, g, t);
            let mode = p.i("mode");
            let Value::Path(path) = p.get("path") else { continue };
            if mode == 4 || path.pts.len() < 2 {
                continue;
            }
            let path = bm_core::BPath { closed: true, ..path };
            let mask = path.clone();
            let s = b.scale;
            let (fe, ex, op, inv) = (p.f("feather") * s, p.f("expansion"), p.f("opacity") / 100., p.b("invert"));
            let mut m = Buf::at(b.w, b.h, b.ox, b.oy, b.scale);
            if let Some(sk) = vector::to_skia(&[path]) {
                let clip = [b.ox, b.oy, b.ox + b.w as i32, b.oy + b.h as i32];
                let tf = Transform::from_scale(s, s);
                let mut put = |cov: Option<(i32, i32, tiny_skia::Mask)>, add: bool| {
                    let Some((x, y, k)) = cov else { return };
                    let (w, d) = (k.width() as usize, k.data());
                    for j in 0..k.height() as usize {
                        let r = (j + (y - b.oy) as usize) * b.w + (x - b.ox) as usize;
                        for i in 0..w {
                            let v = d[j * w + i] as f32 / 255.;
                            let q = &mut m.px[r + i][3];
                            *q = if add { q.max(v) } else { q.min(1. - v) };
                        }
                    }
                };
                put(vector::coverage(&sk, FillRule::Winding, tf, Some(clip)), true);
                if ex.abs() > 0.01 {
                    let st = Stroke { width: ex.abs() * 2., line_join: LineJoin::Round, ..Default::default() };
                    if let Some(o) = vector::stroke(&sk, &st) {
                        put(vector::coverage(&o, FillRule::Winding, tf, Some(clip)), ex > 0.);
                    }
                }
            }
            if let Value::Path(f) = p.get("edge") { if !f.pts.is_empty() { edge_feather(&mut m, &bm_core::edge::Edge::new(&mask, &f)) } }
            let fy = p.f("feather_y"); let fy = if fy < 0. { fe } else { fy * s };
            if fe > 0.1 || fy > 0.1 {
                m = buf::gauss(&m, fe / 2., fy / 2., true);
            }
            let val = |i: usize| (if inv { 1. - m.px[i][3] } else { m.px[i][3] }) * op;
            // Mask pertama bertipe Subtract mulai dari layer penuh.
            let a = acc.get_or_insert_with(|| vec![if mode == 0 || mode == 5 { 0. } else { 1. }; b.w * b.h]);
            a.par_iter_mut().enumerate().for_each(|(i, a)| {
                let v = val(i);
                *a = match mode { 0 => *a + v - *a * v, 1 => *a * (1. - v), 2 => *a * v, 5 => a.max(v), 6 => a.min(v), _ => (*a - v).abs() };
            });
        }
        acc
    }

    // ---------- Audio ----------
    /// Campuran audio komposisi mulai `t0`, stereo.
    pub fn audio(&self, cid: u64, t0: f64, n: usize, rate: u32) -> Vec<[f32; 2]> {
        self.proj.comp(cid).map_or(vec![[0.; 2]; n], |c| self.comp_audio(c, t0, n, rate, 0))
    }
    fn comp_audio(&self, c: &Comp, t0: f64, n: usize, rate: u32, depth: u32) -> Vec<[f32; 2]> {
        let mut out = vec![[0f32; 2]; n];
        if depth > MAX_DEPTH {
            return out;
        }
        let solo = c.layers.iter().any(|l| l.solo);
        for l in c.layers.iter().filter(|l| l.audio && (!solo || l.solo)) {
            for (o, v) in out.iter_mut().zip(self.layer_audio(c, l, t0, n, rate, depth)) {
                o[0] += v[0];
                o[1] += v[1];
            }
        }
        out
    }
    pub fn layer_audio(&self, c: &Comp, l: &Layer, t0: f64, n: usize, rate: u32, depth: u32) -> Vec<[f32; 2]> {
        let chain = fx2::audio_chain(l);
        if !chain.is_empty() {
            // Gema bergantung pada suara sebelumnya, jadi potongan dihitung dari sedikit lebih awal.
            let r = rate as f64;
            let end = t0 + n as f64 / r;
            let need: f64 = chain.iter().map(|g| fx2::tail(&self.params(c, l, g, t0)).max(fx2::tail(&self.params(c, l, g, end)))).sum();
            let pre = ((need.min((t0 - l.tin).max(0.)) * r).ceil() as usize).min(rate as usize * 24);
            let t1 = t0 - pre as f64 / r;
            let mut v = self.layer_sound(c, l, t1, n + pre, rate, depth);
            for g in chain {
                fx2::audio(&mut v, rate, |k| self.params(c, l, g, t1 + k as f64 / r));
            }
            v.drain(..pre);
            self.level(&mut v, c, l, t0, rate);
            return v;
        }
        let mut v = self.layer_sound(c, l, t0, n, rate, depth);
        self.level(&mut v, c, l, t0, rate);
        v
    }
    /// Suara sumber layer sebelum efek dan volume.
    fn layer_sound(&self, c: &Comp, l: &Layer, t0: f64, n: usize, rate: u32, depth: u32) -> Vec<[f32; 2]> {
        let mut out = vec![[0f32; 2]; n];
        let LayerKind::Item(i) = l.kind else { return out };
        let r = rate as f64;
        let (a, z) = ((((l.tin - t0) * r).ceil().max(0.) as usize).min(n), (((l.tout - t0) * r).ceil().max(0.) as usize).min(n));
        if a >= z {
            return out;
        }
        // Backwards: suara dibaca dari ujung layer ke awalnya.
        let back = l.fx_on && l.effects().any(|g| g.enabled && g.kind == "fx.a_back");
        let at = |k: usize| { let t = t0 + k as f64 / r; self.source_time(c, l, if back { l.tin + l.tout - t } else { t }) };
        // Waktu sumber dianggap linear dalam blok kecil supaya time remap tetap akurat.
        const B: usize = 512;
        match self.proj.item(i).map(|x| &x.kind) {
            Some(ItemKind::Footage(f)) if f.has_audio => {
                let Some(au) = self.media.audio(f) else { return out };
                for s in (a..z).step_by(B) {
                    let e = (s + B).min(z);
                    let (u, v) = (at(s), at(e));
                    for k in s..e {
                        let mut x = u + (v - u) * (k - s) as f64 / (e - s) as f64;
                        // Interpret Footage: ulangan dan kecepatan berlaku juga untuk suaranya.
                        if f.loops > 1 && x >= 0. && x < f.dur { x %= f.dur / f.loops as f64 }
                        let x = x * f.rate * au.rate as f64;
                        if x < 0. {
                            continue;
                        }
                        let (j, fr) = (x as usize, x.fract() as f32);
                        if let (Some(p), Some(q)) = (au.data.get(j), au.data.get(j + 1)) {
                            out[k] = [p[0] + (q[0] - p[0]) * fr, p[1] + (q[1] - p[1]) * fr];
                        }
                    }
                }
            }
            Some(ItemKind::Comp(x)) if !l.remap && (l.stretch - 100.).abs() < 1e-6 => {
                let mut v = self.comp_audio(x, if back { at(z - 1) } else { at(a) }, z - a, rate, depth + 1);
                if back { v.reverse() }
                out[a..z].copy_from_slice(&v);
            }
            _ => return out,
        }
        out
    }
    /// Volume dan pan; di luar rentang layer hening, termasuk ekor gema.
    fn level(&self, out: &mut [[f32; 2]], c: &Comp, l: &Layer, t0: f64, rate: u32) {
        const B: usize = 512;
        let (n, r) = (out.len(), rate as f64);
        let (a, z) = ((((l.tin - t0) * r).ceil().max(0.) as usize).min(n), (((l.tout - t0) * r).ceil().max(0.) as usize).min(n));
        out[..a].fill([0.; 2]);
        out[z.max(a)..].fill([0.; 2]);
        if let Some(g) = l.root.child("audio") {
            for s in (a..z).step_by(B) {
                let e = (s + B).min(z);
                let g = |k: usize| {
                    let p = self.params(c, l, g, t0 + k as f64 / r);
                    let (v, pan) = (p.f("level"), p.f("pan") / 100.);
                    let v = if v <= -95.9 { 0. } else { 10f32.powf(v / 20.) };
                    [v * (1. - pan).min(1.), v * (1. + pan).min(1.)]
                };
                let (p, q) = (g(s), g(e));
                for (k, o) in out[s..e].iter_mut().enumerate() {
                    let f = k as f32 / (e - s) as f32;
                    o[0] *= p[0] + (q[0] - p[0]) * f;
                    o[1] *= p[1] + (q[1] - p[1]) * f;
                }
            }
        }
    }
}

/// Cahaya sebagai deretan angka untuk shader.
#[cfg(feature = "gpu")]
fn light_params(l: &Light) -> [f32; 14] {
    [l.kind as f32, l.col[0], l.col[1], l.col[2], l.pos.x as f32, l.pos.y as f32, l.pos.z as f32, l.dir.x as f32, l.dir.y as f32, l.dir.z as f32, l.cone.0.max(l.cone.1 + 1e-4) as f32, l.cone.1 as f32, l.radius as f32, 0.]
}
struct Material {
    amb: f32,
    dif: f32,
    spec: f32,
    shin: f32,
}
fn light(q: Px, sc: &Scene, m: &Material, w: DVec3, n: DVec3, me: Option<u64>) -> Px {
    let (mut d, mut sp) = ([0f32; 3], [0f32; 3]);
    let v = (sc.cam.pos - w).normalize_or_zero();
    // Layer dua sisi: normal selalu menghadap kamera.
    let n = if n.dot(v) < 0. { -n } else { n };
    for l in &sc.lights {
        if l.kind == 0 {
            (0..3).for_each(|i| d[i] += l.col[i] * m.amb);
            continue;
        }
        let (u, k) = l.reach(w);
        let df = u.dot(n).max(0.) as f32 * m.dif * k;
        let hf = (u + v).normalize_or_zero().dot(n).max(0.) as f32;
        let s = if m.spec > 0. { hf.powf(m.shin * 2.) * m.spec * k } else { 0. };
        let vis = match (&sc.cast, me) { (Some(c), Some(id)) if df + s > 0. => c.visible(l, w, n, id), _ => [1.; 3] };
        for i in 0..3 {
            d[i] += l.col[i] * df * vis[i];
            sp[i] += l.col[i] * s * vis[i];
        }
    }
    [(q[0] * d[0] + sp[0] * q[3]).clamp(0., q[3].max(1.)), (q[1] * d[1] + sp[1] * q[3]).clamp(0., q[3].max(1.)), (q[2] * d[2] + sp[2] * q[3]).clamp(0., q[3].max(1.)), q[3]]
}
/// Kabur lensa dengan bentuk bukaan dan sorotan yang membentuk cakram.
fn lens(b: &Buf, r: f32, q: [f32; 8]) -> Buf {
    use std::f32::consts::TAU;
    let [sides, rot, round, asp, fringe, gain, th, sat] = q;
    let r = r.min(120.);
    let cnt = ((r * r * 1.1) as usize).clamp(40, 360);
    let (ax, ay) = (asp.max(0.1).sqrt(), 1. / asp.max(0.1).sqrt());
    let (rs, rc) = rot.to_radians().sin_cos();
    let pts: Vec<(i32, i32, f32)> = (0..cnt).map(|i| {
        let (d, a) = (((i as f32 + 0.5) / cnt as f32).sqrt(), i as f32 * 2.399_963);
        let w = TAU / sides.max(3.);
        let k = (w / 2.).cos() / ((a.rem_euclid(w)) - w / 2.).cos();
        let k = k + (1. - k) * round;
        let (x, y) = (a.sin() * d * r * k * ax, -a.cos() * d * r * k * ay);
        // Diffraction Fringe menebalkan tepi cakram.
        ((x * rc - y * rs).round() as i32, (x * rs + y * rc).round() as i32, 1. + fringe * 4. * buf::smooth(0.75, 1., d))
    }).collect();
    b.gen(|x, y| {
        let (x, y) = (x as i32, y as i32);
        let (mut a, mut n) = ([0f32; 4], 0f32);
        for (dx, dy, w) in &pts {
            let p = b.get(x + dx, y + dy);
            let hot = if gain > 0. { buf::smooth(th - 0.02, (th + 0.05).max(th), buf::luma(p)) * gain * 12. } else { 0. };
            let w = w * (1. + hot);
            let p = if hot > 0. && sat > 0. { let l = buf::luma(p); [l + (p[0] - l) * (1. + sat), l + (p[1] - l) * (1. + sat), l + (p[2] - l) * (1. + sat), p[3]] } else { p };
            for c in 0..4 { a[c] += p[c].max(0.) * w }
            n += w;
        }
        buf::mul(a, 1. / n)
    })
}
fn corners(b: Dim) -> [[f64; 2]; 4] {
    let s = b.scale as f64;
    let (x0, y0, x1, y1) = (b.ox as f64 / s, b.oy as f64 / s, (b.ox + b.w as i32) as f64 / s, (b.oy + b.h as i32) as f64 / s);
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}
fn apply(h: DMat3, p: [f64; 2]) -> Option<[f64; 2]> {
    let v = h * DVec3::new(p[0], p[1], 1.);
    (v.z > 1e-3).then(|| (v.xy() / v.z).to_array())
}
use glam::Vec3Swizzles;
/// Piksel kanvas per piksel layer di sekitar titik `p`.
fn density(h: DMat3, p: [f64; 2]) -> f64 {
    let (Some(o), Some(a), Some(b)) = (apply(h, p), apply(h, [p[0] + 1., p[1]]), apply(h, [p[0], p[1] + 1.])) else { return 1. };
    (a[0] - o[0]).hypot(a[1] - o[1]).max((b[0] - o[0]).hypot(b[1] - o[1]))
}

/// Semua id item yang dibutuhkan sebuah komposisi.
pub fn dependencies(p: &Project, cid: u64) -> Vec<u64> {
    let mut out = vec![cid];
    let mut i = 0;
    while i < out.len() {
        if let Some(c) = p.comp(out[i]) {
            for l in &c.layers {
                if let LayerKind::Item(x) = l.kind {
                    if !out.contains(&x) {
                        out.push(x);
                    }
                }
            }
        }
        i += 1;
    }
    out
}

/// Lebar feather yang berbeda di sepanjang tepi: `m` berisi cakupan mask di kanal alpha.
fn edge_feather(m: &mut Buf, e: &bm_core::edge::Edge) {
    let (s, w) = (m.scale as f64, m.w);
    let (ox, oy) = (m.ox as f64, m.oy as f64);
    let r = e.pts.iter().map(|p| p[1].abs()).fold(0., f64::max);
    if r < 0.05 { return }
    // Kotak per potong tepi supaya piksel yang jauh langsung dilewati.
    let parts: Vec<([f64; 4], bm_core::edge::Edge)> = e.line.windows(2).collect::<Vec<_>>().chunks(12).map(|c| {
        let line: Vec<([f64; 2], f64)> = c.iter().map(|w| w[0]).chain(c.last().map(|w| w[1])).collect();
        let b = line.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, q| [b[0].min(q.0[0]), b[1].min(q.0[1]), b[2].max(q.0[0]), b[3].max(q.0[1])]);
        (b, e.part(line))
    }).collect();
    m.px.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let qy = (y as f64 + 0.5 + oy) / s;
        let near: Vec<&([f64; 4], bm_core::edge::Edge)> = parts.iter().filter(|p| qy > p.0[1] - r && qy < p.0[3] + r).collect();
        if near.is_empty() { return }
        for (x, px) in row.iter_mut().enumerate() {
            let q = [(x as f64 + 0.5 + ox) / s, qy];
            let mut best = (r, 0.);
            for (b, e) in &near {
                let (dx, dy) = ((b[0] - q[0]).max(q[0] - b[2]).max(0.), (b[1] - q[1]).max(q[1] - b[3]).max(0.));
                if dx * dx + dy * dy >= best.0 * best.0 { continue }
                let n = e.near(q);
                if n.0 < best.0 { best = n }
            }
            if best.0 >= r { continue }
            let k = e.radius(best.1);
            let inside = px[3] > 0.5;
            let t = if k > 0. && !inside { 1. - (best.0 / k).min(1.) } else if k < 0. && inside { (best.0 / -k).min(1.) } else { continue };
            let t = (t * t * (3. - 2. * t)) as f32;
            px[3] = if inside { t.min(px[3]) } else { t.max(px[3]) };
        }
    });
}
