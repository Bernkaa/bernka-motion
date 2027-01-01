//! Jalur lengkap efek yang kendalinya ditambah: hanya dipakai bila ada kendali baru yang diubah (lihat `registry::wide`).
use crate::blend::blend;
use crate::buf::*;
use crate::fx::{compass, draw_sprites, looped, other, pad_for, rot2, spread, Ctx, Sprite};
use crate::fx11::{along, inside, mask_of};
use crate::fx2::{mask_offset, phase_colors, phase_of};
use crate::Buf;
use bm_core::eval::Params;
use bm_core::noise::{hash, noise3, noise3k, rnd};
use bm_core::Blend;
use glam::{DMat3, DVec2, Mat3, Vec3};
use rayon::prelude::*;
use std::f32::consts::TAU;

/// Titik mask dalam piksel buffer.
fn mask_poly(b: &Buf, p: &Params, cx: &Ctx, k: &str) -> Option<(Vec<[f32; 2]>, bool)> {
    let m = mask_of(p, cx, k)?;
    let o = mask_offset(cx);
    Some((m.flatten(24).iter().map(|q| b.to_px([q[0] + o[0], q[1] + o[1]])).collect(), m.closed))
}
fn pick(m: &Buf, b: &Buf, x: f32, y: f32) -> Px {
    let k = m.scale / b.scale;
    m.sample((x + b.ox as f32) * k - m.ox as f32, (y + b.oy as f32) * k - m.oy as f32)
}

// ---------- Fractal Noise ----------
pub fn fractal(mut b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (ty, inv, con, br) = (p.i("type"), p.b("invert"), p.f("contrast") / 100., p.f("bright") / 100.);
    let (z, st, r, of) = (p.f("size").max(0.1) * s, p.v2("stretch"), -p.f("rotation").to_radians(), p.v2("offset"));
    let (n, sub, ev, sd, o) = (p.f("complexity"), p.f("sub") / 100., p.f("evolution") / 90., p.n("seed") as u32, p.f("opacity") / 100.);
    let (sx, sy) = (z * (st[0] as f32 / 100.).max(0.001), z * (st[1] as f32 / 100.).max(0.001));
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    let (offx, offy) = (of[0] as f32 * s, of[1] as f32 * s);
    let (kind, lac, srot, soff) = (p.i("noise"), 100. / p.f("sub_scale").max(5.), -p.f("sub_rot").to_radians(), p.v2("sub_off").map(|v| v as f32 * s));
    let (persp, centre) = (p.b("persp"), p.b("sub_center"));
    let cyc = p.b("cycle").then(|| p.f("cycles").max(1.).round() * 4.);
    let n = n.min(((sx.min(sy).max(1.)).log2() + 1.5) / lac.max(1.05).log2().max(0.3)).max(1.);
    let over_ = p.i("over");
    let modes = [Blend::Normal, Blend::Normal, Blend::Add, Blend::Multiply, Blend::Screen, Blend::Overlay, Blend::SoftLight, Blend::HardLight, Blend::Difference, Blend::Darken, Blend::Lighten, Blend::ColorDodge, Blend::ColorBurn, Blend::Luminosity];
    let mode = p.i("mode").min(13);
    let (srs, src) = srot.sin_cos();
    let one = |x: f32, y: f32, z: f32, q: u32| noise3k(x, y, z, sd.wrapping_add(q), kind);
    let field = |x: f32, y: f32, ev: f32| {
        let (mut sum, mut a, mut w, mut top, mut warp) = (0f32, 1f32, 0f32, -1f32, [0f32; 2]);
        let mut f = 1f32;
        let (mut cs, mut sn) = (1f32, 0f32);
        for i in 0..n.ceil() as u32 {
            let k = (n - i as f32).min(1.) * a;
            // Perspective Offset: oktaf kecil bergeser lebih jauh, seperti lapisan yang lebih dekat.
            let sh = if persp { 1. + i as f32 * 0.35 } else { 1. };
            let (dx, dy) = (x - offx * sh - soff[0] * i as f32, y - offy * sh - soff[1] * i as f32);
            // Jenis baru diputar tiap oktaf supaya pola kotak bisingnya tidak terlihat.
            let (u, v) = rot2(dx, dy, if ty > 2 && ty < 16 { r + 0.46 + i as f32 * 0.83 } else { r });
            let (u, v) = (u * cs - v * sn, u * sn + v * cs);
            let (mut u, mut v) = (u / sx * f, v / sy * f);
            if !centre && i > 0 { u += i as f32 * 17.3; v += i as f32 * 9.1 }
            // Dynamic Progressive: detail kecil berubah lebih cepat.
            let e = ev * if ty == 6 { 1. + i as f32 * 0.5 } else { 1. } + i as f32 * 5.3;
            let q = i * 1013;
            match ty {
                5..=7 => { if ty == 7 { let (c, d) = rot2(u, v, e * 0.4 * (1. + i as f32 * 0.3)); u = c; v = d } u += warp[0]; v += warp[1] }
                9 => { u += warp[0] * 2.; v += warp[1] * 2. }
                10 => { let (c, d) = rot2(u, v, warp[0] * 3.); u = c; v = d }
                16 => v *= 0.12,
                17 => { v *= 0.05; u *= 1.6 }
                _ => {}
            }
            let g = one(u, v, e, q);
            let g = match ty {
                1 | 5 | 6 | 7 => g.abs() * 2. - 0.6,
                2 => 1. - g.abs() * 2.2,
                3 => (g * g + 0.02).sqrt() * 2. - 0.6,
                4 => g.abs().sqrt() * 1.5 - 0.8,
                11 => 0.9 - g.abs().powf(0.6) * 2.,
                12 => { let t = g * 0.5 + 0.5; smooth(0.2, 0.9, t) * 2. - 0.9 }
                13 => { let t = 1. - g.abs() * 2.; t * (0.4 + 0.6 * (sum / w.max(0.5)).clamp(-0.5, 1.)) }
                14 => g * if i == 0 { 0.35 } else { 1.3 },
                15 => smooth(0.15, 0.5, g) * 1.4 - 0.4,
                16 => 1. - g.abs() * 3.,
                17 => g.signum() * g.abs().powf(0.7),
                _ => g,
            };
            if matches!(ty, 5..=7 | 9 | 10) { warp[0] += g * 0.35 * a; warp[1] += one(u + 31., v + 7., e, q ^ 77) * 0.35 * a }
            top = top.max(g * a);
            sum += k * g;
            w += k;
            a *= sub;
            f *= lac;
            (cs, sn) = (cs * src - sn * srs, cs * srs + sn * src);
        }
        if ty == 8 { top } else { sum / w }
    };
    b.map(|x, y, q| {
        let (px, py) = (x as f32 + ox, y as f32 + oy);
        let v = match cyc { Some(c) => looped(c, ev, |e| field(px, py, e)), None => field(px, py, ev) };
        let mut f = v * 0.9 * con + 0.5 + br;
        if inv { f = 1. - f }
        let f = match over_ {
            1 => 1. / (1. + (-(f - 0.5) * 4.).exp()),
            2 => { let m = f.rem_euclid(2.); if m > 1. { 2. - m } else { m } }
            3 => f.max(0.),
            _ => f.clamp(0., 1.),
        };
        if mode == 0 { return [f * o, f * o, f * o, o] }
        let g = [f * q[3], f * q[3], f * q[3], q[3]];
        if mode == 1 { mix(q, g, o) } else { let r = blend(modes[mode], q, mul(g, o), 0.5); [r[0], r[1], r[2], q[3]] }
    });
    b
}

// ---------- Glow ----------
pub fn glow(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (th, r, k) = (p.f("threshold") / 100., p.f("radius") * s, p.f("intensity"));
    let tint = p.b("tint").then(|| p.c("color"));
    let (alpha, comp, ab, dims) = (p.i("based") == 1, p.i("comp"), p.i("colors") == 1, p.i("dims"));
    let (lp, loops, ph, mid, ca, cb) = (p.i("loop"), p.f("loops"), p.f("phase") / 360., p.f("mid") / 100., p.c("ca"), p.c("cb"));
    let b = b.pad(pad_for(r * 2.));
    let mut g = b.clone();
    g.map(|_, _, q| {
        let l = if alpha { q[3] } else { luma(q).max(q[0].max(q[1]).max(q[2]) * 0.8) };
        let m = if th <= 0. { 1. } else { smooth(th * 0.75, (th * 1.05).max(th * 0.75 + 0.01), l) };
        let q = mul(if alpha { [q[3]; 4] } else { q }, m);
        match tint { Some(c) => { let y = q[0].max(q[1]).max(q[2]); [c[0] * y, c[1] * y, c[2] * y, q[3]] } None => q }
    });
    let (rx, ry) = (if dims == 2 { 0. } else { r }, if dims == 1 { 0. } else { r });
    let (g1, g2) = (gauss(&g, rx * 0.25, ry * 0.25, false), gauss(&g, rx * 0.8, ry * 0.8, false));
    let op = [Blend::Add, Blend::Normal, Blend::Screen, Blend::Lighten, Blend::Overlay, Blend::SoftLight, Blend::HardLight, Blend::ColorDodge, Blend::Difference, Blend::Multiply, Blend::Darken][p.i("op").min(10)];
    let w = b.w;
    let mut o = b.clone();
    o.map(|x, y, q| {
        let i = y * w + x;
        let (u, v) = (g1.px[i], g2.px[i]);
        let mut e: Px = std::array::from_fn(|c| (u[c] * 0.6 + v[c] * 0.7) * k);
        if ab {
            // Nilai pendar menjadi posisi di antara dua warna, lalu diulang menurut Color Loops.
            let y = e[0].max(e[1]).max(e[2]).min(1.);
            let t = (1. - y) * loops + ph;
            let f = t.rem_euclid(1.);
            let f = match lp { 0 => f, 1 => 1. - f, 2 => 1. - (f * 2. - 1.).abs(), _ => (f * 2. - 1.).abs() };
            let f = if f < mid { f / mid * 0.5 } else { 0.5 + (f - mid) / (1. - mid) * 0.5 };
            let c = mix(ca, cb, f);
            e = [c[0] * y, c[1] * y, c[2] * y, y];
        }
        e[3] = e[3].max(e[0]).max(e[1]).max(e[2]).min(1.);
        let sum = |q: Px| {
            if op == Blend::Add { let a = q[3] + (1. - q[3]) * e[3]; [(q[0] + e[0]).min(1.), (q[1] + e[1]).min(1.), (q[2] + e[2]).min(1.), a] } else { blend(op, q, e.map(|v| v.min(1.)), 0.5) }
        };
        match comp { 0 => sum(q), 1 => over(q, e.map(|v| v.min(1.))), _ => e.map(|v| v.min(1.)) }
    });
    o
}

// ---------- Audio Spectrum ----------
pub fn spectrum(mut b: Buf, p: &Params, cx: &Ctx, vals: &[f32]) -> Buf {
    let s = b.scale;
    if vals.is_empty() { if !p.b("over") { b.px.iter_mut().for_each(|q| *q = [0.; 4]) } return b }
    let keep = p.b("over").then(|| b.clone());
    b.px.iter_mut().for_each(|q| *q = [0.; 4]);
    let (a, e) = (b.to_px(p.v2("start")), b.to_px(p.v2("end")));
    let (h, w) = (p.f("height") * s, (p.f("width") * s).max(0.5));
    let n = vals.len();
    // Titik dasar tiap pita beserta arah tumbuhnya.
    let path = mask_poly(&b, p, cx, "path");
    let base: Vec<([f32; 2], [f32; 2])> = if let Some((v, closed)) = &path {
        let mut v = v.clone();
        if *closed { if let Some(q) = v.first().copied() { v.push(q) } }
        let len: f32 = v.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        let q = along(&v, (len / n as f32).max(0.05));
        let m = q.len().max(2);
        (0..n).map(|i| { let j = (i * (m - 1) / n.max(1)).min(q.len() - 1); let (x, y) = (q[j.saturating_sub(1)], q[(j + 1).min(q.len() - 1)]); let (dx, dy) = (y[0] - x[0], y[1] - x[1]); let l = dx.hypot(dy).max(1e-4); (q[j], [dy / l, -dx / l]) }).collect()
    } else {
        let (dx, dy) = (e[0] - a[0], e[1] - a[1]);
        let l = dx.hypot(dy).max(1e-3);
        let nrm = [dy / l, -dx / l];
        (0..n).map(|i| { let f = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.5 }; ([a[0] + dx * f, a[1] + dy * f], nrm) }).collect()
    };
    // Polar: garisnya melingkar mengelilingi Start, jari-jarinya jarak ke End.
    let base: Vec<_> = if p.b("polar") {
        let r = (e[0] - a[0]).hypot(e[1] - a[1]);
        let t0 = (e[1] - a[1]).atan2(e[0] - a[0]);
        (0..n).map(|i| { let t = t0 + i as f32 / n as f32 * TAU; ([a[0] + r * t.cos(), a[1] + r * t.sin()], [t.cos(), t.sin()]) }).collect()
    } else { base };
    let (c1, c2, mode, side, soft) = (p.c("c1"), p.c("c2"), p.i("mode"), p.i("side"), p.f("soft") / 100.);
    let (hue, sym, dy) = (p.f("hue"), p.b("sym"), p.b("huedyn"));
    let top = vals.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |v| v.0) as f32 / n as f32;
    let tone = |c: Px, i: usize| {
        if hue == 0. { return c }
        let mut f = i as f32 / n as f32 + if dy { top } else { 0. };
        if sym { f = 1. - (f.rem_euclid(1.) * 2. - 1.).abs() }
        let v = crate::fx::hsl([c[0], c[1], c[2]], |h| h[0] = (h[0] + (hue / 360. * f) as f64).rem_euclid(1.));
        [v[0], v[1], v[2], c[3]]
    };
    let mut l: Vec<([f32; 2], [f32; 2], f32, Px, Px)> = vec![];
    let sides: &[f32] = match side { 0 => &[1.], 1 => &[-1.], _ => &[1., -1.] };
    let ring = p.b("polar") || path.as_ref().is_some_and(|v| v.1);
    for g in sides {
        let tip = |i: usize| { let (q, d) = base[i]; [q[0] + d[0] * vals[i] * h * g, q[1] + d[1] * vals[i] * h * g] };
        for i in 0..n {
            let c = premul(mix(c2, c1, vals[i].min(1.)), 1.);
            let (c, o) = (tone(c, i), tone(c2, i));
            match mode {
                0 => l.push((base[i].0, tip(i), w / 2., c, o)),
                2 => l.push((tip(i), tip(i), w / 2., c, o)),
                _ => if i + 1 < n || ring { l.push((tip(i), tip((i + 1) % n), w / 2., c, o)) },
            }
        }
    }
    let r = w / 2.;
    let fe = (r * soft).max(0.5);
    // Inside Color di tengah garis, Outside Color di tepinya.
    const BAND: usize = 24;
    let (bw, mut bands) = (b.w.max(1), vec![vec![]; b.h.div_ceil(BAND)]);
    for (i, q) in l.iter().enumerate() {
        let (y0, y1) = (q.0[1].min(q.1[1]) - r - fe - 1., q.0[1].max(q.1[1]) + r + fe + 1.);
        if y1 < 0. || y0 >= b.h as f32 { continue }
        for k in &mut bands[(y0.max(0.) as usize) / BAND..=((y1 as usize).min(b.h - 1)) / BAND] { k.push(i) }
    }
    b.px.par_chunks_mut(bw * BAND).zip(&bands).enumerate().for_each(|(k, (rows, list))| for &i in list {
        let (a, z, r, c, o) = l[i];
        let (dx, dy) = (z[0] - a[0], z[1] - a[1]);
        let l2 = (dx * dx + dy * dy).max(1e-6);
        let (x0, x1) = ((a[0].min(z[0]) - r - fe - 1.).max(0.) as usize, ((a[0].max(z[0]) + r + fe + 2.).max(0.) as usize).min(bw));
        for (j, row) in rows.chunks_mut(bw).enumerate() {
            let y = (k * BAND + j) as f32 + 0.5;
            for (x, q) in row.iter_mut().enumerate().take(x1).skip(x0) {
                let x = x as f32 + 0.5;
                let t = (((x - a[0]) * dx + (y - a[1]) * dy) / l2).clamp(0., 1.);
                let d = (x - a[0] - dx * t).hypot(y - a[1] - dy * t);
                let v = if soft > 0. { 1. - smooth(r - fe, r + fe * 0.5, d) } else { (r - d + 0.5).clamp(0., 1.) };
                if v > 0. { *q = over(premul(mix(c, o, (d / r.max(0.5)).min(1.) * soft.max(0.15)), v), *q) }
            }
        }
    });
    if let Some(k) = keep { b.map(|x, y, q| over(q, k.px[y * bw + x])) }
    b
}

// ---------- Green Screen Pro ----------
/// Rollback, mask dalam dan luar.
pub fn screen_matte(b: &Buf, a: &mut Buf, k: &crate::key::Keyed, p: &Params, cx: &Ctx) {
    let w = b.w;
    let roll = p.f("rollback") / 100.;
    let (bl, wh) = (p.f("black") / 100., p.f("white") / 100.);
    if roll > 0. {
        // Tepi halus yang terpotong Clip Black dan Clip White dikembalikan di sekitar batasnya.
        let edge = { let mut g = a.clone(); g.map(|_, _, q| { let v = q[3]; [4. * v * (1. - v); 4] }); gauss(&g, 2. * b.scale, 2. * b.scale, true) };
        a.map(|x, y, q| { let i = y * w + x; let e = (edge.px[i][3] * 3.).min(1.) * roll; let raw = (k.alpha[i] * (wh - bl).max(0.01) + bl).clamp(0., 1.); let v = lerp(q[3], if q[3] > 0.5 { raw.max(0.5) } else { raw.min(0.5) }, e * 0.6); [v; 4] });
    }
    let so = p.f("garbage") * b.scale;
    for (key, inner) in [("inside", true), ("outside", false)] {
        let Some((v, _)) = mask_poly(b, p, cx, key) else { continue };
        let mut m = b.like();
        m.map(|x, y, _| if inside(&v, x as f32 + 0.5, y as f32 + 0.5) { [1.; 4] } else { [0.; 4] });
        if so > 0.3 { m = gauss(&m, so / 2., so / 2., true) }
        a.map(|x, y, q| { let g = m.px[y * w + x][3]; let v = if inner { q[3].max(g) } else { q[3] * (1. - g) }; [v; 4] });
    }
}
/// Koreksi warna objek dan tepinya, lalu pengganti warna di bagian yang alphanya dinaikkan.
pub fn screen_color<'a>(p: &Params, a: &'a Buf) -> impl Fn(usize, [f32; 3], Px, f32) -> [f32; 3] + Sync + 'a {
    let (fs, fc, fb) = (p.f("fg_sat") / 100., p.f("fg_con") / 100., p.f("fg_bri") / 100.);
    let (es, eb, ew) = (p.f("ed_sat") / 100., p.f("ed_bri") / 100., p.f("ed_w") * a.scale);
    let (rep, rc) = (p.i("replace"), p.c("rcolor"));
    let edge = (es != 1. || eb != 0.).then(|| { let m = if ew > 0.05 { spread(a, -ew) } else { a.clone() }; m.px.par_iter().map(|q| q[3]).collect::<Vec<f32>>() });
    move |i, c, src, raw| {
        let v = a.px[i][3];
        let adj = |c: [f32; 3], s: f32, k: f32, b: f32| { let y = crate::fx2::y709(c); c.map(|x| (((y + (x - y) * s) - 0.5) * (1. + k) + 0.5 + b).clamp(0., 1.)) };
        let mut c = adj(c, fs, fc, fb);
        if let Some(e) = &edge { let w = (1. - e[i]).clamp(0., 1.); if w > 0. { let q = adj(c, es, 0., eb); c = std::array::from_fn(|k| lerp(c[k], q[k], w)) } }
        let extra = (v - raw).max(0.) / v.max(1e-4);
        if rep > 0 && extra > 0.001 {
            let q = match rep { 1 => [src[0], src[1], src[2]], 2 => [rc[0], rc[1], rc[2]], _ => { let (y, z) = (crate::fx2::y709([src[0], src[1], src[2]]), crate::fx2::y709([rc[0], rc[1], rc[2]]).max(0.02)); [rc[0], rc[1], rc[2]].map(|v| (v * y / z).min(1.)) } };
            c = std::array::from_fn(|k| lerp(c[k], q[k], extra.min(1.)));
        }
        c
    }
}

// ---------- Colorama ----------
pub fn colorama(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (src, shift, rep, pal, bl, step) = (p.i("phase"), p.f("shift") / 360., p.f("cycles"), p.i("palette"), p.f("blend") / 100., p.b("hard"));
    let set = phase_colors(p);
    let n = set.len() as f32;
    let own = p.b("usegrad").then(|| bm_core::value::gradient(p.get("grad").text()));
    let (add, af, am) = (other(cx, p, "add", b.scale), p.i("add_from"), p.i("add_mode"));
    let (modi, mm, mc, tol, so) = (p.i("modify"), p.i("match"), p.c("mcolor"), p.f("tol") / 100., (p.f("msoft") / 100.).max(0.002));
    let (mask, mf) = (other(cx, p, "mask", b.scale), p.i("mask_from"));
    let me = b.like();
    let chroma = |c: Px| { let y = luma(c); [c[0] - y, c[1] - y, c[2] - y] };
    b.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        let mut v = phase_of(q, src);
        if let Some(a) = &add {
            let w = phase_of(pick(a, &me, fx, fy), af);
            v = match am { 0 => (v + w).rem_euclid(1.0001), 1 => (v + w).min(1.), 2 => (v + w) / 2., _ => v + w - v * w };
        }
        let g = if let Some(st) = &own {
            let f = (v.clamp(0., 1.) * rep * 0.99999 + shift).rem_euclid(1.);
            let f = if step { (f * st.len() as f32).floor() / st.len() as f32 } else { f };
            let c = bm_core::value::gradient_at(st, f);
            [c[0], c[1], c[2], 1.]
        } else {
            let f = (v.clamp(0., 1.) * rep * (1. - 1. / n * (pal != 0) as u32 as f32) + shift).rem_euclid(1.) * n;
            let i = f as usize % set.len();
            if step { set[i] } else { mix(set[i], set[(i + 1) % set.len()], f.fract()) }
        };
        let u = unmul(q);
        let (mut o, mut al) = ([g[0], g[1], g[2]], q[3]);
        if modi > 0 {
            let (a, c) = ([u[0], u[1], u[2]], o);
            let h = bm_core::expr::rgb_to_hsl(c[0] as f64, c[1] as f64, c[2] as f64);
            o = match modi {
                1 => crate::fx::hsl(a, |k| k[0] = h[0]),
                2 => crate::fx::hsl(a, |k| k[2] = h[2]),
                3 => crate::fx::hsl(a, |k| k[1] = h[1]),
                4 => crate::fx::hsl(a, |k| { k[1] = h[1]; k[2] = h[2] }),
                5..=7 => { let mut r = a; r[modi - 5] = c[modi - 5]; r }
                _ => { al *= luma([c[0], c[1], c[2], 1.]); a }
            };
        }
        let mut k = 1. - bl;
        if mm > 0 {
            let d = match mm {
                1 => ((u[0] - mc[0]).powi(2) + (u[1] - mc[1]).powi(2) + (u[2] - mc[2]).powi(2)).sqrt() / 1.732,
                2 => { let d = (phase_of(u, 1) - phase_of(mc, 1)).rem_euclid(1.); d.min(1. - d) * 2. }
                _ => { let (a, b) = (chroma(u), chroma(mc)); ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt() }
            };
            k *= 1. - smooth(tol, tol + so, d);
        }
        if let Some(m) = &mask { let w = pick(m, &me, fx, fy); let w = if mf % 2 == 1 { luma(w) } else { w[3] }; k *= if mf > 1 { 1. - w } else { w } }
        mix(q, premul([o[0], o[1], o[2], 1.], al), k)
    });
    b
}

// ---------- Caustics dari layer ----------
pub fn water(b: Buf, p: &Params, cx: &Ctx, w: &Buf) -> Buf {
    let s = b.scale;
    let (wd, ht) = (cx.size[0] as f32 * s, cx.size[1] as f32 * s);
    let sm = p.f("smooth") * s * 0.5;
    // Tinggi muka air di bidang keluaran.
    let mut h = b.like();
    h.map(|x, y, _| { let q = pick(w, &b, x as f32 + 0.5, y as f32 + 0.5); [luma(q), 0., 0., 1.] });
    if sm > 0.3 { h = gauss(&h, sm, sm, true) }
    let at = |x: f32, y: f32| h.sample_clamp(x, y)[0];
    let k = p.f("wave") * wd.min(ht) * 0.25;
    let grad = |x: f32, y: f32| [(at(x + 1., y) - at(x - 1., y)) / 2. * k, (at(x, y + 1.) - at(x, y - 1.)) / 2. * k];
    let depth = p.f("depth") * wd.min(ht);
    let bend = depth * (1. - 1. / p.f("refr").max(1.)) ;
    let (bot, bs) = (other(cx, p, "bottom", s), 1. / p.f("bottom_scale").max(0.01));
    let (sky, ss, si, conv) = (other(cx, p, "sky", s), 1. / p.f("sky_scale").max(0.01), p.f("sky_int"), p.f("conv"));
    let (surf, so, st) = (p.c("surf"), p.f("surf_op") / 100., p.f("strength"));
    let (lk, li, lc, lp, lh) = (p.i("light"), p.f("light_int"), p.c("light_color"), b.to_px(p.v2("light_pos")), p.f("light_h") * wd.min(ht));
    let (amb, dif, spe, sharp) = (p.f("amb") / 100., p.f("diff") / 100., p.f("spec") / 100., p.f("sharp2"));
    let mid = b.to_px([cx.size[0] / 2., cx.size[1] / 2.]);
    let fetch = |m: &Buf, x: f32, y: f32, z: f32| { let (x, y) = ((x - mid[0]) * z + mid[0], (y - mid[1]) * z + mid[1]); pick(m, &b, x, y) };
    let src = b.clone();
    let mut o = b.clone();
    o.map(|x, y, q| {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let g = grad(x, y);
        let (bx, by) = (x + g[0] * bend, y + g[1] * bend);
        let mut c = if let Some(m) = &bot { fetch(m, bx, by, bs) } else { src.sample_clamp(bx, by) };
        // Cahaya mengumpul di tempat permukaan cekung: turunan kedua tinggi air.
        if st > 0. {
            let e = (depth * 0.05).max(2.);
            let lap = (at(bx + e, by) + at(bx - e, by) + at(bx, by + e) + at(bx, by - e) - 4. * at(bx, by)) * k / e;
            let f = (1. + st * (-lap) * 6.).clamp(0.2, 6.);
            c = [c[0] * f, c[1] * f, c[2] * f, c[3]];
        }
        let n = Vec3::new(-g[0], -g[1], 1.).normalize();
        let l = if lk == 0 { Vec3::new(lp[0] - mid[0], lp[1] - mid[1], lh) } else { Vec3::new(lp[0] - x, lp[1] - y, lh) }.normalize();
        let hv = (l + Vec3::Z).normalize();
        let d = amb + dif * n.dot(l).max(0.) * li;
        let mut v: [f32; 3] = std::array::from_fn(|i| lerp(c[i], surf[i] * d * lc[i], so));
        if let Some(m) = &sky { let q = fetch(m, x + g[0] * wd * (0.5 + conv), y + g[1] * wd * (0.5 + conv), ss); let fr = (0.35 + 0.65 * (1. - n.z).powi(2)) * si; for i in 0..3 { v[i] += q[i] * fr } }
        let sp = n.dot(hv).max(0.).powf(sharp) * spe * li;
        for i in 0..3 { v[i] = (v[i] + sp * lc[i]).clamp(0., 1.) }
        let a = c[3].max(so).max(q[3]).min(1.);
        [v[0] * a, v[1] * a, v[2] * a, a]
    });
    o
}

// ---------- Warp Stabilizer: Synthesize Edges ----------
/// Tepi yang kosong diisi dari frame lain yang sudah disejajarkan.
pub fn synth(b: Buf, p: &Params, cx: &Ctx, i: i64, inv: &DMat3, z: f32) -> Buf {
    let s = b.scale;
    let (sw, sh) = (cx.size[0] as f32 * s, cx.size[1] as f32 * s);
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    let fe = (p.f("efeather") * s).max(0.5);
    let fps = match cx.layer.kind { bm_core::LayerKind::Item(k) => cx.r.proj.footage(k).map(|f| f.fps), _ => None }.unwrap_or(cx.comp.fps);
    // (gambar, peta titik keluaran → titik gambar itu)
    let mut v: Vec<(Buf, DMat3)> = vec![(b.clone(), *inv)];
    let n = (p.f("synth") as i64).clamp(1, 60);
    let step = (n / 6).max(1);
    for sg in [1i64, -1] {
        let mut h = *inv;
        for k in 1..=n {
            let Some(m) = crate::fx11::motion(cx, if sg > 0 { i + k - 1 } else { i - k }) else { break };
            h = (if sg > 0 { m } else { m.inverse() }) * h;
            h *= 1. / h.z_axis.z;
            if k % step == 0 { if let Some(f) = crate::fx::at_time(cx, cx.t + (sg * k) as f64 / fps, s) { v.push((f, h)) } }
        }
    }
    let mid = [sw / 2., sh / 2.];
    let mut o = b.like();
    o.map(|x, y, _| {
        let (x, y) = (x as f32 + 0.5 + ox, y as f32 + 0.5 + oy);
        let q = DVec2::new((((x - mid[0]) / z + mid[0]) / sw) as f64, (((y - mid[1]) / z + mid[1]) / sw) as f64);
        let (mut c, mut left) = ([0f32; 4], 1f32);
        for (f, h) in &v {
            let g = bm_vision::planar::ap(h, q);
            let (gx, gy) = (g.x as f32 * sw, g.y as f32 * sw);
            // Dekat tepi gambar sumber, frame berikutnya mulai mengambil alih.
            let d = gx.min(gy).min(sw - gx).min(sh - gy);
            if d <= 0. { continue }
            let w = (d / fe).min(1.) * left;
            let e = f.sample_clamp(gx - f.ox as f32, gy - f.oy as f32);
            for k in 0..4 { c[k] += e[k] * w }
            left -= w;
            if left < 0.004 { break }
        }
        if left > 0.004 {
            let g = bm_vision::planar::ap(&v[0].1, q);
            let e = v[0].0.sample_clamp(g.x as f32 * sw - ox, g.y as f32 * sw - oy);
            for k in 0..4 { c[k] += e[k] * left }
        }
        c
    });
    o
}

// ---------- Particle World ----------
pub fn particles(mut b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    if !p.b("over") { b.px.iter_mut().for_each(|q| *q = [0.; 4]) }
    let (life, sd) = (p.n("life").max(0.01), p.n("seed") as u64);
    let fps = cx.comp.fps.max(1.);
    let from = (cx.layer.local(cx.layer.tin) - p.n("warm")).max(lt - life * 1.3);
    let (f0, f1) = ((from * fps).ceil() as i64, (lt * fps + 1e-6).floor() as i64);
    let k = |c: &str| p.f(c);
    let (anim, extra, ea) = (p.i("anim"), k("extra") / 50., k("extra_ang").to_radians());
    let (g, drag, tu, sh, z1, z2, c1, c2, fade, spin, add) = (k("gravity") * s, k("drag") + k("resist") / 100. * 6. + if anim == 3 { extra * 3. } else { 0. }, k("turb") * s, p.i("shape"), k("size1") * s / 2., k("size2") * s / 2., p.c("c1"), p.c("c2"), (k("fade") / 100.).max(0.001), k("spin").to_radians(), p.b("add"));
    let gd = compass(k("gdir"));
    let gv = Vec3::new(gd.0, gd.1, 0.) * g;
    let (floor, fact, bounce, rb) = (p.b("floor").then(|| b.to_px([0., cx.size[1] * p.n("floor_y") / 100.])[1]), p.i("floor_act"), k("bounce") / 100., k("rbounce") / 100.);
    let (mop, omap, svar, vol, cue, dist) = (k("max_op") / 100., p.i("opmap"), k("size_var") / 100., p.i("volume") == 1, k("depth") / 100., (k("dist") * s).max(1.));
    let cam = Mat3::from_euler(glam::EulerRot::XYZ, k("cam_x").to_radians(), k("cam_y").to_radians(), 0.);
    let mid = b.to_px([cx.size[0] / 2., cx.size[1] / 2.]);
    let eye = Vec3::new(mid[0], mid[1], 0.);
    let view = |w: Vec3| { let q = cam * (w - eye); let d = (dist + q.z) / dist; (d > 0.02).then(|| (mid[0] + q.x / d, mid[1] + q.y / d, 1. / d)) };
    let inherit = k("inherit") / 100.;
    let mut sp: Vec<(f32, Sprite)> = vec![];
    for f in f0..=f1 {
        let bt = f as f64 / fps;
        let q = Params { t: cx.layer.to_comp(bt), ..*p };
        let (rate, pos, ar) = (q.n("rate"), b.to_px(q.v2("pos")), q.v2("area"));
        let (pz, rz) = (q.f("pz") * s, q.f("rz") * s);
        let (dir, spr, vel, vr) = (q.f("dir"), q.f("spread"), q.f("speed") * s, q.f("speed_var") / 100.);
        let carry = if inherit != 0. { let w = Params { t: q.t - 1. / fps, ..*p }; let o = b.to_px(w.v2("pos")); Vec3::new(pos[0] - o[0], pos[1] - o[1], 0.) * fps as f32 * inherit } else { Vec3::ZERO };
        let (a, z) = ((bt * rate).floor() as i64, ((bt + 1. / fps) * rate).floor() as i64);
        for i in a..z.min(a + 2000) {
            let id = hash(sd ^ hash(i as u64));
            let r = |n: u64| rnd(id, n) as f32;
            let born = bt + r(0) as f64 / fps;
            let age = (lt - born) as f32;
            let lf = life as f32 * (0.7 + 0.6 * r(1));
            if age < 0. || age >= lf { continue }
            let u = age / lf;
            let v = vel * (1. - vr * r(3));
            // Arah acak merata di bola.
            let ball = { let (c, t) = (r(10) * 2. - 1., r(11) * TAU); let m = (1. - c * c).max(0.).sqrt(); Vec3::new(m * t.cos(), m * t.sin(), c) };
            let aim = |d: f32, w: f32| { let (x, y) = compass(d + (r(2) - 0.5) * w); Vec3::new(x, y, (r(12) - 0.5) * w.to_radians().sin().abs()).normalize_or(Vec3::NEG_Y) };
            let d0 = match anim {
                1 | 3 | 10 => ball,
                2 => aim(dir, 60. * extra),
                8 => aim(dir, 12. * extra),
                9 => aim(dir + 90. + ea.to_degrees(), 12. * extra),
                7 => aim(dir, spr * 0.6),
                _ => { let (x, y) = compass(dir + (r(2) - 0.5) * spr); Vec3::new(x, y, if rz > 0. || cam != Mat3::IDENTITY { (r(12) - 0.5) * (spr / 90.).min(1.) } else { 0. }) }
            };
            let (ra, rr) = (r(4) * TAU, r(5).sqrt());
            let p0 = Vec3::new(pos[0] + ra.cos() * rr * ar[0] as f32 * s, pos[1] + ra.sin() * rr * ar[1] as f32 * s, pz + (r(13) - 0.5) * 2. * rz);
            let home = Vec3::new(pos[0], pos[1], pz);
            let place = |age: f32| {
                let (e, h) = if drag > 1e-3 { let e = (1. - (-drag * age).exp()) / drag; (e, (age - e) / drag) } else { (age, age * age / 2.) };
                let mut w = p0 + (d0 * v + carry) * e + gv * h;
                match anim {
                    // Twirl memutar mengelilingi sumbu tegak, Vortex mengelilingi pusat di bidang gambar.
                    4 | 5 => { let t = age * extra * 2.2 * if anim == 5 { r(14) * 2. - 1. } else { 1. } + ea; let q = w - home; let rad = (q.x.hypot(q.z) + v * 0.15 * age).max(0.); let t0 = r(15) * TAU; w = Vec3::new(home.x + (t0 + t).cos() * rad, home.y + q.y, home.z + (t0 + t).sin() * rad) }
                    6 => { let q = w - home; let t = age * extra * 3. / (0.4 + q.truncate().length() / (200. * s)) + ea; let (x, y) = rot2(q.x, q.y, t); w = home + Vec3::new(x, y, q.z) }
                    7 => { let q = (w.x - home.x) * (1. - (age / lf * 0.8 * extra.min(1.2)).min(0.95)); w.x = home.x + q; w.y -= 0.5 * 160. * s * extra * age * age * 0.5; w.x += noise3(age * 2., r(6) * 50., 0., 5) * 24. * s * extra }
                    _ => {}
                }
                let m = if matches!(anim, 10 | 11) { tu + 120. * s * extra } else { tu };
                if m > 0. {
                    let f = m * age.min(1.5);
                    let c = 160. * s;
                    w += Vec3::new(noise3(w.x / c, w.y / c, age * 0.6 + r(6) * 3., 21), noise3(w.x / c + 40., w.y / c, age * 0.6 + r(6) * 3., 22), if cam != Mat3::IDENTITY || rz > 0. { noise3(w.x / c + 80., w.y / c, age * 0.6 + r(6) * 3., 23) } else { 0. }) * f;
                }
                w
            };
            let mut w = place(age);
            if let Some(fy) = floor {
                if w.y > fy && fact > 0 && p0.y < fy {
                    // Saat pertama menyentuh lantai dicari dengan belah dua.
                    let (mut a, mut z) = (0f32, age);
                    for _ in 0..18 { let m = (a + z) / 2.; if place(m).y > fy { z = m } else { a = m } }
                    let hit = place(z);
                    match fact {
                        3 => w = hit,
                        2 => w.y = fy,
                        _ => {
                            // Pantulan berulang: tiap kali kecepatan naiknya dikalikan kelentingan.
                            let dt = (z * 0.02).max(1e-3);
                            let mut vy = ((place(z).y - place((z - dt).max(0.)).y) / dt).abs() * bounce * (1. - rb * r(16));
                            let gr = gv.y.abs().max(40. * s);
                            let mut left = age - z;
                            w.y = fy;
                            for _ in 0..12 { let t = 2. * vy / gr; if vy < 2. { break } if left < t { w.y = fy - (vy * left - gr * left * left / 2.); break } left -= t; vy *= bounce }
                        }
                    }
                }
            }
            let Some((x, y, kz)) = view(w) else { continue };
            let al = match omap { 1 => 1., 2 => 1. - u, 3 => u, 4 => (1. - u).powi(3), _ => (u / fade).min((1. - u) / fade) }.clamp(0., 1.) * mop;
            let al = al * lerp(1., (1.5 * kz - 0.5).clamp(0., 1.), cue);
            let mut c = mix(c1, c2, u);
            if vol { let m = 0.55 + 0.45 * (1. - ((w.x - home.x).hypot(w.y - home.y) / (vel.max(1.) * lf)).min(1.)); c = [c[0] * m, c[1] * m, c[2] * m, c[3]] }
            let back = place((age - 0.02).max(0.));
            let rot = if sh == 4 { (w.x - back.x).atan2(-(w.y - back.y)) } else { spin * age * (r(7) * 2. - 1.) + r(8) * TAU };
            sp.push((kz, Sprite { x, y, r: lerp(z1, z2, u) * (1. + (r(9) - 0.5) * 2. * svar) * kz, c, a: al, rot, shape: sh, add }));
        }
    }
    sp.sort_by(|a, b| a.0.total_cmp(&b.0));
    if p.b("grid") {
        let y = floor.unwrap_or(b.to_px([0., cx.size[1] * 0.9])[1]);
        let (r, mut l) = (cx.size[0] as f32 * s * 0.5, vec![]);
        for i in -5..=5 { let t = i as f32 / 5. * r; for (a, z) in [(Vec3::new(mid[0] + t, y, -r), Vec3::new(mid[0] + t, y, r)), (Vec3::new(mid[0] - r, y, t), Vec3::new(mid[0] + r, y, t))] { if let (Some(a), Some(z)) = (view(a), view(z)) { l.push(([a.0, a.1], [z.0, z.1], 0.5, [0.25, 0.4, 0.45, 0.5])) } } }
        let pos: Vec<_> = (0..=24).filter_map(|i| { let t = lt - 1. + i as f64 / 12.; let q = b.to_px(Params { t: cx.layer.to_comp(t), ..*p }.v2("pos")); view(Vec3::new(q[0], q[1], p.f("pz") * s)) }).collect();
        for w in pos.windows(2) { l.push(([w[0].0, w[0].1], [w[1].0, w[1].1], 0.9, [1., 0.55, 0.2, 1.])) }
        crate::fx3::lines(&mut b, &l, false);
    }
    let Some(t) = other(cx, p, "tex", s) else { let v: Vec<Sprite> = sp.into_iter().map(|q| q.1).collect(); draw_sprites(&mut b, &v); return b };
    // Partikel bergambar layer lain.
    let tint = p.b("tex_color");
    let (tw, th) = (t.w as f32, t.h as f32);
    let big = tw.max(th).max(1.);
    let w = b.w;
    b.px.par_chunks_mut(w).enumerate().for_each(|(y, row)| for (_, q) in &sp {
        let (hr, fy) = (q.r * 1.45, y as f32 + 0.5 - q.y);
        if fy.abs() > hr || q.a <= 0. || q.r < 0.2 { continue }
        for x in (q.x - hr).max(0.) as usize..((q.x + hr + 1.).max(0.) as usize).min(w) {
            let (u, v) = rot2(x as f32 + 0.5 - q.x, fy, -q.rot);
            let k = big / (q.r * 2.);
            let mut c = t.sample(u * k + tw / 2., v * k + th / 2.);
            if c[3] <= 0. { continue }
            if tint { c = [c[0] * q.c[0], c[1] * q.c[1], c[2] * q.c[2], c[3]] }
            let c = mul(c, q.a);
            row[x] = if q.add { let d = row[x]; [(d[0] + c[0]).min(1.), (d[1] + c[1]).min(1.), (d[2] + c[2]).min(1.), d[3].max(c[3])] } else { over(c, row[x]) };
        }
    });
    b
}
