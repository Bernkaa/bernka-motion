//! Model 3D: geometri, bahan, animasi, dan struktur pencarian sinar.
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};

#[derive(Clone, Copy, Debug)]
pub struct Vert {
    pub p: Vec3,
    pub n: Vec3,
    pub uv: Vec2,
    pub joints: [u16; 4],
    pub weights: [f32; 4],
}
pub struct Texture {
    /// Rantai resolusi RGBA8; indeks 0 paling besar.
    pub mips: Vec<(usize, usize, Vec<[u8; 4]>)>,
}
impl Texture {
    pub fn new(w: usize, h: usize, px: Vec<[u8; 4]>) -> Texture {
        let mut mips = vec![(w, h, px)];
        while let Some((w, h, s)) = mips.last().filter(|m| m.0 > 1 && m.1 > 1) {
            let (nw, nh) = (w / 2, h / 2);
            let v = (0..nw * nh).map(|i| {
                let (x, y) = (i % nw * 2, i / nw * 2);
                let q = [s[y * w + x], s[y * w + x + 1], s[(y + 1) * w + x], s[(y + 1) * w + x + 1]];
                std::array::from_fn(|c| ((q.iter().map(|p| p[c] as u32).sum::<u32>() + 2) / 4) as u8)
            }).collect();
            mips.push((nw, nh, v));
        }
        Texture { mips }
    }
    /// Bilinear berulang; `texels` = banyaknya texel (level 0) per piksel layar.
    fn at(&self, uv: Vec2, texels: f32) -> Vec4 {
        let l = (texels.max(1.).log2().round() as usize).min(self.mips.len() - 1);
        let (w, h, d) = &self.mips[l];
        let (x, y) = (uv.x.rem_euclid(1.) * *w as f32 - 0.5, uv.y.rem_euclid(1.) * *h as f32 - 0.5);
        let (fx, fy) = (x.floor(), y.floor());
        let g = |i: i32, j: i32| Vec4::from_array(d[j.rem_euclid(*h as i32) as usize * w + i.rem_euclid(*w as i32) as usize].map(|v| v as f32 / 255.));
        let (i, j) = (fx as i32, fy as i32);
        g(i, j).lerp(g(i + 1, j), x - fx).lerp(g(i, j + 1).lerp(g(i + 1, j + 1), x - fx), y - fy)
    }
}
#[derive(Clone, Debug)]
pub struct Mat {
    pub color: Vec4,
    pub metal: f32,
    pub rough: f32,
    pub emissive: Vec3,
    /// Indeks tekstur: warna, logam-kasar, normal, oklusi, pancaran.
    pub tex: [Option<usize>; 5],
    pub normal_scale: f32,
    /// 0 = padat, 1 = potong di `cutoff`, 2 = tembus.
    pub alpha: u8,
    pub cutoff: f32,
    pub two_sided: bool,
    pub unlit: bool,
    /// Cahaya yang menembus bahan; nol = padat.
    pub sss: Vec3,
    /// Lebar garis kawat dalam satuan model; nol = permukaan penuh.
    pub wire: f32,
}
impl Default for Mat {
    fn default() -> Self {
        Mat { color: Vec4::ONE, metal: 0., rough: 0.8, emissive: Vec3::ZERO, tex: [None; 5], normal_scale: 1., alpha: 0, cutoff: 0.5, two_sided: true, unlit: false, sss: Vec3::ZERO, wire: 0. }
    }
}
pub struct Prim {
    pub verts: Vec<Vert>,
    pub tris: Vec<[u32; 3]>,
    pub mat: usize,
}
#[derive(Clone)]
pub struct NodeT {
    pub parent: Option<usize>,
    pub t: Vec3,
    pub r: Quat,
    pub s: Vec3,
    pub prims: Vec<usize>,
    pub skin: Option<usize>,
}
pub struct Skin {
    pub joints: Vec<usize>,
    pub inv: Vec<Mat4>,
}
pub enum Track {
    T(Vec<Vec3>),
    R(Vec<Quat>),
    S(Vec<Vec3>),
}
pub struct Channel {
    pub node: usize,
    pub times: Vec<f32>,
    pub v: Track,
    pub step: bool,
}
#[derive(Default)]
pub struct Model {
    pub prims: Vec<Prim>,
    pub mats: Vec<Mat>,
    pub texs: Vec<std::sync::Arc<Texture>>,
    pub nodes: Vec<NodeT>,
    pub skins: Vec<Skin>,
    pub chans: Vec<Channel>,
    pub dur: f32,
    /// Batas pose awal dalam satuan model.
    pub min: Vec3,
    pub max: Vec3,
    /// Titik sudah dalam ruang layer (geometri buatan), tidak perlu dipetakan.
    pub raw: bool,
}
/// Segitiga siap raster dalam ruang layer.
#[derive(Clone, Copy)]
pub struct Tri {
    pub p: [Vec3; 3],
    pub n: [Vec3; 3],
    pub uv: [Vec2; 3],
    pub mat: u32,
    /// Nomor bagian model, mulai 1.
    pub part: u32,
}
pub struct Posed {
    pub tris: Vec<Tri>,
    pub bvh: Bvh,
}
/// Sisi terpanjang model dalam piksel saat pertama dimasukkan ke komposisi.
pub const SIZE: f32 = 600.;

impl Model {
    /// Banyaknya bagian yang bisa digerakkan sendiri.
    pub fn parts(&self) -> usize {
        self.nodes.iter().filter(|n| !n.prims.is_empty()).count()
    }
    pub fn scale(&self) -> f32 {
        let d = self.max - self.min;
        if self.raw { return 1. }
        SIZE / d.max_element().max(1e-9)
    }
    /// Ukuran bidang depan dalam piksel layer.
    pub fn size(&self) -> [f64; 2] {
        let d = (self.max - self.min) * self.scale();
        [d.x.max(1.) as f64, d.y.max(1.) as f64]
    }
    /// Titik tengah model dalam ruang layer.
    pub fn centre(&self) -> [f64; 2] {
        let z = self.size();
        if self.raw { [((self.min.x + self.max.x) / 2.) as f64, ((self.min.y + self.max.y) / 2.) as f64] } else { [z[0] / 2., z[1] / 2.] }
    }
    fn matrices(&self, t: f32) -> Vec<Mat4> {
        let mut n = self.nodes.clone();
        for c in &self.chans {
            let (Some(x), Some(first)) = (n.get_mut(c.node), c.times.first()) else { continue };
            let i = c.times.partition_point(|k| *k <= t).max(1) - 1;
            let j = (i + 1).min(c.times.len() - 1);
            let f = if t <= *first || i == j || c.step { 0. } else { ((t - c.times[i]) / (c.times[j] - c.times[i]).max(1e-6)).clamp(0., 1.) };
            match &c.v {
                Track::T(v) => if let (Some(a), Some(b)) = (v.get(i), v.get(j)) { x.t = a.lerp(*b, f) },
                Track::S(v) => if let (Some(a), Some(b)) = (v.get(i), v.get(j)) { x.s = a.lerp(*b, f) },
                Track::R(v) => if let (Some(a), Some(b)) = (v.get(i), v.get(j)) { x.r = a.slerp(*b, f).normalize() },
            }
        }
        let local: Vec<Mat4> = n.iter().map(|n| Mat4::from_scale_rotation_translation(n.s, n.r, n.t)).collect();
        (0..n.len()).map(|i| {
            let (mut m, mut p) = (local[i], n[i].parent);
            // Batas langkah melindungi dari pohon rusak yang melingkar.
            for _ in 0..n.len() {
                let Some(k) = p else { break };
                m = local[k] * m;
                p = n[k].parent;
            }
            m
        }).collect()
    }
    fn triangles(&self, t: f32) -> Vec<Tri> {
        let m = self.matrices(t);
        let mut out = vec![];
        let mut part = 0;
        for (i, n) in self.nodes.iter().enumerate() {
            part += !n.prims.is_empty() as u32;
            for p in n.prims.iter().filter_map(|p| self.prims.get(*p)) {
                let skin = n.skin.and_then(|s| self.skins.get(s));
                let js: Vec<Mat4> = skin.map_or(vec![], |s| s.joints.iter().zip(&s.inv).map(|(j, i)| m.get(*j).copied().unwrap_or_default() * *i).collect());
                let v: Vec<(Vec3, Vec3)> = p.verts.iter().map(|v| {
                    let mut x = m[i];
                    if skin.is_some() {
                        let k = (0..4).fold(Mat4::ZERO, |a, k| a + js.get(v.joints[k] as usize).copied().unwrap_or(Mat4::ZERO) * v.weights[k]);
                        if k != Mat4::ZERO { x = k }
                    }
                    let nm = glam::Mat3::from_mat4(x).inverse().transpose();
                    let q = nm * v.n;
                    (x.transform_point3(v.p), if q.is_finite() { q.normalize_or_zero() } else { Vec3::Z })
                }).collect();
                let flip = m[i].determinant() < 0. && skin.is_none();
                for t in &p.tris {
                    let mut t = t.map(|i| i as usize);
                    if t.iter().any(|i| *i >= v.len()) { continue }
                    if flip { t.swap(1, 2) }
                    out.push(Tri { p: t.map(|i| v[i].0), n: t.map(|i| v[i].1), uv: t.map(|i| p.verts[i].uv), mat: p.mat as u32, part });
                }
            }
        }
        out
    }
    /// Hitung batas dari pose awal; panggil sekali setelah model dibuat.
    pub fn finish(mut self) -> Result<Model, String> {
        if self.mats.is_empty() { self.mats.push(Mat::default()) }
        let last = self.mats.len() - 1;
        self.prims.iter_mut().for_each(|p| p.mat = p.mat.min(last));
        let t = self.triangles(0.);
        let (a, b) = t.iter().flat_map(|t| t.p).filter(|p| p.is_finite()).fold((Vec3::MAX, Vec3::MIN), |r, p| (r.0.min(p), r.1.max(p)));
        if t.is_empty() || !(b - a).is_finite() || (b - a).max_element() <= 0. {
            return Err("Model ini tidak punya permukaan yang bisa ditampilkan".into());
        }
        (self.min, self.max) = (a, b);
        self.dur = self.chans.iter().filter_map(|c| c.times.last()).fold(0f32, |a, b| a.max(*b));
        Ok(self)
    }
    /// Pose pada waktu `t` (diulang) dalam ruang layer: piksel, y ke bawah, z menjauh.
    pub fn pose(&self, t: f64) -> Posed {
        let t = if self.dur > 0. { t.rem_euclid(self.dur as f64) as f32 } else { 0. };
        let (k, cz) = (self.scale(), (self.min.z + self.max.z) / 2.);
        let f = |p: Vec3| Vec3::new((p.x - self.min.x) * k, (self.max.y - p.y) * k, (cz - p.z) * k);
        let mut v = self.triangles(t);
        v.retain(|t| t.p.iter().all(|p| p.is_finite()));
        for t in v.iter_mut().filter(|_| !self.raw) {
            t.p = t.p.map(f);
            t.n = t.n.map(|n| Vec3::new(n.x, -n.y, -n.z));
        }
        let bvh = Bvh::new(&v);
        Posed { tris: v, bvh }
    }
}

impl Posed {
    pub fn new(tris: Vec<Tri>) -> Posed {
        let bvh = Bvh::new(&tris);
        Posed { tris, bvh }
    }
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.tris.iter().flat_map(|t| t.p).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)))
    }
    /// Belah segitiga besar supaya lengkungan tampak halus. Sisi dibelah menurut panjangnya saja,
    /// jadi dua segitiga bertetangga selalu membelah sisi bersama di titik yang sama.
    pub fn fine(&self, edge: f32, limit: usize) -> Vec<Tri> {
        let mut v = self.tris.clone();
        for _ in 0..7 {
            if v.len() > limit { break }
            let mut o = Vec::with_capacity(v.len() * 2);
            let mut any = false;
            for t in &v {
                let long: [bool; 3] = std::array::from_fn(|i| t.p[i].distance(t.p[(i + 1) % 3]) > edge);
                let n = long.iter().filter(|l| **l).count();
                if n == 0 { o.push(*t); continue }
                any = true;
                type C = (Vec3, Vec3, Vec2);
                let q: [C; 3] = std::array::from_fn(|i| (t.p[i], t.n[i], t.uv[i]));
                let m: [C; 3] = std::array::from_fn(|i| { let (a, b) = (q[i], q[(i + 1) % 3]); ((a.0 + b.0) / 2., (a.1 + b.1).normalize_or(a.1), (a.2 + b.2) / 2.) });
                let mut put = |a: C, b: C, c: C| o.push(Tri { p: [a.0, b.0, c.0], n: [a.1, b.1, c.1], uv: [a.2, b.2, c.2], mat: t.mat, part: t.part });
                match n {
                    3 => { put(q[0], m[0], m[2]); put(m[0], q[1], m[1]); put(m[2], m[1], q[2]); put(m[0], m[1], m[2]) }
                    2 => { let k = long.iter().position(|l| !l).unwrap(); let (a, b, c) = (k, (k + 1) % 3, (k + 2) % 3); put(q[a], q[b], m[b]); put(q[a], m[b], m[c]); put(m[c], m[b], q[c]) }
                    _ => { let k = long.iter().position(|l| *l).unwrap(); let (a, b, c) = (k, (k + 1) % 3, (k + 2) % 3); put(q[a], m[a], q[c]); put(m[a], q[b], q[c]) }
                }
            }
            v = o;
            if !any { break }
        }
        v
    }
    /// Salinan dengan tiap titik dipindah `f`; normal mengikuti perubahan bentuk setempat.
    pub fn bent(&self, f: &(dyn Fn(Vec3) -> Vec3 + Sync), shift: &(dyn Fn(usize) -> glam::Affine3A + Sync), step: f32) -> Posed {
        use rayon::prelude::*;
        let tris: Vec<Tri> = self.tris.par_iter().enumerate().map(|(i, t)| {
            let a = shift(i);
            let mut o = *t;
            for k in 0..3 {
                let p = t.p[k];
                let q = f(p);
                let j = glam::Mat3::from_cols((f(p + Vec3::X * step) - q) / step, (f(p + Vec3::Y * step) - q) / step, (f(p + Vec3::Z * step) - q) / step);
                let n = Vec3::new(j.y_axis.cross(j.z_axis).dot(t.n[k]), j.z_axis.cross(j.x_axis).dot(t.n[k]), j.x_axis.cross(j.y_axis).dot(t.n[k]));
                o.p[k] = q;
                o.n[k] = a.transform_vector3(n.normalize_or(t.n[k])).normalize_or(t.n[k]);
            }
            o.p = o.p.map(|p| a.transform_point3(p));
            o
        }).collect();
        let bvh = Bvh::new(&tris);
        Posed { tris, bvh }
    }
    /// Gandakan seluruh bentuk dengan matriks-matriks yang diberikan.
    pub fn many(&self, m: &[glam::Affine3A]) -> Posed {
        use rayon::prelude::*;
        let tris: Vec<Tri> = m.par_iter().flat_map_iter(|a| self.tris.iter().map(move |t| Tri { p: t.p.map(|p| a.transform_point3(p)), n: t.n.map(|n| a.transform_vector3(n).normalize_or(n)), ..*t })).collect();
        let bvh = Bvh::new(&tris);
        Posed { tris, bvh }
    }
}

/// Pohon kotak pembatas untuk menguji apakah sinar terhalang.
#[derive(Default)]
pub struct Bvh {
    n: Vec<BNode>,
    ix: Vec<u32>,
}
struct BNode {
    lo: Vec3,
    hi: Vec3,
    /// Daun: (awal, jumlah). Cabang: (anak kiri, 0); anak kanan tepat sesudahnya.
    a: u32,
    c: u32,
}
impl Bvh {
    fn new(t: &[Tri]) -> Bvh {
        let c: Vec<Vec3> = t.iter().map(|t| (t.p[0] + t.p[1] + t.p[2]) / 3.).collect();
        let mut b = Bvh { n: vec![], ix: (0..t.len() as u32).collect() };
        if t.is_empty() {
            return b;
        }
        let root = BNode { lo: Vec3::ZERO, hi: Vec3::ZERO, a: 0, c: t.len() as u32 };
        b.n.push(root);
        let mut todo = vec![0usize];
        while let Some(i) = todo.pop() {
            let (a, n) = (b.n[i].a as usize, b.n[i].c as usize);
            let ix = &mut b.ix[a..a + n];
            let (lo, hi) = ix.iter().flat_map(|i| t[*i as usize].p).fold((Vec3::MAX, Vec3::MIN), |r, p| (r.0.min(p), r.1.max(p)));
            (b.n[i].lo, b.n[i].hi) = (lo, hi);
            if n <= 4 {
                continue;
            }
            let d = hi - lo;
            let ax = if d.x >= d.y && d.x >= d.z { 0 } else if d.y >= d.z { 1 } else { 2 };
            let m = n / 2;
            ix.select_nth_unstable_by(m, |p, q| c[*p as usize][ax].total_cmp(&c[*q as usize][ax]));
            let l = b.n.len();
            b.n.push(BNode { lo, hi, a: a as u32, c: m as u32 });
            b.n.push(BNode { lo, hi, a: (a + m) as u32, c: (n - m) as u32 });
            (b.n[i].a, b.n[i].c) = (l as u32, 0);
            todo.extend([l, l + 1]);
        }
        b
    }
    /// Pohon dalam urutan kunjungan tanpa tumpukan: (batas, simpul berikut bila meleset, daun) dan urutan segitiga.
    /// Daun ditulis `awal * 8 + jumlah`; cabang -1.
    #[allow(clippy::type_complexity)]
    pub fn flat(&self) -> (Vec<(Vec3, Vec3, f32, f32)>, &[u32]) {
        let mut out = Vec::with_capacity(self.n.len());
        // (simpul, tujuan bila meleset). Anak kanan diisi setelah ukuran anak kiri diketahui.
        let mut size = vec![1usize; self.n.len()];
        for i in (0..self.n.len()).rev() { if self.n[i].c == 0 { let l = self.n[i].a as usize; size[i] = 1 + size[l] + size[l + 1] } }
        let mut st = if self.n.is_empty() { vec![] } else { vec![(0usize, -1i64)] };
        while let Some((i, miss)) = st.pop() {
            let n = &self.n[i];
            let at = out.len();
            out.push((n.lo, n.hi, miss as f32, if n.c == 0 { -1. } else { (n.a * 8 + n.c) as f32 }));
            if n.c == 0 {
                let l = n.a as usize;
                st.push((l + 1, miss));
                st.push((l, (at + 1 + size[l]) as i64));
            }
        }
        (out, &self.ix)
    }
    /// Letak tiap segitiga di urutan pohon.
    pub fn rank(&self) -> Vec<u32> {
        let mut r = vec![0; self.ix.len()];
        for (k, i) in self.ix.iter().enumerate() { r[*i as usize] = k as u32 }
        r
    }
    /// Segitiga terdekat pada `o + d*s`: (s, indeks, u, v).
    pub fn near(&self, t: &[Tri], o: Vec3, d: Vec3, lo: f32, hi: f32) -> Option<(f32, u32, f32, f32)> {
        if self.n.is_empty() { return None }
        let inv = d.recip();
        let mut best: Option<(f32, u32, f32, f32)> = None;
        let mut hi = hi;
        let mut st = [0u32; 64];
        let mut k = 1;
        while k > 0 {
            k -= 1;
            let n = &self.n[st[k] as usize];
            let (a, b) = ((n.lo - o) * inv, (n.hi - o) * inv);
            let (s0, s1) = (a.min(b).max_element().max(lo), a.max(b).min_element().min(hi));
            if s0.is_nan() || s0 > s1 * 1.000_01 { continue }
            if n.c == 0 {
                if k + 2 <= 64 { st[k] = n.a; st[k + 1] = n.a + 1; k += 2 }
                continue;
            }
            for i in &self.ix[n.a as usize..(n.a + n.c) as usize] {
                let p = &t[*i as usize].p;
                let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
                let h = d.cross(e2);
                let det = e1.dot(h);
                if det.abs() < 1e-12 { continue }
                let s = o - p[0];
                let u = s.dot(h) / det;
                let q = s.cross(e1);
                let v = d.dot(q) / det;
                let w = e2.dot(q) / det;
                if u >= 0. && v >= 0. && u + v <= 1. && w > lo && w < hi { hi = w; best = Some((w, *i, u, v)) }
            }
        }
        best
    }
    /// Apakah ada segitiga pada `o + d*s` dengan `s` di antara `lo` dan `hi`.
    pub fn hit(&self, t: &[Tri], o: Vec3, d: Vec3, lo: f32, hi: f32) -> bool {
        if self.n.is_empty() {
            return false;
        }
        let inv = d.recip();
        let mut st = [0u32; 64];
        let mut k = 1;
        while k > 0 {
            k -= 1;
            let n = &self.n[st[k] as usize];
            let (a, b) = ((n.lo - o) * inv, (n.hi - o) * inv);
            let (s0, s1) = (a.min(b).max_element().max(lo), a.max(b).min_element().min(hi));
            if s0.is_nan() || s0 > s1 * 1.000_01 {
                continue;
            }
            if n.c == 0 {
                if k + 2 <= 64 {
                    st[k] = n.a;
                    st[k + 1] = n.a + 1;
                    k += 2;
                }
                continue;
            }
            for i in &self.ix[n.a as usize..(n.a + n.c) as usize] {
                let p = &t[*i as usize].p;
                let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
                let h = d.cross(e2);
                let det = e1.dot(h);
                if det.abs() < 1e-12 {
                    continue;
                }
                let s = o - p[0];
                let u = s.dot(h) / det;
                let q = s.cross(e1);
                let v = d.dot(q) / det;
                let w = e2.dot(q) / det;
                if u >= 0. && v >= 0. && u + v <= 1. && w > lo && w < hi {
                    return true;
                }
            }
        }
        false
    }
}

pub fn lin(v: f32) -> f32 {
    if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
pub fn srgb(v: f32) -> f32 {
    if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
}
/// Pantulan lingkungan studio buatan: lantai gelap, langit lembut, dan dua kotak cahaya.
fn studio(d: Vec3, rough: f32) -> f32 {
    // y negatif = atas.
    let up = -d.y;
    let base = 0.16 + 0.34 * crate::buf::smooth(-0.6, 0.9, up);
    let lamp = |c: Vec3, size: f32, k: f32| {
        let w = 0.06 + rough * 0.8;
        k * crate::buf::smooth(size - w, size + w, d.dot(c.normalize())) / (1. + rough * 2.2)
    };
    base + lamp(Vec3::new(-0.55, -0.75, -0.5), 0.86, 1.9) + lamp(Vec3::new(0.9, -0.25, -0.25), 0.9, 1.1)
}

/// Titik permukaan yang akan diberi cahaya.
pub struct Surf {
    pub base: Vec3,
    pub alpha: f32,
    pub metal: f32,
    pub rough: f32,
    pub ao: f32,
    pub emit: Vec3,
    pub n: Vec3,
    pub unlit: bool,
    pub sss: Vec3,
}
impl Model {
    /// Baca bahan di titik barisentris `b` pada segitiga; `nrm` mengubah normal ke ruang dunia.
    pub fn surface(&self, t: &Tri, b: Vec3, nrm: &glam::Mat3, view: Vec3, texels: impl Fn(&Texture) -> f32) -> Surf {
        let m = &self.mats[t.mat as usize];
        let uv = t.uv[0] * b.x + t.uv[1] * b.y + t.uv[2] * b.z;
        let tx = |i: usize| m.tex[i].and_then(|i| self.texs.get(i)).map(|x| x.at(uv, texels(x)));
        if m.wire > 0. {
            // Jarak ke sisi segitiga terdekat; di luar garis kawat bahannya kosong.
            let a = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length();
            let d = [(b.x, t.p[2] - t.p[1]), (b.y, t.p[0] - t.p[2]), (b.z, t.p[1] - t.p[0])].iter().map(|(b, e)| b * a / e.length().max(1e-9)).fold(f32::MAX, f32::min);
            if d > m.wire * 0.5 { return Surf { base: Vec3::ZERO, alpha: 0., metal: 0., rough: 1., ao: 1., emit: Vec3::ZERO, n: Vec3::Y, unlit: true, sss: Vec3::ZERO } }
        }
        let mut c = m.color;
        if let Some(q) = tx(0) { c *= Vec4::new(lin(q.x), lin(q.y), lin(q.z), q.w) }
        let (mut metal, mut rough) = (m.metal, m.rough);
        if let Some(q) = tx(1) { metal *= q.z; rough *= q.y }
        let mut n = (t.n[0] * b.x + t.n[1] * b.y + t.n[2] * b.z).normalize_or_zero();
        if let Some(q) = tx(2) {
            let (e1, e2, d1, d2) = (t.p[1] - t.p[0], t.p[2] - t.p[0], t.uv[1] - t.uv[0], t.uv[2] - t.uv[0]);
            let det = d1.x * d2.y - d2.x * d1.y;
            if det.abs() > 1e-12 {
                let tg = ((e1 * d2.y - e2 * d1.y) / det).normalize_or_zero();
                let tg = (tg - n * n.dot(tg)).normalize_or_zero();
                let bt = ((e2 * d1.x - e1 * d2.x) / det).normalize_or_zero();
                let bt = (bt - n * n.dot(bt) - tg * tg.dot(bt)).normalize_or_zero();
                // Kanal hijau glTF mengarah ke atas gambar, berlawanan dengan arah v.
                let k = Vec3::new((q.x * 2. - 1.) * m.normal_scale, -(q.y * 2. - 1.) * m.normal_scale, q.z * 2. - 1.);
                n = (tg * k.x + bt * k.y + n * k.z).normalize_or_zero();
            }
        }
        let mut n = (*nrm * n).normalize_or_zero();
        // Sisi belakang tetap diberi cahaya dari arah kamera.
        if (*nrm * (t.n[0] + t.n[1] + t.n[2])).dot(view) < 0. { n = -n }
        let mut emit = m.emissive;
        if let Some(q) = tx(4) { emit *= Vec3::new(lin(q.x), lin(q.y), lin(q.z)) }
        let alpha = match m.alpha { 0 => 1., 1 => if c.w >= m.cutoff { 1. } else { 0. }, _ => c.w };
        Surf { base: c.truncate(), alpha, metal, rough: rough.clamp(0.04, 1.), ao: tx(3).map_or(1., |q| q.x), emit, n, unlit: m.unlit, sss: m.sss }
    }
}
/// Panorama buatan: `u` keliling, `v` dari atas ke bawah.
fn scenery(kind: usize, u: f32, v: f32) -> [f32; 3] {
    let st = |a: f32, b: f32, x: f32| { let t = ((x - a) / (b - a)).clamp(0., 1.); t * t * (3. - 2. * t) };
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
    // Jarak melingkar supaya sambungan kiri dan kanan tidak terlihat.
    let du = |c: f32| { let d = (u - c).abs(); d.min(1. - d) };
    let panel = |c: f32, w: f32, t: f32, b: f32| (1. - st(w * 0.8, w, du(c))) * st(t - 0.015, t, v) * (1. - st(b, b + 0.015, v));
    let disc = |c: f32, y: f32, r: f32| { let k = (std::f32::consts::PI * (v - 0.5)).cos(); 1. - st(r * 0.7, r, ((du(c) * 2. * k).powi(2) + (v - y).powi(2)).sqrt()) };
    match kind {
        2 => {
            let c = if v < 0.5 { mix([0.16, 0.36, 0.85], [0.78, 0.88, 1.], st(0., 0.5, v).powf(1.4)) } else { mix([0.5, 0.48, 0.42], [0.2, 0.18, 0.15], st(0.5, 0.75, v)) };
            let s = disc(0.62, 0.24, 0.03) * 30. + disc(0.62, 0.24, 0.3) * 0.7;
            [c[0] + s, c[1] + s * 0.95, c[2] + s * 0.85]
        }
        3 => {
            let c = if v < 0.5 { mix([0.05, 0.07, 0.24], [1.3, 0.5, 0.18], st(0.08, 0.5, v).powi(2)) } else { mix([0.18, 0.09, 0.07], [0.03, 0.025, 0.03], st(0.5, 0.62, v)) };
            let s = if v < 0.5 { disc(0.58, 0.46, 0.028) * 18. + disc(0.58, 0.46, 0.35) * 1.1 } else { 0. };
            [c[0] + s, c[1] + s * 0.55, c[2] + s * 0.22]
        }
        4 => {
            let mut c = mix([0.02, 0.025, 0.05], [0.07, 0.05, 0.12], st(0.1, 0.55, v));
            for (p, w, t, b, k) in [(0.12, 0.035, 0.2, 0.62, [4., 0.4, 2.4]), (0.4, 0.05, 0.3, 0.4, [0.3, 2.4, 4.5]), (0.66, 0.02, 0.15, 0.7, [0.5, 1.2, 5.]), (0.86, 0.06, 0.42, 0.5, [5., 2., 0.4])] { let a = panel(p, w, t, b); for i in 0..3 { c[i] += k[i] * a } }
            c
        }
        // Studio: ruang abu gelap, kotak lampu besar di kiri atas, strip di kanan, dan lampu atap.
        _ => {
            let mut c = if v < 0.52 { mix([0.15, 0.155, 0.17], [0.08, 0.08, 0.09], st(0., 0.52, v)) } else { mix([0.22, 0.22, 0.23], [0.08, 0.08, 0.08], st(0.52, 0.8, v)) };
            let a = panel(0.38, 0.075, 0.16, 0.42) * 3.8 + panel(0.7, 0.022, 0.12, 0.6) * 3.4 + (1. - st(0.05, 0.1, v)) * 1.4 + panel(0.05, 0.12, 0.25, 0.45) * 0.6;
            for (i, k) in [1., 0.98, 0.95].iter().enumerate() { c[i] += a * k }
            c
        }
    }
}
/// Panorama 360 derajat (equirectangular) sebagai sumber pantulan.
pub struct Env {
    /// Rantai resolusi dalam warna linear; indeks 0 paling tajam.
    mips: Vec<crate::Buf>,
    rot: f32,
    k: f32,
    blur: f32,
}
impl Env {
    pub fn parts(&self) -> (&[crate::Buf], f32, f32, f32) {
        (&self.mips, self.rot, self.k, self.blur)
    }
    pub fn new(b: &crate::Buf, rot: f32, k: f32, blur: f32) -> Env {
        let mut q = b.gen_size(512, 256);
        q.map(|x, y, _| { let c = b.sample_clamp((x as f32 + 0.5) * b.w as f32 / 512., (y as f32 + 0.5) * b.h as f32 / 256.); [lin(c[0]), lin(c[1]), lin(c[2]), 1.] });
        Env::raw(q, rot, k, blur)
    }
    /// Studio, langit siang, senja, atau kota malam buatan sendiri; nilainya boleh di atas 1 seperti HDR.
    pub fn preset(kind: usize, rot: f32, k: f32, blur: f32) -> Env {
        let mut q = crate::Buf::new(512, 256, 1.);
        q.map(|x, y, _| { let c = scenery(kind, (x as f32 + 0.5) / 512., (y as f32 + 0.5) / 256.); [c[0], c[1], c[2], 1.] });
        Env::raw(q, rot, k, blur)
    }
    fn raw(q: crate::Buf, rot: f32, k: f32, blur: f32) -> Env {
        let mut mips = vec![q];
        // Tiap tingkat dikaburkan melingkar secara mendatar supaya sambungan tidak terlihat.
        while mips[mips.len() - 1].w > 8 {
            let h = mips[mips.len() - 1].half();
            let w = h.w as i32;
            let mut g = h.like();
            g.map(|x, y, _| { let mut s = [0f32; 4]; let mut n = 0.; for j in -2..=2i32 { for i in -2..=2i32 { let k = [6., 4., 1.][i.unsigned_abs() as usize] * [6., 4., 1.][j.unsigned_abs() as usize]; let q = h.px[(y as i32 + j).clamp(0, h.h as i32 - 1) as usize * h.w + (x as i32 + i).rem_euclid(w) as usize]; for c in 0..4 { s[c] += q[c] * k } n += k; } } s.map(|v| v / n) });
            mips.push(g);
        }
        Env { mips, rot, k, blur }
    }
    /// Cahaya dari arah `d` (y negatif = atas); `rough` memilih seberapa kabur.
    pub fn look(&self, d: Vec3, rough: f32) -> Vec3 {
        let u = (d.x.atan2(-d.z) / std::f32::consts::TAU + 0.5 + self.rot).rem_euclid(1.);
        let v = d.y.clamp(-1., 1.).asin() / std::f32::consts::PI + 0.5;
        let l = (rough.max(self.blur).sqrt() * (self.mips.len() - 1) as f32).min((self.mips.len() - 1) as f32);
        let at = |i: usize| {
            let m = &self.mips[i];
            let (x, y) = (u * m.w as f32 - 0.5, (v * m.h as f32 - 0.5).clamp(0., m.h as f32 - 1.));
            let (x0, y0) = (x.floor(), y.floor());
            let g = |i: i32, j: i32| { let q = m.px[(j as usize).min(m.h - 1) * m.w + i.rem_euclid(m.w as i32) as usize]; Vec3::new(q[0], q[1], q[2]) };
            let (i, j) = (x0 as i32, y0 as i32);
            g(i, j).lerp(g(i + 1, j), x - x0).lerp(g(i, j + 1).lerp(g(i + 1, j + 1), x - x0), y - y0)
        };
        let i = l as usize;
        at(i).lerp(at((i + 1).min(self.mips.len() - 1)), l - i as f32) * self.k
    }
}
fn around(e: Option<&Env>, d: Vec3, rough: f32) -> Vec3 {
    e.map_or_else(|| Vec3::splat(studio(d, rough)), |e| e.look(d, rough))
}
/// Cahaya tidak langsung dari studio buatan atau panorama.
pub fn indirect(s: &Surf, v: Vec3, e: Option<&Env>) -> Vec3 {
    let nv = s.n.dot(v).max(1e-3);
    let f0 = Vec3::splat(0.04).lerp(s.base, s.metal);
    let r = (s.n * 2. * s.n.dot(v) - v).normalize_or_zero();
    let fr = f0 + (Vec3::splat(1. - s.rough).max(f0) - f0) * (1. - nv).powi(5);
    let sp = fr * around(e, r, s.rough) * (1. - s.rough * 0.25);
    let df = s.base * (1. - s.metal) * around(e, s.n, 1.) * 1.15;
    (df + sp) * s.ao
}
/// Arah pantul, bagian yang dipantulkan, dan pantulan lingkungan yang sudah terhitung di `indirect`.
pub fn mirror(s: &Surf, v: Vec3, e: Option<&Env>) -> (Vec3, Vec3, Vec3) {
    let nv = s.n.dot(v).max(1e-3);
    let f0 = Vec3::splat(0.04).lerp(s.base, s.metal);
    let r = (s.n * 2. * s.n.dot(v) - v).normalize_or_zero();
    let fr = (f0 + (Vec3::splat(1. - s.rough).max(f0) - f0) * (1. - nv).powi(5)) * (1. - s.rough * 0.25) * s.ao;
    (r, fr, around(e, r, s.rough))
}
/// Cahaya langsung dari arah `l`; hasil belum dikali warna cahaya.
pub fn direct(s: &Surf, v: Vec3, l: Vec3) -> Vec3 {
    let nl = s.n.dot(l);
    // Tembus cahaya: terang melewati batas bayangan, dan tepi menyala bila cahayanya dari belakang.
    let deep = if s.sss == Vec3::ZERO { s.sss } else { s.sss * s.base * (((nl + 0.6) / 1.6).max(0.).powi(2) * 0.5 + v.dot(-(l + s.n * 0.35).normalize_or_zero()).max(0.).powi(3) * 0.9) };
    if nl <= 0. {
        return deep;
    }
    let (h, nv) = ((l + v).normalize_or_zero(), s.n.dot(v).max(1e-3));
    let (nh, vh) = (s.n.dot(h).max(0.), v.dot(h).max(0.));
    let a2 = (s.rough * s.rough).powi(2).max(1e-5);
    let d = a2 / (std::f32::consts::PI * (nh * nh * (a2 - 1.) + 1.).powi(2));
    let k = (s.rough + 1.).powi(2) / 8.;
    let g = 1. / ((nv * (1. - k) + k) * (nl * (1. - k) + k) * 4.);
    let f0 = Vec3::splat(0.04).lerp(s.base, s.metal);
    let f = f0 + (Vec3::ONE - f0) * (1. - vh).powi(5);
    (s.base * (1. - s.metal) * (Vec3::ONE - f) + f * (d * g * std::f32::consts::PI).min(40.)) * nl + deep
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Kubus sisi 2 berpusat di nol.
    pub fn cube() -> Model {
        let mut v = vec![];
        let mut t = vec![];
        for ax in 0..3 {
            for s in [-1f32, 1.] {
                let mut n = Vec3::ZERO;
                n[ax] = s;
                let (mut u, mut w) = (Vec3::ZERO, Vec3::ZERO);
                u[(ax + 1) % 3] = 1.;
                w[(ax + 2) % 3] = s;
                let b = v.len() as u32;
                for (i, j) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                    v.push(Vert { p: n + u * i + w * j, n, uv: Vec2::new(i, j) / 2. + 0.5, joints: [0; 4], weights: [0.; 4] });
                }
                t.extend([[b, b + 1, b + 2], [b, b + 2, b + 3]]);
            }
        }
        Model { prims: vec![Prim { verts: v, tris: t, mat: 0 }], nodes: vec![NodeT { parent: None, t: Vec3::ZERO, r: Quat::IDENTITY, s: Vec3::ONE, prims: vec![0], skin: None }], ..Default::default() }.finish().unwrap()
    }
    #[test]
    fn bvh_agrees_with_brute_force() {
        let p = cube().pose(0.);
        assert_eq!(p.tris.len(), 12);
        // Setelah dipasang: sisi 600, tengah di (300, 300, 0).
        let hit = |o: [f32; 3], d: [f32; 3]| p.bvh.hit(&p.tris, o.into(), Vec3::from(d), 0., 1e9);
        assert!(hit([300., 300., -1000.], [0., 0., 1.]) && hit([10., 590., -1000.], [0., 0., 1.]));
        assert!(!hit([-5., 300., -1000.], [0., 0., 1.]) && !hit([300., 300., -1000.], [0., 0., -1.]));
        assert!(hit([-500., -500., -800.], [1., 1., 1.]));
    }
}
