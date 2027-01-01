//! Efek lanjutan: warna serbaguna, lengkungan jaring, goresan, pecahan, petir, dan pembersih bintik.
use crate::buf::*;
use crate::fx::{curve_lut, other, rot2, Ctx, Lut};
use crate::puppet::{draw, Mesh};
use crate::{vector, Buf};
use bm_core::eval::Params;
use bm_core::noise::{hash, noise3, rnd};
use bm_core::{Group, Value};
use glam::{Mat3, Vec3};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use tiny_skia::{FillRule, LineCap, LineJoin, PathBuilder, Stroke, Transform};

fn lut(l: &[f32], x: f32) -> f32 {
    let f = x.clamp(0., 1.) * (l.len() - 1) as f32;
    let i = (f as usize).min(l.len() - 2);
    lerp(l[i], l[i + 1], f - i as f32)
}
pub(crate) fn y709(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
pub(crate) fn hue_of(c: [f32; 3]) -> (f32, f32) {
    let (mx, mn) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let d = mx - mn;
    if d < 1e-5 { return (0., 0.) }
    let h = if mx == c[0] { (c[1] - c[2]) / d } else if mx == c[1] { 2. + (c[2] - c[0]) / d } else { 4. + (c[0] - c[1]) / d };
    ((h / 6.).rem_euclid(1.), d)
}

pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    match p.group.kind.as_str() {
        "fx.grade" => grade(b, p),
        "fx.colorama" => colorama(b, p, cx),
        "fx.mesh" => {
            let k: Vec<[f32; 2]> = (0..16).map(|i| p.v2(&format!("p{}{}", i / 4 + 1, i % 4 + 1)).map(|v| v as f32)).collect();
            mesh_warp(&b, &k, cx.size.map(|v| v as f32), p.f("tension") / 100.)
        }
        "fx.stroke" => stroke(b, p, cx),
        "fx.roughen" => roughen(b, p),
        "fx.lightning" => lightning(b, p),
        "fx.shatter" => shatter(b, p, cx),
        "fx.cards" => cards(b, p, cx),
        "fx.degrain" => degrain(b, p, cx),
        _ => crate::fx3::apply(b, p, cx),
    }
}

// ---------- Warna ----------
fn grade(mut b: Buf, p: &Params) -> Buf {
    let k = |s: &str| p.f(s) / 100.;
    let file = p.get("file");
    let table = crate::fx::lut3(file.text());
    let lut_a = k("lut");
    let first = crate::fx::lut3(p.get("input").text());
    let wave = |s: &str| if let Value::Curve(c) = p.get(s) { if c.iter().all(|q| (q[1] - 0.5).abs() < 1e-6) { None } else { Some(curve_lut(&c)) } } else { None };
    let (hh, hs, hl, ls, ss) = (wave("hh"), wave("hs"), wave("hl"), wave("ls"), wave("ss"));
    let (s0, s1, l0, l1) = (k("k_s0"), k("k_s1"), k("k_l0"), k("k_l1"));
    let (show, kt, kc, kb) = (p.b("k_mask"), k("k_temp"), k("k_con"), p.f("k_blur") * b.scale);
    let (t, g) = (k("temp"), k("tint"));
    let wb = [1. + t * 0.35 + g * 0.1, 1. - g * 0.25, 1. - t * 0.35 + g * 0.1];
    let ex = 2f32.powf(p.f("exposure"));
    let (con, hi, sh, wh, bl) = (k("contrast"), k("highlights"), k("shadows"), k("whites"), k("blacks"));
    let (fade, sat, vib) = (k("faded"), 1. + k("sat"), k("vibrance"));
    let c: Vec<Vec<f32>> = ["rgb", "r", "g", "b"].iter().map(|s| if let Value::Curve(c) = p.get(s) { curve_lut(&c) } else { curve_lut(&[]) }).collect();
    let plain = ["rgb", "r", "g", "b"].iter().all(|s| matches!(p.get(s), Value::Curve(c) if c.len() == 2 && c[0] == [0., 0.] && c[1] == [1., 1.]));
    // Roda warna: abu-abu berarti netral; kecerahannya mengatur terang wilayah itu.
    let wheel = |s: &str| { let c = p.c(s); let m = (c[0] + c[1] + c[2]) / 3.; let l = m - 0.5; std::array::from_fn::<f32, 3, _>(|i| (c[i] - m) * 0.6 + l * 0.6) };
    let (ws, wm, wl) = (wheel("w_shadow"), wheel("w_mid"), wheel("w_high"));
    let (key, kw, kh, ks, kl) = (p.f("key") / 360., (p.f("range") / 360.).max(0.002), p.f("k_hue") / 360., k("k_sat"), k("k_light"));
    let hsl_on = kh.abs() > 1e-5 || ks.abs() > 1e-4 || kl.abs() > 1e-4 || kt != 0. || kc != 0. || show;
    let key_of = |v: [f32; 3]| {
        let (h, s) = hue_of(v);
        let dist = { let d = (h - key).rem_euclid(1.); d.min(1. - d) };
        let band = |x: f32, a: f32, z: f32| if a <= 0. && z >= 1. { 1. } else { smooth(a - 0.08, a + 0.001, x) * (1. - smooth(z - 0.001, z + 0.08, x)) };
        (1. - smooth(kw * 0.5, kw, dist)) * smooth(0.02, 0.12, s) * band(s, s0, s1) * band(y709(v), l0, l1)
    };
    // Topeng yang diburamkan dihitung dari gambar masukan.
    let soft = (hsl_on && kb > 0.2).then(|| { let mut m = b.clone(); m.map(|_, _, q| { let u = unmul(q); [key_of([u[0], u[1], u[2]]) * q[3], 0., 0., q[3]] }); gauss(&m, kb / 2., kb / 2., true) });
    let bw = b.w;
    b.map(|px, py, q0| {
        if q0[3] <= 0. { return q0 }
        let u = unmul(q0);
        let c0 = [u[0], u[1], u[2]];
        let c0 = match &first { Some(l) => l.at(c0), None => c0 };
        let o = (|c0: [f32; 3]| -> [f32; 3] {
        // Eksposur dan keseimbangan putih dihitung di ruang linear seperti cahaya sebenarnya.
        let mut v: [f32; 3] = std::array::from_fn(|i| (c0[i].max(0.).powf(2.2) * ex).powf(1. / 2.2) * wb[i]);
        let y = y709(v).clamp(0., 1.);
        // Tiap wilayah nada digeser dengan bobot halus supaya tidak ada batas yang terlihat.
        let d = sh * 0.32 * (1. - y).powi(2) * smooth(0., 0.25, y).max(0.25) + hi * 0.32 * y * y * (1. - smooth(0.85, 1.15, y) * 0.5)
            + wh * 0.28 * smooth(0.55, 1., y) + bl * 0.22 * (1. - smooth(0., 0.4, y));
        let r = (y + d).max(0.) / y.max(1e-3);
        v = if y > 0.02 { v.map(|x| x * r) } else { v.map(|x| (x + d).max(0.)) };
        if con != 0. {
            let s = 1. + con * if con > 0. { 1.6 } else { 0.8 };
            // Kurva S yang tetap bertemu 0 dan 1.
            let f = |x: f32| if con > 0. { let z = |x: f32| 1. / (1. + (-(x - 0.5) * 4. * s).exp()); let q = (z(x) - z(0.)) / (z(1.) - z(0.)); let q0 = { let z = |x: f32| 1. / (1. + (-(x - 0.5) * 4f32).exp()); (z(x) - z(0.)) / (z(1.) - z(0.)) }; x + q - q0 } else { 0.5 + (x - 0.5) * s };
            v = v.map(|x| if con > 0. && x > 1. { x } else { f(x.max(0.)) });
        }
        let y = y709(v).clamp(0., 1.);
        let (a, z) = (1. - smooth(0., 0.55, y), smooth(0.45, 1., y));
        let m = (1. - a - z).max(0.);
        v = std::array::from_fn(|i| v[i] + ws[i] * a + wm[i] * m + wl[i] * z);
        if !plain { v = std::array::from_fn(|i| lut(&c[0], lut(&c[i + 1], v[i]))) }
        if hh.is_some() || hs.is_some() || hl.is_some() || ls.is_some() || ss.is_some() {
            let (h, s) = hue_of(v);
            let (y, on) = (y709(v), smooth(0.01, 0.1, s));
            let g = |l: &Option<Vec<f32>>, x: f32| l.as_ref().map_or(0., |l| (lut(l, x) - 0.5) * 2.);
            let (dh, mut ds, dl) = (g(&hh, h) * 0.5 * on, g(&hs, h), g(&hl, h) * on);
            ds = (1. + ds) * (1. + g(&ls, y)) * (1. + g(&ss, s));
            v = crate::fx::hsl(v, |x| x[0] = (x[0] + dh as f64).rem_euclid(1.));
            let y2 = y709(v);
            v = v.map(|x| ((y2 + (x - y2) * ds) * 2f32.powf(dl)).clamp(0., 1.));
        }
        if hsl_on {
            let w = soft.as_ref().map_or_else(|| key_of(v), |m| m.px[py * bw + px][0]);
            if show { return [w; 3] }
            if w > 0. {
                let q = crate::fx::hsl(v, |x| { x[0] = (x[0] + kh as f64).rem_euclid(1.); x[1] *= 1. + ks as f64; x[2] *= 1. + kl as f64 });
                let q = [q[0] * (1. + kt * 0.35), q[1], q[2] * (1. - kt * 0.35)].map(|x| (x - 0.5) * (1. + kc) + 0.5);
                v = std::array::from_fn(|i| lerp(v[i], q[i], w));
            }
        }
        let y = y709(v);
        let sp = v[0].max(v[1]).max(v[2]) - v[0].min(v[1]).min(v[2]);
        // Vibrance menahan warna yang sudah pekat dan melindungi warna kulit.
        let skin = { let (h, _) = hue_of(v); 1. - 0.5 * (1. - smooth(0.03, 0.09, (h - 0.06).abs())) };
        let q = sat.max(0.) * (1. + vib * (1. - sp.clamp(0., 1.)) * if vib > 0. { skin } else { 1. });
        v = v.map(|x| y + (x - y) * q);
        if fade > 0. { v = v.map(|x| lerp(x, 0.09 + x * 0.83, fade)) }
        if let Some(t) = &table { let q = Lut::at(t, v); v = std::array::from_fn(|i| lerp(v[i], q[i], lut_a)) }
        v.map(|x| x.clamp(0., 1.))
        })(c0);
        premul([o[0], o[1], o[2], 1.], q0[3])
    });
    if show { return b }
    let sharp = k("sharpen");
    if sharp > 0. {
        let g = gauss(&b, 0.9 * b.scale.max(0.6), 0.9 * b.scale.max(0.6), true);
        b.map(|x, y, q| { let m = g.px[y * g.w + x]; let f = |c: usize| (q[c] + (q[c] - m[c]) * sharp * 2.).max(0.).min(q[3]); [f(0), f(1), f(2), q[3]] });
    }
    let vg = k("vignette");
    if vg != 0. {
        let (w, h) = (b.w as f32, b.h as f32);
        let (round, mid, fe) = (k("v_round"), k("v_mid") * 1.2 + 0.4, (k("v_feather") * 0.9).max(0.01));
        b.map(|x, y, q| {
            let (mut u, mut v) = ((x as f32 + 0.5) / w * 2. - 1., (y as f32 + 0.5) / h * 2. - 1.);
            // Roundness ke arah lingkaran memperhitungkan bentuk bidang; ke arah negatif menjadi kotak.
            if round > 0. { let m = w.max(h); u = lerp(u, u * w / m, round); v = lerp(v, v * h / m, round) }
            let pw = 2. + (-round).max(0.) * 10.;
            let r = if pw > 2. { (u.abs().powf(pw) + v.abs().powf(pw)).powf(1. / pw) } else { u.hypot(v) };
            let k = 1. - vg * smooth(mid - fe, mid + fe, r);
            [(q[0] * k).min(q[3]), (q[1] * k).min(q[3]), (q[2] * k).min(q[3]), q[3]]
        });
    }
    b
}
pub(crate) fn phase_of(q: Px, src: usize) -> f32 {
    let u = unmul(q);
    let c = [u[0], u[1], u[2]];
    match src { 0 => y709(c), 1 => hue_of(c).0, 2 => hue_of(c).1, 3 => c[0], 4 => c[1], 5 => c[2], _ => q[3] }
}
pub(crate) fn phase_colors(p: &Params) -> Vec<Px> {
    let own = ["c1", "c2", "c3", "c4"].map(|c| p.c(c));
    let hx = |h: u32| [(h >> 16 & 255) as f32 / 255., (h >> 8 & 255) as f32 / 255., (h & 255) as f32 / 255., 1.];
    match p.i("palette") {
        0 => vec![hx(0xff0000), hx(0xffff00), hx(0x00ff00), hx(0x00ffff), hx(0x0000ff), hx(0xff00ff)],
        1 => vec![hx(0x050008), hx(0x6b0a0a), hx(0xe8451a), hx(0xffc02e), hx(0xfffbe0)],
        2 => vec![hx(0x04101f), hx(0x0b3c5d), hx(0x1d9a9a), hx(0x9be8c8), hx(0xf4ffe9)],
        3 => vec![hx(0x120226), hx(0x5b0f8b), hx(0xd3208b), hx(0xff7a59), hx(0xffe29a)],
        4 => vec![hx(0x0a0a0a), hx(0x3b2a1a), hx(0xb5792e), hx(0xffe08a), hx(0x6b4a1f)],
        _ => own.to_vec(),
    }
}
fn colorama(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (src, shift, rep, pal, bl, step) = (p.i("phase"), p.f("shift") / 360., p.f("cycles"), p.i("palette"), p.f("blend") / 100., p.b("hard"));
    let set = phase_colors(p);
    let n = set.len() as f32;
    if bm_core::registry::wide(p.group) { return crate::fx16::colorama(b, p, cx) }
    b.map(|_, _, q| {
        if q[3] <= 0. { return q }
        let v = phase_of(q, src);
        // Nilai 1 berhenti tepat sebelum kembali ke warna pertama.
        let f = (v.clamp(0., 1.) * rep * (1. - 1. / n * (pal != 0) as u32 as f32) + shift).rem_euclid(1.) * n;
        let i = f as usize % set.len();
        let g = if step { set[i] } else { mix(set[i], set[(i + 1) % set.len()], f.fract()) };
        let o = premul(g, q[3]);
        mix(o, q, bl)
    });
    b
}

// ---------- Lengkungan ----------
/// Permukaan halus yang melewati ke-16 titik kendali.
fn mesh_warp(b: &Buf, k: &[[f32; 2]], z: [f32; 2], tension: f32) -> Buf {
    let rest = |i: usize| [z[0] * (i % 4) as f32 / 3., z[1] * (i / 4) as f32 / 3.];
    if (0..16).all(|i| { let r = rest(i); (r[0] - k[i][0]).hypot(r[1] - k[i][1]) < 0.05 }) { return b.clone() }
    let t = 1. - tension.clamp(0., 1.);
    let spline = |v: [f32; 4], x: f32| {
        // Catmull-Rom; titik luar diperoleh dengan memantulkan ujungnya.
        let s = (x * 3.).clamp(0., 3.);
        let i = (s as usize).min(2);
        let u = s - i as f32;
        let g = |j: i32| if j < 0 { 2. * v[0] - v[1] } else if j > 3 { 2. * v[3] - v[2] } else { v[j as usize] };
        let (p0, p1, p2, p3) = (g(i as i32 - 1), g(i as i32), g(i as i32 + 1), g(i as i32 + 2));
        let (m1, m2) = ((p2 - p0) / 2. * t + (p2 - p1) * (1. - t), (p3 - p1) / 2. * t + (p2 - p1) * (1. - t));
        let (u2, u3) = (u * u, u * u * u);
        (2. * u3 - 3. * u2 + 1.) * p1 + (u3 - 2. * u2 + u) * m1 + (3. * u2 - 2. * u3) * p2 + (u3 - u2) * m2
    };
    // Isi di luar bidang layer ikut terbawa secara lurus.
    let at = |u: f32, v: f32, c: usize| {
        let f = |u: f32, v: f32| spline(std::array::from_fn(|j| spline(std::array::from_fn(|i| k[j * 4 + i][c]), u)), v);
        let (cu, cv) = (u.clamp(0., 1.), v.clamp(0., 1.));
        let e = f(cu, cv);
        e + (if c == 0 { (u - cu) * z[0] } else { (v - cv) * z[1] })
    };
    let s = b.scale;
    let (x0, y0, x1, y1) = (b.ox as f32 / s, b.oy as f32 / s, (b.ox + b.w as i32) as f32 / s, (b.oy + b.h as i32) as f32 / s);
    let (nx, ny) = ((((x1 - x0) * s / 14.) as usize).clamp(12, 90), (((y1 - y0) * s / 14.) as usize).clamp(12, 90));
    let (mut r, mut q, mut tr) = (vec![], vec![], vec![]);
    for j in 0..=ny { for i in 0..=nx {
        let a = [lerp(x0, x1, i as f32 / nx as f32), lerp(y0, y1, j as f32 / ny as f32)];
        let (u, v) = (a[0] / z[0].max(1.), a[1] / z[1].max(1.));
        r.push(a);
        q.push([at(u, v, 0), at(u, v, 1)]);
        if i < nx && j < ny { let o = (j * (nx + 1) + i) as u32; let w = nx as u32 + 1; tr.push([o, o + 1, o + w]); tr.push([o + 1, o + w + 1, o + w]) }
    } }
    draw(b, &Mesh { rest: r, pos: q, tris: tr })
}

// ---------- Goresan ----------
pub(crate) fn mask_offset(cx: &Ctx) -> [f64; 2] {
    if matches!(cx.layer.kind, bm_core::LayerKind::Shape | bm_core::LayerKind::Text) { cx.size.map(|v| v / 2.) } else { [0.; 2] }
}
/// Cakupan goresan digambar ke buffer berwarna putih.
pub(crate) fn ink(b: &Buf, path: &tiny_skia::Path, w: f32, off: [f64; 2]) -> Option<Buf> {
    let st = Stroke { width: w.max(0.05), line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
    let o = vector::stroke(path, &st)?;
    let mut m = Buf::at(b.w, b.h, b.ox, b.oy, b.scale);
    let d = vector::Draw { path: o, rule: FillRule::Winding, t: Transform::from_translate(off[0] as f32, off[1] as f32), paint: vector::Paint::Solid([1.; 4]), opacity: 1., mode: bm_core::Blend::Normal };
    vector::paint(&mut m, &d);
    Some(m)
}
fn stroke(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (w, hard, op, a, z, style, sp) = (p.n("size"), p.f("hard") / 100., p.f("opacity") / 100., p.n("start") / 100., p.n("end") / 100., p.i("style"), p.f("spacing") / 100.);
    let all = p.b("all");
    let mut v = vec![];
    for g in cx.layer.masks().filter(|g| g.enabled) {
        let q = Params { group: g, ..*p };
        if let Value::Path(x) = q.get("path") { if x.pts.len() > 1 { v.push(x) } }
        if !all && !v.is_empty() { break }
    }
    let base = |b: &Buf| if style == 0 { b.clone() } else { b.like() };
    if w <= 0. || op <= 0. || z <= a || v.is_empty() { return base(&b) }
    let v = if a > 0. || z < 1. { vector::trim(&v, a, z, 0., p.b("seq")) } else { v };
    let Some(path) = vector::to_skia(&v) else { return base(&b) };
    let e = (w as f32 * b.scale) as usize + 2;
    let b = if style == 2 { b } else { b.pad(e) };
    // Jarak antarcap lebih dari 100% berarti titik-titik, bukan garis penuh.
    let path = if sp > 1. {
        let d = tiny_skia::StrokeDash::new(vec![0.01, w as f32 * sp], 0.);
        d.and_then(|d| path.dash(&d, 1.)).unwrap_or(path)
    } else { path };
    let soft = (1. - hard) * w as f32 * 0.5;
    let Some(mut m) = ink(&b, &path, (w as f32 - soft).max(0.5), mask_offset(cx)) else { return base(&b) };
    if soft * b.scale > 0.3 { m = gauss(&m, soft * b.scale * 0.6, soft * b.scale * 0.6, false) }
    let c = p.c("color");
    let mut o = b;
    let mm = &m;
    let ow = o.w;
    o.map(|x, y, q| {
        let k = mm.px[y * ow + x][3] * op;
        match style { 0 => over(premul(c, k), q), 1 => premul(c, k), _ => mul(q, k) }
    });
    o
}

// ---------- Tepi kasar ----------
fn roughen(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (ty, bd, sharp, z, oct, evo, off, sd) = (p.i("type"), p.f("border") * s, p.f("sharp").max(0.05), (p.f("scale") * s).max(0.5), p.f("complexity").clamp(1., 10.), p.f("evolution") / 90., p.v2("offset"), p.n("seed") as u32);
    if bd < 0.05 { return b }
    let c = p.c("color");
    // Alpha yang dikaburkan menjadi pengukur jarak dari tepi ke dalam.
    let a = gauss(&b.pad(2), bd * 0.5, bd * 0.5, false);
    let (ax, ay, ox, oy) = (b.ox - a.ox, b.oy - a.oy, b.ox as f32 - off[0] as f32 * s, b.oy as f32 - off[1] as f32 * s);
    let mut o = b;
    o.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let d = ((a.get(x as i32 + ax, y as i32 + ay)[3] - 0.5) * 2.).clamp(0., 1.);
        if d >= 0.999 { return q }
        let (u, v) = ((x as f32 + ox) / z, (y as f32 + oy) / z);
        let (mut n, mut k, mut f, mut t) = (0., 1., 1., 0.);
        for i in 0..oct.ceil() as u32 {
            let w = (oct - i as f32).min(1.) * k;
            let q = noise3(u * f, v * f, evo + i as f32 * 3.7, sd.wrapping_add(i * 271));
            n += w * match ty { 2 => 1. - q.abs() * 2.6, _ => q };
            t += w;
            k *= 0.55;
            f *= 2.1;
        }
        let n = (n / t * if ty == 2 { 1. } else { 1.5 } * 0.5 + 0.5).clamp(0.02, 0.98);
        let e = 0.5 / (sharp * 4.);
        let m = smooth(n - e, n + e, d + e * 0.5);
        if ty == 1 {
            // Karat: bagian tepi yang tersisa berubah warna.
            let r = (1. - d).powf(0.6) * (0.5 + n * 0.8);
            let g = mix(q, premul(c, q[3]), r.clamp(0., 0.9));
            return mul(g, m);
        }
        mul(q, m)
    });
    o
}

// ---------- Petir ----------
struct Bolt { pts: Vec<[f32; 2]>, w: f32, a: f32 }
#[allow(clippy::too_many_arguments)]
fn bolt(out: &mut Vec<Bolt>, a: [f32; 2], z: [f32; 2], w: f32, al: f32, turb: f32, fork: f32, evo: f32, id: u64, depth: u32) {
    let len = (z[0] - a[0]).hypot(z[1] - a[1]);
    if len < 2. || out.len() > 400 { return }
    let n = ((len / 5.) as usize).clamp(8, 260);
    let (dx, dy) = ((z[0] - a[0]) / len, (z[1] - a[1]) / len);
    let sd = hash(id) as u32;
    let mut pts = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let u = i as f32 / n as f32;
        // Simpangan bertingkat, mengecil di kedua ujung.
        let env = (u * (1. - u) * 4.).sqrt().min(1.);
        let (mut d, mut k, mut f) = (0., 1., 2.3);
        for o in 0..6 {
            d += noise3(u * f + (id % 97) as f32, evo + o as f32 * 9.1, o as f32 * 2.3, sd) * k;
            k *= 0.58;
            f *= 2.2;
        }
        let d = d * turb * len * 0.16 * env;
        pts.push([a[0] + dx * len * u - dy * d, a[1] + dy * len * u + dx * d]);
    }
    if depth < 4 {
        let cnt = (fork * 9. * (1. - depth as f32 * 0.22)).round() as u64;
        for j in 0..cnt {
            // Cabang muncul dan hilang bersama perubahan evolusi.
            let step = (evo * 1.7 + rnd(id, 900 + j) as f32).floor() as i64 as u64;
            let r = |k: u64| rnd(hash(id ^ (j << 20)) ^ step, k) as f32;
            if r(0) > 0.55 + fork * 0.4 { continue }
            let i = ((0.12 + 0.75 * r(1)) * n as f32) as usize;
            let g = (r(2) - 0.5) * 1.7;
            let (cx, cy) = rot2(dx, dy, if g.abs() < 0.25 { 0.35f32.copysign(g) } else { g });
            let l = len * (1. - i as f32 / n as f32 + 0.15) * (0.2 + 0.4 * r(3));
            let s = pts[i];
            bolt(out, s, [s[0] + cx * l, s[1] + cy * l], w * 0.55, al * 0.75, turb * 1.1, fork * 0.75, evo, hash(id.wrapping_mul(31) ^ j ^ (depth as u64) << 40), depth + 1);
        }
    }
    out.push(Bolt { pts, w, a: al });
}
fn lightning(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (o, d) = (b.to_px(p.v2("origin")), b.to_px(p.v2("target")));
    let (ty, evo, sd) = (p.i("type"), p.f("state") * 0.35, p.n("seed") as u64);
    let (w, tu, fk) = (p.f("core") * s, p.f("turb"), p.f("fork") / 100.);
    let mut v = vec![];
    match ty {
        1 => {
            // Menyambar ke segala arah.
            let r = (d[0] - o[0]).hypot(d[1] - o[1]);
            let n = 7;
            for i in 0..n {
                let g = (i as f32 + rnd(sd, i) as f32 * 0.8) / n as f32 * TAU + noise3(evo * 0.4, i as f32 * 7., 0., 5) * 0.8;
                bolt(&mut v, o, [o[0] + g.cos() * r, o[1] + g.sin() * r], w, 1., tu, fk * 0.6, evo, hash(sd ^ (i << 9)), 1);
            }
        }
        _ => bolt(&mut v, o, d, w, 1., tu, if ty == 2 { 0. } else { fk }, evo, hash(sd ^ 77), 0),
    }
    let base = if p.b("over") { b } else { b.like() };
    let mut core = Buf::at(base.w, base.h, 0, 0, 1.);
    for t in &v {
        let mut pb = PathBuilder::new();
        for (i, q) in t.pts.iter().enumerate() { if i == 0 { pb.move_to(q[0], q[1]) } else { pb.line_to(q[0], q[1]) } }
        let Some(path) = pb.finish() else { continue };
        let st = Stroke { width: t.w.max(0.7), line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        let Some(q) = vector::stroke(&path, &st) else { continue };
        vector::paint(&mut core, &vector::Draw { path: q, rule: FillRule::Winding, t: Transform::identity(), paint: vector::Paint::Solid([1.; 4]), opacity: t.a * (t.w / 0.7).min(1.), mode: bm_core::Blend::Normal });
    }
    let r = p.f("glow") * s;
    let (co, go) = (p.f("opacity") / 100., p.f("glow_op") / 100.);
    let (cc, gc) = (p.c("color"), p.c("glow_color"));
    let (g1, g2) = (gauss(&core, r * 0.18 + 0.5, r * 0.18 + 0.5, false), gauss(&core, r * 0.6 + 0.5, r * 0.6 + 0.5, false));
    let k = (r / w.max(0.7)).clamp(1., 14.);
    let mut b = base;
    let bw = b.w;
    b.map(|x, y, q| {
        let i = y * bw + x;
        let g = ((g1.px[i][3] * 1.1 + g2.px[i][3] * k * 0.7) * go).min(1.);
        let c = core.px[i][3] * co;
        // Cahaya ditambahkan (screen), inti menutupi.
        let l = premul(gc, g);
        let q = std::array::from_fn(|c| q[c] + l[c] - q[c] * l[c]);
        over(premul(cc, c), q)
    });
    b
}

// ---------- Pecahan ----------
/// Kepingan cembung pada bidang gambar; `poly` dalam piksel layer.
struct Piece {
    poly: Vec<[f32; 2]>,
    c: [f32; 2],
    rot: Mat3,
    pos: Vec3,
    back: bool,
    fade: f32,
}
/// Gambar kepingan dengan perspektif. `focal` = jarak kamera dalam piksel layer.
fn draw_pieces(src: &Buf, back: Option<&Buf>, v: &[Piece], focal: f32, centre: [f32; 2], thick: f32, light: f32, side: Option<Px>, out: &mut Buf) {
    let s = src.scale;
    struct Face<'a> { z: f32, q: Vec<[f32; 2]>, inv: Mat3, tex: Option<&'a Buf>, flip: bool, shade: f32, col: Option<Px>, a: f32 }
    let project = |w: Vec3| { let k = focal / (focal + w.z).max(focal * 0.02); [((centre[0] + (w.x - centre[0]) * k) * s) - out.ox as f32, ((centre[1] + (w.y - centre[1]) * k) * s) - out.oy as f32] };
    let sun = Vec3::new(-0.35, -0.5, -0.8).normalize();
    let mut faces: Vec<Face> = v.par_iter().filter(|p| p.fade > 0.003).flat_map_iter(|p| {
        let m = p.rot;
        let c = Vec3::new(p.c[0], p.c[1], 0.);
        let to = |q: [f32; 2], z: f32| m * (Vec3::new(q[0], q[1], z) - c) + c + p.pos;
        let mut f = vec![];
        if (0..p.poly.len()).any(|i| to(p.poly[i], 0.).z < -focal * 0.95) { return f }
        let n = m * Vec3::Z;
        let mid = to(p.c, 0.);
        let eye = mid - Vec3::new(centre[0], centre[1], -focal);
        // Bidang (u, v, 1) → layar; kebalikannya mengambil warna.
        let plane = |z: f32| {
            let (e1, e2, o) = (m * Vec3::X, m * Vec3::Y, to([0., 0.], z));
            let col = |v: Vec3, w: f32| Vec3::new(focal * (v.x - centre[0] * w) + centre[0] * (v.z + focal * w), focal * (v.y - centre[1] * w) + centre[1] * (v.z + focal * w), v.z + focal * w);
            Mat3::from_cols(col(e1, 0.), col(e2, 0.), col(o, 1.)).inverse()
        };
        let front = n.dot(eye) > 0.;
        let lit = |n: Vec3| 1. - light * 0.75 + light * 0.75 * (n.dot(sun).abs() * 1.15).min(1.1);
        // Kepingan yang masih di tempatnya tidak digelapkan.
        let still = (1. - n.z.abs()).max(p.pos.length() / 400.).min(1.) * 1.;
        let sh = lerp(1., lit(n), (still * 6.).min(1.));
        let z = if front { 0. } else { thick };
        if front || p.back || thick > 0. {
            f.push(Face { z: mid.z - if front { 0. } else { -0.01 }, q: p.poly.iter().map(|q| project(to(*q, z))).collect(), inv: plane(z), tex: if front { Some(src) } else { Some(back.unwrap_or(src)) }, flip: !front && back.is_some(), shade: if front || back.is_some() { sh } else { sh * 0.6 }, col: None, a: p.fade });
        }
        if thick > 0. && still > 1e-3 {
            for i in 0..p.poly.len() {
                let (a, b) = (p.poly[i], p.poly[(i + 1) % p.poly.len()]);
                let (w0, w1, w2, w3) = (to(a, 0.), to(b, 0.), to(b, thick), to(a, thick));
                let nn = (w1 - w0).cross(w3 - w0);
                if nn.length_squared() < 1e-6 { continue }
                let nn = nn.normalize();
                let cc = (w0 + w2) / 2.;
                let ec = cc - Vec3::new(centre[0], centre[1], -focal);
                // Hanya sisi yang menghadap kamera.
                let outw = { let o = cc - (mid + m * Vec3::Z * thick / 2.); nn * nn.dot(o).signum() };
                if outw.dot(ec) >= 0. { continue }
                let t = [(a[0] + b[0]) / 2. * 0.96 + p.c[0] * 0.04, (a[1] + b[1]) / 2. * 0.96 + p.c[1] * 0.04];
                let col = side.unwrap_or_else(|| src.sample(t[0] * s - src.ox as f32, t[1] * s - src.oy as f32));
                f.push(Face { z: cc.z + 0.005, q: [w0, w1, w2, w3].map(project).to_vec(), inv: Mat3::IDENTITY, tex: None, flip: false, shade: lit(outw) * 0.75, col: Some(col), a: p.fade });
            }
        }
        f
    }).collect();
    faces.sort_by(|a, b| b.z.total_cmp(&a.z));
    let w = out.w;
    const BAND: usize = 32;
    let (sox, soy, h) = (src.ox as f32, src.oy as f32, out.h as f32);
    let (oox, ooy) = (out.ox as f32, out.oy as f32);
    let bands: Vec<Vec<u32>> = {
        let mut v = vec![vec![]; out.h.div_ceil(BAND)];
        for (i, f) in faces.iter().enumerate() {
            let (a, z) = f.q.iter().fold((f32::MAX, f32::MIN), |a, q| (a.0.min(q[1]), a.1.max(q[1])));
            if !(z >= -1. && a <= h + 1.) { continue }
            for b in (a - 1.).max(0.) as usize / BAND..=((z + 1.).min(h - 1.).max(0.) as usize / BAND) { v[b].push(i as u32) }
        }
        v
    };
    out.px.par_chunks_mut(w * BAND).zip(&bands).enumerate().for_each(|(k, (px, list))| {
        for &i in list {
            let f = &faces[i as usize];
            let n = f.q.len();
            let area: f32 = (0..n).map(|i| { let (a, b) = (f.q[i], f.q[(i + 1) % n]); a[0] * b[1] - b[0] * a[1] }).sum();
            if !area.is_finite() || area.abs() < 0.05 { continue }
            let sg = area.signum();
            // Setengah bidang bernormal satuan: jarak ke tepi langsung menjadi cakupan.
            let e: Vec<[f32; 3]> = (0..n).filter_map(|i| { let (a, b) = (f.q[i], f.q[(i + 1) % n]); let (dx, dy) = (b[0] - a[0], b[1] - a[1]); let l = dx.hypot(dy); (l > 1e-4).then(|| { let (nx, ny) = (-dy / l * sg, dx / l * sg); [nx, ny, -(a[0] * nx + a[1] * ny)] }) }).collect();
            let (xa, xb) = f.q.iter().fold((f32::MAX, f32::MIN), |a, q| (a.0.min(q[0]), a.1.max(q[0])));
            let (xa, xb) = ((xa - 1.).max(0.) as usize, ((xb + 2.).max(0.) as usize).min(w));
            for (j, row) in px.chunks_mut(w).enumerate() {
                let y = (k * BAND + j) as f32 + 0.5;
                for x in xa..xb {
                    let fx = x as f32 + 0.5;
                    let mut c = 1f32;
                    for g in &e { c = c.min(g[0] * fx + g[1] * y + g[2] + 0.5); if c <= 0. { break } }
                    if c <= 0. { continue }
                    let q = match (f.tex, f.col) {
                        (Some(t), _) => {
                            let r = f.inv * Vec3::new((fx + oox) / s, (y + ooy) / s, 1.);
                            if r.z.abs() < 1e-12 { continue }
                            let (mut u, v) = (r.x / r.z, r.y / r.z);
                            // Sisi belakang dibalik supaya gambarnya terbaca benar.
                            if f.flip { u = t.w as f32 / t.scale - u }
                            if f.flip { let k = t.scale; t.sample(u * k - t.ox as f32, v * k - t.oy as f32) } else { t.sample(u * s - sox, v * s - soy) }
                        }
                        (None, Some(c)) => c,
                        _ => continue,
                    };
                    let a = c.min(1.) * f.a;
                    if q[3] <= 0. { continue }
                    let q = [q[0] * f.shade * a, q[1] * f.shade * a, q[2] * f.shade * a, q[3] * a];
                    // Tepi yang bersebelahan saling melengkapi sehingga gambar utuh tidak bergaris.
                    let d = &mut row[x];
                    *d = if f.col.is_none() && c < 1. && d[3] < 1. {
                        // Dua tepi bersebelahan masing-masing menutupi sebagian piksel: jumlahkan, jangan tumpuk.
                        let a = (q[3] + d[3]).min(1.);
                        let r = if d[3] > 1e-4 { (a - q[3]).max(0.) / d[3] } else { 0. };
                        [q[0] + d[0] * r, q[1] + d[1] * r, q[2] + d[2] * r, a]
                    } else { over(q, *d) };
                }
            }
        }
    });
}
/// Potong poligon cembung dengan setengah bidang n·x <= d.
fn clip(p: &[[f32; 2]], n: [f32; 2], d: f32) -> Vec<[f32; 2]> {
    let f = |q: &[f32; 2]| q[0] * n[0] + q[1] * n[1] - d;
    let mut o = vec![];
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (fa, fb) = (f(&a), f(&b));
        if fa <= 0. { o.push(a) }
        if (fa < 0.) != (fb < 0.) && (fa - fb).abs() > 1e-9 { let t = fa / (fa - fb); o.push([lerp(a[0], b[0], t), lerp(a[1], b[1], t)]) }
    }
    o
}
fn tiles(ty: usize, x0: f32, y0: f32, x1: f32, y1: f32, n: f32, sd: u64) -> Vec<Vec<[f32; 2]>> {
    let (w, h) = (x1 - x0, y1 - y0);
    let c = (w.max(h) / n.max(1.)).max(4.).max((w * h / 6000.).sqrt());
    let (nx, ny) = ((w / c).ceil() as i32, (h / c).ceil() as i32);
    let rect = vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let bound = |mut p: Vec<[f32; 2]>| { for (n, d) in [([1., 0.], x1), ([-1., 0.], -x0), ([0., 1.], y1), ([0., -1.], -y0)] { p = clip(&p, n, d) } p };
    let mut v = vec![];
    match ty {
        // Kaca: diagram Voronoi dari titik acak.
        0 => {
            let pt = |i: i32, j: i32| { let r = |k| rnd(sd ^ hash((i as i64 as u64) << 32 ^ (j as u32 as u64)), k) as f32; [x0 + (i as f32 + r(1)) * c, y0 + (j as f32 + r(2)) * c] };
            // Sel di luar tepi ikut dibuat karena sebagian wilayahnya masuk ke gambar.
            for j in -1..=ny { for i in -1..=nx {
                let a = pt(i, j);
                let mut p = rect.clone();
                'o: for dj in -2..=2 { for di in -2..=2 {
                    if di == 0 && dj == 0 { continue }
                    let b = pt(i + di, j + dj);
                    let n = [b[0] - a[0], b[1] - a[1]];
                    p = clip(&p, n, (b[0] * b[0] + b[1] * b[1] - a[0] * a[0] - a[1] * a[1]) / 2.);
                    if p.len() < 3 { break 'o }
                } }
                v.push(p);
            } }
        }
        1 => {
            // Bata: baris berselang setengah.
            let (bw, bh) = (c * 1.6, c * 0.8);
            for j in 0..(h / bh).ceil() as i32 { for i in -1..(w / bw).ceil() as i32 + 1 {
                let (x, y) = (x0 + (i as f32 + if j % 2 == 0 { 0. } else { 0.5 }) * bw, y0 + j as f32 * bh);
                v.push(bound(vec![[x, y], [x + bw, y], [x + bw, y + bh], [x, y + bh]]));
            } }
        }
        3 => for j in 0..ny { for i in 0..nx {
            let (x, y) = (x0 + i as f32 * c, y0 + j as f32 * c);
            let (a, b, d, e) = ([x, y], [x + c, y], [x + c, y + c], [x, y + c]);
            for t in if (i + j) % 2 == 0 { [vec![a, b, d], vec![a, d, e]] } else { [vec![a, b, e], vec![b, d, e]] } { v.push(bound(t)) }
        } },
        4 => {
            let r = c * 0.62;
            let (dx, dy) = (r * 3f32.sqrt(), r * 1.5);
            for j in -1..(h / dy).ceil() as i32 + 1 { for i in -1..(w / dx).ceil() as i32 + 1 {
                let (cx, cy) = (x0 + (i as f32 + if j.rem_euclid(2) == 0 { 0. } else { 0.5 }) * dx, y0 + j as f32 * dy);
                v.push(bound((0..6).map(|k| { let a = (k as f32 + 0.5) * PI / 3.; [cx + r * a.cos(), cy + r * a.sin()] }).collect()));
            } }
        }
        _ => for j in 0..ny { for i in 0..nx { let (x, y) = (x0 + i as f32 * c, y0 + j as f32 * c); v.push(bound(vec![[x, y], [x + c, y], [x + c, y + c], [x, y + c]])) } },
    }
    v.retain(|p| p.len() > 2);
    v
}
fn centroid(p: &[[f32; 2]]) -> [f32; 2] {
    let n = p.len() as f32;
    p.iter().fold([0.; 2], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n])
}
fn extent(b: &Buf) -> [f32; 4] {
    let s = b.scale;
    [b.ox as f32 / s, b.oy as f32 / s, (b.ox + b.w as i32) as f32 / s, (b.oy + b.h as i32) as f32 / s]
}
fn shatter(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let lt = cx.layer.local(cx.t) as f32 - cx.layer.local(cx.layer.tin) as f32;
    let (t, sd) = (lt - p.f("start"), p.n("seed") as u64);
    let wide = bm_core::registry::wide(p.group);
    if t <= 0. && !wide || b.w < 2 || b.h < 2 { return b }
    let t = t.max(0.);
    let e = extent(&b);
    let at = p.v2("point").map(|v| v as f32);
    let (rad, st, tum, gr, spread, depth) = (p.f("radius").max(1.), p.f("force"), p.f("tumble") / 100., p.f("gravity"), p.f("random") / 100., p.f("depth") / 100.);
    let (vis, speed) = (p.f("viscosity"), p.f("wave").max(1.));
    let (at2, rad2, st2, gd) = (p.v2("point2").map(|v| v as f32), p.f("radius2"), p.f("force2"), { let a = p.f("gdir").to_radians(); (a.sin(), -a.cos()) });
    let (gate, thr, ginv, mass) = (crate::fx::other(cx, p, "grad", b.scale), p.f("thr") / 100., p.b("ginv"), p.f("massvar") / 100.);
    let pdir = p.f("pdir").to_radians();
    let all = if pdir == 0. { tiles(p.i("pattern"), e[0], e[1], e[2], e[3], p.f("reps"), sd) } else {
        // Pola diputar: petak dibuat di bidang yang lebih besar, diputar, lalu dipotong tepi gambar.
        let (mx, my, r) = ((e[0] + e[2]) / 2., (e[1] + e[3]) / 2., (e[2] - e[0]).hypot(e[3] - e[1]) / 2.);
        let (sn, cs) = pdir.sin_cos();
        tiles(p.i("pattern"), mx - r, my - r, mx + r, my + r, p.f("reps"), sd).into_iter().map(|q| {
            let mut q: Vec<[f32; 2]> = q.into_iter().map(|v| { let (x, y) = (v[0] - mx, v[1] - my); [mx + x * cs - y * sn, my + x * sn + y * cs] }).collect();
            for (n, d) in [([1., 0.], e[2]), ([-1., 0.], -e[0]), ([0., 1.], e[3]), ([0., -1.], -e[1])] { q = clip(&q, n, d) }
            q
        }).filter(|q| q.len() > 2).collect()
    };
    let v: Vec<Piece> = all.into_iter().enumerate().map(|(i, poly)| {
        let c = centroid(&poly);
        let r = |k: u64| rnd(sd ^ hash(i as u64), k) as f32;
        let d = [c[0] - at[0], c[1] - at[1]];
        let l = d[0].hypot(d[1]);
        // Gelombang kejut merambat dari titik benturan; di luar jangkauan kepingan tetap diam.
        let age = if l > rad { 0. } else { (t - l / speed).max(0.) };
        // Gaya kedua dan peta pemicu.
        let d2 = [c[0] - at2[0], c[1] - at2[1]];
        let l2 = d2[0].hypot(d2[1]);
        let age2 = if l2 > rad2 { 0. } else { (t - l2 / speed).max(0.) };
        let held = gate.as_ref().is_some_and(|m| { let q = m.sample_clamp(c[0] * m.scale - m.ox as f32, c[1] * m.scale - m.oy as f32); let v = luma(q); (if ginv { 1. - v } else { v }) < thr });
        let (age, age2) = if held { (0., 0.) } else { (age, age2) };
        let heavy = if wide { 1. / (1. + (r(9) - 0.5) * mass) } else { 1. };
        let g = if vis > 1e-3 { (1. - (-vis * age).exp()) / vis } else { age };
        let k = st * 160. * (1. - l / rad * 0.6) * (1. - spread * 0.6 * r(1));
        let (ux, uy) = if l > 1e-3 { (d[0] / l, d[1] / l) } else { (0., 0.) };
        let j = |n: u64| (r(n) - 0.5) * spread * 1.4;
        let fall = gr * 180. * age.max(age2).powi(2) / 2.;
        let mut q = Vec3::new((ux * 0.9 + j(2)) * k * g, (uy * 0.9 + j(3)) * k * g, -(0.7 + 0.8 * r(4)) * k * g * depth) * heavy;
        if age2 > 0. {
            let g = if vis > 1e-3 { (1. - (-vis * age2).exp()) / vis } else { age2 };
            let k = st2 * 160. * (1. - l2 / rad2 * 0.6) * (1. - spread * 0.6 * r(1)) * heavy;
            q += Vec3::new((d2[0] / l2.max(1e-3) * 0.9 + j(2)) * k * g, (d2[1] / l2.max(1e-3) * 0.9 + j(3)) * k * g, -(0.7 + 0.8 * r(4)) * k * g * depth);
        }
        q += Vec3::new(gd.0 * fall, gd.1 * fall, 0.);
        let age = age.max(age2);
        let ax = Vec3::new(r(5) - 0.5 + uy, r(6) - 0.5 - ux, (r(7) - 0.5) * 0.7).normalize_or(Vec3::X);
        Piece { poly, c, rot: Mat3::from_axis_angle(ax, age * tum * 7. * (0.4 + r(8))), pos: q, back: true, fade: if wide { let moving = age > 0.; match p.i("render") { 1 if moving => 0., 2 if !moving => 0., _ => if moving { p.f("op") / 100. } else { 1. } } } else { 1. } }
    }).collect();
    let s = b.scale;
    // Kanvas keluaran mencakup ruang jatuhnya kepingan.
    let m = (((e[2] - e[0]).max(e[3] - e[1]) * 0.8 * s) as usize).min(1500);
    let mut o = b.pad(m).like();
    let big = (e[2] - e[0]).max(e[3] - e[1]);
    let f = big * if wide { p.f("focal") } else { 1.4 };
    let mid = [(e[0] + e[2]) / 2., (e[1] + e[3]) / 2.];
    let mut v = v;
    let ang = ["cam_x", "cam_y", "cam_z"].map(|k| p.f(k).to_radians());
    let dolly = (p.f("dolly") / 100. - 1.) * f;
    if ang != [0.; 3] || dolly != 0. {
        // Kamera berputar mengelilingi tengah layer: sama dengan memutar semua kepingan ke arah sebaliknya.
        let r = Mat3::from_euler(glam::EulerRot::YXZ, -ang[1], ang[0], ang[2]);
        let m = Vec3::new(mid[0], mid[1], 0.);
        for p in &mut v { let c = Vec3::new(p.c[0], p.c[1], 0.); p.pos = m + r * (c + p.pos - m) + Vec3::Z * dolly - c; p.rot = r * p.rot; }
    }
    if p.i("view") > 0 {
        let pr = |w: Vec3| { let k = f / (f + w.z).max(f * 0.02); [(mid[0] + (w.x - mid[0]) * k) * s - o.ox as f32, (mid[1] + (w.y - mid[1]) * k) * s - o.oy as f32] };
        let mut l = vec![];
        for q in &v { let c = Vec3::new(q.c[0], q.c[1], 0.); let w: Vec<_> = q.poly.iter().map(|a| pr(q.rot * (Vec3::new(a[0], a[1], 0.) - c) + c + q.pos)).collect(); for i in 0..w.len() { l.push((w[i], w[(i + 1) % w.len()], 0.6, [0.85, 0.9, 1., 1.])) } }
        if p.i("view") == 2 { for (at, r, c) in [(at, rad, [1., 0.55, 0.2, 1.]), (at2, rad2, [0.3, 0.9, 0.7, 1.])] { let q = |i: usize| { let a = i as f32 / 48. * std::f32::consts::TAU; pr(Vec3::new(at[0] + r * a.cos(), at[1] + r * a.sin(), 0.)) }; if r > 0. { for i in 0..48 { l.push((q(i), q(i + 1), 0.8, c)) } } } }
        crate::fx3::lines(&mut o, &l, false);
        return o;
    }
    let back = crate::fx::other(cx, p, "back", s).map(|m| { let mut k = b.like(); k.map(|x, y, _| m.sample((x as f32 + 0.5 + b.ox as f32) * m.scale / s - m.ox as f32, (y as f32 + 0.5 + b.oy as f32) * m.scale / s - m.oy as f32)); k });
    draw_pieces(&b, back.as_ref(), &v, f, mid, p.f("extrude"), p.f("light") / 100., (p.i("side_mode") == 1).then(|| p.c("side_color")), &mut o);
    o
}
fn cards(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (d, wd) = (p.f("done") / 100., (p.f("width") / 100.).clamp(0.02, 1.));
    let bk = other(cx, p, "back", b.scale);
    if b.w < 2 || b.h < 2 || d <= 0. { return b }
    if d >= 1. { if let Some(k) = &bk { let mut o = b.like(); let r = k.scale / o.scale; let (ox, oy) = (o.ox as f32, o.oy as f32); o.map(|x, y, _| k.sample((x as f32 + 0.5 + ox) * r - k.ox as f32, (y as f32 + 0.5 + oy) * r - k.oy as f32)); return o } else { return b.like() } }
    let z = [cx.size[0] as f32, cx.size[1] as f32];
    let (nr, nc) = (p.i("rows").clamp(1, 200), p.i("cols").clamp(1, 200));
    let (axis, dir, ord, jit, sd, sc) = (p.i("axis"), p.i("dir"), p.i("order"), p.f("random") / 100., p.n("seed") as u64, p.f("scale") / 100.);
    let mut v = vec![];
    for j in 0..nr { for i in 0..nc {
        let r = |k: u64| rnd(sd ^ hash((j * 4099 + i) as u64), k) as f32;
        let (u, w) = ((i as f32 + 0.5) / nc as f32, (j as f32 + 0.5) / nr as f32);
        let o = match ord { 0 => u, 1 => 1. - u, 2 => w, 3 => 1. - w, 4 => (u + w) / 2., 5 => (u - 0.5).hypot(w - 0.5) / 0.7072, _ => r(1) };
        let o = lerp(o, r(2), jit);
        let k = smooth(0., 1., ((d * (1. + wd) - o * 1.) / wd).clamp(0., 1.));
        let g = k * PI * match dir { 0 => 1., 1 => -1., _ => if r(3) < 0.5 { 1. } else { -1. } };
        let (a, q) = ([z[0] * i as f32 / nc as f32, z[1] * j as f32 / nr as f32], [z[0] * (i + 1) as f32 / nc as f32, z[1] * (j + 1) as f32 / nr as f32]);
        let c = [(a[0] + q[0]) / 2., (a[1] + q[1]) / 2.];
        let m = lerp(1., sc, (k * PI).sin());
        let poly = [a, [q[0], a[1]], q, [a[0], q[1]]].iter().map(|x| [c[0] + (x[0] - c[0]) * m, c[1] + (x[1] - c[1]) * m]).collect();
        let hor = axis == 0 || axis == 2 && r(4) < 0.5;
        // Tanpa layer belakang, kartu menghilang saat membelakangi kamera.
        if bk.is_none() && k > 0.5 { continue }
        // Pusat putaran digeser ke tengah kartu, sehingga sisi belakang jatuh tepat di tempat yang sama.
        v.push(Piece { poly, c, rot: if hor { Mat3::from_rotation_x(g) } else { Mat3::from_rotation_y(g) }, pos: Vec3::new(0., 0., p.f("lift") * (k * PI).sin() * -z[1] / 100.), back: bk.is_some(), fade: 1. });
    } }
    let mut o = b.pad(((z[1] / nr as f32 * b.scale) as usize).min(600)).like();
    // Sisi belakang tiap kartu dibaca dari posisi kartu yang sama pada layer belakang.
    if let Some(k) = &bk {
        let (front, rear): (Vec<Piece>, Vec<Piece>) = v.into_iter().partition(|p| (p.rot * Vec3::Z).z > 0.);
        let mut all = front;
        let f = z[0].max(z[1]) * 1.6;
        let ctr = [z[0] / 2., z[1] / 2.];
        let li = p.f("light") / 100.;
        draw_pieces(&b, None, &all, f, ctr, 0., li, None, &mut o);
        all = rear.into_iter().map(|mut q| { let hor = (q.rot * Vec3::X).x > 0.; q.rot *= if hor { Mat3::from_rotation_x(PI) } else { Mat3::from_rotation_y(PI) }; q }).collect();
        draw_pieces(k, None, &all, f, ctr, 0., li, None, &mut o);
        return o;
    }
    draw_pieces(&b, None, &v, z[0].max(z[1]) * 1.6, [z[0] / 2., z[1] / 2.], 0., p.f("light") / 100., None, &mut o);
    o
}

// ---------- Bintik ----------
/// Simpangan baku bintik, dari median selisih antarpiksel di wilayah rata.
fn sigma(b: &Buf) -> [f32; 3] {
    let mut v: [Vec<f32>; 3] = Default::default();
    let st = ((b.w * b.h / 40_000) as f32).sqrt().max(1.) as usize;
    for y in (1..b.h.saturating_sub(1)).step_by(st) { for x in (1..b.w.saturating_sub(1)).step_by(st) {
        let g = |x: usize, y: usize| b.px[y * b.w + x];
        let c = g(x, y);
        if c[3] < 0.99 { continue }
        // Operator Immerkaer: hampir buta terhadap gradasi dan tepi lurus.
        let k: Px = std::array::from_fn(|i| { let q = |a: i32, d: i32| g((x as i32 + a) as usize, (y as i32 + d) as usize)[i]; q(-1, -1) + q(1, -1) + q(-1, 1) + q(1, 1) - 2. * (q(0, -1) + q(0, 1) + q(-1, 0) + q(1, 0)) + 4. * c[i] });
        for i in 0..3 { v[i].push(k[i].abs() / 6.) }
    } }
    v.map(|mut v| { if v.is_empty() { return 0. } let m = v.len() / 2; *v.select_nth_unstable_by(m, f32::total_cmp).1 * 1.4826 })
}
fn degrain(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (am, ch, tm, dt) = (p.f("amount") / 100., p.f("chroma") / 100., p.f("temporal") / 100., p.f("detail") / 100.);
    if am <= 0. && ch <= 0. || b.w < 5 || b.h < 5 { return b }
    let sg = sigma(&b);
    let sy = (0.0451 * sg[0] * sg[0] + 0.5115 * sg[1] * sg[1] + 0.0052 * sg[2] * sg[2]).sqrt();
    let sc = (sg[0].max(sg[2]) + sg[1]) * 0.6;
    if sy < 5e-4 && sc < 5e-4 { return b }
    // Terang dan warna dipisah: bintik warna boleh dihapus jauh lebih kuat tanpa merusak detail.
    let split = |b: &Buf| -> Vec<[f32; 3]> { b.px.par_iter().map(|q| { let y = 0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2]; [y, q[2] - y, q[0] - y] }).collect() };
    let mut near = vec![];
    if tm > 0. {
        let f = 1. / cx.comp.fps.max(1.);
        for k in [-1., 1., -2., 2.] {
            if let Some(e) = cx.r.layer_content(cx.comp, cx.layer, cx.t + k * f, b.scale, cx.depth + 1, Some(cx.index)) {
                if e.w == b.w && e.h == b.h && cx.layer.active(cx.t + k * f) { near.push(split(&e)) }
            }
        }
    }
    let v = split(&b);
    let (w, h) = (b.w as i32, b.h as i32);
    let (hy, hc) = ((sy * 1.05 * (0.4 + am)).max(1e-4), (sc * 2.2 * (0.4 + ch)).max(1e-4));
    let at = |v: &[[f32; 3]], x: i32, y: i32| v[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    // Non-local means: bandingkan petak 3x3, bukan piksel tunggal.
    const R: i32 = 4;
    const DISK: [(i32, i32); 9] = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)];
    let mut o = b.like();
    o.map(|x, y, _| {
        let (x, y) = (x as i32, y as i32);
        let c = at(&v, x, y);
        let (mut ay, mut wy, mut ac, mut wc) = (c[0], 1f32, [c[1], c[2]], 1f32);
        let mut top = 0f32;
        let mut add = |src: &[[f32; 3]], dx: i32, dy: i32, g: f32| {
            let mut e = 0.;
            for (i, j) in DISK { let d = at(&v, x + i, y + j)[0] - at(src, x + dx + i, y + dy + j)[0]; e += d * d }
            e /= 9.;
            let q = at(src, x + dx, y + dy);
            let k = (-(e - 2. * sy * sy).max(0.) / (hy * hy)).exp() * g;
            ay += q[0] * k;
            wy += k;
            top = top.max(k);
            let dc = (q[1] - c[1]).powi(2) + (q[2] - c[2]).powi(2);
            let k = (-(e - 2. * sy * sy).max(0.) / (hy * hy * 9.) - (dc - 4. * sc * sc).max(0.) / (hc * hc)).exp() * g;
            ac = [ac[0] + q[1] * k, ac[1] + q[2] * k];
            wc += k;
        };
        for dy in -R..=R { for dx in -R..=R { if (dx, dy) != (0, 0) { add(&v, dx, dy, 1.) } } }
        for n in &near { for (dx, dy) in DISK { add(n, dx, dy, tm * if (dx, dy) == (0, 0) { 6. } else { 1.5 }) } }
        let l = lerp(c[0], ay / wy, am.min(1.));
        // Kembalikan sebagian detail halus.
        let l = lerp(l, c[0], dt * 0.5);
        let q = [ac[0] / wc, ac[1] / wc];
        let (cb, cr) = (lerp(c[1], q[0], ch.min(1.)), lerp(c[2], q[1], ch.min(1.)));
        let (r, bl) = (l + cr, l + cb);
        let g = (l - 0.2126 * r - 0.0722 * bl) / 0.7152;
        [r, g, bl, 0.]
    });
    o.px.par_iter_mut().zip(&b.px).for_each(|(o, b)| { let a = b[3]; for c in 0..3 { o[c] = o[c].max(0.).min(a.max(b[c])) } o[3] = a });
    o
}

// ---------- Audio ----------
pub fn is_audio(kind: &str) -> bool {
    kind.starts_with("fx.a_")
}
/// Lama suara sebelumnya (detik) yang ikut menentukan hasil sekarang.
pub fn tail(p: &Params) -> f64 {
    match p.group.kind.as_str() {
        "fx.a_delay" => { let f = (p.n("feedback") / 100.).clamp(0., 0.95); let n = if f < 0.01 { 1. } else { ((0.001f64).ln() / f.ln()).ceil() + 1. }; (p.n("time") / 1000. * n).min(12.) }
        "fx.a_reverb" => (p.n("decay") * 1.2 + 0.2).min(12.),
        "fx.a_comp" | "fx.a_gate" | "fx.a_deess" => 0.5,
        "fx.a_flange" => 0.5,
        _ => 0.06,
    }
}
struct Biquad { b: [f32; 3], a: [f32; 2], z: [[f32; 2]; 2] }
impl Biquad {
    /// `ty`: 0 rak bawah, 1 lonceng, 2 rak atas, 3 lolos rendah, 4 lolos tinggi (rumus RBJ).
    fn set(&mut self, ty: usize, hz: f64, db: f64, q: f64, rate: f64) {
        let w = std::f64::consts::TAU * (hz / rate).clamp(1e-5, 0.49);
        let (s, c) = w.sin_cos();
        let (g, al) = (10f64.powf(db / 40.), s / (2. * q.max(0.05)));
        let r = 2. * g.sqrt() * al;
        let (b, a) = match ty {
            0 => ([g * ((g + 1.) - (g - 1.) * c + r), 2. * g * ((g - 1.) - (g + 1.) * c), g * ((g + 1.) - (g - 1.) * c - r)], [(g + 1.) + (g - 1.) * c + r, -2. * ((g - 1.) + (g + 1.) * c), (g + 1.) + (g - 1.) * c - r]),
            1 => ([1. + al * g, -2. * c, 1. - al * g], [1. + al / g, -2. * c, 1. - al / g]),
            2 => ([g * ((g + 1.) + (g - 1.) * c + r), -2. * g * ((g - 1.) + (g + 1.) * c), g * ((g + 1.) + (g - 1.) * c - r)], [(g + 1.) - (g - 1.) * c + r, 2. * ((g - 1.) - (g + 1.) * c), (g + 1.) - (g - 1.) * c - r]),
            3 => ([(1. - c) / 2., 1. - c, (1. - c) / 2.], [1. + al, -2. * c, 1. - al]),
            _ => ([(1. + c) / 2., -(1. + c), (1. + c) / 2.], [1. + al, -2. * c, 1. - al]),
        };
        self.b = b.map(|v| (v / a[0]) as f32);
        self.a = [(a[1] / a[0]) as f32, (a[2] / a[0]) as f32];
    }
    fn run(&mut self, x: f32, c: usize) -> f32 {
        let z = &mut self.z[c];
        let y = self.b[0] * x + z[0];
        z[0] = self.b[1] * x - self.a[0] * y + z[1] + 1e-20;
        z[1] = self.b[2] * x - self.a[1] * y;
        y
    }
}
/// Proses `v` di tempat; `at(i)` = parameter pada sampel ke-i.
pub fn audio<'a>(v: &mut [[f32; 2]], rate: u32, at: impl Fn(usize) -> Params<'a>) {
    const B: usize = 512;
    let r = rate as f64;
    let kind = at(0).group.kind.clone();
    match kind.as_str() {
        "fx.a_eq" => {
            let mut f: Vec<Biquad> = (0..5).map(|_| Biquad { b: [1., 0., 0.], a: [0.; 2], z: [[0.; 2]; 2] }).collect();
            for (k, ch) in v.chunks_mut(B).enumerate() {
                let p = at(k * B);
                f[0].set(4, p.n("lowcut").max(1.), 0., 0.707, r);
                f[1].set(0, p.n("f_low"), p.n("low"), 0.707, r);
                f[2].set(1, p.n("f_mid"), p.n("mid"), p.n("q"), r);
                f[3].set(2, p.n("f_high"), p.n("high"), 0.707, r);
                f[4].set(3, p.n("highcut"), 0., 0.707, r);
                let on = [p.n("lowcut") > 10.5, true, true, true, p.n("highcut") < 19_900.];
                for s in ch { for c in 0..2 { for (q, on) in f.iter_mut().zip(on) { if on { s[c] = q.run(s[c], c) } } } }
            }
        }
        "fx.a_delay" => {
            let mut line = vec![[0f32; 2]; (r * 5.1) as usize];
            let (n, mut w, mut lp) = (line.len(), 0usize, [0f32; 2]);
            for (k, ch) in v.chunks_mut(B).enumerate() {
                let p = at(k * B);
                let (d, fb, mix, dm, pp) = (((p.n("time") / 1000. * r) as usize).clamp(1, n - 1), (p.f("feedback") / 100.).clamp(0., 0.95), p.f("mix") / 100., 1. - p.f("damp") / 100. * 0.9, p.b("pingpong"));
                for s in ch {
                    let e = line[(w + n - d) % n];
                    for c in 0..2 { lp[c] += (e[c] - lp[c]) * dm }
                    let m = (s[0] + s[1]) / 2.;
                    line[w] = if pp { [m + lp[1] * fb, lp[0] * fb.max(0.001).sqrt() * fb.sqrt()] } else { [s[0] + lp[0] * fb, s[1] + lp[1] * fb] };
                    // Ping-pong: gema pertama di kiri, berikutnya di kanan.
                    for c in 0..2 { s[c] = s[c] * (1. - mix * 0.5) + e[c] * mix }
                    w = (w + 1) % n;
                }
            }
        }
        "fx.a_bass" | "fx.a_pass" => {
            let mut f: Vec<Biquad> = (0..2).map(|_| Biquad { b: [1., 0., 0.], a: [0.; 2], z: [[0.; 2]; 2] }).collect();
            for (k, ch) in v.chunks_mut(B).enumerate() {
                let p = at(k * B);
                let (two, mix) = if kind == "fx.a_bass" { f[0].set(0, 200., p.n("bass"), 0.707, r); f[1].set(2, 3500., p.n("treble"), 0.707, r); (true, 1.) } else { let t = if p.i("type") == 0 { 4 } else { 3 }; f[0].set(t, p.n("freq"), 0., 0.707, r); f[1].set(t, p.n("freq"), 0., 0.707, r); (true, p.f("mix") / 100.) };
                for s in ch { for c in 0..2 { let y = f[0].run(s[c], c); let y = if two { f[1].run(y, c) } else { y }; s[c] += (y - s[c]) * mix } }
            }
        }
        "fx.a_flange" | "fx.a_mod" => {
            let n = (r * 0.4) as usize;
            let mut line = vec![[0f32; 2]; n];
            let mut w = 0;
            for (k, ch) in v.chunks_mut(B).enumerate() {
                let p = at(k * B);
                let t0 = p.layer.local(p.t);
                let fl = kind == "fx.a_flange";
                let (vc, rate) = (if fl { (p.n("voices") as usize).clamp(1, 6) } else { 1 }, p.n("rate"));
                let (sep, dep, mix, amp, tri) = (if fl { p.n("sep") } else { 3. }, p.n("depth") / 100., if fl { p.f("mix") / 100. } else { 1. }, if fl { 0. } else { p.f("amp") / 100. }, !fl && p.i("type") == 1);
                for (i, s) in ch.iter_mut().enumerate() {
                    line[w] = *s;
                    let t = t0 + i as f64 / r;
                    let osc = |ph: f64| { let x = (t * rate + ph).rem_euclid(1.); if tri { 1. - 4. * (x - 0.5).abs() } else { (x * std::f64::consts::TAU).sin() } };
                    for c in 0..2 {
                        let mut y = 0.;
                        for j in 0..vc {
                            let d = (sep * (j + 1) as f64 * (1. + dep * osc(j as f64 / vc as f64 + c as f64 * 0.12)) / 1000. * r).clamp(1., n as f64 - 2.);
                            let (q, f) = (d as usize, d.fract() as f32);
                            let (a, b) = (line[(w + n - q) % n][c], line[(w + n - q - 1) % n][c]);
                            y += a + (b - a) * f;
                        }
                        y /= vc as f32;
                        s[c] = (s[c] + (y - s[c]) * mix) * (1. - amp * (0.5 - 0.5 * osc(0.) as f32));
                    }
                    w = (w + 1) % n;
                }
            }
        }
        // Arahnya dibalik saat suara dibaca; di sini hanya tukar kanal.
        "fx.a_back" => if at(0).b("swap") { v.iter_mut().for_each(|s| s.swap(0, 1)) },
        "fx.a_mixer" | "fx.a_dist" | "fx.a_tone" => for (k, ch) in v.chunks_mut(64).enumerate() {
            let p = at(k * 64);
            match kind.as_str() {
                "fx.a_mixer" => {
                    let (l, g, a, b, sg) = (p.f("left") / 100., p.f("right") / 100., p.f("lpan") / 100., p.f("rpan") / 100., if p.b("invert") { -1. } else { 1. });
                    for s in ch { let (x, y) = (s[0] * l, s[1] * g * sg); *s = [x * (1. - a) / 2. + y * (1. - b) / 2., x * (1. + a) / 2. + y * (1. + b) / 2.] }
                }
                "fx.a_dist" => {
                    let (t, d, o, m) = (p.i("type"), 10f32.powf(p.f("drive") / 20.), 10f32.powf(p.f("out") / 20.), p.f("mix") / 100.);
                    for s in ch { for c in s { let x = *c * d; let y = match t { 0 => x.tanh(), 1 => x.clamp(-1., 1.), _ => { let q = (x + 1.).rem_euclid(4.); if q < 2. { q - 1. } else { 3. - q } } }; *c += (y * o - *c) * m } }
                }
                _ => {
                    let t0 = p.layer.local(p.t);
                    let (w, f, g, ov) = (p.i("wave"), [p.n("f1"), p.n("f2"), p.n("f3")], p.f("level") / 100., p.b("over"));
                    let n = f.iter().filter(|f| **f > 0.).count().max(1) as f32;
                    for (i, s) in ch.iter_mut().enumerate() {
                        let t = t0 + i as f64 / r;
                        let y = f.iter().filter(|f| **f > 0. && **f < r / 2.).map(|f| { let x = (t * f).rem_euclid(1.); (match w { 0 => (x * std::f64::consts::TAU).sin(), 1 => if x < 0.5 { 1. } else { -1. }, 2 => 1. - 4. * (x - 0.5).abs(), _ => 2. * x - 1. }) as f32 }).sum::<f32>() / n * g;
                        for c in s { *c = y + if ov { *c } else { 0. } }
                    }
                }
            }
        },
        "fx.a_comp" | "fx.a_gate" | "fx.a_deess" => {
            let mut env = 0f32;
            let mut gain = 1f32;
            let mut f = Biquad { b: [1., 0., 0.], a: [0.; 2], z: [[0.; 2]; 2] };
            for (k, ch) in v.chunks_mut(B).enumerate() {
                let p = at(k * B);
                let co = |ms: f64| (-1. / (ms.max(0.05) / 1000. * r)).exp() as f32;
                let th = 10f32.powf(p.f("thresh") / 20.);
                let de = kind == "fx.a_deess";
                if de { f.set(4, p.n("freq"), 0., 0.9, r) }
                let (at_, re) = if de { (co(1.), co(60.)) } else { (co(p.n("attack")), co(p.n("release"))) };
                for s in ch {
                    let hi = if de { [f.run(s[0], 0), f.run(s[1], 1)] } else { *s };
                    let x = hi[0].abs().max(hi[1].abs());
                    env = if x > env { x } else { x + (env - x) * co(if de { 15. } else { 20. }) };
                    let want = match kind.as_str() {
                        "fx.a_comp" => if env > th { (env / th).powf(1. / p.f("ratio").max(1.) - 1.) } else { 1. },
                        "fx.a_gate" => if env >= th { 1. } else { 10f32.powf(p.f("range") / 20.) },
                        _ => if env > th { 1. - p.f("amount") / 100. * (1. - th / env) } else { 1. },
                    };
                    let down = want < gain;
                    gain = want + (gain - want) * if (kind == "fx.a_gate") != down { at_ } else { re };
                    if de { for c in 0..2 { s[c] += hi[c] * (gain - 1.) } } else { let g = gain * if kind == "fx.a_comp" { 10f32.powf(p.f("gain") / 20.) } else { 1. }; for c in 0..2 { s[c] *= g } }
                }
            }
        }
        "fx.a_reverb" => {
            // Delapan garis tunda dengan umpan balik matriks Hadamard: ekor padat tanpa bunyi logam.
            const L: [f64; 8] = [0.0297, 0.0371, 0.0411, 0.0437, 0.0533, 0.0617, 0.0683, 0.0797];
            const D: [f64; 4] = [0.0051, 0.0077, 0.0113, 0.0137];
            let mut dl: Vec<Vec<f32>> = L.iter().map(|t| vec![0.; (t * r * 2.) as usize + 2]).collect();
            let mut ap: Vec<Vec<f32>> = (0..8).map(|i| vec![0.; (D[i % 4] * r * if i > 3 { 1.09 } else { 1. }) as usize + 1]).collect();
            let mut pre = vec![[0f32; 2]; (0.31 * r) as usize];
            let (mut lp, mut ai, mut pi) = ([0f32; 8], [0usize; 8], 0usize);
            let mut wi = [0usize; 8];
            for (k, ch) in v.chunks_mut(B).enumerate() {
                let p = at(k * B);
                let (z, dec, dm, mix, wd) = (0.4 + 1.4 * p.n("size") / 100., p.n("decay").max(0.05), p.f("damp") / 100. * 0.85, p.f("mix") / 100., p.f("width") / 100.);
                let pd = ((p.n("predelay") / 1000. * r) as usize).min(pre.len() - 1);
                let len: [usize; 8] = std::array::from_fn(|i| ((L[i] * z * r) as usize).clamp(1, dl[i].len() - 1));
                let g: [f32; 8] = std::array::from_fn(|i| 10f64.powf(-3. * len[i] as f64 / r / dec) as f32);
                for s in ch {
                    let n = pre.len();
                    pre[pi] = *s;
                    let mut x = pre[(pi + n - pd) % n];
                    pi = (pi + 1) % n;
                    for i in 0..8 {
                        let c = i / 4;
                        let a = &mut ap[i];
                        let d = a[ai[i]];
                        let y = x[c] * -0.62 + d;
                        a[ai[i]] = x[c] + y * 0.62;
                        x[c] = y;
                        ai[i] = (ai[i] + 1) % a.len();
                    }
                    let mut q: [f32; 8] = std::array::from_fn(|i| { let n = dl[i].len(); let e = dl[i][(wi[i] + n - len[i]) % n]; lp[i] = e * (1. - dm) + lp[i] * dm; lp[i] * g[i] });
                    let out = [q[0] - q[2] + q[4] - q[6], q[1] - q[3] + q[5] - q[7]];
                    for h in [1, 2, 4] { for i in 0..8 { if i & h == 0 { let (a, b) = (q[i], q[i + h]); q[i] = a + b; q[i + h] = a - b } } }
                    for i in 0..8 { let n = dl[i].len(); dl[i][wi[i]] = q[i] * 0.353_553_4 + x[i % 2] * 0.5 + 1e-20; wi[i] = (wi[i] + 1) % n }
                    let m = (out[0] + out[1]) / 2.;
                    for c in 0..2 { s[c] = s[c] * (1. - mix) + (m + (out[c] - m) * wd) * mix }
                }
            }
        }
        _ => {}
    }
}
/// Grup efek audio yang menyala, sesuai urutan.
pub fn audio_chain(l: &bm_core::Layer) -> Vec<&Group> {
    if !l.fx_on { return vec![] }
    l.effects().filter(|g| g.enabled && is_audio(&g.kind)).collect()
}
