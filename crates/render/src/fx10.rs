//! Efek bawaan yang lazim di After Effects dan belum ada padanannya: kanal, koreksi warna, distorsi, generator,
//! keying, matte, teks angka, waktu, transisi, dan utilitas. Semua ditulis dari nol menurut kegunaannya.
use crate::buf::*;
use crate::fx::{at_time, other, pad_for, rot2, Ctx};
use crate::Buf;
use bm_core::eval::Params;
use bm_core::expr::{hsl_to_rgb, rgb_to_hsl};
use bm_core::noise::{hash, noise3, rnd};
use bm_core::Value;
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};

pub fn time_dependent(k: &str) -> bool {
    matches!(k, "fx.paint" | "fx.blendfx" | "fx.calc" | "fx.comparith" | "fx.compblur" | "fx.setch" | "fx.colorlink" | "fx.diffmatte" | "fx.texturize" | "fx.glasses" | "fx.twister" | "fx.radiowaves" | "fx.scribble" | "fx.writeon" | "fx.noisealpha" | "fx.noisehls" | "fx.scatter" | "fx.drizzle" | "fx.numbers" | "fx.timecode" | "fx.timediff" | "fx.widetime")
}
fn hsl(c: [f32; 3]) -> [f32; 3] { rgb_to_hsl(c[0] as f64, c[1] as f64, c[2] as f64).map(|v| v as f32) }
fn rgb(h: f32, s: f32, l: f32) -> [f32; 3] { hsl_to_rgb((h as f64).rem_euclid(1.), s.clamp(0., 1.) as f64, l as f64).map(|v| v as f32) }
fn lum3(c: [f32; 3]) -> f32 { luma([c[0], c[1], c[2], 1.]) }
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] { std::array::from_fn(|i| lerp(a[i], b[i], t)) }
/// Layer lain di bidang efek ini: posisi piksel buffer `b` → warna.
fn tex<'a>(m: &'a Buf, b: &Buf) -> impl Fn(f32, f32) -> Px + Sync + 'a {
    let (k, ox, oy) = (m.scale / b.scale, b.ox as f32, b.oy as f32);
    move |x, y| m.sample((x + ox) * k - m.ox as f32, (y + oy) * k - m.oy as f32)
}
/// Nilai kanal menurut pilihan: R, G, B, A, Luminance, Hue, Lightness, Saturation, Full On, Full Off.
fn chan(q: Px, k: usize) -> f32 {
    let u = unmul(q);
    match k { 0..=2 => u[k], 3 => q[3], 4 => luma(u), 5 => hsl([u[0], u[1], u[2]])[0], 6 => hsl([u[0], u[1], u[2]])[2], 7 => hsl([u[0], u[1], u[2]])[1], 8 => 1., _ => 0. }
}
fn merge(op: usize, a: f32, b: f32) -> f32 {
    match op { 0 => b, 1 => a + b, 2 => a - b, 3 => a * b, 4 => 1. - (1. - a) * (1. - b), 5 => (a - b).abs(), 6 => a.min(b), 7 => a.max(b), _ => if a < 0.5 { 2. * a * b } else { 1. - 2. * (1. - a) * (1. - b) } }
}
/// Seberapa jauh dua warna, 0 sama sampai ±1; `k`: 0 RGB, 1 Hue, 2 Chroma.
fn far(a: [f32; 3], b: [f32; 3], k: usize) -> f32 {
    match k {
        1 => { let (x, y) = (hsl(a), hsl(b)); let d = (x[0] - y[0]).abs(); let d = d.min(1. - d) * 2.; if x[1] < 0.02 { 1. } else { d } }
        2 => { let f = |c: [f32; 3]| { let l = lum3(c); [c[2] - l, c[0] - l] }; let (x, y) = (f(a), f(b)); (x[0] - y[0]).hypot(x[1] - y[1]) }
        _ => ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() / 1.732,
    }
}
fn near_color(c: [f32; 3], key: [f32; 3], tol: f32, soft: f32, k: usize) -> f32 { 1. - smooth(tol, tol + soft.max(1e-3), far(c, key, k)) }
fn c3(c: Px) -> [f32; 3] { [c[0], c[1], c[2]] }
/// Nilai tengah tiap kanal dalam jendela `r`, dengan cuplikan dibatasi supaya radius besar tetap murah.
fn median(b: &Buf, r: i32) -> Buf {
    let st = (r as f32 / 3.).ceil().max(1.) as i32;
    let of: Vec<i32> = (-r..=r).step_by(st as usize).collect();
    let mut o = b.clone();
    o.map(|x, y, _| {
        let mut v = [[0f32; 64]; 4];
        let mut n = 0;
        for j in &of { for i in &of { if n < 64 { let q = b.clamped(x as i32 + i, y as i32 + j); for c in 0..4 { v[c][n] = q[c] } n += 1 } } }
        v.map(|mut c| *c[..n].select_nth_unstable_by(n / 2, |a, b| a.total_cmp(b)).1)
    });
    o
}
/// Gambar `b` ditarik ke bentuk baru: `f(u, v)` = tujuan titik (0..1) pada buffer.
fn bend(b: &Buf, out: &Buf, n: usize, f: impl Fn(f32, f32) -> [f32; 2] + Sync) -> Buf {
    let mut o = out.like();
    let (w, h) = (b.w as f32, b.h as f32);
    let p: Vec<[f32; 2]> = (0..=n).flat_map(|j| (0..=n).map(move |i| (i, j))).map(|(i, j)| f(i as f32 / n as f32, j as f32 / n as f32)).collect();
    let mut tri = vec![];
    for j in 0..n { for i in 0..n {
        let a = j * (n + 1) + i;
        for t in [[a, a + 1, a + n + 2], [a, a + n + 2, a + n + 1]] { tri.push(t) }
    } }
    let uv = |k: usize| [(k % (n + 1)) as f32 / n as f32 * w, (k / (n + 1)) as f32 / n as f32 * h];
    let ow = o.w.max(1);
    o.px.par_chunks_mut(ow).enumerate().for_each(|(y, row)| {
        let py = y as f32 + 0.5;
        for t in &tri {
            let q = t.map(|k| p[k]);
            if q.iter().any(|q| !q[0].is_finite() || !q[1].is_finite()) { continue }
            let (lo, hi) = (q.iter().map(|q| q[1]).fold(f32::MAX, f32::min), q.iter().map(|q| q[1]).fold(f32::MIN, f32::max));
            if py < lo - 0.01 || py > hi + 0.01 { continue }
            let d = (q[1][0] - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (q[1][1] - q[0][1]);
            if d.abs() < 1e-6 { continue }
            let (x0, x1) = (q.iter().map(|q| q[0]).fold(f32::MAX, f32::min).floor().max(0.), q.iter().map(|q| q[0]).fold(f32::MIN, f32::max).ceil().min(ow as f32));
            let uvs = t.map(uv);
            for x in x0 as usize..x1.max(x0) as usize {
                let px = x as f32 + 0.5;
                let b1 = ((px - q[0][0]) * (q[2][1] - q[0][1]) - (q[2][0] - q[0][0]) * (py - q[0][1])) / d;
                let b2 = ((q[1][0] - q[0][0]) * (py - q[0][1]) - (px - q[0][0]) * (q[1][1] - q[0][1])) / d;
                let b0 = 1. - b1 - b2;
                if b0 < -1e-4 || b1 < -1e-4 || b2 < -1e-4 { continue }
                let c = b.sample(uvs[0][0] * b0 + uvs[1][0] * b1 + uvs[2][0] * b2, uvs[0][1] * b0 + uvs[1][1] * b1 + uvs[2][1] * b2);
                row[x] = over(c, row[x]);
            }
        }
    });
    o
}
/// Teks satu baris pada skala buffer; titik (0, 0) = pangkal teks.
fn label(p: &Params, s: f32, t: String, size: f64, fill: Px, align: usize) -> Option<Buf> {
    let mut g = bm_core::new_group("text", [1.; 2]);
    for (k, v) in [("text", Value::Text(t)), ("font", p.get("font")), ("size", Value::Num(size)), ("align", Value::Num(align as f64)), ("fill", Value::Color(fill.map(|v| v as f64)))] { if let Some(q) = g.prop_mut(k) { q.value = v } }
    crate::text::render(&Params { group: &g, ..*p }, None, s)
}
fn stamp(b: &mut Buf, t: &Buf, at: [f64; 2], op: f32) {
    let (k, a) = (b.scale / t.scale, b.to_px(at));
    b.map(|x, y, q| { let c = t.sample((x as f32 + 0.5 - a[0]) / k - t.ox as f32, (y as f32 + 0.5 - a[1]) / k - t.oy as f32); if c[3] > 0. { over(mul(c, op), q) } else { q } });
}
/// Persentil bawah dan atas tiap kanal (atau luminans saja).
fn range(b: &Buf, lo: f32, hi: f32, one: bool) -> [[f32; 2]; 3] {
    let mut h = [[0u32; 1024]; 3];
    let mut n = 0u32;
    for q in b.px.iter().step_by((b.px.len() / 200_000).max(1)).filter(|q| q[3] > 0.02) {
        let u = unmul(*q);
        n += 1;
        if one { h[0][(luma(u).clamp(0., 1.) * 1023.) as usize] += 1 } else { for c in 0..3 { h[c][(u[c].clamp(0., 1.) * 1023.) as usize] += 1 } }
    }
    if one { h[1] = h[0]; h[2] = h[0] }
    h.map(|h| {
        let f = |t: f32, rev: bool| { let (mut s, want) = (0u32, (n as f32 * t) as u32); for k in 0..1024 { let i = if rev { 1023 - k } else { k }; s += h[i]; if s > want { return i as f32 / 1023. } } if rev { 1. } else { 0. } };
        let (a, z) = (f(lo, false), f(hi, true));
        if z - a < 0.01 { [0., 1.] } else { [a, z] }
    })
}
fn fin(v: f32) -> f32 { if v.is_finite() { v } else { 0. } }

pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (s, lt) = (b.scale, cx.layer.local(cx.t));
    let mut b = b;
    let (sw, sh) = (cx.size[0] as f32 * s, cx.size[1] as f32 * s);
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    match p.group.kind.as_str() {
        "fx.paint" => crate::paint::apply(b, p, cx),
        // ---------- Blur ----------
        "fx.chblur" => {
            let r = ["r", "g", "b", "a"].map(|k| p.f(k) * s);
            let mut b = b.pad(pad_for(r.iter().copied().fold(0., f32::max) * 1.5));
            let v: Vec<Buf> = r.iter().map(|r| if *r > 0.05 { gauss(&b, r / 2., r / 2., p.b("edge")) } else { b.clone() }).collect();
            let w = b.w;
            b.map(|x, y, _| { let i = y * w + x; let a = v[3].px[i][3]; let mut q = [0., 0., 0., a]; for c in 0..3 { let m = v[c].px[i]; q[c] = if m[3] > 1e-4 { m[c] / m[3] * a } else { 0. } } q });
            b
        }
        "fx.crossblur" => {
            let (x, y) = (p.f("x") * s, p.f("y") * s);
            let b = b.pad(pad_for(x.max(y) * 1.5));
            let (h, v) = (gauss(&b, x / 2., 0., false), gauss(&b, 0., y / 2., false));
            let m = p.i("mode");
            let mut o = h;
            o.px.par_iter_mut().zip(&v.px).for_each(|(a, b)| *a = std::array::from_fn(|i| match m { 0 => (a[i] + b[i]) / 2., 1 => if i == 3 { a[i].max(b[i]) } else { a[i] + b[i] }, 2 => a[i] + b[i] - a[i] * b[i], 3 => a[i].max(b[i]), _ => a[i].min(b[i]) }));
            o
        }
        "fx.compblur" => {
            let Some(m) = other(cx, p, "layer", s) else { return b };
            let (r, inv) = (p.f("max") * s, p.b("invert"));
            if r < 0.1 { return b }
            let b = b.pad(pad_for(r));
            let lv: Vec<Buf> = [0., 0.125, 0.25, 0.5, 1.].iter().map(|k| if *k == 0. { b.clone() } else { gauss(&b, r * k / 2., r * k / 2., false) }).collect();
            let t = tex(&m, &b);
            let w = b.w;
            let mut o = b.clone();
            o.map(|x, y, _| {
                let v = luma(t(x as f32 + 0.5, y as f32 + 0.5)).clamp(0., 1.);
                let v = if inv { 1. - v } else { v };
                let q = if v <= 0.125 { v * 8. } else { 4. + (v.max(1e-4)).log2() };
                let (i, f) = ((q.floor() as usize).min(3), q - q.floor().min(3.));
                mix(lv[i].px[y * w + x], lv[i + 1].px[y * w + x], f)
            });
            o
        }
        // ---------- Channel ----------
        "fx.arith" => {
            let (op, v, clip) = (p.i("op"), ["r", "g", "b"].map(|k| p.f(k)), p.b("clip"));
            b.map_rgb(|c| std::array::from_fn(|i| {
                let (a, k) = ((c[i].clamp(0., 1.) * 255.).round() as i32, v[i].round() as i32);
                let r = match op { 0 => a & k, 1 => a | k, 2 => a ^ k, 3 => a + k, 4 => a - k, 5 => (a - k).abs(), 6 => a.min(k), 7 => a.max(k), 8 => if a > k { 0 } else { a }, 9 => if a < k { 0 } else { a }, 10 => if a > k { 255 } else { 0 }, 11 => a * k / 255, _ => 255 - (255 - a) * (255 - k) / 255 };
                (if clip { r.clamp(0, 255) } else { r.rem_euclid(256) }) as f32 / 255.
            }));
            b
        }
        "fx.blendfx" => {
            let Some(m) = other(cx, p, "layer", s) else { return b };
            let (md, k) = (p.i("mode"), p.f("amount") / 100.);
            let t = tex(&m, &b);
            let mut o = b.clone();
            o.map(|x, y, q| {
                let v = t(x as f32 + 0.5, y as f32 + 0.5);
                if md == 0 { return mix(v, q, k) }
                let (a, c) = (c3(unmul(q)), c3(unmul(v)));
                let (ha, hc) = (hsl(a), hsl(c));
                let r = match md { 1 => rgb(hc[0], hc[1], ha[2]), 2 => if ha[1] > 0.02 { rgb(hc[0], ha[1], ha[2]) } else { a }, 3 => if lum3(c) < lum3(a) { c } else { a }, _ => if lum3(c) > lum3(a) { c } else { a } };
                premul3(mix3(r, a, k), q[3])
            });
            o
        }
        "fx.calc" => {
            let m = other(cx, p, "layer", s);
            let (a, c, op, k, al, ia, ic) = (p.i("in"), p.i("in2"), p.i("op"), p.f("amount") / 100., p.b("alpha"), p.b("inv"), p.b("inv2"));
            let t = m.as_ref().map(|m| tex(m, &b));
            let mut o = b.clone();
            o.map(|x, y, q| {
                let v = t.as_ref().map_or(q, |t| t(x as f32 + 0.5, y as f32 + 0.5));
                let pick = |q: Px, k: usize, inv: bool| -> [f32; 3] { let u = unmul(q); let r = if k == 0 { c3(u) } else { [chan(q, k - 1); 3] }; if inv { r.map(|v| 1. - v) } else { r } };
                let (f, g) = (pick(q, a, ia), pick(v, c, ic));
                let r: [f32; 3] = std::array::from_fn(|i| merge(op, f[i], g[i]));
                premul3(mix3(f, r, k), if al { q[3] } else { 1. })
            });
            o
        }
        "fx.comparith" => {
            let Some(m) = other(cx, p, "layer", s) else { return b };
            let (op, k, rgb_only, over_) = (p.i("op"), p.f("amount") / 100., p.i("ch") == 0, p.i("edge"));
            let t = tex(&m, &b);
            let mut o = b.clone();
            o.map(|x, y, q| {
                let v = t(x as f32 + 0.5, y as f32 + 0.5);
                let (a, c) = (unmul(q), unmul(v));
                let f = |i: usize| { let r = merge([1, 2, 3, 5, 4, 6, 7, 8][op.min(7)], a[i], c[i] * v[3]); let r = match over_ { 0 => r.clamp(0., 1.), 1 => r.rem_euclid(1.0001), _ => r }; lerp(a[i], r, k) };
                let al = if rgb_only { q[3] } else { f(3).clamp(0., 1.) };
                premul3([f(0), f(1), f(2)], al)
            });
            o
        }
        "fx.chcombine" => {
            let (m, inv, solid) = (p.i("mode"), p.b("invert"), p.b("solid"));
            b.map(|_, _, q| {
                let u = c3(unmul(q));
                let l = lum3(u);
                let r = match m {
                    0 => { let h = hsl(u); [h[0], h[2], h[1]] }
                    1 => rgb(u[0], u[2], u[1]),
                    2 => [l, (u[2] - l) * 0.492 + 0.5, (u[0] - l) * 0.877 + 0.5],
                    3 => { let (y, a, c) = (u[0], (u[1] - 0.5) / 0.492, (u[2] - 0.5) / 0.877); let (bl, r) = (y + a, y + c); [r, (y - 0.2126 * r - 0.0722 * bl) / 0.7152, bl] }
                    4 => [l; 3],
                    5 => [u[0].max(u[1]).max(u[2]); 3],
                    6 => [u[0].min(u[1]).min(u[2]); 3],
                    7 => [q[3]; 3],
                    8 => u.map(|v| v * q[3]),
                    _ => if q[3] > 1e-4 { u.map(|v| v / q[3]) } else { u },
                };
                let r = if inv { r.map(|v| 1. - v) } else { r };
                premul3(r, if solid { 1. } else { q[3] })
            });
            b
        }
        "fx.minimax" => {
            let (op, r, ch, d) = (p.i("op"), (p.f("radius") * s).round().min(200.) as i32, p.i("ch"), p.i("dir"));
            if r < 1 { return b }
            let pass = |b: &Buf, max: bool| {
                let run = |b: &Buf| {
                    let mut o = b.like();
                    let w = b.w.max(1);
                    o.px.par_chunks_mut(w).zip(b.px.par_chunks(w)).for_each(|(o, i)| {
                        // Jendela geser dengan antrean menurun: biaya tidak bergantung radius.
                        for c in 0..4 {
                            let mut q: std::collections::VecDeque<usize> = Default::default();
                            let n = i.len();
                            for x in 0..n + r as usize {
                                if x < n { while q.back().is_some_and(|k| if max { i[*k][c] <= i[x][c] } else { i[*k][c] >= i[x][c] }) { q.pop_back(); } q.push_back(x) }
                                if x >= r as usize { let t = x - r as usize; while q.front().is_some_and(|k| (*k as i64) < t as i64 - r as i64) { q.pop_front(); } o[t][c] = q.front().map_or(0., |k| i[*k][c]) }
                            }
                        }
                    });
                    o
                };
                let mut o = b.clone();
                if d != 2 { o = run(&o) }
                if d != 1 { o = transpose(&run(&transpose(&o))) }
                o
            };
            let b0 = if op != 0 { b.pad(r as usize + 1) } else { b.clone() };
            let o = match op { 0 => pass(&b0, false), 1 => pass(&b0, true), 2 => pass(&pass(&b0, false), true), _ => pass(&pass(&b0, true), false) };
            let mut o = o;
            o.px.par_iter_mut().zip(&b0.px).for_each(|(o, i)| *o = match ch { 0 => { let u = unmul(*o); let a = i[3]; if a > 0. { mul([u[0], u[1], u[2], 1.], a) } else { [0.; 4] } } 1 => *o, _ => { let u = unmul(*i); mul([u[0], u[1], u[2], 1.], o[3]) } });
            o
        }
        "fx.unmat" => {
            let (c, clip) = (p.c("color"), p.b("clip"));
            b.map(|_, _, q| { if q[3] <= 1e-3 { return [0.; 4] } let u = unmul(q); let r: [f32; 3] = std::array::from_fn(|i| { let v = (u[i] - c[i] * (1. - q[3])) / q[3]; if clip { v.clamp(0., 1.) } else { v.max(0.) } }); premul3(r, q[3]) });
            b
        }
        "fx.setch" => {
            let m: Vec<_> = (1..=4).map(|i| other(cx, p, &format!("l{i}"), s)).collect();
            let t: Vec<_> = m.iter().map(|m| m.as_ref().map(|m| tex(m, &b))).collect();
            let k: Vec<usize> = (1..=4).map(|i| p.i(&format!("c{i}"))).collect();
            let mut o = b.clone();
            o.map(|x, y, q| { let v: [f32; 4] = std::array::from_fn(|i| chan(t[i].as_ref().map_or(q, |t| t(x as f32 + 0.5, y as f32 + 0.5)), k[i])); premul3([v[0], v[1], v[2]], v[3].clamp(0., 1.)) });
            o
        }
        "fx.shiftch" => {
            let k = ["r", "g", "b", "a"].map(|k| p.i(k));
            b.map(|_, _, q| { let v = k.map(|k| chan(q, k)); premul3([v[0], v[1], v[2]], v[3].clamp(0., 1.)) });
            b
        }
        "fx.solidcomp" => {
            let (so, c, op, m) = (p.f("source") / 100., p.c("color"), p.f("opacity") / 100., p.i("mode"));
            b.map(|_, _, q| {
                let (u, a) = (unmul(q), q[3] * so);
                let r: [f32; 3] = std::array::from_fn(|i| match m { 0 => u[i], m => lerp(u[i], merge([0, 3, 4, 8, 1][m.min(4)], c[i], u[i]), op) });
                over(premul3(r, a), premul3(c3(c), op))
            });
            b
        }
        // ---------- Color ----------
        "fx.autolevels" | "fx.autocontrast" | "fx.autocolor" => {
            let one = p.group.kind == "fx.autocontrast";
            let r = range(&b, p.f("black") / 100., p.f("white") / 100., one);
            let k = 1. - p.f("blend") / 100.;
            // Auto Color juga menetralkan warna nada tengah.
            let mut g = [1f32; 3];
            if p.group.kind == "fx.autocolor" && p.b("snap") {
                let (mut t, mut n) = ([0f64; 3], 0.);
                for q in b.px.iter().step_by((b.px.len() / 100_000).max(1)).filter(|q| q[3] > 0.02) { let u = unmul(*q); for c in 0..3 { t[c] += ((u[c] - r[c][0]) / (r[c][1] - r[c][0])).clamp(0., 1.) as f64 } n += 1. }
                if n > 0. { let t = t.map(|v| (v / n).clamp(0.02, 0.98)); let m = (t[0] + t[1] + t[2]) / 3.; g = t.map(|v| (m.ln() / v.ln()) as f32) }
            }
            b.map_rgb(|c| std::array::from_fn(|i| lerp(c[i], ((c[i] - r[i][0]) / (r[i][1] - r[i][0])).max(0.).powf(g[i]), k)));
            b
        }
        "fx.broadcast" => {
            let (m, lim, pal) = (p.i("how"), p.f("max"), p.i("std") == 1);
            b.map(|_, _, q| {
                let u = c3(unmul(q));
                let y = lum3(u);
                let (cb, cr) = ((u[2] - y) * 0.492, (u[0] - y) * 0.877);
                let ire = (y + cb.hypot(cr)) * if pal { 100. } else { 92.5 } + if pal { 0. } else { 7.5 };
                if ire <= lim { return if m == 3 { [0.; 4] } else { q } }
                match m { 0 => { let k = ((lim - if pal { 0. } else { 7.5 }) / (ire - if pal { 0. } else { 7.5 })).clamp(0., 1.); premul3(u.map(|v| v * k), q[3]) } 1 => { let c = cb.hypot(cr).max(1e-4); let k = (((lim - if pal { 0. } else { 7.5 }) / if pal { 100. } else { 92.5 } - y) / c).clamp(0., 1.); premul3(u.map(|v| y + (v - y) * k), q[3]) } 2 => [0.; 4], _ => q }
            });
            b
        }
        "fx.coloroffset" => {
            let (d, m) = (["r", "g", "b"].map(|k| p.f(k) / 360.), p.i("over"));
            b.map_rgb(|c| std::array::from_fn(|i| { let v = c[i] + d[i]; match m { 0 => v.rem_euclid(1.0001), 1 => 1. - (v.rem_euclid(2.) - 1.).abs(), _ => if v.rem_euclid(1.0001) < 0.5 { 0. } else { 1. } } }));
            b
        }
        "fx.kernel" => {
            let k: [f32; 9] = std::array::from_fn(|i| p.f(&format!("k{}", i + 1)));
            let (d, ab, bl, al) = (p.f("div"), p.b("abs"), 1. - p.f("blend") / 100., p.b("alpha"));
            let d = if d.abs() < 1e-4 { 1. } else { d };
            let u: Vec<Px> = b.px.par_iter().map(|q| { let u = unmul(*q); [u[0], u[1], u[2], q[3]] }).collect();
            let (w, h) = (b.w as i32, b.h as i32);
            b.map(|x, y, q| {
                let mut a = [0f32; 4];
                for j in 0..3 { for i in 0..3 { let v = u[((y as i32 + j - 1).clamp(0, h - 1) * w + (x as i32 + i - 1).clamp(0, w - 1)) as usize]; for c in 0..4 { a[c] += v[c] * k[(j * 3 + i) as usize] } } }
                let a = a.map(|v| { let v = v / d; if ab { v.abs() } else { v.max(0.) } });
                let o = unmul(q);
                premul3(std::array::from_fn(|i| lerp(o[i], a[i], bl)), if al { lerp(q[3], a[3], bl).clamp(0., 1.) } else { q[3] })
            });
            b
        }
        "fx.toner" => {
            let (n, k) = (p.i("tones"), 1. - p.f("blend") / 100.);
            let c = |k: &str| c3(p.c(k));
            let v: Vec<(f32, [f32; 3])> = match n { 0 => vec![(0., c("shadow")), (1., c("high"))], 1 => vec![(0., c("shadow")), (0.5, c("mid")), (1., c("high"))], _ => vec![(0., c("shadow")), (0.25, c("dark")), (0.5, c("mid")), (0.75, c("bright")), (1., c("high"))] };
            b.map_rgb(|q| mix3(q, bm_core::value::gradient_at(&v, lum3(q).clamp(0., 1.)), k));
            b
        }
        "fx.changecolor" => {
            let (key, tol, so, m, h, l, sa, view) = (c3(p.c("color")), p.f("tol") / 100., p.f("soft") / 100., p.i("match"), p.f("hue") / 360., p.f("light") / 100., p.f("sat") / 100., p.b("view"));
            b.map_rgb(|c| {
                let k = near_color(c, key, tol, so, m);
                if view { return [k; 3] }
                if k <= 0. { return c }
                let q = hsl(c);
                mix3(c, rgb(q[0] + h, q[1] * (1. + sa), if l > 0. { q[2] + (1. - q[2]) * l } else { q[2] * (1. + l) }), k)
            });
            b
        }
        "fx.tocolor" => {
            let (from, to, m, tol, so) = (c3(p.c("from")), hsl(c3(p.c("to"))), p.i("change"), p.f("tol") / 100., p.f("soft") / 100.);
            let f = hsl(from);
            b.map_rgb(|c| {
                let k = near_color(c, from, tol, so, 1) * smooth(0.02, 0.12, hsl(c)[1]);
                let q = hsl(c);
                let l = (q[2] + to[2] - f[2]).clamp(0., 1.);
                let st = if f[1] > 0.02 { q[1] * to[1] / f[1] } else { to[1] };
                mix3(c, match m { 0 => rgb(to[0], q[1], q[2]), 1 => rgb(to[0], q[1], l), 2 => rgb(to[0], st, q[2]), _ => rgb(to[0], st, l) }, k)
            });
            b
        }
        "fx.leavecolor" => {
            let (key, k, tol, so, m) = (c3(p.c("color")), p.f("amount") / 100., p.f("tol") / 100., p.f("soft") / 100., p.i("match"));
            b.map_rgb(|c| { let d = (1. - near_color(c, key, tol, so, m)) * k; let l = lum3(c); mix3(c, [l; 3], d) });
            b
        }
        "fx.balancehls" => {
            let (h, l, sa) = (p.f("hue") / 360., p.f("light") / 100., p.f("sat") / 100.);
            b.map_rgb(|c| { let q = hsl(c); rgb(q[0] + h, if sa > 0. { q[1] + (1. - q[1]) * sa * q[1].min(1.) } else { q[1] * (1. + sa) }, if l > 0. { q[2] + (1. - q[2]) * l } else { q[2] * (1. + l) }) });
            b
        }
        "fx.colorlink" => {
            let m = other(cx, p, "layer", s);
            let src = m.as_deref().unwrap_or(&b);
            let (how, st, op, md) = (p.i("sample"), p.b("stencil"), p.f("opacity") / 100., p.i("mode"));
            let (mut a, mut n, mut best) = ([0f64; 4], 0f64, (if how == 1 { -1f32 } else { 2. }, [0f32; 4]));
            for q in src.px.iter().step_by((src.px.len() / 100_000).max(1)).filter(|q| q[3] > 0.02) { for c in 0..4 { a[c] += q[c] as f64 } n += 1.; let l = luma(unmul(*q)); if how == 1 && l > best.0 || how == 2 && l < best.0 { best = (l, unmul(*q)) } }
            if n == 0. { return b }
            let c = if how == 0 { unmul(a.map(|v| (v / n) as f32)) } else { best.1 };
            b.map(|_, _, q| { let u = unmul(q); let r: [f32; 3] = std::array::from_fn(|i| merge([0, 3, 4, 8, 1][md.min(4)], u[i], c[i])); if st { premul3(mix3(c3(u), r, op), q[3]) } else { over(premul3(mix3(c3(u), r, op), q[3]), premul3(c3(c), op)) } });
            b
        }
        "fx.equalize" => {
            let (k, one) = (p.f("amount") / 100., p.i("how") == 1);
            let mut h = [[0u32; 256]; 3];
            for q in b.px.iter().step_by((b.px.len() / 200_000).max(1)).filter(|q| q[3] > 0.02) { let u = unmul(*q); for c in 0..3 { h[c][((if one { luma(u) } else { u[c] }).clamp(0., 1.) * 255.) as usize] += 1 } }
            let cdf = h.map(|h| { let t = h.iter().sum::<u32>().max(1) as f32; let mut s = 0; let mut o = [0f32; 257]; for i in 0..256 { s += h[i]; o[i + 1] = s as f32 / t } o });
            let f = |c: usize, v: f32| { let x = v.clamp(0., 1.) * 256.; let i = (x as usize).min(255); lerp(cdf[c][i], cdf[c][i + 1], x - i as f32) };
            b.map_rgb(|c| if one { let l = lum3(c); let g = f(0, l); let r = if l > 1e-4 { c.map(|v| v * g / l) } else { [g; 3] }; mix3(c, r, k) } else { mix3(c, std::array::from_fn(|i| f(i, c[i])), k) });
            b
        }
        "fx.gpg" => {
            let v = ["r", "g", "b"].map(|c| (p.f(&format!("{c}g")).max(0.01), p.f(&format!("{c}p")), p.f(&format!("{c}n"))));
            let st = p.f("stretch").max(0.01);
            b.map_rgb(|c| std::array::from_fn(|i| { let (g, d, n) = v[i]; let x = c[i].max(0.); let x = if x < 0.5 { 0.5 * (x * 2.).powf(1. / st) } else { x }; (x.powf(1. / g) * n + d * (1. - x.min(1.))).max(0.) }));
            b
        }
        "fx.levelsind" => {
            let v: Vec<[f32; 5]> = ["m", "r", "g", "b", "a"].iter().map(|c| ["ib", "iw", "g", "ob", "ow"].map(|k| p.f(&format!("{c}_{k}")))).collect();
            let f = |x: f32, v: &[f32; 5]| { let d = (v[1] - v[0]) / 255.; let t = ((x - v[0] / 255.) / if d.abs() < 1e-4 { 1e-4 } else { d }).max(0.).powf(1. / v[2].max(0.01)); v[3] / 255. + t * (v[4] - v[3]) / 255. };
            b.map(|_, _, q| { let u = unmul(q); let r: [f32; 3] = std::array::from_fn(|i| f(f(u[i], &v[i + 1]), &v[0]).max(0.)); premul3(r, if q[3] > 0. { f(q[3], &v[4]).clamp(0., 1.) } else { 0. }) });
            b
        }
        "fx.videolimit" => {
            let (m, c) = (p.f("max") / 100., p.f("comp") / 100.);
            let k0 = m * (1. - c);
            b.map_rgb(|q| { let t = q[0].max(q[1]).max(q[2]); if t <= k0 { return q } let n = if c > 0. { k0 + (m - k0) * (1. - (-(t - k0) / (m - k0).max(1e-3)).exp()) } else { t.min(m) }; q.map(|v| v * n / t) });
            b
        }
        // ---------- Distort ----------
        "fx.bezwarp" => {
            let q: Vec<[f32; 2]> = (1..=12).map(|i| b.to_px(p.v2(&format!("p{i}")))).collect();
            // Titik mengelilingi layer searah jarum jam: sudut, dua garis singgung, sudut berikutnya.
            let bz = |a: usize, t: f32| { let i = |k: usize| q[(a + k) % 12]; let u = 1. - t; let w = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t]; [0, 1].map(|c| (0..4).map(|k| i(k)[c] * w[k]).sum::<f32>()) };
            let f = |u: f32, v: f32| {
                let (t, r, bo, l) = (bz(0, u), bz(3, v), bz(6, 1. - u), bz(9, 1. - v));
                [0, 1].map(|c| (1. - v) * t[c] + v * bo[c] + (1. - u) * l[c] + u * r[c] - ((1. - u) * (1. - v) * q[0][c] + u * (1. - v) * q[3][c] + u * v * q[6][c] + (1. - u) * v * q[9][c]))
            };
            let m = (1..=12).map(|i| p.v2(&format!("p{i}"))).fold(0f64, |m, q| m.max(-q[0]).max(-q[1]).max(q[0] - cx.size[0]).max(q[1] - cx.size[1]));
            let d = pad_for(fin(m as f32) * s);
            let src = layer_box(&b, sw, sh);
            let out = b.pad(d);
            bend(&src, &out, 24, |u, v| { let k = f(u, v); [k[0] + d as f32, k[1] + d as f32] })
        }
        "fx.warp" => {
            let (st, k, dh, dv, vert) = (p.i("style"), p.f("bend") / 100., p.f("h") / 100., p.f("v") / 100., p.i("axis") == 1);
            let src = layer_box(&b, sw, sh);
            let d = pad_for((sw.max(sh)) * (0.15 + k.abs() * 0.6 + dh.abs().max(dv.abs()) * 0.5));
            let out = b.pad(d);
            let (w, h) = if vert { (sh, sw) } else { (sw, sh) };
            let f = |u: f32, v: f32| {
                let (u, v) = if vert { (v, u) } else { (u, v) };
                let (x, y) = (u * 2. - 1., v * 2. - 1.);
                let arc = (1. - x * x) * k * 0.5;
                let (mut a, mut c) = (x, y);
                match st {
                    0 => if k.abs() > 1e-3 { let t = k * PI / 2.; let r = (w / h) / t; let e = t * x; let rr = r - y; a = rr * e.sin() / (w / h); c = r - rr * e.cos(); c -= r * (1. - t.cos().max(0.)) * 0.5 },
                    1 => c = y - arc * (1. + y),
                    2 => c = y - arc * (1. - y),
                    3 => c = y - arc * 2.,
                    4 => c = y * (1. + arc * 2.),
                    5 => c = y + (x * PI).sin() * k * 0.5,
                    6 => c = y + (x * PI).sin() * k * 0.5 * (1. - y.abs()),
                    7 => c = y * (1. + (x * PI).sin() * k),
                    8 => c = y - smooth(-1., 1., x) * k + k * 0.5,
                    9 => { let r2 = (x * x + y * y).min(2.); let g = 1. + k * 0.5 * (1. - r2 * 0.5); a = x * g; c = y * g }
                    10 => { a = x * (1. + k * 0.5 * (1. - y * y)); c = y * (1. + k * 0.5 * (1. - x * x)) }
                    11 => { a = x * (1. - k * 0.5 * (1. - y * y)); c = y * (1. + k * 0.3 * (1. - x * x)) }
                    _ => { let r = (x * x + y * y).sqrt().min(1.); let (e, g) = rot2(x * w / h, y, k * PI * (1. - r) * (1. - r)); a = e * h / w; c = g }
                }
                let (a, c) = (a * (1. + dv * c), c * (1. + dh * a));
                let (px, py) = ((a + 1.) / 2. * w, (c + 1.) / 2. * h);
                let (px, py) = if vert { (py, px) } else { (px, py) };
                [px - ox + d as f32, py - oy + d as f32]
            };
            bend(&src, &out, 32, f)
        }
        "fx.griddler" => {
            let (kx, ky, t, r, cut) = (p.f("x") / 100., p.f("y") / 100., (p.f("tile") * s).max(2.), p.f("rotation").to_radians(), p.b("cut"));
            let src = b.clone();
            b.map(|x, y, _| {
                let (px, py) = (x as f32 + 0.5 + ox - sw / 2., y as f32 + 0.5 + oy - sh / 2.);
                let (i, j) = ((px / t).floor() + 0.5, (py / t).floor() + 0.5);
                let (u, v) = rot2(px - i * t, py - j * t, -r);
                let (u, v) = (u / if kx.abs() < 1e-3 { 1e-3 } else { kx }, v / if ky.abs() < 1e-3 { 1e-3 } else { ky });
                if cut && (u.abs() > t / 2. || v.abs() > t / 2.) { return [0.; 4] }
                src.sample(i * t + u + sw / 2. - ox, j * t + v + sh / 2. - oy)
            });
            b
        }
        "fx.lensball" | "fx.spherize" => {
            let (c, r) = (b.to_px(p.v2("center")), (p.f("radius") * s).max(0.5));
            let ball = p.group.kind == "fx.lensball";
            let k = p.f("amount") / 100.;
            let src = b.clone();
            b.map(|x, y, q| {
                let (dx, dy) = ((x as f32 + 0.5 - c[0]) / r, (y as f32 + 0.5 - c[1]) / r);
                let d = dx.hypot(dy);
                if d >= 1. { return if ball { [0.; 4] } else { q } }
                let e = if d < 1e-4 { 0. } else { d.asin() / (PI / 2.) / d };
                let m = if k >= 0. { lerp(1., e.max(0.3), k.min(1.)) } else { lerp(1., 1. / e.max(0.64), (-k).min(1.)) };
                let g = if ball { m * lerp(1., (1. - d * d).sqrt().max(0.1).recip().min(3.), k.abs().min(1.) * 0.35) } else { m };
                let v = src.sample(c[0] + dx * g * r, c[1] + dy * g * r);
                if ball { mul(v, ((1. - d) * r).min(1.)) } else { v }
            });
            b
        }
        "fx.slant" => {
            let (k, hg, fl) = (p.f("slant") / 100., (p.f("height") / 100.).max(0.01), b.to_px([0., p.n("floor")])[1]);
            let d = pad_for((k.abs() * sh).min(sw * 2.));
            let src = b.clone();
            let mut o = b.pad(d);
            o.map(|x, y, _| { let (px, py) = (x as f32 + 0.5 - d as f32, y as f32 + 0.5 - d as f32); let v = fl + (py - fl) / hg; src.sample(px - (fl - py) * k, v) });
            o
        }
        "fx.splitfx" => {
            let (a, z, w) = (b.to_px(p.v2("a")), b.to_px(p.v2("b")), p.f("open") * s / 2.);
            let l = (z[0] - a[0]).hypot(z[1] - a[1]).max(1.);
            let (ux, uy) = ((z[0] - a[0]) / l, (z[1] - a[1]) / l);
            let src = b.clone();
            b.map(|x, y, q| {
                let (dx, dy) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
                let (t, n) = ((dx * ux + dy * uy) / l, -dx * uy + dy * ux);
                if !(0. ..=1.).contains(&t) { return q }
                let m = w * (t * PI).sin();
                if n.abs() < m { return [0.; 4] }
                let fall = (-(n.abs() - m) / (w * 2.).max(1.)).exp();
                let n2 = n - n.signum() * m * fall;
                src.sample(a[0] + ux * t * l - uy * n2, a[1] + uy * t * l + ux * n2)
            });
            b
        }
        "fx.tiler" => {
            let (k, c, bl) = ((p.f("scale") / 100.).max(0.01), b.to_px(p.v2("center")), p.f("blend") / 100.);
            let src = b.clone();
            b.map(|x, y, q| { let (u, v) = ((x as f32 + 0.5 - c[0]) / k + c[0] + ox, (y as f32 + 0.5 - c[1]) / k + c[1] + oy); mix(src.sample_clamp(u.rem_euclid(sw.max(1.)) - ox, v.rem_euclid(sh.max(1.)) - oy), q, bl) });
            b
        }
        "fx.flomotion" => {
            let v = [("k1", "a1"), ("k2", "a2")].map(|(k, a)| (b.to_px(p.v2(k)), p.f(a) / 100.));
            let (f, src, r) = (p.f("fall").max(0.1), b.clone(), sw.max(sh) * 0.5);
            b.map(|x, y, _| {
                let (mut u, mut w) = (x as f32 + 0.5, y as f32 + 0.5);
                for (c, k) in v { let (dx, dy) = (u - c[0], w - c[1]); let d = dx.hypot(dy) / r; let g = (1. + k * (-d * f).exp() * 2.).max(0.02); u = c[0] + dx * g; w = c[1] + dy * g }
                src.sample(u, w)
            });
            b
        }
        // ---------- Generate ----------
        "fx.ellipse" => {
            let (c, w, h, t, so, ci, co_, ov) = (b.to_px(p.v2("center")), (p.f("width") * s / 2.).max(0.5), (p.f("height") * s / 2.).max(0.5), (p.f("thick") * s / 2.).max(0.25), p.f("soft") / 100., c3(p.c("inside")), c3(p.c("outside")), p.b("over"));
            b.map(|x, y, q| {
                let (dx, dy) = ((x as f32 + 0.5 - c[0]) / w, (y as f32 + 0.5 - c[1]) / h);
                let r = dx.hypot(dy);
                let g = ((dx / w).hypot(dy / h)).max(1e-6);
                let d = ((r * r - 1.) / (2. * g)).abs() * if r > 1e-3 { 1. } else { 1e3 };
                let a = 1. - smooth(t * (1. - so) - 0.5, t + 0.5 + t * so, d);
                let g = premul3(mix3(ci, co_, smooth(0., 1., d / (t * (1. + so)))), a);
                if ov { over(g, q) } else { g }
            });
            b
        }
        "fx.eyefill" => {
            let (c, r, bl, av) = (b.to_px(p.v2("point")), (p.f("radius") * s).clamp(0.5, 200.), p.f("blend") / 100., p.i("alpha"));
            let (mut a, mut n) = ([0f32; 4], 0.);
            let k = r.ceil() as i32;
            for j in (-k..=k).step_by((k / 24).max(1) as usize) { for i in (-k..=k).step_by((k / 24).max(1) as usize) { if (i * i + j * j) as f32 <= r * r { let q = b.get(c[0] as i32 + i, c[1] as i32 + j); for c in 0..4 { a[c] += q[c] } n += 1. } } }
            let a = a.map(|v| v / f32::max(n, 1.));
            let u = unmul(a);
            b.map(|_, _, q| mix(match av { 0 => premul3(c3(u), q[3]), 1 => premul3(c3(u), 1.), _ => a }, q, bl));
            b
        }
        "fx.fractalset" => {
            let (julia, cn, z, n, jc, rep, of) = (p.i("set") == 1, [p.n("x"), p.n("y")], 2f64.powf(p.n("mag").clamp(-2., 45.)), p.n("iter").clamp(4., 1000.) as u32, [p.n("jx"), p.n("jy")], p.f("cycle").max(0.1), p.f("phase") / 360.);
            let g = bm_core::value::gradient_at;
            let st = bm_core::value::gradient(p.get("grad").text());
            let inside = c3(p.c("inside"));
            let k = 3. / z / sh.max(1.) as f64;
            b.map(|x, y, _| {
                let q = [(x as f64 + 0.5 + ox as f64 - sw as f64 / 2.) * k + cn[0], (y as f64 + 0.5 + oy as f64 - sh as f64 / 2.) * k + cn[1]];
                let (mut zr, mut zi, cr, ci) = if julia { (q[0], q[1], jc[0], jc[1]) } else { (0., 0., q[0], q[1]) };
                let mut i = 0;
                while i < n && zr * zr + zi * zi < 256. { let t = zr * zr - zi * zi + cr; zi = 2. * zr * zi + ci; zr = t; i += 1 }
                if i >= n { return premul3(inside, 1.) }
                let m = i as f64 + 1. - ((zr * zr + zi * zi).ln() / 2. / 2f64.ln()).log2();
                let t = (m as f32 / 32. * rep + of).rem_euclid(2.);
                premul3(g(&st, if t > 1. { 2. - t } else { t }), 1.)
            });
            b
        }
        "fx.bucket" => {
            let (c, tol, col, op, inv) = (b.to_px(p.v2("point")), p.f("tol") / 100., c3(p.c("color")), p.f("opacity") / 100., p.b("invert"));
            let by_alpha = p.i("by") == 1;
            let (w, h) = (b.w as i32, b.h as i32);
            let (x0, y0) = (c[0] as i32, c[1] as i32);
            let mut m = vec![0f32; b.px.len()];
            if x0 >= 0 && y0 >= 0 && x0 < w && y0 < h {
                let k = b.get(x0, y0);
                let same = |q: Px| (if by_alpha { (q[3] - k[3]).abs() } else { (0..4).map(|i| (q[i] - k[i]).abs()).fold(0., f32::max) }) <= tol + 1e-4;
                // Isi per baris supaya area besar tidak memakan tumpukan.
                let mut st = vec![(x0, y0)];
                while let Some((x, y)) = st.pop() {
                    if m[(y * w + x) as usize] > 0. || !same(b.get(x, y)) { continue }
                    let (mut a, mut z) = (x, x);
                    while a > 0 && m[(y * w + a - 1) as usize] == 0. && same(b.get(a - 1, y)) { a -= 1 }
                    while z + 1 < w && m[(y * w + z + 1) as usize] == 0. && same(b.get(z + 1, y)) { z += 1 }
                    for i in a..=z { m[(y * w + i) as usize] = 1. }
                    for v in [y - 1, y + 1] { if v < 0 || v >= h { continue } let mut on = false; for i in a..=z { let k = m[(v * w + i) as usize] == 0. && same(b.get(i, v)); if k && !on { st.push((i, v)) } on = k } }
                }
            }
            let mut a = b.like();
            a.px.iter_mut().zip(&m).for_each(|(a, m)| a[3] = *m);
            let f = p.f("feather") * s;
            let a = if f > 0.2 { gauss(&a, f / 2., f / 2., false) } else { a };
            let w = b.w;
            b.map(|x, y, q| { let k = a.px[y * w + x][3]; let k = (if inv { 1. - k } else { k }) * op; over(premul3(col, k), q) });
            b
        }
        "fx.radiowaves" => {
            let (c, fr, ex, sides, life, sp, rot) = (b.to_px(p.v2("center")), p.n("freq").clamp(0.01, 60.), p.f("expand") * s, p.i("sides"), p.n("life").clamp(0.05, 60.), p.f("spin").to_radians(), p.f("rotation").to_radians());
            let (w0, w1, fi, fo, col, star, ov, op) = (p.f("start_w") * s, p.f("end_w") * s, p.n("fade_in"), p.n("fade_out"), c3(p.c("color")), p.f("star") / 100., p.b("over"), p.f("opacity") / 100.);
            let n1 = (lt * fr).floor() as i64;
            let n0 = ((lt - life) * fr).ceil().max(0.) as i64;
            let v: Vec<(f32, f32, f32, f32)> = (n0.max(n1 - 300)..=n1).filter(|_| lt >= 0.).map(|i| { let a = lt - i as f64 / fr; let u = (a / life) as f32; let o = ((a / fi.max(1e-3)).min(1.) * ((life - a) / fo.max(1e-3)).clamp(0., 1.)) as f32; (ex * a as f32, lerp(w0, w1, u), o, rot + sp * a as f32) }).collect();
            b.map(|x, y, q| {
                let (dx, dy) = (x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]);
                let (d, th) = (dx.hypot(dy), dx.atan2(-dy));
                let mut a = 0f32;
                for (r, w, o, e) in &v {
                    let k = if sides < 3 { d } else { let seg = TAU / sides as f32; let f = (th - e).rem_euclid(seg) - seg / 2.; let fl = d * f.cos() / (seg / 2.).cos(); let sf = d / lerp(1., 1. - (f.abs() / (seg / 2.) - 1.).abs(), star).max(0.15); if star > 0.01 { lerp(fl, sf, star) } else { fl } };
                    a = a.max((1. - smooth(w / 2. - 0.7, w / 2. + 0.7, (k - r).abs())) * o);
                }
                let g = premul3(col, a * op);
                if ov { over(g, q) } else { g }
            });
            b
        }
        "fx.scribble" => {
            let (a, w, sp, cu, col, op, tick, ov) = (p.f("angle").to_radians(), (p.f("width") * s).max(0.3), (p.f("space") * s).max(1.), p.f("curve") / 100., c3(p.c("color")), p.f("opacity") / 100., (lt * p.n("wiggle")).floor() as u32 as f32, p.i("mode"));
            let (st, en, sd) = (p.f("start") / 100., p.f("end") / 100., p.n("seed") as u32);
            let (dg, src) = ((sw.hypot(sh)) / 2., b.clone());
            b.map(|x, y, q| {
                let (u, v) = rot2(x as f32 + 0.5 + ox - sw / 2., y as f32 + 0.5 + oy - sh / 2., -a);
                let wob = noise3(u / (sp * 6.), v / (sp * 9.), tick * 7.3, sd) * sp * 1.6 * cu;
                let vv = v + wob;
                let row = (vv / sp).round();
                let t = (row * sp + dg) / (2. * dg);
                let d = (vv - row * sp).abs();
                let k = (1. - smooth(w / 2. - 0.6, w / 2. + 0.6, d)) * (t >= st && t <= en) as u8 as f32;
                let g = premul3(col, k * op * src.px[y * src.w + x][3]);
                match ov { 0 => g, 1 => over(g, q), _ => mul(q, k) }
            });
            b
        }
        "fx.writeon" => {
            let (len, sp, r, hard, op, col, md) = (p.n("length"), p.n("spacing").clamp(0.001, 1.), (p.f("size") * s / 2.).max(0.3), p.f("hard") / 100., p.f("opacity") / 100., c3(p.c("color")), p.i("mode"));
            let t1 = lt.max(0.);
            let t0 = if len > 0. { (t1 - len).max(0.) } else { 0. };
            let n = (((t1 - t0) / sp).ceil() as usize).min(4000);
            let pr = p.group.prop("brush");
            let base = p.v2("brush");
            let anim = pr.is_some_and(|q| q.animated() || q.expr.is_some());
            let pts: Vec<[f32; 2]> = if !anim { vec![b.to_px(base)] } else { (0..=n).map(|i| { let t = t1 - i as f64 * (t1 - t0) / n.max(1) as f64; let q = Params { t: cx.layer.to_comp(t), ..*p }; b.to_px(q.v2("brush")) }).collect() };
            let mut m = b.like();
            let (w, h) = (b.w as i32, b.h as i32);
            for q in &pts {
                if !q[0].is_finite() || !q[1].is_finite() { continue }
                let (x0, x1, y0, y1) = (((q[0] - r).floor() as i32).max(0), ((q[0] + r).ceil() as i32).min(w), ((q[1] - r).floor() as i32).max(0), ((q[1] + r).ceil() as i32).min(h));
                for y in y0..y1 { for x in x0..x1 { let d = (x as f32 + 0.5 - q[0]).hypot(y as f32 + 0.5 - q[1]); let k = 1. - smooth(r * hard.min(0.98), r, d); let c = &mut m.px[(y * w + x) as usize]; c[3] = c[3].max(k) } }
            }
            let w = b.w;
            b.map(|x, y, q| { let k = m.px[y * w + x][3] * op; match md { 0 => over(premul3(col, k), q), 1 => premul3(col, k), _ => mul(q, k) } });
            b
        }
        "fx.lightsweep" => {
            let (c, a, w, sh_, it, ei, et, col, m) = (b.to_px(p.v2("center")), p.f("dir").to_radians(), (p.f("width") * s).max(1.), p.i("shape"), p.f("sweep") / 100., p.f("edge") / 100., (p.f("thick") * s).max(0.5), c3(p.c("color")), p.i("mode"));
            let soft = gauss(&b, et, et, false);
            let src = b.clone();
            let (nx, ny) = (a.cos(), a.sin());
            b.map(|x, y, q| {
                let d = ((x as f32 + 0.5 - c[0]) * nx + (y as f32 + 0.5 - c[1]) * ny).abs() / w;
                let k = match sh_ { 0 => (1. - d).max(0.), 1 => smooth(0., 1., (1. - d).max(0.)), _ => (1. - d).max(0.).powf(3.) };
                let i = y * src.w + x;
                // Tepi bentuk menangkap cahaya lebih kuat.
                let (gx, gy) = (soft.clamped(x as i32 + 1, y as i32)[3] - soft.clamped(x as i32 - 1, y as i32)[3], soft.clamped(x as i32, y as i32 + 1)[3] - soft.clamped(x as i32, y as i32 - 1)[3]);
                let e = (gx.hypot(gy) * et * 1.5).min(1.);
                let l = k * (it + e * ei);
                let g = col.map(|v| v * l * src.px[i][3]);
                if m == 1 { premul3(col, (l * src.px[i][3]).min(1.)) } else { [q[0] + g[0], q[1] + g[1], q[2] + g[2], q[3]] }
            });
            b
        }
        // ---------- Keying dan matte ----------
        "fx.linkey" => {
            let (key, m, tol, so, keep) = (c3(p.c("color")), p.i("match"), p.f("tol") / 100., p.f("soft") / 100., p.i("how") == 1);
            b.map(|_, _, q| { let k = near_color(c3(unmul(q)), key, tol, so, m); mul(q, if keep { k } else { 1. - k }) });
            b
        }
        "fx.diffmatte" => {
            let Some(m) = other(cx, p, "layer", s) else { return b };
            let (tol, so, bl, v) = (p.f("tol") / 100., p.f("soft") / 100., p.f("blur") * s, p.i("view"));
            let g = |b: &Buf| if bl > 0.1 { gauss(b, bl, bl, true) } else { b.clone() };
            let (m, c) = (g(&m), g(&b));
            let t = tex(&m, &b);
            let w = b.w;
            let mut o = b.clone();
            o.map(|x, y, q| { let d = far(c3(c.px[y * w + x]), c3(t(x as f32 + 0.5, y as f32 + 0.5)), 0); let k = smooth(tol, tol + so.max(1e-3), d); if v == 1 { premul3([k; 3], 1.) } else { mul(q, k) } });
            o
        }
        "fx.extract" => {
            let (c, bp, wp, bs, ws, inv) = (p.i("ch"), p.f("black") / 255., p.f("white") / 255., p.f("bsoft") / 255., p.f("wsoft") / 255., p.b("invert"));
            b.map(|_, _, q| { let v = chan(q, [4, 0, 1, 2, 3][c.min(4)]); let k = smooth(bp - bs - 1e-4, bp + 1e-4, v) * (1. - smooth(wp - 1e-4, wp + ws + 1e-4, v)); mul(q, if inv { 1. - k } else { k }) });
            b
        }
        "fx.wire" => {
            let (a, z, w, m, bl) = (b.to_px(p.v2("a")), b.to_px(p.v2("b")), (p.f("width") * s / 2.).max(0.5), p.i("how"), p.f("blend") / 100.);
            let l = (z[0] - a[0]).hypot(z[1] - a[1]).max(1.);
            let (ux, uy) = ((z[0] - a[0]) / l, (z[1] - a[1]) / l);
            let src = b.clone();
            b.map(|x, y, q| {
                let (dx, dy) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
                let (t, n) = (dx * ux + dy * uy, -dx * uy + dy * ux);
                if t < 0. || t > l || n.abs() > w + 1. { return q }
                let f = |n: f32| src.sample_clamp(a[0] + ux * t - uy * n, a[1] + uy * t + ux * n);
                let (i, o) = (f(w * 1.3), f(-w * 1.3));
                let u = (n / w + 1.) / 2.;
                let r = match m { 0 => mix(o, i, u.clamp(0., 1.)), 1 => { let (i, o) = (f(w * 2.6 - n.abs() * n.signum() * 0. - n), f(-w * 2.6 - n)); mix(o, i, u.clamp(0., 1.)) } _ => if n > 0. { i } else { o } };
                mix(mix(r, q, bl), q, smooth(w - 0.5, w + 0.8, n.abs()))
            });
            b
        }
        "fx.mattechoke" => {
            let it = (p.n("iter") as usize).clamp(1, 6);
            let w = b.w;
            for _ in 0..it {
                for k in ["1", "2"] {
                    let (g, c, y) = (p.f(&format!("soft{k}")) * s, p.f(&format!("choke{k}")) / 127., p.f(&format!("gray{k}")) / 100.);
                    if g < 0.05 && c == 0. { continue }
                    let m = gauss(&b, g.max(0.3) / 2., g.max(0.3) / 2., false);
                    let (lo, hi) = (0.5 + c * 0.49 - y * 0.5 - 0.02, 0.5 + c * 0.49 + y * 0.5 + 0.02);
                    b.map(|i, j, q| { let a = ((m.px[j * w + i][3] - lo) / (hi - lo)).clamp(0., 1.); let u = if q[3] > 1e-3 { unmul(q) } else { unmul(m.px[j * w + i]) }; premul3(c3(u), a) });
                }
            }
            b
        }
        "fx.refmatte" => {
            let (sm, fe, co_, sh_, de) = (p.f("smooth") * s, p.f("feather") * s, p.f("contrast") / 100., p.f("shift") / 100., p.f("decon") / 100.);
            let r = (sm + fe).max(0.3);
            let m = gauss(&b, r / 2., r / 2., false);
            let wide = gauss(&b, r * 2. + 2. * s, r * 2. + 2. * s, false);
            let w = b.w;
            b.map(|x, y, q| {
                let i = y * w + x;
                let half = lerp(0.5, 0.02, co_.max(if fe < 0.05 { (sm / (sm + 1.)).min(0.9) } else { 0. }));
                let c = 0.5 - sh_ * 0.5;
                let a = ((m.px[i][3] - (c - half)) / (2. * half)).clamp(0., 1.);
                // Warna tepi diambil dari bagian dalam supaya latar lama tidak ikut.
                let (u, n) = (if q[3] > 1e-3 { unmul(q) } else { unmul(wide.px[i]) }, unmul(wide.px[i]));
                let e = (1. - (q[3] * 2. - 1.).abs()) * de;
                premul3(mix3(c3(u), c3(n), e), a)
            });
            b
        }
        // ---------- Noise ----------
        "fx.dust" => {
            let (r, t, al) = ((p.f("radius") * s).round().clamp(0., 60.) as i32, p.f("threshold") / 255., p.b("alpha"));
            if r < 1 { return b }
            let m = median(&b, r);
            let w = b.w;
            b.map(|x, y, q| { let v = m.px[y * w + x]; let d = (0..3).map(|i| (q[i] - v[i]).abs()).fold(0., f32::max); if d > t { if al { v } else { let u = unmul(v); premul3(c3(u), q[3]) } } else { q } });
            b
        }
        "fx.noisealpha" => {
            let (k, ty, fr, sd, cl) = (p.f("amount") / 100., p.i("type"), if p.b("animate") { (lt * cx.comp.fps).floor() as i64 as u64 } else { 0 }, p.n("seed") as u64, p.i("where"));
            b.map(|x, y, q| {
                let (gx, gy) = (((x as f32 + ox) / s) as i32 as u64, ((y as f32 + oy) / s) as i32 as u64);
                let h = hash(sd ^ gx << 20 ^ gy ^ fr << 42);
                let n = if ty == 0 { rnd(h, 1) as f32 * 2. - 1. } else if rnd(h, 1) < 0.5 { -1. } else { 1. };
                let a = match cl { 0 => q[3] + n * k, 1 => q[3] + n.abs() * k * (1. - q[3]), _ => q[3] * (1. - n.abs() * k) }.clamp(0., 1.);
                let u = unmul(q);
                premul3(c3(u), a)
            });
            b
        }
        "fx.noisehls" => {
            let (h, l, sa, g, ty, sd) = (p.f("hue") / 100., p.f("light") / 100., p.f("sat") / 100., p.f("size").max(0.1), p.i("type"), p.n("seed") as u32);
            let fr = if p.n("speed") > 0. { (lt * p.n("speed")).floor() as i64 as u64 } else { 0 };
            b.map(|x, y, q| {
                if q[3] <= 0. { return q }
                let (px, py) = ((x as f32 + ox) / s, (y as f32 + oy) / s);
                let f = |k: u64| if ty == 2 { noise3(px / g / 2., py / g / 2., fr as f32 * 3.7 + k as f32 * 31., sd) * 1.6 } else { let v = rnd(hash((px as i32 as u64) << 21 ^ py as i32 as u64 ^ fr << 42 ^ sd as u64), k) as f32 * 2. - 1.; if ty == 1 { v * v * v } else { v } };
                let u = hsl(c3(unmul(q)));
                premul3(rgb(u[0] + f(1) * h * 0.5, u[1] + f(2) * sa, (u[2] + f(3) * l * 0.5).clamp(0., 1.)), q[3])
            });
            b
        }
        "fx.curl" => {
            let (k, z, ev, n, sd) = (p.f("amount") * s, (p.f("size") * s).max(1.), p.f("evolution") / 360., (p.n("steps") as i32).clamp(1, 24), p.n("seed") as u32);
            let src = b.clone();
            let f = |x: f32, y: f32| noise3(x / z, y / z, ev, sd) + 0.5 * noise3(x / z * 2.1, y / z * 2.1, ev + 9., sd + 5);
            b.map(|x, y, _| {
                let (mut u, mut v) = (x as f32 + 0.5, y as f32 + 0.5);
                let e = z * 0.05;
                // Mengikuti medan tanpa sumber: aliran berputar, tidak menggumpal.
                for _ in 0..n { let (px, py) = (u + ox, v + oy); let (gx, gy) = ((f(px + e, py) - f(px - e, py)) / (2. * e) * z, (f(px, py + e) - f(px, py - e)) / (2. * e) * z); u -= gy * k / n as f32; v += gx * k / n as f32 }
                src.sample_clamp(u, v)
            });
            b
        }
        // ---------- Perspective ----------
        "fx.glasses" => {
            let (l, r) = (other(cx, p, "left", s), other(cx, p, "right", s));
            let (l, r) = (l.as_deref().unwrap_or(&b), r.as_deref().unwrap_or(&b));
            let (d, v, sw_) = (p.f("conv") * s, p.i("view"), p.b("swap"));
            let (l, r) = if sw_ { (r, l) } else { (l, r) };
            let (tl, tr) = (tex(l, &b), tex(r, &b));
            let mut o = b.like();
            o.map(|x, y, _| {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (a, c) = (tl(px + d, py), tr(px - d, py));
                match v {
                    0 => { let (la, lc) = (luma(a), luma(c)); [la, lc, lc, a[3].max(c[3])] }
                    1 => [a[0], c[1], c[2], a[3].max(c[3])],
                    2 => [c[0], a[1], c[2], a[3].max(c[3])],
                    3 => { let q = px + ox; if q < sw / 2. { tl((q * 2.) - ox + d, py) } else { tr((q - sw / 2.) * 2. - ox - d, py) } }
                    4 => { let q = py + oy; if q < sh / 2. { tl(px + d, q * 2. - oy) } else { tr(px - d, (q - sh / 2.) * 2. - oy) } }
                    _ => if ((py + oy) / s) as i32 % 2 == 0 { a } else { c },
                }
            });
            o
        }
        "fx.beveledge" => {
            let (t, a, k, col) = ((p.f("size") * sw.min(sh)).max(0.5), (p.f("angle") - 90.).to_radians(), p.f("intensity"), c3(p.c("color")));
            let (lx, ly) = (a.cos(), a.sin());
            b.map(|x, y, q| {
                let (px, py) = (x as f32 + 0.5 + ox, y as f32 + 0.5 + oy);
                let d = [px, sw - px, py, sh - py];
                let m = d.iter().copied().fold(f32::MAX, f32::min);
                if m > t || m < 0. { return q }
                let n = [[-1., 0.], [1., 0.], [0., -1.], [0., 1.]][d.iter().position(|v| *v == m).unwrap_or(0)];
                let e = (n[0] * lx + n[1] * ly) * k;
                let u = c3(unmul(q));
                premul3(if e > 0. { mix3(u, col, e.min(1.)) } else { u.map(|v| v * (1. + e).max(0.)) }, q[3])
            });
            b
        }
        "fx.spotlight" => {
            let (c, to, r, so, am, it, col, h) = (b.to_px(p.v2("from")), b.to_px(p.v2("to")), (p.f("cone") * s).max(1.), p.f("edge") / 100., p.f("ambient") / 100., p.f("intensity") / 100., c3(p.c("color")), (p.f("height") / 100.).clamp(0.02, 1.));
            let (dx, dy) = (to[0] - c[0], to[1] - c[1]);
            let l = dx.hypot(dy).max(1.);
            let (ux, uy) = (dx / l, dy / l);
            let long = 1. + l / r * (1. - h);
            b.map(|x, y, q| {
                let (px, py) = (x as f32 + 0.5 - to[0], y as f32 + 0.5 - to[1]);
                let (t, n) = ((px * ux + py * uy) / (r * long), (-px * uy + py * ux) / r);
                let k = 1. - smooth(1. - so.max(0.01), 1., t.hypot(n));
                let g: [f32; 3] = std::array::from_fn(|i| am + k * it * col[i]);
                [q[0] * g[0], q[1] * g[1], q[2] * g[2], q[3]]
            });
            b
        }
        "fx.radshadow" => {
            let (c, k, so, col, op, only) = (b.to_px(p.v2("light")), 1. + (p.f("dist") / 100.).clamp(0., 20.), p.f("soft") * s, c3(p.c("color")), p.f("opacity") / 100., p.b("only"));
            let d = pad_for((k - 1.) * sw.hypot(sh) + so);
            let src = gauss(&b, (so / 2.).max(0.01), (so / 2.).max(0.01), false);
            let mut o = b.pad(d);
            let (c, d) = ([c[0] + d as f32, c[1] + d as f32], d as f32);
            o.map(|x, y, q| { let (px, py) = ((x as f32 + 0.5 - c[0]) / k + c[0] - d, (y as f32 + 0.5 - c[1]) / k + c[1] - d); let h = premul3(col, src.sample(px, py)[3] * op); if only { h } else { over(q, h) } });
            o
        }
        // ---------- Simulation ----------
        "fx.ballaction" => {
            let (g, z, sc, r) = ((p.f("space") * s).max(2.), p.f("ball") / 100., p.f("scatter") * s, p.f("rotation").to_radians());
            let m = gauss(&b, g * 0.3, g * 0.3, false);
            let o = b.pad(pad_for(sc));
            let pd = o.w.saturating_sub(b.w) as f32 / 2.;
            let sd = p.n("seed") as u64;
            let mut o = o.like();
            let reach = (sc / g).ceil().min(4.) as i32 + 1;
            o.map(|x, y, _| {
                let (px, py) = rot2(x as f32 + 0.5 - pd + ox - sw / 2., y as f32 + 0.5 - pd + oy - sh / 2., -r);
                let (i, j) = ((px / g).round() as i32, (py / g).round() as i32);
                let mut out = [0.; 4];
                let mut top = f32::MIN;
                for dj in -reach..=reach { for di in -reach..=reach {
                    let (a, c) = (i + di, j + dj);
                    let id = hash(sd ^ (a as i64 as u64) << 24 ^ (c as i64 as u64 & 0xFF_FFFF));
                    let (ex, ey) = ((rnd(id, 1) as f32 - 0.5) * 2. * sc, (rnd(id, 2) as f32 - 0.5) * 2. * sc);
                    let (hx, hy) = (a as f32 * g, c as f32 * g);
                    let rr = g / 2. * z.max(0.01);
                    let (dx, dy) = ((px - hx - ex) / rr, (py - hy - ey) / rr);
                    let d2 = dx * dx + dy * dy;
                    if d2 > 1. { continue }
                    let (qx, qy) = rot2(hx, hy, r);
                    let v = m.sample(qx + sw / 2. - ox, qy + sh / 2. - oy);
                    if v[3] < 0.3 { continue }
                    let nz = (1. - d2).sqrt();
                    let dep = nz + rnd(id, 3) as f32 * sc / g;
                    if dep < top { continue }
                    top = dep;
                    let l = (-dx * 0.45 - dy * 0.6 + nz * 0.66).max(0.);
                    let u = c3(unmul(v));
                    let hi = l.powf(24.) * 0.6;
                    out = premul3(u.map(|v| v * (0.25 + 0.85 * l) + hi), ((1. - d2.sqrt()) * rr).min(1.));
                } }
                out
            });
            o
        }
        "fx.drizzle" => {
            let (rate, life, sp, hg, li) = (p.n("rate").clamp(0., 400.), p.n("life").clamp(0.05, 20.), p.f("spread") * s, p.f("height") * s, p.f("light") / 100.);
            let sd = p.n("seed") as u64;
            let n1 = (lt.max(-life) * rate).floor() as i64;
            let n0 = ((lt - life) * rate).ceil() as i64;
            let d: Vec<[f32; 5]> = (n0.max(n1 - 600)..=n1).map(|i| { let id = hash(sd ^ i as u64); let a = ((lt - i as f64 / rate.max(1e-6)) / life) as f32; [rnd(id, 1) as f32 * sw - ox, rnd(id, 2) as f32 * sh - oy, sp * a, (1. - a) * (1. - a), sp * 0.12 + 2. * s] }).filter(|d| d[3] > 0.001).collect();
            let src = b.clone();
            b.map(|x, y, _| {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (mut gx, mut gy) = (0f32, 0f32);
                for q in &d { let (dx, dy) = (px - q[0], py - q[1]); let r = dx.hypot(dy); let e = (r - q[2]) / q[4]; if e.abs() > 3. { continue } let k = (-e * e).exp() * (e * 3.).cos() * q[3] / r.max(1.); gx += dx * k; gy += dy * k }
                let v = src.sample_clamp(px + gx * hg, py + gy * hg);
                let l = -(gx * 0.5 + gy * 0.7) * li;
                [(v[0] + l * v[3]).max(0.), (v[1] + l * v[3]).max(0.), (v[2] + l * v[3]).max(0.), v[3]]
            });
            b
        }
        // ---------- Stylize ----------
        "fx.burnfilm" => {
            let (k, c, sd) = (p.f("burn") / 100., b.to_px(p.v2("center")), p.n("seed") as u32);
            if k <= 0. { return b }
            let m = sw.max(sh);
            b.map(|x, y, q| {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let n = noise3(px / m * 7., py / m * 7., 1., sd) * 0.6 + noise3(px / m * 23., py / m * 23., 2., sd) * 0.3 + noise3(px / m * 70., py / m * 70., 3., sd) * 0.12;
                let v = k.powf(1.4) * 1.7 - (px - c[0]).hypot(py - c[1]) / m * 1.1 + n * 0.35 * (0.3 + k) - 0.18;
                let u = c3(unmul(q));
                let scorch = smooth(-0.35, 0., v);
                let c = mix3(u, [0.16, 0.07, 0.02], scorch * 0.95);
                let e = smooth(-0.05, -0.01, v) * (1. - smooth(-0.01, 0.01, v));
                premul3([c[0] + e * 1.6, c[1] + e * 0.7, c[2] + e * 0.15], q[3] * (1. - smooth(0., 0.012, v)))
            });
            b
        }
        "fx.hextile" => {
            let (r, c, a, m, sm) = ((p.f("radius") * s).max(2.), b.to_px(p.v2("center")), p.f("rotation").to_radians(), p.i("render"), p.f("smear") / 100.);
            let src = if m == 1 { gauss(&b, r * 0.4, r * 0.4, true) } else { b.clone() };
            let (hx, hy) = (r * 3f32.sqrt(), r * 1.5);
            b.map(|x, y, _| {
                let (u, v) = rot2(x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1], -a);
                let j = (v / hy).round();
                let mut best = (f32::MAX, 0., 0.);
                for k in -1..=1 { let jj = j + k as f32; let o = if (jj as i64).rem_euclid(2) == 1 { hx / 2. } else { 0. }; let i = ((u - o) / hx).round(); let (cx_, cy_) = (i * hx + o, jj * hy); let d = (u - cx_).hypot(v - cy_); if d < best.0 { best = (d, cx_, cy_) } }
                let (dx, dy) = (u - best.1, v - best.2);
                match m {
                    0 => { let (e, f) = rot2(dx * (1. + sm), dy * (1. + sm), a); let (g, h) = (c[0] + e, c[1] + f); src.sample_clamp(g, h) }
                    1 => { let (e, f) = rot2(best.1, best.2, a); let (e, f) = (c[0] + e, c[1] + f); if e < -r || f < -r || e > src.w as f32 + r || f > src.h as f32 + r { [0.; 4] } else { src.sample_clamp(e, f) } }
                    _ => { let th = dy.atan2(dx); let seg = PI / 3.; let q = th.rem_euclid(seg); let q = if q > seg / 2. { seg - q } else { q }; let d = dx.hypot(dy); src.sample_clamp(c[0] + d * (q + a).cos() * (1. + sm), c[1] + d * (q + a).sin() * (1. + sm)) }
                }
            });
            b
        }
        "fx.threshrgb" => {
            let (t, inv, bl) = (["r", "g", "b"].map(|k| p.f(k) / 255.), ["ri", "gi", "bi"].map(|k| p.b(k)), 1. - p.f("blend") / 100.);
            b.map_rgb(|c| std::array::from_fn(|i| lerp(c[i], ((c[i] > t[i]) != inv[i]) as u8 as f32, bl)));
            b
        }
        "fx.colemboss" => {
            let (a, r, k, bl) = ((p.f("dir") - 90.).to_radians(), p.f("relief") * s, p.f("contrast") / 100., 1. - p.f("blend") / 100.);
            let src = b.clone();
            let (dx, dy) = (a.cos() * r, a.sin() * r);
            b.map(|x, y, q| { let (px, py) = (x as f32 + 0.5, y as f32 + 0.5); let (m, n) = (src.sample_clamp(px - dx, py - dy), src.sample_clamp(px + dx, py + dy)); let e = (luma(n) - luma(m)) * k; let g: [f32; 3] = std::array::from_fn(|i| (q[i] + e * q[3]).max(0.)); mix(q, [g[0], g[1], g[2], q[3]], bl) });
            b
        }
        "fx.scatter" => {
            let (k, g, fr, sd) = (p.f("amount") * s, p.i("grain"), if p.b("animate") { (lt * cx.comp.fps).floor() as i64 as u64 } else { 0 }, p.n("seed") as u64);
            let src = b.pad(pad_for(k));
            let mut o = src.clone();
            o.map(|x, y, _| { let id = hash(sd ^ (x as u64) << 22 ^ y as u64 ^ fr << 44); let (dx, dy) = (rnd(id, 1) as f32 * 2. - 1., rnd(id, 2) as f32 * 2. - 1.); src.get(x as i32 + if g == 2 { 0 } else { (dx * k).round() as i32 }, y as i32 + if g == 1 { 0 } else { (dy * k).round() as i32 }) });
            o
        }
        "fx.texturize" => {
            let Some(m) = other(cx, p, "layer", s) else { return b };
            let (a, k, pl) = ((p.f("dir") - 90.).to_radians(), p.f("contrast"), p.i("place"));
            let (dx, dy) = (a.cos() * s.max(0.5), a.sin() * s.max(0.5));
            let (mw, mh) = (m.w.max(1) as f32, m.h.max(1) as f32);
            let at = |px: f32, py: f32| luma(match pl { 0 => m.sample_clamp(px.rem_euclid(mw), py.rem_euclid(mh)), 1 => m.sample_clamp(px - (sw - mw) / 2., py - (sh - mh) / 2.), _ => m.sample_clamp(px / sw.max(1.) * mw, py / sh.max(1.) * mh) });
            b.map(|x, y, q| { let (px, py) = (x as f32 + 0.5 + ox, y as f32 + 0.5 + oy); let e = (at(px + dx, py + dy) - at(px - dx, py - dy)) * k; let g = 1. + e; [q[0] * g.max(0.), q[1] * g.max(0.), q[2] * g.max(0.), q[3]] });
            b
        }
        "fx.blockload" => {
            let (c, n) = (p.f("complete") / 100., (p.n("scans") as i32).clamp(1, 7));
            let src = b.clone();
            let pos = c * n as f32;
            b.map(|x, y, q| {
                let (px, py) = (x as f32 + ox, y as f32 + oy);
                let t = (py / sh.max(1.)).clamp(0., 1.);
                let pass = (pos - t).ceil().max(0.) as i32;
                if pass >= n { return q }
                if pass <= 0 && !p.b("first") { return [0.; 4] }
                let z = (2f32.powi(n - pass.max(1)) * 4. * s).max(1.);
                if z < 2. { return q }
                src.sample_clamp(((px / z).floor() + 0.5) * z - ox, ((py / z).floor() + 0.5) * z - oy)
            });
            b
        }
        // ---------- Text ----------
        "fx.numbers" | "fx.timecode" => {
            let code = p.group.kind == "fx.timecode";
            let fps = cx.comp.fps.round().max(1.) as i64;
            let tc = |f: i64, hm: bool| { let (g, f) = (if f < 0 { "-" } else { "" }, f.abs()); let (h, m, s_, r) = (f / fps / 3600, f / fps / 60 % 60, f / fps % 60, f % fps); if hm { format!("{g}{h:02}:{m:02}:{s_:02}:{r:02}") } else { format!("{g}{m:02}:{s_:02}:{r:02}") } };
            let t = if code {
                let base = if p.i("source") == 1 { lt } else { cx.t };
                let f = (base * cx.comp.fps + 1e-4).floor() as i64 + p.n("start") as i64;
                match p.i("format") { 0 => tc(f, true), 1 => f.to_string(), 2 => format!("{}+{:02}", f / 16, f.rem_euclid(16)), _ => { let u = f as f64 / cx.comp.fps; format!("{:02}:{:02}:{:06.3}", (u / 3600.) as i64, (u / 60.) as i64 % 60, u.abs() % 60.) } }
            } else {
                let fr = (cx.t * cx.comp.fps).floor() as i64 as u64;
                let v = if p.b("random") { let m = p.n("value"); rnd(hash(fr ^ 91), 3) * m } else { p.n("value") };
                let d = (p.n("decimals") as usize).min(10);
                let body = match p.i("type") {
                    0 => { let t = format!("{:.*}", d, v.abs()); let (a, z) = t.split_once('.').map_or((t.as_str(), None), |x| (x.0, Some(x.1))); let sep = match p.i("sep") { 0 => "", 1 => ".", 2 => ",", _ => " " }; let n = a.len(); let g: String = a.char_indices().flat_map(|(i, c)| { let s = if i > 0 && (n - i) % 3 == 0 { sep } else { "" }; s.chars().chain([c]).collect::<Vec<_>>() }).collect(); format!("{}{g}{}", if v < 0. { "-" } else { "" }, z.map_or(String::new(), |z| format!("{}{z}", if p.i("sep") == 1 { "," } else { "." }))) }
                    1 => tc(v as i64, true),
                    2 => format!("{:0w$}", v as i64, w = d.max(1)),
                    _ => format!("{:X}", v.abs() as u64),
                };
                format!("{}{body}{}", p.get("prefix").text(), p.get("suffix").text())
            };
            let col = p.c("color");
            let Some(tb) = label(p, s, t, p.n("size").clamp(1., 2000.), [col[0], col[1], col[2], 1.], if code { 0 } else { p.i("align") }) else { return b };
            let at = p.v2("position");
            if !p.b("over") { b = b.like() }
            if code && p.b("box") {
                let (a, pad) = (b.to_px(at), p.f("size") * s * 0.25);
                let (x0, y0, x1, y1) = (a[0] + tb.ox as f32 - pad, a[1] + tb.oy as f32 - pad, a[0] + (tb.ox + tb.w as i32) as f32 + pad, a[1] + (tb.oy + tb.h as i32) as f32 + pad);
                let bg = c3(p.c("box_color"));
                b.map(|x, y, q| { let (px, py) = (x as f32 + 0.5, y as f32 + 0.5); if px > x0 && px < x1 && py > y0 && py < y1 { over(premul3(bg, 0.8), q) } else { q } });
            }
            stamp(&mut b, &tb, at, p.f("opacity") / 100.);
            b
        }
        // ---------- Time ----------
        "fx.timediff" => {
            let d = p.n("offset");
            let m = match other(cx, p, "layer", s) { Some(m) => Some((*m).clone()), None => at_time(cx, cx.t + d, s) };
            let Some(m) = m else { return b };
            let (k, ab, al) = (p.f("contrast") / 100., p.b("abs"), p.i("alpha"));
            let t = tex(&m, &b);
            let mut o = b.clone();
            o.map(|x, y, q| { let v = t(x as f32 + 0.5, y as f32 + 0.5); let (a, c) = (unmul(q), unmul(v)); let r: [f32; 3] = std::array::from_fn(|i| { let e = (a[i] - c[i]) * (1. + k * 4.); if ab { e.abs() } else { 0.5 + e / 2. } }); premul3(r, match al { 0 => q[3], 1 => v[3], 2 => q[3].max(v[3]), 3 => 1., _ => lum3(r).clamp(0., 1.) }) });
            o
        }
        "fx.widetime" => {
            let (f, bk) = ((p.n("forward") as i32).clamp(0, 16), (p.n("backward") as i32).clamp(0, 16));
            let mut acc = b.clone();
            let mut n = 1.;
            for i in (-bk..=f).filter(|i| *i != 0) {
                let t = cx.t + i as f64 / cx.comp.fps.max(1.);
                if !cx.layer.active(t) { continue }
                let Some(m) = at_time(cx, t, s) else { continue };
                let g = tex(&m, &b);
                acc.map(|x, y, q| { let v = g(x as f32 + 0.5, y as f32 + 0.5); std::array::from_fn(|i| q[i] + v[i]) });
                n += 1.;
            }
            acc.map(|_, _, q| q.map(|v| v / n));
            acc
        }
        // ---------- Transition ----------
        "fx.gridwipe" | "fx.jaws" | "fx.linesweep" | "fx.radscale" | "fx.scalewipe" | "fx.lightwipe" => wipe(b, p, sw, sh),
        "fx.twister" => {
            let (k, c, a) = (p.f("complete") / 100., b.to_px(p.v2("center")), p.f("axis").to_radians());
            let back = other(cx, p, "back", s);
            let bt = back.as_ref().map(|m| tex(m, &b));
            let src = b.clone();
            let r = sw.hypot(sh) / 2.;
            let mut o = b.like();
            o.map(|x, y, _| {
                let (u, v) = rot2(x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1], -a);
                // Tiap garis sepanjang sumbu berputar sedikit lebih lambat daripada sebelumnya.
                let e = ((k * 2. - (u / r + 1.) / 2.).clamp(0., 1.)) * PI;
                let q = e.cos();
                if q.abs() < 1e-3 { return [0.; 4] }
                let w = v / q;
                let (px, py) = rot2(u, w, a);
                let sd = 0.55 + 0.45 * q.abs();
                let g = if q > 0. { src.sample(px + c[0], py + c[1]) } else { let (px, py) = rot2(u, -w, a); match &bt { Some(t) => t(px + c[0], py + c[1]), None => [0.; 4] } };
                [g[0] * sd, g[1] * sd, g[2] * sd, g[3]]
            });
            o
        }
        // ---------- Utility ----------
        "fx.overbright" => {
            let (c, v) = (p.i("ch"), c3(p.c("color")));
            b.map(|_, _, q| { let u = c3(unmul(q)); let m = match c { 0 => lum3(u), 1 => u[0].max(u[1]).max(u[2]), n => u[(n - 2).min(2)] }; if m > 1.0001 { premul3(v, q[3]) } else { q } });
            b
        }
        "fx.cineon" => {
            let (m, bk, wt, g, ro) = (p.i("mode"), p.f("black"), p.f("white").max(p.f("black") + 1.), p.f("gamma").max(0.05), p.f("roll") / 100.);
            let lo = 10f32.powf((bk - wt) * 0.002 / 0.6);
            b.map_rgb(|c| c.map(|v| match m {
                1 | 2 => { let l = (10f32.powf((v * 1023. - wt) * 0.002 / 0.6) - lo) / (1. - lo); let l = l.max(0.).powf(1. / g); if ro > 0. && l > 1. - ro { 1. - ro + ro * (1. - (-(l - 1. + ro) / ro).exp()) } else { l } }
                _ => ((v.max(0.).powf(g) * (1. - lo) + lo).max(1e-6).log10() * 0.6 / 0.002 + wt) / 1023.,
            }));
            b
        }
        "fx.growbounds" => b.pad(pad_for(p.f("pixels") * s)),
        "fx.hdrcomp" => {
            let (m, g, k) = (p.i("mode"), p.f("gain").max(0.01), p.f("gamma").max(0.05));
            b.map_rgb(|c| c.map(|v| if m == 0 { (v.max(0.) / g).powf(1. / k) } else { v.max(0.).powf(k) * g }));
            b
        }
        "fx.hdrhl" => {
            let k = p.f("amount") / 100.;
            b.map_rgb(|c| { let m = c[0].max(c[1]).max(c[2]); let t = 0.8; if m <= t { return c } let n = t + (1. - t) * (1. - (-(m - t) / (1. - t)).exp()); let r = c.map(|v| v * n / m); mix3(c, r, k) });
            b
        }
        _ => b,
    }
}
fn premul3(c: [f32; 3], a: f32) -> Px { [c[0] * a, c[1] * a, c[2] * a, a] }
/// Bagian buffer yang tepat seukuran layer.
fn layer_box(b: &Buf, w: f32, h: f32) -> Buf { b.window(0, 0, (w.round() as usize).clamp(1, 32_000), (h.round() as usize).clamp(1, 32_000)) }

fn wipe(b: Buf, p: &Params, sw: f32, sh: f32) -> Buf {
    let s = b.scale;
    let k = p.f("complete") / 100.;
    if k <= 0. { return b }
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    let c = if p.group.prop("center").is_some() { b.to_px(p.v2("center")) } else { [sw / 2. - ox, sh / 2. - oy] };
    let a = if p.group.prop("dir").is_some() { p.f("dir").to_radians() } else { 0. };
    let r = sw.hypot(sh) / 2.;
    let far = [[-ox, -oy], [sw - ox, -oy], [-ox, sh - oy], [sw - ox, sh - oy]].iter().map(|q| (q[0] - c[0]).hypot(q[1] - c[1])).fold(1., f32::max);
    let src = b.clone();
    let mut b = b;
    match p.group.kind.as_str() {
        "fx.gridwipe" => {
            let (n, bd, sh_) = (p.f("tiles").clamp(1., 60.), p.f("border") * s, p.i("shape"));
            let t = sw.max(sh) / n;
            b.map(|x, y, q| {
                let (u, v) = rot2(x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1], -a);
                let (i, j) = ((u / t).floor() + 0.5, (v / t).floor() + 0.5);
                let d = match sh_ { 0 => (i * t).abs() / far, 1 => (i * t).hypot(j * t) / far, _ => (i * t).abs().max((j * t).abs()) / far };
                let g = ((k * 1.5 - d) * 2.).clamp(0., 1.);
                let m = ((u - i * t).abs().max((v - j * t).abs())) / (t / 2.);
                if k < 1. && m > 1. - bd / t * (g > 0.) as u8 as f32 && g > 0. { return [0.; 4] }
                mul(q, ((m - g) * t / 2. + 0.5).clamp(0., 1.) * (g < 1.) as u8 as f32)
            });
        }
        "fx.jaws" => {
            let ev = [[-ox, -oy], [sw - ox, -oy], [-ox, sh - oy], [sw - ox, sh - oy]].iter().map(|q| rot2(q[0] - c[0], q[1] - c[1], -a).1.abs()).fold(1., f32::max);
            let (h, w, sh_) = (p.f("height") / 100. * r, (p.f("width") * s).max(2.), p.i("shape"));
            b.map(|x, y, _| {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let (u, v) = rot2(px - c[0], py - c[1], -a);
                let t = (u / w).rem_euclid(1.);
                let z = match sh_ { 0 => (t * 2. - 1.).abs() * 2. - 1., 1 => ((t * 2. - 1.).abs() * 3. - 1.).clamp(-1., 1.), 2 => if t < 0.5 { 1. } else { -1. }, _ => (t * TAU).sin() };
                let edge = z * h * 0.5 * (1. - k);
                let m = k * (ev + h);
                // Dua rahang menjauh dari garis gigi.
                let up = v < edge;
                let v2 = if up { v + m } else { v - m };
                if up && v2 > edge || !up && v2 < edge { return [0.; 4] }
                let (e, f) = rot2(u, v2, a);
                src.sample(c[0] + e, c[1] + f)
            });
        }
        "fx.linesweep" => {
            let (w, sl, fl) = ((p.f("thick") * s).max(1.), p.f("slant") / 100., p.b("flip"));
            let n = (2. * r / w).ceil();
            b.map(|x, y, q| {
                let (u, v) = rot2(x as f32 + 0.5 + ox - sw / 2., y as f32 + 0.5 + oy - sh / 2., -a);
                let i = ((v + r) / w).floor();
                let lag = i / n * (1. + sl.max(0.));
                let e = (k * (2. + sl.max(0.)) - lag).clamp(0., 1.);
                let x = (u + r) / (2. * r);
                let x = if fl && (i as i64) % 2 == 1 { 1. - x } else { x };
                mul(q, ((x - e) * 2. * r + 0.5).clamp(0., 1.))
            });
        }
        "fx.radscale" => {
            let rev = p.b("reverse");
            b.map(|x, y, _| {
                let (dx, dy) = (x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]);
                let d = dx.hypot(dy);
                let hole = far * if rev { 1. - k } else { k };
                if rev { if d > hole { return [0.; 4] } let g = (hole / far).max(0.01); return mul(src.sample(c[0] + dx / g, c[1] + dy / g), (hole - d).clamp(0., 1.)) }
                if d < hole { return [0.; 4] }
                let g = (d - hole) / (far - hole).max(1.) * far / d.max(1e-3);
                mul(src.sample(c[0] + dx * g, c[1] + dy * g), (d - hole).clamp(0., 1.))
            });
        }
        "fx.scalewipe" => {
            let st = 1. + p.f("stretch") / 10.;
            b.map(|x, y, _| {
                let (u, v) = rot2(x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1], -a);
                let line = lerp(r, -r - 1., k);
                if v > line { return [0.; 4] }
                // Makin dekat garis, gambar makin tertarik.
                let d = (line - v) / (2. * r);
                let w = v - (-(d * 8.)).exp() * (st - 1.) * r * 0.3 * k.min(1. - k) * 2.;
                let (e, f) = rot2(u, w, a);
                src.sample_clamp(c[0] + e, c[1] + f)
            });
        }
        _ => {
            let (sh_, it, col) = (p.i("shape"), p.f("intensity") / 100., { let c = p.c("color"); [c[0], c[1], c[2]] });
            b.map(|x, y, q| {
                let (u, v) = rot2(x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1], -a);
                let d = match sh_ { 0 => u.abs(), 1 => u.hypot(v), _ => u.abs().max(v.abs()) };
                let e = k * far * 1.02;
                let w = far * 0.12 * (k * (1. - k) * 4.).sqrt().max(0.02);
                let g = (-((d - e) / w).powi(2)).exp() * it * (k * (1. - k) * 4.).min(1.).sqrt();
                let o = mul(q, ((d - e) / (w * 0.3) + 0.5).clamp(0., 1.));
                [o[0] + col[0] * g, o[1] + col[1] * g, o[2] + col[2] * g, o[3].max(g.min(1.))]
            });
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kanal_dan_jarak() {
        assert_eq!(chan([0.25, 0.1, 0., 0.5], 0), 0.5);
        assert_eq!(chan([0.25, 0.1, 0., 0.5], 3), 0.5);
        assert!(near_color([1., 0., 0.], [1., 0., 0.], 0.1, 0.1, 0) > 0.99 && near_color([0., 1., 0.], [1., 0., 0.], 0.1, 0.1, 1) < 0.01);
    }
}
