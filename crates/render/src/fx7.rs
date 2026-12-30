//! Garis, permukaan, cahaya, dan langit di ruang kamera komposisi.
use crate::buf::*;
use crate::fx::{other, Ctx};
use crate::fx2::mask_offset;
use crate::fx3::{canvas, fbm, light, lines};
use crate::fx4::Eye;
use crate::fx5::rgb;
use crate::Buf;
use bm_core::eval::{camera_view, Params};
use bm_core::noise::{noise3, rnd};
use bm_core::{BPath, Value};
use glam::{DVec3, EulerRot, Mat3, Vec3};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};

pub fn time_dependent(k: &str) -> bool {
    // Semuanya bergantung pada kamera atau cahaya komposisi.
    matches!(k, "fx.stroke3d" | "fx.surface" | "fx.lux" | "fx.horizon")
}
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    match p.group.kind.as_str() {
        "fx.stroke3d" => stroke3d(b, p, cx),
        "fx.surface" => surface(b, p, cx),
        "fx.lux" => lux(b, p, cx),
        "fx.horizon" => horizon(b, p, cx),
        _ => crate::fx8::apply(b, p, cx),
    }
}
fn turn(p: &Params, k: [&str; 3]) -> Mat3 {
    let [x, y, z] = k.map(|k| p.f(k).to_radians());
    Mat3::from_euler(EulerRot::XYZ, x, y, z)
}
/// Titik-titik mask layer ini dalam piksel layer, dengan jarak merata.
pub(crate) fn mask_points(p: &Params, cx: &Ctx, step: f32) -> Vec<(Vec<[f32; 2]>, bool)> {
    let off = mask_offset(cx);
    cx.layer.masks().filter(|g| g.enabled).filter_map(|g| {
        let Value::Path(x) = (Params { group: g, ..*p }).get("path") else { return None };
        let v = even(&x, step, off);
        (v.len() > 1).then_some((v, x.closed))
    }).collect()
}
fn even(x: &BPath, step: f32, off: [f64; 2]) -> Vec<[f32; 2]> {
    let mut f: Vec<[f32; 2]> = x.flatten(24).iter().map(|q| [(q[0] + off[0]) as f32, (q[1] + off[1]) as f32]).collect();
    if x.closed { if let Some(a) = f.first().copied() { f.push(a) } }
    let total: f32 = f.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
    if total < 0.5 { return vec![] }
    let n = ((total / step.max(0.5)).ceil() as usize).clamp(8, 1500);
    let (mut o, mut i, mut acc) = (vec![], 0, 0.);
    for k in 0..=n {
        let d = total * k as f32 / n as f32;
        while i + 2 < f.len() { let l = (f[i + 1][0] - f[i][0]).hypot(f[i + 1][1] - f[i][1]); if acc + l >= d { break } acc += l; i += 1 }
        let l = (f[i + 1][0] - f[i][0]).hypot(f[i + 1][1] - f[i][1]).max(1e-6);
        let u = ((d - acc) / l).clamp(0., 1.);
        o.push([lerp(f[i][0], f[i + 1][0], u), lerp(f[i][1], f[i + 1][1], u)]);
    }
    o
}
fn stroke3d(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let b = canvas(b, cx);
    let base = if p.b("over") { b.clone() } else { b.like() };
    let mut paths = mask_points(p, cx, 5.);
    // Tanpa mask: lingkaran, supaya efeknya langsung terlihat.
    if paths.is_empty() { let r = cx.size[0].min(cx.size[1]) * 0.32; paths.push((even(&BPath::ellipse(cx.size[0] / 2., cx.size[1] / 2., r, r), 5., [0.; 2]), true)) }
    let k = |s: &str| p.f(s) / 100.;
    let (c1, c2, w, op) = (p.c("color"), p.c("color2"), p.f("width") / 2., k("opacity"));
    let (a, z, off, lp) = (k("start").min(k("end")), k("start").max(k("end")), p.f("offset") / 360., p.b("loop"));
    if z <= a || w <= 0. || op <= 0. { return base }
    let (t1, t2, bend) = (k("taper"), k("taper2"), p.f("bend").to_radians());
    let mid = Vec3::new(cx.size[0] as f32 / 2., cx.size[1] as f32 / 2., 0.);
    let (m, mv) = (turn(p, ["rx", "ry", "rz"]), Vec3::from(p.get("pos").v3().map(|v| v as f32)));
    let (n, rp, rm, rs, ro) = (p.i("copies").min(60), Vec3::from(p.get("r_pos").v3().map(|v| v as f32)), turn(p, ["r_rx", "r_ry", "r_rz"]), k("r_scale"), k("r_op"));
    let eye = Eye::new(cx, p.b("camera"), b.scale, [b.ox, b.oy]);
    let hw = cx.size[0] as f32 / 2.;
    let mut inst = vec![];
    let (mut q, mut at, mut sc, mut al) = (Mat3::IDENTITY, Vec3::ZERO, 1f32, 1f32);
    for _ in 0..=n { inst.push((q, at, sc, al)); at += q * rp * sc; q *= rm; sc *= rs; al *= ro; if al < 0.004 || sc < 1e-3 { break } }
    let mut out = b.like();
    for (q, at, sc, al) in inst.into_iter().rev() {
        let mut ln = vec![];
        for (v, _) in &paths {
            let c = v.len() - 1;
            let pt = |i: usize| {
                let mut e = Vec3::new(v[i][0], v[i][1], 0.) - mid;
                // Lengkung: lintasan digulung pada tabung tegak.
                if bend.abs() > 1e-3 { let r = hw / bend; let t = e.x / r; e = Vec3::new(t.sin() * r, e.y, (1. - t.cos()) * r) }
                let e = q * (m * e * sc) + at + mv + mid;
                eye.see(e)
            };
            let s: Vec<_> = (0..=c).map(pt).collect();
            let span = (z - a).max(1e-4);
            for i in 0..c {
                let u = (i as f32 + 0.5) / c as f32;
                let mut g = u - off;
                if lp { g = (g - a).rem_euclid(1.) + a }
                if g < a || g > z { continue }
                let f = (g - a) / span;
                let r = w * if t1 > 0. { (f / t1).min(1.) } else { 1. } * if t2 > 0. { ((1. - f) / t2).min(1.) } else { 1. };
                if let (Some(x), Some(y)) = (s[i], s[i + 1]) {
                    let r = r * sc * x.1 * b.scale;
                    if r < 0.03 { continue }
                    let col: Px = std::array::from_fn(|j| if j == 3 { 1. } else { lerp(c1[j], c2[j], f) });
                    ln.push((x.0, y.0, r, col));
                }
            }
        }
        if ln.is_empty() { continue }
        let mut t = b.like();
        lines(&mut t, &ln, false);
        let fe = k("feather") * w * b.scale * 0.55;
        if fe > 0.25 { t = gauss(&t, fe, fe, false) }
        let bw = t.w;
        let addm = p.i("blend") == 0;
        out.map(|x, y, d| { let q = mul(t.px[y * bw + x], al * op); if q[3] <= 0. { d } else if addm { light(d, rgb(q)) } else { over(q, d) } });
    }
    let addm = p.i("blend") == 0;
    let mut o = base;
    let bw = o.w;
    o.map(|x, y, d| { let q = out.px[y * bw + x]; if addm { light(d, rgb(q)) } else { over(q, d) } });
    o
}

// ---------- Permukaan ----------
struct Vtx {
    s: Option<([f32; 2], f32, f32)>,
    q: Vec3,
    h: f32,
}
fn surface(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let mut b = { let q = canvas(b, cx); if p.b("over") { q } else { q.like() } };
    let lt = cx.layer.local(cx.t) as f32;
    let (nx, ny) = (p.i("nx").clamp(2, 400), p.i("ny").clamp(2, 400));
    let (z, c, amp, fr, oc) = (p.v2("size").map(|v| v as f32), p.v2("center"), p.f("amp"), p.f("freq") / 100., p.i("octaves").clamp(1, 8) as i32);
    let (ev, sc, sp, bend, sd) = (p.f("evolution") / 180. + lt * p.f("speed"), p.v2("scroll").map(|v| v as f32), p.f("speed"), p.f("bend") / 100., p.n("seed") as u32);
    let m = turn(p, ["rx", "ry", "rz"]);
    let at = Vec3::new(c[0] as f32, c[1] as f32, p.f("z"));
    let eye = Eye::new(cx, p.b("camera"), b.scale, [b.ox, b.oy]);
    let _ = sp;
    let v: Vec<Vtx> = (0..nx * ny).into_par_iter().map(|i| {
        let (u, w) = ((i % nx) as f32 / (nx - 1) as f32 - 0.5, (i / nx) as f32 / (ny - 1) as f32 - 0.5);
        let (x, y) = (u * z[0], w * z[1]);
        let h = fbm((x + sc[0]) * fr / 700., (y + sc[1]) * fr / 700., ev, oc, sd + 5);
        let q = Vec3::new(x, y, -h * amp + bend * (u * u + w * w) * z[0]);
        let q = m * q + at;
        Vtx { s: eye.see(q), q, h: (h * 1.3 * 0.5 + 0.5).clamp(0., 1.) }
    }).collect();
    let (sh, c1, c2, lc, lw) = (p.i("draw"), rgb(p.c("c1")), rgb(p.c("c2")), rgb(p.c("line_color")), p.f("line") * b.scale);
    let (spec, la, fog) = (p.f("spec") / 100., p.f("light").to_radians(), p.f("fog"));
    let ld = Vec3::new(la.sin(), -la.cos().abs(), -0.7).normalize();
    let near = eye.f;
    let fade = |d: f32| if fog > 0. { (-((d - near).max(0.) / fog).powi(2) * 2.).exp() } else { 1. };
    if sh == 2 || sh == 3 {
        let mut ln = vec![];
        for j in 0..ny { for i in 0..nx {
            let a = &v[j * nx + i];
            let Some(e) = a.s else { continue };
            let k = fade(e.2);
            if k < 0.01 { continue }
            let g: [f32; 3] = std::array::from_fn(|t| lerp(c1[t], c2[t], a.h) * k);
            if sh == 3 { ln.push((e.0, [e.0[0] + 0.01, e.0[1]], (lw * e.1).max(0.3), [g[0], g[1], g[2], 1.])); continue }
            for o in [(i + 1 < nx).then(|| j * nx + i + 1), (j + 1 < ny).then(|| (j + 1) * nx + i)].into_iter().flatten() { if let Some(f) = v[o].s { ln.push((e.0, f.0, (lw * 0.5 * e.1).max(0.28), [g[0], g[1], g[2], 1.])) } }
        } }
        lines(&mut b, &ln, true);
        return b;
    }
    // Normal halus: rata-rata arah tetangga.
    let nrm: Vec<Vec3> = (0..nx * ny).into_par_iter().map(|i| { let (x, y) = (i % nx, i / nx); let g = |x: usize, y: usize| v[y * nx + x].q; let du = g((x + 1).min(nx - 1), y) - g(x.saturating_sub(1), y); let dv = g(x, (y + 1).min(ny - 1)) - g(x, y.saturating_sub(1)); du.cross(dv).normalize_or(Vec3::NEG_Z) }).collect();
    let mut tri: Vec<([usize; 3], bool)> = vec![];
    for j in 0..ny - 1 { for i in 0..nx - 1 { let a = j * nx + i; tri.push(([a, a + 1, a + nx], false)); tri.push(([a + nx + 1, a + nx, a + 1], true)) } }
    const BAND: usize = 24;
    let (w, h) = (b.w.max(1), b.h);
    let mut bands: Vec<Vec<u32>> = vec![vec![]; h.div_ceil(BAND)];
    for (i, (t, _)) in tri.iter().enumerate() {
        let [Some(a), Some(c), Some(d)] = t.map(|k| v[k].s) else { continue };
        let (y0, y1) = (a.0[1].min(c.0[1]).min(d.0[1]), a.0[1].max(c.0[1]).max(d.0[1]));
        if y1 < 0. || y0 >= h as f32 { continue }
        for q in &mut bands[y0.max(0.) as usize / BAND..=(y1 as usize).min(h - 1) / BAND] { q.push(i as u32) }
    }
    let eyep = eye.cam.map_or(Vec3::new(eye.mid[0], eye.mid[1], -eye.f), |c| c.pos.as_vec3());
    let shade = |n: Vec3, q: Vec3, hh: f32, d: f32| -> [f32; 3] {
        let vw = (eyep - q).normalize_or(Vec3::NEG_Z);
        let n = if n.dot(vw) < 0. { -n } else { n };
        let l = n.dot(ld).max(0.);
        let s = n.dot((ld + vw).normalize_or(ld)).max(0.).powf(26.) * spec;
        let k = 0.4 + 1.1 * l;
        let f = fade(d);
        std::array::from_fn(|i| ((lerp(c1[i], c2[i], hh) * k + s) * f).min(1.))
    };
    // Empat sampel per piksel supaya tepi segitiga tidak bergerigi.
    const SUB: [[f32; 2]; 4] = [[0.375, 0.125], [0.875, 0.375], [0.125, 0.625], [0.625, 0.875]];
    b.px.par_chunks_mut(w * BAND).zip(&bands).enumerate().for_each(|(k, (rows, list))| {
        let mut zb = vec![f32::MAX; rows.len() * 4];
        let mut col = vec![[0f32; 4]; rows.len() * 4];
        for &i in list {
            let (t, up) = tri[i as usize];
            let e = t.map(|k| v[k].s.unwrap());
            let [a, c, d] = e.map(|e| e.0);
            let ar = (c[0] - a[0]) * (d[1] - a[1]) - (d[0] - a[0]) * (c[1] - a[1]);
            if ar.abs() < 1e-6 { continue }
            let flat = (sh != 1).then(|| { let q = t.map(|k| v[k].q); let n = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or(Vec3::NEG_Z); shade(n, (q[0] + q[1] + q[2]) / 3., (v[t[0]].h + v[t[1]].h + v[t[2]].h) / 3., (e[0].2 + e[1].2 + e[2].2) / 3.) });
            let vs = (sh == 1).then(|| t.map(|k| shade(nrm[k], v[k].q, v[k].h, v[k].s.unwrap().2)));
            // Jarak ke dua sisi kisi (bukan diagonal) untuk garis di atas bidang.
            let len = |p: [f32; 2], q: [f32; 2]| (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-6);
            let hi = [ar.abs() / len(c, d), ar.abs() / len(a, d), ar.abs() / len(a, c)];
            let (x0, x1) = (a[0].min(c[0]).min(d[0]).floor().max(0.) as usize, (a[0].max(c[0]).max(d[0]).ceil().max(0.) as usize).min(w));
            let (y0, y1) = ((a[1].min(c[1]).min(d[1]).floor() as i32 - (k * BAND) as i32).max(0) as usize, ((a[1].max(c[1]).max(d[1]).ceil() as i32 - (k * BAND) as i32).max(0) as usize).min(rows.len() / w));
            for y in y0..y1 { for x in x0..x1 { for (s, o) in SUB.iter().enumerate() {
                let (px, py) = (x as f32 + o[0], (k * BAND + y) as f32 + o[1]);
                let w1 = ((px - a[0]) * (d[1] - a[1]) - (d[0] - a[0]) * (py - a[1])) / ar;
                let w2 = ((c[0] - a[0]) * (py - a[1]) - (px - a[0]) * (c[1] - a[1])) / ar;
                let w0 = 1. - w1 - w2;
                if w0 < 0. || w1 < 0. || w2 < 0. { continue }
                let z = 1. / (w0 / e[0].2 + w1 / e[1].2 + w2 / e[2].2);
                let j = (y * w + x) * 4 + s;
                if z >= zb[j] { continue }
                zb[j] = z;
                let mut q = flat.unwrap_or_else(|| { let v = vs.unwrap(); std::array::from_fn(|i| v[0][i] * w0 + v[1][i] * w1 + v[2][i] * w2) });
                if sh == 4 { let g = (w1 * hi[1]).min(w2 * hi[2]); let _ = up; let k = smooth(lw * 0.5 + 0.7, lw * 0.5 - 0.3, g) * fade(z); q = std::array::from_fn(|i| lerp(q[i], lc[i], k)) }
                let f = fade(z);
                col[j] = [q[0], q[1], q[2], f.max(0.0)];
            } } }
        }
        for (i, d) in rows.iter_mut().enumerate() {
            let mut s = [0f32; 4];
            for q in &col[i * 4..i * 4 + 4] { for k in 0..4 { s[k] += q[k] * 0.25 } }
            if s[3] > 0. { *d = over(s, *d) }
        }
    });
    b
}

// ---------- Cahaya bervolume ----------
fn lux(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let mut o = { let q = canvas(b, cx); if p.b("over") { q } else { let mut o = q.like(); o.px.fill([0., 0., 0., 1.]); o } };
    let lt = cx.layer.local(cx.t) as f32;
    let (br, so, fall, no, nz, t, soft, n, sd) = (p.f("bright") / 100., p.f("source") / 100., p.n("falloff").max(1.), p.f("noise") / 100., p.f("noise_size").max(1.), lt * p.f("speed"), p.f("soft") / 100., p.i("samples").clamp(6, 100), p.n("seed") as u32);
    let ls: Vec<_> = cx.r.lights(cx.comp, cx.t).into_iter().filter(|l| l.kind == 1 || l.kind == 2).collect();
    if ls.is_empty() { return o }
    let cam = camera_view(cx.r.proj, cx.comp, cx.t);
    let inv = cam.view.inverse();
    // Isinya halus, jadi dihitung kecil lalu dibesarkan.
    let lo = (480. / o.w.max(1) as f32).min(1.);
    let mut f = Buf::new(((o.w as f32 * lo) as usize).max(1), ((o.h as f32 * lo) as usize).max(1), o.scale * lo);
    let (fs, ox, oy) = (f.scale, o.ox as f32 * lo, o.oy as f32 * lo);
    f.map(|x, y, _| {
        let (px, py) = (((x as f32 + 0.5 + ox) / fs) as f64, ((y as f32 + 0.5 + oy) / fs) as f64);
        let d = inv.transform_vector3(DVec3::new((px - cam.center[0]) / cam.zoom, (py - cam.center[1]) / cam.zoom, 1.)).normalize();
        let mut out = [0f32; 3];
        for l in &ls {
            // Potongan garis pandang yang melewati bola jangkauan cahaya.
            let oc = cam.pos - l.pos;
            let (bb, cc) = (oc.dot(d), oc.length_squared() - fall * fall * 2.25);
            let dd = bb * bb - cc;
            if dd > 0. {
                let (t0, t1) = ((-bb - dd.sqrt()).max(0.), -bb + dd.sqrt());
                if t1 > t0 {
                    let j = rnd((x * 7919 + y * 104_729) as u64, 3);
                    let h = (t1 - t0) / n as f64;
                    let mut s = 0f32;
                    for i in 0..n {
                        let q = cam.pos + d * (t0 + (i as f64 + j) * h);
                        let v = q - l.pos;
                        let r = v.length();
                        let mut e = (1. / (1. + (r / fall * 3.).powi(2)) * (1. - smooth(1., 1.5, (r / fall) as f32) as f64)) as f32;
                        if l.kind == 2 {
                            let c = (v.dot(l.dir) / r.max(1e-6)) as f32;
                            let (ci, ce) = (l.cone.0 as f32, l.cone.1 as f32);
                            let ci = lerp(ce, 1., (soft + 0.02).min(1.)).max(ci.min(1.));
                            e *= smooth(ce, ci.max(ce + 1e-4), c);
                        }
                        if e > 1e-3 && no > 0. { let g = q.as_vec3() / nz; e *= lerp(1., (noise3(g.x + t * 0.6, g.y - t * 0.2, g.z, sd) * 1.1 + noise3(g.x * 2.3, g.y * 2.3 - t, g.z * 2.3, sd + 1) * 0.5 + 0.75).max(0.), no) }
                        s += e;
                    }
                    let k = s * (h / fall) as f32 * br * if l.kind == 2 { 2.4 } else { 0.8 };
                    for i in 0..3 { out[i] += l.col[i] * k }
                }
            }
            if so > 0. {
                // Inti cahaya di layar.
                if let Some(q) = cam.project(l.pos) { let z = cam.view.transform_point3(l.pos).z; let r = ((px - q[0]).hypot(py - q[1]) * z / cam.zoom / fall * 14.) as f32; let k = so * (0.02 / (r * r + 0.012) + (-r * 3.).exp() * 0.4); for i in 0..3 { out[i] += l.col[i] * k } }
            }
        }
        [out[0], out[1], out[2], 1.]
    });
    let f = gauss(&f, 0.8, 0.8, true);
    o.map(|x, y, q| { let v = f.sample_clamp((x as f32 + 0.5) * lo, (y as f32 + 0.5) * lo); light(q, rgb(v).map(|v| 1. - (-v.max(0.)).exp())) });
    o
}
fn horizon(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let mut b = canvas(b, cx);
    let (top, mid, low, so, ro, st, br, sd) = (rgb(p.c("top")), rgb(p.c("mid")), rgb(p.c("low")), p.f("soft") / 100., p.f("rotate") / 360., p.f("stars") / 100., p.f("bright") / 100., p.n("seed") as u64);
    let map = other(cx, p, "map", b.scale.max(0.5));
    let cam = camera_view(cx.r.proj, cx.comp, cx.t);
    let inv = cam.view.inverse();
    let (s, x0, y0) = (b.scale, b.ox as f32, b.oy as f32);
    b.map(|x, y, _| {
        let (px, py) = (((x as f32 + 0.5 + x0) / s) as f64, ((y as f32 + 0.5 + y0) / s) as f64);
        let d = inv.transform_vector3(DVec3::new((px - cam.center[0]) / cam.zoom, (py - cam.center[1]) / cam.zoom, 1.)).normalize().as_vec3();
        let (lon, lat) = ((d.x.atan2(d.z) / TAU + ro).rem_euclid(1.), (-d.y).clamp(-1., 1.).asin() / (PI / 2.));
        let mut c = if let Some(m) = &map {
            let q = m.sample_clamp(((lon + 0.5).rem_euclid(1.)) * m.w as f32, (0.5 - lat * 0.5) * m.h as f32);
            if q[3] > 0. { rgb(unmul(q)) } else { [0.; 3] }
        } else if lat >= 0. { let k = (lat / so.max(0.02)).min(1.).powf(0.7); std::array::from_fn(|i| lerp(mid[i], top[i], k)) } else { let k = smooth(0., 0.09 + so * 0.15, -lat); std::array::from_fn(|i| lerp(mid[i], low[i], k)) };
        if st > 0. && lat > 0. {
            // Bintang menempel di bola langit, jadi ikut bergeser saat kamera berputar.
            let (u, v) = (lon * 900. * (lat * PI / 2.).cos().max(0.05), lat * 225.);
            let id = bm_core::noise::hash(sd ^ ((u.floor() as i64 as u64) << 20) ^ v.floor() as i64 as u64);
            if (rnd(id, 0) as f32) < 0.06 { let e = (u.fract() - 0.3 - 0.4 * rnd(id, 1) as f32).hypot(v.fract() - 0.3 - 0.4 * rnd(id, 2) as f32); let k = smooth(0.32, 0.02, e) * st * (0.3 + 0.7 * rnd(id, 3) as f32) * smooth(0., 0.25, lat); for i in 0..3 { c[i] += k } }
        }
        let c = c.map(|v| (v * br).clamp(0., 1.));
        [c[0], c[1], c[2], 1.]
    });
    b
}
