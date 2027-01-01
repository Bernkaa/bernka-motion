//! Tampilan ACES resmi dan konfigurasi OpenColorIO (`.ocio`).
//! Ditulis sendiri; hasilnya dicocokkan dengan pustaka OpenColorIO resmi di `tests/ocio.rs`.
//! Yang belum bisa: tampilan HDR, tabel 3D yang dibalik, dan berkas CLF.
use serde::Deserialize;
use serde_yaml_ng::Value as Y;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

pub type V = [f32; 3];
type Mat = [f64; 9];
const ID: Mat = [1., 0., 0., 0., 1., 0., 0., 0., 1.];
pub(crate) const AP1_AP0: Mat = [0.6954522414, 0.1406786965, 0.1638690622, 0.0447945634, 0.8596711185, 0.0955343182, -0.0055258826, 0.0040252103, 1.0015006723];
const AP0_XYZ: Mat = [0.9382798493, -0.0044514458, 0.0166275236, 0.3373688908, 0.7295215667, -0.0668904575, 0.0011739508, -0.0037107064, 1.0915945063];
const AP1_XYZ: Mat = [0.6522375419, 0.128236136, 0.1699822492, 0.2676721801, 0.6743399888, 0.0579878311, -0.0053818158, 0.0013690602, 1.0930705063];
pub(crate) const AP1_709: Mat = [1.7050509927, -0.6217921207, -0.083258872, -0.1302564175, 1.1408047366, -0.0105483191, -0.0240033568, -0.1289689761, 1.1529723329];
const XYZ_709: Mat = [3.2409699419, -1.5373831776, -0.4986107603, -0.9692436363, 1.8759675015, 0.0415550574, 0.0556300797, -0.2039769589, 1.0569715142];
const XYZ_2020: Mat = [1.716651188, -0.3556707838, -0.2533662814, -0.6666843518, 1.6164812366, 0.0157685458, 0.0176398574, -0.0427706133, 0.9421031212];
const XYZ_P3: Mat = [2.4934969119, -0.9313836179, -0.4027107845, -0.8294889696, 1.7626640603, 0.0236246858, 0.0358458302, -0.0761723893, 0.956884524];

fn mmul(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|i| (0..3).map(|k| a[i / 3 * 3 + k] * b[k * 3 + i % 3]).sum())
}
fn minv(m: &Mat) -> Option<Mat> {
    let c = |a: usize, b: usize, c: usize, d: usize| m[a] * m[d] - m[b] * m[c];
    let d = m[0] * c(4, 5, 7, 8) - m[1] * c(3, 5, 6, 8) + m[2] * c(3, 4, 6, 7);
    (d.abs() > 1e-12).then(|| [c(4, 5, 7, 8), -c(1, 2, 7, 8), c(1, 2, 4, 5), -c(3, 5, 6, 8), c(0, 2, 6, 8), -c(0, 2, 3, 5), c(3, 4, 6, 7), -c(0, 1, 6, 7), c(0, 1, 3, 4)].map(|v| v / d))
}

// ---------- Tampilan ACES yang dipanggang ----------
/// Dibuat `tools/bakar-aces.py` dengan OpenColorIO resmi. Selisihnya di bawah 1 tingkat dari 255 pada 99 persen warna.
static BAKED: [&[u8]; 4] = [include_bytes!("../aces/aces1-video.bin"), include_bytes!("../aces/aces1-cinema.bin"), include_bytes!("../aces/aces2-rec709.bin"), include_bytes!("../aces/aces2-p3.bin")];
const BN: usize = 49;
const BMAX: f32 = 1.1;
fn table(i: usize) -> &'static Cube {
    static T: [LazyLock<Cube>; 4] = [LazyLock::new(|| bake(0)), LazyLock::new(|| bake(1)), LazyLock::new(|| bake(2)), LazyLock::new(|| bake(3))];
    &T[i]
}
fn bake(i: usize) -> Cube {
    let d: Vec<V> = BAKED[i].chunks_exact(6).map(|c| [0, 2, 4].map(|k| u16::from_be_bytes([c[k], c[k + 1]]) as f32 / 65535.)).collect();
    Cube { n: BN, d, lo: [0.; 3], hi: [1.; 3] }
}
/// Tabel 3D, merah bergerak paling cepat.
#[derive(Debug)]
pub struct Cube {
    n: usize,
    d: Vec<V>,
    lo: V,
    hi: V,
}
impl Cube {
    /// Interpolasi tetrahedral.
    fn at(&self, c: V) -> V {
        let n = self.n;
        let mut i = [0usize; 3];
        let mut f = [0f32; 3];
        for k in 0..3 {
            let q = ((c[k] - self.lo[k]) / (self.hi[k] - self.lo[k])).clamp(0., 1.) * (n - 1) as f32;
            i[k] = (q as usize).min(n - 2);
            f[k] = q - i[k] as f32;
        }
        let step = [1, n, n * n];
        let mut o = [0, 1, 2];
        o.sort_by(|a, b| f[*b].total_cmp(&f[*a]));
        let mut p = i[0] + i[1] * n + i[2] * n * n;
        let mut out = self.d[p].map(|v| v * (1. - f[o[0]]));
        for k in 0..3 {
            p += step[o[k]];
            let w = f[o[k]] - if k < 2 { f[o[k + 1]] } else { 0. };
            for c in 0..3 { out[c] += self.d[p][c] * w }
        }
        out
    }
}

// ---------- Langkah warna ----------
#[derive(Clone, Debug)]
enum Op {
    Mat([f32; 9], V),
    /// Pangkat; `true` = bagian negatif dicerminkan, selain itu dipotong.
    Pow(V, bool),
    /// Kurva pangkat dengan kaki linear (sRGB); `true` = arah balik.
    Foot { g: V, o: V, inv: bool, mirror: bool },
    /// Log kamera. `inv` = dari log ke linear. `brk` kosong berarti tanpa kaki linear.
    Log { base: f32, ls: V, lo: V, ns: V, no: V, brk: Option<V>, slope: V, off: V, inv: bool },
    Lut1(Arc<Vec<V>>, f32, f32, bool),
    Lut3(Arc<Cube>),
    Cdl { s: V, o: V, p: V, sat: f32, inv: bool },
    Range([Option<f32>; 4]),
    /// Dari AP0 ke XYZ lewat tabel tampilan ACES.
    Aces(usize),
    /// ACES 1.3 Reference Gamut Compression, di AP1.
    Gamut,
    /// Canon Log 2 atau 3 dan Apple Log.
    Curve(u8),
}
fn mat(m: &Mat) -> Op {
    Op::Mat(m.map(|v| v as f32), [0.; 3])
}
fn log(base: f32, v: f32) -> f32 {
    v.max(1e-38).ln() / base.ln()
}
impl Op {
    #[inline]
    fn run(&self, c: V) -> V {
        let each = |f: &dyn Fn(usize, f32) -> f32| [f(0, c[0]), f(1, c[1]), f(2, c[2])];
        match self {
            Op::Mat(m, o) => std::array::from_fn(|i| m[i * 3] * c[0] + m[i * 3 + 1] * c[1] + m[i * 3 + 2] * c[2] + o[i]),
            Op::Pow(g, mirror) => each(&|i, v| if *mirror { v.abs().powf(g[i]).copysign(v) } else { v.max(0.).powf(g[i]) }),
            Op::Foot { g, o, inv, mirror } => each(&|i, v| {
                let (g, o, s) = (g[i], o[i], if *mirror && v < 0. { -1. } else { 1. });
                let v = v * s;
                let b = o / (g - 1.);
                let k = (g - 1.) / o * (o * g / ((g - 1.) * (o + 1.))).powf(g);
                s * if *inv { if v <= b * k { v / k } else { v.powf(1. / g) * (1. + o) - o } } else if v <= b { v * k } else { ((v + o) / (1. + o)).powf(g) }
            }),
            Op::Log { base, ls, lo, ns, no, brk, slope, off, inv } => each(&|i, v| {
                if *inv {
                    if let Some(b) = brk { if v <= slope[i] * b[i] + off[i] { return (v - off[i]) / slope[i] } }
                    (base.powf((v - lo[i]) / ls[i]) - no[i]) / ns[i]
                } else {
                    if let Some(b) = brk { if v <= b[i] { return slope[i] * v + off[i] } }
                    ls[i] * log(*base, ns[i] * v + no[i]) + lo[i]
                }
            }),
            Op::Lut1(t, a, b, inv) => each(&|k, v| {
                let n = t.len();
                if *inv {
                    // Tabel naik: dicari letaknya lalu diinterpolasi.
                    let i = t.partition_point(|q| q[k] < v).clamp(1, n - 1);
                    let (x, y) = (t[i - 1][k], t[i][k]);
                    let f = if y - x > 1e-12 { ((v - x) / (y - x)).clamp(0., 1.) } else { 0. };
                    a + (i as f32 - 1. + f) / (n - 1) as f32 * (b - a)
                } else {
                    let q = ((v - a) / (b - a)).clamp(0., 1.) * (n - 1) as f32;
                    let i = (q as usize).min(n - 2);
                    t[i][k] + (t[i + 1][k] - t[i][k]) * (q - i as f32)
                }
            }),
            Op::Lut3(t) => t.at(c),
            Op::Cdl { s, o, p, sat, inv } => {
                let luma = |v: V| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
                let pw = |v: f32, p: f32| if v > 0. { v.powf(p) } else { v };
                if *inv {
                    let l = luma(c);
                    std::array::from_fn(|i| (pw(l + (c[i] - l) / sat, 1. / p[i]) - o[i]) / s[i])
                } else {
                    let v: V = std::array::from_fn(|i| pw(c[i] * s[i] + o[i], p[i]));
                    let l = luma(v);
                    v.map(|x| l + (x - l) * sat)
                }
            }
            Op::Range([a, b, x, y]) => each(&|_, v| {
                let v = match (a, b, x, y) { (Some(a), Some(b), Some(x), Some(y)) if b > a => (v - a) / (b - a) * (y - x) + x, (Some(a), None, Some(x), _) | (None, Some(a), _, Some(x)) => v - a + x, _ => v };
                v.max(x.unwrap_or(f32::MIN)).min(y.unwrap_or(f32::MAX))
            }),
            Op::Aces(i) => {
                let ap1: V = { static M: LazyLock<Op> = LazyLock::new(|| mat(&minv(&AP1_AP0).unwrap())); M.run(c) };
                let q = ap1.map(|v| { let v = v.max(0.); (if v <= 0.0078125 { 10.540_238 * v + 0.072_905_536 } else { (v.log2() + 9.72) / 17.52 }) / BMAX });
                static B: LazyLock<Op> = LazyLock::new(|| mat(&minv(&XYZ_2020).unwrap()));
                B.run(table(*i).at(q).map(|v| v.powf(2.4)))
            }
            Op::Gamut => {
                let a = c[0].max(c[1]).max(c[2]);
                if a == 0. { return c }
                const LIM: V = [1.147, 1.264, 1.312];
                const THR: V = [0.815, 0.803, 0.88];
                const P: f32 = 1.2;
                each(&|i, v| {
                    let d = (a - v) / a.abs();
                    let (l, t) = (LIM[i], THR[i]);
                    if d < t { return v }
                    let s = (l - t) / (((1. - t) / (l - t)).powf(-P) - 1.).powf(1. / P);
                    let n = (d - t) / s;
                    a - (t + s * n / (1. + n.powf(P)).powf(1. / P)) * a.abs()
                })
            }
            Op::Curve(k) => each(&|_, x| if *k == 0 { x } else { x.min(1.) }).map(|x| match k {
                2 => 0.9 * if x < 0.092864125 { -(10f32.powf((0.092864125 - x) / 0.24136077) - 1.) / 87.099375 } else { (10f32.powf((x - 0.092864125) / 0.24136077) - 1.) / 87.099375 },
                3 => 0.9 * if x < 0.097465473 { -(10f32.powf((0.12783901 - x) / 0.36726845) - 1.) / 14.98325 } else if x <= 0.15277891 { (x - 0.12512219) / 1.9754798 } else { (10f32.powf((x - 0.12240537) / 0.36726845) - 1.) / 14.98325 },
                _ => {
                    const R0: f32 = -0.05641088;
                    const RT: f32 = 0.01;
                    let (c, b, g, d) = (47.28711236f32, 0.00964052, 0.08550479, 0.69336945);
                    if x >= c * (RT - R0) * (RT - R0) { 2f32.powf((x - d) / g) - b } else if x >= 0. { (x / c).sqrt() + R0 } else { R0 }
                }
            }),
        }
    }
    fn inverse(&self) -> Result<Op, String> {
        Ok(match self {
            Op::Mat(m, o) => {
                let n = minv(&m.map(|v| v as f64)).ok_or("matriks tidak bisa dibalik")?.map(|v| v as f32);
                let q = Op::Mat(n, [0.; 3]).run(*o);
                Op::Mat(n, q.map(|v| -v))
            }
            Op::Pow(g, m) => Op::Pow(g.map(|g| 1. / g), *m),
            Op::Foot { g, o, inv, mirror } => Op::Foot { g: *g, o: *o, inv: !inv, mirror: *mirror },
            Op::Log { base, ls, lo, ns, no, brk, slope, off, inv } => Op::Log { base: *base, ls: *ls, lo: *lo, ns: *ns, no: *no, brk: *brk, slope: *slope, off: *off, inv: !inv },
            Op::Lut1(t, a, b, inv) => Op::Lut1(t.clone(), *a, *b, !inv),
            Op::Cdl { s, o, p, sat, inv } => Op::Cdl { s: *s, o: *o, p: *p, sat: *sat, inv: !inv },
            Op::Range([a, b, x, y]) => Op::Range([*x, *y, *a, *b]),
            Op::Lut3(_) => return Err("tabel 3D tidak bisa dibalik".into()),
            Op::Aces(_) | Op::Gamut | Op::Curve(_) => return Err("transform ini tidak bisa dibalik".into()),
        })
    }
}
/// Deretan langkah siap pakai.
#[derive(Clone, Debug, Default)]
pub struct Proc(Vec<Op>);
impl Proc {
    #[inline]
    pub fn run(&self, c: V) -> V {
        let o = self.0.iter().fold(c, |c, o| o.run(c));
        o.map(|v| if v.is_finite() { v } else { 0. })
    }
    fn inverse(&self) -> Result<Proc, String> {
        Ok(Proc(self.0.iter().rev().map(|o| o.inverse()).collect::<Result<_, _>>()?))
    }
    fn then(mut self, o: Proc) -> Proc {
        self.0.extend(o.0);
        self
    }
}
/// Rec.709 linear ke kode sRGB layar lewat tampilan ACES bawaan. `two` = ACES 2.0.
pub fn aces_view(two: bool) -> &'static Proc {
    static P: [LazyLock<Proc>; 2] = [LazyLock::new(|| make(0)), LazyLock::new(|| make(2))];
    fn make(i: usize) -> Proc {
        Proc(vec![mat(&mmul(&AP1_AP0, &minv(&AP1_709).unwrap())), Op::Aces(i), mat(&XYZ_709), Op::Foot { g: [2.4; 3], o: [0.055; 3], inv: true, mirror: false }])
    }
    &P[two as usize]
}

// ---------- Transform bawaan OCIO ----------
fn cam(base: f32, ls: f64, lo: f64, ns: f64, no: f64, brk: f64, slope: Option<f64>) -> Op {
    log_op(base as f64, [ls; 3], [lo; 3], [ns; 3], [no; 3], Some([brk; 3]), slope.map(|s| [s; 3]), true)
}
#[allow(clippy::too_many_arguments)]
fn log_op(base: f64, ls: [f64; 3], lo: [f64; 3], ns: [f64; 3], no: [f64; 3], brk: Option<[f64; 3]>, slope: Option<[f64; 3]>, inv: bool) -> Op {
    let f = |v: [f64; 3]| v.map(|x| x as f32);
    let b = brk.unwrap_or([0.; 3]);
    // Kaki linear menyambung nilai dan kemiringan kurvanya.
    let sl: [f64; 3] = slope.unwrap_or_else(|| std::array::from_fn(|i| ls[i] * ns[i] / ((ns[i] * b[i] + no[i]) * base.ln())));
    let off: [f64; 3] = std::array::from_fn(|i| ls[i] * (ns[i] * b[i] + no[i]).ln() / base.ln() + lo[i] - sl[i] * b[i]);
    Op::Log { base: base as f32, ls: f(ls), lo: f(lo), ns: f(ns), no: f(no), brk: brk.map(f), slope: f(sl), off: f(off), inv }
}
fn builtin(name: &str) -> Result<Proc, String> {
    let sl3 = || cam(10., 261.5 / 1023., 420. / 1023., 1. / 0.19, 0.01 / 0.19, 0.01125, Some((171.2102946929 - 95.) / 1023. / 0.01125));
    let cct = || cam(2., 1. / 17.52, 9.72 / 17.52, 1., 0., 0.0078125, None);
    let out = |m: &Mat, o: Op| Proc(vec![mat(m), o]);
    let pw = |g: f32| Op::Pow([1. / g; 3], false);
    let srgb = |mirror: bool| Op::Foot { g: [2.4; 3], o: [0.055; 3], inv: true, mirror };
    let rwg: Mat = [0.7850588041, 0.0838587565, 0.1310824394, 0.0231738348, 1.0878975492, -0.111071384, -0.0737604354, -0.3145900723, 1.3883505077];
    let cgm: Mat = [0.7630644548, 0.1490211611, 0.0879143841, 0.0036574567, 1.1069603804, -0.1106178371, -0.009407794, -0.218383305, 1.227791099];
    let n = name.trim_end_matches(" - MIRROR NEGS");
    let neg = n.len() != name.len();
    Ok(match n {
        "IDENTITY" => Proc::default(),
        "UTILITY - ACES-AP0_to_CIE-XYZ-D65_BFD" => Proc(vec![mat(&AP0_XYZ)]),
        "UTILITY - ACES-AP1_to_CIE-XYZ-D65_BFD" => Proc(vec![mat(&AP1_XYZ)]),
        "UTILITY - ACES-AP1_to_LINEAR-REC709_BFD" => Proc(vec![mat(&AP1_709)]),
        "CURVE - ACEScct-LOG_to_LINEAR" => Proc(vec![cct()]),
        "ACEScct_to_ACES2065-1" => Proc(vec![cct(), mat(&AP1_AP0)]),
        "ACEScg_to_ACES2065-1" => Proc(vec![mat(&AP1_AP0)]),
        "ACES-LMT - BLUE_LIGHT_ARTIFACT_FIX" => Proc(vec![mat(&[0.9404372683, -0.0183068787, 0.0778696104, 0.0083786969, 0.8286599939, 0.1629613092, 0.0005471261, -0.0008833746, 1.0003362486])]),
        "ACES-LMT - ACES 1.3 Reference Gamut Compression" => Proc(vec![mat(&minv(&AP1_AP0).unwrap()), Op::Gamut, mat(&AP1_AP0)]),
        "ACES-OUTPUT - ACES2065-1_to_CIE-XYZ-D65 - SDR-VIDEO_1.0" => Proc(vec![Op::Aces(0)]),
        "ACES-OUTPUT - ACES2065-1_to_CIE-XYZ-D65 - SDR-CINEMA_1.0" => Proc(vec![Op::Aces(1)]),
        "ACES-OUTPUT - ACES2065-1_to_CIE-XYZ-D65 - SDR-100nit-REC709_2.0" => Proc(vec![Op::Aces(2)]),
        "ACES-OUTPUT - ACES2065-1_to_CIE-XYZ-D65 - SDR-100nit-P3-D65_2.0" => Proc(vec![Op::Aces(3)]),
        "APPLE_LOG_to_ACES2065-1" => Proc(vec![Op::Curve(0), mat(&[0.6790856347, 0.1577009146, 0.1632134506, 0.0460020031, 0.859054673, 0.0949433239, -0.0005739432, 0.0284677684, 0.9721061748])]),
        "CURVE - APPLE_LOG_to_LINEAR" => Proc(vec![Op::Curve(0)]),
        "ARRI_ALEXA-LOGC-EI800-AWG_to_ACES2065-1" => Proc(vec![cam(10., 0.24719, 0.385537, 1. / 0.18, 0.0522723, 0.010591, None), mat(&[0.6802055051, 0.2361366016, 0.0836578933, 0.0854149797, 1.0174708786, -0.1028858583, 0.0020565217, -0.0625625004, 1.0605059787])]),
        "ARRI_LOGC4_to_ACES2065-1" => Proc(vec![cam(2., 928. / 1023. / 14., 95. / 1023. - 6. * 928. / 1023. / 14., (262144. - 16.) / 117.45, 64., -0.018056996, None), mat(&[0.7509573628, 0.1444227867, 0.1046198505, 0.0008218371, 1.0073975849, -0.008219422, -0.0004999521, -0.0008541772, 1.0013541294])]),
        "CANON_CLOG2-CGAMUT_to_ACES2065-1" => Proc(vec![Op::Curve(2), mat(&cgm)]),
        "CURVE - CANON_CLOG2_to_LINEAR" => Proc(vec![Op::Curve(2)]),
        "CANON_CLOG3-CGAMUT_to_ACES2065-1" => Proc(vec![Op::Curve(3), mat(&cgm)]),
        "CURVE - CANON_CLOG3_to_LINEAR" => Proc(vec![Op::Curve(3)]),
        "PANASONIC_VLOG-VGAMUT_to_ACES2065-1" => Proc(vec![cam(10., 0.241514, 0.598206, 1., 0.00873, 0.01, None), mat(&[0.7246167041, 0.1669152882, 0.1084680077, 0.0213902454, 0.9849081557, -0.0062984011, -0.0092355629, -0.0010569056, 1.0102924685])]),
        "RED_LOG3G10-RWG_to_ACES2065-1" => Proc(vec![cam(10., 0.224282, 0., 155.975327, 2.55975327, -0.01, None), mat(&rwg)]),
        "SONY_SLOG3-SGAMUT3_to_ACES2065-1" => Proc(vec![sl3(), mat(&[0.7529825954, 0.1433702162, 0.1036471884, 0.0217076974, 1.0153188355, -0.0370265329, -0.0094160527, 0.0033704179, 1.0060456349])]),
        "SONY_SLOG3-SGAMUT3.CINE_to_ACES2065-1" => Proc(vec![sl3(), mat(&[0.6387886672, 0.2723514337, 0.0888598991, -0.003915906, 1.0880732309, -0.0841573249, -0.0299072021, -0.0264325799, 1.056339782])]),
        "SONY_SLOG3-SGAMUT3-VENICE_to_ACES2065-1" => Proc(vec![sl3(), mat(&[0.7933297411, 0.0890786256, 0.1175916333, 0.0155810585, 1.0327123069, -0.0482933654, -0.0188647478, 0.0127694121, 1.0060953358])]),
        "SONY_SLOG3-SGAMUT3.CINE-VENICE_to_ACES2065-1" => Proc(vec![sl3(), mat(&[0.6742570921, 0.2205717359, 0.105171172, -0.0093136061, 1.1059588614, -0.0966452553, -0.0382090673, -0.0179383766, 1.0561474439])]),
        "DISPLAY - CIE-XYZ-D65_to_REC.1886-REC.709" => out(&XYZ_709, Op::Pow([1. / 2.4; 3], neg)),
        "DISPLAY - CIE-XYZ-D65_to_REC.1886-REC.2020" => out(&XYZ_2020, Op::Pow([1. / 2.4; 3], neg)),
        "DISPLAY - CIE-XYZ-D65_to_G2.2-REC.709" => out(&XYZ_709, Op::Pow([1. / 2.2; 3], neg)),
        "DISPLAY - CIE-XYZ-D65_to_sRGB" => out(&XYZ_709, srgb(neg)),
        "DISPLAY - CIE-XYZ-D65_to_G2.6-P3-DCI-BFD" => out(&[2.6902259116, -1.0940019374, -0.4250823477, -0.8200821843, 1.7504809083, 0.0266019542, 0.0362457547, -0.0785808368, 0.9587469937], pw(2.6)),
        "DISPLAY - CIE-XYZ-D65_to_G2.6-P3-D65" => out(&XYZ_P3, Op::Pow([1. / 2.6; 3], neg)),
        "DISPLAY - CIE-XYZ-D65_to_G2.6-P3-D60-BFD" => out(&[2.4282544867, -0.8829845366, -0.3902128536, -0.8298796756, 1.7610102822, 0.025484208, 0.0357496872, -0.0772555867, 0.95796305], pw(2.6)),
        "DISPLAY - CIE-XYZ-D65_to_DCDM-D65" => out(&ID.map(|v| v * 0.9165552797), pw(2.6)),
        "DISPLAY - CIE-XYZ-D65_to_DisplayP3" => out(&XYZ_P3, srgb(true)),
        _ => return Err(format!("transform bawaan \"{name}\" belum didukung")),
    })
}

// ---------- Berkas LUT ----------
fn nums(l: &str) -> Vec<f32> {
    l.split(|c: char| c.is_whitespace() || c == ',').filter_map(|x| x.parse().ok()).collect()
}
fn lut(p: &Path) -> Result<Proc, String> {
    let name = p.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let s = String::from_utf8_lossy(&std::fs::read(p).map_err(|e| format!("{name}: {e}"))?).into_owned();
    let bad = || format!("{name} tidak terbaca");
    let word = |k: &str| s.lines().find_map(|l| l.trim().strip_prefix(k).map(nums));
    match p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase().as_str() {
        "spimtx" => {
            let v: Vec<f32> = nums(&s);
            if v.len() != 12 { return Err(bad()) }
            Ok(Proc(vec![Op::Mat([v[0], v[1], v[2], v[4], v[5], v[6], v[8], v[9], v[10]], [v[3], v[7], v[11]].map(|v| v / 65535.))]))
        }
        "spi1d" => {
            let r = word("From").filter(|v| v.len() == 2).unwrap_or(vec![0., 1.]);
            let body = s.split_once('{').and_then(|x| x.1.split_once('}')).ok_or_else(bad)?.0;
            let t: Vec<V> = body.lines().map(nums).filter(|v| !v.is_empty()).map(|v| if v.len() >= 3 { [v[0], v[1], v[2]] } else { [v[0]; 3] }).collect();
            if t.len() < 2 || r[1] <= r[0] { return Err(bad()) }
            Ok(Proc(vec![Op::Lut1(Arc::new(t), r[0], r[1], false)]))
        }
        "spi3d" => {
            let n = s.lines().nth(2).map(nums).and_then(|v| v.first().copied()).unwrap_or(0.) as usize;
            if !(2..=129).contains(&n) { return Err(bad()) }
            let mut d = vec![[f32::NAN; 3]; n * n * n];
            for v in s.lines().skip(3).map(nums).filter(|v| v.len() >= 6) {
                let i = [v[0] as usize, v[1] as usize, v[2] as usize];
                if i.iter().all(|i| *i < n) { d[i[0] + i[1] * n + i[2] * n * n] = [v[3], v[4], v[5]] }
            }
            if d.iter().any(|v| v[0].is_nan()) { return Err(bad()) }
            Ok(Proc(vec![Op::Lut3(Arc::new(Cube { n, d, lo: [0.; 3], hi: [1.; 3] }))]))
        }
        "cube" => {
            let size = |k: &str| word(k).and_then(|v| v.first().map(|v| *v as usize));
            let three = |k: &str, d: f32| word(k).filter(|v| v.len() == 3).map_or([d; 3], |v| [v[0], v[1], v[2]]);
            let (lo, hi) = (three("DOMAIN_MIN", 0.), three("DOMAIN_MAX", 1.));
            let d: Vec<V> = s.lines().map(str::trim).filter(|l| l.starts_with(|c: char| c.is_ascii_digit() || c == '-' || c == '.' || c == '+')).map(nums).filter(|v| v.len() >= 3).map(|v| [v[0], v[1], v[2]]).collect();
            let (a, b) = (size("LUT_1D_SIZE").unwrap_or(0), size("LUT_3D_SIZE").unwrap_or(0));
            if b > 129 || d.len() != a + b * b * b || (a < 2 && b < 2) || (0..3).any(|i| hi[i] <= lo[i]) { return Err(bad()) }
            let mut v = vec![];
            if a >= 2 { v.push(Op::Lut1(Arc::new(d[..a].to_vec()), lo[0], hi[0], false)) }
            if b >= 2 { v.push(Op::Lut3(Arc::new(Cube { n: b, d: d[a..].to_vec(), lo, hi }))) }
            Ok(Proc(v))
        }
        e => Err(format!("{name}: LUT .{e} belum didukung")),
    }
}

// ---------- Konfigurasi ----------
struct Space {
    name: String,
    alias: Vec<String>,
    display: bool,
    data: bool,
    to: Option<Y>,
    from: Option<Y>,
}
pub struct Config {
    spaces: Vec<Space>,
    roles: HashMap<String, String>,
    views: Vec<(String, Vec<(String, Y)>)>,
    looks: HashMap<String, (String, Y)>,
    transforms: Vec<(String, Y)>,
    default_transform: Option<String>,
    dirs: Vec<PathBuf>,
    made: Mutex<HashMap<String, Result<Arc<Proc>, String>>>,
}
/// Isi node tanpa tag.
fn bare(y: &Y) -> &Y {
    if let Y::Tagged(t) = y { bare(&t.value) } else { y }
}
fn tag(y: &Y) -> String {
    if let Y::Tagged(t) = y { t.tag.to_string().trim_start_matches('!').trim_matches(['<', '>']).to_string() } else { String::new() }
}
fn get<'a>(y: &'a Y, k: &str) -> Option<&'a Y> {
    bare(y).get(k).filter(|v| !v.is_null())
}
fn text(y: &Y, k: &str) -> Option<String> {
    match bare(get(y, k)?) { Y::String(s) => Some(s.clone()), Y::Number(n) => Some(n.to_string()), Y::Bool(b) => Some(b.to_string()), _ => None }
}
fn floats(y: &Y, k: &str) -> Option<Vec<f64>> {
    match bare(get(y, k)?) { Y::Sequence(s) => s.iter().map(|v| v.as_f64()).collect(), v => v.as_f64().map(|v| vec![v]) }
}
fn three(y: &Y, k: &str, d: f64) -> [f64; 3] {
    floats(y, k).filter(|v| !v.is_empty()).map_or([d; 3], |v| std::array::from_fn(|i| *v.get(i).unwrap_or(&v[0])))
}
fn seq<'a>(y: &'a Y, k: &str) -> &'a [Y] {
    get(y, k).and_then(|v| bare(v).as_sequence()).map_or(&[], |v| v)
}
const SRC: &[&str] = &["lin_rec709_srgb", "lin_rec709", "linear rec.709 (srgb)", "utility - linear - srgb", "utility - linear - rec.709", "lin_srgb", "linear srgb", "linear bt.709", "linear rec.709", "scene-linear rec.709-srgb", "srgb - linear"];
type Depth = usize;
impl Config {
    pub fn parse(s: &str, dir: &Path) -> Result<Config, String> {
        // Tag verbatim "!<View>" dianggap bukan tag lokal oleh pembaca YAML, jadi ditulis "!View".
        let mut t = String::with_capacity(s.len());
        for (i, p) in s.split("!<").enumerate() {
            match p.split_once('>').filter(|q| i > 0 && q.0.bytes().all(|b| b.is_ascii_alphanumeric())) { Some((a, b)) => { t.push('!'); t += a; t += b } None => { if i > 0 { t += "!<" } t += p } }
        }
        let y = Y::deserialize(serde_yaml_ng::Deserializer::from_str(&t)).map_err(|e| format!("Berkas .ocio tidak terbaca: {e}"))?;
        if y.get("ocio_profile_version").is_none() { return Err("Ini bukan konfigurasi OpenColorIO".into()) }
        let space = |v: &Y, display: bool| -> Option<Space> {
            let p = |a: &[&str]| a.iter().find_map(|k| get(v, k).cloned());
            Some(Space { name: text(v, "name")?, alias: seq(v, "aliases").iter().filter_map(|a| a.as_str().map(String::from)).collect(), display, data: text(v, "isdata").as_deref() == Some("true"),
                to: p(&["to_scene_reference", "to_display_reference", "to_reference"]), from: p(&["from_scene_reference", "from_display_reference", "from_reference"]) })
        };
        let mut spaces: Vec<Space> = seq(&y, "colorspaces").iter().filter_map(|v| space(v, false)).collect();
        spaces.extend(seq(&y, "display_colorspaces").iter().filter_map(|v| space(v, true)));
        let map = |k: &str| get(&y, k).and_then(|m| bare(m).as_mapping().cloned()).unwrap_or_default();
        let shared: Vec<(String, Y)> = seq(&y, "shared_views").iter().filter_map(|v| Some((text(v, "name")?, v.clone()))).collect();
        let mut views: Vec<(String, Vec<(String, Y)>)> = map("displays").iter().filter_map(|(k, v)| Some((k.as_str()?.to_string(), bare(v).as_sequence()?.iter().flat_map(|w| {
            if tag(w) == "Views" { bare(w).as_sequence().into_iter().flatten().filter_map(|n| shared.iter().find(|s| Some(s.0.as_str()) == n.as_str()).cloned()).collect::<Vec<_>>() } else { text(w, "name").map(|n| (n, w.clone())).into_iter().collect() }
        }).collect()))).collect();
        // Urutan dan pilihan yang dianjurkan pembuat konfigurasi.
        let active = |k: &str| -> Vec<String> { match get(&y, k).map(bare) { Some(Y::Sequence(s)) => s.iter().filter_map(|v| v.as_str().map(String::from)).collect(), Some(Y::String(s)) => s.split(',').map(|v| v.trim().to_string()).collect(), _ => vec![] } };
        let (ad, av) = (active("active_displays"), active("active_views"));
        let order = |l: &[String], n: &String| l.iter().position(|x| x == n);
        if views.iter().any(|v| ad.contains(&v.0)) { views.retain(|v| ad.contains(&v.0)); views.sort_by_key(|v| order(&ad, &v.0)) }
        for (_, v) in &mut views { if v.iter().any(|v| av.contains(&v.0)) { v.retain(|v| av.contains(&v.0)); v.sort_by_key(|v| order(&av, &v.0)) } }
        let mut dirs: Vec<PathBuf> = match get(&y, "search_path").map(bare) { Some(Y::Sequence(s)) => s.iter().filter_map(|v| v.as_str()).map(|p| dir.join(p)).collect(), Some(Y::String(s)) => s.split(':').filter(|s| !s.is_empty()).map(|p| dir.join(p)).collect(), _ => vec![] };
        dirs.push(dir.to_path_buf());
        Ok(Config {
            spaces, views, dirs,
            roles: map("roles").iter().filter_map(|(k, v)| Some((k.as_str()?.to_string(), v.as_str()?.to_string()))).collect(),
            looks: seq(&y, "looks").iter().filter_map(|l| Some((text(l, "name")?, (text(l, "process_space")?, get(l, "transform")?.clone())))).collect(),
            transforms: seq(&y, "view_transforms").iter().filter_map(|v| Some((text(v, "name")?, v.clone()))).collect(),
            default_transform: text(&y, "default_view_transform"),
            made: Mutex::default(),
        })
    }
    /// Baca dari disk sekali; dibaca ulang bila berkasnya berubah.
    pub fn open(p: &str) -> Result<Arc<Config>, String> {
        type Entry = (String, Option<std::time::SystemTime>, Result<Arc<Config>, String>);
        static C: Mutex<Vec<Entry>> = Mutex::new(vec![]);
        let p = p.trim();
        let t = std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let mut c = C.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = c.iter().find(|e| e.0 == p && e.1 == t) { return e.2.clone() }
        let path = Path::new(p);
        let r = std::fs::read_to_string(path).map_err(|_| "Berkas .ocio tidak ditemukan".to_string()).and_then(|s| Config::parse(&s, path.parent().unwrap_or(Path::new("."))).map(Arc::new));
        c.retain(|e| e.0 != p);
        if c.len() > 7 { let _ = c.remove(0); }
        c.push((p.into(), t, r.clone()));
        r
    }
    pub fn displays(&self) -> Vec<String> {
        self.views.iter().map(|v| v.0.clone()).collect()
    }
    pub fn views(&self, display: &str) -> Vec<String> {
        self.views.iter().find(|v| v.0 == display).map_or(vec![], |v| v.1.iter().map(|v| v.0.clone()).collect())
    }
    pub fn spaces(&self) -> Vec<String> {
        self.spaces.iter().filter(|s| !s.display).map(|s| s.name.clone()).collect()
    }
    fn find(&self, n: &str) -> Result<&Space, String> {
        let n = self.roles.get(n).map_or(n, |r| r.as_str());
        self.spaces.iter().find(|s| s.name == n).or_else(|| self.spaces.iter().find(|s| s.name.eq_ignore_ascii_case(n) || s.alias.iter().any(|a| a.eq_ignore_ascii_case(n)))).ok_or_else(|| format!("ruang warna \"{n}\" tidak ada di konfigurasi ini"))
    }
    fn file(&self, n: &str) -> Result<PathBuf, String> {
        let p = PathBuf::from(n);
        if p.is_absolute() { return Ok(p) }
        self.dirs.iter().map(|d| d.join(n)).find(|p| p.is_file()).ok_or_else(|| format!("LUT \"{n}\" tidak ditemukan"))
    }
    fn tf(&self, y: &Y, d: Depth) -> Result<Proc, String> {
        if d > 24 { return Err("konfigurasi ini merujuk dirinya sendiri".into()) }
        let inv = text(y, "direction").is_some_and(|s| s.eq_ignore_ascii_case("inverse"));
        let style = text(y, "style").unwrap_or_default().to_lowercase();
        let kind = tag(y);
        // Log ditulis arah majunya: dari linear ke log.
        let one = |o: Op| Proc(vec![o]);
        let p = match kind.as_str() {
            "GroupTransform" => seq(y, "children").iter().try_fold(Proc::default(), |p, c| Ok::<_, String>(p.then(self.tf(c, d + 1)?)))?,
            "MatrixTransform" => {
                let m = floats(y, "matrix").unwrap_or_else(|| vec![1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.]);
                let o = floats(y, "offset").unwrap_or_default();
                if m.len() != 16 { return Err("matriks tidak lengkap".into()) }
                one(Op::Mat([0, 1, 2, 4, 5, 6, 8, 9, 10].map(|i| m[i] as f32), std::array::from_fn(|i| o.get(i).copied().unwrap_or(0.) as f32)))
            }
            "ExponentTransform" => one(Op::Pow(three(y, "value", 1.).map(|v| v as f32), style == "mirror")),
            "ExponentWithLinearTransform" => {
                let f = |k| three(y, k, 0.).map(|v| v as f32);
                if f("offset").contains(&0.) { one(Op::Pow(f("gamma"), false)) } else { one(Op::Foot { g: f("gamma"), o: f("offset"), inv: false, mirror: style == "mirror" }) }
            }
            "LogTransform" => one(log_op(floats(y, "base").map_or(2., |v| v[0]), [1.; 3], [0.; 3], [1.; 3], [0.; 3], None, None, false)),
            "LogAffineTransform" | "LogCameraTransform" => {
                let brk = (kind == "LogCameraTransform").then(|| three(y, "lin_side_break", 0.));
                let sl = get(y, "linear_slope").map(|_| three(y, "linear_slope", 1.));
                one(log_op(floats(y, "base").map_or(2., |v| v[0]), three(y, "log_side_slope", 1.), three(y, "log_side_offset", 0.), three(y, "lin_side_slope", 1.), three(y, "lin_side_offset", 0.), brk, sl, false))
            }
            "FileTransform" => {
                let s = text(y, "src").ok_or("FileTransform tanpa berkas")?;
                lut(&self.file(&s)?)?
            }
            "BuiltinTransform" => builtin(&text(y, "style").unwrap_or_default())?,
            "CDLTransform" => {
                let f = |k, d| three(y, k, d).map(|v| v as f32);
                one(Op::Cdl { s: f("slope", 1.), o: f("offset", 0.), p: f("power", 1.), sat: floats(y, "sat").or(floats(y, "saturation")).map_or(1., |v| v[0] as f32), inv: false })
            }
            "RangeTransform" => { let f = |k| floats(y, k).map(|v| v[0] as f32); one(Op::Range([f("min_in_value"), f("max_in_value"), f("min_out_value"), f("max_out_value")])) }
            "ColorSpaceTransform" => self.between(&text(y, "src").unwrap_or_default(), &text(y, "dst").unwrap_or_default(), d + 1)?,
            "AllocationTransform" => Proc::default(),
            k => return Err(format!("{k} belum didukung")),
        };
        if inv { p.inverse() } else { Ok(p) }
    }
    fn to_ref(&self, s: &Space, d: Depth) -> Result<Proc, String> {
        if s.data { return Ok(Proc::default()) }
        match (&s.to, &s.from) { (Some(t), _) => self.tf(t, d + 1), (_, Some(f)) => self.tf(f, d + 1)?.inverse(), _ => Ok(Proc::default()) }
    }
    fn from_ref(&self, s: &Space, d: Depth) -> Result<Proc, String> {
        if s.data { return Ok(Proc::default()) }
        match (&s.from, &s.to) { (Some(f), _) => self.tf(f, d + 1), (_, Some(t)) => self.tf(t, d + 1)?.inverse(), _ => Ok(Proc::default()) }
    }
    /// Dari acuan adegan ke acuan layar.
    fn scene_to_display(&self, name: Option<&str>, d: Depth) -> Result<Proc, String> {
        let t = name.or(self.default_transform.as_deref());
        let v = self.transforms.iter().find(|v| Some(v.0.as_str()) == t).or(if name.is_none() { self.transforms.first() } else { None }).ok_or("view transform tidak ditemukan")?;
        match (get(&v.1, "from_scene_reference").or(get(&v.1, "from_reference")), get(&v.1, "to_scene_reference").or(get(&v.1, "to_reference"))) {
            (Some(t), _) => self.tf(t, d + 1),
            (_, Some(t)) => self.tf(t, d + 1)?.inverse(),
            // Transform yang hanya bekerja di acuan layar didahului transform bawaan.
            _ if name.is_some() => {
                let p = self.scene_to_display(None, d + 1)?;
                match (get(&v.1, "from_display_reference"), get(&v.1, "to_display_reference")) { (Some(t), _) => Ok(p.then(self.tf(t, d + 1)?)), (_, Some(t)) => Ok(p.then(self.tf(t, d + 1)?.inverse()?)), _ => Ok(p) }
            }
            _ => Err(format!("view transform \"{}\" kosong", v.0)),
        }
    }
    fn between(&self, a: &str, b: &str, d: Depth) -> Result<Proc, String> {
        let (x, y) = (self.find(a)?, self.find(b)?);
        if x.name == y.name || x.data || y.data { return Ok(Proc::default()) }
        let mut p = self.to_ref(x, d)?;
        if x.display != y.display {
            let s = self.scene_to_display(None, d)?;
            p = p.then(if y.display { s } else { s.inverse()? });
        }
        Ok(p.then(self.from_ref(y, d)?))
    }
    /// Ruang di konfigurasi ini yang sama dengan isi proyek: Rec.709 linear.
    fn source(&self) -> Result<Proc, String> {
        if let Some(n) = SRC.iter().find_map(|n| self.find(n).ok()) { return self.to_ref(n, 0) }
        // Konfigurasi tanpa ruang itu dijembatani lewat ACES2065-1.
        let a = self.find("aces_interchange").or_else(|_| self.find("ACES2065-1")).or_else(|_| self.find("aces2065_1")).map_err(|_| "konfigurasi ini tidak memuat ruang Rec.709 linear atau ACES2065-1")?;
        Ok(Proc(vec![mat(&mmul(&AP1_AP0, &minv(&AP1_709).unwrap()))]).then(self.to_ref(a, 0)?))
    }
    fn keep(&self, k: String, f: impl FnOnce() -> Result<Proc, String>) -> Result<Arc<Proc>, String> {
        if let Some(p) = self.made.lock().unwrap().get(&k) { return p.clone() }
        let p = f().map(Arc::new);
        self.made.lock().unwrap().insert(k, p.clone());
        p
    }
    /// Rec.709 linear ke kode layar untuk pasangan display dan view.
    pub fn view(&self, display: &str, view: &str) -> Result<Arc<Proc>, String> {
        self.keep(format!("v\u{1}{display}\u{1}{view}"), || {
            let y = &self.views.iter().find(|v| v.0 == display).and_then(|v| v.1.iter().find(|v| v.0 == view)).ok_or("tampilan ini tidak ada di konfigurasi")?.1;
            let mut p = self.source()?;
            for l in text(y, "looks").unwrap_or_default().split([',', ':']).map(str::trim).filter(|l| !l.is_empty()) {
                let (back, n) = match l.strip_prefix('-') { Some(n) => (true, n), None => (false, l.trim_start_matches('+')) };
                let (space, t) = self.looks.get(n.trim()).ok_or_else(|| format!("look \"{n}\" tidak ada"))?;
                let s = self.find(space)?;
                let t = self.tf(t, 0)?;
                p = p.then(self.from_ref(s, 0)?).then(if back { t.inverse()? } else { t }).then(self.to_ref(s, 0)?);
            }
            if let Some(t) = text(y, "view_transform") {
                let c = text(y, "display_colorspace").filter(|c| c != "<USE_DISPLAY_NAME>").unwrap_or_else(|| display.into());
                return Ok(p.then(self.scene_to_display(Some(&t), 0)?).then(self.from_ref(self.find(&c)?, 0)?));
            }
            let c = text(y, "colorspace").ok_or("tampilan tanpa ruang warna")?;
            let s = self.find(&c)?;
            // Tampilan mentah: angka linear apa adanya.
            if s.data { return Ok(Proc::default()) }
            if s.display { p = p.then(self.scene_to_display(None, 0)?) }
            Ok(p.then(self.from_ref(s, 0)?))
        })
    }
    /// Ruang warna sebuah footage ke Rec.709 linear; `back` untuk arah sebaliknya.
    pub fn space(&self, name: &str, back: bool) -> Result<Arc<Proc>, String> {
        self.keep(format!("s\u{1}{name}\u{1}{back}"), || {
            let s = self.find(name)?;
            if s.data { return Ok(Proc::default()) }
            if s.display { return Err("ruang layar tidak bisa dipakai sebagai masukan".into()) }
            if back { Ok(self.source()?.then(self.from_ref(s, 0)?)) } else { Ok(self.to_ref(s, 0)?.then(self.source()?.inverse()?)) }
        })
    }
}
