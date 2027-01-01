//! Geometri vektor: path, shape layer, trim, repeater, dan rasterisasi antialias.
use crate::buf::{over, premul, Buf, Px};
use bm_core::eval::Params;
use bm_core::noise::noise3;
use bm_core::value::{cubic, KAPPA};
use bm_core::{BPath, BPt, Group, Node};
use rayon::prelude::*;
use tiny_skia::{FillRule, LineCap, LineJoin, Mask, Path, PathBuilder, Rect, Stroke, StrokeDash, Transform};

pub fn to_skia(paths: &[BPath]) -> Option<Path> {
    let mut b = PathBuilder::new();
    for p in paths {
        let Some(f) = p.pts.first() else { continue };
        b.move_to(f.p[0] as f32, f.p[1] as f32);
        for s in p.segments() {
            if s[0] == s[1] && s[2] == s[3] {
                b.line_to(s[3][0] as f32, s[3][1] as f32);
            } else {
                b.cubic_to(s[1][0] as f32, s[1][1] as f32, s[2][0] as f32, s[2][1] as f32, s[3][0] as f32, s[3][1] as f32);
            }
        }
        if p.closed {
            b.close();
        }
    }
    b.finish()
}
/// Kebalikan `to_skia`, setelah transform `t`.
pub fn from_skia(path: &Path, t: Transform) -> Vec<BPath> {
    use tiny_skia::PathSegment as S;
    let Some(path) = path.clone().transform(t) else { return vec![] };
    let p = |q: tiny_skia::Point| [q.x as f64, q.y as f64];
    let d = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let mut out: Vec<BPath> = vec![];
    for s in path.segments() {
        let (c1, c2, e) = match s {
            S::MoveTo(q) => { let q = p(q); out.push(BPath { pts: vec![BPt::corner(q[0], q[1])], closed: false }); continue }
            S::Close => {
                if let Some(b) = out.last_mut() {
                    b.closed = true;
                    // Titik penutup yang menumpuk pada titik awal digabung.
                    if b.pts.len() > 2 { let (a, z) = (b.pts[0].p, b.pts[b.pts.len() - 1]); if (a[0] - z.p[0]).hypot(a[1] - z.p[1]) < 1e-3 { b.pts[0].i = z.i; b.pts.pop(); } }
                }
                continue;
            }
            S::LineTo(e) => (None, None, p(e)),
            S::QuadTo(c, e) => { let a = out.last().and_then(|b| b.pts.last()).map_or([0.; 2], |q| q.p); let (c, e) = (p(c), p(e)); let m = |a: [f64; 2]| [a[0] + (c[0] - a[0]) * 2. / 3., a[1] + (c[1] - a[1]) * 2. / 3.]; (Some(m(a)), Some(m(e)), e) }
            S::CubicTo(a, b, e) => (Some(p(a)), Some(p(b)), p(e)),
        };
        let Some(b) = out.last_mut() else { continue };
        if let (Some(c), Some(q)) = (c1, b.pts.last_mut()) { q.o = d(c, q.p) }
        b.pts.push(BPt { p: e, i: c2.map_or([0.; 2], |c| d(c, e)), o: [0.; 2] });
    }
    out.retain(|b| b.pts.len() > 1);
    out
}
pub fn xform(p: &BPath, t: Transform) -> BPath {
    let f = |q: [f64; 2], off: bool| {
        let (x, y) = (q[0], q[1]);
        let o = if off { 1. } else { 0. };
        [t.sx as f64 * x + t.kx as f64 * y + t.tx as f64 * o, t.ky as f64 * x + t.sy as f64 * y + t.ty as f64 * o]
    };
    BPath { pts: p.pts.iter().map(|q| BPt { p: f(q.p, true), i: f(q.i, false), o: f(q.o, false) }).collect(), closed: p.closed }
}

/// Cakupan antialias suatu path; mengembalikan (x, y, mask) dalam piksel.
pub fn coverage(path: &Path, rule: FillRule, t: Transform, clip: Option<[i32; 4]>) -> Option<(i32, i32, Mask)> {
    let p = path.clone().transform(t)?;
    let b = p.bounds();
    let (mut x0, mut y0, mut x1, mut y1) = (b.left().floor() as i32 - 1, b.top().floor() as i32 - 1, b.right().ceil() as i32 + 1, b.bottom().ceil() as i32 + 1);
    let c = clip.unwrap_or([-16000, -16000, 16000, 16000]);
    x0 = x0.max(c[0]);
    y0 = y0.max(c[1]);
    x1 = x1.min(c[2]);
    y1 = y1.min(c[3]);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let mut m = Mask::new((x1 - x0) as u32, (y1 - y0) as u32)?;
    m.fill_path(&p, rule, true, Transform::from_translate(-x0 as f32, -y0 as f32));
    Some((x0, y0, m))
}

#[derive(Clone, Debug)]
pub enum Paint {
    Solid(Px),
    /// Titik awal dan akhir dalam ruang path; `stops` terurut dari 0 ke 1.
    Grad { radial: bool, a: [f32; 2], b: [f32; 2], stops: std::sync::Arc<Vec<(f32, Px)>> },
}
/// Satu isian siap raster; `t` memetakan ruang path ke ruang layer.
#[derive(Clone)]
pub struct Draw {
    pub path: Path,
    pub rule: FillRule,
    pub t: Transform,
    pub paint: Paint,
    pub opacity: f32,
    /// Cara warnanya dicampur dengan isian di bawahnya.
    pub mode: bm_core::Blend,
}

fn shape_paths(p: &Params) -> Option<Vec<BPath>> {
    let pos = |k: &str| p.v2(k);
    Some(vec![match p.group.kind.as_str() {
        "shape.rect" => {
            let (s, c) = (p.v2("size"), pos("position"));
            let (w, h) = (s[0].abs(), s[1].abs());
            let r = p.n("round").min(w / 2.).min(h / 2.).max(0.);
            let (x, y) = (c[0] - w / 2., c[1] - h / 2.);
            if r < 1e-6 {
                BPath::rect(x, y, w, h)
            } else {
                let k = r * KAPPA;
                let q = |x, y, i: [f64; 2], o: [f64; 2]| BPt { p: [x, y], i, o };
                BPath {
                    pts: vec![
                        q(x + r, y, [-k, 0.], [0.; 2]), q(x + w - r, y, [0.; 2], [k, 0.]),
                        q(x + w, y + r, [0., -k], [0.; 2]), q(x + w, y + h - r, [0.; 2], [0., k]),
                        q(x + w - r, y + h, [k, 0.], [0.; 2]), q(x + r, y + h, [0.; 2], [-k, 0.]),
                        q(x, y + h - r, [0., k], [0.; 2]), q(x, y + r, [0.; 2], [0., -k]),
                    ],
                    closed: true,
                }
            }
        }
        "shape.ellipse" => {
            let (s, c) = (p.v2("size"), pos("position"));
            BPath::ellipse(c[0], c[1], s[0] / 2., s[1] / 2.)
        }
        "shape.star" => {
            let star = p.i("type") == 0;
            let n = p.n("points").clamp(3., 200.).round() as usize;
            let (c, rot) = (pos("position"), p.n("rotation") - 90.);
            let (ri, ro, qi, qo) = (p.n("inner"), p.n("outer"), p.n("inner_round") / 100., p.n("outer_round") / 100.);
            let m = if star { n * 2 } else { n };
            let pts = (0..m).map(|i| {
                let inner = star && i % 2 == 1;
                let (r, q) = if inner { (ri, qi) } else { (ro, qo) };
                let a = (rot + 360. * i as f64 / m as f64).to_radians();
                // Tangen sepanjang busur: 100% mendekati lingkaran.
                let h = r * q * (std::f64::consts::TAU / m as f64 / 4.).tan() * 4. / 3.;
                let t = [-a.sin() * h, a.cos() * h];
                BPt { p: [c[0] + a.cos() * r, c[1] + a.sin() * r], i: [-t[0], -t[1]], o: t }
            });
            BPath { pts: pts.collect(), closed: true }
        }
        "shape.path" => match p.get("path") { bm_core::Value::Path(b) => b, _ => return None },
        _ => return None,
    }])
}

struct Arc {
    segs: Vec<[[f64; 2]; 4]>,
    /// Panjang kumulatif per sub-langkah.
    cum: Vec<f64>,
}
const SUB: usize = 24;
impl Arc {
    fn new(p: &BPath) -> Arc {
        let segs = p.segments();
        let mut cum = vec![0.];
        for s in &segs {
            let mut a = s[0];
            for k in 1..=SUB {
                let b = cubic(s, k as f64 / SUB as f64);
                cum.push(cum[cum.len() - 1] + (b[0] - a[0]).hypot(b[1] - a[1]));
                a = b;
            }
        }
        Arc { segs, cum }
    }
    fn len(&self) -> f64 {
        *self.cum.last().unwrap_or(&0.)
    }
    fn locate(&self, d: f64) -> (usize, f64) {
        let i = self.cum.partition_point(|c| *c < d).clamp(1, self.cum.len() - 1);
        let f = ((d - self.cum[i - 1]) / (self.cum[i] - self.cum[i - 1]).max(1e-12)).clamp(0., 1.);
        let u = (i as f64 - 1. + f) / SUB as f64;
        let s = (u.floor() as usize).min(self.segs.len() - 1);
        (s, u - s as f64)
    }
    /// Potongan path antara jarak `a` dan `b`.
    fn cut(&self, a: f64, b: f64, out: &mut Vec<BPt>) {
        let ((s0, t0), (s1, t1)) = (self.locate(a), self.locate(b));
        for s in s0..=s1 {
            let (u, v) = (if s == s0 { t0 } else { 0. }, if s == s1 { t1 } else { 1. });
            if v - u < 1e-9 {
                continue;
            }
            let c = sub_cubic(&self.segs[s], u, v);
            let o = [c[1][0] - c[0][0], c[1][1] - c[0][1]];
            match out.last_mut() {
                Some(l) if (l.p[0] - c[0][0]).hypot(l.p[1] - c[0][1]) < 1e-4 => l.o = o,
                _ => out.push(BPt { p: c[0], i: [0.; 2], o }),
            }
            out.push(BPt { p: c[3], i: [c[2][0] - c[3][0], c[2][1] - c[3][1]], o: [0.; 2] });
        }
    }
}
fn sub_cubic(s: &[[f64; 2]; 4], u: f64, v: f64) -> [[f64; 2]; 4] {
    let l = |a: [f64; 2], b: [f64; 2], t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
    let split = |s: &[[f64; 2]; 4], t: f64| {
        let (a, b, c) = (l(s[0], s[1], t), l(s[1], s[2], t), l(s[2], s[3], t));
        let (d, e) = (l(a, b, t), l(b, c, t));
        let m = l(d, e, t);
        ([s[0], a, d, m], [m, e, c, s[3]])
    };
    let r = split(s, u).1;
    if u >= 1. { r } else { split(&r, (v - u) / (1. - u)).0 }
}
/// Trim Paths; pecahan 0..1 dengan offset melingkar.
pub fn trim(paths: &[BPath], start: f64, end: f64, off: f64, individually: bool) -> Vec<BPath> {
    let (s, e) = (start.min(end), start.max(end));
    if e - s >= 1. - 1e-9 {
        return paths.to_vec();
    }
    if e - s <= 1e-9 {
        return vec![];
    }
    let arcs: Vec<Arc> = paths.iter().map(Arc::new).collect();
    let mut out = vec![];
    let piece = |arc: &Arc, closed: bool, s: f64, e: f64, out: &mut Vec<BPath>| {
        let len = arc.len();
        if len < 1e-9 || e - s < 1e-9 {
            return;
        }
        let s0 = s.rem_euclid(1.);
        let e0 = s0 + (e - s);
        let mut pts = vec![];
        arc.cut(s0 * len, e0.min(1.) * len, &mut pts);
        if e0 > 1. + 1e-9 {
            if !closed {
                out.push(BPath { pts: std::mem::take(&mut pts), closed: false });
            }
            arc.cut(0., (e0 - 1.) * len, &mut pts);
        }
        out.push(BPath { pts, closed: false });
    };
    if !individually || arcs.len() == 1 {
        for (a, p) in arcs.iter().zip(paths) {
            piece(a, p.closed, s + off, e + off, &mut out);
        }
    } else {
        // Seluruh path dianggap satu garis panjang berurutan.
        let total: f64 = arcs.iter().map(|a| a.len()).sum();
        let s0 = (s + off).rem_euclid(1.);
        for (lo, hi) in [(s0, (s0 + e - s).min(1.)), (0., s0 + e - s - 1.)] {
            let mut at = 0.;
            for (a, p) in arcs.iter().zip(paths) {
                let l = a.len();
                let (x, y) = (((lo * total - at) / l).clamp(0., 1.), ((hi * total - at) / l).clamp(0., 1.));
                if y > x {
                    if y - x >= 1. - 1e-9 { out.push(p.clone()) } else { piece(a, false, x, y, &mut out) }
                }
                at += l;
            }
        }
    }
    out
}

/// Poligon dengan jarak titik mengikuti panjang kurva; segmen lurus tetap dua titik.
pub(crate) fn poly(p: &BPath) -> Vec<[f64; 2]> {
    let mut v: Vec<[f64; 2]> = vec![];
    for s in p.segments() {
        let d = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let n = if s[0] == s[1] && s[2] == s[3] { 1 } else { ((d(s[0], s[1]) + d(s[1], s[2]) + d(s[2], s[3])) / 2.5).ceil().clamp(8., 96.) as usize };
        v.extend((0..n).map(|k| cubic(&s, k as f64 / n as f64)));
    }
    if !p.closed {
        v.extend(p.pts.last().map(|q| q.p));
    }
    v.dedup_by(|a, b| (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6);
    v
}
fn from_shapes(v: Vec<Vec<Vec<[f64; 2]>>>) -> Vec<BPath> {
    v.into_iter().flatten().filter(|c| c.len() > 2).map(|c| BPath { pts: c.into_iter().map(|q| BPt::corner(q[0], q[1])).collect(), closed: true }).collect()
}
/// Merge Paths. `parts` = indeks awal tiap operan.
pub fn merge(paths: &[BPath], parts: &[usize], mode: usize) -> Vec<BPath> {
    use i_overlay::core::{fill_rule::FillRule as F, overlay_rule::OverlayRule as O};
    use i_overlay::float::single::SingleFloatOverlay;
    if mode == 0 || paths.is_empty() {
        return paths.to_vec();
    }
    let rule = [O::Union, O::Union, O::Difference, O::Intersect, O::Xor][mode.min(4)];
    let ends = parts.iter().skip(1).copied().chain([paths.len()]);
    let mut ops = parts.iter().zip(ends).map(|(a, b)| paths[*a..b].iter().map(poly).filter(|c| c.len() > 2).collect::<Vec<_>>()).filter(|o| !o.is_empty());
    let Some(first) = ops.next() else { return vec![] };
    // Tumpang tindih di dalam satu operan dibersihkan lebih dulu.
    let mut acc: Vec<Vec<Vec<[f64; 2]>>> = first.overlay(&Vec::<Vec<[f64; 2]>>::new(), O::Subject, F::NonZero);
    for o in ops {
        acc = acc.overlay(&o, rule, F::NonZero);
    }
    from_shapes(acc)
}
/// Offset Paths: positif melebar, negatif menyusut.
pub fn offset(paths: &[BPath], amount: f64, join: usize, miter: f64) -> Vec<BPath> {
    use i_overlay::core::{fill_rule::FillRule as F, overlay_rule::OverlayRule as O};
    use i_overlay::float::single::SingleFloatOverlay;
    use i_overlay::mesh::float::{outline::offset::OutlineOffset, style::{LineJoin as J, OutlineStyle}};
    if amount.abs() < 1e-3 {
        return paths.to_vec();
    }
    let j = match join { 0 => J::Miter(2. * (1. / miter.max(1.)).min(1.).asin()), 1 => J::Round(0.1), _ => J::Bevel };
    let closed: Vec<Vec<[f64; 2]>> = paths.iter().filter(|p| p.closed).map(poly).filter(|c| c.len() > 2).collect();
    let mut out = vec![];
    if !closed.is_empty() {
        let s: Vec<Vec<Vec<[f64; 2]>>> = closed.overlay(&Vec::<Vec<[f64; 2]>>::new(), O::Subject, F::NonZero);
        let mut st = OutlineStyle::new(amount);
        st.join = j;
        out = from_shapes(s.outline(&st));
    }
    // Path terbuka digeser sejajar.
    for p in paths.iter().filter(|p| !p.closed) {
        let v = poly(p);
        let nrm = |a: [f64; 2], b: [f64; 2]| { let l = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9); [(b[1] - a[1]) / l, -(b[0] - a[0]) / l] };
        let pts = (0..v.len()).filter(|_| v.len() > 1).map(|i| {
            let a = nrm(v[i.max(1) - 1], v[i.max(1)]);
            let b = nrm(v[i.min(v.len() - 2)], v[i.min(v.len() - 2) + 1]);
            let m = [a[0] + b[0], a[1] + b[1]];
            let k = (2. / (m[0] * m[0] + m[1] * m[1]).max(1e-6)).min(miter);
            BPt::corner(v[i][0] + m[0] * k * amount, v[i][1] + m[1] * k * amount)
        }).collect();
        out.push(BPath { pts, closed: false });
    }
    out
}
/// Round Corners: sudut antara dua tepi lurus diganti busur.
pub fn round(paths: &[BPath], r: f64) -> Vec<BPath> {
    paths.iter().map(|p| {
        let n = p.pts.len();
        if n < 3 || r < 1e-6 {
            return p.clone();
        }
        let mut pts = vec![];
        for i in 0..n {
            let q = p.pts[i];
            let end = !p.closed && (i == 0 || i == n - 1);
            if end || q.i != [0.; 2] || q.o != [0.; 2] {
                pts.push(q);
                continue;
            }
            let (a, b) = (p.pts[(i + n - 1) % n], p.pts[(i + 1) % n]);
            let cut = |o: &BPt| {
                let d = [o.p[0] - q.p[0], o.p[1] - q.p[1]];
                let l = d[0].hypot(d[1]).max(1e-9);
                let k = r.min(l / 2.);
                ([q.p[0] + d[0] / l * k, q.p[1] + d[1] / l * k], [-d[0] / l * k * KAPPA, -d[1] / l * k * KAPPA])
            };
            let ((pa, ta), (pb, tb)) = (cut(&a), cut(&b));
            pts.push(BPt { p: pa, i: [0.; 2], o: ta });
            pts.push(BPt { p: pb, i: tb, o: [0.; 2] });
        }
        BPath { pts, closed: p.closed }
    }).collect()
}

fn modify(p: &Params, paths: &mut Vec<BPath>) {
    match p.group.kind.as_str() {
        "shape.offset" => {
            let n = p.n("copies").clamp(1., 100.).round() as usize;
            *paths = if n > 1 { (0..n).flat_map(|i| offset(paths, p.n("amount") * (i as f64 + 1. + p.n("copy_offset")), p.i("join"), p.n("miter"))).collect() } else { offset(paths, p.n("amount"), p.i("join"), p.n("miter")) }
        }
        "shape.twist" => {
            let (a, c) = (p.n("angle").to_radians(), p.v2("center"));
            let far = paths.iter().flat_map(|b| &b.pts).map(|q| (q.p[0] - c[0]).hypot(q.p[1] - c[1])).fold(1e-6, f64::max);
            let f = |q: [f64; 2]| { let d = [q[0] - c[0], q[1] - c[1]]; let (s, k) = (a * (1. - d[0].hypot(d[1]) / far)).sin_cos(); [c[0] + d[0] * k - d[1] * s, c[1] + d[0] * s + d[1] * k] };
            for b in paths.iter_mut() { *b = BPath { pts: b.flatten(16).into_iter().map(|q| { let q = f(q); BPt::corner(q[0], q[1]) }).collect(), closed: b.closed } }
        }
        "shape.wigtf" => {
            let (sp, co, seed) = (p.n("speed"), p.n("corr") / 100., p.n("seed") as u32);
            let t = p.layer.local(p.t) * sp + p.n("tphase") / 360.;
            let (an, pos, sc, rot) = (p.v2("anchor"), p.v2("position"), p.v2("scale"), p.f("rotation"));
            for (k, b) in paths.iter_mut().enumerate() {
                // Correlation 100% = semua path bergerak bersama.
                let r = |n: u32| (noise3((k as f64 * (1. - co) * 3.7 + p.n("sphase") / 360.) as f32, n as f32 * 13.1, t as f32, seed) * 1.6).clamp(-1., 1.);
                let m = Transform::from_translate(-an[0] as f32, -an[1] as f32).post_scale(1. + sc[0] as f32 / 100. * r(1), 1. + sc[1] as f32 / 100. * r(2)).post_concat(Transform::from_rotate(rot * r(3))).post_translate(an[0] as f32 + pos[0] as f32 * r(4), an[1] as f32 + pos[1] as f32 * r(5));
                *b = xform(b, m);
            }
        }
        "shape.round" => *paths = round(paths, p.n("radius")),
        "shape.trim" => *paths = trim(paths, p.n("start") / 100., p.n("end") / 100., p.n("offset") / 360., p.i("mode") == 1),
        "shape.wiggle" => {
            let (sz, det, seed) = (p.n("size"), p.n("detail").clamp(1., 50.) as usize, p.n("seed") as u32);
            let z = (p.layer.local(p.t) * p.n("speed") + p.n("tphase") / 360.) as f32;
            // Correlation menyatukan gerak titik yang berdekatan.
            let (co, sph, smooth) = ((1. - p.f("corr") / 100.) * 2., p.f("sphase") / 360., p.i("points") == 1);
            for (k, b) in paths.iter_mut().enumerate() {
                let mut pts = b.flatten(det);
                if b.closed && pts.len() < 3 {
                    continue;
                }
                for (i, q) in pts.iter_mut().enumerate() {
                    q[0] += noise3(i as f32 * 1.7 * co + sph, k as f32 * 9.1, z, seed) as f64 * sz;
                    q[1] += noise3(i as f32 * 1.7 * co + sph + 50., k as f32 * 9.1, z, seed ^ 77) as f64 * sz;
                }
                *b = BPath { pts: pts.iter().map(|q| BPt::corner(q[0], q[1])).collect(), closed: b.closed };
                if smooth { bm_core::pathop::rotobezier(b) }
            }
        }
        "shape.zigzag" => {
            let (sz, n, sm) = (p.n("size"), p.n("ridges").clamp(0., 100.) as usize, p.b("smooth"));
            for b in paths.iter_mut() {
                let mut pts = vec![];
                let mut sign = 1.;
                for s in b.segments() {
                    for i in 0..=n {
                        let u = i as f64 / (n + 1) as f64;
                        let (a, c, d) = (cubic(&s, u), cubic(&s, (u - 0.01).max(0.)), cubic(&s, (u + 0.01).min(1.)));
                        let t = [d[0] - c[0], d[1] - c[1]];
                        let l = t[0].hypot(t[1]).max(1e-9);
                        let nrm = [-t[1] / l, t[0] / l];
                        let h = if sm { l / 0.02 / (n + 1) as f64 / 2.6 } else { 0. };
                        let tg = [t[0] / l * h, t[1] / l * h];
                        pts.push(BPt { p: [a[0] + nrm[0] * sz * sign, a[1] + nrm[1] * sz * sign], i: [-tg[0], -tg[1]], o: tg });
                        sign = -sign;
                    }
                }
                if !b.closed {
                    pts.extend(b.pts.last().copied());
                }
                b.pts = pts;
            }
        }
        "shape.pucker" => {
            let a = p.n("amount") / 100.;
            for b in paths.iter_mut() {
                let n = b.pts.len().max(1) as f64;
                let c = b.pts.iter().fold([0.; 2], |c, q| [c[0] + q.p[0] / n, c[1] + q.p[1] / n]);
                let f = |q: [f64; 2], k: f64| [q[0] + (c[0] - q[0]) * k, q[1] + (c[1] - q[1]) * k];
                for q in &mut b.pts {
                    let (i, o) = ([q.p[0] + q.i[0], q.p[1] + q.i[1]], [q.p[0] + q.o[0], q.p[1] + q.o[1]]);
                    let (np, ni, no) = (f(q.p, a), f(i, -a), f(o, -a));
                    *q = BPt { p: np, i: [ni[0] - np[0], ni[1] - np[1]], o: [no[0] - np[0], no[1] - np[1]] };
                }
            }
        }
        _ => {}
    }
}

/// Warna tengah gradien: "25% #ff8800, 60% #ffffff80". Bagian yang salah tulis dilewati.
pub fn parse_stops(s: &str) -> Vec<(f32, Px)> {
    s.split([',', ';']).filter_map(|x| {
        let (a, c) = x.trim().split_once(char::is_whitespace)?;
        let at = a.trim_end_matches('%').parse::<f32>().ok()? / 100.;
        let h = c.trim().strip_prefix('#').filter(|h| h.is_ascii() && (h.len() == 6 || h.len() == 8))?;
        let v = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok().map(|v| v as f32 / 255.);
        Some((at.clamp(0., 1.), [v(0)?, v(2)?, v(4)?, if h.len() == 8 { v(6)? } else { 1. }]))
    }).collect()
}
fn gradient(p: &Params) -> Paint {
    let f = |k: &str| p.v2(k).map(|v| v as f32);
    let mut stops = vec![(0., p.c("color1"))];
    stops.extend(parse_stops(p.get("stops").text()));
    stops.push((1., p.c("color2")));
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    Paint::Grad { radial: p.i("type") == 1, a: f("start"), b: f("end"), stops: std::sync::Arc::new(stops) }
}
/// Kemiringan `skew` derajat sepanjang sumbu `axis`.
pub fn lean2(skew: f32, axis: f32) -> Transform {
    if skew == 0. { return Transform::identity() }
    Transform::from_rotate(-axis).post_concat(Transform::from_row(1., 0., -skew.clamp(-85., 85.).to_radians().tan(), 1., 0., 0.)).post_concat(Transform::from_rotate(axis))
}
fn mode_of(p: &Params) -> bm_core::Blend { bm_core::Blend::ALL.get(p.i("blend")).map_or(bm_core::Blend::Normal, |b| b.0) }
pub fn tf2(p: &Params) -> Transform {
    let (a, o, s) = (p.v2("anchor"), p.v2("position"), p.v2("scale"));
    Transform::from_translate(-a[0] as f32, -a[1] as f32)
        .post_scale(s[0] as f32 / 100., s[1] as f32 / 100.)
        .post_concat(lean2(p.f("skew"), p.f("skew_axis")))
        .post_concat(Transform::from_rotate(p.f("rotation")))
        .post_translate(o[0] as f32, o[1] as f32)
}

fn walk(base: &Params, g: &Group) -> (Vec<BPath>, Vec<Draw>) {
    let (mut paths, mut draws): (Vec<BPath>, Vec<Draw>) = (vec![], vec![]);
    // Awal tiap operan Merge Paths: satu bentuk, atau satu grup dengan semua lubangnya.
    let mut parts: Vec<usize> = vec![];
    let mut own = (Transform::identity(), 1f32, bm_core::Blend::Normal);
    for n in &g.items {
        let Node::Group(c) = n else { continue };
        if !c.enabled {
            continue;
        }
        let p = Params { group: c, ..*base };
        match c.kind.as_str() {
            "shape.transform" => own = (tf2(&p), p.f("opacity") / 100., mode_of(&p)),
            "shape.group" => {
                let (a, b) = walk(base, c);
                parts.push(paths.len());
                paths.extend(a);
                draws.extend(b);
            }
            "shape.merge" => {
                paths = merge(&paths, &parts, p.i("mode"));
                parts = vec![0];
            }
            "shape.fill" | "shape.gfill" => {
                if let Some(path) = to_skia(&paths) {
                    let paint = if c.kind == "shape.fill" {
                        Paint::Solid(p.c("color"))
                    } else {
                        gradient(&p)
                    };
                    let rule = if p.i("rule") == 1 { FillRule::EvenOdd } else { FillRule::Winding };
                    draws.push(Draw { path, rule, t: Transform::identity(), paint, opacity: p.f("opacity") / 100., mode: mode_of(&p) });
                    if p.i("comp") == 1 { draws.rotate_right(1) }
                }
            }
            "shape.stroke" | "shape.gstroke" => {
                let w = p.f("width");
                if w > 0. {
                    if let Some(path) = to_skia(&paths) {
                        let (d, gap) = (p.f("dash"), p.f("gap"));
                        let st = Stroke {
                            width: w,
                            miter_limit: p.f("miter").max(1.),
                            line_cap: [LineCap::Butt, LineCap::Round, LineCap::Square][p.i("cap").min(2)],
                            line_join: [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel][p.i("join").min(2)],
                            dash: if d > 0. { let mut v = vec![d, gap.max(0.01)]; for (a, b) in [("dash2", "gap2"), ("dash3", "gap3")] { if p.f(a) > 0. || p.f(b) > 0. { v.extend([p.f(a).max(0.01), p.f(b).max(0.01)]) } } StrokeDash::new(v, p.f("dash_offset")) } else { None },
                        };
                        let shaped = Shaped::of(&p);
                        if let Some(path) = match &shaped { Some(k) => k.build(&paths, &st), None => stroke(&path, &st) } {
                            let paint = if c.kind == "shape.stroke" { Paint::Solid(p.c("color")) } else { gradient(&p) };
                            draws.push(Draw { path, rule: FillRule::Winding, t: Transform::identity(), paint, opacity: p.f("opacity") / 100., mode: mode_of(&p) });
                            if p.i("comp") == 1 { draws.rotate_right(1) }
                        }
                    }
                }
            }
            "shape.repeater" => {
                let n = p.n("copies").clamp(0., 500.);
                let (off, a, pos, sc, rot) = (p.n("offset"), p.v2("anchor"), p.v2("position"), p.v2("scale"), p.n("rotation"));
                let (o0, o1) = (p.f("start_opacity") / 100., p.f("end_opacity") / 100.);
                let (sp, sd) = (std::mem::take(&mut paths), std::mem::take(&mut draws));
                let mut v: Vec<usize> = (0..n.ceil() as usize).collect();
                // Composite Above: salinan berikutnya di depan yang sebelumnya.
                if p.i("comp") == 1 { v.reverse() }
                for i in v {
                    let k = i as f64 + off;
                    let t = Transform::from_translate(-a[0] as f32, -a[1] as f32)
                        .post_scale((sc[0] / 100.).abs().powf(k) as f32, (sc[1] / 100.).abs().powf(k) as f32)
                        .post_concat(Transform::from_rotate((rot * k) as f32))
                        .post_translate((a[0] + pos[0] * k) as f32, (a[1] + pos[1] * k) as f32);
                    // Jumlah pecahan memudarkan salinan terakhir.
                    let frac = (n - i as f64).min(1.) as f32;
                    let o = (o0 + (o1 - o0) * if n > 1. { i as f32 / (n as f32 - 1.) } else { 0. }) * frac;
                    paths.extend(sp.iter().map(|q| xform(q, t)));
                    draws.extend(sd.iter().map(|d| Draw { t: d.t.post_concat(t), opacity: d.opacity * o, ..d.clone() }));
                }
            }
            _ => match shape_paths(&p) {
                Some(v) => {
                    parts.push(paths.len());
                    paths.extend(v);
                }
                None => {
                    let n = paths.len();
                    modify(&p, &mut paths);
                    if paths.len() != n {
                        parts = (0..paths.len()).collect();
                    }
                }
            },
        }
    }
    for p in &mut paths {
        *p = xform(p, own.0);
    }
    for d in &mut draws {
        d.t = d.t.post_concat(own.0);
        d.opacity *= own.1;
        if own.2 != bm_core::Blend::Normal && d.mode == bm_core::Blend::Normal { d.mode = own.2 }
    }
    (paths, draws)
}
/// Stroke Taper dan Stroke Wave: lebar garis berubah di sepanjang path.
struct Shaped { len: [f32; 2], wid: [f32; 2], ease: [f32; 2], px: bool, amp: f32, cycles: f32, wave_px: bool, phase: f32, dash: Vec<f32>, dash_off: f32 }
impl Shaped {
    fn of(p: &Params) -> Option<Shaped> {
        let f = |k: &str| p.f(k);
        let (len, amp) = ([f("t_start"), f("t_end")], f("w_amount") / 100.);
        if len == [0.; 2] && amp == 0. { return None }
        let px = p.i("t_units") == 1;
        Some(Shaped { len: if px { len } else { len.map(|v| v / 100.) }, wid: [f("t_sw") / 100., f("t_ew") / 100.], ease: [f("t_se") / 100., f("t_ee") / 100.], px, amp, cycles: f("w_len").max(0.1), wave_px: p.i("w_units") == 0, phase: f("w_phase") / 360., dash: [("dash", "gap"), ("dash2", "gap2"), ("dash3", "gap3")].iter().filter(|(a, _)| f(a) > 0.).flat_map(|(a, b)| [f(a), f(b).max(0.01)]).collect(), dash_off: f("dash_offset") })
    }
    fn width(&self, d: f32, all: f32) -> f32 {
        let mut k = 1f32;
        for i in 0..2 {
            let l = if self.px { self.len[i] } else { self.len[i] * all };
            let x = if i == 0 { d } else { all - d };
            if l > 1e-3 && x < l { let u = (x / l).clamp(0., 1.); let u = u + (u * u * (3. - 2. * u) - u) * self.ease[i]; k = k.min(self.wid[i] + (1. - self.wid[i]) * u) }
        }
        if self.amp > 0. { let c = if self.wave_px { d / self.cycles } else { d / all.max(1e-3) * self.cycles }; k *= 1. - self.amp * (0.5 - 0.5 * ((c + self.phase) * std::f32::consts::TAU).cos()) }
        k.max(0.)
    }
    fn build(&self, paths: &[BPath], st: &Stroke) -> Option<Path> {
        let mut o = PathBuilder::new();
        for b in paths {
            let mut v = poly(b);
            if b.closed { if let Some(q) = v.first().copied() { v.push(q) } }
            if v.len() < 2 { continue }
            let mut at = vec![0f32];
            for w in v.windows(2) { at.push(at[at.len() - 1] + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) as f32) }
            let all = at[at.len() - 1];
            // Langkah cukup rapat untuk mengikuti perubahan lebarnya.
            let step = (st.width * 0.35).clamp(1., 6.).min(if self.amp > 0. && self.wave_px { self.cycles / 10. } else if self.amp > 0. { all / self.cycles / 10. } else { 6. }).max(all / 4000.).max(0.25);
            let n = (all / step).ceil().max(2.) as usize;
            let pt = |d: f32| { let i = at.partition_point(|x| *x < d).clamp(1, at.len() - 1); let f = ((d - at[i - 1]) / (at[i] - at[i - 1]).max(1e-6)) as f64; [(v[i - 1][0] + (v[i][0] - v[i - 1][0]) * f) as f32, (v[i - 1][1] + (v[i][1] - v[i - 1][1]) * f) as f32] };
            let dash = st.dash.is_some();
            let (pat, off) = (&self.dash, self.dash_off);
            let sum: f32 = pat.iter().sum();
            let on = |d: f32| { if !dash || sum <= 0. { return true } let mut x = (d + off).rem_euclid(sum); for (i, l) in pat.iter().enumerate() { if x < *l { return i % 2 == 0 } x -= l } true };
            let q: Vec<([f32; 2], f32, bool)> = (0..=n).map(|i| { let d = all * i as f32 / n as f32; (pt(d), self.width(d, all) * st.width / 2., on(d)) }).collect();
            for (i, w) in q.windows(2).enumerate() {
                let ((a, ra, oa), (z, rz, oz)) = (w[0], w[1]);
                if !oa || !oz { continue }
                let (dx, dy) = (z[0] - a[0], z[1] - a[1]);
                let l = dx.hypot(dy);
                if l < 1e-6 { continue }
                let (nx, ny) = (-dy / l, dx / l);
                o.move_to(a[0] + nx * ra, a[1] + ny * ra);
                o.line_to(a[0] - nx * ra, a[1] - ny * ra);
                o.line_to(z[0] - nx * rz, z[1] - ny * rz);
                o.line_to(z[0] + nx * rz, z[1] + ny * rz);
                o.close();
                // Sambungan bulat; ujung rata tidak diberi bulatan.
                let end = !b.closed && i == 0;
                if ra > 0.15 && (!end || st.line_cap == LineCap::Round) { o.push_circle(a[0], a[1], ra) }
                if i + 2 == q.len() && rz > 0.15 && !b.closed && st.line_cap == LineCap::Round { o.push_circle(z[0], z[1], rz) }
            }
        }
        o.finish()
    }
}
pub fn stroke(path: &Path, st: &Stroke) -> Option<Path> {
    match &st.dash {
        Some(d) => path.dash(d, 1.)?.stroke(&Stroke { dash: None, ..st.clone() }, 2.),
        None => path.stroke(st, 2.),
    }
}
/// Semua isian sebuah shape layer, urutan bawah → atas.
pub fn shape_draws(p: &Params) -> Vec<Draw> {
    let mut d = walk(p, p.group).1;
    d.reverse();
    d
}
pub fn bounds(draws: &[Draw]) -> Option<Rect> {
    draws.iter().filter_map(|d| d.path.bounds().transform(d.t)).reduce(|a, b| Rect::from_ltrb(a.left().min(b.left()), a.top().min(b.top()), a.right().max(b.right()), a.bottom().max(b.bottom())).unwrap_or(a))
}
/// Batas piksel buffer vektor supaya satu layer raksasa tidak menghabiskan memori.
pub const MAX_SIDE: f32 = 8192.;

pub fn raster(draws: &[Draw], mut scale: f32) -> Option<Buf> {
    let b = bounds(draws)?;
    scale = scale.min(MAX_SIDE / b.width().max(b.height()).max(1.));
    let (x0, y0) = ((b.left() * scale).floor() as i32 - 1, (b.top() * scale).floor() as i32 - 1);
    let (w, h) = ((b.right() * scale).ceil() as i32 + 1 - x0, (b.bottom() * scale).ceil() as i32 + 1 - y0);
    let mut out = Buf::at(w.max(1) as usize, h.max(1) as usize, x0, y0, scale);
    for d in draws {
        paint(&mut out, d);
    }
    Some(out)
}
pub fn paint(out: &mut Buf, d: &Draw) {
    if d.opacity <= 0. {
        return;
    }
    let t = d.t.post_scale(out.scale, out.scale);
    let clip = [out.ox, out.oy, out.ox + out.w as i32, out.oy + out.h as i32];
    let Some((x, y, m)) = coverage(&d.path, d.rule, t, Some(clip)) else { return };
    let inv = t.invert().unwrap_or_default();
    let (mw, data, ow) = (m.width() as usize, m.data(), out.w);
    let (dx, dy) = ((x - out.ox) as usize, (y - out.oy) as usize);
    let (o, ox) = (d.opacity, x);
    out.px.par_chunks_mut(ow).skip(dy).take(m.height() as usize).enumerate().for_each(|(j, row)| {
        for (i, p) in row[dx..dx + mw].iter_mut().enumerate() {
            let c = data[j * mw + i];
            if c == 0 {
                continue;
            }
            let k = c as f32 / 255. * o;
            let s = match &d.paint {
                Paint::Solid(c) => premul(*c, k),
                Paint::Grad { radial, a, b, stops } => {
                    let (px, py) = ((ox + i as i32) as f32 + 0.5, (y + j as i32) as f32 + 0.5);
                    let q = [inv.sx * px + inv.kx * py + inv.tx, inv.ky * px + inv.sy * py + inv.ty];
                    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
                    let l2 = (u[0] * u[0] + u[1] * u[1]).max(1e-9);
                    let f = if *radial { (v[0] * v[0] + v[1] * v[1]).sqrt() / l2.sqrt() } else { (u[0] * v[0] + u[1] * v[1]) / l2 };
                    let i = stops.partition_point(|s| s.0 <= f);
                    let c = if i == 0 { stops[0].1 } else if i == stops.len() { stops[i - 1].1 } else {
                        let (p, q) = (&stops[i - 1], &stops[i]);
                        crate::buf::mix(p.1, q.1, (f - p.0) / (q.0 - p.0).max(1e-6))
                    };
                    premul(c, k)
                }
            };
            *p = if d.mode == bm_core::Blend::Normal { over(s, *p) } else { crate::blend::blend(d.mode, *p, s, 0.5) };
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn area(p: &[BPath]) -> f64 {
        p.iter().map(|p| { let v = poly(p); (0..v.len()).map(|i| { let (a, b) = (v[i], v[(i + 1) % v.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>() / 2. }).sum::<f64>().abs()
    }
    #[test]
    fn gradient_stops_text() {
        let v = parse_stops("25% #ff0000, 60 #00ff0080; salah, 70% #12");
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].0, v[0].1), (0.25, [1., 0., 0., 1.]));
        assert!((v[1].1[3] - 0.502).abs() < 0.01);
    }
    #[test]
    fn merge_modes_have_exact_areas() {
        // Dua kotak 100x100 yang bertumpuk 50x100.
        let p = [BPath::rect(0., 0., 100., 100.), BPath::rect(50., 0., 100., 100.)];
        for (m, want) in [(1, 15_000.), (2, 5_000.), (3, 5_000.), (4, 10_000.)] {
            let a = area(&merge(&p, &[0, 1], m));
            assert!((a - want).abs() < 1., "mode {m}: {a}");
        }
        // Lubang di dalam operan tetap lubang, dan lingkaran tetap bulat.
        let mut hole = BPath::ellipse(50., 50., 20., 20.);
        hole.pts.reverse();
        hole.pts.iter_mut().for_each(|q| std::mem::swap(&mut q.i, &mut q.o));
        let a = area(&merge(&[p[0].clone(), hole, BPath::rect(300., 0., 10., 10.)], &[0, 2], 1));
        assert!((a - (10_000. - std::f64::consts::PI * 400. + 100.)).abs() < 3., "{a}");
        assert!(merge(&p, &[0, 1], 0).len() == 2 && merge(&[], &[], 2).is_empty());
    }
    #[test]
    fn offset_grows_shrinks_and_vanishes() {
        let p = [BPath::rect(0., 0., 100., 100.)];
        assert!((area(&offset(&p, 10., 0, 4.)) - 14_400.).abs() < 1.);
        assert!((area(&offset(&p, 10., 1, 4.)) - (14_400. - 400. + std::f64::consts::PI * 100.)).abs() < 3.);
        assert!((area(&offset(&p, -10., 0, 4.)) - 6_400.).abs() < 1.);
        assert!(offset(&p, -60., 0, 4.).is_empty());
        let l = BPath { pts: vec![BPt::corner(0., 0.), BPt::corner(100., 0.)], closed: false };
        assert_eq!(offset(&[l], 5., 0, 4.)[0].pts[1].p, [100., -5.]);
    }
    #[test]
    fn round_corners_keep_edges() {
        let r = round(&[BPath::rect(0., 0., 100., 100.)], 20.);
        assert_eq!(r[0].pts.len(), 8);
        assert!((area(&r) - (10_000. - (4. - std::f64::consts::PI) * 400.)).abs() < 5.);
        assert!((area(&round(&[BPath::rect(0., 0., 100., 100.)], 500.)) - std::f64::consts::PI * 2_500.).abs() < 5.);
    }
    #[test]
    fn trim_lengths() {
        let c = BPath::ellipse(0., 0., 100., 100.);
        let full = Arc::new(&c).len();
        for (s, e, o) in [(0., 0.5, 0.), (0.2, 0.9, 0.4), (0., 0.25, 0.9)] {
            let l: f64 = trim(std::slice::from_ref(&c), s, e, o, false).iter().map(|p| Arc::new(p).len()).sum();
            assert!((l / full - (e - s)).abs() < 0.002, "{s} {e} {o}: {}", l / full);
        }
        assert!(trim(&[c], 0.3, 0.3, 0., false).is_empty());
    }
    #[test]
    fn trim_individually_covers_paths_in_order() {
        let v = vec![BPath::rect(0., 0., 10., 10.), BPath::rect(50., 0., 10., 10.)];
        let r = trim(&v, 0., 0.5, 0., true);
        assert_eq!(r.len(), 1);
        assert!(r[0].closed);
    }
}
