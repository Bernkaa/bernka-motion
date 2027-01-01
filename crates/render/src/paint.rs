//! Efek Paint: coretan Brush, Eraser, dan Clone Stamp yang tetap bisa diubah dan dianimasikan.
use crate::buf::*;
use crate::fx::{at_time, Ctx};
use crate::Buf;
use bm_core::eval::Params;
use bm_core::{BPath, Value};
use rayon::prelude::*;

/// Cakupan kuas sepanjang `pts` (piksel buffer) dalam kotak yang tersentuh: (x, y, lebar, nilai).
fn cover(b: &Buf, pts: &[[f32; 2]], r: f32, hard: f32) -> Option<(usize, usize, usize, Vec<f32>)> {
    let f = |k: usize, max: bool| pts.iter().map(|q| q[k]).fold(if max { f32::MIN } else { f32::MAX }, |a, b| if max { a.max(b) } else { a.min(b) });
    let (x0, y0) = ((f(0, false) - r - 1.).max(0.) as usize, (f(1, false) - r - 1.).max(0.) as usize);
    let (x1, y1) = (((f(0, true) + r + 2.).max(0.) as usize).min(b.w), ((f(1, true) + r + 2.).max(0.) as usize).min(b.h));
    if x0 >= x1 || y0 >= y1 { return None }
    let w = x1 - x0;
    let mut m = vec![0f32; w * (y1 - y0)];
    let in_ = (r * hard.clamp(0., 1.)).min(r - 0.7).max(0.);
    m.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
        let py = (y0 + j) as f32 + 0.5;
        // Jarak kuadrat terdekat per piksel baris ini.
        row.fill(f32::MAX);
        let mut seg = |a: [f32; 2], c: [f32; 2]| {
            if py < a[1].min(c[1]) - r - 1. || py > a[1].max(c[1]) + r + 1. { return }
            let (dx, dy) = (c[0] - a[0], c[1] - a[1]);
            let l = (dx * dx + dy * dy).max(1e-9);
            let (i0, i1) = (((a[0].min(c[0]) - r - 1. - x0 as f32).max(0.)) as usize, ((a[0].max(c[0]) + r + 2. - x0 as f32).max(0.) as usize).min(w));
            for (i, v) in row.iter_mut().enumerate().take(i1).skip(i0) {
                let px = (x0 + i) as f32 + 0.5;
                let t = (((px - a[0]) * dx + (py - a[1]) * dy) / l).clamp(0., 1.);
                let (ex, ey) = (px - a[0] - dx * t, py - a[1] - dy * t);
                *v = v.min(ex * ex + ey * ey);
            }
        };
        if pts.len() == 1 { seg(pts[0], pts[0]) } else { for q in pts.windows(2) { seg(q[0], q[1]) } }
        for v in row { *v = if *v == f32::MAX { 0. } else { 1. - smooth(in_, r.max(0.5) + 0.3, v.sqrt()) } }
    });
    Some((x0, y0, w, m))
}
pub fn apply(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let lt = cx.layer.local(cx.t);
    let mut src = b.clone();
    if p.b("trans") { b = b.like() }
    for g in p.group.groups().filter(|g| g.kind == "paint.stroke" && g.enabled) {
        let q = Params { group: g, ..*p };
        let (from, dur) = (q.n("from"), q.n("dur"));
        if lt < from - 1e-4 || dur > 0. && lt >= from + dur - 1e-4 { continue }
        let Value::Path(path) = q.get("path") else { continue };
        let (o, k, a) = (q.v2("position"), q.n("scale") / 100., q.n("rotation").to_radians());
        // Skala dan putaran berpusat di titik pertama coretan.
        let c = path.pts.first().map_or([0.; 2], |q| q.p);
        let (sn, cs) = a.sin_cos();
        let m = |v: [f64; 2]| [(v[0] * cs - v[1] * sn) * k, (v[0] * sn + v[1] * cs) * k];
        let path = BPath { closed: path.closed, pts: path.pts.iter().map(|q| { let e = m([q.p[0] - c[0], q.p[1] - c[1]]); bm_core::BPt { p: [c[0] + e[0] + o[0], c[1] + e[1] + o[1]], i: m(q.i), o: m(q.o) } }).collect() };
        let (st, en) = (q.n("start"), q.n("end"));
        if en <= st { continue }
        let parts = if path.pts.len() > 1 && (st > 0. || en < 100.) { crate::vector::trim(&[path], st / 100., en / 100., 0., false) } else { vec![path] };
        let (r, hard, op, mode) = ((q.f("size") * s * k as f32 / 2.).max(0.3), q.f("hard") / 100., (q.f("opacity") / 100.).clamp(0., 1.), q.i("mode"));
        let clone = if mode == 2 {
            let d = q.n("shift");
            if d.abs() > 1e-6 { match at_time(cx, if q.b("lock") { cx.layer.to_comp(d) } else { cx.t + d }, s) { Some(e) => Some(e), None => continue } } else { None }
        } else { None };
        let off = q.v2("offset").map(|v| v as f32 * s);
        let col = q.c("color");
        for path in parts {
            let pts: Vec<[f32; 2]> = if path.pts.len() == 1 { vec![b.to_px(path.pts[0].p)] } else { crate::vector::poly(&path).iter().map(|q| b.to_px(*q)).collect() };
            if pts.iter().any(|q| !q[0].is_finite() || !q[1].is_finite()) { continue }
            let Some((x0, y0, w, m)) = cover(&b, &pts, r, hard) else { continue };
            // Clone membaca gambar sebelum coretan ini, termasuk coretan sebelumnya.
            let from = if mode == 2 { clone.as_ref().unwrap_or(&src) } else { &src };
            let (ex, ey) = (b.ox - from.ox, b.oy - from.oy);
            let bw = b.w;
            b.px.par_chunks_mut(bw).enumerate().skip(y0).take(m.len() / w).for_each(|(y, row)| {
                for (i, v) in m[(y - y0) * w..(y - y0 + 1) * w].iter().enumerate().filter(|v| *v.1 > 0.) {
                    let x = x0 + i;
                    let a = v * op;
                    row[x] = match mode { 0 => over(premul([col[0], col[1], col[2], 1.], a), row[x]), 1 => mul(row[x], 1. - a), _ => mix(row[x], from.sample((x as i32 + ex) as f32 + 0.5 + off[0], (y as i32 + ey) as f32 + 0.5 + off[1]), a) };
                }
            });
        }
        if g.prop("mode").is_some() && !p.b("trans") { src.px.copy_from_slice(&b.px) }
    }
    b
}
