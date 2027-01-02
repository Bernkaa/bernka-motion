//! Efek kanal 3D (OpenEXR), VR 360, distorsi berkuas, simulasi, dan keying lanjutan. Semua ditulis dari nol menurut kegunaannya.
use crate::buf::*;
use crate::fx::{at_time, other, pad_for, rot2, Ctx};
use crate::{Aux, Buf};
use bm_core::eval::Params;
use bm_core::noise::{hash, noise3, rnd};
use bm_core::{BPath, FootageKind, LayerKind, Value};
use glam::{DMat3, DVec2, EulerRot, Mat3, Vec2, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex, OnceLock};

pub fn time_dependent(k: &str) -> bool {
    k.starts_with("fx.ch_") || matches!(k, "fx.shakedeblur" | "fx.ripplepulse" | "fx.smoothie" | "fx.rollshutter" | "fx.warpstab" | "fx.glue" | "fx.vegas" | "fx.vr_glitch" | "fx.vr_noise" | "fx.matchgrain" | "fx.carddance" | "fx.bubbles" | "fx.mercury" | "fx.foam" | "fx.waveworld" | "fx.warpo" | "fx.blobby" | "fx.vectorblur" | "fx.liquify" | "fx.hair")
}
fn c3(c: Px) -> [f32; 3] { [c[0], c[1], c[2]] }
fn opaque(c: [f32; 3]) -> Px { [c[0], c[1], c[2], 1.] }
fn hue(h: f32) -> [f32; 3] { [0., 2. / 3., 1. / 3.].map(|o| ((h + o).rem_euclid(1.) * 6. - 3.).abs().clamp(1., 2.) - 1.) }

// ---------- Kanal tambahan dari OpenEXR ----------
fn aux(cx: &Ctx) -> Option<Arc<Aux>> {
    let LayerKind::Item(i) = cx.layer.kind else { return None };
    cx.r.media.aux(cx.r.proj.footage(i)?, cx.r.source_time(cx.comp, cx.layer, cx.t))
}
/// Kanal bernama salah satu dari `names`, dicocokkan dengan bagian terakhir atau nama lengkapnya.
fn find<'a>(a: &'a Aux, names: &[&str]) -> Option<&'a [f32]> {
    names.iter().find_map(|n| a.ch.iter().find(|c| c.0.eq_ignore_ascii_case(n) || c.0.rsplit('.').next().is_some_and(|l| l.eq_ignore_ascii_case(n)))).map(|c| &c.1[..])
}
const Z: &[&str] = &["Z", "depth", "ViewLayer.Depth.Z", "zdepth"];
const OBJ: &[&str] = &["objectid", "object_id", "objid", "id", "IndexOB"];
const MATID: &[&str] = &["materialid", "material_id", "matid", "IndexMA"];
/// Pembaca satu kanal di titik buffer.
fn read<'a>(a: &'a Aux, d: &'a [f32], b: &Buf, cx: &Ctx) -> impl Fn(f32, f32) -> f32 + Sync + 'a {
    let (kx, ky) = (a.w as f32 / cx.size[0] as f32 / b.scale, a.h as f32 / cx.size[1] as f32 / b.scale);
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    move |x, y| { let (i, j) = (((x + ox) * kx).floor(), ((y + oy) * ky).floor()); d.get(j.clamp(0., a.h as f32 - 1.) as usize * a.w + i.clamp(0., a.w as f32 - 1.) as usize).copied().unwrap_or(0.) }
}
fn unit(v: f32, lo: f32, hi: f32) -> f32 { let r = (v - lo) / if (hi - lo).abs() < 1e-9 { 1e-9 } else { hi - lo }; if r.is_finite() { r.clamp(0., 1.) } else { 1. } }
/// Hash nama Cryptomatte: MurmurHash3 32-bit dengan eksponen yang dijaga tetap sah.
pub fn crypto_hash(name: &str) -> u32 {
    let (d, mut h) = (name.as_bytes(), 0u32);
    let k = |k: u32| k.wrapping_mul(0xcc9e2d51).rotate_left(15).wrapping_mul(0x1b873593);
    let c = d.chunks_exact(4);
    let r = c.remainder();
    for q in c { h = (h ^ k(u32::from_le_bytes([q[0], q[1], q[2], q[3]]))).rotate_left(13).wrapping_mul(5).wrapping_add(0xe6546b64) }
    if !r.is_empty() { h ^= k(r.iter().enumerate().fold(0, |a, (i, v)| a | (*v as u32) << (8 * i))) }
    h ^= d.len() as u32;
    h = (h ^ h >> 16).wrapping_mul(0x85ebca6b);
    h = (h ^ h >> 13).wrapping_mul(0xc2b2ae35);
    h ^= h >> 16;
    let e = h >> 23 & 255;
    if e == 0 || e == 255 { h ^ 1 << 23 } else { h }
}
fn channels(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let Some(a) = aux(cx) else { return b };
    let (lo, hi, inv) = (p.f("black"), p.f("white"), p.b("invert"));
    let fl = |v: f32| if inv { 1. - v } else { v };
    match p.group.kind.as_str() {
        "fx.ch_extract" => {
            let k = p.i("channel");
            if matches!(k, 2 | 3) {
                let n: &[&[&str]] = if k == 2 { &[&["U", "uv.x", "UV.R"], &["V", "uv.y", "UV.G"]] } else { &[&["NX", "N.X", "normal.X", "normal.R"], &["NY", "N.Y", "normal.Y", "normal.G"], &["NZ", "N.Z", "normal.Z", "normal.B"]] };
                let v: Vec<_> = n.iter().map(|n| find(&a, n).map(|d| read(&a, d, &b, cx))).collect();
                if v.iter().all(Option::is_none) { return b }
                b.map(|x, y, _| { let mut c = [0.; 3]; for (i, f) in v.iter().enumerate() { if let Some(f) = f { let q = f(x as f32 + 0.5, y as f32 + 0.5); c[i] = if k == 3 { q * 0.5 + 0.5 } else { q.rem_euclid(1.0001) } } } opaque(c) });
                return b;
            }
            let Some(d) = find(&a, match k { 0 => Z, 1 => OBJ, 4 => &["coverage"], _ => MATID }) else { return b };
            let f = read(&a, d, &b, cx);
            b.map(|x, y, _| opaque([fl(unit(f(x as f32 + 0.5, y as f32 + 0.5), lo, hi)); 3]));
        }
        "fx.ch_depth" | "fx.ch_fog" => {
            let Some(d) = find(&a, Z) else { return b };
            let f = read(&a, d, &b, cx);
            if p.group.kind == "fx.ch_depth" {
                let (z, w) = (p.f("depth"), p.f("feather"));
                b.map(|x, y, q| { let v = f(x as f32 + 0.5, y as f32 + 0.5); let m = if w > 0. { unit(v, z + w, z) } else { (v <= z) as u8 as f32 }; mul(q, fl(m)) });
            } else {
                let (z0, z1, den, op, col) = (p.f("start"), p.f("end"), p.f("scatter") / 100., p.f("opacity") / 100., p.c("color"));
                let g = other(cx, p, "layer", b.scale);
                let amt = p.f("contrib") / 100.;
                let src = b.clone();
                let back = p.b("back");
                b.map(|x, y, q| {
                    let v = f(x as f32 + 0.5, y as f32 + 0.5);
                    // Tanpa benda (jarak tak hingga) kabut hanya dipakai bila diminta.
                    if !back && !(v < 1e9) { return q }
                    let t = unit(v, z0, z1);
                    let t = lerp(t, 1. - (-3. * t).exp(), den);
                    let n = g.as_ref().map_or(1., |g| lerp(1., luma(at_px(g, &src, x as f32 + 0.5, y as f32 + 0.5)), amt));
                    mix(q, mul(col, q[3].max(if back { 1. } else { 0. })), t * op * n)
                });
            }
        }
        "fx.ch_idmatte" => {
            let Some(d) = find(&a, if p.i("aux") == 0 { OBJ } else { MATID }) else { return b };
            let (f, id) = (read(&a, d, &b, cx), p.f("id").round());
            let mut m = b.like();
            m.map(|x, y, _| [0., 0., 0., (f(x as f32 + 0.5, y as f32 + 0.5).round() == id) as u8 as f32]);
            let w = p.f("feather") * b.scale;
            if w > 0.1 { m = gauss(&m, w / 2., w / 2., true) }
            let w = b.w;
            b.map(|x, y, q| mul(q, fl(m.px[y * w + x][3])));
        }
        "fx.ch_ident" => {
            let Some(d) = find(&a, if p.i("aux") == 0 { OBJ } else { MATID }) else { return b };
            let (f, id, k) = (read(&a, d, &b, cx), p.f("id").round(), p.i("display"));
            b.map(|x, y, q| {
                let v = f(x as f32 + 0.5, y as f32 + 0.5).round();
                match k { 0 => if v == 0. { [0., 0., 0., 1.] } else { let h = rnd(hash(v as i64 as u64), 1) as f32; opaque(hue(h).map(|c| lerp(0.25, 0.95, c))) }, 1 => opaque([(v == id) as u8 as f32; 3]), 2 => mul(q, (v == id) as u8 as f32), _ => opaque([v / 255.; 3]) }
            });
        }
        "fx.ch_exr" => {
            let v: Vec<_> = ["r", "g", "b", "a"].iter().map(|k| { let Value::Text(n) = p.get(k) else { return None }; let n = n.trim().to_string(); a.ch.iter().find(|c| c.0.eq_ignore_ascii_case(&n)).map(|c| &c.1[..]).or_else(|| (!n.is_empty()).then(|| find(&a, &[&n])).flatten()).map(|d| read(&a, d, &b, cx)) }).collect();
            if v.iter().all(Option::is_none) { return b }
            b.map(|x, y, q| {
                let g = |i: usize, or: f32| v[i].as_ref().map_or(or, |f| { let u = (f(x as f32 + 0.5, y as f32 + 0.5) - lo) / (hi - lo).max(1e-9); if u.is_finite() { fl(u) } else { 0. } });
                let al = v[3].as_ref().map_or(q[3], |f| f(x as f32 + 0.5, y as f32 + 0.5).clamp(0., 1.));
                [g(0, 0.).max(0.) * al, g(1, 0.).max(0.) * al, g(2, 0.).max(0.) * al, al]
            });
        }
        _ => crypto(&mut b, p, cx, &a),
    }
    b
}
fn crypto(b: &mut Buf, p: &Params, cx: &Ctx, a: &Aux) {
    // Lapisan Cryptomatte: pasangan (id, cakupan) di kanal R/G dan B/A bernama <nama>00, <nama>01, ...
    let mut base: Vec<String> = a.meta.iter().filter(|m| m.0.starts_with("cryptomatte/") && m.0.ends_with("/name")).map(|m| m.1.clone()).collect();
    if base.is_empty() { base = a.ch.iter().filter_map(|c| c.0.rsplit_once('.')).filter(|c| c.0.ends_with("00")).map(|c| c.0[..c.0.len() - 2].to_string()).collect() }
    base.dedup();
    let Some(name) = base.get(p.i("layer").min(base.len().saturating_sub(1))) else { return };
    let get = |r: usize, k: [&str; 2]| a.ch.iter().find(|c| k.iter().any(|k| c.0 == format!("{name}{r:02}.{k}"))).map(|c| &c.1[..]);
    let mut pair = vec![];
    for r in 0..8 { for k in [[["R", "r"], ["G", "g"]], [["B", "b"], ["A", "a"]]] { if let (Some(i), Some(c)) = (get(r, k[0]), get(r, k[1])) { pair.push((i, c)) } } }
    if pair.is_empty() { return }
    let f: Vec<_> = pair.iter().map(|q| (read(a, q.0, b, cx), read(a, q.1, b, cx))).collect();
    let Value::Text(s) = p.get("select") else { return };
    let mut want: Vec<u32> = s.split([',', '\n']).map(str::trim).filter(|s| !s.is_empty()).map(|s| s.strip_prefix('<').and_then(|s| s.strip_suffix('>')).and_then(|s| u32::from_str_radix(s, 16).ok()).unwrap_or_else(|| crypto_hash(s))).collect();
    if p.b("pick") { let q = b.to_px(p.v2("point")); want.push(f[0].0(q[0], q[1]).to_bits()) }
    let mode = p.i("output");
    b.map(|x, y, q| {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        if mode == 0 {
            let mut c = [0.; 3];
            for (i, w) in &f { let (i, w) = (i(x, y).to_bits(), w(x, y)); if w > 0. { let on = want.contains(&i); let k = hue(rnd(hash(i as u64), 2) as f32); for n in 0..3 { c[n] += w * if on { 1. } else { lerp(0.15, 0.7, k[n]) } } } }
            return opaque(c);
        }
        let m = f.iter().filter(|f| want.contains(&f.0(x, y).to_bits())).map(|f| f.1(x, y)).sum::<f32>().clamp(0., 1.);
        if mode == 1 { mul(q, m) } else { opaque([m; 3]) }
    });
}
/// Layer lain di bidang yang sama: piksel buffer `b` → warna.
fn at_px(m: &Buf, b: &Buf, x: f32, y: f32) -> Px {
    let k = m.scale / b.scale;
    m.sample((x + b.ox as f32) * k - m.ox as f32, (y + b.oy as f32) * k - m.oy as f32)
}

// ---------- Gerak kamera footage ----------
type Key = (u64, i64);
/// Gerak dari frame sumber `i` ke `i + 1`, dalam koordinat 0..1 terhadap lebar gambar.
pub(crate) fn motion(cx: &Ctx, i: i64) -> Option<DMat3> {
    static C: OnceLock<Mutex<HashMap<Key, Option<DMat3>>>> = OnceLock::new();
    let LayerKind::Item(id) = cx.layer.kind else { return None };
    let f = cx.r.proj.footage(id).filter(|f| f.kind == FootageKind::Video || matches!(f.kind, FootageKind::Sequence { .. }))?;
    let n = (f.dur * f.fps).round() as i64;
    if i < 0 || i + 1 >= n { return Some(DMat3::IDENTITY) }
    let key = (f.path.bytes().fold(f.fps.to_bits(), |h, b| hash(h ^ b as u64)), i);
    let c = C.get_or_init(Default::default);
    if let Some(m) = c.lock().unwrap().get(&key) { return *m }
    let gray = |i: i64| {
        let b = cx.r.media.frame_small(f, (i as f64 + 0.5) / f.fps, 0.25)?;
        let st = (b.w / 480).max(1);
        Some(bm_vision::Pyr::new(bm_vision::Gray::from_fn(b.w / st, b.h / st, |x, y| luma(b.px[y * st * b.w + x * st])), 24))
    };
    let r = (|| {
        let (a, b) = (gray(i)?, gray(i + 1)?);
        let w = a.w() as f64;
        let pts = bm_vision::flow::corners(&a.0[0], 260, 10., &|_, _| true, &[]);
        let q: Vec<([f32; 2], [f32; 2])> = pts.iter().map(|p| (*p, *p)).collect();
        let v: Vec<(DVec2, DVec2)> = bm_vision::flow::track(&a, &b, &q, 7, 1.).into_iter().zip(&pts).filter_map(|(e, p)| e.map(|e| (DVec2::new(p[0] as f64, p[1] as f64) / w, DVec2::new(e[0] as f64, e[1] as f64) / w))).collect();
        if v.len() < 8 { return None }
        bm_vision::planar::robust(bm_vision::planar::Motion::Similarity, &v, 1.5 / w).map(|r| r.0)
    })();
    let mut g = c.lock().unwrap();
    if g.len() > 40_000 { g.clear() }
    g.insert(key, r);
    r
}
fn source_index(cx: &Ctx) -> Option<i64> {
    let LayerKind::Item(id) = cx.layer.kind else { return None };
    Some((cx.r.source_time(cx.comp, cx.layer, cx.t) * cx.r.proj.footage(id)?.fps + 1e-3).floor() as i64)
}
/// Gambar `b` ditarik lewat `f`: piksel tujuan → piksel asal.
pub(crate) fn pull(b: &Buf, out: &Buf, clamp: bool, f: impl Fn(f32, f32) -> [f32; 2] + Sync) -> Buf {
    let mut o = out.like();
    o.map(|x, y, _| { let q = f(x as f32 + 0.5, y as f32 + 0.5); if clamp { b.sample_clamp(q[0], q[1]) } else { b.sample(q[0], q[1]) } });
    o
}

// ---------- Distorsi berkuas dan bermask ----------
/// Medan geser pada kisi kasar; nilainya = asal dikurangi tujuan, dalam piksel buffer.
struct Field { w: usize, h: usize, st: f32, d: Vec<[f32; 2]> }
impl Field {
    fn new(b: &Buf, st: f32) -> Field { let (w, h) = ((b.w as f32 / st).ceil() as usize + 2, (b.h as f32 / st).ceil() as usize + 2); Field { w, h, st, d: vec![[0.; 2]; w * h] } }
    fn at(&self, x: f32, y: f32) -> [f32; 2] {
        let (x, y) = ((x / self.st).clamp(0., self.w as f32 - 1.001), (y / self.st).clamp(0., self.h as f32 - 1.001));
        let (i, j, u, v) = (x as usize, y as usize, x.fract(), y.fract());
        let g = |i: usize, j: usize| self.d[j.min(self.h - 1) * self.w + i.min(self.w - 1)];
        std::array::from_fn(|k| lerp(lerp(g(i, j)[k], g(i + 1, j)[k], u), lerp(g(i, j + 1)[k], g(i + 1, j + 1)[k], u), v))
    }
    /// Satu tekanan kuas di `c`: `f(vektor dari pusat, bobot)` = geseran asal.
    fn dab(&mut self, c: [f32; 2], r: f32, f: impl Fn([f32; 2], f32, [f32; 2]) -> [f32; 2]) {
        let g = |v: f32, n: usize| (v / self.st).clamp(0., n as f32 - 1.) as usize;
        let (x0, x1, y0, y1) = (g(c[0] - r, self.w), g(c[0] + r, self.w) + 1, g(c[1] - r, self.h), g(c[1] + r, self.h) + 1);
        let mut set = vec![];
        for j in y0..y1.min(self.h) { for i in x0..x1.min(self.w) {
            let p = [i as f32 * self.st, j as f32 * self.st];
            let v = [p[0] - c[0], p[1] - c[1]];
            let d = v[0].hypot(v[1]) / r;
            if d >= 1. { continue }
            let w = (1. - d * d).powi(2);
            let e = f(v, w, self.d[j * self.w + i]);
            let o = self.at(p[0] + e[0], p[1] + e[1]);
            set.push((j * self.w + i, [e[0] + o[0], e[1] + o[1]]));
        } }
        for (i, v) in set { self.d[i] = v }
    }
}
fn liquify(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let lt = cx.layer.local(cx.t);
    let mut f = Field::new(&b, 4.);
    for g in p.group.groups().filter(|g| g.kind == "liq.stroke" && g.enabled) {
        let q = Params { group: g, ..*p };
        if lt < q.n("from") - 1e-4 { continue }
        let Value::Path(path) = q.get("path") else { continue };
        let (st, en) = (q.n("start") / 100., q.n("end") / 100.);
        if en <= st { continue }
        let (r, k, mode) = ((q.f("size") * s / 2.).max(2.), (q.f("pressure") / 100.).clamp(0., 1.), q.i("mode"));
        let pts: Vec<[f32; 2]> = crate::vector::poly(&path).iter().map(|q| b.to_px(*q)).collect();
        if pts.is_empty() { continue }
        let v = along(&pts, (r * 0.15).max(1.));
        let (a, z) = ((st * v.len() as f64) as usize, ((en * v.len() as f64).ceil() as usize).min(v.len()));
        for i in a..z {
            let (c, prev) = (v[i], v[i.saturating_sub(1)]);
            let m = [c[0] - prev[0], c[1] - prev[1]];
            f.dab(c, r, |v, w, old| {
                let w = w * k;
                match mode {
                    0 => [-m[0] * w, -m[1] * w],
                    1 | 2 => { let a = w * 0.12 * if mode == 1 { -1. } else { 1. }; let (x, y) = rot2(v[0], v[1], a); [x - v[0], y - v[1]] }
                    3 => [v[0] * w * 0.1, v[1] * w * 0.1],
                    4 => [-v[0] * w * 0.1, -v[1] * w * 0.1],
                    5 => [-m[1] * w, m[0] * w],
                    _ => [-old[0] * w * 0.2, -old[1] * w * 0.2],
                }
            });
        }
    }
    let a = p.f("amount") / 100.;
    pull(&b, &b, false, |x, y| { let d = f.at(x, y); [x + d[0] * a, y + d[1] * a] })
}
/// Titik berjarak `st` di sepanjang garis.
pub(crate) fn along(p: &[[f32; 2]], st: f32) -> Vec<[f32; 2]> {
    let mut v = vec![p[0]];
    let mut left = st;
    for w in p.windows(2) {
        let l = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let mut d = left;
        while d <= l { let t = d / l.max(1e-6); v.push([lerp(w[0][0], w[1][0], t), lerp(w[0][1], w[1][1], t)]); d += st; if v.len() > 20_000 { return v } }
        left = d - l;
    }
    v
}
pub(crate) fn mask_of(p: &Params, cx: &Ctx, k: &str) -> Option<BPath> {
    mask_nth(p, cx, p.i(k))
}
/// Mask nomor `n`, mulai dari 1.
pub(crate) fn mask_nth(p: &Params, cx: &Ctx, n: usize) -> Option<BPath> {
    let n = n.checked_sub(1)?;
    let g = cx.layer.masks().nth(n)?;
    match (Params { group: g, ..*p }).get("path") { Value::Path(b) if b.pts.len() > 1 => Some(b), _ => None }
}
/// Geser mulus yang memindahkan `to` ke `from` (peta balik) dan menahan `still`.
fn scattered(b: &Buf, pairs: &[([f32; 2], [f32; 2])], still: &[[f32; 2]]) -> Field {
    let mut f = Field::new(b, 8.);
    let (w, st) = (f.w, f.st);
    f.d.par_iter_mut().enumerate().for_each(|(i, d)| {
        let (x, y) = ((i % w) as f32 * st, (i / w) as f32 * st);
        let (mut a, mut n) = ([0f32; 2], 0f32);
        let mut put = |p: [f32; 2], v: [f32; 2]| { let d2 = (p[0] - x).powi(2) + (p[1] - y).powi(2) + 4.; let k = 1. / (d2 * d2.sqrt()); a[0] += v[0] * k; a[1] += v[1] * k; n += k };
        for (to, from) in pairs { put(*to, [from[0] - to[0], from[1] - to[1]]) }
        for q in still { put(*q, [0.; 2]) }
        if n > 0. { *d = [a[0] / n, a[1] / n] }
    });
    f
}
pub(crate) fn inside(v: &[[f32; 2]], x: f32, y: f32) -> bool {
    let mut c = false;
    for i in 0..v.len() { let (a, b) = (v[i], v[(i + 1) % v.len()]); if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] { c = !c } }
    c
}
fn reshape(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let Some(src) = mask_of(p, cx, "src") else { return b };
    let k = p.f("percent") / 100.;
    let px = |v: &BPath| -> Vec<[f32; 2]> { v.pts.iter().map(|q| b.to_px(q.p)).collect() };
    let pairs: Vec<([f32; 2], [f32; 2])> = if p.group.kind == "fx.reshape" {
        let Some(dst) = mask_of(p, cx, "dst") else { return b };
        let f = bm_core::assist::morph(&src, &dst, 90);
        px(&f(0.)).into_iter().zip(px(&f(1.))).map(|(a, z)| ([lerp(a[0], z[0], k), lerp(a[1], z[1], k)], a)).collect()
    } else {
        let f = bm_core::assist::morph(&src, &src, 90);
        let v = px(&f(0.));
        let c = v.iter().fold([0f32; 2], |a, q| [a[0] + q[0] / v.len() as f32, a[1] + q[1] / v.len() as f32]);
        let (o, r, z) = (p.v2("offset").map(|v| v as f32 * s * k), p.f("rotation").to_radians() * k, lerp(1., p.f("scale") / 100., k));
        v.into_iter().map(|q| { let (x, y) = rot2((q[0] - c[0]) * z, (q[1] - c[1]) * z, r); ([c[0] + x + o[0], c[1] + y + o[1]], q) }).collect()
    };
    let edge: Option<Vec<[f32; 2]>> = mask_of(p, cx, "bound").map(|m| { let m = BPath { closed: true, ..m }; px(&bm_core::assist::morph(&m, &m, 90)(0.)) });
    let still = edge.clone().unwrap_or_else(|| { let (w, h) = (b.w as f32, b.h as f32); (0..40).flat_map(|i| { let t = i as f32 / 39.; [[t * w, 0.], [t * w, h], [0., t * h], [w, t * h]] }).collect() });
    let f = scattered(&b, &pairs, &still);
    pull(&b, &b, false, |x, y| if edge.as_ref().is_some_and(|e| !inside(e, x, y)) { [x, y] } else { let d = f.at(x, y); [x + d[0], y + d[1]] })
}

// ---------- VR 360 ----------
fn dir(u: f32, v: f32) -> Vec3 { let (sl, cl) = ((u - 0.5) * TAU).sin_cos(); let (sp, cp) = ((v - 0.5) * PI).sin_cos(); Vec3::new(sl * cp, sp, cl * cp) }
fn uv(d: Vec3) -> [f32; 2] { [d.x.atan2(d.z) / TAU + 0.5, d.y.clamp(-1., 1.).asin() / PI + 0.5] }
/// Sampel yang menyambung di tepi kiri dan kanan.
fn wrap(b: &Buf, u: f32, v: f32) -> Px {
    let (x, y) = (u.rem_euclid(1.) * b.w as f32 - 0.5, (v.clamp(0., 1.) * b.h as f32 - 0.5).clamp(0., b.h as f32 - 1.));
    let (fx, fy) = (x.floor(), y.floor());
    let g = |i: f32, j: f32| b.px[(j as usize).min(b.h - 1) * b.w + (i as i64).rem_euclid(b.w as i64) as usize];
    mix(mix(g(fx, fy), g(fx + 1., fy), x - fx), mix(g(fx, fy + 1.), g(fx + 1., fy + 1.), x - fx), y - fy)
}
fn turn(p: &Params) -> Mat3 { let a = ["tilt", "pan", "roll"].map(|k| p.f(k).to_radians()); Mat3::from_euler(EulerRot::YXZ, a[1], -a[0], a[2]) }
/// Blur yang lebarnya sama di permukaan bola: ke arah kutub, kernel mendatar makin lebar.
fn sphere_blur(b: &Buf, sig: f32) -> Buf {
    if sig < 0.2 { return b.clone() }
    let v = gauss(b, 0., sig, true);
    let (w, h) = (b.w, b.h as f32);
    let mut o = b.like();
    o.px.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
        let c = ((y as f32 + 0.5) / h - 0.5) * PI;
        let r = ((sig / c.cos().max(1e-3)) * 1.0).min(w as f32 / 2.);
        // Tiga lintasan kotak dengan jumlah berjalan, menyambung di tepi.
        let n = ((r * r * 4. + 1.).sqrt() / 2.).round().max(1.) as usize;
        let mut a = v.px[y * w..(y + 1) * w].to_vec();
        let n = n.min(w / 2);
        for _ in 0..3 {
            let mut s = [0f64; 4];
            for k in 0..=2 * n { let q = a[(k + w * 2 - n) % w]; for c in 0..4 { s[c] += q[c] as f64 } }
            let d = 1. / (2 * n + 1) as f64;
            let t = a.clone();
            for (x, q) in a.iter_mut().enumerate() { *q = s.map(|v| (v * d) as f32); let (i, e) = (t[(x + n + 1) % w], t[(x + w * 2 - n) % w]); for c in 0..4 { s[c] += (i[c] - e[c]) as f64 } }
        }
        row.copy_from_slice(&a);
    });
    o
}
/// Jalankan `f` pada tiap mata: mono, atas-bawah, atau kiri-kanan.
fn eyes(b: Buf, layout: usize, f: impl Fn(Buf) -> Buf) -> Buf {
    if layout == 0 { return f(b) }
    let (w, h) = if layout == 1 { (b.w, b.h / 2) } else { (b.w / 2, b.h) };
    let mut o = b.clone();
    for k in 0..2 {
        let (x, y) = if layout == 1 { (0, k * h) } else { (k * w, 0) };
        let e = f(b.window(b.ox + x as i32, b.oy + y as i32, w, h));
        for j in 0..h.min(e.h) { o.px[(y + j) * b.w + x..(y + j) * b.w + x + w].copy_from_slice(&e.px[j * e.w..j * e.w + w]) }
    }
    o
}
/// Arah untuk titik (0..1) pada sebuah susunan; `None` di luar gambarnya.
fn proj_dir(k: usize, u: f32, v: f32) -> Option<Vec3> {
    let face = |f: usize, a: f32, b: f32| { let (a, b) = (a * 2. - 1., b * 2. - 1.); match f { 0 => Vec3::new(a, b, 1.), 1 => Vec3::new(1., b, -a), 2 => Vec3::new(-a, b, -1.), 3 => Vec3::new(-1., b, a), 4 => Vec3::new(a, -1., b), _ => Vec3::new(a, 1., -b) }.normalize() };
    match k {
        0 => Some(dir(u, v)),
        1 => { let (x, y) = (u * 4., v * 3.); let (i, j) = (x as usize, y as usize); let f = match (i, j) { (0, 1) => 3, (1, 1) => 0, (2, 1) => 1, (3, 1) => 2, (1, 0) => 4, (1, 2) => 5, _ => return None }; Some(face(f, x.fract(), y.fract())) }
        2 => { let x = u * 6.; Some(face([3, 0, 1, 2, 4, 5][(x as usize).min(5)], x.fract(), v)) }
        3 => { let (x, y) = (u * 2. - 1., v * 2. - 1.); let r = x.hypot(y); (r < 1.).then(|| { let a = r * PI / 2.; let (s, c) = a.sin_cos(); let q = if r > 1e-6 { s / r } else { 0. }; Vec3::new(x * q, y * q, c) }) }
        _ => { let (x, y) = (u * 2. - 1., v * 2. - 1.); let r2 = x * x + y * y; (r2 < 1.).then(|| { let z = (1. - r2).sqrt(); Vec3::new(2. * z * x, 2. * z * y, 2. * z * z - 1.) }) }
    }
}
fn proj_uv(k: usize, d: Vec3) -> Option<[f32; 2]> {
    let face = || { let a = d.abs(); if a.z >= a.x && a.z >= a.y { if d.z > 0. { (0, d.x / a.z, d.y / a.z) } else { (2, -d.x / a.z, d.y / a.z) } } else if a.x >= a.y { if d.x > 0. { (1, -d.z / a.x, d.y / a.x) } else { (3, d.z / a.x, d.y / a.x) } } else if d.y < 0. { (4, d.x / a.y, d.z / a.y) } else { (5, d.x / a.y, -d.z / a.y) } };
    let c = |v: f32| (v * 0.5 + 0.5).clamp(0.002, 0.998);
    Some(match k {
        0 => uv(d),
        1 => { let (f, a, b) = face(); let (i, j) = [(1., 1.), (2., 1.), (3., 1.), (0., 1.), (1., 0.), (1., 2.)][f]; [(i + c(a)) / 4., (j + c(b)) / 3.] }
        2 => { let (f, a, b) = face(); [([1., 2., 3., 0., 4., 5.][f] + c(a)) / 6., c(b)] }
        3 => { let a = d.z.clamp(-1., 1.).acos(); if a > PI / 2. { return None } let r = a / (PI / 2.); let l = d.x.hypot(d.y).max(1e-6); [d.x / l * r * 0.5 + 0.5, d.y / l * r * 0.5 + 0.5] }
        _ => { let m = (d.x * d.x + d.y * d.y + (d.z + 1.).powi(2)).sqrt().max(1e-6); [d.x / m * 0.5 + 0.5, d.y / m * 0.5 + 0.5] }
    })
}
fn vr(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let (wf, hf) = (b.w as f32, b.h as f32);
    if b.w < 4 || b.h < 4 { return b }
    let lay = p.i("frame");
    match p.group.kind.as_str() {
        "fx.vr_rotate" => { let m = if p.b("invert") { turn(p).transpose() } else { turn(p) }; let m = m.transpose(); eyes(b, lay, |b| b.gen(|x, y| { let q = uv(m * dir(x / b.w as f32, y / b.h as f32)); wrap(&b, q[0], q[1]) })) }
        "fx.vr_blur" => eyes(b, lay, |b| sphere_blur(&b, p.f("amount") * s / 2.)),
        "fx.vr_sharpen" => eyes(b, lay, |b| { let (k, g) = (p.f("amount") / 50., sphere_blur(&b, (1.5 * s).max(0.6))); let w = b.w; let mut b = b; b.map(|x, y, q| { let m = g.px[y * w + x]; [0, 1, 2, 3].map(|c| if c < 3 { (q[c] + (q[c] - m[c]) * k).max(0.) } else { q[3] }) }); b }),
        "fx.vr_denoise" => eyes(b, lay, |b| {
            // Rata-rata berbobot kemiripan warna; jarak mendatar mengikuti lintang.
            let (r, th, w) = (p.i("amount").min(6) as i32, p.f("thresh") / 100. * 0.5 + 0.005, b.w as i32);
            let src = b.clone();
            let mut b = b;
            b.map(|x, y, q| {
                let c = ((y as f32 + 0.5) / src.h as f32 - 0.5) * PI;
                let st = (1. / c.cos().max(0.02)).min(src.w as f32 / 16.).round().max(1.) as i32;
                let (mut a, mut n) = ([0f32; 4], 0f32);
                for j in -r..=r { for i in -r..=r {
                    let z = src.px[(y as i32 + j).clamp(0, src.h as i32 - 1) as usize * src.w + (x as i32 + i * st).rem_euclid(w) as usize];
                    let d = (z[0] - q[0]).abs() + (z[1] - q[1]).abs() + (z[2] - q[2]).abs();
                    let k = (-(d / th / 1.5).powi(2)).exp() * (-((i * i + j * j) as f32) / (r * r + 1) as f32).exp();
                    for c in 0..4 { a[c] += z[c] * k }
                    n += k;
                } }
                a.map(|v| v / n)
            });
            b
        }),
        "fx.vr_glow" => eyes(b, lay, |b| {
            let (th, br, col) = (p.f("thresh") / 100., p.f("bright"), p.c("color"));
            let (sat, tint) = (p.f("sat") / 100., p.b("tint"));
            let mut g = b.clone();
            g.map(|_, _, q| { let l = luma(q); let k = smooth(th, th + 0.15, l); let c = if tint { [0, 1, 2].map(|i| l * col[i]) } else { [0, 1, 2].map(|i| lerp(l, q[i], sat)) }; [c[0].max(0.) * k, c[1].max(0.) * k, c[2].max(0.) * k, q[3] * k] });
            let g = sphere_blur(&g, p.f("radius") * s / 2.);
            let w = b.w;
            let mut b = b;
            b.map(|x, y, q| { let m = mul(g.px[y * w + x], br); [q[0] + m[0], q[1] + m[1], q[2] + m[2], (q[3] + m[3]).min(1.)] });
            b
        }),
        "fx.vr_chroma" => {
            let o = { let q = p.v2("center"); dir((q[0] / cx.size[0]) as f32, (q[1] / cx.size[1]) as f32) };
            let (k, fall, inv) = (["r", "g", "b"].map(|k| p.f(k) / 100. * 0.2), (p.f("falloff") / 100.).max(0.01), p.b("invert"));
            eyes(b, lay, |b| b.gen(|x, y| {
                let d = dir(x / b.w as f32, y / b.h as f32);
                let a = d.dot(o).clamp(-1., 1.).acos();
                let m = { let m = smooth(0., fall * PI, a); if inv { 1. - m } else { m } };
                let t = (o - d * d.dot(o)).normalize_or(Vec3::X);
                let g = |k: f32| { let (s, c) = (k * m).sin_cos(); let q = uv(d * c + t * s); wrap(&b, q[0], q[1]) };
                let (r, e, l) = (g(k[0]), g(k[1]), g(k[2]));
                [r[0], e[1], l[2], r[3].max(e[3]).max(l[3])]
            }))
        }
        "fx.vr_grad" => {
            let n = (p.i("count") + 2).min(5);
            let v: Vec<(Vec3, Px)> = (1..=n).map(|i| { let q = p.v2(&format!("p{i}")); (dir((q[0] / cx.size[0]) as f32, (q[1] / cx.size[1]) as f32), p.c(&format!("c{i}"))) }).collect();
            let (pw, op, bl) = (lerp(1.2, 8., 1. - p.f("blend") / 100.), p.f("opacity") / 100., p.i("mode"));
            eyes(b, lay, |mut b| { let (w, h) = (b.w as f32, b.h as f32); b.map(|x, y, q| {
                let d = dir((x as f32 + 0.5) / w, (y as f32 + 0.5) / h);
                let (mut c, mut n) = ([0f32; 3], 0f32);
                for (o, k) in &v { let a = 1. / (d.dot(*o).clamp(-1., 1.).acos().max(0.01)).powf(pw); for i in 0..3 { c[i] += k[i] * a } n += a }
                let c = c.map(|v| v / n);
                blend(q, c, bl, op)
            }); b })
        }
        "fx.vr_noise" => {
            let (sc, n, ev, con, br, op, bl, ty, inv) = (400. / p.f("scale").max(2.), p.i("complex").clamp(1, 10), p.f("evolution") / 360., p.f("contrast") / 100., p.f("bright") / 100., p.f("opacity") / 100., p.i("mode"), p.i("type"), p.b("invert"));
            let (m, seed) = (turn(p).transpose(), p.n("seed") as u32);
            eyes(b, lay, |mut b| { let (w, h) = (b.w as f32, b.h as f32); b.map(|x, y, q| {
                let d = m * dir((x as f32 + 0.5) / w, (y as f32 + 0.5) / h) * sc;
                let (mut v, mut a, mut f, mut t) = (0., 1., 1., 0.);
                for i in 0..n { let k = noise3(d.x * f + ev, d.y * f - ev * 0.7, d.z * f + ev * 1.3, seed + i as u32); v += a * if ty == 0 { k } else { k.abs() * 2. - 0.6 }; t += a; a *= 0.6; f *= 2. }
                let v = ((v / t * 1.6 * con + br) * 0.5 + 0.5).clamp(0., 1.);
                let v = if inv { 1. - v } else { v };
                blend(q, [v; 3], bl, op)
            }); b })
        }
        "fx.vr_glitch" => {
            let (k, rate, seed) = (p.f("amount") / 100., p.f("rate").max(0.1), p.n("seed") as u64);
            let fr = (cx.layer.local(cx.t) as f32 * rate).floor() as i64 as u64;
            let (bw, bh, col, scan) = (p.f("bw") / 100. * 0.5 + 0.01, p.f("bh") / 100. * 0.3 + 0.004, p.f("color") / 100., p.f("scan") / 100.);
            eyes(b, lay, |b| b.gen(|x, y| {
                let (u, v) = (x / b.w as f32, y / b.h as f32);
                let d = dir(u, v);
                // Petak diletakkan di permukaan bola supaya ukurannya wajar sampai ke kutub.
                let (bu, bv) = ((u / bw * ((v - 0.5) * PI).cos().max(0.05)).floor(), (v / bh).floor());
                let r = |n: u64| rnd(hash(seed ^ fr.wrapping_mul(0x9e37) ^ (bv as i64 as u64) << 20 ^ bu as i64 as u64), n) as f32;
                let hit = r(0) < k * 0.5;
                let (a, sh) = if hit { ((r(1) - 0.5) * k * 0.9, (r(2) - 0.5) * k * 0.06) } else { (0., 0.) };
                let g = |e: f32| { let q = uv(Mat3::from_rotation_y(a + e) * d); wrap(&b, q[0], q[1] + sh) };
                let c = if hit { col * 0.06 } else { col * 0.008 * k };
                let (r_, e, l) = (g(-c), g(0.), g(c));
                let z = 1. - scan * 0.5 * ((v * b.h as f32 / s.max(0.2) * PI / 2.).sin() * 0.5 + 0.5);
                [r_[0] * z, e[1] * z, l[2] * z, e[3]]
            }))
        }
        "fx.vr_convert" => {
            let (i, o) = (p.i("input"), p.i("output"));
            let m = turn(p).transpose();
            let (sw, sh) = (cx.size[0] as f32 * s, cx.size[1] as f32 * s);
            let (ox, oy) = (b.ox as f32, b.oy as f32);
            b.gen(|x, y| {
                let (u, v) = ((x + ox) / sw, (y + oy) / sh);
                if !(0. ..1.).contains(&u) || !(0. ..1.).contains(&v) { return [0.; 4] }
                let Some(q) = proj_dir(o, u, v).and_then(|d| proj_uv(i, m * d)) else { return [0.; 4] };
                if i == 0 { wrap(&b, q[0], q[1]) } else { b.sample(q[0] * sw - ox, q[1] * sh - oy) }
            })
        }
        "fx.vr_toflat" => {
            let (m, f) = (turn(p), (p.f("fov").clamp(5., 170.).to_radians() / 2.).tan());
            b.gen(|x, y| { let d = m * Vec3::new((x / wf * 2. - 1.) * f, (y / hf * 2. - 1.) * f * hf / wf, 1.).normalize(); let q = uv(d); wrap(&b, q[0], q[1]) })
        }
        _ => {
            // VR Plane to Sphere: gambar datar ditempel di bola.
            let m = turn(p).transpose();
            let asp = cx.size[1] as f32 / cx.size[0] as f32;
            let f = (p.f("scale") / 100. * 0.5).max(1e-3);
            let fe = p.f("feather") / 100.;
            b.gen(|x, y| {
                let d = m * dir(x / wf, y / hf);
                if d.z < 1e-3 { return [0.; 4] }
                let (u, v) = (d.x / d.z / f, d.y / d.z / f / asp);
                if u.abs() >= 1. || v.abs() >= 1. { return [0.; 4] }
                let e = if fe > 0. { smooth(0., fe, 1. - u.abs()) * smooth(0., fe, 1. - v.abs()) } else { 1. };
                mul(b.sample((u * 0.5 + 0.5) * wf, (v * 0.5 + 0.5) * hf), e)
            })
        }
    }
}
/// Campur warna `c` ke piksel: Normal, Add, Multiply, Screen, Overlay, Soft Light.
fn blend(q: Px, c: [f32; 3], mode: usize, op: f32) -> Px {
    if mode == 0 { return mix(q, opaque(c), op) }
    let u = unmul(q);
    let r = [0, 1, 2].map(|i| { let (a, b) = (u[i], c[i]); let v = match mode { 1 => a + b, 2 => a * b, 3 => 1. - (1. - a) * (1. - b), 4 => if a < 0.5 { 2. * a * b } else { 1. - 2. * (1. - a) * (1. - b) }, _ => a * (1. - (1. - a) * (1. - 2. * b)) }; lerp(a, v, op) * q[3] });
    [r[0], r[1], r[2], q[3]]
}

// ---------- Gambar 3D sederhana ----------
/// Segitiga bertekstur dengan perspektif yang benar: titik = (x, y, 1/z), uv = piksel tekstur.
fn tri(o: &mut Buf, t: &Buf, p: [[f32; 3]; 3], uvs: [[f32; 2]; 3], shade: f32) {
    let d = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
    if d.abs() < 1e-4 || p.iter().flatten().any(|v| !v.is_finite()) { return }
    let m = |k: usize, max: bool| p.iter().map(|q| q[k]).fold(if max { f32::MIN } else { f32::MAX }, |a, b| if max { a.max(b) } else { a.min(b) });
    let (x0, x1, y0, y1) = (m(0, false).floor().max(0.) as usize, (m(0, true).ceil().max(0.) as usize).min(o.w), m(1, false).floor().max(0.) as usize, (m(1, true).ceil().max(0.) as usize).min(o.h));
    for y in y0..y1 { for x in x0..x1 {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let b = ((px - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (py - p[0][1])) / d;
        let c = ((p[1][0] - p[0][0]) * (py - p[0][1]) - (px - p[0][0]) * (p[1][1] - p[0][1])) / d;
        let a = 1. - b - c;
        if a < -1e-4 || b < -1e-4 || c < -1e-4 { continue }
        let (wa, wb, wc) = (a * p[0][2], b * p[1][2], c * p[2][2]);
        let w = wa + wb + wc;
        let q = t.sample_clamp((uvs[0][0] * wa + uvs[1][0] * wb + uvs[2][0] * wc) / w, (uvs[0][1] * wa + uvs[1][1] * wb + uvs[2][1] * wc) / w);
        let i = y * o.w + x;
        o.px[i] = over([q[0] * shade, q[1] * shade, q[2] * shade, q[3]], o.px[i]);
    } }
}
/// Garis tirus yang halus tepinya.
fn hairline(o: &mut Buf, a: Vec2, b: Vec2, ra: f32, rb: f32, c: Px) {
    let r = ra.max(rb) + 1.;
    let (x0, x1) = ((a.x.min(b.x) - r).floor().max(0.) as usize, ((a.x.max(b.x) + r).ceil().max(0.) as usize).min(o.w));
    let (y0, y1) = ((a.y.min(b.y) - r).floor().max(0.) as usize, ((a.y.max(b.y) + r).ceil().max(0.) as usize).min(o.h));
    let d = b - a;
    let l = d.length_squared().max(1e-6);
    for y in y0..y1 { for x in x0..x1 {
        let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
        let t = ((q - a).dot(d) / l).clamp(0., 1.);
        let e = (q - a - d * t).length();
        let rr = lerp(ra, rb, t);
        let v = (rr + 0.5 - e).clamp(0., 1.) * (rr * 2.).min(1.);
        if v > 0. { let i = y * o.w + x; o.px[i] = over(mul(c, v), o.px[i]) }
    } }
}
/// Gelembung: cincin terang, badan tembus pandang, dan pantulan.
fn bubble(o: &mut Buf, c: Vec2, r: f32, col: [f32; 3], op: f32, look: usize) {
    let (x0, x1) = ((c.x - r - 1.).max(0.) as usize, ((c.x + r + 2.).max(0.) as usize).min(o.w));
    let (y0, y1) = ((c.y - r - 1.).max(0.) as usize, ((c.y + r + 2.).max(0.) as usize).min(o.h));
    for y in y0..y1 { for x in x0..x1 {
        let (dx, dy) = ((x as f32 + 0.5 - c.x) / r, (y as f32 + 0.5 - c.y) / r);
        let d = dx.hypot(dy);
        let e = ((1. - d) * r + 0.5).clamp(0., 1.);
        if e <= 0. { continue }
        let spec = (-((dx + 0.38).powi(2) + (dy + 0.42).powi(2)) * 28.).exp() + 0.5 * (-((dx - 0.4).powi(2) + (dy - 0.45).powi(2)) * 40.).exp();
        let (body, rgb) = match look {
            1 => (lerp(0.25, 0.75, d.powi(2)), col.map(|c| c * lerp(1.1, 0.45, (dy * 0.5 + 0.5).clamp(0., 1.)))),
            2 => (0.95, { let n = (1. - d * d).max(0.).sqrt(); let l = (n * 0.7 - dx * 0.4 - dy * 0.5).clamp(0.12, 1.); col.map(|c| c * l) }),
            3 => (d.powi(4) * 0.9 + 0.05, { let h = hue(d * 1.3 + dy * 0.2); [0, 1, 2].map(|i| lerp(col[i], h[i], 0.6)) }),
            _ => (d.powi(5) * 0.85 + 0.06, col),
        };
        let a = (body + spec).min(1.) * e * op;
        let k = [0, 1, 2].map(|i| (rgb[i] * body + spec) / (body + spec).max(1e-4) * a);
        let i = y * o.w + x;
        o.px[i] = over([k[0], k[1], k[2], a], o.px[i]);
    } }
}
/// Cahaya dari bidang tinggi: (terang, kilau).
fn lit(h: &impl Fn(f32, f32) -> f32, x: f32, y: f32, e: f32, z: f32, l: Vec3) -> (f32, f32, [f32; 2]) {
    let g = [(h(x + e, y) - h(x - e, y)) / (2. * e), (h(x, y + e) - h(x, y - e)) / (2. * e)];
    let n = Vec3::new(-g[0] * z, -g[1] * z, 1.).normalize();
    let half = (l + Vec3::Z).normalize();
    (n.dot(l).max(0.), n.dot(half).max(0.).powf(40.), g)
}
fn light(p: &Params) -> Vec3 { let (a, h) = (p.f("light_dir").to_radians(), (p.f("light_h") / 100.).clamp(0.02, 1.)); Vec3::new(a.sin(), -a.cos(), h * 1.5).normalize() }

pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let k = p.group.kind.as_str();
    if k.starts_with("fx.ch_") { return channels(b, p, cx) }
    if k.starts_with("fx.vr_") { return vr(b, p, cx) }
    let mut b = b;
    let (s, lt) = (b.scale, cx.layer.local(cx.t));
    let (sw, sh) = (cx.size[0] as f32 * s, cx.size[1] as f32 * s);
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    let (w, h) = (b.w, b.h);
    match k {
        "fx.liquify" => liquify(b, p, cx),
        "fx.reshape" | "fx.smear" => reshape(b, p, cx),
        "fx.shakedeblur" => {
            // Bagian yang buram karena guncangan diganti dengan frame tetangga yang lebih tajam, dipindah mengikuti gerak.
            let fd = 1. / cx.comp.fps;
            let sharp = |b: &Buf| { let mut g = b.like(); g.map(|x, y, _| { let (x, y) = (x as i32, y as i32); let d = |a: Px, b: Px| (luma(a) - luma(b)).powi(2); let v = d(b.clamped(x + 1, y), b.clamped(x - 1, y)) + d(b.clamped(x, y + 1), b.clamped(x, y - 1)); [0., 0., 0., v] }); gauss(&g, 12. * s, 12. * s, true) };
            let a = Arc::new(b.clone());
            let (sa, k, gain) = (sharp(&b), p.f("amount") / 100., p.f("sens") / 50.);
            let mut acc: Vec<(Px, f32)> = b.px.iter().map(|q| (*q, 1.)).collect();
            for d in [-1f32, 1., -2., 2.] {
                if d.abs() > p.f("reach") + 0.01 { continue }
                let Some(n) = at_time(cx, cx.t + d as f64 * fd, s).filter(|n| (n.w, n.h) == (w, h)) else { continue };
                let sn = sharp(&n);
                let n = Arc::new(n);
                let f = cx.r.cache.flow(&a, &n);
                acc.par_iter_mut().enumerate().for_each(|(i, q)| {
                    let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                    let v = f.0.sample(x * f.0.w as f32 / w as f32, y * f.0.h as f32 / h as f32);
                    let (u, z) = (x + v[0] * w as f32 / f.0.w as f32, y + v[1] * h as f32 / f.0.h as f32);
                    let c = n.sample_clamp(u, z);
                    let r = sn.sample_clamp(u, z)[3] / (sa.px[i][3] + 1e-7);
                    let same = (-((luma(c) - luma(a.px[i])) * 3.).powi(2)).exp();
                    let m = ((r - 1.3) * gain).clamp(0., 12.) * same * k;
                    for j in 0..4 { q.0[j] += c[j] * m }
                    q.1 += m;
                });
            }
            b.px.par_iter_mut().zip(&acc).for_each(|(o, a)| *o = a.0.map(|v| v / a.1));
            b
        }
        "fx.vectorblur" => {
            // Blur mengikuti arah gradien atau garis tinggi dari peta vektor.
            let m = other(cx, p, "layer", s);
            let soft = p.f("soft") * s;
            let mut g = b.clone();
            let src = b.clone();
            let prop = p.i("prop");
            g.map(|x, y, q| { let q = m.as_ref().map_or(q, |m| at_px(m, &src, x as f32 + 0.5, y as f32 + 0.5)); [match prop { 0..=2 => q[prop], 3 => q[3], 4 => luma(q), _ => (q[0].max(q[1]).max(q[2]) + q[0].min(q[1]).min(q[2])) / 2. }, 0., 0., 0.] });
            let g = gauss(&g, soft / 2. + 0.5, soft / 2. + 0.5, true);
            let (len, ty, off, ridge) = (p.f("amount") * s, p.i("type"), p.f("angle").to_radians(), p.f("ridge"));
            let n = (len.ceil() as i32).clamp(1, 48);
            src.gen(|x, y| {
                let (mut a, mut k) = ([0f32; 4], 0f32);
                for sg in [-1., 1.] {
                    let (mut px, mut py) = (x, y);
                    for i in 0..=n {
                        if i == 0 && sg > 0. { continue }
                        let c = src.sample_clamp(px, py);
                        for j in 0..4 { a[j] += c[j] }
                        k += 1.;
                        let (xi, yi) = (px as i32, py as i32);
                        let (gx, gy) = (g.clamped(xi + 1, yi)[0] - g.clamped(xi - 1, yi)[0], g.clamped(xi, yi + 1)[0] - g.clamped(xi, yi - 1)[0]);
                        let l = gx.hypot(gy);
                        let (mut vx, mut vy) = if ty == 0 || ty == 3 { let (s, c) = ((g.clamped(xi, yi)[0] * ridge.max(1.) * TAU) + off).sin_cos(); (c, s) } else if l < 1e-5 { break } else if ty == 1 { (-gy / l, gx / l) } else { (gx / l, gy / l) };
                        if ty == 1 || ty == 2 { (vx, vy) = rot2(vx, vy, off) }
                        let st = len / n as f32 * sg;
                        px += vx * st;
                        py += vy * st;
                    }
                }
                a.map(|v| v / k)
            })
        }
        "fx.psmap" => {
            let Value::Text(f) = p.get("file") else { return b };
            let t = amp(&f);
            let (ph, al) = (p.f("phase") / 360., p.b("alpha"));
            if t.is_none() && ph == 0. { return b }
            let get = |c: usize, v: f32| { let x = (v.clamp(0., 1.) + ph).rem_euclid(1.0001) * 255.; let (i, u) = (x as usize, x.fract()); t.as_ref().map_or(x / 255., |t| lerp(t[c][i.min(255)], t[c][(i + 1).min(255)], u)) };
            b.map(|_, _, q| { if q[3] <= 0. { return q } let u = unmul(q); let a = if al { get(3, q[3]) } else { q[3] }; [get(0, u[0]) * a, get(1, u[1]) * a, get(2, u[2]) * a, a] });
            b
        }
        "fx.bender" => {
            let (t, q) = (b.to_px(p.v2("top")), b.to_px(p.v2("base")));
            let (d, k, st) = ([t[0] - q[0], t[1] - q[1]], p.f("amount") / 100., p.i("style"));
            let l2 = (d[0] * d[0] + d[1] * d[1]).max(1.);
            let amt = k * if p.b("adjust") { l2.sqrt() } else { 200. * s };
            let n = [-d[1] / l2.sqrt(), d[0] / l2.sqrt()];
            pull(&b, &b.pad(pad_for(amt.abs())), false, {
                let m = pad_for(amt.abs()) as f32;
                move |x, y| {
                    let (x, y) = (x - m, y - m);
                    let u = ((x - q[0]) * d[0] + (y - q[1]) * d[1]) / l2;
                    let c = u.clamp(0., 1.);
                    let f = match st { 0 => c * c * if u > 1. { 2. * u - 1. } else { 1. }, 1 => (c * PI).sin() * 0.5 - (c * TAU).sin() * 0.25, 2 => if u > 0. { u } else { 0. }, _ => smooth(0., 0.35, c) - smooth(0.65, 1., c) };
                    [x - n[0] * f * amt, y - n[1] * f * amt]
                }
            })
        }
        "fx.ripplepulse" => {
            // Tingkat Pulse di masa lalu merambat keluar sebagai lingkaran.
            let c = b.to_px(p.v2("center"));
            let (span, amp) = (p.n("span").max(0.01), p.f("amp") * s);
            let far = sw.hypot(sh);
            let v: Vec<f32> = (0..=256).map(|i| (Params { t: cx.t - span * i as f64 / 256., ..*p }).f("pulse") / 100.).collect();
            let g = |r: f32| { let x = (r / far * 256.).clamp(0., 255.99); lerp(v[x as usize], v[x as usize + 1], x.fract()) };
            let bump = p.b("bump");
            pull(&b, &b, false, |x, y| { let (dx, dy) = (x - c[0], y - c[1]); let r = dx.hypot(dy).max(1e-3); let e = far / 200.; let m = (g(r + e) - g((r - e).max(0.))) * amp; [x + dx / r * m, y + dy / r * m] }).shaded(bump, |x, y| { let r = (x - c[0]).hypot(y - c[1]); let e = far / 200.; (g(r + e) - g((r - e).max(0.))) * (x - c[0] + y - c[1]) / r.max(1.) })
        }
        "fx.pushsmear" => {
            let (a, z) = (b.to_px(p.v2("from")), b.to_px(p.v2("to")));
            let (k, r) = (p.f("reach") / 100., (p.f("radius") * s).max(1.));
            let d = [z[0] - a[0], z[1] - a[1]];
            let l2 = (d[0] * d[0] + d[1] * d[1]).max(1e-3);
            // Titik asal From terbawa ke To; pengaruhnya pudar menjauhi garisnya.
            pull(&b, &b, false, |x, y| {
                let t = (((x - a[0]) * d[0] + (y - a[1]) * d[1]) / l2).clamp(0., 1.);
                let e = (x - a[0] - d[0] * t).hypot(y - a[1] - d[1] * t) / r;
                let m = (1. - e * e).max(0.).powi(2) * k * t.min(1.);
                [x - d[0] * m, y - d[1] * m]
            })
        }
        "fx.upscale" => {
            let z = (p.f("scale") / 100.).clamp(1., 20.);
            let c = [sw / 2. - ox, sh / 2. - oy];
            let (dn, det) = (p.f("noise") / 100., p.f("detail") / 100.);
            let src = if dn > 0. { let g = gauss(&b, 0.8, 0.8, true); let mut o = b.clone(); o.map(|x, y, q| { let m = g.px[y * w + x]; let e = (luma(q) - luma(m)).abs(); mix(m, q, smooth(0., dn * 0.08, e)) }); o } else { b.clone() };
            let (x0, y0) = (((-ox - c[0] - ox) * z + c[0] + ox).min(0.).floor(), 0.);
            let _ = (x0, y0);
            let mut o = Buf::at((w as f32 * z).ceil() as usize, (h as f32 * z).ceil() as usize, ((c[0] + ox) - (c[0]) * z).floor() as i32, ((c[1] + oy) - c[1] * z).floor() as i32, s);
            let (dx, dy) = (o.ox as f32 - (c[0] + ox - c[0] * z), o.oy as f32 - (c[1] + oy - c[1] * z));
            o.map(|x, y, _| lanczos(&src, (x as f32 + 0.5 + dx) / z, (y as f32 + 0.5 + dy) / z));
            if det > 0. {
                let g = gauss(&o, 0.45 * z, 0.45 * z, true);
                let ow = o.w;
                o.map(|x, y, q| { let m = g.px[y * ow + x]; [0, 1, 2, 3].map(|c| if c < 3 { (q[c] + (q[c] - m[c]) * det * 1.6).clamp(0., q[3].max(1.)) } else { q[3] }) });
            }
            o
        }
        "fx.rollshutter" => {
            let Some(i) = source_index(cx) else { return b };
            let (Some(a), Some(c)) = (motion(cx, i - 1), motion(cx, i)) else { return b };
            let (rate, dirn) = (p.f("rate") / 100., p.i("scan"));
            // Kecepatan rata-rata di sekitar frame ini, per piksel.
            pull(&b, &b, true, |x, y| {
                let (u, v) = ((x + ox) / sw, (y + oy) / sh);
                let t = match dirn { 0 => v, 1 => 1. - v, 2 => u, _ => 1. - u } - 0.5;
                let q = DVec2::new(u as f64, (v * sh / sw) as f64);
                let d = (bm_vision::planar::ap(&c, q) - bm_vision::planar::ap(&a.inverse(), q)) * 0.5;
                [x + d.x as f32 * sw * t * rate, y + d.y as f32 * sw * t * rate]
            })
        }
        "fx.warpstab" => {
            let Some(i) = source_index(cx) else { return b };
            let n = ((p.f("smooth") / 100. * 30.).round() as i64).clamp(1, 60);
            let meth = p.i("method");
            let still = p.i("result") == 1;
            let (mut sum, mut wt) = (DMat3::IDENTITY, 1f64);
            for sg in [1i64, -1] {
                let mut h = DMat3::IDENTITY;
                for k in 1..=n * 2 {
                    let Some(m) = motion(cx, if sg > 0 { i + k - 1 } else { i - k }) else { break };
                    h = (if sg > 0 { m } else { m.inverse() }) * h;
                    h *= 1. / h.z_axis.z;
                    let g = (-((k * k) as f64) / (n * n) as f64).exp();
                    sum += h * g;
                    wt += g;
                }
            }
            let mut m = sum * (1. / wt);
            if still {
                // No Motion: semua frame disamakan dengan frame tengah klip.
                let mid = cx.r.proj.footage(if let LayerKind::Item(k) = cx.layer.kind { k } else { 0 }).map_or(i, |f| (f.dur * f.fps / 2.) as i64);
                let mut h = DMat3::IDENTITY;
                for k in 0..(mid - i).abs().min(1500) { let Some(q) = motion(cx, if mid > i { i + k } else { i - k - 1 }) else { break }; h = (if mid > i { q } else { q.inverse() }) * h; h *= 1. / h.z_axis.z }
                m = h;
            }
            if meth == 0 { let c = DVec2::new(0.5, (sh / sw) as f64 * 0.5); let d = bm_vision::planar::ap(&m, c) - c; m = DMat3::from_translation(d) }
            // `m` = ke mana isi frame ini seharusnya pergi.
            let inv = m.inverse();
            let (ed, mid) = (p.i("frame"), [sw / 2., sh / 2.]);
            let mut z = (p.f("zoom") / 100.).max(0.1);
            if ed == 3 {
                // Perbesaran terkecil yang menutup seluruh bingkai pada frame-frame di sekitarnya.
                let need = |z: f32| [[0., 0.], [sw, 0.], [sw, sh], [0., sh]].iter().all(|c| { let q = bm_vision::planar::ap(&inv, DVec2::new((((c[0] - mid[0]) / z + mid[0]) / sw) as f64, (((c[1] - mid[1]) / z + mid[1]) / sw) as f64)); q.x >= -1e-4 && q.x <= 1.0001 && q.y >= -1e-4 && q.y <= (sh / sw) as f64 + 1e-4 });
                let top = (p.f("max") / 100.).max(1.);
                let mut a = 1f32;
                while a < top && !need(a) { a += 0.01 }
                z = a.min(top) * (z / 1.08).max(1.);
            }
            let roll = p.f("rolling") / 100.;
            let drift = if roll != 0. { motion(cx, i).map(|m| bm_vision::planar::ap(&m, DVec2::new(0.5, (sh / sw) as f64 * 0.5)) - DVec2::new(0.5, (sh / sw) as f64 * 0.5)) } else { None }.unwrap_or(DVec2::ZERO);
            if ed == 4 { return crate::fx16::synth(b, p, cx, i, &inv, z) }
            let o = pull(&b, &b, ed == 1, |x, y| { let (u, v) = (((x + ox) - mid[0]) / z + mid[0], ((y + oy) - mid[1]) / z + mid[1]); let q = bm_vision::planar::ap(&inv, DVec2::new((u / sw) as f64, (v / sw) as f64)); let d = drift * ((v / sh - 0.5) * roll) as f64; [(q.x + d.x) as f32 * sw - ox, (q.y + d.y) as f32 * sw - oy] });
            if ed == 2 {
                // Crop: bingkai tetap yang selalu terisi, sebesar Additional Scale.
                let m = (1. - 1. / z.max(1.)) / 2.;
                let mut o = o;
                o.map(|x, y, q| { let (u, v) = ((x as f32 + 0.5 + ox) / sw, (y as f32 + 0.5 + oy) / sh); if u < m || v < m || u > 1. - m || v > 1. - m { [0.; 4] } else { q } });
                return o;
            }
            o
        }
        "fx.blobby" => {
            let m = other(cx, p, "layer", s);
            let (prop, soft, cut) = (p.i("prop"), p.f("soft") * s, p.f("cut") / 100.);
            let src = b.clone();
            let mut g = b.clone();
            g.map(|x, y, q| { let q = m.as_ref().map_or(q, |m| at_px(m, &src, x as f32 + 0.5, y as f32 + 0.5)); [match prop { 0..=2 => q[prop], 3 => q[3], _ => luma(q) }, 0., 0., 0.] });
            let g = gauss(&g, soft.max(0.5), soft.max(0.5), true);
            let f = |x: f32, y: f32| g.sample_clamp(x, y)[0];
            let (l, amb, dif, spec, col) = (light(p), p.f("ambient") / 100., p.f("diffuse") / 100., p.f("specular") / 100., p.c("light"));
            let (z, e) = (soft * 2. + 4., (soft * 0.15).max(1.));
            src.gen(|x, y| {
                let v = f(x, y);
                let a = smooth(cut - 0.02, cut + 0.02, v);
                if a <= 0. { return [0.; 4] }
                let (d, sp, gr) = lit(&f, x, y, e, z, l);
                let q = src.sample_clamp(x - gr[0] * z * 2., y - gr[1] * z * 2.);
                let k = amb + d * dif;
                mul([q[0] * k * col[0] + sp * spec * q[3], q[1] * k * col[1] + sp * spec * q[3], q[2] * k * col[2] + sp * spec * q[3], q[3]], a)
            })
        }
        "fx.glue" => {
            let (n, span) = (48, p.n("span").max(0.01));
            let v: Vec<([f32; 2], f32)> = (0..=n).filter_map(|i| { let t = cx.t - span * i as f64 / n as f64; (cx.layer.local(t) >= 0. || i == 0).then(|| { let q = Params { t, ..*p }; (b.to_px(q.v2("pos")), q.f("width") * s / 2.) }) }).collect();
            let (den, z, l) = (p.f("density") / 100., p.f("height") / 100. * 30. * s, light(p));
            let wob = p.f("wobble") / 100.;
            let src = b.clone();
            let f = |x: f32, y: f32| {
                let mut a = 0f32;
                for w in v.windows(2) {
                    let (p, q) = (w[0], w[1]);
                    let d = [q.0[0] - p.0[0], q.0[1] - p.0[1]];
                    let t = (((x - p.0[0]) * d[0] + (y - p.0[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-3)).clamp(0., 1.);
                    let r = lerp(p.1, q.1, t).max(0.5) * (1. + wob * 0.4 * noise3(x / 40. / s, y / 40. / s, 3., 5));
                    let e = (x - p.0[0] - d[0] * t).hypot(y - p.0[1] - d[1] * t) / r;
                    a = a.max((1. - e * e).max(0.));
                }
                if v.len() == 1 { let e = (x - v[0].0[0]).hypot(y - v[0].0[1]) / v[0].1.max(0.5); a = (1. - e * e).max(0.) }
                a.sqrt()
            };
            let mut g = b.like();
            g.map(|x, y, _| [f(x as f32 + 0.5, y as f32 + 0.5), 0., 0., 0.]);
            let hgt = |x: f32, y: f32| g.sample_clamp(x, y)[0];
            let (rf, sp) = (p.f("reflect") / 100., p.f("specular") / 100.);
            let paint = p.b("paint");
            src.gen(|x, y| {
                let q = src.get(x as i32, y as i32);
                let a = (hgt(x, y) / (1.02 - den).max(0.02)).min(1.);
                if a <= 0. { return if paint { q } else { [0.; 4] } }
                let (d, k, gr) = lit(&hgt, x, y, 1.5 * s.max(0.5), z, l);
                let c = src.sample_clamp(x - gr[0] * z * 1.5, y - gr[1] * z * 1.5);
                let sky = src.sample_clamp(x + gr[0] * sw * 0.4, y + gr[1] * sh * 0.4);
                let c = mix(c, sky, rf);
                let o = mul([c[0] * (0.35 + d * 0.8) + k * sp, c[1] * (0.35 + d * 0.8) + k * sp, c[2] * (0.35 + d * 0.8) + k * sp, 1.], a);
                if paint { over(o, q) } else { mul(o, q[3].max(1.)) }
            })
        }
        "fx.threads" => {
            let (tw, th_, ov) = ((p.f("width") * s).max(2.), (p.f("height") * s).max(2.), p.i("overlap").max(1) as i64);
            let (a, c, cov, sh_, tex) = (p.f("angle").to_radians(), b.to_px(p.v2("center")), p.f("coverage") / 100., p.f("shadow") / 100., p.f("texture") / 100.);
            let src = b.clone();
            src.gen(|x, y| {
                let (u, v) = rot2(x - c[0], y - c[1], -a);
                let (i, j) = ((u / tw).floor(), (v / th_).floor());
                let (fu, fv) = (u / tw - i - 0.5, v / th_ - j - 0.5);
                let up = ((i as i64 + j as i64 * ov).rem_euclid(ov + 1)) != 0;
                // Benang tegak di atas atau benang mendatar di atas, bergantian menurut tenunannya.
                let (on_v, on_h) = (fu.abs() < cov / 2., fv.abs() < cov / 2.);
                let vert = if on_v && on_h { up } else { on_v };
                if !on_v && !on_h { return [0.; 4] }
                let (e, along) = if vert { (fu / cov * 2., fv) } else { (fv / cov * 2., fu) };
                let dip = (along.abs() * 2.).powi(3);
                let l = 1. - sh_ * (e * e * 0.55 + dip * 0.45);
                let n = 1. + tex * 0.5 * noise3(if vert { u } else { u * 0.1 } / s, if vert { v * 0.1 } else { v } / s, 1., 9);
                let q = src.sample(x, y);
                let k = (l * n).max(0.);
                [q[0] * k, q[1] * k, q[2] * k, q[3]]
            })
        }
        "fx.vegas" => {
            let mut lines: Vec<(Vec<[f32; 2]>, bool)> = vec![];
            if p.i("stroke") == 1 {
                let pick = p.i("mask");
                for (n, m) in crate::fx7::mask_points(p, cx, 2.).into_iter().enumerate() { if pick == 0 || pick == n + 1 { lines.push((m.0.iter().map(|q| [q[0] * s - ox, q[1] * s - oy]).collect(), m.1)) } }
            } else {
                let m = other(cx, p, "layer", s);
                let st = (w.max(h) / 480).max(1);
                let (gw, gh) = (w / st, h / st);
                let ch = p.i("channel");
                let mut g = Buf::new(gw.max(2), gh.max(2), 1.);
                let src = &b;
                g.map(|x, y, _| { let (x, y) = ((x * st) as f32 + 0.5, (y * st) as f32 + 0.5); let q = m.as_ref().map_or_else(|| src.sample(x, y), |m| at_px(m, src, x, y)); let v = match ch { 0 => luma(q), 1 => q[3], n => q[(n - 2).min(2)] }; [if p.b("invert") { 1. - v } else { v }, 0., 0., 0.] });
                let bl = p.f("preblur") * s / st as f32;
                let g = if bl > 0.1 { gauss(&g, bl, bl, true) } else { g };
                let th = p.f("thresh") / 100.;
                lines = contours(&g, th).into_iter().filter(|c| c.0.len() as f32 * st as f32 > 24. * s).map(|c| (c.0.iter().map(|q| [q[0] * st as f32, q[1] * st as f32]).collect(), c.1)).collect();
                lines.sort_by_key(|l| std::cmp::Reverse(l.0.len()));
                lines.truncate(if p.b("all") { 200 } else { 1 });
            }
            let (n, len, rot, wd, hard) = (p.i("segments").max(1), p.f("length") / 100., p.f("rotation") / 360., (p.f("width") * s / 2.).max(0.5), p.f("hard") / 100.);
            let (col, ops, seed, even) = (p.c("color"), [p.f("start") / 100., p.f("mid") / 100., p.f("end") / 100.], p.b("random"), p.i("dist") == 1);
            let mid = (p.f("midpos")).clamp(0.01, 0.99);
            let mode = p.i("mode");
            let mut o = b.like();
            for (li, (v, _)) in lines.iter().enumerate() {
                let mut d = vec![0f32];
                for q in v.windows(2) { d.push(d[d.len() - 1] + (q[1][0] - q[0][0]).hypot(q[1][1] - q[0][1])) }
                let tot = d[d.len() - 1];
                if tot < 1. { continue }
                let ph = rot + if seed { rnd(li as u64, 7) as f32 } else { 0. };
                for k in 0..n {
                    let slot = 1. / n as f32;
                    let a = (if even { k as f32 * slot } else { k as f32 * slot * len.min(1.) } + ph).rem_euclid(1.);
                    let steps = ((tot * slot * len / 3.).ceil() as usize).clamp(2, 600);
                    let at = |u: f32| { let x = u.rem_euclid(1.) * tot; let i = d.partition_point(|q| *q <= x).clamp(1, d.len() - 1); let t = (x - d[i - 1]) / (d[i] - d[i - 1]).max(1e-6); Vec2::new(lerp(v[i - 1][0], v[i][0], t), lerp(v[i - 1][1], v[i][1], t)) };
                    for j in 0..steps {
                        let (u0, u1) = (j as f32 / steps as f32, (j + 1) as f32 / steps as f32);
                        let um = (u0 + u1) / 2.;
                        let op = if um < mid { lerp(ops[0], ops[1], um / mid) } else { lerp(ops[1], ops[2], (um - mid) / (1. - mid)) };
                        let (p0, p1) = (at(a + u0 * slot * len), at(a + u1 * slot * len));
                        if (p0 - p1).length() > 40. * s + 8. { continue }
                        glowline(&mut o, p0, p1, wd, hard, [col[0], col[1], col[2], 1.], op);
                    }
                }
            }
            match mode { 0 => o, 1 => { b.map(|x, y, q| over(o.px[y * w + x], q)); b } 2 => { b.map(|x, y, q| over(q, o.px[y * w + x])); b } _ => { b.map(|x, y, q| mul(q, o.px[y * w + x][3])); b } }
        }
        "fx.innerkey" => {
            let Some(fg) = mask_of(p, cx, "fg") else { return b };
            let none = BPath { pts: vec![], closed: false };
            let sg = p.f("single") as f64;
            let fe = bm_core::edge::Edge::new(&fg, &none);
            let be = mask_of(p, cx, "bg").map(|m| bm_core::edge::Edge::new(&m, &none));
            let px = |v: &[([f64; 2], f64)]| -> Vec<[f32; 2]> { v.iter().map(|q| b.to_px(q.0)).collect() };
            let fp = px(&fe.line);
            let bp = be.as_ref().map(|e| px(&e.line));
            let src = gauss(&b, 1.2 * s, 1.2 * s, true);
            // Mask tunggal: batas dalam dan luar dibuat dari tepinya sendiri.
            let pick = |e: &bm_core::edge::Edge, u: f64, off: f64| e.at(u).map(|(o, n)| { let q = b.to_px([o[0] + n[0] * off, o[1] + n[1] * off]); unmul(src.sample_clamp(q[0], q[1])) }).unwrap_or([0.; 4]);
            let (th, thin) = (p.f("thresh") / 100., p.f("thin") / 100.);
            let mut m = b.like();
            m.map(|x, y, q| {
                let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                let l = [((x + ox) / s) as f64, ((y + oy) / s) as f64];
                let ins = inside(&fp, x, y);
                let (df, uf) = fe.near(l);
                let (bgc, fgc) = if let (Some(e), Some(bp)) = (&be, &bp) {
                    if ins { return [0., 0., 0., 1.] }
                    if !inside(bp, x, y) { return [0.; 4] }
                    (pick(e, e.near(l).1, 2.), pick(&fe, uf, -2.))
                } else {
                    if df > sg { return [0., 0., 0., ins as u8 as f32] }
                    (pick(&fe, uf, sg), pick(&fe, uf, -sg))
                };
                let (u, d) = (unmul(q), [0, 1, 2].map(|i| fgc[i] - bgc[i]));
                let l2 = d.iter().map(|v| v * v).sum::<f32>();
                // Bila warna dalam dan luar mirip, jarak ke kedua tepi yang menentukan.
                let near = if let Some(e) = &be { let g = e.near(l).0; (g / (g + df).max(1e-6)) as f32 } else { (0.5 + if ins { df } else { -df } / sg / 2.) as f32 };
                let a = lerp(near, ((0..3).map(|i| (u[i] - bgc[i]) * d[i]).sum::<f32>() / l2.max(1e-5)).clamp(0., 1.), smooth(0.02, 0.15, l2));
                [0., 0., 0., smooth(th + thin * 0.5, 1. - th + thin * 0.5, a.clamp(0., 1.))]
            });
            let f = p.f("feather") * s;
            if f > 0.1 { m = gauss(&m, f / 2., f / 2., true) }
            let (inv, mixo) = (p.b("invert"), p.f("blend") / 100.);
            b.map(|x, y, q| { let v = m.px[y * w + x][3]; let v = if inv { 1. - v } else { v }; mul(q, lerp(v, 1., mixo)) });
            b
        }
        "fx.keyclean" => {
            // Alpha di sekitar tepi dihaluskan mengikuti warna gambarnya, lalu dipertegas.
            let (r, con, k) = ((p.f("radius") * s).max(0.3), p.f("contrast") / 100., p.f("strength") / 100.);
            let mut i = b.clone();
            i.map(|_, _, q| { let l = luma(unmul(q)); [l, q[3], l * q[3], l * l] });
            let m = gauss(&i, r, r, true);
            let mut ab = b.like();
            ab.map(|x, y, _| { let q = m.px[y * w + x]; let a = (q[2] - q[0] * q[1]) / (q[3] - q[0] * q[0] + 2e-4); [a, q[1] - a * q[0], 0., 0.] });
            let ab = gauss(&ab, r, r, true);
            let old = p.b("chatter").then(|| at_time(cx, cx.t - 1. / cx.comp.fps, s)).flatten().filter(|o| (o.w, o.h) == (w, h));
            b.map(|x, y, q| {
                let n = y * w + x;
                let l = i.px[n][0];
                let mut a = (ab.px[n][0] * l + ab.px[n][1]).clamp(0., 1.);
                if let Some(o) = &old { a = lerp(a, (a + o.px[n][3]) / 2., 0.6) }
                let a = ((a - 0.5) * (1. + con * 6.) + 0.5).clamp(0., 1.);
                let u = unmul(q);
                let a = lerp(q[3], a, k);
                if q[3] < 1e-4 { return [0.; 4] }
                [u[0] * a, u[1] * a, u[2] * a, a]
            });
            b
        }
        "fx.matchgrain" => {
            let Some(src) = other(cx, p, "layer", s) else { return b };
            // Besar derau diukur dari selisih piksel bertetangga di daerah yang rata.
            let t = grain_of(&src);
            let (k, size, sat) = (p.f("intensity"), p.f("size").max(0.3) * s.max(0.25), p.f("sat") / 100.);
            let fr = if p.b("animate") { (lt * cx.comp.fps).round() as i64 as u32 } else { 0 };
            let seed = p.n("seed") as u32;
            b.map(|x, y, q| {
                if q[3] <= 0. { return q }
                let (x, y) = ((x as f32 + ox) / size, (y as f32 + oy) / size);
                let g = |c: u32| noise3(x, y, fr as f32 * 7.31 + 0.5, seed.wrapping_mul(31) + c) * 1.9;
                let m = g(0);
                let u = unmul(q);
                let l = luma(u);
                // Derau film paling terasa di nada tengah.
                let w = 0.5 + 2. * (l * (1. - l)).clamp(0., 0.25);
                [0, 1, 2, 3].map(|i| if i < 3 { (u[i] + lerp(m, g(i as u32 + 1), sat) * t[i] * k * w).max(0.) * q[3] } else { q[3] })
            });
            b
        }
        "fx.carddance" => {
            let (nx, ny) = (p.i("cols").clamp(1, 200), p.i("rows").clamp(1, 200));
            let (g1, g2) = (other(cx, p, "g1", s), other(cx, p, "g2", s));
            let back = other(cx, p, "back", s).map(|b| (*b).clone());
            let src = b.clone();
            let f = 2. * sw;
            let val = |k: &str, q: &[Px; 2]| -> f32 {
                let v = match p.i(&format!("{k}_src")) { 0 => 0., n => { let (g, c) = ((n - 1) / 5, (n - 1) % 5); let q = q[g.min(1)]; (match c { 0 => luma(q), c => q[c - 1] }) - if c == 4 { 0. } else { 0.5 } } };
                v * p.f(&format!("{k}_mul")) + p.f(&format!("{k}_off"))
            };
            let (cw, chh) = (sw / nx as f32, sh / ny as f32);
            let cam = Mat3::from_euler(EulerRot::XYZ, p.f("cam_x").to_radians(), p.f("cam_y").to_radians(), p.f("cam_z").to_radians());
            let dist = p.f("cam_dist").max(0.05) * f;
            let mut cards: Vec<(f32, [[f32; 3]; 4], [[f32; 2]; 4], f32, bool)> = (0..nx * ny).into_par_iter().filter_map(|i| {
                let (x, y) = ((i % nx) as f32, (i / nx) as f32);
                let c = [(x + 0.5) * cw - ox, (y + 0.5) * chh - oy];
                let q = [&g1, &g2].map(|g| g.as_ref().map_or_else(|| src.sample(c[0], c[1]), |g| at_px(g, &src, c[0], c[1])));
                let v = |k: &str| val(k, &q);
                let r = Mat3::from_euler(EulerRot::XYZ, (v("rx") * 180.).to_radians(), (v("ry") * 180.).to_radians(), (v("rz") * 180.).to_radians());
                let sc = [v("sx"), v("sy")];
                let o = Vec3::new((x + 0.5) * cw - sw / 2. + v("px") * sw, (y + 0.5) * chh - sh / 2. + v("py") * sh, v("pz") * sw);
                let mut z = 0.;
                let mut pts = [[0.; 3]; 4];
                for (k, e) in [[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5f32]].iter().enumerate() {
                    let w = cam * (r * Vec3::new(e[0] * cw * sc[0], e[1] * chh * sc[1], 0.) + o);
                    let d = w.z + dist;
                    if d < f * 0.02 { return None }
                    z += d;
                    pts[k] = [w.x / d * f + sw / 2. - ox, w.y / d * f + sh / 2. - oy, 1. / d];
                }
                let n = cam * (r * Vec3::Z);
                let facing = n.dot((cam * o + Vec3::Z * dist).normalize()) >= 0.;
                let t = [[x, y], [x + 1., y], [x + 1., y + 1.], [x, y + 1.]].map(|q| [q[0] * cw - ox, q[1] * chh - oy]);
                Some((z, pts, t, lerp(1., n.z.abs().max(0.15), p.f("shade") / 100.), facing))
            }).collect();
            cards.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut o = b.like();
            for (_, q, t, l, face) in cards { let m = if face { &src } else { back.as_ref().unwrap_or(&src) }; for k in [[0, 1, 2], [0, 2, 3]] { tri(&mut o, m, k.map(|i| q[i]), k.map(|i| t[i]), l) } }
            o
        }
        "fx.bubbles" => {
            let (n, seed) = (p.i("amount").min(4000), p.n("seed") as u64);
            let (v, wa, wf_, sz) = (p.f("speed"), p.f("wobble_amp") * s, p.f("wobble_freq"), p.f("size") * s);
            let (look, rt) = (p.i("shading"), p.b("reflect"));
            let src = b.clone();
            let mut o = if p.b("source") { b.clone() } else { b.like() };
            for i in 0..n as u64 {
                let r = |k: u64| rnd(hash(seed.wrapping_mul(977) ^ i), k) as f32;
                let rad = (sz * lerp(0.3, 1., r(0))).max(0.6);
                let t = r(1) - lt as f32 * v * 0.1 * lerp(0.6, 1.4, r(2));
                let y = t.rem_euclid(1.) * (sh + 4. * rad) - 2. * rad - oy;
                let x = r(3) * sw + (lt as f32 * wf_ * TAU * lerp(0.5, 1.5, r(4)) + r(5) * TAU).sin() * wa - ox;
                let c = src.sample(r(3) * sw - ox, if rt { y } else { r(6) * sh - oy });
                if c[3] < 0.05 { continue }
                bubble(&mut o, Vec2::new(x, y), rad, c3(unmul(c)), c[3], look);
            }
            o
        }
        "fx.foam" => {
            let (rate, life, seed) = (p.n("rate").clamp(0.1, 400.), p.n("life").max(0.1), p.n("seed") as u64);
            let (pos, ps) = (b.to_px(p.v2("pos")), [p.f("prod_x") * s, p.f("prod_y") * s]);
            let (spd, sd, wind, wd) = (p.f("speed") * s * 60., p.f("dir").to_radians(), p.f("wind") * s * 60., p.f("wind_dir").to_radians());
            let (tur, wob, rep, visc, pop) = (p.f("turb") * s * 40., p.f("wobble") / 100., p.f("repel"), p.f("visc").max(0.01), p.f("pop") / 100.);
            let (sz, var, grow, col, look) = (p.f("size") * s, p.f("size_var") / 100., p.f("grow").max(0.01), p.c("color"), p.i("texture"));
            let mut o = if p.b("source") { b.clone() } else { b.like() };
            let (n0, n1) = (((lt - life * 1.3) * rate).floor().max(0.) as u64, (lt * rate).floor().max(0.) as u64);
            let mut v: Vec<(Vec2, f32, f32)> = vec![];
            for i in n0..=n1.min(n0 + 3000) {
                let r = |k: u64| rnd(hash(seed.wrapping_mul(7919) ^ i), k) as f32;
                let (born, l) = (i as f64 / rate, life as f32 * lerp(1., lerp(0.6, 1.3, r(0)), 0.8));
                let age = (lt - born) as f32;
                if age < 0. || age > l { continue }
                let rad = sz / 2. * lerp(1., r(1) * 2., var).max(0.15) * (1. - (-age * 4. / grow).exp());
                let a = sd + (r(2) - 0.5) * 1.2;
                // Kecepatan awal teredam kekentalan, lalu hanyut bersama angin.
                let damp = (1. - (-age * visc * 2.).exp()) / (visc * 2.);
                let mut q = Vec2::new(pos[0] + (r(3) - 0.5) * 2. * ps[0], pos[1] + (r(4) - 0.5) * 2. * ps[1]) + Vec2::new(a.sin(), -a.cos()) * spd * damp * lerp(0.6, 1.4, r(5)) + Vec2::new(wd.sin(), -wd.cos()) * wind * (age - damp).max(0.);
                let m = (age * 0.6).min(3.);
                q += Vec2::new(noise3(r(6) * 90., age * 0.5, 1., 3), noise3(r(7) * 90., age * 0.5, 2., 4)) * tur * m;
                q += Vec2::new((age * 7. + r(8) * 6.).sin(), (age * 6. + r(9) * 6.).cos()) * rad * wob * 0.25;
                let end = l - age;
                let op = if end < 0.12 { end / 0.12 } else { 1. };
                v.push((q, rad * if end < 0.12 { 1. + pop * (1. - op) * 0.5 } else { 1. }, op));
            }
            // Gelembung saling mendorong sedikit supaya tidak bertumpuk.
            if rep > 0. && v.len() < 900 { for _ in 0..3 { for i in 0..v.len() { for j in i + 1..v.len() { let d = v[j].0 - v[i].0; let (l, m) = (d.length().max(0.01), (v[i].1 + v[j].1) * 0.95); if l < m { let k = d / l * (m - l) * 0.5 * (rep / 2.).min(1.); v[i].0 -= k; v[j].0 += k } } } } }
            let tx_ = other(cx, p, "layer", s);
            for (q, r, op) in v { if r < 0.4 { continue } if let Some(t) = tx_.as_ref().filter(|_| look == 4) { let (cw, ch) = (t.w as f32, t.h as f32); let k = r * 2. / cw.max(ch); stamp(&mut o, t, q, k, op) } else { bubble(&mut o, q, r, c3(col), op, look.min(3)) } }
            o
        }
        "fx.mercury" => {
            let (rate, life, seed) = (p.n("rate").clamp(0.1, 60.) * 4., p.n("life").max(0.1), p.n("seed") as u64);
            let (pos, rd) = (b.to_px(p.v2("pos")), [p.f("radius_x") / 100. * sw, p.f("radius_y") / 100. * sh]);
            let (spd, grav, res, infl) = (p.f("velocity") * 100. * s, p.f("gravity") * 120. * s, p.f("resist").max(0.), (p.f("influence") / 100.).max(0.05));
            let (r0, r1) = (p.f("birth") * sw * 0.12, p.f("death") * sw * 0.12);
            let an = p.i("anim");
            let (n0, n1) = (((lt - life) * rate).floor().max(0.) as u64, (lt * rate).floor().max(0.) as u64);
            let v: Vec<(Vec2, f32)> = (n0..=n1.min(n0 + 600)).filter_map(|i| {
                let r = |k: u64| rnd(hash(seed.wrapping_mul(104729) ^ i), k) as f32;
                let age = (lt - i as f64 / rate) as f32;
                if age < 0. || age > life as f32 { return None }
                let (a, u) = (r(0) * TAU, r(1).sqrt());
                let d = match an { 0 => Vec2::new(a.cos(), a.sin()) * lerp(0.3, 1., r(2)), 1 => Vec2::new(a.cos() * 0.3, -lerp(0.8, 1.3, r(2))), 2 => Vec2::new((age * 2. + a).cos(), (age * 2. + a).sin()), _ => { let q = p.f("direction").to_radians(); Vec2::new(q.sin(), -q.cos()) * lerp(0.8, 1.2, r(2)) + Vec2::new(r(3) - 0.5, r(4) - 0.5) * 0.3 } };
                let t = if res > 0.01 { (1. - (-age * res).exp()) / res } else { age };
                Some((Vec2::new(pos[0] + a.cos() * u * rd[0], pos[1] + a.sin() * u * rd[1]) + d * spd * t + Vec2::new(0., grav * age * age * 0.5), lerp(r0, r1, age / life as f32)))
            }).filter(|q| q.1 > 0.5).collect();
            let st = 3usize;
            let mut g = Buf::new(w / st + 2, h / st + 2, 1.);
            g.map(|x, y, _| { let q = Vec2::new((x * st) as f32, (y * st) as f32); let mut f = 0.; for (c, r) in &v { let d = (q - *c).length_squared() / (r * r * (1. + infl)); if d < 1. { f += (1. - d).powi(2) } } [f, 0., 0., 0.] });
            let fld = |x: f32, y: f32| { let v = g.sample_clamp(x / st as f32 + 0.5, y / st as f32 + 0.5)[0]; (v / 0.6).min(1.).sqrt() };
            let (l, spec, z) = (light(p), p.f("specular") / 100., sw * 0.05);
            let src = b.clone();
            src.gen(|x, y| {
                let a = smooth(0.35, 0.42, g.sample_clamp(x / st as f32 + 0.5, y / st as f32 + 0.5)[0] + 0.12);
                if a <= 0. { return [0.; 4] }
                let (d, k, gr) = lit(&fld, x, y, 2., z, l);
                let q = src.sample_clamp(x - gr[0] * z * 3., y - gr[1] * z * 3.);
                mul([q[0] * (0.4 + d * 0.75) + k * spec, q[1] * (0.4 + d * 0.75) + k * spec, q[2] * (0.4 + d * 0.75) + k * spec, 1.], a * q[3].max(0.))
            })
        }
        "fx.hair" => {
            let (len, thick, wgt, den, seed) = (p.f("length") * s, (p.f("thick") * s / 2.).max(0.2), p.f("weight"), (p.f("density") / 100.).clamp(0., 4.), p.n("seed") as u64);
            let (soft, map, fall) = (p.f("map_soft") * s, p.i("map"), p.f("falloff") / 100.);
            let (cs, col, op, l) = (p.b("inherit"), p.c("color"), p.f("opacity") / 100., light(p));
            let src = b.clone();
            let g = gauss(&src, soft.max(0.5), soft.max(0.5), true);
            let n = ((sw * sh / (s * s)) * 0.012 * den).min(60_000.) as u64;
            let mut o = if p.b("source") { src.clone() } else { b.like() };
            let v = |q: Px| match map { 0 => luma(q), 1 => q[3], n => q[(n - 2).min(2)] };
            let mut roots: Vec<(f32, f32, u64)> = (0..n).map(|i| (rnd(hash(seed * 31 + i), 1) as f32 * sw - ox, rnd(hash(seed * 31 + i), 2) as f32 * sh - oy, i)).collect();
            roots.sort_by(|a, b| a.1.total_cmp(&b.1));
            for (x, y, i) in roots {
                let q = src.sample(x, y);
                let k = v(q) * q[3].min(1.);
                if k < 0.02 { continue }
                let r = |n: u64| rnd(hash(seed * 31 + i), n) as f32;
                let (gx, gy) = (v(g.sample_clamp(x + 2., y)) - v(g.sample_clamp(x - 2., y)), v(g.sample_clamp(x, y + 2.)) - v(g.sample_clamp(x, y - 2.)));
                let mut d = Vec2::new(-gx, -gy) * 12. + Vec2::new(r(3) - 0.5, r(4) - 0.7) * 0.9;
                d = d.normalize_or(Vec2::NEG_Y);
                let ll = len * lerp(1., k, 0.7) * lerp(0.6, 1., r(5));
                let base = if cs { unmul(q) } else { col };
                let shade = lerp(0.55, 1.25, (d.x * l.x + d.y * l.y) * 0.5 + 0.5);
                let mut a = Vec2::new(x, y);
                for st in 0..6 {
                    let t = st as f32 / 6.;
                    let z = a + d * ll / 6.;
                    let c = [base[0] * shade * lerp(0.6, 1.1, t), base[1] * shade * lerp(0.6, 1.1, t), base[2] * shade * lerp(0.6, 1.1, t), 1.];
                    hairline(&mut o, a, z, thick * (1. - t * fall), thick * (1. - (t + 1. / 6.) * fall), mul(c, op));
                    a = z;
                    d = (d + Vec2::new(0., wgt * 0.25)).normalize_or(d);
                }
            }
            o
        }
        "fx.waveworld" => {
            let (c, con, br, view) = (["p1", "p2"].map(|k| b.to_px(p.v2(k))), p.f("contrast"), p.f("bright"), p.i("view"));
            let (v, damp, refl) = ((p.f("speed") * sw * 0.5).max(1.), p.f("damp"), p.b("reflect"));
            let pr: Vec<([f32; 2], f32, f32, f32, f32)> = ["1", "2"].iter().zip(c).map(|(k, c)| (c, p.f(&format!("amp{k}")), p.f(&format!("freq{k}")), p.f(&format!("size{k}")) * sw, p.f(&format!("phase{k}")).to_radians())).filter(|q| q.1 != 0.).collect();
            let (sx, sy) = (sw, sh);
            let src: Vec<([f32; 2], f32, f32, f32, f32, f32)> = pr.iter().flat_map(|q| {
                let m = if refl { vec![([q.0[0], q.0[1]], 1.), ([-2. * ox - q.0[0], q.0[1]], 0.8), ([2. * (sx - ox) - q.0[0], q.0[1]], 0.8), ([q.0[0], -2. * oy - q.0[1]], 0.8), ([q.0[0], 2. * (sy - oy) - q.0[1]], 0.8)] } else { vec![(q.0, 1.)] };
                m.into_iter().map(move |(c, k)| (c, q.1 * k, q.2, q.3, q.4, 0.)).collect::<Vec<_>>()
            }).collect();
            let t = lt as f32;
            let f = |x: f32, y: f32| src.iter().map(|q| {
                let d = ((x - q.0[0]).hypot(y - q.0[1]) - q.3).max(0.);
                let age = t - d / v;
                if age <= 0. { return 0. }
                // Puncak awal naik halus, lalu teredam menurut jarak.
                q.1 * (age * q.2 * TAU + q.4).sin() * smooth(0., 0.5 / q.2.max(0.1), age) * (-d / sw * damp * 4.).exp() / (1. + d / sw * 3.).sqrt()
            }).sum::<f32>();
            let l = light(p);
            b.gen(|x, y| {
                if view == 0 { return opaque([(f(x, y) * con * 0.5 + br).clamp(0., 1.); 3]) }
                let (d, k, _) = lit(&f, x, y, 1.5, sw * 0.03 * con, l);
                opaque([0.1, 0.25, 0.38].map(|c| (c * (0.3 + d) + k * 0.7).min(1.)))
            })
        }
        "fx.smoothie" => {
            // Warna diambil di sepanjang garis A ke B menurut nilai kanal tiap piksel.
            let m = other(cx, p, "layer", s);
            let (a, z) = (b.to_px(p.v2("a")), b.to_px(p.v2("b")));
            let (soft, prop, ph, mode) = (p.f("soft") * s, p.i("prop"), p.f("phase") / 360., p.i("loop"));
            let src = b.clone();
            let mut g = b.clone();
            g.map(|x, y, q| { let q = m.as_ref().map_or(q, |m| at_px(m, &src, x as f32 + 0.5, y as f32 + 0.5)); [match prop { 0..=2 => q[prop], 3 => q[3], _ => luma(q) }, 0., 0., 0.] });
            let g = gauss(&g, soft / 2. + 0.3, soft / 2. + 0.3, true);
            b.map(|x, y, q| { let v = g.px[y * w + x][0] + ph; let u = if mode == 0 { 1. - ((v.rem_euclid(1.)) * 2. - 1.).abs() } else { v.rem_euclid(1.0001) }; mul(unmul(src.sample_clamp(lerp(a[0], z[0], u), lerp(a[1], z[1], u))), q[3]) });
            b
        }
        _ => {
            // "fx.warpo": peralihan dengan lengkungan mengikuti reaktor.
            let k = (p.f("done") / 100.).clamp(0., 1.);
            if k <= 0. { return b }
            let (Some(to), rk) = (other(cx, p, "layer", s), p.i("reactor")) else { return b };
            let src = b.clone();
            let soft = p.f("smooth") * s + 1.;
            let mut g = b.clone();
            g.map(|x, y, q| { let c = at_px(&to, &src, x as f32 + 0.5, y as f32 + 0.5); let (l, m) = (luma(q), luma(c)); [match rk { 0 => (l + m) / 2., 1 => (l - m).abs(), 2 => l, _ => m }, 0., 0., 0.] });
            let g = gauss(&g, soft, soft, true);
            let (amt, ty, span) = (p.f("amount") * s, p.i("dir"), (p.f("span") / 100.).max(0.01));
            let e = (soft * 0.3).max(1.);
            src.gen(|x, y| {
                let f = |x: f32, y: f32| g.sample_clamp(x, y)[0];
                let (gx, gy) = ((f(x + e, y) - f(x - e, y)) * soft / e, (f(x, y + e) - f(x, y - e)) * soft / e);
                let (gx, gy) = if ty == 2 { (-gy, gx) } else { (gx, gy) };
                let (a, z) = (k * amt * 4., -(1. - k) * amt * 4. * if ty == 0 { 1. } else { -1. });
                let p0 = src.sample_clamp(x + gx * a, y + gy * a);
                let p1 = at_px(&to, &src, (x + gx * z).clamp(0.5, w as f32 - 0.5), (y + gy * z).clamp(0.5, h as f32 - 0.5));
                let t = smooth(0.5 - span / 2., 0.5 + span / 2., k);
                mix(p0, p1, t)
            })
        }
    }
}
impl Buf {
    fn shaded(mut self, on: bool, f: impl Fn(f32, f32) -> f32 + Sync) -> Buf {
        if on { self.map(|x, y, q| { let k = 1. + f(x as f32 + 0.5, y as f32 + 0.5).clamp(-0.6, 0.6); [q[0] * k, q[1] * k, q[2] * k, q[3]] }) }
        self
    }
}
fn stamp(o: &mut Buf, t: &Buf, c: Vec2, k: f32, op: f32) {
    let (hw, hh) = (t.w as f32 * k / 2., t.h as f32 * k / 2.);
    for y in (c.y - hh).max(0.) as usize..((c.y + hh + 1.).max(0.) as usize).min(o.h) { for x in (c.x - hw).max(0.) as usize..((c.x + hw + 1.).max(0.) as usize).min(o.w) {
        let q = t.sample((x as f32 + 0.5 - c.x + hw) / k, (y as f32 + 0.5 - c.y + hh) / k);
        let i = y * o.w + x;
        o.px[i] = over(mul(q, op), o.px[i]);
    } }
}
/// Potongan garis bercahaya; yang bertumpuk memakai nilai terbesar supaya sambungannya rata.
fn glowline(o: &mut Buf, a: Vec2, b: Vec2, r: f32, hard: f32, c: Px, op: f32) {
    let m = r + 1.;
    let d = b - a;
    let l = d.length_squared().max(1e-6);
    for y in (a.y.min(b.y) - m).max(0.) as usize..((a.y.max(b.y) + m).ceil().max(0.) as usize).min(o.h) { for x in (a.x.min(b.x) - m).max(0.) as usize..((a.x.max(b.x) + m).ceil().max(0.) as usize).min(o.w) {
        let q = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
        let e = (q - a - d * ((q - a).dot(d) / l).clamp(0., 1.)).length();
        let v = (1. - smooth(r * hard.min(0.95), r + 0.5, e)) * op;
        let i = y * o.w + x;
        if v > o.px[i][3] { o.px[i] = mul(c, v) }
    } }
}
pub(crate) fn lanczos(b: &Buf, x: f32, y: f32) -> Px {
    let (x, y) = (x - 0.5, y - 0.5);
    let (i, j) = (x.floor(), y.floor());
    let k = |t: f32| { let t = t.abs(); if t < 1e-5 { 1. } else if t >= 3. { 0. } else { let a = PI * t; 3. * a.sin() * (a / 3.).sin() / (a * a) } };
    let (wx, wy): ([f32; 6], [f32; 6]) = (std::array::from_fn(|n| k(x - i - n as f32 + 2.)), std::array::from_fn(|n| k(y - j - n as f32 + 2.)));
    let (mut a, mut t) = ([0f32; 4], 0f32);
    for (n, wy) in wy.iter().enumerate() { for (m, wx) in wx.iter().enumerate() { let w = wx * wy; let q = b.get(i as i32 + m as i32 - 2, j as i32 + n as i32 - 2); for c in 0..4 { a[c] += q[c] * w } t += w } }
    let al = (a[3] / t).clamp(0., 1.);
    [(a[0] / t).max(0.), (a[1] / t).max(0.), (a[2] / t).max(0.), al]
}
/// Peta .amp Photoshop: 256 nilai per kanal (RGB, lalu alpha bila ada), atau satu tabel untuk semuanya.
fn amp(path: &str) -> Option<Arc<[[f32; 256]; 4]>> {
    static C: OnceLock<Mutex<HashMap<String, Option<Arc<[[f32; 256]; 4]>>>>> = OnceLock::new();
    if path.is_empty() { return None }
    C.get_or_init(Default::default).lock().unwrap().entry(path.into()).or_insert_with(|| {
        let d = std::fs::read(path).ok()?;
        amp_bytes(&d).map(Arc::new)
    }).clone()
}
fn amp_bytes(d: &[u8]) -> Option<[[f32; 256]; 4]> {
    let id: [f32; 256] = std::array::from_fn(|i| i as f32 / 255.);
    let t = |k: usize| -> [f32; 256] { std::array::from_fn(|i| d[k * 256 + i] as f32 / 255.) };
    match d.len() { 256 => Some([t(0), t(0), t(0), id]), 768 => Some([t(0), t(1), t(2), id]), 1024.. => Some([t(0), t(1), t(2), t(3)]), _ => None }
}
/// Simpangan baku derau tiap kanal, dari daerah yang paling rata.
pub fn grain_of(b: &Buf) -> [f32; 3] {
    let n = 8usize;
    let mut v: Vec<[f32; 4]> = vec![];
    for by in (0..b.h.saturating_sub(n)).step_by((b.h / 60).max(n)) { for bx in (0..b.w.saturating_sub(n)).step_by((b.w / 100).max(n)) {
        let mut s = [0f32; 3];
        let mut solid = true;
        for y in 0..n - 1 { for x in 0..n - 1 {
            // Selisih dua arah menghapus warna dasar dan gradasi.
            let q = |i: usize, j: usize| b.px[(by + j) * b.w + bx + i];
            let (a, e, c, d) = (q(x, y), q(x + 1, y), q(x, y + 1), q(x + 1, y + 1));
            solid &= a[3] > 0.99 && a[0].max(a[1]).max(a[2]) < 0.98;
            for k in 0..3 { s[k] += (a[k] - e[k] - c[k] + d[k]).powi(2) }
        } }
        if solid { let m = ((n - 1) * (n - 1)) as f32 * 4.; let s = s.map(|v| (v / m).sqrt()); v.push([s[0], s[1], s[2], s[0] + s[1] + s[2]]) }
    } }
    if v.is_empty() { return [0.; 3] }
    v.sort_by(|a, b| a[3].total_cmp(&b[3]));
    let q = v[v.len() / 4];
    [q[0], q[1], q[2]]
}
/// Bentuk tertutup dari sebuah kanal (0 Alpha, 1 Luminance, 2..4 RGB), terbesar lebih dulu, dalam koordinat layer.
pub fn trace(b: &Buf, channel: usize, th: f32, invert: bool, blur: f32, tol: f64, area: f64) -> Vec<BPath> {
    let mut g = b.clone();
    g.map(|_, _, q| { let u = unmul(q); let v = match channel { 0 => q[3], 1 => luma(u) * q[3], n => u[(n - 2).min(2)] * q[3] }; [if invert { 1. - v } else { v }, 0., 0., 0.] });
    let g = if blur > 0.05 { gauss(&g, blur * b.scale, blur * b.scale, true) } else { g };
    let s = b.scale as f64;
    let mut v: Vec<(f64, BPath)> = contours(&g, th).into_iter().filter(|c| c.1).filter_map(|(p, _)| {
        let q: Vec<[f64; 2]> = p.iter().map(|q| [(q[0] as f64 + b.ox as f64) / s, (q[1] as f64 + b.oy as f64) / s]).collect();
        let a = q.windows(2).map(|w| w[0][0] * w[1][1] - w[1][0] * w[0][1]).sum::<f64>().abs() / 2.;
        if a < area { return None }
        let mut o = bm_core::assist::trace(&q, tol.max(0.05));
        // Titik pertama dan terakhir sama pada bentuk tertutup.
        if o.pts.len() > 3 { o.pts.pop(); }
        o.closed = true;
        (o.pts.len() > 2).then_some((a, o))
    }).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.into_iter().map(|x| x.1).collect()
}
/// Garis tinggi `th` pada kanal merah: (titik, tertutup).
fn contours(g: &Buf, th: f32) -> Vec<(Vec<[f32; 2]>, bool)> {
    let (w, h) = (g.w as i32, g.h as i32);
    // Kunci tepi sel: (x, y, 0 mendatar | 1 tegak).
    type E = (i32, i32, u8);
    let v = |x: i32, y: i32| g.get(x, y)[0] - th;
    let at = |e: E| { let (a, b) = (v(e.0, e.1), if e.2 == 0 { v(e.0 + 1, e.1) } else { v(e.0, e.1 + 1) }); let t = (a / (a - b)).clamp(0., 1.); if e.2 == 0 { [e.0 as f32 + 0.5 + t, e.1 as f32 + 0.5] } else { [e.0 as f32 + 0.5, e.1 as f32 + 0.5 + t] } };
    let mut next: HashMap<E, Vec<E>> = HashMap::new();
    for y in -1..h { for x in -1..w {
        let s = [v(x, y) > 0., v(x + 1, y) > 0., v(x + 1, y + 1) > 0., v(x, y + 1) > 0.];
        let n = s[0] as u8 | (s[1] as u8) << 1 | (s[2] as u8) << 2 | (s[3] as u8) << 3;
        let e: [E; 4] = [(x, y, 0), (x + 1, y, 1), (x, y + 1, 0), (x, y, 1)];
        // Berjalan dengan sisi terang di kanan.
        let l: &[(usize, usize)] = match n { 1 => &[(0, 3)], 2 => &[(1, 0)], 3 => &[(1, 3)], 4 => &[(2, 1)], 5 => &[(0, 3), (2, 1)], 6 => &[(2, 0)], 7 => &[(2, 3)], 8 => &[(3, 2)], 9 => &[(0, 2)], 10 => &[(1, 0), (3, 2)], 11 => &[(1, 2)], 12 => &[(3, 1)], 13 => &[(0, 1)], 14 => &[(3, 0)], _ => &[] };
        for (a, b) in l { next.entry(e[*a]).or_default().push(e[*b]) }
    } }
    let mut keys: Vec<E> = next.keys().copied().collect();
    keys.sort_unstable();
    let mut out = vec![];
    for k in keys {
        while let Some(mut c) = next.get_mut(&k).and_then(Vec::pop) {
            let mut l = vec![at(k), at(c)];
            while c != k { let Some(n) = next.get_mut(&c).and_then(Vec::pop) else { break }; c = n; l.push(at(c)) }
            out.push((l, c == k));
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hash_cryptomatte_sesuai_spesifikasi() {
        // Nilai rujukan MurmurHash3 32-bit dengan benih nol.
        assert_eq!(crypto_hash("hello"), 0x248bfa47);
        assert_eq!(crypto_hash("hello, world"), 0x149bbb7f);
        assert_eq!(crypto_hash("The quick brown fox jumps over the lazy dog."), 0xd5c48bfc);
    }
    #[test]
    fn proyeksi_bola_bolak_balik() {
        for k in 0..5 { for (u, v) in [(0.51, 0.52), (0.4, 0.45), (0.6, 0.38)] { let d = proj_dir(k, u, v).unwrap(); let q = proj_uv(k, d).unwrap(); assert!((q[0] - u).abs() < 2e-3 && (q[1] - v).abs() < 2e-3, "{k}: {u} {v} {q:?}"); assert!((d.length() - 1.).abs() < 1e-3) } }
    }
    #[test]
    fn kontur_menutup_lingkaran() {
        let mut g = Buf::new(60, 60, 1.);
        g.map(|x, y, _| [1. - (x as f32 - 30.).hypot(y as f32 - 30.) / 40., 0., 0., 0.]);
        let c = contours(&g, 0.5);
        assert!(c.len() == 1 && c[0].1);
        assert!(c[0].0.iter().all(|q| ((q[0] - 30.5).hypot(q[1] - 30.5) - 20.).abs() < 0.3));
    }
    #[test]
    fn derau_terukur() {
        let mut b = Buf::new(200, 200, 1.);
        b.map(|x, y, _| { let r = |k: u64| (rnd(hash((y * 200 + x) as u64), k) as f32 - 0.5) * 0.1; let g = x as f32 / 400. + 0.2; [g + r(1), g + r(2), g, 1.] });
        let g = grain_of(&b);
        // Seragam selebar 0,1 punya simpangan baku 0,0289.
        assert!((g[0] - 0.0289).abs() < 0.005 && (g[1] - 0.0289).abs() < 0.005 && g[2] < 1e-3, "{g:?}");
    }
}
