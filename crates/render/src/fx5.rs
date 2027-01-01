//! Alat look (selektif, lensa, film, warna) dan pembangkit suasana.
use crate::buf::*;
use crate::fx::{draw_sprites, hsl, pad_for, rot2, Ctx, Sprite};
use crate::fx3::{add, canvas, fbm, light, lines, tick};
use crate::Buf;
use bm_core::eval::Params;
use bm_core::noise::{hash, noise1, noise3, rnd};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};

pub fn time_dependent(k: &str) -> bool {
    matches!(k, "fx.caustics" | "fx.starfield" | "fx.aurora" | "fx.sparkles" | "fx.sky" | "fx.bokehlights" | "fx.flashbulbs" | "fx.spotbeam" | "fx.fire" | "fx.plasma") || crate::fx6::time_dependent(k)
}
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let lt = cx.layer.local(cx.t);
    match p.group.kind.as_str() {
        "fx.gradexp" => gradexp(b, p),
        "fx.spotexp" => spotexp(b, p),
        "fx.shadhigh" => shadhigh(b, p),
        "fx.diffusion" => diffusion(b, p),
        "fx.edgesoft" => edgesoft(b, p, cx),
        "fx.tiltshift" => tiltshift(b, p),
        "fx.haze" => haze(b, p, cx),
        "fx.anastreak" => streak(b, p, true),
        "fx.shutter" => streak(b, p, false),
        "fx.twotone" => twotone(b, p),
        "fx.wheels" => wheels(b, p),
        "fx.duotone" => duotone(b, p),
        "fx.scurve" => scurve(b, p),
        "fx.photofilter" => photofilter(b, p),
        "fx.halation" => halation(b, p),
        "fx.bleach" => bleach(b, p),
        "fx.strip" => strip(b, p),
        "fx.net" => net(b, p),
        "fx.selective" => selective(b, p),
        "fx.caustics" => caustics(b, p, cx, lt),
        "fx.starfield" => starfield(b, p, cx, lt),
        "fx.aurora" => aurora(b, p, cx, lt),
        "fx.sparkles" => sparkles(b, p, cx, lt),
        "fx.grunge" => grunge(b, p),
        "fx.sky" => sky(b, p, cx, lt),
        "fx.bokehlights" => bokehlights(b, p, cx, lt),
        "fx.flashbulbs" => flashbulbs(b, p, cx, lt),
        "fx.spotbeam" => spotbeam(b, p, cx, lt),
        "fx.fire" => fire(b, p, cx, lt),
        "fx.plasma" => plasma(b, p, cx, lt),
        _ => crate::fx6::apply(b, p, cx),
    }
}
/// Terang linear per kanal: eksposur dihitung seperti cahaya sungguhan.
fn stops(c: [f32; 3], k: f32) -> [f32; 3] {
    c.map(|v| (v.max(0.).powf(2.2) * k).powf(1. / 2.2))
}
fn lum(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}
fn sat(c: [f32; 3], k: f32) -> [f32; 3] {
    let l = lum(c);
    c.map(|v| (l + (v - l) * k).max(0.))
}
fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| lerp(a[i], b[i], t))
}
pub(crate) fn rgb(c: Px) -> [f32; 3] {
    [c[0], c[1], c[2]]
}
/// Seperti `map_rgb`, tetapi tahu letak pikselnya (pusat piksel di +0,5).
pub(crate) fn paint(b: &mut Buf, f: impl Fn(f32, f32, [f32; 3]) -> [f32; 3] + Sync) {
    b.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let u = unmul(q);
        let c = f(x as f32 + 0.5, y as f32 + 0.5, rgb(u));
        [c[0].max(0.) * q[3], c[1].max(0.) * q[3], c[2].max(0.) * q[3], q[3]]
    });
}
/// Bagian gambar di atas (atau di bawah) ambang terang.
pub(crate) fn hot(b: &Buf, lo: f32, hi: f32) -> Buf {
    let mut o = b.clone();
    o.map(|_, _, q| mul(q, smooth(lo, hi, luma(q))));
    o
}

// ---------- Selektif ----------
fn gradexp(mut b: Buf, p: &Params) -> Buf {
    let (a, z) = (b.to_px(p.v2("p1")), b.to_px(p.v2("p2")));
    let (dx, dy) = (z[0] - a[0], z[1] - a[1]);
    let l2 = (dx * dx + dy * dy).max(1e-3);
    let (ex, tc, ti, st, refl) = (p.f("exposure"), rgb(p.c("color")), p.f("tint") / 100., p.f("sat") / 100., p.i("shape") == 1);
    paint(&mut b, |x, y, c| {
        let t = ((x - a[0]) * dx + (y - a[1]) * dy) / l2;
        let k = 1. - smooth(0., 1., if refl { t.abs() } else { t });
        if k <= 0. { return c }
        let c = stops(c, 2f32.powf(ex * k));
        let l = lum(c);
        // Filter warna menyerap cahaya, jadi dikalikan lalu terangnya dipulihkan sebagian.
        let m: [f32; 3] = std::array::from_fn(|i| c[i] * tc[i]);
        let g = lerp(1., l / lum(m).max(1e-3), 0.7).min(3.);
        sat(mix3(c, m.map(|v| v * g), ti * k), lerp(1., st, k))
    });
    b
}
fn spotexp(mut b: Buf, p: &Params) -> Buf {
    let (c, z, a, f) = (b.to_px(p.v2("center")), p.v2("size").map(|v| (v as f32 * b.scale / 2.).max(0.5)), p.f("angle").to_radians(), p.f("feather") / 100.);
    let (i, o, so, w) = (p.f("exposure"), p.f("outside"), p.f("sat") / 100., p.f("temp") / 100.);
    paint(&mut b, |x, y, q| {
        let (u, v) = rot2(x - c[0], y - c[1], -a);
        let k = 1. - smooth(1. - f, 1. + f * 0.6 + 1e-3, (u / z[0]).hypot(v / z[1]));
        let q = stops(q, 2f32.powf(lerp(o, i, k)));
        let q = [q[0] * (1. + w * 0.25 * k), q[1], q[2] * (1. - w * 0.25 * k)];
        sat(q, lerp(so, 1., k))
    });
    b
}
fn shadhigh(mut b: Buf, p: &Params) -> Buf {
    let k = |s: &str| p.f(s) / 100.;
    let (sh, hi, w, co, mid) = (k("shadows"), k("highlights"), 0.15 + 0.7 * k("width"), k("color"), k("mid"));
    let r = p.f("radius") * b.scale;
    // Peta terang yang dikaburkan menjaga kontras kecil tetap utuh.
    let mut m = b.clone();
    m.map(|_, _, q| { let l = if q[3] > 0. { luma(q) / q[3] } else { 0. }; [l * q[3], 0., 0., q[3]] });
    let m = gauss(&m, r, r, true);
    let bw = b.w;
    paint(&mut b, |x, y, c| {
        let q = m.px[y as usize * bw + x as usize];
        let l = if q[3] > 1e-4 { (q[0] / q[3]).clamp(0., 1.) } else { lum(c) };
        let (ds, dh) = ((1. - smooth(0., w, l)) * sh, smooth(1. - w, 1., l) * hi);
        let g = 2f32.powf(ds * 2.2 - dh * 1.8);
        let o = stops(c, g);
        let o = sat(o, 1. + co * (ds.abs() + dh.abs()));
        o.map(|v| (v - 0.5) * (1. + mid * (1. - (2. * l - 1.).abs())) + 0.5)
    });
    b
}

// ---------- Kamera ----------
fn diffusion(b: Buf, p: &Params) -> Buf {
    let (r, g, s, th, c) = (p.f("size") * b.scale, p.f("glow") / 100., p.f("soft") / 100., p.f("threshold") / 100., p.c("color"));
    let src = match p.i("from") { 0 => b.clone(), 1 => hot(&b, th - 0.2, th + 0.3), _ => { let mut o = b.clone(); o.map(|_, _, q| mul(q, 1. - smooth(th - 0.3, th + 0.2, luma(q)))); o } };
    // Dua jari-jari: inti yang rapat dan kabut yang lebar, seperti filter kaca.
    let (n, f) = rayon::join(|| gauss(&src, r * 0.35, r * 0.35, true), || gauss(&src, r, r, true));
    let soft = gauss(&b, r * 0.12 + 0.3, r * 0.12 + 0.3, true);
    let w = b.w;
    let mut o = b;
    o.map(|x, y, q| {
        let i = y * w + x;
        let q = mix(q, soft.px[i], s);
        let (a, z) = (n.px[i], f.px[i]);
        if p_dark(p) { let k = g * 0.8; return mix(q, mix(a, z, 0.6), k.min(1.) * (1. - luma(q)).clamp(0., 1.)) }
        let v = light(q, std::array::from_fn(|k| (a[k] * 0.35 + z[k] * 0.65) * g * c[k]));
        [v[0], v[1], v[2], q[3].max(v[3] * q[3].min(1.))]
    });
    o
}
fn p_dark(p: &Params) -> bool {
    p.i("from") == 2
}
fn edgesoft(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (st, r, ch, c) = (p.f("start") / 100., p.f("blur") * b.scale, p.f("chroma") / 100., b.to_px(p.v2("center")));
    let h = cx.size.map(|v| v as f32 * b.scale / 2.);
    let d = h[0].hypot(h[1]).max(1.);
    let (a, z) = rayon::join(|| gauss(&b, r * 0.4, r * 0.4, true), || gauss(&b, r, r, true));
    b.gen(|x, y| {
        let (dx, dy) = ((x - c[0]) / d, (y - c[1]) / d);
        let e = dx.hypot(dy);
        let k = smooth(st, (st + 0.7).max(st + 0.05), e);
        if k <= 0. { return b.sample(x, y) }
        let get = |s: f32| { let (u, v) = (x + dx * s, y + dy * s); let (n, m, f) = (b.sample_clamp(u, v), a.sample_clamp(u, v), z.sample_clamp(u, v)); if k < 0.5 { mix(n, m, k * 2.) } else { mix(m, f, k * 2. - 1.) } };
        let s = ch * k * 14. * b.scale;
        let g = get(0.);
        if s < 0.05 { g } else { [get(s)[0], g[1], get(-s)[2], g[3]] }
    })
}
fn tiltshift(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (c, a, w, f, r, st) = (b.to_px(p.v2("center")), p.f("angle").to_radians(), p.f("width") * s / 2., (p.f("feather") * s).max(1.), p.f("blur") * s, p.f("sat") / 100.);
    let l: Vec<Buf> = [0.25f32, 0.55, 1.].into_par_iter().map(|k| gauss(&b, r * k, r * k, true)).collect();
    let mut o = b;
    let bw = o.w;
    o.map(|x, y, q| {
        let (_, v) = rot2(x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1], -a);
        let k = smooth(0., 1., (v.abs() - w) / f) * 3.;
        let i = y * bw + x;
        if k <= 0. { q } else if k < 1. { mix(q, l[0].px[i], k) } else if k < 2. { mix(l[0].px[i], l[1].px[i], k - 1.) } else { mix(l[1].px[i], l[2].px[i], k - 2.) }
    });
    if st != 1. { o.map_rgb(|c| sat(c, st)) }
    o
}
fn haze(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (c, a, sp, li, co) = (b.to_px(p.v2("source")), p.f("amount") / 100., p.f("spread") / 100., p.f("lift") / 100., p.c("color"));
    let d = (cx.size[0].hypot(cx.size[1]) as f32 * b.scale * sp).max(1.);
    b.map(|x, y, q| {
        let e = ((x as f32 + 0.5 - c[0]).hypot(y as f32 + 0.5 - c[1])) / d;
        let k = (-e * e * 2.2).exp() * a;
        let l = light([q[0], q[1], q[2], 1.], std::array::from_fn(|i| (co[i] * k).min(1.) * q[3]));
        let v = li * a * 0.35 * q[3];
        [lerp(l[0], co[0] * q[3], v), lerp(l[1], co[1] * q[3], v), lerp(l[2], co[2] * q[3], v), q[3]]
    });
    b
}
/// Goresan searah dari bagian terang: lensa anamorfik (miring bebas) atau rana yang terlambat (tegak).
fn streak(b: Buf, p: &Params, ana: bool) -> Buf {
    let (th, len, k, c) = (p.f("threshold") / 100., p.f("length") * b.scale, p.f("intensity"), p.c("color"));
    if k <= 0. || len < 1. { return b }
    let (a, thick, only, dir) = if ana { (p.f("angle").to_radians(), (p.f("thick") * b.scale / 2.).max(0.3), p.b("only"), 0) } else { (PI / 2., 0.4 * b.scale, false, p.i("dir")) };
    let b = b.pad(pad_for(len * 0.5));
    let src = { let h = hot(&b, th - 0.1, (th + 0.08).min(1.)); if thick > 0.6 { gauss(&h, thick, thick, true) } else { h } };
    // Empat lintasan bertumpuk meniru peluruhan eksponensial yang panjang.
    let (sn, cs) = a.sin_cos();
    let mut q = src;
    let pass = (len.max(4.).log(4.).ceil() as i32).clamp(2, 7);
    let decay = (-4.5f32 / len).exp();
    let run = |src: &Buf, sg: f32| {
        // Guratan tegak: peluruhan eksponensial dihitung sekali jalan per kolom.
        if !ana {
            let mut q = src.clone();
            let (w, h) = (q.w, q.h);
            let band = (w / 64).max(1);
            let cols: Vec<Vec<Px>> = (0..w.div_ceil(band)).into_par_iter().map(|i| {
                let (a, z) = (i * band, ((i + 1) * band).min(w));
                let n = z - a;
                let mut o = vec![[0f32; 4]; n * h];
                for k in 0..h {
                    let y = if sg > 0. { k } else { h - 1 - k };
                    for x in 0..n {
                        let p = if k == 0 { [0.; 4] } else { o[(if sg > 0. { y - 1 } else { y + 1 }) * n + x] };
                        let s = src.px[y * w + a + x];
                        o[y * n + x] = std::array::from_fn(|c| s[c] + p[c] * decay);
                    }
                }
                o
            }).collect();
            q.px.par_chunks_mut(w).enumerate().for_each(|(y, r)| for (i, c) in cols.iter().enumerate() { let n = c.len() / h; r[i * band..i * band + n].copy_from_slice(&c[y * n..(y + 1) * n]) });
            return q;
        }
        let mut q = src.clone(); for m in 0..pass { let st = 4f32.powi(m); q = q.gen_near(st * 3., |x, y| { let mut s = [0f32; 4]; for j in 0..4 { let d = j as f32 * st; let w = decay.powf(d); if w > 1e-3 { s = add(s, mul(q.sample(x - cs * d * sg, y - sn * d * sg), w)) } } s }) } q };
    let (f, r) = rayon::join(|| (dir != 1).then(|| run(&q, 1.)), || (dir != 2).then(|| run(&q, -1.)));
    let norm = k * (1. - decay) * if f.is_some() && r.is_some() { 1. } else { 2. } * 1.6;
    q.map(|x, y, _| { let i = y * b.w + x; let g = |o: &Option<Buf>| o.as_ref().map_or([0.; 4], |o| o.px[i]); mul(add(g(&f), g(&r)), norm) });
    let mut o = if only { b.like() } else { b };
    let w = o.w;
    o.map(|x, y, d| { let v = q.px[y * w + x]; let l = luma([v[0], v[1], v[2], 1.]); light(d, std::array::from_fn(|i| 1. - (-lerp(l, v[i], 0.25) * c[i] * 1.6).exp())) });
    o
}
fn halation(b: Buf, p: &Params) -> Buf {
    let (th, r, k, ci, co, an, only) = (p.f("threshold") / 100., p.f("size") * b.scale, p.f("amount") / 100., p.c("inner"), p.c("outer"), p.f("aniso") / 100., p.b("only"));
    let h = hot(&b, th - 0.15, (th + 0.2).min(1.));
    let (n, f) = rayon::join(|| gauss(&h, r * 0.3 * (1. + an * 2.), r * 0.3, true), || gauss(&h, r * (1. + an * 3.), r, true));
    let w = b.w;
    let mut o = b;
    o.map(|x, y, q| {
        let i = y * w + x;
        // Cahaya yang memantul dari balik film hanya tampak di luar bagian yang sudah putih.
        let room = (1. - luma(q) * 0.85).clamp(0., 1.);
        let (a, z) = (luma(n.px[i]) * k * 0.9, luma(f.px[i]) * k);
        let l: [f32; 3] = std::array::from_fn(|c| (a * ci[c] + z * co[c]) * room);
        if only { [l[0].min(1.), l[1].min(1.), l[2].min(1.), q[3]] } else { let v = light(q, l); [v[0], v[1], v[2], q[3]] }
    });
    o
}
fn net(b: Buf, p: &Params) -> Buf {
    let (a, r, on, c) = (p.f("amount") / 100., p.f("size") * b.scale, p.i("on"), p.c("color"));
    let g = gauss(&b, r, r, true);
    let w = b.w;
    let mut o = b;
    o.map(|x, y, q| {
        let l = luma(q);
        let k = a * match on { 1 => smooth(0.35, 0.9, l), 2 => 1. - smooth(0.1, 0.6, l), _ => 1. };
        let s = g.px[y * w + x];
        mix(q, [s[0] * c[0], s[1] * c[1], s[2] * c[2], s[3]], k * 0.75)
    });
    o
}

// ---------- Film dan warna ----------
fn hue_dist(h: f32, c: f32) -> f32 {
    ((h - c + 0.5).rem_euclid(1.) - 0.5).abs()
}
pub(crate) fn hsv(c: [f32; 3]) -> [f32; 3] {
    let (a, z) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let d = z - a;
    if d < 1e-6 { return [0., 0., z] }
    let h = if z == c[0] { ((c[1] - c[2]) / d).rem_euclid(6.) } else if z == c[1] { (c[2] - c[0]) / d + 2. } else { (c[0] - c[1]) / d + 4. };
    [h / 6., d / z.max(1e-6), z]
}
pub(crate) fn wheel_rgb(h: f32) -> [f32; 3] {
    [0., 2. / 3., 1. / 3.].map(|o| ((((h + o) * 6.).rem_euclid(6.) - 3.).abs() - 1.).clamp(0., 1.))
}
fn twotone(mut b: Buf, p: &Params) -> Buf {
    let k = |s: &str| p.f(s) / 100.;
    let (am, ti, pu, bl, fa, sq, sk, wa, ma, tc) = (k("amount"), k("tint"), k("punch"), k("bleach"), k("fade"), k("squeeze"), k("skin"), k("warm"), k("magenta"), rgb(p.c("color")));
    let tl = lum(tc);
    const SKIN: f32 = 0.066;
    let thue = hsv(tc)[0];
    b.map_rgb(|c0| {
        let h = hsv(c0);
        let l = lum(c0).clamp(0., 1.);
        // Kulit dilindungi: ronanya ditarik ke satu arah, tidak ikut warna bayangan.
        let skin = (1. - smooth(0.04, 0.14, hue_dist(h[0], SKIN))) * smooth(0.08, 0.25, h[1]) * smooth(0.1, 0.35, h[2]);
        let mut c = hsl(c0, |q| {
            let hh = q[0] as f32;
            if skin > 0. { let d = (SKIN - hh + 0.5).rem_euclid(1.) - 0.5; q[0] = (hh + d * sk * skin * 0.7).rem_euclid(1.) as f64 }
            let cool = 1. - smooth(0.1, 0.24, hue_dist(hh, 0.56));
            let d = (thue - hh + 0.5).rem_euclid(1.) - 0.5;
            q[0] = (q[0] + (d * sq * cool * 0.8) as f64).rem_euclid(1.);
        });
        let sh = (1. - smooth(0.05, 0.95, l)) * (1. - skin * 0.85);
        for i in 0..3 { c[i] += (tc[i] - tl) * ti * sh * 1.1 }
        // Punch: kontras berbentuk S di sekitar abu-abu tengah.
        c = c.map(|v| { let v = v.clamp(0., 1.); lerp(v, v * v * (3. - 2. * v), pu) });
        c = sat(c, (1. - bl * 0.6) * (1. + pu * 0.15));
        c = c.map(|v| lerp(v, (v * 1.1).min(1.).powf(1.1), bl * 0.4));
        c = [c[0] * (1. + wa * 0.18 + ma * 0.08), c[1] * (1. - ma * 0.14), c[2] * (1. - wa * 0.18 + ma * 0.08)];
        c = c.map(|v| v * (1. - fa * 0.25) + fa * 0.12);
        mix3(c0, c, am)
    });
    b
}
fn wheels(mut b: Buf, p: &Params) -> Buf {
    let w = |s: &str| { let c = p.c(s); let m = (c[0] + c[1] + c[2]) / 3.; std::array::from_fn::<f32, 3, _>(|i| (c[i] - m) * 1.1) };
    let k = |s: &str| p.f(s) / 100.;
    let (a, m, h, t) = (w("shadow"), w("mid"), w("high"), w("master"));
    let (la, lm, lh, st, r1, r2) = (k("l_shadow"), k("l_mid"), k("l_high"), k("sat"), k("range"), k("range2"));
    b.map_rgb(|c| {
        let l = lum(c).clamp(0., 1.);
        let (ks, kh) = (1. - smooth(0., (r1 * 2.).min(1.), l), smooth((r2 * 2. - 1.).max(0.), 1., l));
        let km = (1. - ks - kh).max(0.);
        let g = la * 0.35 * ks + lm * 0.5 * km + lh * 0.5 * kh;
        let c: [f32; 3] = std::array::from_fn(|i| { let v = c[i] * (1. + t[i] * 0.8) + a[i] * 0.45 * ks + m[i] * 0.5 * km + h[i] * 0.5 * kh; v * 2f32.powf(g * 2.) + g.min(0.) * 0.02 });
        sat(c, st)
    });
    b
}
fn duotone(mut b: Buf, p: &Params) -> Buf {
    let (d, l, bal, co, a) = (rgb(p.c("dark")), rgb(p.c("light")), p.f("balance") / 100., p.f("contrast") / 100., p.f("amount") / 100.);
    let g = (0.5f32).ln() / (1. - bal).clamp(0.02, 0.98).ln();
    b.map_rgb(|c| { let v = lum(c).clamp(0., 1.).powf(g); let v = lerp(v, v * v * (3. - 2. * v), co); mix3(c, mix3(d, l, v), a) });
    b
}
pub(crate) fn scurve_lut(p: &Params) -> Vec<f32> {
    let k = |s: &str| p.f(s) / 100.;
    let (co, m, bl, wh, sh, to) = (k("contrast"), k("mid"), k("black"), k("white"), k("shoulder"), k("toe"));
    let g = 2f32.powf(co * 1.6);
    let f = move |v: f32| {
        let v = ((v - bl) / (wh - bl).max(0.02)).max(0.);
        let mut o = (v - m) * g + m;
        // Bahu dan kaki membulat, bukan terpotong.
        let (a, z) = (to * m * 0.8, 1. - sh * (1. - m) * 0.8);
        if o < a && a > 1e-4 { o = a * ((o - a) / a).exp() }
        if o > z && z < 0.9999 { o = z + (1. - z) * (1. - (-(o - z) / (1. - z)).exp()) }
        o.clamp(0., 1.2)
    };
    (0..=1024).map(|i| f(i as f32 / 512.)).collect()
}
fn scurve(mut b: Buf, p: &Params) -> Buf {
    let t = scurve_lut(p);
    b.map_rgb(|c| c.map(|v| { let q = (v.clamp(0., 2.) * 512.).min(1023.); let i = q as usize; lerp(t[i], t[i + 1], q - i as f32) }));
    b
}
pub(crate) fn filter_color(p: &Params) -> [f32; 3] {
    match p.i("filter") { 0 => [0.925, 0.541, 0.], 1 => [0.922, 0.694, 0.075], 2 => [0., 0.427, 1.], 3 => [0., 0.71, 1.], 4 => [0.675, 0.478, 0.2], 5 => [0., 0.761, 0.694], 6 => [0.557, 0.208, 0.878], _ => rgb(p.c("color")) }
}
fn photofilter(mut b: Buf, p: &Params) -> Buf {
    let c = filter_color(p);
    let (d, keep) = (p.f("density") / 100., p.b("keep"));
    b.map_rgb(|q| {
        let m = mix3(q, std::array::from_fn(|i| q[i] * c[i]), d);
        if !keep { return m }
        let g = lum(q) - lum(m);
        m.map(|v| (v + g).max(0.))
    });
    b
}
fn bleach(mut b: Buf, p: &Params) -> Buf {
    let (a, s, br) = (p.f("amount") / 100., p.f("sat") / 100., p.f("bright") / 100.);
    b.map_rgb(|c| {
        let l = lum(c).clamp(0., 1.);
        // Lapisan perak hitam-putih ditumpuk di atas warna: overlay oleh terangnya sendiri.
        let o = c.map(|v| { let v = v.clamp(0., 1.); if l < 0.5 { 2. * v * l } else { 1. - 2. * (1. - v) * (1. - l) } });
        mix3(c, sat(o, s), a).map(|v| v * 2f32.powf(br))
    });
    b
}
fn strip(mut b: Buf, p: &Params) -> Buf {
    let (t, a) = (p.i("type"), p.f("amount") / 100.);
    b.map_rgb(|c| {
        let l = lum(c);
        let s = |v: f32| { let v = v.clamp(0., 1.); v * v * (3. - 2. * v) };
        let o = match t {
            // Dua lapis warna: merah-jingga dan biru-hijau; hijau dan biru melebur.
            0 => { let gb = (c[1] * 0.6 + c[2] * 0.4).clamp(0., 1.); [s(lerp(c[0], l, 0.05)) * 0.95 + 0.03, gb * 0.92 + c[0] * 0.06, lerp(gb, l, 0.12) * 0.9 + 0.04] }
            1 => { let q = [c[0] - (c[1] + c[2]) * 0.13, c[1] - (c[0] + c[2]) * 0.13, c[2] - (c[0] + c[1]) * 0.13].map(|v| v * 1.35); q.map(|v| lerp(v, s(v), 0.45)) }
            2 => [s(c[0]) * 1.05, lerp(c[1], s(c[1]), 0.6) + 0.02, 0.18 + c[2] * 0.62],
            3 => { let v = (c[2] * 0.75 + c[1] * 0.25).clamp(0., 1.); let v = s(v) * 0.92 + 0.02; [v * 1.02, v * 0.97, v * 0.9] }
            4 => { let q = sat(c, 0.62); [q[0] * 0.82 + 0.16, q[1] * 0.76 + 0.12, q[2] * 0.66 + 0.14] }
            _ => { let q = sat(c, 0.88); [s(q[0]) * 0.86 + 0.1, lerp(q[1], s(q[1]), 0.5) * 0.88 + 0.08, q[2] * 0.74 + 0.13] }
        };
        mix3(c, o, a)
    });
    b
}
fn selective(mut b: Buf, p: &Params) -> Buf {
    let v: Vec<[f32; 3]> = (0..6).map(|i| [p.f(&format!("h{i}")) / 360., p.f(&format!("s{i}")) / 100., p.f(&format!("l{i}")) / 100.]).collect();
    let ink: Vec<[f32; 4]> = (0..9).map(|i| ["c", "m", "y", "k"].map(|c| p.f(&format!("{c}{i}x")) / 100.)).collect();
    if ink.iter().flatten().any(|v| v.abs() > 1e-4) {
        let abs = p.i("method") == 1;
        b.map_rgb(|c| {
            let c = c.map(|v| v.clamp(0., 1.));
            let (lo, hi) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
            let mid = c[0] + c[1] + c[2] - lo - hi;
            let mut w = [0f32; 9];
            // Primer menurut kanal terbesar, sekunder menurut kanal terkecil.
            w[if hi == c[0] { 0 } else if hi == c[1] { 2 } else { 4 }] = hi - mid;
            w[if lo == c[2] { 1 } else if lo == c[0] { 3 } else { 5 }] = mid - lo;
            w[6] = ((lo - 0.5) * 2.).max(0.);
            w[7] = 1. - ((hi - 0.5).abs() + (lo - 0.5).abs());
            w[8] = ((0.5 - hi) * 2.).max(0.);
            std::array::from_fn(|i| {
                let ink_now = 1. - c[i];
                let d: f32 = ink.iter().zip(w).map(|(q, w)| { let k = q[3]; let a = (-1. - q[i]) * k - q[i]; (a * if abs { 1. } else { ink_now }).clamp(-c[i], ink_now) * w.max(0.) }).sum();
                (c[i] + d).clamp(0., 1.)
            })
        });
    }
    if v.iter().flatten().all(|v| v.abs() < 1e-4) { return b }
    let w = lerp(0.085, 0.165, p.f("soft") / 100.);
    b.map_rgb(|c| {
        let h = hsv(c);
        let on = smooth(0.02, 0.14, h[1]);
        let (mut d, mut n) = ([0f32; 3], 0f32);
        for (i, q) in v.iter().enumerate() { let k = 1. - smooth(0., w, hue_dist(h[0], i as f32 / 6.)); n += k; for j in 0..3 { d[j] += q[j] * k } }
        if n <= 0. { return c }
        let d = d.map(|v| v / n.max(1.) * on);
        let o = hsl(c, |q| { q[0] = (q[0] + d[0] as f64).rem_euclid(1.); q[1] = (q[1] * (1. + d[1] as f64)).clamp(0., 1.) });
        o.map(|x| x * 2f32.powf(d[2] * 1.5))
    });
    b
}

// ---------- Pembangkit ----------
fn ground(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let b = canvas(b, cx);
    if p.b("over") { b } else { let mut o = b.like(); o.px.fill([0., 0., 0., 1.]); o }
}
/// Sudut kiri atas buffer dalam piksel layer dan satu piksel buffer dalam piksel layer.
fn org(b: &Buf) -> (f32, f32, f32) {
    (b.ox as f32, b.oy as f32, 1. / b.scale)
}
fn worley(x: f32, y: f32, z: f32, sd: u64) -> [f32; 2] {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let mut d = [9f32; 2];
    for a in -1..=1 { for e in -1..=1 {
        let (u, v) = (i + a, j + e);
        let id = hash(sd ^ (u as i64 as u64).wrapping_mul(0x9E37) ^ (v as i64 as u64).wrapping_mul(0x5851_F42D));
        let (r1, r2) = (rnd(id, 1) as f32 * TAU, rnd(id, 2) as f32 * TAU);
        let q = (u as f32 + 0.5 + 0.42 * (z + r1).sin() - x).hypot(v as f32 + 0.5 + 0.42 * (z * 1.13 + r2).cos() - y);
        if q < d[0] { d = [q, d[0]] } else if q < d[1] { d[1] = q }
    } }
    d
}
/// Medan halus dihitung pada setengah ukuran untuk gambar besar; `f` menerima letak dalam piksel penuh.
fn coarse(o: &Buf, f: impl Fn(f32, f32) -> Px + Sync) -> (Buf, f32) {
    let k = if o.w > 700 { 2 } else { 1 };
    let mut g = o.gen_size(o.w.div_ceil(k), o.h.div_ceil(k));
    let s = k as f32;
    g.map(|x, y, _| f((x as f32 + 0.5) * s, (y as f32 + 0.5) * s));
    (g, 1. / s)
}
fn caustics(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    if let Some(w) = crate::fx::other(cx, p, "water", b.scale) { return crate::fx16::water(b, p, cx, &w) }
    let over_ = p.b("over");
    let mut o = canvas(b, cx);
    let (x0, y0, u) = org(&o);
    let (z, br, sh, t, ch, c, d, sd) = (p.f("size").max(1.), p.f("bright") / 100., p.f("sharp"), lt as f32 * p.f("speed") * 1.6, p.f("chroma") / 100., p.c("color"), p.c("deep"), p.n("seed") as u64);
    let g = |x: f32, y: f32| {
        // Dua lapis sel yang bergerak; garis terang muncul di batas antarsel.
        let w = noise3(x * 0.6, y * 0.6, t * 0.3, 5) * 0.35;
        let f = |q: [f32; 2]| (1. - (q[1] - q[0]).min(1.)).max(0.).powf(sh * 2.);
        f(worley(x + w, y - w, t, sd)) * 0.65 + f(worley(x * 1.7 + 5., y * 1.7 + w, t * 1.3, sd ^ 77)) * 0.45
    };
    let (net, s) = coarse(&o, |x, y| [g((x + x0) * u / z, (y + y0) * u / z), 0., 0., 1.]);
    let e = ch * 0.03 * z / u;
    o.map(|x, y, q| {
        let g = |d: f32| net.sample_clamp((x as f32 + 0.5 + d) * s, (y as f32 + 0.5) * s)[0];
        let v = if e > 0. { [g(e), g(0.), g(-e)] } else { [g(0.); 3] };
        let l: [f32; 3] = std::array::from_fn(|i| v[i] * br * c[i]);
        if over_ { let r = light(q, l.map(|v| v * q[3])); [r[0], r[1], r[2], q[3]] } else { let r = light([d[0], d[1], d[2], 1.], l); [r[0], r[1], r[2], 1.] }
    });
    o
}
fn starfield(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let mut o = ground(b, p, cx);
    let s = o.scale;
    let (n, mode, sp, z, st, tw, c, sd) = (p.i("count").min(20_000) as u64, p.i("mode"), p.f("speed"), p.f("size") * s, p.f("streak") / 100., p.f("twinkle") / 100., o.to_px(p.v2("center")), p.n("seed") as u64);
    let (c1, c2) = (p.c("c1"), p.c("c2"));
    let (w, h) = (cx.size[0] as f32 * s, cx.size[1] as f32 * s);
    let mut dots = vec![];
    let mut ln = vec![];
    for i in 0..n {
        let r = |k: u64| rnd(sd ^ 0x57A2, i * 8 + k) as f32;
        let f = r(3);
        let col: Px = std::array::from_fn(|k| if k == 3 { 1. } else { lerp(c1[k], c2[k], f) });
        let tk = 1. - tw * (0.5 + 0.5 * noise1(lt * 3. + r(4) as f64 * 99., i) as f32);
        // Sedikit bintang besar, banyak yang kecil.
        let big = 0.35 + r(5).powi(5) * 2.4;
        if mode == 0 {
            let q = |t: f32| { let d = (r(2) - t * sp * 0.25).rem_euclid(1.) * 0.98 + 0.02; ([c[0] + (r(0) - 0.5) * w * 0.8 / d, c[1] + (r(1) - 0.5) * h * 0.8 / d], d) };
            let (a, d) = q(lt as f32);
            if a[0] < -50. || a[1] < -50. || a[0] > o.w as f32 + 50. || a[1] > o.h as f32 + 50. { continue }
            let (rad, al) = ((z * big * 0.6 / d.sqrt()).max(0.8) * 0.5, smooth(1., 0.6, d) * tk * (z * big * 2.).min(1.));
            if st > 0. {
                let back = (d + st * 0.12 * sp.signum()).clamp(0.02, 1.);
                let e = [c[0] + (r(0) - 0.5) * w * 0.8 / back, c[1] + (r(1) - 0.5) * h * 0.8 / back];
                ln.push((a, e, rad, mul(col, al * 0.8)));
            }
            dots.push(Sprite { x: a[0], y: a[1], r: rad * 2., c: col, a: al, rot: 0., shape: 0, add: true });
        } else {
            let dx = if mode == 1 { lt as f32 * sp * 60. * s * (0.3 + r(2)) } else { 0. };
            let (x, y) = ((r(0) * w + dx).rem_euclid(w.max(1.)) - o.ox as f32, r(1) * h - o.oy as f32);
            dots.push(Sprite { x, y, r: (z * big).max(0.7), c: col, a: tk * (0.3 + 0.7 * r(6)), rot: 0., shape: 0, add: true });
        }
    }
    lines(&mut o, &ln, true);
    draw_sprites(&mut o, &dots);
    o
}
fn aurora(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let mut o = ground(b, p, cx);
    let (x0, y0, u) = org(&o);
    let (n, h, pos, br, de, t, c1, c2, sd) = (p.i("bands").clamp(1, 12), p.f("height") / 100., p.f("pos") / 100., p.f("bright") / 100., p.f("detail") / 100., lt as f32 * p.f("speed"), p.c("c1"), p.c("c2"), p.n("seed") as u32);
    let (w, hh) = (cx.size[0] as f32, cx.size[1] as f32);
    // Tiap tirai adalah garis dasar yang berombak dengan cahaya memanjang ke atas.
    let bw = o.w;
    let cols: Vec<Vec<[f32; 4]>> = (0..bw).into_par_iter().map(|x| {
        let nx = (x as f32 + 0.5 + x0) * u / w;
        (0..n).map(|i| {
            let k = i as f32;
            let base = pos + (k - (n - 1) as f32 / 2.) * 0.11 + noise3(nx * 1.3 + k * 9., t * 0.12, k, sd) * 0.16 + noise3(nx * 4. + k, t * 0.2, k, sd + 1) * 0.035;
            let fold = noise3(nx * 3.1 + k * 5., t * 0.15, 0., sd + 2);
            let ray = 0.55 + 0.45 * noise3(nx * 26. + fold * 5. * de, t * 0.5, k, sd + 3) * de + 0.25 * noise3(nx * 90., t * 0.9, k, sd + 4) * de;
            let glow = smooth(-0.35, 0.5, noise3(nx * 1.7 - t * 0.08, k * 3.1, 1., sd + 5));
            [base, h * (0.55 + 0.45 * (fold * 0.5 + 0.5)) * (0.7 + 0.5 * ray), ray.max(0.) * glow * br, 0.]
        }).collect()
    }).collect();
    o.map(|x, y, q| {
        let v = (y as f32 + 0.5 + y0) * u / hh;
        let mut l = [0f32; 3];
        for [base, len, a, _] in &cols[x] {
            let d = (base - v) / len.max(0.01);
            let k = if d < 0. { (d * 14.).exp() } else { (-d * 2.6).exp() * (1. - smooth(0.7, 1.3, d)) } * a;
            if k < 1e-3 { continue }
            let f = smooth(0.05, 0.75, d);
            for i in 0..3 { l[i] += k * lerp(c1[i], c2[i], f) }
        }
        light(q, l.map(|v| 1. - (-v * 1.7).exp()))
    });
    o
}
fn sparkles(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let src = canvas(b, cx);
    let s = src.scale;
    let (n, from, z, zr, pts, sp, a, sd) = (p.i("count").min(3000) as u64, p.i("from"), p.f("size") * s, p.f("size_r") / 100., p.i("points").clamp(2, 12), p.n("speed").max(1e-3), p.f("angle").to_radians(), p.n("seed") as u64);
    let (c1, c2) = (p.c("c1"), p.c("c2"));
    let (w, h) = (src.w as f32, src.h as f32);
    let mut ln = vec![];
    let mut dots = vec![];
    for i in 0..n {
        let ph = lt * sp + rnd(sd, i) * 1.0;
        let (k, u) = (ph.floor() as u64, ph.fract() as f32);
        let r = |j: u64| rnd(sd ^ hash(i * 131 + k), j) as f32;
        let (mut x, mut y) = (r(1) * w, r(2) * h);
        if from > 0 {
            // Coba beberapa tempat dan pakai yang paling terang atau paling tajam tepinya.
            let mut best = 0.;
            for j in 0..24 { let (u, v) = (r(10 + j * 2) * w, r(11 + j * 2) * h); let g = |dx: f32, dy: f32| src.clamped((u + dx) as i32, (v + dy) as i32); let e = if from == 1 { luma(g(0., 0.)).powi(2) } else { let d = 2. * s.max(0.5); (g(d, 0.)[3] - g(-d, 0.)[3]).abs() + (g(0., d)[3] - g(0., -d)[3]).abs() + (luma(g(d, 0.)) - luma(g(-d, 0.))).abs() + (luma(g(0., d)) - luma(g(0., -d))).abs() } * (0.8 + 0.2 * r(80 + j)); if e > best { best = e; x = u; y = v } }
            if best < 0.15 { continue }
        }
        let e = (u * PI).sin().powi(2);
        let len = z * (1. - zr * r(3)) * e * 0.5;
        if len < 0.4 { continue }
        let f = r(4);
        let c: Px = std::array::from_fn(|k| if k == 3 { 1. } else { lerp(c1[k], c2[k], f) });
        for j in 0..pts { let t = a + j as f32 * TAU / pts as f32 + u * 0.3; let l = if pts % 2 == 0 && pts > 4 && j % 2 == 1 { len * 0.5 } else { len }; let (dx, dy) = (t.sin(), -t.cos()); for m in 0..4 { let (a0, a1) = (m as f32 / 4., (m + 1) as f32 / 4.); ln.push(([x + dx * l * a0, y + dy * l * a0], [x + dx * l * a1, y + dy * l * a1], (len * 0.022 * (1. - a0)).max(0.35), mul(c, e * (1. - a0).powi(2)))) } }
        dots.push(Sprite { x, y, r: len * 0.28, c, a: e * 0.8, rot: 0., shape: 0, add: true });
    }
    let mut o = if p.b("over") { src } else { let mut o = src.like(); o.px.fill([0., 0., 0., 1.]); o };
    lines(&mut o, &ln, true);
    draw_sprites(&mut o, &dots);
    o
}
fn grunge(mut b: Buf, p: &Params) -> Buf {
    let (a, z, co, sc, sk, c, mode, sd) = (p.f("amount") / 100., p.f("size").max(1.), p.f("contrast") / 100., p.f("scratch") / 100., p.f("speck") / 100., p.c("color"), p.i("mode"), p.n("seed") as u32);
    let (x0, y0, u) = org(&b);
    let f = move |x: f32, y: f32| {
        let (nx, ny) = (x / z, y / z);
        let w = fbm(nx * 0.8, ny * 0.8, sd as f32, 4, 9) * 0.9;
        let v = fbm(nx * 1.4 + w, ny * 1.4 - w, sd as f32 * 1.7, 7, 11) * 0.5 + 0.5;
        let k = lerp(0.32, 0.04, co);
        let mut m = smooth(0.56 - k, 0.56 + k, v) * a;
        // Goresan: garis tipis searah yang terputus-putus oleh derau.
        for i in 0..3u32 { let t = 0.35 + i as f32 * 0.9; let (sn, cs) = t.sin_cos(); let (g, h) = (nx * cs + ny * sn, -nx * sn + ny * cs); let l = noise3(g * 15., h * 0.4, sd as f32 + i as f32, 20 + i); let br = noise3(g * 2., h * 1.1, 3., 30 + i); m += smooth(0.66, 0.8, l) * smooth(0.05, 0.4, br) * sc * 0.8 }
        let (rx, ry) = rot2(nx * 22. + w * 4., ny * 22. - w * 3., 0.63);
        let q = noise3(rx, ry, sd as f32, 40) * 0.75 + noise3(ry * 2.3, rx * 2.3, sd as f32, 42) * 0.45;
        m += smooth(0.6, 0.8, q) * 0.8 * sk * smooth(-0.2, 0.4, noise3(nx * 3., ny * 3., 1., 41));
        m.clamp(0., 1.)
    };
    b.map(|x, y, q| {
        let m = f((x as f32 + 0.5 + x0) * u, (y as f32 + 0.5 + y0) * u);
        match mode {
            1 => { let v = light(q, [c[0] * m * q[3], c[1] * m * q[3], c[2] * m * q[3]]); [v[0], v[1], v[2], q[3]] }
            2 => mul(q, 1. - m),
            3 => premul([c[0], c[1], c[2], 1.], m),
            _ => [q[0] * lerp(1., c[0], m), q[1] * lerp(1., c[1], m), q[2] * lerp(1., c[2], m), q[3]],
        }
    });
    b
}
fn sky(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let over_ = p.b("over");
    let mut o = canvas(b, cx);
    let (x0, y0, u) = org(&o);
    let k = |s: &str| p.f(s) / 100.;
    let (cov, z, hz, pe, t, sg, sd) = (k("cover"), p.f("size").max(1.), k("horizon"), k("persp"), lt as f32 * p.f("speed"), k("glow"), p.n("seed") as u32);
    let (top, low, cc, cs, sun) = (rgb(p.c("top")), rgb(p.c("low")), rgb(p.c("cloud")), rgb(p.c("shade")), p.v2("sun").map(|v| v as f32));
    let (w, h) = (cx.size[0] as f32, cx.size[1] as f32);
    let src = o.clone();
    let (air, half) = coarse(&o, |x, y| {
        let (px, py) = ((x + x0) * u, (y + y0) * u);
        if py > h * hz + 4. * u { return [0., 0., 0., 1.] }
        let v = (py / (h * hz)).clamp(0., 1.);
        // Bidang awan mendatar: makin dekat cakrawala makin rapat.
        let dep = lerp(1., 0.22 / (1. - v + 0.06), pe);
        let (cx_, cy_) = ((px - w / 2.) * dep / z, dep * h * 0.9 / z);
        let q = |a: f32, b: f32| { let wv = noise3(a * 0.7, b * 0.7, t * 0.1, sd + 3) * 0.5; fbm(a + wv + t * 0.25, b * 1.0 - wv, t * 0.12, 6, sd + 50) * 0.5 + 0.5 };
        let (a, b) = if pe > 0.01 { (cx_, cy_) } else { (px / z, py / z) };
        let (sx, sy) = ((sun[0] - px) / w, (sun[1] - py) / h);
        let l = (sx.hypot(sy)).max(1e-3);
        [q(a, b), q(a + sx / l * 0.12, b + sy / l * 0.12), 0., 1.]
    });
    o.map(|x, y, _| {
        let (px, py) = ((x as f32 + 0.5 + x0) * u, (y as f32 + 0.5 + y0) * u);
        let v = (py / (h * hz)).clamp(0., 1.);
        let d = (px - sun[0]).hypot(py - sun[1]) / w;
        let base = mix3(top, low, v.powf(1.3));
        let glow = ((-d * 5.).exp() * 0.7 + 0.004 / (d * d + 0.003)) * sg;
        let base = base.map(|c| c + (1. - c.min(1.)) * (glow).min(1.));
        if py > h * hz { return over([0.; 4], if over_ { src.px[y * src.w + x] } else { [low[0], low[1], low[2], 1.] }) }
        let [n, near, ..] = air.sample_clamp((x as f32 + 0.5) * half, (y as f32 + 0.5) * half);
        let e = 1. - cov;
        let m = smooth(e * 0.75 + 0.08, e * 0.75 + 0.34, n) * (1. - smooth(0.86, 1., v) * pe);
        // Sisi yang menghadap matahari lebih terang.
        let lit = (n - near) * 3.2 + 0.55 + (1. - m) * 0.4;
        let cl = mix3(cs, cc, lit.clamp(0., 1.)).map(|c| c + (1. - c.min(1.)) * (glow * 0.6).min(1.));
        let out = mix3(base, cl, m);
        if over_ { over(premul([cl[0], cl[1], cl[2], 1.], m), src.px[y * src.w + x]) } else { [out[0].min(1.), out[1].min(1.), out[2].min(1.), 1.] }
    });
    o
}
fn bokehlights(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let mut o = ground(b, p, cx);
    let s = o.scale;
    let (n, z, zr, bl, ri, br, sp, sd) = (p.i("count").min(1000) as u64, p.f("size") * s, p.f("size_r") / 100., p.f("blades"), p.f("ring") / 100., p.f("bright") / 100., p.n("speed"), p.n("seed") as u64);
    let c = [p.c("c1"), p.c("c2"), p.c("c3")];
    let (w, h) = (cx.size[0] as f32 * s, cx.size[1] as f32 * s);
    let v: Vec<[f32; 8]> = (0..n).map(|i| {
        let r = |k: u64| rnd(sd ^ 0xB0, i * 12 + k) as f32;
        let mv = |k: u64| noise1(lt * sp * 0.15 + r(k) as f64 * 50., sd ^ (i * 7 + k)) as f32 * 0.12;
        let q = c[(r(3) * 2.999) as usize];
        let tw = 0.55 + 0.45 * noise1(lt * sp * 0.8 + r(4) as f64 * 90., i) as f32;
        let g = lerp(0.8, 1.2, r(6));
        [(r(0) + mv(8)) * w * 1.1 - 0.05 * w - o.ox as f32, (r(1) + mv(9)) * h * 1.1 - 0.05 * h - o.oy as f32, z * 0.5 * (1. - zr * r(2)), br * tw * (0.35 + 0.65 * r(5)), q[0] * g, q[1] * g, q[2] * g, r(7) * TAU]
    }).collect();
    let bw = o.w;
    o.px.par_chunks_mut(bw.max(1)).enumerate().for_each(|(y, row)| for q in &v {
        let dy = y as f32 + 0.5 - q[1];
        if dy.abs() > q[2] + 1. { continue }
        let (x0, x1) = ((q[0] - q[2] - 1.).max(0.) as usize, ((q[0] + q[2] + 2.).max(0.) as usize).min(bw));
        for (x, d) in row.iter_mut().enumerate().take(x1).skip(x0) {
            let dx = x as f32 + 0.5 - q[0];
            let mut e = dx.hypot(dy);
            if bl >= 3. { let w = TAU / bl; let t = (dy.atan2(dx) + 0.3).rem_euclid(w) - w / 2.; e *= t.cos() / (w / 2.).cos() }
            let soft = (q[2] * 0.06).max(0.7);
            let m = (1. - smooth(q[2] - soft, q[2], e)) * lerp(1., 0.45 + 1.1 * (e / q[2]).powi(6), ri) * q[3];
            if m > 1e-3 { *d = light(*d, [q[4] * m, q[5] * m, q[6] * m]) }
        }
    });
    o
}
fn flashbulbs(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let mut o = canvas(b, cx);
    let s = o.scale;
    let (rate, z, br, dc, low, li, c, sd) = (p.n("rate"), p.f("size") * s, p.f("bright") / 100., p.f("decay").max(0.01), p.f("low") / 100., p.f("light") / 100., p.c("color"), p.n("seed") as u64);
    if rate <= 0. { return o }
    let (w, h) = (cx.size[0] as f32 * s, cx.size[1] as f32 * s);
    let mut v = vec![];
    let i1 = (lt * rate).floor() as i64;
    for i in (i1 - (rate * dc as f64 * 4.) as i64 - 1).max(0)..=i1 {
        let r = |k: u64| rnd(sd ^ 0xF1A5, i as u64 * 8 + k) as f32;
        let age = (lt - (i as f64 + r(0) as f64) / rate) as f32;
        if age < 0. { continue }
        let e = (-age / dc * 3.).exp() * br * (0.4 + 0.6 * r(3));
        if e > 0.01 { v.push([r(1) * w - o.ox as f32, r(2) * h * low - o.oy as f32, z * (0.4 + 0.6 * r(4)) * 0.5, e]) }
    }
    let sum: f32 = v.iter().map(|q| q[3]).sum::<f32>() * li * 0.25;
    o.map(|x, y, q| {
        let mut l = [0f32; 3];
        for f in &v {
            let (dx, dy) = ((x as f32 + 0.5 - f[0]) / f[2], (y as f32 + 0.5 - f[1]) / f[2]);
            let d = dx.hypot(dy);
            // Inti, halo, dan silang tipis khas lampu kilat.
            let k = f[3] * ((-d * d * 60.).exp() * 1.5 + (-d * 4.).exp() * 0.5 + (-(dy * 60.).powi(2)).exp() * (-dx.abs() * 3.).exp() * 0.8 + (-(dx * 60.).powi(2)).exp() * (-dy.abs() * 5.).exp() * 0.5);
            for i in 0..3 { l[i] += k * c[i] }
        }
        let q = [q[0] * (1. + sum), q[1] * (1. + sum), q[2] * (1. + sum), q[3]];
        light(q, l.map(|v| 1. - (-v).exp()))
    });
    o
}
fn spotbeam(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let mut o = canvas(b, cx);
    let k = |s: &str| p.f(s) / 100.;
    let (a, z) = (o.to_px(p.v2("from")), o.to_px(p.v2("to")));
    let (dx, dy) = (z[0] - a[0], z[1] - a[1]);
    let len = dx.hypot(dy).max(1.);
    let (ux, uy) = (dx / len, dy / len);
    let (co, so, br, po, da, du, t, c, sd) = (k("cone") * 0.5, k("soft").clamp(0.02, 1.), k("bright"), k("pool"), k("dark"), k("dust"), lt as f32 * p.f("speed"), p.c("color"), p.n("seed") as u32);
    let sc = 1. / (260. * o.scale);
    o.map(|x, y, q| {
        let (px, py) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
        let (m, v) = (px * ux + py * uy, (-px * uy + py * ux).abs());
        // Genangan cahaya: elips di sekitar titik yang dibidik.
        let r = co * len;
        let (ex, ey) = (x as f32 + 0.5 - z[0], y as f32 + 0.5 - z[1]);
        let pool = 1. - smooth(1. - so, 1. + so * 0.4, (ex / (r * 1.25)).hypot(ey / (r * 0.62)));
        let g = lerp(1. - da, 1. + po, pool);
        let q = [q[0] * lerp(g, g * c[0], pool * 0.6), q[1] * lerp(g, g * c[1], pool * 0.6), q[2] * lerp(g, g * c[2], pool * 0.6), q[3]];
        if m <= 0. || m > len * 1.08 { return q }
        let w = co * m + 1.5;
        let e = 1. - smooth(1. - so, 1., v / w);
        let n = lerp(1., 0.35 + 0.9 * (fbm(px * sc - t * 0.4, py * sc + t * 0.15, t * 0.2, 4, sd + 80) * 0.5 + 0.5), du);
        let f = e * n * br * 0.55 * (1. - smooth(0.8, 1.08, m / len)) * (0.35 + 0.65 * (-m / len * 1.5).exp()) * (0.6 + 0.4 * (1. - v / w));
        light(q, [c[0] * f, c[1] * f, c[2] * f])
    });
    o
}
fn fire(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let src = canvas(b, cx);
    let (x0, y0, u) = org(&src);
    let (edge, h, z, t, de, br, sd) = (p.i("from") == 1, p.f("height") / 100., p.f("size").max(1.), lt as f32 * p.f("speed"), p.f("detail") / 100., p.f("bright") / 100., p.n("seed") as u32);
    let (c1, c2, c3) = (rgb(p.c("c1")), rgb(p.c("c2")), rgb(p.c("c3")));
    let hh = cx.size[1] as f32;
    // Bahan bakar: garis bawah layar, atau alpha layer yang ditarik ke atas sejauh tinggi api.
    let fuel = edge.then(|| { let r = (h * z * 0.9 * src.scale).max(1.); let mut a = src.clone(); a.map(|_, _, q| [q[3]; 4]); let q = a.half(); let q = gauss(&q, r * 0.1, r * 0.12, false); let mut m = q.clone(); let n = 14; for i in 1..=n { let d = i as f32 / n as f32; m = { let g = q.gen(|x, y| mul(q.sample(x, y + r * 0.5 * d * 1.6), 1. - d)); let mut o = m; let w = o.w; o.map(|x, y, v| { let k = g.px[y * w + x]; [v[0].max(k[0]); 4] }); o } } m });
    let mut o = if p.b("over") { src } else { let mut o = src.like(); o.px.fill([0., 0., 0., 1.]); o };
    o.map(|x, y, q| {
        let (px, py) = ((x as f32 + 0.5 + x0) * u, (y as f32 + 0.5 + y0) * u);
        let (nx, ny) = (px / z, py / z);
        let w = noise3(nx * 1.1, ny * 0.9 + t * 1.1, t * 0.3, sd + 60) * 0.55 * (0.4 + de);
        let n = fbm(nx * 1.6 + w, ny * 0.85 + t * 2.2, t * 0.5, 5, sd + 61) * 0.5 + 0.5;
        let g = if let Some(f) = &fuel { let wx = w * z * 0.25; f.sample((x as f32 + 0.5 + wx * o_scale(u)) / 2., (y as f32 + 0.5) / 2.)[0] } else { (1. - (hh - py) / (hh * h)).clamp(0., 1.).powf(0.8) };
        let v = (g * 1.3 - (1. - n) * (0.75 + 0.7 * de)).max(0.);
        if v <= 0. { return q }
        let v = (v * 1.15).min(1.);
        let c = if v < 0.45 { mix3(c3, c2, v / 0.45) } else { mix3(c2, c1, (v - 0.45) / 0.55) };
        let a = smooth(0., 0.35, v) * br;
        // Api menutup latar sebagian supaya bentuknya jelas di atas gambar terang.
        let q = mul(q, 1. - (a * 0.45).min(0.6));
        light([q[0], q[1], q[2], q[3]], c.map(|k| k * a))
    });
    o
}
fn o_scale(u: f32) -> f32 {
    1. / u
}
fn plasma(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let mut o = canvas(b, cx);
    let (x0, y0, u) = org(&o);
    let (z, n, t, ph, wa, sh, mx, sd) = (p.f("size").max(1.), p.f("bands"), lt as f32 * p.f("speed"), p.f("phase") / 360., p.f("warp") / 100., p.f("sharp") / 100., p.f("mix") / 100., p.n("seed") as u32);
    let c = [rgb(p.c("c1")), rgb(p.c("c2")), rgb(p.c("c3"))];
    o.map(|x, y, q| {
        let (nx, ny) = ((x as f32 + 0.5 + x0) * u / z, (y as f32 + 0.5 + y0) * u / z);
        let (a, e) = (fbm(nx * 0.5, ny * 0.5, t * 0.25, 3, sd + 90), fbm(nx * 0.5 + 7., ny * 0.5 + 3., t * 0.2, 3, sd + 91));
        let v = fbm(nx * 0.4 + a * wa * 1.6, ny * 0.4 + e * wa * 1.6, t * 0.15, 3, sd + 92);
        let f = (v * n * 0.5 + ph + t * 0.15).rem_euclid(1.) * 3.;
        let i = f as usize % 3;
        let g = f.fract();
        let g = smooth(0.5 - 0.5 * (1. - sh * 0.96), 0.5 + 0.5 * (1. - sh * 0.96), g);
        let k = mix3(c[i], c[(i + 1) % 3], g);
        mix([k[0], k[1], k[2], 1.], q, mx)
    });
    o
}
pub(crate) fn steps(lt: f64, r: f64) -> u64 {
    tick(lt, r)
}
