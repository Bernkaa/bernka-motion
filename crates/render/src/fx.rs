//! Implementasi efek. Semua jarak parameter dalam piksel layer lalu dikalikan `buf.scale`.
use crate::buf::*;
use crate::{Buf, Renderer};
use bm_core::eval::Params;
use bm_core::expr::{hsl_to_rgb, rgb_to_hsl};
use bm_core::noise::{hash, noise1, noise3, rnd};
use bm_core::{Comp, Group, Layer, Value};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};

pub struct Ctx<'a, 'r> {
    pub r: &'a Renderer<'r>,
    pub comp: &'a Comp,
    pub layer: &'a Layer,
    pub t: f64,
    /// Ukuran layer dalam piksel layer.
    pub size: [f64; 2],
    pub depth: u32,
    /// Indeks efek ini di dalam layer (untuk Echo).
    pub index: usize,
}

/// Penggambar efek plugin, dipasang oleh aplikasi.
pub static PLUGIN: std::sync::OnceLock<fn(Buf, &Params, &Ctx) -> Buf> = std::sync::OnceLock::new();
/// Naik setiap kali plugin gagal atau tidak ada; frame yang terkena tidak boleh disimpan ke disk.
pub static FAULTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Efek yang hasilnya bergantung pada waktu atau layer lain walau parameternya tetap.
pub fn time_dependent(kind: &str) -> bool {
    if kind.starts_with(bm_core::plugin::PREFIX) { return bm_core::plugin::find(kind).is_some_and(|e| e.moving(&time_dependent)) }
    kind.starts_with(bm_core::registry::PLUGIN) || crate::fx3::time_dependent(kind) || crate::fx4::time_dependent(kind) || crate::fx10::time_dependent(kind) || crate::fx11::time_dependent(kind) || crate::fx17::time_dependent(kind) || matches!(kind, "fx.wave" | "fx.ripple" | "fx.shake" | "fx.displace" | "fx.spectrum" | "fx.waveform" | "fx.setmatte" | "fx.noise" | "fx.grain" | "fx.particles" | "fx.snow" | "fx.glitch" | "fx.scan" | "fx.vhs" | "fx.echo" | "fx.postime" | "fx.gwipe" | "fx.planar" | "fx.shatter" | "fx.cards" | "fx.degrain" | "fx.stroke")
}

/// Entri yang tidak mengubah gambar sendiri (Posterize Time ditangani renderer).
pub fn inert(kind: &str) -> bool {
    crate::fx2::is_audio(kind) || matches!(kind, "fx.postime" | "fx.slider" | "fx.angle" | "fx.checkbox" | "fx.color" | "fx.point" | "fx.point3" | "fx.menu" | "fx.layerctl" | "fx.camtrack" | "fx.replicate" | "fx.deform" | "fx.environ" | "fx.reflect3d" | "fx.ao" | "fx.part")
}

const MAX_PAD: f32 = 1500.;
pub(crate) fn pad_for(px: f32) -> usize {
    px.clamp(0., MAX_PAD).ceil() as usize
}
pub(crate) fn rot2(x: f32, y: f32, a: f32) -> (f32, f32) {
    let (s, c) = a.sin_cos();
    (x * c - y * s, x * s + y * c)
}
/// Arah kompas: 0° = atas, searah jarum jam.
pub(crate) fn compass(deg: f32) -> (f32, f32) {
    let a = deg.to_radians();
    (a.sin(), -a.cos())
}
pub(crate) fn fbm(x: f32, y: f32, z: f32, oct: f32, sub: f32, seed: u32, ty: usize) -> f32 {
    let (mut s, mut a, mut f, mut w) = (0., 1., 1., 0.);
    let n = oct.clamp(1., 12.);
    for i in 0..n.ceil() as u32 {
        // Oktaf pecahan membuat Complexity mulus saat dianimasikan.
        let k = (n - i as f32).min(1.) * a;
        let v = noise3(x * f, y * f, z + i as f32 * 5.3, seed.wrapping_add(i * 1013));
        s += k * match ty { 0 => v, 1 => v.abs() * 2. - 0.6, _ => 1. - v.abs() * 2.2 };
        w += k;
        a *= sub;
        f *= 2.03;
    }
    s / w
}
/// Nilai yang kembali tepat ke awal setelah `c` satuan evolusi.
pub(crate) fn looped(c: f32, e: f32, f: impl Fn(f32) -> f32) -> f32 {
    let t = e.rem_euclid(c);
    let k = t / c;
    f(t) * (1. - k) + f(t - c) * k
}
/// Tumpuk warna generator di atas (atau ganti) isi buffer.
fn compose(b: &mut Buf, over_src: bool, f: impl Fn(f32, f32) -> Px + Sync) {
    b.map(|x, y, p| {
        let g = f(x as f32 + 0.5, y as f32 + 0.5);
        if over_src { over(g, p) } else { g }
    });
}
pub(crate) fn channel(p: Px, c: usize) -> f32 {
    let u = unmul(p);
    match c { 0 => u[0], 1 => u[1], 2 => u[2], 3 => p[3], _ => luma(u) }
}
/// Kurva monoton (Fritsch–Carlson) menjadi LUT 1024 langkah.
/// Kurva Brightness/Contrast cara baru: ujung hitam dan putih tetap di tempat.
/// Bentuk kurvanya mengikuti hasil pengukuran proyek psd-tools (lisensi MIT).
fn tone_lut(br: f32, c: f32) -> Vec<f32> {
    let d = 25. / 255. * c as f64;
    // Spline kubik alami lewat empat titik.
    let (x, y) = ([0., 63. / 255., 191. / 255., 1.], [0., 63. / 255. - d, 191. / 255. + d, 1.]);
    let h = [x[1] - x[0], x[2] - x[1], x[3] - x[2]];
    let s: [f64; 3] = std::array::from_fn(|i| (y[i + 1] - y[i]) / h[i]);
    let (a, b, e, r1, r2) = (2. * (h[0] + h[1]), h[1], 2. * (h[1] + h[2]), 6. * (s[1] - s[0]), 6. * (s[2] - s[1]));
    let det = a * e - b * b;
    let m = [0., (r1 * e - b * r2) / det, (a * r2 - b * r1) / det, 0.];
    let spline = |t: f64| { let i = if t < x[1] { 0 } else if t < x[2] { 1 } else { 2 }; let (u, v) = (x[i + 1] - t, t - x[i]); (m[i] * u.powi(3) + m[i + 1] * v.powi(3)) / (6. * h[i]) + (y[i] / h[i] - m[i] * h[i] / 6.) * u + (y[i + 1] / h[i] - m[i + 1] * h[i] / 6.) * v };
    let (bv, k) = (br as f64, br.abs() as f64);
    let bump = |t: f64| bv * t * (1. - t) * 0.5 * (k * (1.65 * t.powf(0.35) - t.powi(10)) + (1. - k) * (1.96 * t.powf(0.4) + t.powi(4)) + t.powf(1.25));
    let q: Vec<[f64; 2]> = (0..1024).map(|i| { let t = i as f64 / 1023.; let z = bump(t); [t - z, spline(t) + z] }).collect();
    let mut j = 0;
    (0..1024).map(|i| {
        let t = i as f64 / 1023.;
        while j + 2 < q.len() && q[j + 1][0] < t { j += 1 }
        let (a, b) = (q[j], q[j + 1]);
        (a[1] + (b[1] - a[1]) * ((t - a[0]) / (b[0] - a[0]).max(1e-9)).clamp(0., 1.)).clamp(0., 1.) as f32
    }).collect()
}
/// Hue/Saturation dengan urutan dan rumus Photoshop: Lightness mencampur ke hitam atau putih lebih dulu.
fn hue_ps(mut b: Buf, p: &Params) -> Buf {
    let n = |k: &str| p.n(k);
    let light = |v: f32, l: f32| if l > 0. { v * (1. - l) + l } else { v * (1. + l) };
    let sat = |s: f64, k: f64| (if k > 0. { s / (1. - k + 0.01) } else { s * (1. + k) }).clamp(0., 1.);
    if p.b("colorize") {
        let (h, s, l) = (n("c_hue") / 360., n("c_sat") / 100., n("c_light") as f32 / 100.);
        b.map_rgb(|c| { let v = rgb_to_hsl(c[0].clamp(0., 1.) as f64, c[1].clamp(0., 1.) as f64, c[2].clamp(0., 1.) as f64)[2] as f32; hsl_to_rgb(h.rem_euclid(1.), s, light(v, l).clamp(0., 1.) as f64).map(|v| v as f32) });
        return b;
    }
    let (h, s, l) = (n("hue") / 360., n("sat") / 100., n("light") as f32 / 100.);
    let band: Vec<[f64; 3]> = (0..6).map(|i| [n(&format!("h{i}")) / 360., n(&format!("s{i}")) / 100., n(&format!("l{i}")) / 100.]).collect();
    let some = band.iter().flatten().any(|v| v.abs() > 1e-6);
    // Empat sudut tiap rentang: mulai memudar, penuh, penuh, habis. Bawaannya sama dengan Photoshop.
    let set: Vec<f64> = p.get("ranges").text().split([',', ';']).filter_map(|v| v.trim().parse().ok()).collect();
    let rng: Vec<[f64; 4]> = (0..6).map(|i| std::array::from_fn(|k| if set.len() == 24 { set[i * 4 + k] } else { i as f64 * 60. + [-45., -15., 15., 45.][k] })).collect();
    b.map_rgb(|c| {
        let c = c.map(|v| light(v.clamp(0., 1.), l));
        hsl(c, |v| {
            let mut q = [0f64; 3];
            if some {
                // Tiap rentang penuh selebar 30 derajat lalu memudar 30 derajat di kedua sisinya.
                let mut sv = vec![];
                for (k, r) in band.iter().zip(&rng) {
                    let at = |a: f64| (a - r[0]).rem_euclid(360.);
                    let (x, a, b, c) = (at(v[0] * 360.), at(r[1]), at(r[2]), at(r[3]));
                    let w = if x < a { x / a.max(1e-6) } else if x <= b { 1. } else if x < c { (c - x) / (c - b).max(1e-6) } else { 0. };
                    q[0] += k[0] * w;
                    q[2] = (q[2] + k[2] * w).clamp(-1., 1.);
                    if k[1] != 0. && w > 0. { sv.push(k[1] * if k[1] > 0. { 1. - (1. - w).powf(1.5 / (1. - k[1].powi(4) + 0.05)) } else { w }) }
                }
                if q[2] != 0. {
                    // Lightness per rentang bekerja di ruang HSV: abu-abu tidak ikut berubah.
                    let mut val = v[2] + v[1] * v[2].min(1. - v[2]);
                    let mut s = if val > 0. { 2. * (1. - v[2] / val) } else { 0. };
                    if q[2] > 0. { s *= 1. - q[2] } else { let d = 1. / (s + 1e-3); val *= 1. + q[2] * s; s = (1. + (d - 1.) / (-q[2] - d + 1e-3)).clamp(0., 1.) }
                    let l = val * (1. - s / 2.);
                    v[2] = l;
                    v[1] = if l > 0. && l < 1. { (val - l) / l.min(1. - l) } else { 0. };
                }
                v[1] = sat(v[1], s);
                for k in sv { v[1] = sat(v[1], k) }
            } else { v[1] = sat(v[1], s) }
            v[0] = (v[0] + h + q[0]).rem_euclid(1.);
        })
    });
    b
}
pub fn curve_lut(pts: &[[f64; 2]]) -> Vec<f32> {
    let mut p = pts.to_vec();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]));
    p.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-6);
    if p.len() < 2 {
        return (0..1024).map(|i| i as f32 / 1023.).collect();
    }
    let n = p.len();
    let d: Vec<f64> = p.windows(2).map(|w| (w[1][1] - w[0][1]) / (w[1][0] - w[0][0])).collect();
    let mut m: Vec<f64> = (0..n).map(|i| if i == 0 { d[0] } else if i == n - 1 { d[n - 2] } else if d[i - 1] * d[i] <= 0. { 0. } else { (d[i - 1] + d[i]) / 2. }).collect();
    for i in 0..n - 1 {
        if d[i] == 0. {
            m[i] = 0.;
            m[i + 1] = 0.;
            continue;
        }
        let (a, b) = (m[i] / d[i], m[i + 1] / d[i]);
        let s = a * a + b * b;
        if s > 9. {
            m[i] = 3. / s.sqrt() * a * d[i];
            m[i + 1] = 3. / s.sqrt() * b * d[i];
        }
    }
    (0..1024).map(|k| {
        let x = k as f64 / 1023.;
        if x <= p[0][0] { return p[0][1] as f32 }
        if x >= p[n - 1][0] { return p[n - 1][1] as f32 }
        let i = p.partition_point(|q| q[0] <= x) - 1;
        let h = p[i + 1][0] - p[i][0];
        let t = (x - p[i][0]) / h;
        let (t2, t3) = (t * t, t * t * t);
        ((2. * t3 - 3. * t2 + 1.) * p[i][1] + (t3 - 2. * t2 + t) * h * m[i] + (-2. * t3 + 3. * t2) * p[i + 1][1] + (t3 - t2) * h * m[i + 1]) as f32
    }).collect()
}
#[inline]
fn lut(l: &[f32], x: f32) -> f32 {
    let f = x.clamp(0., 1.) * (l.len() - 1) as f32;
    let i = f as usize;
    if i + 1 >= l.len() { l[l.len() - 1] } else { lerp(l[i], l[i + 1], f - i as f32) }
}
pub(crate) fn hsl(c: [f32; 3], f: impl Fn(&mut [f64; 3])) -> [f32; 3] {
    let mut h = rgb_to_hsl(c[0].clamp(0., 1.) as f64, c[1].clamp(0., 1.) as f64, c[2].clamp(0., 1.) as f64);
    f(&mut h);
    hsl_to_rgb(h[0], h[1].clamp(0., 1.), h[2].clamp(0., 1.)).map(|v| v as f32)
}
/// Jarak ke tepi alpha: >0 melebar, <0 menyusut. Dipakai choker dan outline.
pub(crate) fn spread(b: &Buf, r: f32) -> Buf {
    // Dilasi lingkaran dipisah menjadi beberapa langkah kotak + diagonal kecil.
    // Hanya alpha yang dihitung, dan petak yang seluruh sekitarnya seragam dilewati: biasanya sebagian besar bidang.
    const Z: usize = 32;
    let (w, h) = (b.w, b.h);
    let (gw, gh) = (w.div_ceil(Z), h.div_ceil(Z));
    let mut a: Vec<f32> = b.px.par_iter().map(|p| p[3]).collect();
    let mut left = r.abs();
    let grow = r > 0.;
    while left > 0.01 {
        let s = left.min(1.);
        let src = std::mem::take(&mut a);
        let rng: Vec<[f32; 2]> = (0..gw * gh).into_par_iter().map(|i| {
            let (x0, y0) = (i % gw * Z, i / gw * Z);
            (y0..(y0 + Z).min(h)).fold([f32::MAX, f32::MIN], |m, y| src[y * w + x0..y * w + (x0 + Z).min(w)].iter().fold(m, |m, v| [m[0].min(*v), m[1].max(*v)]))
        }).collect();
        // Di luar bidang dianggap kosong.
        let still: Vec<bool> = (0..gw * gh).map(|i| {
            let (x, y) = ((i % gw) as i32, (i / gw) as i32);
            let v = rng[i];
            v[0] == v[1] && (-1..=1).all(|dy| (-1..=1).all(|dx| { let (x, y) = (x + dx, y + dy); let q = if x < 0 || y < 0 || x >= gw as i32 || y >= gh as i32 { [0.; 2] } else { rng[y as usize * gw + x as usize] }; q == v }))
        }).collect();
        let get = |x: i32, y: i32| if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 { 0. } else { src[y as usize * w + x as usize] };
        let at = |x: f32, y: f32| {
            let (x, y) = (x - 0.5, y - 0.5);
            let (fx, fy) = (x.floor(), y.floor());
            let (u, v, i, j) = (x - fx, y - fy, fx as i32, fy as i32);
            lerp(lerp(get(i, j), get(i + 1, j), u), lerp(get(i, j + 1), get(i + 1, j + 1), u), v)
        };
        let diag = std::f32::consts::FRAC_1_SQRT_2 * s;
        a = vec![0.; w * h];
        a.par_chunks_mut(w).enumerate().for_each(|(y, row)| for (k, o) in row.chunks_mut(Z).enumerate() {
            let base = y * w + k * Z;
            if still[y / Z * gw + k] { o.copy_from_slice(&src[base..base + o.len()]); continue }
            for (x, o) in o.iter_mut().enumerate() {
                let (cx, cy, mut a) = ((k * Z + x) as f32 + 0.5, y as f32 + 0.5, src[base + x]);
                if a == if grow { 1. } else { 0. } { *o = a; continue }
                for (dx, dy) in [(s, 0.), (-s, 0.), (0., s), (0., -s), (diag, diag), (-diag, diag), (diag, -diag), (-diag, -diag)] {
                    let q = at(cx + dx, cy + dy);
                    a = if grow { a.max(q) } else { a.min(q) };
                }
                *o = a;
            }
        });
        left -= s;
    }
    let mut o = b.like();
    o.px.par_iter_mut().zip(&a).for_each(|(o, a)| *o = [*a; 4]);
    o
}

pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let Some(o) = crate::fx8::options(p.group) else { return raw(b, p, cx) };
    if crate::fx8::idle(o, p) { return b }
    let old = b.clone();
    crate::fx8::limit(old, raw(b, p, cx), o, p, cx)
}
fn raw(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let lt = cx.layer.local(cx.t);
    if crate::fx17::handles(&p.group.kind) && (bm_core::registry::wide(p.group) || crate::fx17::NEW.contains(&p.group.kind.as_str())) { return crate::fx17::apply(b, p, cx) }
    let mut b = b;
    match p.group.kind.as_str() {
        // ---------- Blur ----------
        "fx.gaussian" | "fx.box" => {
            let r = p.f("radius").max(0.) * s;
            let (dir, edge) = (p.i("dir"), p.b("edge"));
            let (x, y) = (if dir == 2 { 0. } else { r }, if dir == 1 { 0. } else { r });
            if r < 0.05 {
                return b;
            }
            if p.group.kind == "fx.box" {
                let it = p.i("iter").clamp(1, 10);
                if !edge { b = b.pad(pad_for(r * it as f32 + 1.)) }
                box_blur(&b, x, y, it, edge)
            } else {
                if !edge { b = b.pad(pad_for(r * 1.5 + 1.)) }
                gauss(&b, x / 2., y / 2., edge)
            }
        }
        "fx.directional" => {
            let l = p.f("length") * s;
            if l < 0.3 { return b }
            b = b.pad(pad_for(l));
            let (dx, dy) = compass(p.f("angle"));
            let n = ((l * 2.) as i32).clamp(3, 160);
            b.gen_near(l, |x, y| {
                let mut a = [0f32; 4];
                for i in 0..n {
                    let k = (i as f32 / (n - 1) as f32 * 2. - 1.) * l;
                    let q = b.sample(x + dx * k, y + dy * k);
                    for c in 0..4 { a[c] += q[c] }
                }
                mul(a, 1. / n as f32)
            })
        }
        "fx.radial" => {
            let (c, am, spin) = (b.to_px(p.v2("center")), p.f("amount"), p.i("type") == 0);
            if am < 0.05 { return b }
            const N: i32 = 48;
            b.gen(|x, y| {
                let (dx, dy) = (x - c[0], y - c[1]);
                let mut a = [0f32; 4];
                for i in 0..N {
                    let k = i as f32 / (N - 1) as f32 - 0.5;
                    let (u, v) = if spin { rot2(dx, dy, k * am.to_radians()) } else { let z = 1. + k * am / 100.; (dx * z, dy * z) };
                    let q = b.sample(c[0] + u, c[1] + v);
                    for c in 0..4 { a[c] += q[c] }
                }
                mul(a, 1. / N as f32)
            })
        }
        "fx.sharpen" | "fx.unsharp" => {
            let un = p.group.kind == "fx.unsharp";
            let (am, r, th) = (p.f("amount") / 100., if un { p.f("radius") * s } else { 0.8 }, if un { p.f("threshold") / 255. } else { 0. });
            let g = gauss(&b, r, r, true);
            b.map(|x, y, q| {
                let m = g.px[y * g.w + x];
                let f = |c: usize| { let d = q[c] - m[c]; if d.abs() < th { q[c] } else { (q[c] + d * am).max(0.).min(q[3].max(q[c])) } };
                [f(0), f(1), f(2), q[3]]
            });
            b
        }
        "fx.bilateral" => {
            let (r, th) = ((p.f("radius") * s).clamp(1., 40.), p.f("threshold") / 100.);
            let st = (r / 5.).max(1.);
            // Bobot jarak sama untuk semua piksel; bobot warna memakai pendekatan eksponen yang murah.
            let near: [f32; 121] = std::array::from_fn(|i| { let (u, v) = (i as i32 % 11 - 5, i as i32 / 11 - 5); (-(u * u + v * v) as f32 / 14.).exp() });
            let fall = |d: f32| { let v = (1. - d / 64.).max(0.); let v = v * v; let v = v * v; let v = v * v; let v = v * v; let v = v * v; v * v };
            b.gen(|x, y| {
                let c = b.sample(x, y);
                let (mut a, mut w) = ([0f32; 4], 0.);
                for j in -5..=5 {
                    for i in -5..=5 {
                        let q = b.clamped((x + i as f32 * st) as i32, (y + j as f32 * st) as i32);
                        let d = ((q[0] - c[0]).powi(2) + (q[1] - c[1]).powi(2) + (q[2] - c[2]).powi(2)) / (th * th);
                        let k = near[((j + 5) * 11 + i + 5) as usize] * fall(d);
                        for n in 0..4 { a[n] += q[n] * k }
                        w += k;
                    }
                }
                mul(a, 1. / w)
            })
        }
        "fx.bokeh" => {
            let r = (p.f("radius") * s).min(80.);
            if r < 0.5 { return b }
            let (br, th, n) = (p.f("bright"), p.f("threshold") / 100., p.f("blades").round());
            b = b.pad(pad_for(r) + 1);
            // Sampel tersebar merata di bidang iris; sorotan diberi bobot lebih supaya membentuk cakram.
            let cnt = ((r * r * 0.9) as usize).clamp(48, 420);
            let pts: Vec<(f32, f32)> = (0..cnt).map(|i| {
                let (d, a) = (((i as f32 + 0.5) / cnt as f32).sqrt(), i as f32 * 2.399_963);
                let k = if n >= 3. { let w = TAU / n; (w / 2.).cos() / ((a.rem_euclid(w)) - w / 2.).cos() } else { 1. };
                (a.cos() * d * r * k, a.sin() * d * r * k)
            }).collect();
            let w = b.clone();
            let gain = |q: Px| 1. + br * smooth(th, 1., luma(q));
            b = w.gen_near(r * 1.5, |x, y| {
                let (x, y) = (x as usize, y as usize);
                let (mut a, mut k) = ([0f32; 4], 0f32);
                for (dx, dy) in &pts {
                    let q = w.get((x as f32 + dx).round() as i32, (y as f32 + dy).round() as i32);
                    let g = gain(q);
                    for c in 0..4 { a[c] += q[c] * g }
                    k += g;
                }
                mul(a, 1. / k)
            });
            b
        }
        // ---------- Warna ----------
        "fx.lut" => {
            let (l, a) = (p.get("file"), p.f("amount") / 100.);
            let Some(l) = lut3(l.text()) else { return b };
            b.map_rgb(|c| { let v = l.at(c); std::array::from_fn(|i| lerp(c[i], v[i], a)) });
            b
        }
        "fx.levels" => {
            let ch = p.i("channel");
            let (ib, iw, g, ob, ow) = (p.f("in_black") / 255., p.f("in_white") / 255., 1. / p.f("gamma").max(0.01), p.f("out_black") / 255., p.f("out_white") / 255.);
            let f = |v: f32| lerp(ob, ow, ((v - ib) / (iw - ib).abs().max(1e-4) * (iw - ib + 1e-9).signum()).clamp(0., 1.).powf(g));
            if ch == 4 {
                b.map(|_, _, q| { let u = unmul(q); let a = f(q[3]); [u[0] * a, u[1] * a, u[2] * a, a] });
            } else {
                b.map_rgb(|c| std::array::from_fn(|i| if ch == 0 || ch == i + 1 { f(c[i]) } else { c[i] }));
            }
            b
        }
        "fx.curves" => {
            let l = |k: &str| if let Value::Curve(c) = p.get(k) { curve_lut(&c) } else { curve_lut(&[]) };
            let (m, c) = (l("rgb"), [l("r"), l("g"), l("b")]);
            b.map_rgb(|v| std::array::from_fn(|i| lut(&m, lut(&c[i], v[i]))));
            b
        }
        "fx.brightness" => {
            if !p.b("legacy") {
                let l = tone_lut(p.f("brightness") / 150., p.f("contrast") / 100.);
                b.map_rgb(|v| v.map(|x| lut(&l, x)));
                return b;
            }
            let (br, c) = (p.f("brightness") / 255., p.f("contrast") / 100.);
            let k = if c >= 0. { 1. / (1. - c * 0.99) } else { 1. + c };
            b.map_rgb(|v| v.map(|x| ((x + br - 0.5) * k + 0.5).clamp(0., 1.)));
            b
        }
        "fx.hue" if p.b("ps") => hue_ps(b, p),
        "fx.hue" => {
            let (h, sa, l, col) = (p.n("hue") / 360., p.n("sat") / 100., p.n("light") / 100., p.b("colorize"));
            let (ch, cs, cl) = (p.n("c_hue") / 360., p.n("c_sat") / 50., p.n("c_light") / 100.);
            let band: Vec<[f64; 3]> = (0..6).map(|i| [p.n(&format!("h{i}")) / 360., p.n(&format!("s{i}")) / 100., p.n(&format!("l{i}")) / 100.]).collect();
            let some = band.iter().flatten().any(|v| v.abs() > 1e-6);
            b.map_rgb(|c| hsl(c, |v| {
                if some && !col {
                    // Bobot segitiga antara dua warna terdekat, seperti rentang 60° di roda warna.
                    let x = v[0].rem_euclid(1.) * 6.;
                    let (i, f) = (x as usize % 6, x.fract());
                    let q: [f64; 3] = std::array::from_fn(|k| band[i][k] * (1. - f) + band[(i + 1) % 6][k] * f);
                    let on = (v[1] * 8.).min(1.);
                    v[0] += q[0] * on;
                    v[1] *= if q[1] > 0. { 1. + q[1] * 3. } else { 1. + q[1] };
                    v[2] = if q[2] > 0. { v[2] + (1. - v[2]) * q[2] * on } else { v[2] * (1. + q[2] * on) };
                }
                if col { v[0] = (h + ch).rem_euclid(1.); v[1] = ((sa + 1.) / 2. * cs).clamp(0., 1.); v[2] = if cl > 0. { v[2] + (1. - v[2]) * cl } else { v[2] * (1. + cl) } } else { v[0] = (v[0] + h).rem_euclid(1.); v[1] *= if sa > 0. { 1. + sa * 3. } else { 1. + sa } }
                v[2] = if l > 0. { v[2] + (1. - v[2]) * l } else { v[2] * (1. + l) };
            }));
            b
        }
        "fx.balance" => {
            let g = |a: &str| ["r", "g", "b"].map(|c| p.f(&format!("{a}{c}")) / 100. * 0.5);
            let (sh, mi, hi) = (g("s"), g("m"), g("h"));
            b.map_rgb(|c| {
                let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                let (ws, wh) = (1. - smooth(0., 0.5, y), smooth(0.5, 1., y));
                let wm = 1. - ws - wh;
                std::array::from_fn(|i| (c[i] + sh[i] * ws * 0.6 + mi[i] * wm * 0.8 + hi[i] * wh * 0.6).clamp(0., 1.))
            });
            b
        }
        "fx.exposure" => {
            let (e, o, g) = (2f32.powf(p.f("exposure")), p.f("offset"), 1. / p.f("gamma").max(0.01));
            b.map_rgb(|c| c.map(|v| (((v.max(0.).powf(2.2) * e + o).max(0.)).powf(g / 2.2)).min(16.)));
            b
        }
        "fx.vibrance" => {
            let (v, sa) = (p.f("vibrance") / 100., 1. + p.f("sat") / 100.);
            b.map_rgb(|c| {
                let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                let sp = c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
                let k = (1. + v * (1. - sp.min(1.))) * sa;
                c.map(|x| (y + (x - y) * k).clamp(0., 1.))
            });
            b
        }
        "fx.temperature" => {
            let (t, g) = (p.f("temp") / 100., p.f("tint") / 100.);
            let k = [1. + t * 0.35 + g * 0.1, 1. - g * 0.25, 1. - t * 0.35 + g * 0.1];
            b.map_rgb(|c| std::array::from_fn(|i| (c[i] * k[i]).min(1.)));
            b
        }
        "fx.tint" => {
            let (k, w, a) = (p.c("black"), p.c("white"), p.f("amount") / 100.);
            b.map_rgb(|c| { let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]; std::array::from_fn(|i| lerp(c[i], lerp(k[i], w[i], y), a)) });
            b
        }
        "fx.tritone" => {
            let (h, m, l, bl) = (p.c("high"), p.c("mid"), p.c("low"), p.f("blend") / 100.);
            b.map_rgb(|c| {
                let y = (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]).min(1.);
                std::array::from_fn(|i| lerp(if y < 0.5 { lerp(l[i], m[i], y * 2.) } else { lerp(m[i], h[i], y * 2. - 1.) }, c[i], bl))
            });
            b
        }
        "fx.bw" => {
            let k = [p.f("r") / 100., p.f("g") / 100., p.f("b") / 100.];
            let (yy, cc, mm) = (p.f("yy") / 100., p.f("cc") / 100., p.f("mm") / 100.);
            let ps = p.b("ps");
            let tc = { let c = p.c("color"); [c[0], c[1], c[2]] };
            let tint = p.b("tint").then(|| { let c = p.c("color"); rgb_to_hsl(c[0] as f64, c[1] as f64, c[2] as f64) });
            b.map_rgb(|c| {
                // Bagian warna sekunder: selisih nilai tengah dan terkecil.
                let (lo, hi) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
                let mid = c[0] + c[1] + c[2] - lo - hi;
                let two = if c[2] <= c[0] && c[2] <= c[1] { yy } else if c[0] <= c[1] { cc } else { mm };
                let v = if ps {
                    // Campuran Photoshop: dasar abu-abu, lalu bobot warna sekunder dan primer di atasnya.
                    let one = if c[0] >= c[1] && c[0] >= c[2] { k[0] } else if c[1] >= c[2] { k[1] } else { k[2] };
                    (lo + (mid - lo) * two + (hi - mid) * one).clamp(0., 1.)
                } else { (c[0] * k[0] + c[1] * k[1] + c[2] * k[2] + (mid - lo) * two).clamp(0., 1.) };
                match &tint { Some(_) if ps => crate::blend::set_lum(tc, v), Some(h) => hsl_to_rgb(h[0], h[1], v as f64).map(|v| v as f32), None => [v; 3] }
            });
            b
        }
        "fx.mixer" => {
            let r = |a: &str| ["r", "g", "b"].map(|c| p.f(&format!("{a}{c}")) / 100.);
            let m = [r("r"), r("g"), r("b")];
            let k = ["rc", "gc", "bc"].map(|k| p.f(k) / 100.);
            let mono = p.b("mono");
            b.map_rgb(|c| std::array::from_fn(|i| { let i = if mono { 0 } else { i }; (c[0] * m[i][0] + c[1] * m[i][1] + c[2] * m[i][2] + k[i]).clamp(0., 1.) }));
            b
        }
        "fx.gradmap" => {
            let (st, rev, bl) = (bm_core::value::gradient(p.get("grad").text()), p.b("reverse"), p.f("blend") / 100.);
            let t: Vec<[f32; 3]> = (0..1024).map(|i| { let f = i as f32 / 1023.; bm_core::value::gradient_at(&st, if rev { 1. - f } else { f }) }).collect();
            b.map_rgb(|c| { let q = t[((0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]).clamp(0., 1.) * 1023.).round() as usize]; std::array::from_fn(|i| lerp(q[i], c[i], bl)) });
            b
        }
        "fx.invert" => {
            let bl = p.f("blend") / 100.;
            if p.i("channel") == 1 {
                b.map(|_, _, q| { let u = unmul(q); let a = lerp(1. - q[3], q[3], bl); [u[0] * a, u[1] * a, u[2] * a, a] });
            } else {
                b.map_rgb(|c| c.map(|v| lerp(1. - v, v, bl)));
            }
            b
        }
        "fx.threshold" => {
            let l = p.f("level") / 255.;
            b.map_rgb(|c| [if 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] >= l { 1. } else { 0. }; 3]);
            b
        }
        "fx.posterize" => {
            let n = p.f("levels").round().max(2.);
            b.map_rgb(|c| c.map(|v| ((v.clamp(0., 1.) * n * (255. / 256.)).floor() / (n - 1.)).min(1.)));
            b
        }
        // ---------- Distort ----------
        "fx.transform" => {
            let sh = if p.b("comp_sh") { cx.comp.shutter } else { p.n("shutter") };
            if sh > 0. {
                // Beberapa saat selama rana terbuka digabung menjadi satu.
                const N: usize = 12;
                let g = { let mut g = p.group.clone(); for k in ["comp_sh", "shutter"] { if let Some(q) = g.prop_mut(k) { q.keys.clear(); q.expr = None; q.value = Value::Num(0.) } } g };
                let at = |i: usize| raw(b.clone(), &Params { group: &g, t: p.t + ((i as f64 + 0.5) / N as f64 - 0.5) * sh / 360. / cx.comp.fps, ..*p }, cx);
                let v: Vec<Buf> = (0..N).map(at).collect();
                let (x0, y0) = (v.iter().map(|b| b.ox).min().unwrap_or(0), v.iter().map(|b| b.oy).min().unwrap_or(0));
                let (x1, y1) = (v.iter().map(|b| b.ox + b.w as i32).max().unwrap_or(1), v.iter().map(|b| b.oy + b.h as i32).max().unwrap_or(1));
                let mut o = Buf::at((x1 - x0).max(1) as usize, (y1 - y0).max(1) as usize, x0, y0, s);
                for b in &v { let (dx, dy, w) = ((b.ox - x0) as usize, (b.oy - y0) as usize, o.w); for y in 0..b.h { for x in 0..b.w { let q = b.px[y * b.w + x]; let d = &mut o.px[(y + dy) * w + x + dx]; for c in 0..4 { d[c] += q[c] / N as f32 } } } }
                return o;
            }
            let (a, o, mut sc) = (p.v2("anchor"), p.v2("position"), p.v2("scale"));
            if p.b("uniform") { sc[1] = sc[0] }
            let (ax, cubic) = (p.f("skew_axis").to_radians(), p.i("samp") == 1);
            let (sx, sy) = (sc[0] as f32 / 100., sc[1] as f32 / 100.);
            let (sk, r, op) = (p.f("skew").to_radians().tan(), p.f("rotation").to_radians(), p.f("opacity") / 100.);
            if sx.abs() < 1e-5 || sy.abs() < 1e-5 { return b.like() }
            let (a, o) = (b.to_px(a), b.to_px(o));
            let fw = |x: f32, y: f32| { let (x, y) = ((x - a[0]) * sx, (y - a[1]) * sy); let (x, y) = rot2(x, y, -ax); let (x, y) = rot2(x + y * sk, y, ax); let (x, y) = rot2(x, y, r); [x + o[0], y + o[1]] };
            let (w, h) = (b.w as f32, b.h as f32);
            let out = fit_buf(&b, &[fw(0., 0.), fw(w, 0.), fw(0., h), fw(w, h)]);
            let (ddx, ddy) = ((out.ox - b.ox) as f32, (out.oy - b.oy) as f32);
            out.gen(|x, y| {
                let (x, y) = rot2(x + ddx - o[0], y + ddy - o[1], -r);
                let (x, y) = rot2(x, y, -ax);
                let (x, y) = rot2(x - y * sk, y, ax);
                let (x, y) = (x / sx + a[0], y / sy + a[1]);
                mul(if cubic { crate::fx11::lanczos(&b, x, y) } else { b.sample(x, y) }, op)
            })
        }
        "fx.corner" => {
            let q = ["tl", "tr", "br", "bl"].map(|k| b.to_px(p.v2(k)));
            let (z, e) = (b.to_px([0., 0.]), b.to_px(cx.size));
            let Some(h) = quad_homography(q, [z[0], z[1], e[0], e[1]]) else { return b.like() };
            let out = fit_buf(&b, &q);
            let (dx, dy) = ((out.ox - b.ox) as f32, (out.oy - b.oy) as f32);
            out.gen(|x, y| {
                let (x, y) = (x + dx, y + dy);
                let w = h[6] * x + h[7] * y + h[8];
                if w <= 1e-9 { return [0.; 4] }
                b.sample((h[0] * x + h[1] * y + h[2]) / w, (h[3] * x + h[4] * y + h[5]) / w)
            })
        }
        "fx.roto" => crate::vfx::roto(b, p, cx),
        "fx.cafill" => crate::fill::apply(b, p, cx),
        "fx.aimatte" => crate::vfx::ai_matte(b, p, cx),
        "fx.planar" => crate::vfx::plane(b, p, cx),
        "fx.styles" => crate::styles::apply(b, p, cx),
        "fx.puppet" => {
            let pins = puppet_pins(p, cx);
            if pins.iter().all(|q| q.idle()) { return b }
            match crate::puppet::solve(&b, &pins, p.f("density"), p.f("expand")) { Some(m) => crate::puppet::draw(&b, &m), None => b }
        }
        "fx.wave" => {
            let (h, w, ty) = (p.f("height") * s, (p.f("width") * s).max(1.), p.i("type"));
            let ((dx, dy), ph) = (compass(p.f("dir")), p.f("phase") / 360. + (lt * p.n("speed")) as f32);
            b = b.pad(pad_for(h.abs()));
            let (ox, oy) = (b.ox as f32, b.oy as f32);
            b.gen(|x, y| {
                let u = ((x + ox) * dx + (y + oy) * dy) / w - ph;
                let f = u.rem_euclid(1.);
                let k = match ty { 0 => (u * TAU).sin(), 1 => if f < 0.5 { 1. } else { -1. }, 2 => 1. - 4. * (f - 0.5).abs(), 3 => 2. * f - 1., _ => noise3(u * 2., 0., 0., 3) } * h;
                b.sample(x - dy * k, y + dx * k)
            })
        }
        "fx.twirl" => {
            let (c, a, r) = (b.to_px(p.v2("center")), p.f("angle").to_radians(), p.f("radius") / 100. * cx.size[0].max(cx.size[1]) as f32 * s);
            b.gen(|x, y| {
                let (dx, dy) = (x - c[0], y - c[1]);
                let k = 1. - (dx.hypot(dy) / r.max(1e-3)).min(1.);
                let (u, v) = rot2(dx, dy, -a * k * k);
                b.sample(c[0] + u, c[1] + v)
            })
        }
        "fx.bulge" => {
            let (c, rx, ry, h) = (b.to_px(p.v2("center")), p.f("rx") * s, p.f("ry") * s, p.f("height"));
            b.gen(|x, y| {
                let (dx, dy) = (x - c[0], y - c[1]);
                let d = (dx / rx).hypot(dy / ry);
                if d >= 1. { return b.sample(x, y) }
                let k = 1. - h * 0.5 * (1. - d) * (1. - d) * (1. + d).min(1.6);
                b.sample(c[0] + dx * k, c[1] + dy * k)
            })
        }
        "fx.ripple" => {
            let (c, r) = (b.to_px(p.v2("center")), p.f("radius") / 100. * cx.size[0].max(cx.size[1]) as f32 * s);
            let (w, h, ph) = ((p.f("width") * s).max(1.), p.f("height") * s, (lt * p.n("speed")) as f32);
            b.gen(|x, y| {
                let (dx, dy) = (x - c[0], y - c[1]);
                let d = dx.hypot(dy);
                if d < 1e-3 || d > r { return b.sample(x, y) }
                let k = ((d / w - ph) * TAU).sin() * h * (1. - d / r);
                b.sample(x + dx / d * k, y + dy / d * k)
            })
        }
        "fx.turbulent" => {
            let (a, z, n) = (p.f("amount") * s, (p.f("size") * s).max(1.), p.f("complexity"));
            let (e, o, sd) = (p.f("evolution") / 90., p.v2("offset"), p.n("seed") as u32);
            let (disp, pin, cyc) = (p.i("disp"), p.i("pin"), p.b("cycle").then(|| p.f("cycles").max(1.).round() * 4.));
            let rim = b.like();
            if p.b("resize") && pin != 1 { b = b.pad(pad_for(a.abs())) }
            if disp > 0 || pin > 0 || cyc.is_some() {
                let (z, n) = if (3..6).contains(&disp) { (z * 1.6, n.min(1.)) } else { (z, n) };
                let (ox, oy) = (b.ox as f32 - o[0] as f32 * s, b.oy as f32 - o[1] as f32 * s);
                let (l, t, r, d) = ((rim.ox - b.ox) as f32, (rim.oy - b.oy) as f32, (rim.ox - b.ox) as f32 + rim.w as f32, (rim.oy - b.oy) as f32 + rim.h as f32);
                let f = |u: f32, v: f32, sd: u32| match cyc { Some(c) => looped(c, e, |e| fbm(u, v, e, n, 0.5, sd, 0)), None => fbm(u, v, e, n, 0.5, sd, 0) };
                let m = (a.abs() * 1.5).max(1.);
                return b.gen(|x, y| {
                    let (u, v) = ((x + ox) / z, (y + oy) / z);
                    let (mut dx, mut dy) = match disp {
                        // Bulge mendorong menjauhi puncak, Twist memutar mengelilinginya: turunan bidang yang sama.
                        1 | 2 | 4 | 5 => { let h = 0.05; let g = [(f(u + h, v, sd) - f(u - h, v, sd)) / (2. * h), (f(u, v + h, sd) - f(u, v - h, sd)) / (2. * h)]; if disp % 3 == 1 { (g[0] * 0.5, g[1] * 0.5) } else { (-g[1] * 0.5, g[0] * 0.5) } }
                        6 => (0., f(u + 31.7, v + 11.3, sd ^ 0xabc)),
                        7 => (f(u, v, sd), 0.),
                        8 => (f(v * 1.7, 3.3, sd), f(u * 1.7, 9.1, sd ^ 0xabc)),
                        _ => (f(u, v, sd), f(u + 31.7, v + 11.3, sd ^ 0xabc)),
                    };
                    let (near_x, near_y) = (((x - l).min(r - x) / m).clamp(0., 1.), ((y - t).min(d - y) / m).clamp(0., 1.));
                    let one = |v: f32| (v / m).clamp(0., 1.);
                    match pin {
                        1 => { dx *= near_x.min(near_y); dy *= near_x.min(near_y) }
                        2 => dx *= near_x,
                        3 => dy *= near_y,
                        4 | 8 => { dx *= one(x - l); if pin == 8 { dy *= one(x - l) } }
                        5 | 9 => { dx *= one(r - x); if pin == 9 { dy *= one(r - x) } }
                        6 | 10 => { dy *= one(y - t); if pin == 10 { dx *= one(y - t) } }
                        7 | 11 => { dy *= one(d - y); if pin == 11 { dx *= one(d - y) } }
                        _ => {}
                    }
                    b.sample(x + dx * a, y + dy * a)
                });
            }
            let (ox, oy) = (b.ox as f32 - o[0] as f32 * s, b.oy as f32 - o[1] as f32 * s);
            b.gen(|x, y| {
                let (u, v) = ((x + ox) / z, (y + oy) / z);
                b.sample(x + fbm(u, v, e, n, 0.5, sd, 0) * a, y + fbm(u + 31.7, v + 11.3, e, n, 0.5, sd ^ 0xabc, 0) * a)
            })
        }
        "fx.displace" => {
            let Some(m) = other(cx, p, "map", s) else { return b };
            let (hc, vc, h, v) = (p.i("hch"), p.i("vch"), p.f("h") * s, p.f("v") * s);
            b = b.pad(pad_for(h.abs().max(v.abs())));
            let k = m.scale / s;
            let (ox, oy) = (b.ox as f32, b.oy as f32);
            b.gen(|x, y| {
                let q = m.sample((x + ox) * k - m.ox as f32, (y + oy) * k - m.oy as f32);
                if q[3] <= 0. { return b.sample(x, y) }
                b.sample(x - (channel(q, hc) - 0.5) * 2. * h, y - (channel(q, vc) - 0.5) * 2. * v)
            })
        }
        "fx.mirror" => {
            let (c, a) = (b.to_px(p.v2("center")), p.f("angle").to_radians());
            let (sn, cs) = a.sin_cos();
            b.gen(|x, y| {
                let d = (x - c[0]) * cs + (y - c[1]) * sn;
                if d > 0. { b.sample(x - 2. * d * cs, y - 2. * d * sn) } else { b.sample(x, y) }
            })
        }
        "fx.polar" => {
            let (z, e) = (b.to_px([0., 0.]), b.to_px(cx.size));
            let (w, h, am, inv) = (e[0] - z[0], e[1] - z[1], p.f("amount") / 100., p.i("type") == 1);
            let (mx, my, rm) = (w / 2., h / 2., h / 2.);
            b.gen(|x, y| {
                let (x, y) = (x - z[0], y - z[1]);
                let (u, v) = if inv {
                    let (a, r) = (x / w * TAU, y / h * rm);
                    (mx + a.sin() * r, my - a.cos() * r)
                } else {
                    let (dx, dy) = (x - mx, y - my);
                    (dx.atan2(-dy).rem_euclid(TAU) / TAU * w, dx.hypot(dy) / rm * h)
                };
                b.sample(lerp(x, u, am) + z[0], lerp(y, v, am) + z[1])
            })
        }
        "fx.offset" => {
            let v = p.v2("shift");
            let (dx, dy) = ((v[0] - cx.size[0] / 2.) as f32 * s, (v[1] - cx.size[1] / 2.) as f32 * s);
            let (w, h) = (b.w as f32, b.h as f32);
            b.gen(|x, y| b.sample_clamp((x - dx).rem_euclid(w), (y - dy).rem_euclid(h)))
        }
        "fx.tile" => {
            let (z, e, c) = (b.to_px([0., 0.]), b.to_px(cx.size), b.to_px(p.v2("center")));
            let (w, h) = (e[0] - z[0], e[1] - z[1]);
            let (tw, th, mi) = ((w * p.f("tw") / 100.).max(1.), (h * p.f("th") / 100.).max(1.), p.b("mirror"));
            let (ow, oh) = ((w * p.f("ow") / 100.).min(16000.), (h * p.f("oh") / 100.).min(16000.));
            let out = Buf::at(ow.max(1.) as usize, oh.max(1.) as usize, b.ox + (z[0] + w / 2. - ow / 2.) as i32, b.oy + (z[1] + h / 2. - oh / 2.) as i32, s);
            let (dx, dy) = ((out.ox - b.ox) as f32, (out.oy - b.oy) as f32);
            let wrap = |v: f32, m: bool| { let i = v.floor(); let f = v - i; if m && (i as i32).rem_euclid(2) == 1 { 1. - f } else { f } };
            out.gen(|x, y| {
                let u = wrap((x + dx - c[0]) / tw + 0.5, mi);
                let v = wrap((y + dy - c[1]) / th + 0.5, mi);
                b.sample_clamp(z[0] + u * w, z[1] + v * h)
            })
        }
        "fx.optics" => {
            let (c, k) = (b.to_px(p.v2("center")), p.f("amount") / 100.);
            let r = (cx.size[0].hypot(cx.size[1]) / 2.) as f32 * s;
            b.gen(|x, y| {
                let (dx, dy) = ((x - c[0]) / r, (y - c[1]) / r);
                let q = 1. + k * (dx * dx + dy * dy);
                b.sample(c[0] + dx * q * r, c[1] + dy * q * r)
            })
        }
        "fx.kaleido" => {
            let (c, w, r) = (b.to_px(p.v2("center")), TAU / p.f("seg").round().max(2.), p.f("rotation").to_radians());
            b.gen(|x, y| {
                let (dx, dy) = (x - c[0], y - c[1]);
                let (d, a) = (dx.hypot(dy), (dy.atan2(dx) - r).rem_euclid(w));
                let a = a.min(w - a) + r;
                // Di luar gambar dipantulkan supaya tidak ada sudut kosong.
                let m = |v: f32, n: f32| { let t = v.rem_euclid(2. * n); if t > n { 2. * n - t } else { t } };
                b.sample_clamp(m(c[0] + a.cos() * d, b.w as f32), m(c[1] + a.sin() * d, b.h as f32))
            })
        }
        "fx.shake" => {
            let (a, f, r, sd) = (p.f("amp") * s, p.n("freq"), p.f("rot").to_radians(), p.n("seed") as u64);
            let n = |k: u64| noise1(lt * f, hash(sd ^ (k * 977))) as f32;
            let (dx, dy, an) = (n(1) * a, n(2) * a, n(3) * r);
            b = b.pad(pad_for(a + r * 0.5 * b.w.max(b.h) as f32).min(400));
            let c = b.to_px([cx.size[0] / 2., cx.size[1] / 2.]);
            b.gen(|x, y| { let (u, v) = rot2(x - c[0] - dx, y - c[1] - dy, -an); b.sample(c[0] + u, c[1] + v) })
        }
        // ---------- Generate ----------
        "fx.fill" => {
            let (c, o) = (p.c("color"), p.f("opacity") / 100.);
            b.map(|_, _, q| mix(q, premul(c, q[3]), o));
            b
        }
        "fx.ramp" => {
            let (a, e, c1, c2) = (b.to_px(p.v2("start")), b.to_px(p.v2("end")), p.c("c1"), p.c("c2"));
            let (rad, sc, bl) = (p.i("shape") == 1, p.f("scatter") / 255., p.f("blend") / 100.);
            let (dx, dy) = (e[0] - a[0], e[1] - a[1]);
            let l2 = (dx * dx + dy * dy).max(1e-6);
            b.map(|x, y, q| {
                let (u, v) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
                let mut f = if rad { (u * u + v * v).sqrt() / l2.sqrt() } else { (u * dx + v * dy) / l2 };
                if sc > 0. { f += (rnd(9, (y * 65536 + x) as u64) as f32 - 0.5) * sc }
                mix(premul(mix(c1, c2, f.clamp(0., 1.)), q[3]), q, bl)
            });
            b
        }
        "fx.four" => {
            let pts: Vec<_> = (1..5).map(|i| (b.to_px(p.v2(&format!("p{i}"))), p.c(&format!("c{i}")))).collect();
            let (e, o) = (2.2 * 100. / p.f("smooth").max(1.), p.f("opacity") / 100.);
            b.map(|x, y, q| {
                let (mut c, mut w) = ([0f32; 4], 0.);
                for (a, k) in &pts {
                    let d = 1. / ((x as f32 + 0.5 - a[0]).hypot(y as f32 + 0.5 - a[1]) + 1.).powf(e);
                    for i in 0..4 { c[i] += k[i] * d }
                    w += d;
                }
                mix(q, premul(mul(c, 1. / w), q[3]), o)
            });
            b
        }
        "fx.checker" | "fx.grid" => {
            let (a, z, c, o, ov) = (b.to_px(p.v2("anchor")), p.v2("size"), p.c("color"), p.f("opacity") / 100., p.b("over"));
            let (w, h) = ((z[0] as f32 * s).max(0.5), (z[1] as f32 * s).max(0.5));
            let grid = p.group.kind == "fx.grid";
            let bd = if grid { p.f("border") * s / 2. } else { 0. };
            compose(&mut b, ov, |x, y| {
                let (u, v) = (x - a[0], y - a[1]);
                let k = if grid {
                    let d = |u: f32, w: f32| { let f = u.rem_euclid(w); (bd - f.min(w - f) + 0.5).clamp(0., 1.) };
                    d(u, w).max(d(v, h))
                } else {
                    // Gelombang segitiga lebar satu piksel untuk tepi halus.
                    let e = |u: f32, w: f32| { let f = (u / w).rem_euclid(2.); let t = if f < 1. { f.min(1. - f) } else { -(f - 1.).min(2. - f) }; (t * w + 0.5).clamp(0., 1.) };
                    let (p, q) = (e(u, w), e(v, h));
                    p * q + (1. - p) * (1. - q)
                };
                premul(c, k * o)
            });
            b
        }
        "fx.circle" => {
            let (a, r, th, f, c, o, ov) = (b.to_px(p.v2("center")), p.f("radius") * s, p.f("thickness") * s, (p.f("feather") * s).max(1.), p.c("color"), p.f("opacity") / 100., p.b("over"));
            compose(&mut b, ov, |x, y| {
                let d = (x - a[0]).hypot(y - a[1]);
                let mut k = (((r - d) / f) + 0.5).clamp(0., 1.);
                if th > 0. { k *= (((d - r + th) / f) + 0.5).clamp(0., 1.) }
                premul(c, k * o)
            });
            b
        }
        "fx.beam" => {
            let (a, e) = (b.to_px(p.v2("start")), b.to_px(p.v2("end")));
            let (l, t) = (p.f("length") / 100., p.f("time") / 100.);
            // Ekor dan kepala bergerak dari luar titik awal ke luar titik akhir.
            let c = lerp(-l / 2., 1. + l / 2., t);
            let (u0, u1) = ((c - l / 2.).clamp(0., 1.), (c + l / 2.).clamp(0., 1.));
            let (w1, w2, so) = (p.f("w1") * s / 2., p.f("w2") * s / 2., (p.f("soft") / 100.).max(0.02));
            let (ci, co, ov) = (p.c("inner"), p.c("outer"), p.b("over"));
            let (dx, dy) = (e[0] - a[0], e[1] - a[1]);
            let l2 = (dx * dx + dy * dy).max(1e-6);
            compose(&mut b, ov, |x, y| {
                if u1 <= u0 { return [0.; 4] }
                let f = (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(u0, u1);
                let d = (x - a[0] - dx * f).hypot(y - a[1] - dy * f);
                let w = lerp(w1, w2, f).max(0.3);
                let k = 1. - smooth(w * (1. - so), w + 0.7, d);
                premul(mix(co, ci, smooth(0.2, 0.9, k)), k)
            });
            b
        }
        "fx.flare" => {
            let (c, br, col, gh, bl) = (b.to_px(p.v2("center")), p.f("bright") / 100., p.c("color"), p.f("ghosts") / 100., p.f("blend") / 100.);
            let m = b.to_px([cx.size[0] / 2., cx.size[1] / 2.]);
            let r = cx.size[0].max(cx.size[1]) as f32 * s;
            b.map(|x, y, q| {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let (dx, dy) = ((x - c[0]) / r, (y - c[1]) / r);
                let d = dx.hypot(dy);
                let an = dy.atan2(dx);
                let ray = (0.5 + 0.5 * noise3(an.cos() * 6., an.sin() * 6., 0., 5)).powi(3);
                let mut k = [0f32; 3];
                let core = 0.0011 / (d * d + 0.0007) + (-d * 9.).exp() * (0.35 + ray * 0.6) + (-((d - 0.12) / 0.006).powi(2)).exp() * 0.12;
                let streak = (-(dy * 260.).powi(2)).exp() * (-dx.abs() * 3.5).exp() * 0.5;
                for i in 0..3 { k[i] = core * col[i] + streak * [0.5, 0.7, 1.][i] }
                for (j, (t, z, h)) in [(0.45, 0.03, [0.9, 0.5, 0.3]), (0.8, 0.018, [0.3, 0.8, 0.6]), (1.25, 0.05, [0.4, 0.5, 0.9]), (1.6, 0.025, [0.9, 0.4, 0.5]), (2.1, 0.08, [0.5, 0.35, 0.8])].into_iter().enumerate() {
                    let g = [c[0] + (m[0] - c[0]) * t * 1.1, c[1] + (m[1] - c[1]) * t * 1.1];
                    let e = ((x - g[0]) / r).hypot((y - g[1]) / r);
                    let a = (1. - smooth(z * 0.85, z, e)) * (0.08 + 0.1 * (e / z).powi(3)) * gh * if j % 2 == 0 { 1. } else { 0.8 };
                    for i in 0..3 { k[i] += a * h[i] }
                }
                let z = br * (1. - bl);
                let v: [f32; 3] = std::array::from_fn(|i| 1. - (1. - q[i].min(1.)) * (-(k[i] * z)).exp());
                [v[0], v[1], v[2], q[3].max(v[0].max(v[1]).max(v[2]).min(1.) * if q[3] > 0. { 0. } else { 1. }).max(q[3])]
            });
            b
        }
        "fx.cells" => {
            let (ty, z, di, con, ev, sd, inv) = (p.i("type"), (p.f("size") * s).max(2.), p.f("disorder") / 100., p.f("contrast") / 100., p.f("evolution").to_radians(), p.n("seed") as u64, p.b("invert"));
            let (ox, oy) = (b.ox as f32, b.oy as f32);
            b.map(|x, y, q| {
                let (u, v) = ((x as f32 + ox) / z, (y as f32 + oy) / z);
                let (iu, iv) = (u.floor() as i32, v.floor() as i32);
                let (mut d1, mut d2, mut id) = (9f32, 9f32, 0u64);
                for j in -1..=1 {
                    for i in -1..=1 {
                        let k = hash(((iu + i) as u32 as u64) << 32 | (iv + j) as u32 as u64) ^ sd;
                        let (a, r) = (rnd(k, 1) as f32 * TAU + ev, rnd(k, 2) as f32 * 0.5 * di);
                        let d = ((iu + i) as f32 + 0.5 + a.cos() * r - u).hypot((iv + j) as f32 + 0.5 + a.sin() * r - v);
                        if d < d1 { d2 = d1; d1 = d; id = k } else if d < d2 { d2 = d }
                    }
                }
                let mut f = match ty { 0 => 1. - d1 * 1.1, 1 => (d2 - d1) * 1.3, _ => rnd(id, 3) as f32 };
                f = ((f - 0.5) * con + 0.5).clamp(0., 1.);
                if inv { f = 1. - f }
                [f * q[3], f * q[3], f * q[3], q[3]]
            });
            b
        }
        "fx.spectrum" | "fx.waveform" => {
            let spec = p.group.kind == "fx.spectrum";
            let (a, e) = (b.to_px(p.v2("start")), b.to_px(p.v2("end")));
            let (h, w) = (p.f("height") * s, (p.f("width") * s).max(0.5));
            let vals = if spec { audio_bands(cx, p) } else { audio_wave(cx, p) };
            if !p.b("over") { b.px.iter_mut().for_each(|q| *q = [0.; 4]) }
            if vals.is_empty() { return b }
            if spec && bm_core::registry::wide(p.group) { return crate::fx16::spectrum(b, p, cx, &vals) }
            let (c1, c2) = if spec { (p.c("c1"), p.c("c2")) } else { (p.c("color"), p.c("color")) };
            let mode = if spec { p.i("mode") } else { 1 };
            let n = vals.len();
            let l = (e[0] - a[0]).hypot(e[1] - a[1]).max(1e-3);
            let (ux, uy) = ((e[0] - a[0]) / l, (e[1] - a[1]) / l);
            let pt = |i: usize| { let f = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.5 }; (f * l, vals[i] * h) };
            compose(&mut b, true, |x, y| {
                let (dx, dy) = (x - a[0], y - a[1]);
                // u sepanjang garis, v ke atas.
                let (u, v) = (dx * ux + dy * uy, dx * uy - dy * ux);
                let i = (u / l * (n - 1) as f32).round().clamp(0., n as f32 - 1.) as usize;
                let (mut d, mut lev) = (f32::MAX, 0.);
                for j in i.saturating_sub(1)..=(i + 1).min(n - 1) {
                    let (pu, pv) = pt(j);
                    let q = match mode {
                        0 => (u - pu).hypot(v - v.clamp(0f32.min(pv), 0f32.max(pv))),
                        2 => (u - pu).hypot(v - pv),
                        _ => if j + 1 < n { let (qu, qv) = pt(j + 1); let (su, sv) = (qu - pu, qv - pv); let f = (((u - pu) * su + (v - pv) * sv) / (su * su + sv * sv).max(1e-6)).clamp(0., 1.); (u - pu - su * f).hypot(v - pv - sv * f) } else { f32::MAX },
                    };
                    if q < d { d = q; lev = vals[j].abs() }
                }
                premul(mix(c2, c1, lev.min(1.)), (w / 2. - d + 0.5).clamp(0., 1.))
            });
            b
        }
        // ---------- Keying ----------
        "fx.chroma" => {
            let k = p.c("color");
            let (tol, so, sp, mat) = (p.f("tol") / 100., (p.f("soft") / 100.).max(0.002), p.f("spill") / 100., p.i("view") == 1);
            let uv = |c: [f32; 3]| { let y = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]; ((c[2] - y) * 0.565, (c[0] - y) * 0.713) };
            let (ku, kv) = uv([k[0], k[1], k[2]]);
            let kl = ku.hypot(kv).max(1e-4);
            let mc = if k[1] >= k[2] && k[1] >= k[0] { 1 } else if k[2] >= k[0] { 2 } else { 0 };
            b.map(|_, _, q| {
                if q[3] <= 0. { return q }
                let c = unmul(q);
                let (u, v) = uv([c[0], c[1], c[2]]);
                let m = smooth(tol * 0.6, tol * 0.6 + so, (u - ku).hypot(v - kv));
                if mat { return [m, m, m, 1.] }
                // Tekan warna layar sebanding kedekatannya dengan arah warna kunci.
                let along = ((u * ku + v * kv) / kl).max(0.) / kl;
                let mut c = c;
                let lim = (0..3).filter(|i| *i != mc).map(|i| c[i]).fold(0., f32::max);
                if c[mc] > lim { c[mc] = lerp(c[mc], lim, (sp * (0.4 + along)).min(1.)) }
                let a = q[3] * m;
                [c[0] * a, c[1] * a, c[2] * a, a]
            });
            b
        }
        "fx.screen" => {
            let q = |k: &str| p.f(k) / 100.;
            let o = crate::key::Opt { screen: p.i("color"), balance: q("balance"), gain: q("gain"), black: q("black"), white: q("white"), detail: q("detail"), clean: q("clean"), core: q("core"), spill: q("spill"), bias: q("bias") };
            let (sh, so, view) = (p.f("shrink") * s, p.f("soften") * s, p.i("view"));
            let Some(k) = crate::key::key(&b, &o) else { return b };
            let mut a = b.like();
            a.px.par_iter_mut().zip(&k.alpha).for_each(|(p, a)| *p = [*a; 4]);
            if sh.abs() > 0.05 { a = spread(&a, sh) }
            if so > 0.05 { a = gauss(&a, so / 2., so / 2., true) }
            let w = b.w;
            let full = bm_core::registry::wide(p.group);
            if full { crate::fx16::screen_matte(&b, &mut a, &k, p, cx) }
            let post = full.then(|| crate::fx16::screen_color(p, &a));
            b.map(|x, y, q| {
                let i = y * w + x;
                let v = a.px[i][3];
                if let (Some(f), 0) = (&post, view) { let v = v * q[3]; let c = f(i, k.color[i], unmul(q), k.alpha[i]); return [c[0] * v, c[1] * v, c[2] * v, v] }
                match view {
                    1 => [v, v, v, 1.],
                    // Hitam = layar, putih = objek, abu-abu = campuran.
                    2 => { let c = if v <= 0. { 0. } else if v >= 1. { 1. } else { 0.5 }; [c, c, c, 1.] }
                    3 => { let c = k.plate[i]; [c[0], c[1], c[2], 1.] }
                    _ => { let (c, v) = (k.color[i], v * q[3]); [c[0] * v, c[1] * v, c[2] * v, v] }
                }
            });
            b
        }
        "fx.luma" => {
            let (dark, th, so) = (p.i("type") == 0, p.f("threshold") / 255., (p.f("soft") / 255.).max(0.002));
            b.map(|_, _, q| { let m = smooth(th - so / 2., th + so / 2., luma(unmul(q))); mul(q, if dark { m } else { 1. - m }) });
            b
        }
        "fx.spill" => {
            let (c, a) = (if p.i("color") == 0 { 1 } else { 2 }, p.f("amount") / 100.);
            b.map_rgb(|mut v| { let l = (0..3).filter(|i| *i != c).map(|i| v[i]).sum::<f32>() / 2.; if v[c] > l { v[c] = (v[c] - (v[c] - l) * a).max(0.) } v });
            b
        }
        "fx.choker" => {
            let a = p.f("amount") * s;
            if a.abs() < 0.01 { return b }
            if a < 0. { b = b.pad(pad_for(-a) + 1) }
            let m = spread(&b, -a);
            b.map(|x, y, q| { let k = m.px[y * m.w + x][3]; if q[3] > 1e-4 { mul(q, k / q[3]) } else { [0., 0., 0., k] } });
            b
        }
        "fx.setmatte" => {
            let Some(m) = other(cx, p, "layer", s) else { return b };
            let (l, inv, k) = (p.i("ch") == 1, p.b("invert"), m.scale / s);
            let (ox, oy) = (b.ox as f32, b.oy as f32);
            b.map(|x, y, q| {
                let v = m.sample((x as f32 + 0.5 + ox) * k - m.ox as f32, (y as f32 + 0.5 + oy) * k - m.oy as f32);
                let v = if l { luma(v) } else { v[3] };
                mul(q, if inv { 1. - v } else { v })
            });
            b
        }
        // ---------- Noise ----------
        "fx.fractal" => {
            let (ty, inv, con, br) = (p.i("type"), p.b("invert"), p.f("contrast") / 100., p.f("bright") / 100.);
            let (z, st, r, of) = (p.f("size").max(0.1) * s, p.v2("stretch"), -p.f("rotation").to_radians(), p.v2("offset"));
            let (n, sub, ev, sd, o) = (p.f("complexity"), p.f("sub") / 100., p.f("evolution") / 90., p.n("seed") as u32, p.f("opacity") / 100.);
            let (sx, sy) = (z * (st[0] as f32 / 100.).max(0.001), z * (st[1] as f32 / 100.).max(0.001));
            let (ox, oy) = (b.ox as f32 - of[0] as f32 * s, b.oy as f32 - of[1] as f32 * s);
            if bm_core::registry::wide(p.group) || ty > 2 { return crate::fx16::fractal(b, p) }
            // Oktaf di bawah satu piksel hanya menambah bising dan waktu.
            let n = n.min((sx.min(sy).max(1.)).log2() + 1.5).max(1.);
            b.map(|x, y, q| {
                let (u, v) = rot2(x as f32 + ox, y as f32 + oy, r);
                let mut f = fbm(u / sx, v / sy, ev, n, sub, sd, ty) * 0.9 * con + 0.5 + br;
                if inv { f = 1. - f }
                let f = f.clamp(0., 1.) * q[3];
                mix(q, [f, f, f, q[3]], o)
            });
            b
        }
        "fx.noise" | "fx.grain" => {
            let g = p.group.kind == "fx.grain";
            let a = p.f("amount") / 100.;
            let fr = if g || p.b("animate") { cx.comp.frame_of(cx.t) as u64 } else { 0 };
            let sd = hash(fr ^ cx.layer.id << 20);
            if g {
                let z = (p.f("size") * s).max(0.5);
                b.map(|x, y, q| {
                    let u = unmul(q);
                    let k = noise3(x as f32 / z, y as f32 / z, 0.5, sd as u32) * a * 0.45 * (1. - (2. * luma(u) - 1.).powi(2) * 0.6);
                    [(u[0] + k).clamp(0., 1.) * q[3], (u[1] + k).clamp(0., 1.) * q[3], (u[2] + k).clamp(0., 1.) * q[3], q[3]]
                });
            } else {
                let col = p.b("color");
                b.map(|x, y, q| {
                    let u = unmul(q);
                    let i = (y * 1_000_003 + x) as u64 * 3;
                    let r = |k: u64| (rnd(sd, i + if col { k } else { 0 }) as f32 * 2. - 1.) * a;
                    std::array::from_fn(|k| if k == 3 { q[3] } else { (u[k] + r(k as u64)).clamp(0., 1.) * q[3] })
                });
            }
            b
        }
        "fx.median" => {
            let r = (p.f("radius") * s).round() as i32;
            if r < 1 { return b }
            let r = r.min(8);
            b.gen(|x, y| {
                let (x, y) = (x as i32, y as i32);
                let mut v = [[0f32; 289]; 4];
                let mut n = 0;
                for j in -r..=r { for i in -r..=r { let q = b.clamped(x + i, y + j); for c in 0..4 { v[c][n] = q[c] } n += 1 } }
                std::array::from_fn(|c| { let v = &mut v[c][..n]; if v.iter().all(|q| *q == v[0]) { return v[0] } v.select_nth_unstable_by(n / 2, f32::total_cmp); v[n / 2] })
            })
        }
        // ---------- Simulasi ----------
        "fx.particles" if bm_core::registry::wide(p.group) => crate::fx16::particles(b, p, cx, lt),
        "fx.particles" => particles(b, p, cx, lt),
        "fx.snow" => {
            let (rain, n, sp, z, wi, o, sd) = (p.i("type") == 1, p.n("amount") as u64, p.f("speed"), p.f("size") * s, p.f("wind") * s, p.f("opacity") / 100., p.n("seed") as u64);
            let (z0, e) = (b.to_px([0., 0.]), b.to_px(cx.size));
            let (w, h) = (e[0] - z0[0], e[1] - z0[1]);
            let t = lt as f32;
            let sprites: Vec<Sprite> = (0..n).map(|i| {
                let r = |k: u64| rnd(hash(sd ^ i << 8), k) as f32;
                let d = 0.3 + 0.7 * r(1);
                let v = if rain { h * 1.6 } else { h * 0.16 } * sp * d;
                let m = z * 4. + if rain { h * 0.08 } else { 0. };
                let y = (r(2) * (h + 2. * m) + v * t).rem_euclid(h + 2. * m) - m;
                let sway = if rain { 0. } else { (t * (0.6 + r(4)) + r(5) * TAU).sin() * z * 2.5 };
                let x = (r(3) * (w + 2. * m) + wi * t * d + sway).rem_euclid(w + 2. * m) - m;
                let vx = if rain { wi / v.max(1.) } else { 0. };
                Sprite { x: x + z0[0], y: y + z0[1], r: z * d / 2., c: [1., 1., 1., 1.], a: o * (0.35 + 0.65 * d) * if rain { 0.45 } else { 1. }, rot: vx.atan2(1.), shape: if rain { 5 } else { 0 }, add: false }
            }).collect();
            draw_sprites(&mut b, &sprites);
            b
        }
        // ---------- Stylize ----------
        "fx.glow" => {
            let (th, r, k) = (p.f("threshold") / 100., p.f("radius") * s, p.f("intensity"));
            let tint = p.b("tint").then(|| p.c("color"));
            if bm_core::registry::wide(p.group) { return crate::fx16::glow(b, p) }
            b = b.pad(pad_for(r * 2.));
            let mut g = b.clone();
            g.map(|_, _, q| {
                let l = luma(q).max(q[0].max(q[1]).max(q[2]) * 0.8);
                let m = if th <= 0. { 1. } else { smooth(th * 0.75, (th * 1.05).max(th * 0.75 + 0.01), l) };
                let q = mul(q, m);
                match tint { Some(c) => { let y = q[0].max(q[1]).max(q[2]); [c[0] * y, c[1] * y, c[2] * y, q[3]] } None => q }
            });
            // Dua radius memberi inti terang dan pendar lebar.
            let (g1, g2) = (gauss(&g, r * 0.25, r * 0.25, false), gauss(&g, r * 0.8, r * 0.8, false));
            b.map(|x, y, q| {
                let i = y * g1.w + x;
                let (u, v) = (g1.px[i], g2.px[i]);
                let e: Px = std::array::from_fn(|c| (u[c] * 0.6 + v[c] * 0.7) * k);
                let a = q[3] + (1. - q[3]) * e[3].min(1.);
                [(q[0] + e[0]).min(1.), (q[1] + e[1]).min(1.), (q[2] + e[2]).min(1.), a]
            });
            b
        }
        "fx.rays" => {
            let (c, len, k, th) = (b.to_px(p.v2("center")), (p.f("length") / 100.).clamp(0., 0.99), p.f("intensity"), p.f("threshold") / 100.);
            let tint = p.b("tint").then(|| p.c("color"));
            b = { let m = pad_for(len * cx.size[0].max(cx.size[1]) as f32 * s * 0.35).min(700); let n = b.pad(m); n };
            let c = { let q = b.to_px(p.v2("center")); let _ = c; q };
            // Dihitung di seperempat resolusi: hasilnya memang lembut.
            let mut g = b.half().half();
            g.map(|_, _, q| { let m = smooth(th * 0.8, (th + 0.15).min(1.01), luma(q)); mul(q, m) });
            let c4 = [c[0] / 4., c[1] / 4.];
            // Tiga lintasan berantai setara dengan 512 sampel.
            for i in 0..3 {
                let src = g.clone();
                let st = len / 8f32.powi(i + 1);
                g = src.gen(|x, y| {
                    let mut a = [0f32; 4];
                    for j in 0..8 { let z = 1. - st * j as f32; let q = src.sample(c4[0] + (x - c4[0]) * z, c4[1] + (y - c4[1]) * z); for n in 0..4 { a[n] += q[n] / 8. } }
                    a
                });
            }
            b.map(|x, y, q| {
                let mut r = mul(g.sample((x as f32 + 0.5) / 4., (y as f32 + 0.5) / 4.), k * 1.6);
                if let Some(t) = tint { let l = r[0].max(r[1]).max(r[2]); r = [t[0] * l, t[1] * l, t[2] * l, r[3]] }
                let r = r.map(|v| v.min(1.));
                std::array::from_fn(|i| q[i] + r[i] - q[i] * r[i])
            });
            b
        }
        "fx.longshadow" => {
            let ((ux, uy), len, c, o, fa) = (compass(p.f("angle")), p.f("length") * s, p.c("color"), p.f("opacity") / 100., p.f("fade") / 100.);
            if len < 1. { return b }
            b = b.pad(pad_for(len));
            let src = b.clone();
            let n = (len as usize).clamp(1, 2000);
            // Petak kosong dilompati, dan pencarian berhenti begitu sisanya tidak mungkin lebih besar.
            const Z: usize = 16;
            let gw = src.w.div_ceil(Z);
            let gh = src.h.div_ceil(Z);
            let full: Vec<bool> = (0..gw * gh).into_par_iter().map(|i| { let (x0, y0) = (i % gw * Z, i / gw * Z); (y0..(y0 + Z).min(src.h)).any(|y| src.px[y * src.w + x0..y * src.w + (x0 + Z).min(src.w)].iter().any(|p| p[3] > 0.)) }).collect();
            // Petak yang jalur bayangannya tidak pernah mendekati isi tidak perlu dihitung sama sekali.
            let lit: Vec<bool> = (0..gw * gh).into_par_iter().map(|i| {
                let (cx, cy) = (((i % gw) as f32 + 0.5) * Z as f32, ((i / gw) as f32 + 0.5) * Z as f32);
                (0..=(n + Z / 2) / (Z / 2)).any(|k| {
                    let d = (k * Z / 2) as f32;
                    let (x, y) = (((cx - ux * d) / Z as f32).floor() as i32, ((cy - uy * d) / Z as f32).floor() as i32);
                    (-1..=1).any(|j| (-1..=1).any(|i| { let (x, y) = (x + i, y + j); x >= 0 && y >= 0 && x < gw as i32 && y < gh as i32 && full[y as usize * gw + x as usize] }))
                })
            }).collect();
            // Bayangan padat: nilai alpha terbesar sepanjang arah datangnya cahaya.
            b.map(|x, y, q| {
                if q[3] >= 1. || !lit[y / Z * gw + x / Z] { return q }
                let mut m = 0f32;
                let mut i = 1;
                while i <= n {
                    let (px, py) = (x as f32 - ux * i as f32, y as f32 - uy * i as f32);
                    let (u, v) = (px.round(), py.round());
                    if u < 0. && ux >= 0. || v < 0. && uy >= 0. || u >= src.w as f32 && ux <= 0. || v >= src.h as f32 && uy <= 0. { break }
                    if u >= 0. && v >= 0. && u < src.w as f32 && v < src.h as f32 {
                        let (bx, by) = (u as usize / Z, v as usize / Z);
                        if !full[by * gw + bx] {
                            // Langkah sampai keluar dari petak ini, dikurangi satu untuk pembulatan.
                            let exit = |p: f32, d: f32, b: usize| if d > 1e-6 { (p - (b * Z) as f32) / d } else if d < -1e-6 { (((b + 1) * Z) as f32 - p) / -d } else { f32::MAX };
                            i += (exit(px, ux, bx).min(exit(py, uy, by)) - 1.).max(1.) as usize;
                            continue;
                        }
                        let a = src.px[v as usize * src.w + u as usize][3];
                        if a > 0. { m = m.max(a * (1. - fa * i as f32 / n as f32)); if a > 0.99 { break } }
                    }
                    i += 1;
                    if m >= 1. - fa * i as f32 / n as f32 { break }
                }
                over(q, premul(c, m * o))
            });
            b
        }
        "fx.vhs" => {
            let (a, bl, no) = (p.f("amount") / 100., p.f("bleed") * s, p.f("noise") / 100.);
            let fr = cx.comp.frame_of(cx.t) as u64;
            let sd = hash(fr ^ p.n("seed") as u64 ^ cx.layer.id << 20);
            let t = lt as f32;
            let h = cx.size[1] as f32 * s;
            // Warna beresolusi rendah dan terlambat, terang tetap tajam.
            let soft = box_blur(&b, bl, 0., 2, true);
            let src = b.clone();
            let band = (t * 0.13).fract() * 1.4 - 0.2;
            b.map(|x, y, q| {
                let v = y as f32 / h;
                let jit = noise1((y as f32 / (2. * s)).floor() as f64 * 0.7 + fr as f64 * 9.1, sd) as f32 * 1.6 * s * a;
                let tear = (-((v - band) / 0.03).powi(2)).exp() * 26. * s * a;
                let bot = smooth(0.955, 1., v) * (18. * s * a) * (1. + (t * 40.).sin() * 0.3);
                let dx = jit + tear + bot;
                let l = src.sample_clamp(x as f32 + 0.5 + dx, y as f32 + 0.5);
                let c = soft.sample_clamp(x as f32 + 0.5 + dx - bl * 0.6, y as f32 + 0.5);
                let k = luma(l) - luma(c);
                let gr = (rnd(sd, (y * 1_000_003 + x / 2) as u64) as f32 - 0.5) * no * 0.6;
                let al = q[3];
                std::array::from_fn(|i| if i == 3 { al } else { let v = (c[i] + k) * 0.94 + 0.04 * al + gr * al; lerp(q[i], v.max(0.).min(al), a.min(1.)) })
            });
            b
        }
        "fx.shadow" => {
            let (c, o, d, so, only) = (p.c("color"), p.f("opacity") / 100., p.f("dist") * s, p.f("soft") * s, p.b("only"));
            let (ux, uy) = compass(p.f("dir"));
            b = b.pad(pad_for(d.abs() + so * 1.5 + 2.));
            let g = if so > 0.05 { gauss(&b, so / 2., so / 2., false) } else { b.clone() };
            b.map(|x, y, q| {
                let sh = premul(c, g.sample(x as f32 + 0.5 - ux * d, y as f32 + 0.5 - uy * d)[3] * o);
                if only { sh } else { over(q, sh) }
            });
            b
        }
        "fx.innershadow" | "fx.innerglow" => {
            // Kebalikan alpha yang dikaburkan, hanya di dalam bentuknya.
            let (c, o, so) = (p.c("color"), p.f("opacity") / 100., p.f("soft") * s);
            let (off, choke) = if p.group.kind == "fx.innershadow" { let (x, y) = compass(p.f("dir")); let d = p.f("dist") * s; ([x * d, y * d], 0.) } else { ([0.; 2], p.f("choke") / 100.) };
            let b = b.pad(pad_for(so * 1.5 + 2.));
            let g = if so > 0.05 { gauss(&b, so / 2., so / 2., false) } else { b.clone() };
            let mut b = b;
            b.map(|x, y, q| {
                let k = (1. - g.sample(x as f32 + 0.5 - off[0], y as f32 + 0.5 - off[1])[3]).clamp(0., 1.);
                let k = (k / (1. - choke * 0.95)).min(1.) * o;
                let h = premul(c, k * q[3]);
                [q[0] * (1. - k) + h[0], q[1] * (1. - k) + h[1], q[2] * (1. - k) + h[2], q[3]]
            });
            b
        }
        "fx.outline" => {
            let (c, w, o, ins) = (p.c("color"), p.f("width") * s, p.f("opacity") / 100., p.i("pos") == 1);
            if w < 0.05 { return b }
            if !ins { b = b.pad(pad_for(w) + 1) }
            let m = spread(&b, if ins { -w } else { w });
            b.map(|x, y, q| {
                let k = m.px[y * m.w + x][3];
                if ins { over(premul(c, (q[3] - k).max(0.) * o), q) } else { over(q, premul(c, k * o)) }
            });
            b
        }
        "fx.bevel" => {
            let (z, k) = (p.f("size") * s, p.f("intensity"));
            let (dx, dy) = compass(p.f("angle"));
            let g = gauss(&b, z / 2. + 0.3, z / 2. + 0.3, false);
            b.map(|x, y, q| {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let e = (g.sample(x - dx * z * 0.7, y - dy * z * 0.7)[3] - g.sample(x + dx * z * 0.7, y + dy * z * 0.7)[3]) * k;
                let t = if e > 0. { q[3] } else { 0. };
                let e = e.abs().min(1.);
                [lerp(q[0], t, e), lerp(q[1], t, e), lerp(q[2], t, e), q[3]]
            });
            b
        }
        "fx.mosaic" => {
            let (z, e) = (b.to_px([0., 0.]), b.to_px(cx.size));
            let (w, h) = (((e[0] - z[0]) / p.f("h").round().max(1.)).max(1.), ((e[1] - z[1]) / p.f("v").round().max(1.)).max(1.));
            // Rata-rata tiap blok dari 4x4 sampel.
            b.gen(|x, y| {
                let (i, j) = (((x - z[0]) / w).floor() * w + z[0], ((y - z[1]) / h).floor() * h + z[1]);
                let mut a = [0f32; 4];
                for k in 0..16 { let q = b.sample(i + w * ((k % 4) as f32 + 0.5) / 4., j + h * ((k / 4) as f32 + 0.5) / 4.); for c in 0..4 { a[c] += q[c] / 16. } }
                a
            })
        }
        "fx.edges" => {
            let (inv, bl) = (p.b("invert"), p.f("blend") / 100.);
            let src = b.clone();
            b.map(|x, y, q| {
                let g = |i: i32, j: i32| src.clamped(x as i32 + i, y as i32 + j);
                let f = |c: usize| {
                    let gx = g(1, -1)[c] + 2. * g(1, 0)[c] + g(1, 1)[c] - g(-1, -1)[c] - 2. * g(-1, 0)[c] - g(-1, 1)[c];
                    let gy = g(-1, 1)[c] + 2. * g(0, 1)[c] + g(1, 1)[c] - g(-1, -1)[c] - 2. * g(0, -1)[c] - g(1, -1)[c];
                    let e = gx.hypot(gy).min(1.);
                    lerp(if inv { e } else { 1. - e } * q[3], q[c], bl)
                };
                [f(0), f(1), f(2), q[3]]
            });
            b
        }
        "fx.emboss" => {
            let ((dx, dy), r, k, col) = (compass(p.f("dir")), p.f("relief") * s, p.f("contrast") / 100., p.b("color"));
            let src = b.clone();
            b.map(|x, y, q| {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let e = (luma(src.sample_clamp(x - dx * r, y - dy * r)) - luma(src.sample_clamp(x + dx * r, y + dy * r))) * k;
                let g = |c: f32| (if col { c + e } else { 0.5 + e }).clamp(0., 1.);
                let u = unmul(q);
                [g(u[0]) * q[3], g(u[1]) * q[3], g(u[2]) * q[3], q[3]]
            });
            b
        }
        "fx.halftone" => {
            let (z, a, col, ink, pa) = ((p.f("size") * s).max(1.5), p.f("angle").to_radians(), p.i("mode") == 1, p.c("ink"), p.c("paper"));
            let src = gauss(&b, z / 4., z / 4., true);
            let dot = |x: f32, y: f32, a: f32, f: &dyn Fn(Px) -> f32| {
                let (u, v) = rot2(x, y, a);
                let (cu, cv) = (((u / z).floor() + 0.5) * z, ((v / z).floor() + 0.5) * z);
                let (sx, sy) = rot2(cu, cv, -a);
                let d = f(unmul(src.sample_clamp(sx, sy))).clamp(0., 1.);
                ((d.sqrt() * z * 0.72) - (u - cu).hypot(v - cv) + 0.5).clamp(0., 1.)
            };
            b.map(|x, y, q| {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let c = if col {
                    [1. - dot(x, y, a, &|p| 1. - p[0]), 1. - dot(x, y, a + 0.52, &|p| 1. - p[1]), 1. - dot(x, y, a + 1.05, &|p| 1. - p[2]), 1.]
                } else {
                    mix(pa, ink, dot(x, y, a, &|p| 1. - luma(p)))
                };
                premul([c[0], c[1], c[2], 1.], q[3])
            });
            b
        }
        "fx.rgbsplit" => {
            let (a, rad) = (p.f("amount") * s, p.b("radial"));
            let (dx, dy) = { let g = p.f("angle").to_radians(); (g.cos(), g.sin()) };
            b = b.pad(pad_for(a.abs()));
            let c = b.to_px([cx.size[0] / 2., cx.size[1] / 2.]);
            let r = (cx.size[0].hypot(cx.size[1]) / 2.) as f32 * s;
            b.gen(|x, y| {
                let (u, v) = if rad { ((x - c[0]) / r * a, (y - c[1]) / r * a) } else { (dx * a, dy * a) };
                let (q, m, n) = (b.sample(x - u, y - v), b.sample(x, y), b.sample(x + u, y + v));
                [q[0], m[1], n[2], q[3].max(m[3]).max(n[3])]
            })
        }
        "fx.glitch" => {
            let (am, z, sp, sl, sd) = (p.f("amount") / 100., (p.f("block") * s).max(1.), p.n("speed"), p.f("split") * s, p.n("seed") as u64);
            let k = hash(sd ^ hash((lt * sp).floor() as i64 as u64));
            let w = cx.size[0] as f32 * s;
            let oy = b.oy as f32;
            let row = |y: f32| {
                let r = hash(k ^ ((y + oy) / z).floor() as i64 as u64);
                if (rnd(r, 1) as f32) < am * 0.45 { (rnd(r, 2) as f32 - 0.5) * w * 0.22 * am } else { 0. }
            };
            let sl = sl * if (rnd(k, 7) as f32) < 0.25 + am * 0.7 { 1. } else { 0.25 };
            b = b.pad(pad_for(sl));
            b.gen(|x, y| {
                let d = row(y);
                let (q, m, n) = (b.sample(x + d - sl, y), b.sample(x + d, y), b.sample(x + d + sl, y));
                [q[0], m[1], n[2], q[3].max(m[3]).max(n[3])]
            })
        }
        "fx.scan" => {
            let (z, st, ro, cu) = ((p.f("size") * s).max(1.), p.f("strength") / 100., p.f("roll"), p.f("curve") / 100. * 0.25);
            let (z0, e) = (b.to_px([0., 0.]), b.to_px(cx.size));
            let (w, h, ph) = (e[0] - z0[0], e[1] - z0[1], lt as f32 * ro * s * 4.);
            b.gen(|x, y| {
                let (u, v) = ((x - z0[0]) / w * 2. - 1., (y - z0[1]) / h * 2. - 1.);
                let (u, v) = (u * (1. + cu * v * v), v * (1. + cu * u * u));
                let q = b.sample((u + 1.) / 2. * w + z0[0], (v + 1.) / 2. * h + z0[1]);
                let k = 1. - st * (0.5 + 0.5 * ((y + ph) / z * TAU).sin());
                [q[0] * k, q[1] * k, q[2] * k, q[3]]
            })
        }
        "fx.vignette" => {
            let (a, z, f, r) = (p.f("amount") / 100., p.f("size") / 100., p.f("feather") / 100., p.f("round") / 100.);
            let (c, e) = (b.to_px([cx.size[0] / 2., cx.size[1] / 2.]), [cx.size[0] as f32 * s / 2., cx.size[1] as f32 * s / 2.]);
            let m = e[0].min(e[1]);
            let (rx, ry) = (lerp(e[0], m, r), lerp(e[1], m, r));
            b.map(|x, y, q| {
                let d = ((x as f32 + 0.5 - c[0]) / rx).hypot((y as f32 + 0.5 - c[1]) / ry);
                let k = smooth(z, z + f, d) * a;
                if k >= 0. { [q[0] * (1. - k), q[1] * (1. - k), q[2] * (1. - k), q[3]] } else { let w = q[3]; [lerp(q[0], w, -k), lerp(q[1], w, -k), lerp(q[2], w, -k), w] }
            });
            b
        }
        // ---------- Waktu ----------
        "fx.echo" => {
            let (dt, n, st, de, op) = (p.n("time"), p.i("count").min(40), p.f("start"), p.f("decay"), p.i("op"));
            let mut acc = b.clone();
            acc.px.par_iter_mut().for_each(|q| *q = mul(*q, st));
            for i in 1..=n {
                let k = st * de.powi(i as i32);
                if k < 0.003 { break }
                let Some(e) = at_time(cx, cx.t + dt * i as f64, s) else { continue };
                let r = e.scale / s;
                acc = grow_to(acc, &e);
                let (ox, oy) = (acc.ox as f32, acc.oy as f32);
                acc.map(|x, y, q| {
                    let v = mul(e.sample((x as f32 + 0.5 + ox) * r - e.ox as f32, (y as f32 + 0.5 + oy) * r - e.oy as f32), k);
                    match op {
                        0 => std::array::from_fn(|c| (q[c] + v[c]).min(1.)),
                        1 => over(q, v),
                        2 => over(v, q),
                        3 => std::array::from_fn(|c| q[c].max(v[c])),
                        _ => std::array::from_fn(|c| q[c] + v[c] - q[c] * v[c]),
                    }
                });
            }
            acc
        }
        // ---------- Transisi ----------
        "fx.linwipe" => {
            let (d, f, (ux, uy)) = (p.f("done") / 100., (p.f("feather") * s).max(1.), compass(p.f("angle")));
            // Pada teks dan shape, sapuan menempuh isi, bukan seluruh kanvas.
            let vector = matches!(cx.layer.kind, bm_core::LayerKind::Shape | bm_core::LayerKind::Text);
            let (c, h) = if vector { ([b.w as f32 / 2., b.h as f32 / 2.], (b.w as f32 * ux.abs() + b.h as f32 * uy.abs()) / 2.) } else { (b.to_px([cx.size[0] / 2., cx.size[1] / 2.]), (cx.size[0] as f32 * ux.abs() + cx.size[1] as f32 * uy.abs()) * s / 2.) };
            let e = lerp(-h - f / 2., h + f / 2., d);
            b.map(|x, y, q| mul(q, (((x as f32 + 0.5 - c[0]) * ux + (y as f32 + 0.5 - c[1]) * uy - e) / f + 0.5).clamp(0., 1.)));
            b
        }
        "fx.radwipe" => {
            let (d, a, c, dir, f) = (p.f("done") / 100., p.f("angle").to_radians(), b.to_px(p.v2("center")), p.i("dir"), (p.f("feather") * s).max(1.));
            if d <= 0. { return b }
            if d >= 1. { return b.like() }
            b.map(|x, y, q| {
                let (dx, dy) = (x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]);
                let mut g = (dx.atan2(-dy) - a).rem_euclid(TAU);
                if dir == 1 { g = TAU - g }
                let r = dx.hypot(dy);
                let k = if dir == 2 { (g.min(TAU - g) - d * PI) * r / f + 0.5 } else { ((g - d * TAU) * r / f + 0.5).min((TAU - g) * r / f + 0.5) };
                mul(q, k.clamp(0., 1.))
            });
            b
        }
        "fx.iris" => {
            let (c, n, d, ro, f) = (b.to_px(p.v2("center")), p.f("points").round(), p.f("done") / 100., p.f("rotation").to_radians(), (p.f("feather") * s).max(1.));
            let e = b.to_px(cx.size);
            let m = [[0., 0.], [e[0], 0.], [0., e[1]], e].iter().map(|q| (q[0] - c[0]).hypot(q[1] - c[1])).fold(0., f32::max) * if n >= 3. { 1. / (PI / n).cos() } else { 1. };
            let r = m * d;
            b.map(|x, y, q| {
                let (dx, dy) = (x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]);
                let mut l = dx.hypot(dy);
                if n >= 3. { let w = TAU / n; let g = (dx.atan2(-dy) - ro).rem_euclid(w) - w / 2.; l *= g.cos() / (w / 2.).cos() }
                mul(q, ((l - r) / f + 0.5).clamp(0., 1.) * if d >= 1. { 0. } else { 1. })
            });
            b
        }
        "fx.blinds" => {
            let (d, (ux, uy), w, f) = (p.f("done") / 100., compass(p.f("angle") + 90.), (p.f("width") * s).max(1.), (p.f("feather") * s).max(1.));
            let (ox, oy) = (b.ox as f32, b.oy as f32);
            b.map(|x, y, q| {
                let g = ((x as f32 + 0.5 + ox) * ux + (y as f32 + 0.5 + oy) * uy).rem_euclid(w);
                mul(q, if d >= 1. { 0. } else if d <= 0. { 1. } else { ((g - d * w) / f + 0.5).clamp(0., 1.) })
            });
            b
        }
        "fx.dissolve" => {
            let (d, z, so, sd) = (p.f("done") / 100., (p.f("size") * s).max(1.), p.b("soft"), p.n("seed") as u64);
            let (ox, oy) = (b.ox, b.oy);
            b.map(|x, y, q| {
                let (i, j) = (((x as i32 + ox) as f32 / z).floor() as i64, ((y as i32 + oy) as f32 / z).floor() as i64);
                let r = rnd(sd, hash(i as u64) ^ j as u64) as f32;
                mul(q, if so { ((r - d) * 8. + (1. - d)).clamp(0., 1.) * if d >= 1. { 0. } else { 1. } } else if r < d { 0. } else { 1. })
            });
            b
        }
        "fx.gwipe" => {
            let (d, so, inv) = (p.f("done") / 100., (p.f("soft") / 100.).max(0.004), p.b("invert"));
            let m = other(cx, p, "layer", s);
            let (ox, oy) = (b.ox as f32, b.oy as f32);
            let e = lerp(-so, 1. + so, d);
            b.map(|x, y, q| {
                let l = match &m { Some(m) => { let k = m.scale / s; luma(m.sample((x as f32 + 0.5 + ox) * k - m.ox as f32, (y as f32 + 0.5 + oy) * k - m.oy as f32)) } None => luma(unmul(q)) };
                mul(q, smooth(e - so, e + so, if inv { 1. - l } else { l }))
            });
            b
        }
        k if k.starts_with(bm_core::plugin::PREFIX) => crate::fx4::mine(b, p, cx),
        k if k.starts_with(bm_core::registry::PLUGIN) => match PLUGIN.get() { Some(f) => f(b, p, cx), None => { FAULTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed); b } },
        k if !inert(k) => crate::fx2::apply(b, p, cx),
        // Kontrol ekspresi, Posterize Time (ditangani renderer), dan kind asing: tanpa perubahan.
        _ => b,
    }
}

/// Tabel warna 3D dari berkas .cube.
pub struct Lut {
    pub(crate) n: usize,
    pub(crate) lo: [f32; 3],
    pub(crate) hi: [f32; 3],
    pub(crate) d: Vec<[f32; 3]>,
}
impl Lut {
    pub fn parse(s: &str) -> Option<Lut> {
        let (mut n, mut lo, mut hi, mut d) = (0, [0f32; 3], [1f32; 3], vec![]);
        for l in s.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let w: Vec<&str> = l.split_whitespace().collect();
            let v3 = |i: usize| -> Option<[f32; 3]> { Some([w.get(i)?.parse().ok()?, w.get(i + 1)?.parse().ok()?, w.get(i + 2)?.parse().ok()?]) };
            match w[0] {
                "LUT_3D_SIZE" => n = w.get(1)?.parse().ok().filter(|n| (2..=129).contains(n))?,
                "LUT_1D_SIZE" => return None,
                "DOMAIN_MIN" => lo = v3(1)?,
                "DOMAIN_MAX" => hi = v3(1)?,
                _ => if let Some(v) = v3(0) { d.push(v) },
            }
        }
        (n > 0 && d.len() == n * n * n && d.iter().flatten().all(|v| v.is_finite())).then_some(Lut { n, lo, hi, d })
    }
    pub fn at(&self, c: [f32; 3]) -> [f32; 3] {
        let m = (self.n - 1) as f32;
        let p: [f32; 3] = std::array::from_fn(|i| ((c[i] - self.lo[i]) / (self.hi[i] - self.lo[i]).max(1e-6)).clamp(0., 1.) * m);
        let b = p.map(|v| (v as usize).min(self.n - 2));
        let f: [f32; 3] = std::array::from_fn(|i| p[i] - b[i] as f32);
        let mut o = [0f32; 3];
        for k in 0..8 {
            let q = [k & 1, k >> 1 & 1, k >> 2];
            let w: f32 = (0..3).map(|i| if q[i] == 1 { f[i] } else { 1. - f[i] }).product();
            let v = self.d[(b[0] + q[0]) + self.n * ((b[1] + q[1]) + self.n * (b[2] + q[2]))];
            for i in 0..3 { o[i] += v[i] * w }
        }
        o
    }
}
pub(crate) fn lut3(path: &str) -> Option<std::sync::Arc<Lut>> {
    use std::{collections::HashMap, sync::{Arc, Mutex, OnceLock}};
    static C: OnceLock<Mutex<HashMap<String, Option<Arc<Lut>>>>> = OnceLock::new();
    if path.is_empty() { return None }
    C.get_or_init(Default::default).lock().unwrap().entry(path.into()).or_insert_with(|| Lut::parse(&std::fs::read_to_string(path).ok()?).map(Arc::new)).clone()
}
pub fn other(cx: &Ctx, p: &Params, key: &str, s: f32) -> Option<std::sync::Arc<Buf>> {
    let l = cx.comp.layer(p.n(key) as u64).filter(|l| l.id != cx.layer.id)?;
    cx.r.layer_content(cx.comp, l, cx.t, s, cx.depth + 1, None)
}
/// Pin dalam ruang yang dilihat efek (teks dan shape sudah digeser ke tengah bidang).
/// Isi layer ini pada waktu lain, sebelum efek yang sedang dihitung, di bidang yang sama dengan masukan efek.
pub fn at_time(cx: &Ctx, t: f64, s: f32) -> Option<Buf> {
    let mut e = (*cx.r.layer_content(cx.comp, cx.layer, t, s, cx.depth + 1, Some(cx.index))?).clone();
    // Teks dan shape berpusat di titik nol; efek melihatnya di tengah bidang.
    if matches!(cx.layer.kind, bm_core::LayerKind::Shape | bm_core::LayerKind::Text) {
        e.ox += (cx.size[0] as f32 / 2. * e.scale).round() as i32;
        e.oy += (cx.size[1] as f32 / 2. * e.scale).round() as i32;
    }
    Some(e)
}
pub fn puppet_pins(p: &Params, cx: &Ctx) -> Vec<crate::puppet::Pin> {
    let o = if matches!(cx.layer.kind, bm_core::LayerKind::Shape | bm_core::LayerKind::Text) { cx.size.map(|v| v / 2.) } else { [0.; 2] };
    p.group.groups().filter(|g| g.kind == "pin" && g.enabled).map(|g| {
        let q = Params { group: g, ..*p };
        let f = |k: &str| { let v = q.v2(k); [(v[0] + o[0]) as f32, (v[1] + o[1]) as f32] };
        crate::puppet::Pin { rest: f("rest"), pos: f("position"), kind: q.i("type") as u8, depth: q.f("depth"), radius: q.f("radius"), turn: q.f("rotation"), scale: q.f("scale") / 100. }
    }).collect()
}
/// Buffer kosong yang memuat titik-titik `q` (indeks piksel `b`).
pub(crate) fn fit(b: crate::Dim, q: &[[f32; 2]]) -> crate::Dim {
    let f = |i: usize, m: fn(f32, f32) -> f32, z: f32| q.iter().map(|p| p[i]).fold(z, m);
    let lim = 2. * b.w.max(b.h) as f32 + 2000.;
    let (x0, y0) = (f(0, f32::min, f32::MAX).max(-lim).floor(), f(1, f32::min, f32::MAX).max(-lim).floor());
    let (x1, y1) = (f(0, f32::max, f32::MIN).min(lim).ceil(), f(1, f32::max, f32::MIN).min(lim).ceil());
    crate::Dim { w: (x1 - x0 + 2.).max(1.) as usize, h: (y1 - y0 + 2.).max(1.) as usize, ox: b.ox + x0 as i32 - 1, oy: b.oy + y0 as i32 - 1, scale: b.scale }
}
pub(crate) fn fit_buf(b: &Buf, q: &[[f32; 2]]) -> Buf {
    let d = fit(crate::Dim::of(b), q);
    Buf::at(d.w, d.h, d.ox, d.oy, d.scale)
}
fn grow_to(a: Buf, e: &Buf) -> Buf {
    let r = a.scale / e.scale;
    let (x0, y0) = ((e.ox as f32 * r).floor() as i32, (e.oy as f32 * r).floor() as i32);
    let (x1, y1) = (((e.ox + e.w as i32) as f32 * r).ceil() as i32, ((e.oy + e.h as i32) as f32 * r).ceil() as i32);
    if x0 >= a.ox && y0 >= a.oy && x1 <= a.ox + a.w as i32 && y1 <= a.oy + a.h as i32 { return a }
    let (nx, ny) = (x0.min(a.ox), y0.min(a.oy));
    a.window(nx, ny, (x1.max(a.ox + a.w as i32) - nx) as usize, (y1.max(a.oy + a.h as i32) - ny) as usize)
}
/// Homografi dari segi empat `q` (searah jarum jam dari kiri atas) ke persegi `r` = [x0,y0,x1,y1].
pub fn quad_homography(q: [[f32; 2]; 4], r: [f32; 4]) -> Option<[f32; 9]> {
    let dst = [[r[0], r[1]], [r[2], r[1]], [r[2], r[3]], [r[0], r[3]]];
    let mut m = [[0f64; 9]; 8];
    for i in 0..4 {
        let (x, y, u, v) = (q[i][0] as f64, q[i][1] as f64, dst[i][0] as f64, dst[i][1] as f64);
        m[i * 2] = [x, y, 1., 0., 0., 0., -u * x, -u * y, u];
        m[i * 2 + 1] = [0., 0., 0., x, y, 1., -v * x, -v * y, v];
    }
    for c in 0..8 {
        let p = (c..8).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs()))?;
        if m[p][c].abs() < 1e-10 { return None }
        m.swap(c, p);
        for i in 0..8 {
            if i != c {
                let f = m[i][c] / m[c][c];
                for k in c..9 { m[i][k] -= f * m[c][k] }
            }
        }
    }
    let mut h = [0f32; 9];
    for i in 0..8 { h[i] = (m[i][8] / m[i][i]) as f32 }
    h[8] = 1.;
    // Pastikan w positif di pusat segi empat.
    let c = q.iter().fold([0.; 2], |a, p| [a[0] + p[0] / 4., a[1] + p[1] / 4.]);
    if h[6] * c[0] + h[7] * c[1] + h[8] < 0. { h.iter_mut().for_each(|v| *v = -*v) }
    Some(h)
}

// ---------- Partikel ----------
pub(crate) struct Sprite {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub c: Px,
    pub a: f32,
    pub rot: f32,
    pub shape: usize,
    pub add: bool,
}
pub(crate) fn draw_sprites(b: &mut Buf, sp: &[Sprite]) {
    let (w, h) = (b.w, b.h);
    const BAND: usize = 32;
    // Kelompokkan per pita baris supaya bisa paralel tanpa kehilangan urutan.
    let mut bands: Vec<Vec<u32>> = vec![vec![]; h.div_ceil(BAND)];
    let ext = |s: &Sprite| match s.shape { 0 => s.r * 2., 4 | 5 => s.r * 8. + 1., _ => s.r * 1.45 + 1. };
    for (i, s) in sp.iter().enumerate() {
        let e = ext(s);
        if s.a <= 0.002 || s.x + e < 0. || s.x - e > w as f32 || s.y + e < 0. || s.y - e > h as f32 { continue }
        let (a, z) = (((s.y - e).max(0.) as usize) / BAND, ((s.y + e).min(h as f32 - 1.) as usize) / BAND);
        bands[a..=z].iter_mut().for_each(|v| v.push(i as u32));
    }
    b.px.par_chunks_mut(w * BAND).zip(&bands).enumerate().for_each(|(k, (rows, list))| {
        let y0 = k * BAND;
        for &i in list {
            let s = &sp[i as usize];
            let e = ext(s);
            let (sn, cs) = s.rot.sin_cos();
            for (j, row) in rows.chunks_mut(w).enumerate() {
                let dy = (y0 + j) as f32 + 0.5 - s.y;
                if dy.abs() > e { continue }
                let (xa, xb) = ((s.x - e).max(0.) as usize, ((s.x + e).ceil().max(0.) as usize).min(w));
                for (x, q) in row.iter_mut().enumerate().take(xb).skip(xa) {
                    let dx = x as f32 + 0.5 - s.x;
                    let (u, v) = (dx * cs + dy * sn, -dx * sn + dy * cs);
                    let m = match s.shape {
                        0 => { let d = (dx * dx + dy * dy) / (s.r * s.r).max(0.01); (1. - d / 4.).max(0.).powi(2) * (-d * 1.6).exp() * 1.3 }
                        1 => (s.r - dx.hypot(dy) + 0.5).clamp(0., 1.),
                        2 => (s.r - u.abs() + 0.5).clamp(0., 1.) * (s.r - v.abs() + 0.5).clamp(0., 1.),
                        3 => {
                            let w = TAU / 5.;
                            let g = (u.atan2(-v).rem_euclid(w) - w / 2.).abs();
                            // Bintang lima: jari-jari menurun linear dari ujung ke lembah.
                            let r = s.r * 1.3 * 0.42 / (0.42 + (1. - 0.42) * (1. - g / (w / 2.)));
                            (r - dx.hypot(dy) + 0.5).clamp(0., 1.)
                        }
                        _ => { let l = s.r * 7.; let t = (v / l).clamp(-1., 1.); ((s.r * 0.5).max(0.5) - u.hypot(v - t * l) + 0.5).clamp(0., 1.) * (0.4 + 0.3 * (1. + t)) }
                    }.min(1.);
                    if m <= 0. { continue }
                    let c = premul(s.c, m * s.a);
                    *q = if s.add { [(q[0] + c[0]).min(1.), (q[1] + c[1]).min(1.), (q[2] + c[2]).min(1.), q[3] + c[3] * (1. - q[3])] } else { over(c, *q) };
                }
            }
        }
    });
}
fn particles(mut b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    if !p.b("over") { b.px.iter_mut().for_each(|q| *q = [0.; 4]) }
    let (life, sd) = (p.n("life").max(0.01), p.n("seed") as u64);
    // Parameter emisi dibaca pada saat partikel lahir (per frame) sehingga emitor bisa bergerak.
    let fps = cx.comp.fps.max(1.);
    let from = (cx.layer.local(cx.layer.tin) - p.n("warm")).max(lt - life * 1.3);
    let (f0, f1) = ((from * fps).ceil() as i64, (lt * fps + 1e-6).floor() as i64);
    let k = |c: &str| p.f(c);
    let (g, drag, tu, sh, z1, z2, c1, c2, fade, spin, add) = (k("gravity") * s, k("drag"), k("turb") * s, p.i("shape"), k("size1") * s / 2., k("size2") * s / 2., p.c("c1"), p.c("c2"), (k("fade") / 100.).max(0.001), k("spin").to_radians(), p.b("add"));
    let mut sp = vec![];
    for f in f0..=f1 {
        let bt = f as f64 / fps;
        let q = Params { t: cx.layer.to_comp(bt), ..*p };
        let (rate, pos, ar) = (q.n("rate"), b.to_px(q.v2("pos")), q.v2("area"));
        let (dir, spr, vel, vr) = (q.f("dir"), q.f("spread"), q.f("speed") * s, q.f("speed_var") / 100.);
        let (a, z) = ((bt * rate).floor() as i64, ((bt + 1. / fps) * rate).floor() as i64);
        for i in a..z.min(a + 2000) {
            let id = hash(sd ^ hash(i as u64));
            let r = |n: u64| rnd(id, n) as f32;
            let born = bt + r(0) as f64 / fps;
            let age = (lt - born) as f32;
            let lf = life as f32 * (0.7 + 0.6 * r(1));
            if age < 0. || age >= lf { continue }
            let u = age / lf;
            let (ux, uy) = compass(dir + (r(2) - 0.5) * spr);
            let v = vel * (1. - vr * r(3));
            // Integral kecepatan dengan hambatan eksponensial.
            let (e, h) = if drag > 1e-3 { let e = (1. - (-drag * age).exp()) / drag; (e, (age - e) / drag) } else { (age, age * age / 2.) };
            let (ra, rr) = (r(4) * TAU, r(5).sqrt());
            let mut x = pos[0] + ra.cos() * rr * ar[0] as f32 * s + ux * v * e;
            let mut y = pos[1] + ra.sin() * rr * ar[1] as f32 * s + uy * v * e + g * h;
            if tu > 0. {
                let w = tu * age.min(1.5);
                x += noise3(x / (160. * s), y / (160. * s), age * 0.6 + r(6) * 3., 21) * w;
                y += noise3(x / (160. * s) + 40., y / (160. * s), age * 0.6 + r(6) * 3., 22) * w;
            }
            let al = (u / fade).min((1. - u) / fade).clamp(0., 1.);
            let rot = if sh == 4 { (ux * v).atan2(-(uy * v + g * age)) * -1. } else { spin * age * (r(7) * 2. - 1.) + r(8) * TAU };
            sp.push(Sprite { x, y, r: lerp(z1, z2, u) * (0.7 + 0.6 * r(9)), c: mix(c1, c2, u), a: al, rot, shape: sh, add });
        }
    }
    draw_sprites(&mut b, &sp);
    b
}

// ---------- Audio ----------
fn audio_window(cx: &Ctx, p: &Params, n: usize, centre: bool) -> Option<(Vec<f32>, u32)> {
    let l = cx.comp.layer(p.n("layer") as u64)?;
    const RATE: u32 = 44_100;
    let t0 = cx.t - if centre { n as f64 / RATE as f64 / 2. } else { 0. };
    let v = cx.r.layer_audio(cx.comp, l, t0, n, RATE, cx.depth + 1);
    Some((v.iter().map(|s| (s[0] + s[1]) / 2.).collect(), RATE))
}
fn audio_bands(cx: &Ctx, p: &Params) -> Vec<f32> {
    const N: usize = 4096;
    // Jendela tetap pangkat dua; suara yang lebih panjang dipotong beberapa jendela lalu diambil puncak atau rata-ratanya.
    let len = ((p.f("ms") / 1000. * 44_100.) as usize).clamp(N, N * 32);
    let (off, avg) = (p.n("aoff") / 1000., p.b("avg"));
    if len > N + 64 || off != 0. {
        let q = { let mut g = p.group.clone(); for (k, v) in [("ms", 93.), ("aoff", 0.)] { if let Some(q) = g.prop_mut(k) { q.keys.clear(); q.expr = None; q.value = Value::Num(v) } } g };
        let k = (len / N).max(1);
        let v: Vec<Vec<f32>> = (0..k).map(|i| audio_bands(&Ctx { t: cx.t + off + ((i as f64 + 0.5) / k as f64 - 0.5) * len as f64 / 44_100., ..*cx }, &Params { group: &q, ..*p })).filter(|v| !v.is_empty()).collect();
        let Some(f) = v.first() else { return vec![] };
        return (0..f.len()).map(|i| if avg { v.iter().map(|w| w[i]).sum::<f32>() / v.len() as f32 } else { v.iter().map(|w| w[i]).fold(0., f32::max) }).collect();
    }
    let Some((mut v, rate)) = audio_window(cx, p, N, true) else { return vec![] };
    for (i, x) in v.iter_mut().enumerate() { *x *= 0.5 - 0.5 * (TAU * i as f32 / (N - 1) as f32).cos() }
    let m = fft_mag(&v);
    let (f0, f1, n) = (p.f("f0").max(1.), p.f("f1").max(2.), p.i("bands").clamp(1, 512));
    let hz = rate as f32 / N as f32;
    (0..n).map(|i| {
        let e = |k: f32| f0 * (f1 / f0).powf(k / n as f32) / hz;
        let (a, z) = (e(i as f32), e(i as f32 + 1.).max(e(i as f32) + 1.));
        let mx = (a.floor() as usize..=(z.ceil() as usize)).filter_map(|j| m.get(j)).fold(0f32, |a, b| a.max(*b));
        // Skala dB: -66..-6 dBFS → 0..1.
        ((20. * (mx * 4. / N as f32).max(1e-6).log10() + 66.) / 60.).clamp(0., 1.2).powf(1.4)
    }).collect()
}
fn audio_wave(cx: &Ctx, p: &Params) -> Vec<f32> {
    let n = p.i("samples").clamp(8, 2048);
    let len = ((p.n("ms") / 1000. * 44_100.) as usize).clamp(n, 220_500);
    let Some((v, _)) = audio_window(cx, p, len, true) else { return vec![] };
    (0..n).map(|i| v[i * (len - 1) / (n - 1)]).collect()
}
/// Magnitudo FFT radix-2; panjang harus pangkat dua.
pub fn fft_mag(x: &[f32]) -> Vec<f32> {
    let n = x.len();
    let bits = n.trailing_zeros();
    let mut re: Vec<f32> = (0..n).map(|i| x[(i as u32).reverse_bits() as usize >> (32 - bits)]).collect();
    let mut im = vec![0f32; n];
    let mut l = 2;
    while l <= n {
        let a = -TAU / l as f32;
        for s in (0..n).step_by(l) {
            for k in 0..l / 2 {
                let (sn, cs) = (a * k as f32).sin_cos();
                let (i, j) = (s + k, s + k + l / 2);
                let (tr, ti) = (re[j] * cs - im[j] * sn, re[j] * sn + im[j] * cs);
                re[j] = re[i] - tr;
                im[j] = im[i] - ti;
                re[i] += tr;
                im[i] += ti;
            }
        }
        l *= 2;
    }
    (0..n / 2).map(|i| re[i].hypot(im[i])).collect()
}
/// FPS Posterize Time pertama yang aktif.
pub fn posterize_fps(l: &Layer, p: impl Fn(&Group) -> f64) -> Option<f64> {
    l.effects().find(|e| e.enabled && e.kind == "fx.postime").map(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cube_identity_and_invert() {
        let mk = |inv: bool| { let mut s = String::from("# uji\nTITLE \"x\"\nLUT_3D_SIZE 3\n"); for b in 0..3 { for g in 0..3 { for r in 0..3 { let v = [r, g, b].map(|v| { let v = v as f32 / 2.; if inv { 1. - v } else { v } }); s += &format!("{} {} {}\n", v[0], v[1], v[2]) } } } Lut::parse(&s).unwrap() };
        for c in [[0.1, 0.55, 0.9], [0., 1., 0.5]] {
            let (a, b) = (mk(false).at(c), mk(true).at(c));
            for i in 0..3 { assert!((a[i] - c[i]).abs() < 1e-5 && (b[i] - 1. + c[i]).abs() < 1e-5) }
        }
        assert!(Lut::parse("LUT_3D_SIZE 3\n0 0 0").is_none() && Lut::parse("").is_none());
    }
}
