//! Input Transform (log kamera ke layar), Swarm (kawanan), dan Compositing Options tiap efek.
use crate::buf::*;
use crate::fx::{Ctx, Sprite};
use crate::fx4::{Draws, Eye};
use crate::Buf;
use bm_core::eval::Params;
use bm_core::noise::{hash, noise3, rnd};
use bm_core::{Group, Node};
use glam::{DMat3, DVec3, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::{Arc, Mutex};

// ---------- Input Transform ----------
/// Kode kamera (0..1) menjadi cahaya linear, 0,18 = abu-abu tengah.
fn decode(from: usize, x: f64) -> f64 {
    match from {
        // LogC3, EI 800.
        0 => { let (cut, a, b, c, d, e, f) = (0.010591, 5.555556, 0.052272, 0.247190, 0.385537, 5.367655, 0.092809); if x > e * cut + f { (10f64.powf((x - d) / c) - b) / a } else { (x - f) / e } }
        1 => {
            let a = (2f64.powi(18) - 16.) / 117.45;
            let (b, c) = ((1023. - 95.) / 1023., 95. / 1023.);
            let s = 7. * 2f64.ln() * 2f64.powf(7. - 14. * c / b) / (a * b);
            let t = (2f64.powf(14. * (-c / b) + 6.) - 64.) / a;
            if x < 0. { x * s + t } else { (2f64.powf(14. * (x - c) / b + 6.) - 64.) / a }
        }
        2 | 3 => if x >= 171.2102946929 / 1023. { 10f64.powf((x * 1023. - 420.) / 261.5) * 0.19 - 0.01 } else { (x * 1023. - 95.) * 0.01125 / (171.2102946929 - 95.) },
        4 => if x < 0.181 { (x - 0.125) / 5.6 } else { 10f64.powf((x - 0.598206) / 0.241514) - 0.00873 },
        // Canon Log 3; skala 0,9 menyamakan reflektansi 90 persen.
        5 => 0.9 * if x < 0.097465473 { -(10f64.powf((0.12783901 - x) / 0.36726845) - 1.) / 14.98325 } else if x <= 0.15277891 { (x - 0.12512219) / 1.9754798 } else { (10f64.powf((x - 0.12240537) / 0.36726845) - 1.) / 14.98325 },
        // HLG: sinyal adegan, putih grafis 75 persen dijadikan 1.
        6 => { let (a, b, c) = (0.17883277, 0.28466892, 0.55991073); let e = if x <= 0.5 { x * x / 3. } else { (((x - c) / a).exp() + b) / 12. }; e / 0.265 }
        // Kamera Rec.709 sudah dirender untuk layar; dianggap berkurva sRGB.
        _ => if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) },
    }
}
/// Matriks RGB ke XYZ dari primer dan titik putih.
fn primaries(p: [[f64; 2]; 3], w: [f64; 2]) -> DMat3 {
    let c = |q: [f64; 2]| DVec3::new(q[0] / q[1], 1., (1. - q[0] - q[1]) / q[1]);
    let m = DMat3::from_cols(c(p[0]), c(p[1]), c(p[2]));
    let s = m.inverse() * c(w);
    DMat3::from_cols(m.x_axis * s.x, m.y_axis * s.y, m.z_axis * s.z)
}
const D65: [f64; 2] = [0.3127, 0.3290];
fn gamut(from: usize) -> DMat3 {
    let p = match from {
        0 => [[0.684, 0.313], [0.221, 0.848], [0.0861, -0.102]],
        1 => [[0.7347, 0.2653], [0.1424, 0.8576], [0.0991, -0.0308]],
        2 => [[0.766, 0.275], [0.225, 0.8], [0.089, -0.087]],
        3 => [[0.73, 0.28], [0.14, 0.855], [0.1, -0.05]],
        4 => [[0.73, 0.28], [0.165, 0.84], [0.1, -0.03]],
        5 => [[0.74, 0.27], [0.17, 1.14], [0.08, -0.1]],
        6 => [[0.708, 0.292], [0.17, 0.797], [0.131, 0.046]],
        _ => [[0.64, 0.33], [0.3, 0.6], [0.15, 0.06]],
    };
    primaries(p, D65)
}
/// Titik putih siang hari menurut suhu (rumus CIE).
fn daylight(k: f64) -> [f64; 2] {
    let k = k.clamp(2000., 25000.);
    let x = if k < 4000. { -0.2661239e9 / k.powi(3) - 0.2343589e6 / k.powi(2) + 0.8776956e3 / k + 0.17991 } else if k <= 7000. { -4.607e9 / k.powi(3) + 2.9678e6 / k.powi(2) + 0.09911e3 / k + 0.244063 } else { -2.0064e9 / k.powi(3) + 1.9018e6 / k.powi(2) + 0.24748e3 / k + 0.23704 };
    let y = if k < 4000. { -0.9549476 * x.powi(3) - 1.37418593 * x * x + 2.09137015 * x - 0.16748867 } else { -3. * x * x + 2.87 * x - 0.275 };
    [x, y]
}
/// Semua yang dibutuhkan satu piksel; dipakai bersama oleh CPU dan GPU.
pub(crate) struct Input {
    /// Kurva dekode 0..1 dalam 1024 langkah.
    pub lut: Vec<f32>,
    /// Baris matriks menuju Rec.709 linear, sudah memuat eksposur dan suhu.
    pub m: [f32; 9],
    pub tone: usize,
    pub sat: f32,
    pub amount: f32,
}
pub(crate) fn input(p: &Params) -> Input {
    let f = p.i("from");
    let to = gamut(9).inverse();
    // Adaptasi Bradford dari suhu yang dipilih ke D65; 6500 K berarti tidak berubah.
    let br = DMat3::from_cols(DVec3::new(0.8951, -0.7502, 0.0389), DVec3::new(0.2664, 1.7135, -0.0685), DVec3::new(-0.1614, 0.0367, 1.0296));
    let xyz = |q: [f64; 2]| DVec3::new(q[0] / q[1], 1., (1. - q[0] - q[1]) / q[1]);
    let (a, b) = (br * xyz(daylight(6500.)), br * xyz(daylight(p.n("kelvin"))));
    let cat = br.inverse() * DMat3::from_diagonal(b / a) * br;
    let ti = p.n("tint") / 100.;
    let m = DMat3::from_diagonal(DVec3::new(1. + ti * 0.12, 1. - ti * 0.2, 1. + ti * 0.12)) * to * cat * gamut(f) * 2f64.powf(p.n("exposure"));
    let r = m.transpose();
    Input {
        lut: (0..=1024).map(|i| decode(f, i as f64 / 1024.) as f32).collect(),
        m: [r.x_axis, r.y_axis, r.z_axis].map(|v| [v.x as f32, v.y as f32, v.z as f32]).concat().try_into().unwrap_or([0.; 9]),
        tone: p.i("tone"), sat: p.f("sat") / 100., amount: p.f("amount") / 100.,
    }
}
/// Rendering layar bergaya film: bahu panjang, kaki lembut, dan warna sangat terang memutih.
pub(crate) fn filmic(c: Vec3) -> Vec3 {
    // Pendekatan RRT + ODT (Stephen Hill).
    let v = Vec3::new(0.59719 * c.x + 0.35458 * c.y + 0.04823 * c.z, 0.07600 * c.x + 0.90834 * c.y + 0.01566 * c.z, 0.02840 * c.x + 0.13383 * c.y + 0.83777 * c.z).max(Vec3::ZERO);
    let r = (v * (v + 0.0245786) - 0.000090537) / (v * (0.983729 * v + 0.4329510) + 0.238081);
    Vec3::new(1.60475 * r.x - 0.53108 * r.y - 0.07367 * r.z, -0.10208 * r.x + 1.10813 * r.y - 0.00605 * r.z, -0.00327 * r.x - 0.07276 * r.y + 1.07602 * r.z)
}
impl Input {
    fn one(&self, c: [f32; 3]) -> [f32; 3] {
        let d = |v: f32| { let q = v.clamp(0., 1.) * 1024.; let i = (q as usize).min(1023); lerp(self.lut[i], self.lut[i + 1], q - i as f32) };
        let (r, g, b) = (d(c[0]), d(c[1]), d(c[2]));
        let m = &self.m;
        let v = Vec3::new(m[0] * r + m[1] * g + m[2] * b, m[3] * r + m[4] * g + m[5] * b, m[6] * r + m[7] * g + m[8] * b);
        // Eksposur 1,8 menempatkan abu-abu 18 persen di tempat yang sama dengan layar biasa.
        let v = match self.tone { 0 => filmic(v * 1.8), 1 => { let q = v.max(Vec3::ZERO); let k = 0.6; Vec3::from([q.x, q.y, q.z].map(|x| if x < k { x } else { k + (1. - k) * (1. - (-(x - k) / (1. - k)).exp()) })) } _ => v };
        let l = v.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        let v = (Vec3::splat(l) + (v - l) * self.sat).clamp(Vec3::ZERO, Vec3::ONE);
        let o = [v.x, v.y, v.z].map(crate::mesh::srgb);
        std::array::from_fn(|i| lerp(c[i], o[i], self.amount))
    }
}

// ---------- Swarm ----------
#[derive(Clone, Copy)]
struct Bird {
    q: Vec3,
    v: Vec3,
}
/// Rekaman kawanan per 1/30 detik; diperpanjang seperlunya supaya maju dan mundur sama hasilnya.
type Tape = Arc<Mutex<Vec<Arc<Vec<Bird>>>>>;
static TAPES: Mutex<Vec<(u64, Tape)>> = Mutex::new(vec![]);
const STEP: f64 = 1. / 30.;
fn tape(k: u64) -> Tape {
    let mut t = TAPES.lock().unwrap();
    if let Some(x) = t.iter().find(|x| x.0 == k) { return x.1.clone() }
    if t.len() >= 6 { t.remove(0); }
    let x = Tape::default();
    t.push((k, x.clone()));
    x
}
pub(crate) fn swarm(p: &Params, cx: &Ctx, s: f32, org: [i32; 2]) -> Draws {
    let lt = cx.layer.local(cx.t).clamp(0., 600.);
    let n = p.i("count").clamp(2, 4000);
    let (sd, sp) = (p.n("seed") as u64, p.f("speed").max(1.));
    let (near, sight) = (p.f("near").max(0.5), p.f("sight").max(1.));
    let w = |k: &str| p.f(k) / 100.;
    let (sep, ali, coh, wild, follow) = (w("sep"), w("ali"), w("coh"), w("wild"), p.f("follow") / 100.);
    let area = Vec3::from(p.get("area").v3().map(|v| v as f32));
    let base = cx.t - cx.layer.local(cx.t);
    let goal = |t: f64| { let q = Params { t: base + t, ..*p }.v2("target"); Vec3::new(q[0] as f32, q[1] as f32, 0.) };
    // Kunci: semua nilai yang menentukan gerak, termasuk keyframe titik tujuan.
    let mut key = hash(cx.layer.id ^ cx.size[0].to_bits());
    for v in [n as f32, sd as f32, sp, near, sight, sep, ali, coh, wild, follow, area.x, area.y, area.z] { key = hash(key ^ v.to_bits() as u64) }
    let steps = (lt / STEP).floor() as usize;
    if let Some(q) = p.group.prop("target") {
        if q.expr.is_some() { for i in 0..=(steps + 1) { let g = goal(i as f64 * STEP); key = hash(key ^ (g.x.to_bits() as u64) << 32 ^ g.y.to_bits() as u64) } }
        else { for b in format!("{:?}{:?}", q.value, q.keys).bytes() { key = (key ^ b as u64).wrapping_mul(0x100_0000_01B3) } }
    }
    let t = tape(key);
    let mut log = t.lock().unwrap();
    if log.is_empty() {
        let o = goal(0.);
        log.push(Arc::new((0..n).map(|i| { let id = hash(sd ^ (i as u64 + 1) * 0x9E37_79B9); let r = |k| rnd(id, k) as f32 * 2. - 1.; let a = rnd(id, 7) as f32 * TAU; Bird { q: o + Vec3::new(r(1), r(2), r(3)) * area * 0.5, v: Vec3::new(a.cos(), a.sin(), r(4) * 0.5).normalize() * sp * 0.8 } }).collect()));
    }
    while log.len() < steps + 2 {
        let k = log.len();
        let old = log[k - 1].clone();
        let to = goal(k as f64 * STEP);
        // Petak seukuran jarak pandang: tetangga hanya dicari di 27 petak.
        let cell = |q: Vec3| (q / sight).floor().as_ivec3().to_array();
        let mut grid: HashMap<[i32; 3], Vec<u32>> = HashMap::with_capacity(n);
        for (i, b) in old.iter().enumerate() { grid.entry(cell(b.q)).or_default().push(i as u32) }
        let h = STEP as f32;
        let new: Vec<Bird> = old.par_iter().enumerate().map(|(i, b)| {
            let c = cell(b.q);
            let (mut away, mut mv, mut mq, mut m) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO, 0f32);
            'cari: for x in -1..=1 { for y in -1..=1 { for z in -1..=1 {
                for j in grid.get(&[c[0] + x, c[1] + y, c[2] + z]).into_iter().flatten() {
                    if *j as usize == i { continue }
                    let o = &old[*j as usize];
                    let d = b.q - o.q;
                    let l = d.length();
                    if l > sight { continue }
                    if l < near { away += d / l.max(0.01) * (1. - l / near) }
                    mv += o.v;
                    mq += o.q;
                    m += 1.;
                    if m >= 60. { break 'cari }
                }
            } } }
            let mut a = away * sep * 6.;
            if m > 0. { a += (mv / m - b.v) / sp * ali * 2.5 + (mq / m - b.q) / sight * coh * 1.4 }
            let g = b.q / (sight * 4.);
            let t = k as f32 * h * 0.5;
            a += Vec3::new(noise3(g.x, g.y, g.z + t, 21), noise3(g.x + 31.7, g.y, g.z + t, 22), noise3(g.x, g.y + 71.3, g.z + t, 23)) * wild * 3.;
            let d = to - b.q;
            a += d.normalize_or_zero() * (d.length() / (sight * 6.)).min(1.6) * follow * 1.6;
            let mut v = b.v + a * sp * h;
            // Laju dijaga di sekitar nilai pilihan; burung tidak berhenti dan tidak melesat.
            let l = v.length().max(1e-3);
            v *= lerp(l, l.clamp(sp * 0.6, sp * 1.35), 0.5) / l;
            Bird { q: b.q + (b.v + v) * 0.5 * h, v }
        }).collect();
        log.push(Arc::new(new));
        if log.len() > 18_002 { break }
    }
    let tail = p.f("trail").max(0.) as f64;
    let m = if tail > 0. { ((tail / STEP).ceil() as usize).clamp(2, 60) } else { 0 };
    // Salin hanya rekaman yang dipakai supaya kunci cepat dilepas.
    let last = log.len() - 1;
    let from = steps.saturating_sub(((tail / STEP).ceil() as usize) + 1);
    let part: Vec<Arc<Vec<Bird>>> = log[from..=last.min(steps + 1)].to_vec();
    drop(log);
    let at = |i: usize, t: f64| -> Option<Bird> {
        if t < 0. { return None }
        let f = (t / STEP - from as f64).max(0.);
        let k = (f as usize).min(part.len() - 1);
        let (a, b) = (part[k][i], part[(k + 1).min(part.len() - 1)][i]);
        let u = (f - k as f64).clamp(0., 1.) as f32;
        Some(Bird { q: a.q.lerp(b.q, u), v: a.v.lerp(b.v, u) })
    };
    let eye = Eye::new(cx, p.b("camera"), s, org);
    let (size, szr, op, shape, add) = (p.f("size"), p.f("size_r") / 100., p.f("opacity") / 100., p.i("shape"), p.i("blend") == 0);
    let (cm, grad) = (p.i("color_mode"), bm_core::value::gradient(p.get("grad").text()));
    let tint = |id: u64, b: &Bird| bm_core::value::gradient_at(&grad, match cm { 1 => smooth(sp * 0.6, sp * 1.35, b.v.length()), 2 => smooth(-area.z.max(200.), area.z.max(200.), b.q.z), _ => rnd(id, 20) as f32 });
    let mut out = Draws { add, ..Default::default() };
    type One = (f32, [f32; 2], f32, [f32; 3], Option<[f32; 2]>, Vec<([f32; 2], [f32; 2], f32, Px)>);
    let mut v: Vec<One> = (0..n).into_par_iter().filter_map(|i| {
        let id = hash(sd ^ (i as u64 + 1) * 0x9E37_79B9);
        let b = at(i, lt)?;
        let (xy, k, z) = eye.see(b.q)?;
        let r = size * (1. - szr * rnd(id, 30) as f32) * k * s * 0.5;
        if r < 0.02 { return None }
        let c = tint(id, &b);
        let mut ln = vec![];
        let mut a = Some((xy, k));
        for j in 1..=m {
            let f = j as f64 / m as f64;
            let q = at(i, lt - tail * f).and_then(|b| eye.see(b.q)).map(|e| (e.0, e.1));
            if let (Some(a), Some(q)) = (a, q) { let w = 1. - (j as f32 - 0.5) / m as f32; ln.push((a.0, q.0, r * 0.55 * w.max(0.1), premul([c[0], c[1], c[2], 1.], op * w * 0.8))) }
            a = q;
        }
        let head = (shape == 1).then(|| eye.see(b.q - b.v / sp * size * 1.8).map(|e| e.0)).flatten();
        Some((z, xy, r, c, head, ln))
    }).collect();
    v.par_sort_by(|a, b| b.0.total_cmp(&a.0));
    let spr = if shape == 2 { crate::fx::other(cx, p, "sprite", s.max(0.25)) } else { None };
    for d in &mut v { out.lines.append(&mut d.5) }
    if let Some(t) = spr { out.tex.push((t, v.iter().map(|d| (d.1, d.2, 0., op, None)).collect())); return out }
    for d in v {
        match d.4 { Some(t) => out.lines.push((d.1, t, d.2, premul([d.3[0], d.3[1], d.3[2], 1.], op))), None => out.dots.push(Sprite { x: d.1[0], y: d.1[1], r: d.2 * 1.6, c: [d.3[0], d.3[1], d.3[2], 1.], a: op, rot: 0., shape: 0, add }) }
    }
    out
}
pub(crate) fn time_dependent(k: &str) -> bool {
    matches!(k, "fx.swarm" | "fx.aimatte" | "fx.cafill") || crate::fx9::time_dependent(k)
}
/// Konfigurasi untuk efek ini: miliknya sendiri, atau yang dipilih di Project Settings.
pub fn ocio_proc(own: &str, project: &str, space: &str, back: bool) -> Result<Arc<crate::ocio::Proc>, String> {
    let (own, space) = (own.trim(), space.trim());
    let c = if own.is_empty() { project } else { own };
    if c.is_empty() { return Err("pilih berkas .ocio".into()) }
    if space.is_empty() { return Err("pilih ruang warna".into()) }
    crate::ocio::Config::open(c)?.space(space, back)
}
fn ocio(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    use crate::view::{enc, lin};
    let back = p.i("dir") == 1;
    let Ok(q) = ocio_proc(p.get("config").text(), &cx.r.proj.color.ocio, p.get("space").text(), back) else { return b };
    // EXR dan HDR dibuka sebagai cahaya linear yang dikodekan, jadi angka aslinya dikembalikan dulu.
    let light = match p.i("code") { 1 => false, 2 => true, _ => matches!(cx.layer.kind, bm_core::LayerKind::Item(i) if cx.r.proj.footage(i).is_some_and(|f| { let e = f.path.to_lowercase(); e.ends_with(".exr") || e.ends_with(".hdr") })) };
    b.map_rgb(|c| if back { q.run(c.map(lin)).map(|v| if light { enc(v) } else { v }) } else { q.run(if light { c.map(lin) } else { c }).map(enc) });
    b
}
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    match p.group.kind.as_str() {
        "fx.input" => { let mut b = b; let q = input(p); b.map_rgb(|c| q.one(c)); b }
        "fx.ocio" => ocio(b, p, cx),
        "fx.swarm" => crate::fx4::draw(b, p, cx, swarm),
        _ => crate::fx9::apply(b, p, cx),
    }
}

// ---------- Compositing Options ----------
/// Pilihan penggabungan milik sebuah efek, bila dipasang dan aktif.
pub(crate) fn options(g: &Group) -> Option<&Group> {
    g.items.iter().find_map(|n| match n { Node::Group(g) if g.kind == "opt.mask" && g.enabled => Some(g), _ => None })
}
/// Campur hasil efek dengan gambar sebelumnya menurut opasitas, mask layer, dan matte.
pub(crate) fn limit(old: Buf, new: Buf, o: &Group, p: &Params, cx: &Ctx) -> Buf {
    let q = Params { group: o, ..*p };
    let op = q.f("opacity") / 100.;
    let (inv, by_luma) = (q.b("invert"), q.i("matte_from") == 1);
    let d = crate::Dim::of(&new);
    let mask = (q.i("mask") > 0).then(|| cx.r.one_mask(d, cx, q.i("mask") - 1)).flatten();
    let matte = cx.comp.layer(q.n("matte") as u64).filter(|l| l.id != cx.layer.id).and_then(|l| cx.r.layer_content(cx.comp, l, cx.t, new.scale, cx.depth + 1, None));
    let (dx, dy) = (new.ox - old.ox, new.oy - old.oy);
    let mt = matte.as_ref().map(|m| (m, new.ox - m.ox, new.oy - m.oy));
    let on = mask.is_some() || mt.is_some();
    let w = new.w;
    let mut n = new;
    n.map(|x, y, v| {
        let mut k = 1.;
        if let Some(m) = &mask { k *= m[y * w + x] }
        if let Some((m, ax, ay)) = &mt { let q = m.get(x as i32 + ax, y as i32 + ay); k *= if by_luma { luma(q).clamp(0., 1.) } else { q[3] } }
        if inv && on { k = 1. - k }
        mix(old.get(x as i32 + dx, y as i32 + dy), v, k * op)
    });
    n
}
/// Nilai opasitas efek; nol berarti efeknya tidak perlu dihitung.
pub(crate) fn idle(o: &Group, p: &Params) -> bool {
    Params { group: o, ..*p }.f("opacity") <= 0.
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_curves_put_grey_where_the_makers_say() {
        // Kode 18 persen abu-abu menurut dokumen tiap pembuat kamera.
        for (f, code) in [(0, 0.3910), (1, 0.2784), (2, 420. / 1023.), (4, 0.4233), (5, 0.3434)] {
            let v = decode(f, code);
            assert!((v - 0.18).abs() < 0.004, "{f}: {v}");
        }
        // Abu-abu tetap abu-abu di semua gamut.
        for f in 0..8 {
            let v = gamut(9).inverse() * gamut(f) * DVec3::splat(0.18);
            assert!((v - DVec3::splat(0.18)).abs().max_element() < 1e-3, "{f}: {v}");
        }
        for f in 0..8 { let mut a = -9.; for i in 0..=100 { let v = decode(f, i as f64 / 100.); assert!(v >= a && v.is_finite(), "{f} {i}"); a = v } }
    }
}
