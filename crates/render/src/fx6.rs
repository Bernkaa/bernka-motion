//! Gaya lukis dan kerusakan, distorsi lensa, lembar 3D, serta transisi bergaya.
use crate::buf::*;
use crate::fx::{at_time, other, pad_for, rot2, Ctx};
use crate::fx3::{canvas, fbm, light};
use crate::fx5::{hot, paint, rgb, steps, wheel_rgb};
use crate::Buf;
use bm_core::eval::Params;
use bm_core::noise::{hash, noise1, noise3, rnd};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

pub fn time_dependent(k: &str) -> bool {
    matches!(k, "fx.sketch" | "fx.jpegdmg" | "fx.mosh" | "fx.filmdamage" | "fx.relief" | "fx.droplets" | "fx.infzoom" | "fx.floor" | "fx.pageturn" | "fx.fxdissolve" | "fx.strobe") || crate::fx7::time_dependent(k) || crate::fx8::time_dependent(k)
}
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let lt = cx.layer.local(cx.t);
    match p.group.kind.as_str() {
        "fx.sketch" => sketch(b, p, lt),
        "fx.etch" => etch(b, p),
        "fx.oil" => oil(b, p),
        "fx.cartoon" => cartoon(b, p),
        "fx.zebra" => zebra(b, p),
        "fx.jpegdmg" => jpegdmg(b, p, lt),
        "fx.mosh" => mosh(b, p, cx),
        "fx.bandpass" => bandpass(b, p),
        "fx.prism" => prism(b, p),
        "fx.stones" => stones(b, p),
        "fx.filmdamage" => filmdamage(b, p, lt),
        "fx.solarize" => solarize(b, p),
        "fx.relief" => relief(b, p, cx),
        "fx.specglow" => specglow(b, p),
        "fx.darkglow" => darkglow(b, p),
        "fx.droplets" => droplets(b, p, cx, lt),
        "fx.infzoom" => infzoom(b, p, cx, lt),
        "fx.parallax" => parallax(b, p),
        "fx.magnify" => magnify(b, p),
        "fx.floor" => floor(b, p, lt),
        "fx.pageturn" => pageturn(b, p, cx),
        "fx.globe" => globe(b, p, cx),
        "fx.card3d" => card3d(b, p, cx),
        "fx.patwipe" => patwipe(b, p, cx),
        "fx.fxdissolve" => fxdissolve(b, p, cx),
        "fx.strobe" => strobe(b, p, lt),
        _ => crate::fx7::apply(b, p, cx),
    }
}
fn lum3(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
fn sat(c: [f32; 3], k: f32) -> [f32; 3] {
    let l = lum3(c);
    c.map(|v| (l + (v - l) * k).max(0.))
}
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| lerp(a[i], b[i], t))
}
/// Terang lurus (tidak dikalikan alpha) di satu piksel.
fn tone(b: &Buf, x: i32, y: i32) -> f32 {
    let q = b.clamped(x, y);
    if q[3] > 1e-3 { luma(q) / q[3] } else { 1. }
}

// ---------- Lukisan ----------
/// Penghalus yang menjaga tepi: tiap sektor dirata-rata, yang paling rata paling berpengaruh.
/// Titik-titik kuas dalam delapan juring dan jarak antarcincinnya.
pub(crate) fn brush(r: f32) -> (Vec<Vec<(f32, f32)>>, f32) {
    // Paling banyak 4 cincin; kuas besar memakai gambar yang sudah dihaluskan supaya tidak berbintik.
    let rings = (r.ceil() as i32).clamp(2, 4);
    let step = r / rings as f32;
    let mut off: Vec<Vec<(f32, f32)>> = vec![vec![]; 8];
    for i in 1..=rings { let n = 8 * i; for j in 0..n { let a = (j as f32 + 0.5) / n as f32 * TAU; let d = i as f32 * step; off[(a / TAU * 8.) as usize % 8].push((a.cos() * d, a.sin() * d)) } }
    (off, step)
}
fn kuwahara(b: &Buf, r: f32, sharp: f32) -> Buf {
    if r < 0.8 { return b.clone() }
    let (off, step) = brush(r);
    let src = if step > 1.4 { gauss(b, step * 0.4, step * 0.4, true) } else { b.clone() };
    let e = (2. + sharp * 10.).min(9.);
    // Tepi diulang ke luar, jadi tiap titik kuas cukup geseran tetap dengan empat bobot yang sama di semua piksel.
    let m = r.ceil() as usize + 2;
    let (w, pw) = (b.w, b.w + 2 * m);
    let big: Vec<Px> = (0..pw * (b.h + 2 * m)).into_par_iter().map(|i| src.clamped((i % pw) as i32 - m as i32, (i / pw) as i32 - m as i32)).collect();
    let taps: Vec<Vec<(isize, [f32; 4])>> = off.iter().map(|s| s.iter().map(|(dx, dy)| {
        let (fx, fy) = (dx.floor(), dy.floor());
        let (u, v) = (dx - fx, dy - fy);
        (fy as isize * pw as isize + fx as isize, [(1. - u) * (1. - v), u * (1. - v), (1. - u) * v, u * v])
    }).collect()).collect();
    // Baris yang seluruh sekitarnya satu warna (bidang kosong, latar polos) tidak berubah.
    const Z: usize = 32;
    let gw = pw.div_ceil(Z);
    let even: Vec<Option<Px>> = (0..gw * (b.h + 2 * m)).into_par_iter().map(|i| { let a = &big[i / gw * pw + i % gw * Z..i / gw * pw + (i % gw * Z + Z).min(pw)]; a.iter().all(|q| *q == a[0]).then_some(a[0]) }).collect();
    let mut o = b.like();
    o.px.par_chunks_mut(w).enumerate().for_each(|(y, row)| for (c, row) in row.chunks_mut(Z).enumerate() {
        let x0 = c * Z;
        let (g0, g1) = (x0 / Z, (x0 + row.len() - 1 + 2 * m) / Z);
        let q0 = even[(y + m) * gw + g0];
        if q0.is_some() && (y..=y + 2 * m).all(|j| (g0..=g1).all(|i| even[j * gw + i] == q0)) { row.fill(q0.unwrap_or([0.; 4])); continue }
        for (x, o) in row.iter_mut().enumerate() {
            let at = ((y + m) * pw + x0 + x + m) as isize;
            let c = big[at as usize];
            let lc = luma(c);
            let (mut a, mut w) = ([0f32; 4], 0f32);
            for s in &taps {
                let (mut m, mut v) = (c, lc * lc);
                for (d, k) in s {
                    let i = (at + d) as usize;
                    let (p, q) = (&big[i..i + 2], &big[i + pw..i + pw + 2]);
                    let t: Px = std::array::from_fn(|n| p[0][n] * k[0] + p[1][n] * k[1] + q[0][n] * k[2] + q[1][n] * k[3]);
                    for n in 0..4 { m[n] += t[n] }
                    let l = luma(t);
                    v += l * l;
                }
                let n = 1. / (s.len() + 1) as f32;
                let m = m.map(|v| v * n);
                let l = luma(m);
                let k = 1. / (1. + ((v * n - l * l).max(0.).sqrt() * 60.).powf(e));
                for n in 0..4 { a[n] += m[n] * k }
                w += k;
            }
            *o = a.map(|v| v / w.max(1e-9));
        }
    });
    o
}
fn oil(b: Buf, p: &Params) -> Buf {
    let (r, sh, re, st, a) = (p.f("size") * b.scale, p.f("sharp") / 100., p.f("relief") / 100., p.f("sat") / 100., p.f("light").to_radians());
    let q = kuwahara(&b, r, sh);
    let q = kuwahara(&q, r * 0.6, sh);
    let (sn, cs) = a.sin_cos();
    // Relief cat: guratan searah tepi, lalu diterangi dari samping.
    let h0 = |x: i32, y: i32| { let (gx, gy) = (tone(&q, x + 2, y) - tone(&q, x - 2, y), tone(&q, x, y + 2) - tone(&q, x, y - 2)); let t = (-gx).atan2(gy + 1e-5) * smooth(0.005, 0.05, gx.hypot(gy)); let (u, v) = rot2(x as f32, y as f32, -t); noise3(u / (r * 2.2).max(2.), v / (r * 0.32).max(0.9), 0., 7) * 0.6 + tone(&q, x, y) * 0.8 };
    let (w, e) = (q.w + 2, q.px.iter().any(|q| q[3] > 0.) && re > 0.);
    let hs: Vec<f32> = if e { (0..w * (q.h + 2)).into_par_iter().map(|i| h0((i % w) as i32 - 1, (i / w) as i32 - 1)).collect() } else { vec![] };
    let h = |x: i32, y: i32| hs[(y + 1) as usize * w + (x + 1) as usize];
    let mut o = q.clone();
    o.map(|x, y, c| {
        if c[3] <= 0. { return c }
        let (x, y) = (x as i32, y as i32);
        let k = if re > 0. { ((h(x + 1, y) - h(x - 1, y)) * cs + (h(x, y + 1) - h(x, y - 1)) * sn) * re * 0.5 } else { 0. };
        let u = unmul(c);
        let v = sat(rgb(u), st).map(|v| (v * (1. - k.clamp(-0.5, 0.5))).clamp(0., 1.) * c[3]);
        [v[0], v[1], v[2], c[3]]
    });
    o
}
fn cartoon(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (n, so, sm, ek, ew, ink, st) = (p.f("levels").round().max(2.), p.f("soft") / 100., p.f("smooth") * s, p.f("edge") / 100., (p.f("width") * s).max(0.4), rgb(p.c("ink")), p.f("sat") / 100.);
    let q = kuwahara(&b, sm, 0.5);
    let mut g = b.clone();
    g.map(|_, _, q| { let l = if q[3] > 0. { luma(q) / q[3] } else { 1. }; [l, l, l, 1.] });
    let (a, z) = rayon::join(|| gauss(&g, ew, ew, true), || gauss(&g, ew * 1.6, ew * 1.6, true));
    let w = b.w;
    let mut o = q;
    o.map(|x, y, c| {
        if c[3] <= 0. { return c }
        let u = rgb(unmul(c));
        let l = lum3(u).clamp(1e-3, 1.);
        let t = l * n;
        let f = t.floor() + smooth(0.5 - so * 0.5 - 0.02, 0.5 + so * 0.5 + 0.02, t.fract());
        let k = (f / n).clamp(0., 1.) / l;
        let v = sat(u.map(|v| (v * k).min(1.)), st);
        let i = y * w + x;
        // Selisih dua kabur: gelap di sisi dalam tepi.
        let d = a.px[i][0] - z.px[i][0] * 0.985;
        let e = (smooth(0.004, -0.028, d) * ek).min(1.);
        let v = mix3(v, ink, e).map(|v| v.clamp(0., 1.) * c[3]);
        [v[0], v[1], v[2], c[3]]
    });
    o
}
fn sketch(b: Buf, p: &Params, lt: f64) -> Buf {
    let s = b.scale;
    let k = |s: &str| p.f(s) / 100.;
    let (dk, r, ha, a, co, ink, pap, gr) = (k("dark"), (p.f("detail") * s).max(0.4), k("hatch"), p.f("angle").to_radians(), k("color"), rgb(p.c("ink")), rgb(p.c("paper")), k("grain"));
    let tk = steps(lt, p.n("boil")) as f32 * 3.7;
    let mut g = b.clone();
    g.map(|_, _, q| { let l = if q[3] > 0. { luma(q) / q[3] } else { 1. }; [l, l, l, 1.] });
    let z = gauss(&g, r * 2., r * 2., true);
    let w = b.w;
    let (x0, y0) = (b.ox as f32, b.oy as f32);
    let mut o = b;
    o.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let i = y * w + x;
        // Cara klasik: gambar dibagi kaburnya; hanya tepi yang tersisa.
        let l = (g.px[i][0] / (z.px[i][0] + 0.02)).min(1.);
        let mut d = ((1. - l) * 2.6 * dk).min(1.);
        let (fx, fy) = ((x as f32 + x0) / s, (y as f32 + y0) / s);
        if ha > 0. {
            for (j, (t, th)) in [(0., 0.72), (0.9, 0.45), (-0.5, 0.25)].into_iter().enumerate() {
                let (u, v) = rot2(fx, fy, -(a + t));
                let n = noise3(u / 60., v / 2.4, tk + j as f32 * 5., 90 + j as u32) * 0.5 + 0.5;
                let sh = smooth(th, th - 0.35, z.px[i][0]);
                d = d.max(sh * smooth(0.42, 0.62, n) * ha * 0.75);
            }
        }
        let pg = 1. - gr * 0.5 * (noise3(fx / 1.7, fy / 1.7, 0., 95) * 0.5 + 0.5);
        let d = (d * lerp(1., pg * 1.3, gr)).clamp(0., 1.);
        let u = rgb(unmul(q));
        let c = mix3(mix3(pap, u, co), mix3(ink, u.map(|v| v * 0.4), co), d);
        let c = c.map(|v| v * lerp(1., 0.94 + 0.06 * pg, gr) * q[3]);
        [c[0], c[1], c[2], q[3]]
    });
    o
}
fn etch(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (ty, z, a, fo, con, ink, pap, co) = (p.i("type"), (p.f("size") * s).max(1.5), p.f("angle").to_radians(), p.f("follow") / 100., p.f("contrast") / 100., rgb(p.c("ink")), rgb(p.c("paper")), p.f("color") / 100.);
    let g = gauss(&b, z * 0.35, z * 0.35, true);
    let c0 = [b.w as f32 / 2., b.h as f32 / 2.];
    let mut o = b;
    o.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let l = { let v = tone(&g, x as i32, y as i32).clamp(0., 1.); lerp(v, v * v * (3. - 2. * v), con * 2.).clamp(0., 1.) };
        let d = 1. - l;
        // Garis ikut menggelembung mengikuti terang, seperti ukiran uang kertas.
        let line = |v: f32, d: f32| { let f = (v / z).rem_euclid(1.); let e = (f - 0.5).abs() * 2.; let aa = 2.4 / z; smooth(1. - d - aa, 1. - d + aa, 1. - e) };
        let wob = l * fo * z * 2.5;
        let k = match ty {
            0 => { let (_, v) = rot2(px, py, -a); line(v + wob, d) }
            1 => { let mut k = 0f32; for (j, (t, lo)) in [(0., 0.), (PI / 2., 0.3), (PI / 4., 0.55), (-PI / 4., 0.75)].into_iter().enumerate() { let e = ((d - lo) / (1. - lo)).clamp(0., 1.); if e > 0. { let (_, v) = rot2(px, py, -(a + t)); k = k.max(line(v + wob * 0.4 + j as f32 * 3., (e * 0.55).min(0.9))) } } k }
            2 => { let (u, v) = rot2(px, py, -a); let (i, j) = ((u / z * 1.6).floor(), (v / z * 1.6).floor()); let id = hash((i as i64 as u64).wrapping_mul(73_856_093) ^ (j as i64 as u64).wrapping_mul(19_349_663)); let (rx, ry) = (rnd(id, 1) as f32 * 0.6 + 0.2, rnd(id, 2) as f32 * 0.6 + 0.2); let e = (u / z * 1.6 - i - rx).hypot(v / z * 1.6 - j - ry); let r = d.sqrt() * 0.62; smooth(r + 0.09, r - 0.09, e) }
            _ => line((px - c0[0]).hypot(py - c0[1]) + wob, d),
        };
        let u = rgb(unmul(q));
        let c = mix3(mix3(pap, u.map(|v| lerp(v, 1., 0.45)), co), mix3(ink, u.map(|v| v * 0.45), co), k).map(|v| v * q[3]);
        [c[0], c[1], c[2], q[3]]
    });
    o
}
fn zebra(b: Buf, p: &Params) -> Buf {
    let (n, ph, sh, m, c1, c2, r) = (p.f("bands"), p.f("phase") / 360., p.f("sharp") / 100., p.i("color"), rgb(p.c("c1")), rgb(p.c("c2")), p.f("smooth") * b.scale);
    let mut g = if r > 0.3 { gauss(&b, r, r, true) } else { b.clone() };
    let w = b.w;
    g.map(|x, y, q| {
        let a = b.px[y * w + x];
        if a[3] <= 0. { return a }
        let l = if q[3] > 0. { (luma(q) / q[3]).clamp(0., 1.) } else { 0. };
        let t = l * n + ph;
        let f = 0.5 - 0.5 * (t * TAU).cos();
        let k = smooth(0.5 - 0.5 * (1. - sh * 0.95), 0.5 + 0.5 * (1. - sh * 0.95), f);
        let u = rgb(unmul(a));
        let c = match m { 0 => mix3(c1, c2, k), 1 => mix3(u, u.map(|v| 1. - v), k), _ => wheel_rgb(t.rem_euclid(1.)).map(|v| lerp(v, v * k, 0.6)) };
        [c[0] * a[3], c[1] * a[3], c[2] * a[3], a[3]]
    });
    g
}
fn stones(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (z, ty, ji, gap, gc, re, va, sd) = ((p.f("size") * s).max(2.), p.i("shape"), p.f("jitter") / 100., p.f("gap") * s / 2., rgb(p.c("grout")), p.f("relief") / 100., p.f("vary") / 100., p.n("seed") as u64);
    // Warna satu batu diambil dari gambar yang sudah dikecilkan seukurannya.
    let g = gauss(&b, z * 0.3, z * 0.3, true);
    let glass = ty == 3;
    let mut o = b.clone();
    o.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let (u, v) = (px / z, py / z);
        let site = |i: i32, j: i32| {
            let id = hash(sd ^ (i as i64 as u64).wrapping_mul(0x9E37_79B1) ^ (j as i64 as u64).wrapping_mul(0x85EB_CA77));
            let sh = if ty == 1 { 0. } else if j.rem_euclid(2) == 1 { 0.5 } else { 0. };
            let k = if ty == 1 || ty == 2 { ji * 0.12 } else { ji * 0.8 };
            ((i as f32 + 0.5 + sh + (rnd(id, 1) as f32 - 0.5) * k, (j as f32 + 0.5 + (rnd(id, 2) as f32 - 0.5) * k) * if ty == 2 { 0.866 } else { 1. }), id)
        };
        let (ci, cj) = (u.floor() as i32, (v / if ty == 2 { 0.866 } else { 1. }).floor() as i32);
        let mut a = (9f32, (0f32, 0f32), 0u64);
        let mut all = [((0f32, 0f32), 0u64); 25];
        let mut n = 0;
        for j in -2..=2 { for i in -2..=2 { let t = site(ci + i, cj + j); all[n] = t; n += 1; let d = (t.0.0 - u).hypot(t.0.1 - v); if d < a.0 { a = (d, t.0, t.1) } } }
        // Jarak tegak lurus ke garis batas terdekat memberi nat dengan lebar tetap.
        let mut e = (9f32, (0f32, 0f32));
        for t in &all { if t.1 == a.2 { continue } let (mx, my) = ((t.0.0 + a.1.0) / 2., (t.0.1 + a.1.1) / 2.); let (nx, ny) = (t.0.0 - a.1.0, t.0.1 - a.1.1); let l = nx.hypot(ny).max(1e-6); let d = ((mx - u) * nx + (my - v) * ny) / l; if d < e.0 { e = (d, (nx / l, ny / l)) } }
        let d = e.0 * z - gap;
        let c = g.sample_clamp(a.1.0 * z, a.1.1 * z);
        let c = if c[3] > 0. { rgb(unmul(c)) } else { rgb(unmul(q)) };
        let k = 1. + (rnd(a.2, 5) as f32 - 0.5) * 2. * va;
        let bev = (1. - smooth(0., z * 0.22, d)) * re;
        let li = -(e.1.0 * 0.6 + e.1.1 * 0.8) * bev * -0.5;
        let c = if glass { let r = 1. - (u - a.1.0).hypot(v - a.1.1) * 0.35 * re; c.map(|v| (v * 1.15).powf(1.15) * k * r + li * 0.3) } else { c.map(|v| v * k * (1. - li) ) };
        let m = smooth(-0.6, 0.6, d);
        let c = mix3(gc, c, m).map(|v| v.clamp(0., 1.) * q[3]);
        [c[0], c[1], c[2], q[3]]
    });
    o
}

// ---------- Kerusakan ----------
fn jpegdmg(b: Buf, p: &Params, lt: f64) -> Buf {
    let (dm, n, co, dr, sd) = (p.f("damage") / 100., ((p.f("size") * b.scale).round() as usize).clamp(2, 128), p.f("color") / 100., p.f("drop") / 100., p.n("seed") as u64);
    let tk = steps(lt, p.n("speed"));
    let cosv: Vec<f32> = (0..n * n).map(|i| { let (u, x) = (i / n, i % n); let k = if u == 0 { (1. / n as f32).sqrt() } else { (2. / n as f32).sqrt() }; k * ((2 * x + 1) as f32 * u as f32 * PI / (2 * n) as f32).cos() }).collect();
    // Tingkat kuantisasi naik seiring frekuensi, sama seperti kompresi sungguhan.
    let q0 = dm * dm * 0.9 + 0.002;
    let (w, h) = (b.w, b.h);
    let (bx, by) = (w.div_ceil(n), h.div_ceil(n));
    let blocks: Vec<Vec<Px>> = (0..bx * by).into_par_iter().map(|i| {
        let (cx, cy) = (i % bx * n, i / bx * n);
        let id = hash(sd ^ (i as u64).wrapping_mul(0xA24B_AED4) ^ tk.wrapping_mul(0x9FB2_1C65));
        let bad = (rnd(id, 0) as f32) < dr * dm * 1.5;
        let (sx, sy) = if bad { (((rnd(id, 1) - 0.5) * 12.) as i32 * n as i32, ((rnd(id, 2) - 0.5) * 4.) as i32 * n as i32) } else { (0, 0) };
        let mut ch = vec![[0f32; 4]; n * n];
        for y in 0..n { for x in 0..n { let q = b.clamped((cx + x) as i32 + sx, (cy + y) as i32 + sy); let l = 0.299 * q[0] + 0.587 * q[1] + 0.114 * q[2]; ch[y * n + x] = [l, q[2] - l, q[0] - l, b.clamped((cx + x) as i32, (cy + y) as i32)[3]] } }
        for c in 0..3 {
            let k = if c == 0 { q0 } else { q0 * (0.6 + 3. * co) };
            let mut t = vec![0f32; n * n];
            for y in 0..n { for u in 0..n { t[y * n + u] = (0..n).map(|x| ch[y * n + x][c] * cosv[u * n + x]).sum() } }
            let mut f = vec![0f32; n * n];
            for u in 0..n { for v in 0..n { let s: f32 = (0..n).map(|y| t[y * n + u] * cosv[v * n + y]).sum(); let st = k * (1. + (u + v) as f32 * 8. / n as f32 * 0.9) * n as f32 / 8.; f[v * n + u] = (s / st).round() * st; } }
            if bad && c > 0 { f[0] += (rnd(id, 5 + c as u64) as f32 - 0.5) * n as f32 * co }
            for y in 0..n { for u in 0..n { t[y * n + u] = (0..n).map(|v| f[v * n + u] * cosv[v * n + y]).sum() } }
            for y in 0..n { for x in 0..n { ch[y * n + x][c] = (0..n).map(|u| t[y * n + u] * cosv[u * n + x]).sum() } }
        }
        ch.iter().map(|q| { let (r, bl) = (q[0] + q[2], q[0] + q[1]); let g = (q[0] - 0.299 * r - 0.114 * bl) / 0.587; [r.max(0.).min(q[3]), g.max(0.).min(q[3]), bl.max(0.).min(q[3]), q[3]] }).collect()
    }).collect();
    let mut o = b.like();
    o.map(|x, y, _| blocks[y / n * bx + x / n][y % n * n + x % n]);
    o
}
fn mosh(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    use bm_vision::{dense::flow, img::{Gray, Pyr}};
    let fps = cx.comp.fps.max(1.);
    let f = ((cx.t - cx.layer.tin) * fps).round().max(0.) as u64;
    let since = f % p.n("reset").max(1.) as u64;
    let n = since.min(p.n("length").max(1.) as u64);
    if n == 0 { return b }
    let (am, z, ch, sd) = (p.f("amount") / 100., (p.f("block") * b.scale).max(1.), p.f("chance") / 100., p.n("seed") as u64);
    let fr: Vec<Buf> = (0..=n).filter_map(|i| if i == n { Some(b.clone()) } else { at_time(cx, cx.t - (n - i) as f64 / fps, b.scale) }).collect();
    if fr.len() < 2 || fr.iter().any(|q| (q.w, q.h) != (b.w, b.h)) || b.w < 32 || b.h < 32 { return b }
    let k = (b.w.max(b.h) as f32 / 256.).max(1.);
    let (w, h) = (((b.w as f32 / k) as usize).max(16), ((b.h as f32 / k) as usize).max(16));
    let py: Vec<Pyr> = fr.par_iter().map(|q| { let g = gauss(q, k * 0.4, k * 0.4, true); Pyr::new(Gray::from_fn(w, h, |x, y| luma(g.clamped(((x as f32 + 0.5) * k) as i32, ((y as f32 + 0.5) * k) as i32)).max(0.).sqrt()), 6) }).collect();
    let fl: Vec<_> = (1..py.len()).into_par_iter().map(|i| flow(&py[i], &py[i - 1])).collect();
    // Gerakan tiap blok terus dijumlahkan, tetapi gambarnya tetap dari frame lama: itulah datamosh.
    let old = &fr[0];
    b.gen(|x, y| {
        let (i, j) = ((x / z).floor(), (y / z).floor());
        let id = hash(sd ^ (i as u64).wrapping_mul(0x9E37) ^ (j as u64).wrapping_mul(0xC2B2_AE35) ^ (f / p.n("reset").max(1.) as u64));
        if rnd(id, 0) as f32 > ch { return b.sample(x, y) }
        let (mx, my) = ((i + 0.5) * z / k, (j + 0.5) * z / k);
        let (mut u, mut v) = (mx, my);
        for g in fl.iter().rev() { let d = g.sample(u, v); u += d[0]; v += d[1] }
        old.sample_clamp(x + (u - mx) * k * am, y + (v - my) * k * am)
    })
}
fn filmdamage(b: Buf, p: &Params, lt: f64) -> Buf {
    let k = |s: &str| p.f(s) / 100.;
    let (du, sc, ha, st, fl, sh, c, dk, sd) = (k("dust"), k("scratch"), k("hair"), k("stain"), k("flicker"), p.f("shake") * b.scale, rgb(p.c("color")), k("dark"), p.n("seed") as u64);
    let f = steps(lt, p.n("fps").max(1.));
    let id = hash(sd ^ f.wrapping_mul(0x517C_C1B7));
    let (w, h, s) = (b.w as f32, b.h as f32, b.scale);
    let (dx, dy) = ((rnd(id, 0) as f32 - 0.5) * sh * 0.7 + noise1(lt * 1.3, sd) as f32 * sh * 0.6, (rnd(id, 1) as f32 - 0.5) * sh * 1.4);
    let g = 1. + (rnd(id, 2) as f32 - 0.5) * fl * 0.5 + noise1(lt * 3., sd ^ 3) as f32 * fl * 0.15;
    // Bentuk kerusakan dikumpulkan dulu sebagai peta bertanda: terang positif, gelap negatif.
    let mut m = Buf::at(b.w, b.h, 0, 0, 1.);
    let mut ln = vec![];
    let sign = |i: u64| if (rnd(id, 900 + i) as f32) < dk { 1usize } else { 0 };
    let white = |t: usize, a: f32| -> Px { if t == 0 { [a, 0., 0., a] } else { [0., a, 0., a] } };
    for i in 0..(du * 40. * (0.4 + rnd(id, 3) as f32)) as u64 {
        let r = |k: u64| rnd(id, 1000 + i * 8 + k) as f32;
        let (x, y, z) = (r(0) * w, r(1) * h, (0.6 + r(2).powi(4) * 5.) * s);
        let a = r(3) * TAU;
        ln.push(([x, y], [x + a.cos() * z * r(4) * 3., y + a.sin() * z * r(4) * 3.], z, white(sign(i), 0.55 + 0.45 * r(5))));
    }
    for i in 0..(ha * 5. * rnd(id, 4) as f32 + ha * 0.6) as u64 {
        let r = |k: u64| rnd(id, 5000 + i * 40 + k) as f32;
        let (mut x, mut y, mut a, l) = (r(0) * w, r(1) * h, r(2) * TAU, (20. + 90. * r(3)) * s / 10.);
        for j in 0..10 { let e = [x + a.cos() * l, y + a.sin() * l]; ln.push(([x, y], e, 0.8 * s, white(sign(i + 700), 0.8))); (x, y) = (e[0], e[1]); a += (r(4 + j) - 0.5) * 1.5 }
    }
    // Goresan tegak hidup beberapa frame dan bergeser pelan.
    for i in 0..(sc * 6.).ceil() as u64 {
        let ep = (lt * (0.8 + rnd(sd, i) * 1.5) + rnd(sd, i + 50) * 9.) as u64;
        let q = hash(sd ^ (i * 977 + ep));
        if rnd(q, 0) as f32 > 0.25 + sc * 0.3 { continue }
        let x = (rnd(q, 1) as f32 + noise1(lt * 2., q) as f32 * 0.006) * w;
        let z = (0.35 + rnd(q, 2) as f32 * 0.9) * s;
        let (y0, y1) = (rnd(q, 3) as f32 * 0.3 * h * (rnd(q, 4) as f32 * 2.).floor(), h);
        for j in 0..12 { let t = |j: f32| y0 + (y1 - y0) * j / 12.; let br = noise1(lt * 20. + j as f64 * 0.7, q ^ 5) as f32 * 0.5 + 0.7; ln.push(([x, t(j as f32)], [x, t(j as f32 + 1.)], z, white(sign(i + 800), (0.75 * br).clamp(0., 1.)))) }
    }
    crate::fx3::lines(&mut m, &ln, false);
    let bw = b.w;
    b.gen(|x, y| {
        let q = b.sample_clamp(x + dx, y + dy);
        let v = m.px[y as usize * bw + x as usize];
        let mut e = [q[0] * g, q[1] * g, q[2] * g];
        if st > 0. { let n = fbm(x / s / 420. + rnd(id, 7) as f32 * 50., y / s / 420., 0., 4, (sd as u32) + 5); let t = smooth(0.25, 0.42, n) * (1. - smooth(0.42, 0.6, n) * 0.6) * st * 0.35; for i in 0..3 { e[i] = lerp(e[i], c[i] * [1., 0.85, 0.6][i] * q[3], t) } }
        for i in 0..3 { e[i] = lerp(e[i], c[i] * q[3], v[0]); e[i] = lerp(e[i], 0.03 * q[3], v[1]) }
        [e[0].max(0.), e[1].max(0.), e[2].max(0.), q[3]]
    })
}
fn solarize(mut b: Buf, p: &Params) -> Buf {
    let (th, so, a, mo) = (p.f("threshold") / 100., p.f("soft") / 100. * 0.5 + 0.01, p.f("amount") / 100., p.b("mono"));
    let f = |v: f32| { let k = smooth(th - so, th + so, v); lerp(v, 1. - v, k) };
    b.map_rgb(|c| { let c0 = c; let c = if mo { [lum3(c); 3] } else { c }; mix3(c0, c.map(|v| f(v.clamp(0., 1.))), a) });
    b
}
fn bandpass(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (lo, hi, g, m) = (p.f("small") * s, p.f("large") * s, p.f("gain"), p.i("mode"));
    let (a, z) = rayon::join(|| if lo > 0.2 { gauss(&b, lo, lo, true) } else { b.clone() }, || gauss(&b, hi.max(lo + 0.3), hi.max(lo + 0.3), true));
    let w = b.w;
    let mut o = b;
    o.map(|x, y, q| {
        let i = y * w + x;
        let d: [f32; 3] = std::array::from_fn(|k| (a.px[i][k] - z.px[i][k]) * g);
        let v = match m { 0 => d.map(|d| d + 0.5 * q[3]), 1 => std::array::from_fn(|k| q[k] + d[k]), _ => d.map(|d| d.abs()) };
        [v[0].max(0.).min(q[3]), v[1].max(0.).min(q[3]), v[2].max(0.).min(q[3]), q[3]]
    });
    o
}
fn prism(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (n, of, a, ch, op, c, cl, bl) = (p.i("count").clamp(1, 16), p.f("offset") * s, p.f("angle").to_radians(), p.f("chroma") / 100., p.f("opacity") / 100., b.to_px(p.v2("center")), p.f("clear") / 100. * b.w.min(b.h) as f32 / 2., p.f("blur") * s);
    let g = if bl > 0.3 { gauss(&b, bl, bl, true) } else { b.clone() };
    let e = ch * of * 0.12;
    b.gen(|x, y| {
        let (dx, dy) = (x - c[0], y - c[1]);
        let q = b.sample_clamp(x, y);
        let k = smooth(cl, cl * 1.6 + 40. * s, dx.hypot(dy)) * op;
        if k <= 0. { return q }
        // Tiap sisi prisma membiaskan gambar ke arahnya sendiri.
        let t = (dy.atan2(dx) - a).rem_euclid(TAU) / TAU * n as f32;
        let (i, f) = (t.floor(), t.fract());
        let get = |i: f32| { let r = a + (i + 0.5) * TAU / n as f32; let (sn, cs) = r.sin_cos(); let v = |o: f32| g.sample_clamp(x - cs * (of + o), y - sn * (of + o)); let m = v(0.); [v(e)[0], m[1], v(-e)[2], m[3]] };
        let v = mix(get(i), get((i + if f > 0.5 { 1. } else { -1. }).rem_euclid(n as f32)), smooth(0.44, 0.5, (f - 0.5).abs()) * 0.5);
        let l = [q[0].max(v[0] * 0.95), q[1].max(v[1] * 0.95), q[2].max(v[2] * 0.95), q[3]];
        mix(q, mix(v, l, 0.45), k)
    })
}
fn relief(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let (h, r, li, a, ch) = (p.f("height") * s, p.f("smooth") * s, p.f("light") / 100., p.f("angle").to_radians(), p.f("chroma") / 100.);
    let own = p.n("map") < 1.;
    let src = if own { Some(Arc::new(b.clone())) } else { other(cx, p, "map", s) };
    let Some(src) = src else { return b };
    let mut m = b.like();
    let (dx, dy) = (b.ox - src.ox, b.oy - src.oy);
    m.map(|x, y, _| { let q = src.get(x as i32 + dx, y as i32 + dy); let v = luma(q) * if own { 1. } else { 0.6 } + if own { 0. } else { q[3] * 0.4 }; [v, v, v, 1.] });
    let m = gauss(&m, r.max(0.5), r.max(0.5), true);
    let (sn, cs) = a.sin_cos();
    let k = (r.max(1.)).min(12.);
    b.gen(|x, y| {
        let (i, j) = (x as i32, y as i32);
        let (gx, gy) = ((m.clamped(i + 1, j)[0] - m.clamped(i - 1, j)[0]) * k, (m.clamped(i, j + 1)[0] - m.clamped(i, j - 1)[0]) * k);
        let g = |o: f32| b.sample_clamp(x + gx * h * o, y + gy * h * o);
        let q = if ch > 0. { let c = g(1.); [g(1. + ch * 0.25)[0], c[1], g(1. - ch * 0.25)[2], c[3]] } else { g(1.) };
        let d = (gx * cs + gy * sn) * 3.;
        let sp = (d.max(0.).powi(2) * 2.5).min(1.) * li;
        let q = [q[0] * (1. + d.min(0.) * li * 0.6).max(0.), q[1] * (1. + d.min(0.) * li * 0.6).max(0.), q[2] * (1. + d.min(0.) * li * 0.6).max(0.), q[3]];
        let v = light(q, [sp * q[3]; 3]);
        [v[0], v[1], v[2], q[3]]
    })
}
fn specglow(b: Buf, p: &Params) -> Buf {
    let (th, r, n, a, st, ph) = (p.f("threshold") / 100., p.f("radius") * b.scale, p.f("rings"), p.f("amount") / 100., p.f("sat") / 100., p.f("phase") / 360.);
    let b = b.pad(pad_for(r * 1.5));
    let h = hot(&b, th - 0.1, (th + 0.1).min(1.));
    let (f, g) = rayon::join(|| gauss(&h, r * 0.45, r * 0.45, false), || gauss(&h, r, r, false));
    let w = b.w;
    let mut o = b;
    o.map(|x, y, q| {
        let i = y * w + x;
        let v = (luma(f.px[i]) * 0.5 + luma(g.px[i]) * 0.9).min(1.);
        if v < 2e-3 { return q }
        // Jarak dari sumber dibaca dari peluruhan cahaya, lalu diberi warna pelangi.
        let d = -(v + 1e-4).ln() * 0.32;
        let c = mix3([1.; 3], wheel_rgb((d * n + ph).rem_euclid(1.)), st);
        let k = v.powf(0.65) * a * (0.55 + 0.45 * (d * n * TAU).cos());
        light(q, c.map(|c| 1. - (-c * k * 1.3).exp()))
    });
    o
}
fn darkglow(b: Buf, p: &Params) -> Buf {
    let (th, r, a, c) = (p.f("threshold") / 100., p.f("radius") * b.scale, p.f("amount") / 100., rgb(p.c("color")));
    let mut m = b.clone();
    m.map(|_, _, q| { let l = if q[3] > 0. { luma(q) / q[3] } else { 1. }; let k = (1. - smooth(th - 0.15, th + 0.1, l)) * q[3]; [k, k, k, k] });
    let m = gauss(&m, r, r, true);
    let w = b.w;
    let mut o = b;
    o.map(|x, y, q| { let k = (m.px[y * w + x][0] * a).min(1.); [lerp(q[0], q[0] * c[0], k), lerp(q[1], q[1] * c[1], k), lerp(q[2], q[2] * c[2], k), q[3]] });
    o
}

// ---------- Distorsi ----------
fn droplets(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    let (n, z, rf, runs, sp, fog, shi, sd) = (p.i("count").min(5000) as u64, p.f("size") * s, p.f("refract") / 100., p.i("runs").min(400) as u64, p.n("speed"), p.f("fog") * s, p.f("shine") / 100., p.n("seed") as u64);
    let (w, h) = (b.w as f32, b.h as f32);
    let _ = cx;
    // Tiap tetes: pusat, jari-jari, lonjong. Jejak tetes yang mengalir membersihkan embun.
    let mut dr: Vec<[f32; 4]> = (0..n).map(|i| { let r = |k: u64| rnd(sd ^ 0xD20B, i * 6 + k) as f32; [r(0) * w, r(1) * h, z * 0.5 * (0.22 + 0.78 * r(2).powi(3)), 1. + 0.25 * r(3)] }).collect();
    let mut clear = Buf::at(b.w, b.h, 0, 0, 1.);
    let mut ln = vec![];
    for i in 0..runs {
        let ph = lt * sp * (0.12 + 0.2 * rnd(sd, i * 3 + 9000)) + rnd(sd, i * 3 + 9001);
        let (k, u) = (ph.floor() as u64, ph.fract() as f32);
        let q = hash(sd ^ (i * 7919 + k));
        let x0 = rnd(q, 0) as f32 * w;
        let r = z * (0.35 + 0.3 * rnd(q, 1) as f32);
        // Tetes tersendat: diam sebentar lalu meluncur.
        let path = |u: f32| { let t = u * 6.; let e = (t.floor() + smooth(0.25, 1., t.fract())) / 6.; let y = -r * 2. + e * (h + r * 4.); [x0 + noise3(y / (z * 6.), i as f32 * 3.7, k as f32, 44) * z * 1.6, y] };
        let head = path(u);
        dr.push([head[0], head[1], r, 1.35]);
        let m = 26;
        for j in 0..m { let (a, e) = (u * j as f32 / m as f32, u * (j + 1) as f32 / m as f32); let f = (j + 1) as f32 / m as f32; ln.push((path(a), path(e), r * (0.35 + 0.35 * f), [f, f, f, f])); if rnd(q, 20 + j) < 0.4 { let v = path(a); dr.push([v[0] + (rnd(q, 60 + j) as f32 - 0.5) * r, v[1], r * 0.22 * (0.4 + rnd(q, 90 + j) as f32), 1.1]) } }
    }
    crate::fx3::lines(&mut clear, &ln, false);
    let bg = if fog > 0.3 { gauss(&b, fog, fog, true) } else { b.clone() };
    let bw = b.w;
    let mut nm = Buf::at(b.w, b.h, 0, 0, 1.);
    nm.px.par_chunks_mut(bw.max(1)).enumerate().for_each(|(y, row)| for q in &dr {
        let dy = (y as f32 + 0.5 - q[1]) / (q[2] * q[3]);
        if dy.abs() > 1. { continue }
        let (x0, x1) = ((q[0] - q[2]).max(0.) as usize, ((q[0] + q[2] + 1.).max(0.) as usize).min(bw));
        for (x, d) in row.iter_mut().enumerate().take(x1).skip(x0) {
            let dx = (x as f32 + 0.5 - q[0]) / q[2];
            // Bagian atas lebih runcing daripada bawah.
            let dx = dx * (1. - dy.min(0.) * 0.35 * (q[3] - 1.) * 2.);
            let e = dx * dx + dy * dy;
            if e < 1. { let m = smooth(1., 1. - (2.5 / q[2]).min(0.5), e.sqrt()); if m > d[2] { *d = [dx, dy, m, q[2]] } }
        }
    });
    let mut o = b.clone();
    o.map(|x, y, q| {
        let i = y * bw + x;
        let base = mix(bg.px[i], q, clear.px[i][3].clamp(0., 1.) * 0.85);
        let [nx, ny, m, r] = nm.px[i];
        if m <= 0. { return base }
        // Tetes adalah lensa kecil: gambar di dalamnya terbalik dan melebar.
        let e = nx.hypot(ny);
        let k = (0.35 + e * e * 1.4) * r * 4.5 * rf;
        let v = b.sample_clamp(x as f32 + 0.5 - nx * k, y as f32 + 0.5 - ny * k);
        let sh = 1. - smooth(0.62, 1., e) * 0.55;
        let hl = (smooth(0.34, 0.12, (nx + 0.38).hypot(ny + 0.42)) + smooth(0.78, 0.95, e) * smooth(0.2, 0.9, ny) * 0.5) * shi;
        let v = light([v[0] * sh, v[1] * sh, v[2] * sh, v[3]], [hl * v[3]; 3]);
        mix(base, [v[0], v[1], v[2], q[3].max(base[3])], m)
    });
    o
}
fn infzoom(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let b = canvas(b, cx);
    let (c, ra, sp, so) = (b.to_px(p.v2("center")), p.f("ratio").max(1.2), p.f("spiral").to_radians(), p.f("soft") / 100.);
    let z = (lt * p.n("speed") + p.n("phase")).rem_euclid(1.) as f32;
    let (w, h) = (b.w as f32 / 2., b.h as f32 / 2.);
    let mips = crate::fx4::chain(&Arc::new(b.clone()));
    b.gen(|x, y| {
        let mut o = [0f32; 4];
        // Dari salinan terbesar ke terkecil; tepinya melebur ke salinan di belakangnya.
        for k in -1..8 {
            let e = k as f32 - z;
            let m = ra.powf(-e);
            let (u, v) = rot2(x - c[0], y - c[1], -sp * e);
            let (u, v) = (u / m, v / m);
            let d = ((c[0] + u - w).abs() / w).max((c[1] + v - h).abs() / h);
            let a = if k == -1 { 1. } else { 1. - smooth(1. - so * 0.7, 1., d) };
            if a <= 0. { break }
            let l = (-m.log2()).max(0.);
            let i = (l as usize).min(mips.len() - 1);
            let q = &mips[i];
            let f = q.w as f32 / b.w as f32;
            let s = q.sample_clamp((c[0] + u).rem_euclid(b.w as f32) * f, (c[1] + v).rem_euclid(b.h as f32) * f);
            o = mix(o, s, a);
            if d * m < 0.002 { break }
        }
        o
    })
}
fn parallax(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (n, a, de, sh, zo, sd_, ra, sd) = (p.i("count").max(1), p.f("angle").to_radians(), p.f("depth") * s, p.f("shift") / 100., p.f("zoom") / 100., p.f("shadow") / 100., p.f("random") / 100., p.n("seed") as u64);
    let c = [b.w as f32 / 2., b.h as f32 / 2.];
    let (sn, cs) = a.sin_cos();
    let ex = c[0] * cs.abs() + c[1] * sn.abs();
    let wd = 2. * ex / n as f32;
    let dep = |i: i32| if i < 0 || i >= n as i32 { -9. } else { lerp(((i as f32 / (n.max(2) - 1) as f32) * 2. - 1.) * 1., rnd(sd ^ 0x9A, i as u64) as f32 * 2. - 1., ra) };
    b.gen(|x, y| {
        let (u, _) = rot2(x - c[0], y - c[1], -a);
        let f = (u + ex) / wd;
        let i = (f.floor() as i32).clamp(0, n as i32 - 1);
        let d = dep(i);
        let z = 1. + (d * 0.5 + 0.5) * zo;
        let o = d * (de * 0.4 + sh * de);
        let (px, py) = (c[0] + (x - c[0]) / z - o * -sn, c[1] + (y - c[1]) / z - o * cs);
        let q = b.sample_clamp(px, py);
        // Lembar yang lebih dekat menjatuhkan bayangan ke tetangganya.
        let g = f - i as f32;
        let w = (0.22f32).min(26. * s / wd);
        let k = |j: i32, e: f32| { let k = (dep(j) - d).max(0.).min(1.); k * (1. - smooth(0., w, e)) };
        let t = 1. - (k(i - 1, g) + k(i + 1, 1. - g)).min(1.) * sd_ * 0.75;
        [q[0] * t, q[1] * t, q[2] * t, q[3]]
    })
}
fn magnify(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (c, r, z, cu, rim, rc, sh, ch) = (b.to_px(p.v2("center")), (p.f("radius") * s).max(1.), (p.f("zoom") / 100.).max(0.1), p.f("curve") / 100., p.f("rim") * s, rgb(p.c("rim_color")), p.f("shadow") / 100., p.f("chroma") / 100.);
    b.gen(|x, y| {
        let (dx, dy) = (x - c[0], y - c[1]);
        let d = dx.hypot(dy);
        let base = b.sample(x, y);
        let e = (d / r).min(1.);
        let g = |k: f32| { let m = lerp(1. / z, 1., cu * e.powi(3)) * k; b.sample_clamp(c[0] + dx * m, c[1] + dy * m) };
        let v = g(1.);
        let k = ch * e * e * 0.05;
        let inner = if k > 0. { [g(1. - k)[0], v[1], g(1. + k)[2], v[3]] } else { v };
        // Bayangan jatuh ke kanan bawah.
        let ds = ((dx - r * 0.06).hypot(dy - r * 0.1) - r - rim).max(0.) / (r * 0.22 + 1.);
        let t = 1. - sh * (1. - ds).clamp(0., 1.).powi(2);
        let out = [base[0] * t, base[1] * t, base[2] * t, base[3].max((1. - t) * 0.999)];
        let a = smooth(r + 0.7, r - 0.7, d);
        let q = mix(out, inner, a);
        if rim > 0.2 { let m = smooth(rim / 2. + 0.7, rim / 2. - 0.7, (d - r - rim / 2.).abs()); let l = 0.62 + 0.38 * ((-dx - dy * 1.4) / d.max(1.) * 0.58) + 0.25 * (1. - ((d - r - rim / 2.) / rim * 2.).abs()); mix(q, [rc[0] * l, rc[1] * l, rc[2] * l, 1.], m) } else { q }
    })
}

// ---------- Lembar 3D ----------
fn floor(b: Buf, p: &Params, lt: f64) -> Buf {
    let s = b.scale;
    let (gap, op, fa, bl, ri, t, sk) = (p.f("gap") * s, p.f("opacity") / 100., p.f("fade") / 100., p.f("blur") * s, p.f("ripple") * s, lt as f32 * p.f("speed"), (p.f("skew") / 100.).max(0.05));
    let rows: Vec<bool> = b.px.par_chunks(b.w.max(1)).map(|r| r.iter().any(|q| q[3] > 0.05)).collect();
    let (Some(y0), Some(y1)) = (rows.iter().position(|r| *r), rows.iter().rposition(|r| *r)) else { return b };
    let ht = (y1 + 1 - y0) as f32;
    let base = y1 as f32 + 1. + gap;
    let ex = ((ht * fa * sk + gap).max(0.) as usize).min(6000);
    let mut o = b.window(b.ox, b.oy, b.w, b.h + ex);
    let src = if bl > 0.3 { gauss(&o, bl, bl, false) } else { o.clone() };
    let near = o.clone();
    o.map(|x, y, q| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let d = py - base;
        if d <= 0. { return q }
        let f = d / (ht * sk);
        let k = op * (1. - smooth(0., fa.max(0.01), f));
        if k <= 0. { return q }
        let w = if ri > 0. { (d / (9. * s) * (1. - f * 0.4) - t * 4. + noise3(px / (140. * s), d / (60. * s), t, 3) * 2.).sin() * ri * (0.2 + f) } else { 0. };
        let sy = y1 as f32 + 1. - d / sk;
        // Makin jauh dari lantai makin kabur.
        let v = mix(near.sample(px + w, sy), src.sample(px + w, sy), (f * 3.).min(1.));
        over(q, mul(v, k))
    });
    o
}
fn pageturn(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let b = canvas(b, cx);
    let (w, h, s) = (b.w as f32, b.h as f32, b.scale);
    let r = (p.f("radius") * s).max(1.);
    let (co, dir) = match p.i("corner") { 0 => ([0., 0.], [w, h]), 1 => ([w, 0.], [-w, h]), 2 => ([0., h], [w, -h]), 3 => ([w, h], [-w, -h]), 4 => ([0., h / 2.], [1., 0.]), _ => ([w, h / 2.], [-1., 0.]) };
    let (dx, dy) = rot2(dir[0], dir[1], p.f("angle").to_radians());
    let l = dx.hypot(dy).max(1e-6);
    let (dx, dy) = (dx / l, dy / l);
    // Jarak terjauh halaman dari sudut lipatan, sehingga 100% = seluruhnya terbalik keluar.
    let cs = [[0., 0.], [w, 0.], [0., h], [w, h]].map(|q: [f32; 2]| (q[0] - co[0]) * dx + (q[1] - co[1]) * dy);
    let (lo, hi) = (cs.iter().copied().fold(f32::MAX, f32::min), cs.iter().copied().fold(f32::MIN, f32::max));
    let cr = lo + (hi - lo + PI * r) * (p.f("done") / 100.).clamp(0., 1.);
    if cr <= lo { return b }
    let (bo, bc, bt, li) = (p.f("back") / 100., p.c("back_color"), p.f("tint") / 100., p.f("light") / 100.);
    let nx = other(cx, p, "next", s);
    b.gen(|x, y| {
        let m = (x - co[0]) * dx + (y - co[1]) * dy;
        let at = |k: f32| { let (u, v) = (x + (k - m) * dx, y + (k - m) * dy); if u < 0. || v < 0. || u > w || v > h { [0.; 4] } else { b.sample(u, v) } };
        let back = |k: f32, sh: f32| { let q = at(k); let c = mix(q, [bc[0] * q[3], bc[1] * q[3], bc[2] * q[3], q[3]], bt); [c[0] * sh * bo, c[1] * sh * bo, c[2] * sh * bo, c[3] * bo] };
        let below = nx.as_ref().map_or([0.; 4], |n| n.sample(x + (b.ox - n.ox) as f32, y + (b.oy - n.oy) as f32));
        if m < cr - r {
            // Halaman sudah terangkat; bayangan gulungan jatuh ke halaman berikutnya.
            let k = 1. - li * 0.5 * (1. - smooth(0., r * 1.2, cr - r - m));
            return [below[0] * k, below[1] * k, below[2] * k, below[3]];
        }
        if m < cr {
            let t = ((cr - m) / r).clamp(0., 1.).asin();
            let up = back(cr - (PI - t) * r, 1. - li * (0.75 * (t / (PI / 2.)).powi(2)) + li * 0.1);
            let lw = { let q = at(cr - t * r); let k = 1. - li * 0.7 * (t / (PI / 2.)); [q[0] * k, q[1] * k, q[2] * k, q[3]] };
            return over(up, over(lw, below));
        }
        let q = at(m);
        let f = cr - PI * r - (m - cr);
        let top = back(f, 1. - li * 0.15);
        // Bayangan lembut di sekitar lembar yang melayang.
        let edge = back(f + r * 0.8, 1.)[3];
        let k = 1. - li * 0.4 * if f < lo { edge } else { (1. - smooth(0., r * 2.5, m - cr)) * 0.6 };
        over(top, [q[0] * k, q[1] * k, q[2] * k, q[3]])
    })
}
fn globe(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let b = canvas(b, cx);
    let r = p.f("radius") / 100. * b.w.min(b.h) as f32;
    let c = b.to_px(p.v2("center"));
    let (rx, ry, rz) = (p.f("rx").to_radians(), p.f("ry").to_radians(), p.f("rz").to_radians());
    let m = glam::Mat3::from_euler(glam::EulerRot::ZXY, rz, rx, ry).transpose();
    let (n, side, sd, sp) = (p.f("repeat").max(0.1), p.i("side"), p.f("shade") / 100., p.f("shine") / 100.);
    let l = { let a = p.f("light").to_radians(); glam::Vec3::new(a.sin() * 0.8, -0.55, -0.75 * a.cos().abs() - 0.2).normalize() };
    let mips = crate::fx4::chain(&Arc::new(b.clone()));
    let (w, h) = (b.w as f32, b.h as f32);
    b.gen(|x, y| {
        let (u, v) = ((x - c[0]) / r, (y - c[1]) / r);
        let d = u * u + v * v;
        let e = 1.5 / r;
        if d >= (1. + e).powi(2) { return [0.; 4] }
        let al = smooth(1. + e, 1. - e, d.sqrt());
        let z = (1. - d).max(0.).sqrt();
        let face = |z: f32| {
            let n0 = glam::Vec3::new(u, v, -z);
            let q = m * n0;
            let (lon, lat) = (q.x.atan2(-q.z) / TAU, q.y.clamp(-1., 1.).asin() / PI + 0.5);
            let dens = n * w / (TAU * r) / z.abs().max(0.15);
            let i = (dens.log2().max(0.) as usize).min(mips.len() - 1);
            let t = &mips[i];
            let s = t.sample_clamp((lon * n + 0.5).rem_euclid(1.) * t.w as f32, lat * t.h as f32);
            let li = n0.dot(l).max(0.);
            let li = if z < 0. { 0.55 } else { li };
            let hv = (l + glam::Vec3::NEG_Z).normalize();
            let hl = if z > 0. { n0.dot(hv).max(0.).powf(40.) * sp } else { 0. };
            let k = lerp(1., 0.18 + 0.95 * li, sd);
            [s[0] * k + hl * s[3], s[1] * k + hl * s[3], s[2] * k + hl * s[3], s[3]].map(|v| v.min(1.))
        };
        let _ = h;
        let f = match side { 1 => face(z), 2 => face(-z), _ => { let a = face(z); if a[3] < 0.999 { over(a, face(-z)) } else { a } } };
        mul(f, al)
    })
}
fn card3d(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    use glam::Vec3;
    let b = canvas(b, cx);
    let (sw, ti, ro, le) = (p.f("swivel").to_radians(), p.f("tilt").to_radians(), p.f("roll").to_radians(), (p.f("lens") / 100.).max(0.01));
    let (w, h) = (b.w as f32, b.h as f32);
    let f = w * 1.4 / le;
    let dist = f + p.f("distance") * b.scale;
    let m = glam::Mat3::from_euler(glam::EulerRot::YXZ, sw, -ti, ro);
    let (ax, ay, n) = (m * Vec3::X, m * Vec3::Y, m * Vec3::Z);
    let o = Vec3::new(0., 0., dist.max(1.));
    let (sp, bk) = (p.f("shine") / 100., p.b("back"));
    if n.z < 0. && !bk { return b.like() }
    let c = [w / 2., h / 2.];
    let hl = Vec3::new(-0.35, -0.5, -0.8).normalize();
    let mips = crate::fx4::chain(&Arc::new(b.clone()));
    b.gen(|x, y| {
        let d = Vec3::new(x - c[0], y - c[1], f);
        let dn = d.dot(n);
        if dn.abs() < 1e-4 { return [0.; 4] }
        let t = o.dot(n) / dn;
        if t <= 0. { return [0.; 4] }
        let q = d * t - o;
        let (u, v) = (q.dot(ax) + c[0], q.dot(ay) + c[1]);
        if u < -1. || v < -1. || u > w + 1. || v > h + 1. { return [0.; 4] }
        // Kerapatan texel di titik ini menentukan tingkat pengecilan.
        let den = (t * f / dn.abs()).max(1e-3) * n.length();
        let i = ((den * 0.85).log2().round().max(0.) as usize).min(mips.len() - 1);
        let g = &mips[i];
        let k = g.w as f32 / w;
        let s = g.sample(u * k, v * g.h as f32 / h);
        if sp <= 0. { return s }
        let r = d.normalize() - n * 2. * d.normalize().dot(n);
        let g = r.dot(-hl).max(0.).max(r.dot(hl)).powf(24.) * sp;
        let v = light(s, [g * s[3]; 3]);
        [v[0], v[1], v[2], s[3]]
    })
}

// ---------- Transisi ----------
fn patwipe(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let t = (p.f("done") / 100.).clamp(0., 1.);
    if t <= 0. { return b }
    if t >= 1. { return b.like() }
    let s = b.scale;
    let (ty, z, so, a, sp, bo, c, inv, sd) = (p.i("type"), p.f("size").max(1.), p.f("soft") / 100. * 0.6 + 0.012, p.f("angle").to_radians(), p.f("spread") / 100., p.f("border") / p.f("size").max(1.), rgb(p.c("color")), p.b("invert"), p.n("seed") as u64);
    let (w, h) = (cx.size[0] as f32, cx.size[1] as f32);
    let (x0, y0) = (b.ox as f32, b.oy as f32);
    let dir = |u: f32, v: f32| { let (q, _) = rot2(u, v, -a); let e = (w * a.cos().abs() + h * a.sin().abs()) / 2.; (q / e.max(1.) * 0.5 + 0.5).clamp(0., 1.) };
    let r2 = |i: f32, j: f32| rnd(hash(sd ^ (i as i64 as u64).wrapping_mul(0x9E37_79B1) ^ (j as i64 as u64).wrapping_mul(0xC2B2_AE3D)), 1) as f32;
    // Tiap pola memberi waktu hilang 0..1: bentuk di dalam sel ditambah giliran selnya.
    let f = |x: f32, y: f32| -> f32 {
        let (u, v) = (x - w / 2., y - h / 2.);
        let (gu, gv) = rot2(u, v, -a);
        let (i, j) = ((gu / z).floor(), (gv / z).floor());
        let (fu, fv) = (gu / z - i - 0.5, gv / z - j - 0.5);
        let cell = |k: f32| { let (cu, cv) = rot2((i + 0.5) * z, (j + 0.5) * z, a); k * (1. - sp) + dir(cu, cv) * sp };
        match ty {
            0 => { let k = (gv / z).floor(); let q = (gu / w.max(h) + 0.5).clamp(0., 1.); let q = if (k as i64).rem_euclid(2) == 0 { q } else { 1. - q }; q * (1. - sp * 0.5) + r2(k, 0.) * sp * 0.5 }
            1 => cell(if (i + j).rem_euclid(2.) < 1. { (fu + 0.5) * 0.5 } else { 0.5 + (0.5 - fu) * 0.5 }),
            2 => cell(fu.hypot(fv) / 0.7072),
            3 => cell(fu.abs() + fv.abs()),
            4 => { let d = u.hypot(v); let t = v.atan2(u) + a; let k = TAU / 5.; let q = k / 2. - ((t + PI / 2.).rem_euclid(k) - k / 2.).abs(); let (r, b_) = (0.42f32, k / 2.); let n = [r * b_.sin(), 1. - r * b_.cos()]; d * (q.cos() * n[0] + q.sin() * n[1]) / n[0] / (w.hypot(h) / 2. / r) }
            5 => { let d = u.hypot(v) / (w.hypot(h) / 2.); let t = ((v.atan2(u) + a) / TAU).rem_euclid(1.); let n = (w.hypot(h) / 2. / z).max(1.); ((d * n - t).floor() + 1. + t) / (n + 2.) }
            6 => { let q = (gv / z * 2.).rem_euclid(2.); let q = (q - 1.).abs(); (gu + (q - 0.5) * z) / (w * a.cos().abs() + h * a.sin().abs() + z) + 0.5 }
            7 => { let n = fbm(x / z, y / z, sd as f32, 5, 33) * 0.95 + 0.5; n * (1. - sp * 0.6) + dir(u, v) * sp * 0.6 }
            8 => r2(i, j) * (1. - sp) + dir(u, v) * sp,
            9 => { let q = [2. / 3. * gu / z, (-gu / 3. + 3f32.sqrt() / 3. * gv) / z]; let (cx_, cz) = (q[0], q[1]); let cy = -cx_ - cz; let (mut rx, ry, mut rz) = (cx_.round(), cy.round(), cz.round()); let (ex, ey, ez) = ((rx - cx_).abs(), (ry - cy).abs(), (rz - cz).abs()); if ex > ey && ex > ez { rx = -ry - rz } else if ez >= ey { rz = -rx - ry } let (hx, hy) = (z * 1.5 * rx, z * 3f32.sqrt() * (rz + rx / 2.)); let d = { let (du, dv) = ((gu - hx).abs(), (gv - hy).abs()); (du * 0.866 + dv * 0.5).max(dv) / (z * 0.866) }; let (cu, cv) = rot2(hx, hy, a); d * (1. - sp) + dir(cu, cv) * sp }
            10 => { let n = (w.max(h) / z).max(2.).round(); let q = (v.atan2(u) + a + PI / 2.).rem_euclid(TAU) / TAU * n; let k = q.floor(); q.fract() * (1. - sp) + k / n * sp }
            _ => { let o = (i + j).rem_euclid(2.) < 1.; let q = if o { fv + 0.5 } else { fu + 0.5 }; cell(q * 0.6 + if o { 0. } else { 0.4 }) }
        }.clamp(0., 1.)
    };
    let e = t * (1. + 2. * so + bo) - so;
    let mut o = b;
    o.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let v = f((x as f32 + 0.5 + x0) / s, (y as f32 + 0.5 + y0) / s);
        let v = if inv { 1. - v } else { v };
        let k = smooth(e - so - bo, e + so - bo, v);
        if bo > 0. { let m = 1. - smooth(e - so, e + so, v); let q = [lerp(q[0], c[0] * q[3], m), lerp(q[1], c[1] * q[3], m), lerp(q[2], c[2] * q[3], m), q[3]]; mul(q, k) } else { mul(q, k) }
    });
    o
}
fn fxdissolve(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let t = (p.f("done") / 100.).clamp(0., 1.);
    let to = other(cx, p, "to", b.scale).map(|q| if (q.w, q.h, q.ox, q.oy) == (b.w, b.h, b.ox, b.oy) { (*q).clone() } else { q.window(b.ox, b.oy, b.w, b.h) });
    if t <= 0. { return b }
    if t >= 1. { return to.unwrap_or_else(|| b.like()) }
    let (ty, k, s, sd) = (p.i("type"), p.f("strength") / 100., b.scale, p.n("seed") as u64);
    // Efek memuncak di tengah transisi, tepat saat kedua gambar bertukar.
    let e = (t * PI).sin().powf(1.3) * k;
    let (w, h) = (b.w as f32, b.h as f32);
    let c = [w / 2., h / 2.];
    let u = w.max(h);
    let run = |q: &Buf, side: f32| -> Buf {
        let warp = |f: &(dyn Fn(f32, f32) -> (f32, f32) + Sync)| q.gen(|x, y| { let (a, b_) = f(x, y); q.sample_clamp(a, b_) });
        match ty {
            0 => gauss(q, e * u * 0.03, e * u * 0.03, true),
            1 => { let r = e * u * 0.035; let mut m = q.clone(); m.map(|_, _, q| { let g = 1. + 3. * smooth(0.7, 1., luma(q)); [q[0] * g, q[1] * g, q[2] * g, q[3] * g] }); let mut o = box_blur(&m, r, r * 0.6, 2, true); o.map(|_, _, q| if q[3] > 1. { q.map(|v| v / q[3]) } else { q }); o }
            2 => warp(&|x, y| { let (dx, dy) = (x - c[0], y - c[1]); let d = dx.hypot(dy); let a = (d / u * 60. - t * 22.).sin() * e * u * 0.022; (x + dx / d.max(1.) * a, y + dy / d.max(1.) * a) }),
            3 => warp(&|x, y| { let (dx, dy) = (x - c[0], y - c[1]); let d = (1. - dx.hypot(dy) / (u * 0.62)).max(0.); let (a, b_) = rot2(dx, dy, d * d * e * 7. * side); (c[0] + a, c[1] + b_) }),
            4 => { let i = (t * 14.) as f64; let (ax, ay) = (noise1(i, sd) as f32 * e * u * 0.09, noise1(i, sd ^ 9) as f32 * e * u * 0.09); let q2 = q.gen(|x, y| { let mut o = [0f32; 4]; for j in 0..8 { let f = j as f32 / 7. - 0.5; let v = q.sample_clamp(x + ax * (1. + f * 0.5), y + ay * (1. + f * 0.5)); for k in 0..4 { o[k] += v[k] / 8. } } o }); q2 }
            5 => { let h_ = hot(q, 0.55 - 0.35 * e.min(1.), 0.95); let g = gauss(&h_, u * 0.08, u * 0.004, true); let g2 = gauss(&h_, u * 0.03, u * 0.03, true); let bw = q.w; let mut o = q.clone(); o.map(|x, y, q| { let i = y * bw + x; let l = |k: usize| (g.px[i][k] * 1.6 + g2.px[i][k]) * e * 2.2; let v = light(q, [l(0), l(1), l(2) * 1.15].map(|v| 1. - (-v).exp())); [v[0], v[1], v[2], q[3].max(v[3] * q[3])] }); o }
            6 => q.gen(|x, y| { let mut o = [0f32; 4]; let n = 28; for i in 0..n { let f = 1. - e.min(1.6) * 0.45 * i as f32 / n as f32; let v = q.sample_clamp(c[0] + (x - c[0]) * f, c[1] + (y - c[1]) * f); let g = 1. + smooth(0.5, 1., luma(v)) * e * 2.; for k in 0..3 { o[k] += v[k] * g } o[3] += v[3] } let a = o[3] / n as f32; [(o[0] / n as f32).min(a), (o[1] / n as f32).min(a), (o[2] / n as f32).min(a), a] }),
            7 => { let z = (e * u * 0.05).max(1.); let g = gauss(q, z * 0.25, z * 0.25, true); q.gen(|x, y| g.sample_clamp(((x / z).floor() + 0.5) * z, ((y / z).floor() + 0.5) * z)) }
            8 => { let d = e * u * 0.05; q.gen(|x, y| { let g = q.sample_clamp(x, y); [q.sample_clamp(x + d, y)[0], g[1], q.sample_clamp(x - d, y)[2], g[3]] }) }
            10 => warp(&|x, y| (c[0] + (x - c[0]) / (1. + e * 6.), y)),
            11 => { let i = (t * 24.) as u64; let z = u * 0.025; q.gen(|x, y| { let j = (y / z).floor() as u64; let id = hash(sd ^ (j * 977 + i)); let on = (rnd(id, 0) as f32) < e.min(1.) * 0.8; let d = if on { (rnd(id, 1) as f32 - 0.5) * e * u * 0.3 } else { 0. }; let g = q.sample_clamp(x + d, y); let c = e * 12. * s; [q.sample_clamp(x + d + c, y)[0], g[1], q.sample_clamp(x + d - c, y)[2], g[3]] }) }
            13 => { let z = e * u * 0.03; q.gen(|x, y| { let id = hash(((x as u64) << 24) ^ y as u64 ^ sd); q.sample_clamp(x + (rnd(id, 0) as f32 - 0.5) * z * 2., y + (rnd(id, 1) as f32 - 0.5) * z * 2.) }) }
            _ => q.clone(),
        }
    };
    let (a, z) = rayon::join(|| run(&b, 1.), || to.as_ref().map(|q| run(q, -1.)));
    let bw = b.w;
    let mut o = b.like();
    o.map(|x, y, _| {
        let i = y * bw + x;
        let q = a.px[i];
        let v = z.as_ref().map_or([0.; 4], |z| z.px[i]);
        let m = match ty {
            9 => { let l = luma(q); smooth(l * 0.8 - 0.05, l * 0.8 + 0.15, t * 1.05 - 0.03) }
            12 => { let (gx, gy) = (x as f32 / u * 14., y as f32 / u * 14.); let n = noise3(gx, gy, sd as f32, 7) * 0.5 + 0.5; let d = noise3(gx * 2.3, gy * 2.3, 4., 8) * 0.12; smooth(n - 0.04, n + 0.04, t * 1.2 - 0.1 + d) }
            _ => smooth(0.3, 0.7, t),
        };
        mix(q, v, m)
    });
    o
}
fn strobe(mut b: Buf, p: &Params, lt: f64) -> Buf {
    let (d, pe, ra, m, mx, c) = (p.n("duration"), p.n("period").max(0.02), p.f("random") / 100., p.i("mode"), p.f("mix") / 100., rgb(p.c("color")));
    let i = (lt / pe).floor();
    let on = lt - i * pe < d && (rnd(hash(p.n("seed") as u64 ^ i as i64 as u64), 0) as f32) >= ra;
    if !on { return b }
    let k = 1. - mx;
    match m {
        2 => b.map(|_, _, q| mul(q, 1. - k)),
        1 => b.map_rgb(|q| mix3(q, q.map(|v| (1. - v).max(0.)), k)),
        _ => paint(&mut b, |_, _, q| mix3(q, c, k)),
    }
    b
}
