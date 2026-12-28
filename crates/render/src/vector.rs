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
    /// radial, titik awal, titik akhir, warna, transform balik ke ruang gradien
    Grad { radial: bool, a: [f32; 2], b: [f32; 2], c0: Px, c1: Px },
}
/// Satu isian siap raster; `t` memetakan ruang path ke ruang layer.
#[derive(Clone)]
pub struct Draw {
    pub path: Path,
    pub rule: FillRule,
    pub t: Transform,
    pub paint: Paint,
    pub opacity: f32,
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

fn modify(p: &Params, paths: &mut Vec<BPath>) {
    match p.group.kind.as_str() {
        "shape.trim" => *paths = trim(paths, p.n("start") / 100., p.n("end") / 100., p.n("offset") / 360., p.i("mode") == 1),
        "shape.wiggle" => {
            let (sz, det, seed) = (p.n("size"), p.n("detail").clamp(1., 50.) as usize, p.n("seed") as u32);
            let z = (p.layer.local(p.t) * p.n("speed")) as f32;
            for (k, b) in paths.iter_mut().enumerate() {
                let mut pts = b.flatten(det);
                if b.closed && pts.len() < 3 {
                    continue;
                }
                for (i, q) in pts.iter_mut().enumerate() {
                    q[0] += noise3(i as f32 * 1.7, k as f32 * 9.1, z, seed) as f64 * sz;
                    q[1] += noise3(i as f32 * 1.7 + 50., k as f32 * 9.1, z, seed ^ 77) as f64 * sz;
                }
                *b = BPath { pts: pts.iter().map(|q| BPt::corner(q[0], q[1])).collect(), closed: b.closed };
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

pub fn tf2(p: &Params) -> Transform {
    let (a, o, s) = (p.v2("anchor"), p.v2("position"), p.v2("scale"));
    Transform::from_translate(-a[0] as f32, -a[1] as f32)
        .post_scale(s[0] as f32 / 100., s[1] as f32 / 100.)
        .post_concat(Transform::from_rotate(p.f("rotation")))
        .post_translate(o[0] as f32, o[1] as f32)
}

fn walk(base: &Params, g: &Group) -> (Vec<BPath>, Vec<Draw>) {
    let (mut paths, mut draws): (Vec<BPath>, Vec<Draw>) = (vec![], vec![]);
    let mut own = (Transform::identity(), 1f32);
    for n in &g.items {
        let Node::Group(c) = n else { continue };
        if !c.enabled {
            continue;
        }
        let p = Params { group: c, ..*base };
        match c.kind.as_str() {
            "shape.transform" => own = (tf2(&p), p.f("opacity") / 100.),
            "shape.group" => {
                let (a, b) = walk(base, c);
                paths.extend(a);
                draws.extend(b);
            }
            "shape.fill" | "shape.gfill" => {
                if let Some(path) = to_skia(&paths) {
                    let paint = if c.kind == "shape.fill" {
                        Paint::Solid(p.c("color"))
                    } else {
                        let f = |k: &str| p.v2(k).map(|v| v as f32);
                        Paint::Grad { radial: p.i("type") == 1, a: f("start"), b: f("end"), c0: p.c("color1"), c1: p.c("color2") }
                    };
                    let rule = if c.kind == "shape.fill" && p.i("rule") == 1 { FillRule::EvenOdd } else { FillRule::Winding };
                    draws.push(Draw { path, rule, t: Transform::identity(), paint, opacity: p.f("opacity") / 100. });
                }
            }
            "shape.stroke" => {
                let w = p.f("width");
                if w > 0. {
                    if let Some(path) = to_skia(&paths) {
                        let (d, gap) = (p.f("dash"), p.f("gap"));
                        let st = Stroke {
                            width: w,
                            miter_limit: 4.,
                            line_cap: [LineCap::Butt, LineCap::Round, LineCap::Square][p.i("cap").min(2)],
                            line_join: [LineJoin::Miter, LineJoin::Round, LineJoin::Bevel][p.i("join").min(2)],
                            dash: if d > 0. { StrokeDash::new(vec![d, gap.max(0.01)], p.f("dash_offset")) } else { None },
                        };
                        if let Some(path) = stroke(&path, &st) {
                            draws.push(Draw { path, rule: FillRule::Winding, t: Transform::identity(), paint: Paint::Solid(p.c("color")), opacity: p.f("opacity") / 100. });
                        }
                    }
                }
            }
            "shape.repeater" => {
                let n = p.n("copies").clamp(0., 500.);
                let (off, a, pos, sc, rot) = (p.n("offset"), p.v2("anchor"), p.v2("position"), p.v2("scale"), p.n("rotation"));
                let (o0, o1) = (p.f("start_opacity") / 100., p.f("end_opacity") / 100.);
                let (sp, sd) = (std::mem::take(&mut paths), std::mem::take(&mut draws));
                for i in 0..n.ceil() as usize {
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
            _ => match shape_paths(&p) { Some(v) => paths.extend(v), None => modify(&p, &mut paths) },
        }
    }
    for p in &mut paths {
        *p = xform(p, own.0);
    }
    for d in &mut draws {
        d.t = d.t.post_concat(own.0);
        d.opacity *= own.1;
    }
    (paths, draws)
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
                Paint::Grad { radial, a, b, c0, c1 } => {
                    let (px, py) = ((ox + i as i32) as f32 + 0.5, (y + j as i32) as f32 + 0.5);
                    let q = [inv.sx * px + inv.kx * py + inv.tx, inv.ky * px + inv.sy * py + inv.ty];
                    let (u, v) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[1] - a[1]]);
                    let l2 = (u[0] * u[0] + u[1] * u[1]).max(1e-9);
                    let f = if *radial { (v[0] * v[0] + v[1] * v[1]).sqrt() / l2.sqrt() } else { (u[0] * v[0] + u[1] * v[1]) / l2 };
                    premul(crate::buf::mix(*c0, *c1, f.clamp(0., 1.)), k)
                }
            };
            *p = over(s, *p);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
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
