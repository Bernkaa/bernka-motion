//! Simbol, hologram, elemen HUD, light wrap, tambal klon, unmult, dan kilatan moncong.
use crate::buf::*;
use crate::fx::{other, Ctx};
use crate::fx3::{canvas, fbm, light, lines};
use crate::fx5::rgb;
use crate::Buf;
use bm_core::eval::Params;
use bm_core::noise::{hash, rnd};
use bm_core::Value;
use std::f32::consts::{PI, TAU};

pub(crate) fn time_dependent(k: &str) -> bool {
    matches!(k, "fx.symbols" | "fx.holo" | "fx.hud" | "fx.lightwrap" | "fx.muzzle")
}
pub const NEW: &[&str] = &["fx.shakedeblur", "fx.vectorblur", "fx.psmap", "fx.bender", "fx.blobby", "fx.ripplepulse", "fx.pushsmear", "fx.upscale", "fx.liquify", "fx.reshape", "fx.smear", "fx.rollshutter", "fx.warpstab", "fx.glue", "fx.threads", "fx.vegas", "fx.innerkey", "fx.keyclean", "fx.matchgrain", "fx.carddance", "fx.bubbles", "fx.foam", "fx.mercury", "fx.hair", "fx.waveworld", "fx.smoothie", "fx.warpo"];
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let lt = cx.layer.local(cx.t);
    match p.group.kind.as_str() {
        "fx.symbols" => symbols(b, p, lt),
        "fx.holo" => holo(b, p, lt),
        "fx.hud" => hud(b, p, cx, lt),
        "fx.lightwrap" => lightwrap(b, p, cx),
        "fx.clone" => clone(b, p),
        "fx.unmult" => unmult(b, p),
        "fx.muzzle" => muzzle(b, p, cx, lt),
        k if NEW.contains(&k) || k.starts_with("fx.ch_") || k.starts_with("fx.vr_") => crate::fx11::apply(b, p, cx),
        _ => crate::fx10::apply(b, p, cx),
    }
}
/// Gambar disusun ulang dari huruf; huruf diurutkan sendiri menurut banyaknya tinta.
fn symbols(b: Buf, p: &Params, lt: f64) -> Buf {
    let s = b.scale;
    let ch = (p.f("size") * s).max(3.);
    let cw = (ch * p.f("aspect") / 100.).max(2.);
    let (gw, gh) = (cw.ceil() as usize, ch.ceil() as usize);
    let mut g = bm_core::new_group("text", [1.; 2]);
    let mut sheet: Vec<(f32, Vec<f32>)> = vec![];
    let mut seen = vec![];
    for c in p.get("chars").text().chars().take(64) {
        if seen.contains(&c) { continue }
        seen.push(c);
        let mut m = vec![0f32; gw * gh];
        if !c.is_whitespace() {
            for (k, v) in [("text", Value::Text(c.to_string())), ("font", p.get("font")), ("size", Value::Num(ch as f64 * 0.95))] { if let Some(q) = g.prop_mut(k) { q.value = v } }
            if let Some(t) = crate::text::render(&Params { group: &g, ..*p }, None, 1.) {
                // Ditaruh di tengah petak; yang lebih lebar dari petaknya diperkecil.
                let k = (t.w as f32 / gw as f32).max(t.h as f32 / gh as f32).max(1.);
                for y in 0..gh { for x in 0..gw {
                    let (u, v) = ((x as f32 + 0.5 - gw as f32 / 2.) * k + t.w as f32 / 2., (y as f32 + 0.5 - gh as f32 / 2.) * k + t.h as f32 / 2.);
                    if u >= 0. && v >= 0. && u < t.w as f32 && v < t.h as f32 { m[y * gw + x] = t.sample_clamp(u, v)[3] }
                } }
            }
        }
        sheet.push((m.iter().sum::<f32>() / m.len() as f32, m));
    }
    if sheet.is_empty() { return b }
    sheet.sort_by(|a, b| a.0.total_cmp(&b.0));
    let top = sheet[sheet.len() - 1].0.max(1e-4);
    let (one, ink, bg, bo) = (p.i("color") == 1, rgb(p.c("ink")), rgb(p.c("paper")), p.f("paper_op") / 100.);
    let (con, inv, ran, sd) = (p.f("contrast") / 100., p.b("invert"), p.f("random") / 100., p.n("seed") as u64);
    let tick = (lt * p.n("speed")).floor() as i64 as u64;
    let avg = gauss(&b, cw * 0.32, ch * 0.32, true);
    let mut o = b.clone();
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    o.map(|x, y, _| {
        let (px, py) = (x as f32 + 0.5 + ox, y as f32 + 0.5 + oy);
        let (i, j) = ((px / cw).floor(), (py / ch).floor());
        let q = avg.sample_clamp((i + 0.5) * cw - ox, (j + 0.5) * ch - oy);
        if q[3] <= 0.01 { return [0.; 4] }
        let u = unmul(q);
        let id = hash(sd ^ ((i as i64 as u64) << 32) ^ (j as i64 as u64 & 0xFFFF_FFFF) ^ tick.wrapping_mul(0x9E37_79B9));
        let mut l = ((luma(u) - 0.5) * (1. + con * 2.) + 0.5).clamp(0., 1.);
        if inv { l = 1. - l }
        l = (l + (rnd(id, 1) as f32 - 0.5) * ran).clamp(0., 1.);
        let n = sheet.iter().map(|g| (g.0 / top - l).abs()).enumerate().min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |v| v.0);
        let (gx, gy) = (((px - i * cw) as usize).min(gw - 1), ((py - j * ch) as usize).min(gh - 1));
        let m = sheet[n].1[gy * gw + gx].min(1.);
        // Warna asli dicerahkan supaya hurufnya tetap terbaca di latar gelap.
        let c = if one { ink } else { let k = 1. / u[0].max(u[1]).max(u[2]).max(0.25); std::array::from_fn(|c| lerp(u[c], u[c] * k, 0.6)) };
        let f = m + bo * (1. - m);
        std::array::from_fn(|k| if k < 3 { (c[k] * m + bg[k] * bo * (1. - m)) * q[3] } else { f * q[3] })
    });
    o
}
fn holo(b: Buf, p: &Params, lt: f64) -> Buf {
    let s = b.scale;
    let col = rgb(p.c("color"));
    let (am, sp, gl, sh, li, fl, ed, op, sd) = (p.f("tint") / 100., (p.f("lines") * s).max(1.5), p.f("glitch") * s, p.f("split") * s, p.f("line_amt") / 100., p.f("flicker") / 100., p.f("edge") / 100., p.f("opacity") / 100., p.n("seed") as u64);
    let t = lt as f32;
    let step = (lt * 18.).floor() as u64;
    let fk = 1. - fl * rnd(hash(sd ^ step), 2) as f32;
    let roll = t * p.f("speed") * s;
    let base = b.pad((gl.abs() + sh.abs()).ceil().min(4000.) as usize + 1);
    let mut o = base.clone();
    o.map(|x, y, _| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        // Pita acak bergeser mendatar beberapa kali per detik.
        let band = ((py + base.oy as f32) / (sp * 5.)).floor() as i64 as u64;
        let r = hash(sd ^ step.wrapping_mul(31) ^ band.wrapping_mul(0x9E37_79B9));
        let dx = if rnd(r, 1) < 0.14 { (rnd(r, 2) as f32 - 0.5) * 2. * gl } else { 0. } + (py * 0.02 / s + t * 3.).sin() * gl * 0.04;
        let at = |d: f32| base.sample_clamp(px - dx - d, py);
        let (l, c, r) = (at(-sh), at(0.), at(sh));
        let v = (py + base.oy as f32 + roll) / sp;
        let line = 1. - li * (0.5 + 0.5 * (v * TAU).cos());
        // Sapuan terang yang lewat dari atas ke bawah.
        let sweep = (-((v / 40.).rem_euclid(1.) - 0.5).powi(2) * 160.).exp() * 0.35 * li;
        let e = (at(1.5 * s)[3] - at(-1.5 * s)[3]).abs() + (base.sample_clamp(px - dx, py - 1.5 * s)[3] - base.sample_clamp(px - dx, py + 1.5 * s)[3]).abs() + ((luma(at(s)) - luma(at(-s))).abs() * 2.).min(1.);
        let a = c[3].max(l[3] * 0.6).max(r[3] * 0.6);
        if a <= 0. { return [0.; 4] }
        let q = [l[0], c[1], r[2]];
        let lum = luma([q[0], q[1], q[2], 1.]);
        let k = (line + sweep) * fk;
        let v: [f32; 3] = std::array::from_fn(|i| (lerp(q[i], (lum * 1.25 + 0.08 * a) * col[i] + lum.powi(3) * 0.35, am) + e.min(1.) * ed * col[i] * a) * k * op);
        [v[0], v[1], v[2], a * op * lerp(1., k.min(1.), 0.7)]
    });
    let g = p.f("glow") / 100.;
    if g > 0. { let h = gauss(&o, 14. * s, 14. * s, false); let w = o.w; o.map(|x, y, q| { let h = h.px[y * w + x]; light(q, [h[0] * g, h[1] * g, h[2] * g]) }) }
    o
}
/// Elemen antarmuka fiksi ilmiah; semuanya digambar dari garis sehingga tetap tajam di ukuran apa pun.
fn hud(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let b = canvas(b, cx);
    let s = b.scale;
    let c = b.to_px(p.v2("center"));
    let (r, w, n, done) = ((p.f("size") * s / 2.).max(1.), (p.f("width") * s / 2.).max(0.3), p.i("parts").clamp(1, 200), (p.f("done") / 100.).clamp(0., 1.));
    let (rot, sp, sd) = (p.f("angle").to_radians(), p.f("speed").to_radians() * lt as f32, p.n("seed") as u64);
    let op = p.f("opacity") / 100.;
    let px = |k: &str| { let q = p.c(k); [q[0] * op, q[1] * op, q[2] * op, op] };
    let (c1, c2) = (px("c1"), px("c2"));
    let dim = |q: Px, k: f32| q.map(|v| v * k);
    let mut v: Vec<([f32; 2], [f32; 2], f32, Px)> = vec![];
    let at = |a: f32, r: f32| [c[0] + a.sin() * r, c[1] - a.cos() * r];
    let arc = |v: &mut Vec<_>, a: f32, z: f32, r: f32, w: f32, q: Px| {
        let k = (((z - a).abs() * r / (3. * s).max(1.)).ceil() as usize).clamp(1, 720);
        for i in 0..k { let f = |i: usize| a + (z - a) * i as f32 / k as f32; v.push((at(f(i), r), at(f(i + 1), r), w, q)) }
    };
    match p.i("type") {
        // Bidikan: cincin terputus berlawanan arah, garis derajat, dan silang tengah.
        0 => {
            for i in 0..n { let a = rot + sp + i as f32 / n as f32 * TAU; arc(&mut v, a, a + TAU / n as f32 * 0.72 * done, r, w * 2., c1) }
            for i in 0..3 { let a = rot - sp * 1.6 + i as f32 / 3. * TAU; arc(&mut v, a, a + TAU / 3. * 0.55 * done, r * 0.8, w, c2) }
            for i in 0..((60. * done) as usize) { let a = rot + i as f32 / 60. * TAU; let l = if i % 5 == 0 { 0.08 } else { 0.04 }; v.push((at(a, r * 0.68), at(a, r * (0.68 - l)), w * 0.7, dim(c1, 0.8))) }
            for i in 0..4 { let a = rot + i as f32 * PI / 2.; v.push((at(a, r * 0.12), at(a, r * (0.12 + 0.3 * done)), w, c2)) }
        }
        // Lingkaran kemajuan.
        1 => {
            arc(&mut v, rot, rot + TAU, r, w, dim(c2, 0.35));
            let k = (n as f32 * done).ceil() as usize;
            for i in 0..k { let a = rot + i as f32 / n as f32 * TAU; let z = (a + TAU / n as f32 * 0.55).min(rot + done * TAU); if z > a { arc(&mut v, a, z, r * 0.86, w * 5., c1) } }
            v.push((at(rot + done * TAU, r * 0.95), at(rot + done * TAU, r * 1.08), w * 1.5, c2));
        }
        // Batang kemajuan.
        2 => {
            let h = r * 0.12;
            let (x0, y0) = (c[0] - r, c[1]);
            for (a, z) in [([x0, y0 - h], [x0 + r * 2., y0 - h]), ([x0, y0 + h], [x0 + r * 2., y0 + h]), ([x0, y0 - h], [x0, y0 + h]), ([x0 + r * 2., y0 - h], [x0 + r * 2., y0 + h])] { v.push((a, z, w, dim(c2, 0.6))) }
            let st = (r * 2. - w * 4.) / n as f32;
            for i in 0..((n as f32 * done).round() as usize) { let x = x0 + w * 2. + (i as f32 + 0.5) * st; v.push(([x, y0 - h * 0.45], [x, y0 + h * 0.45], (st * 0.34).max(0.3), c1)) }
        }
        // Radar dengan jejak sapuan dan titik yang menyala saat dilewati.
        3 => {
            for i in 1..=4 { arc(&mut v, 0., TAU, r * i as f32 / 4., w * 0.7, dim(c2, 0.5)) }
            for i in 0..4 { let a = rot + i as f32 * PI / 4.; v.push((at(a, -r), at(a, r), w * 0.5, dim(c2, 0.35))) }
            let sw = rot + sp;
            for i in 0..60 { let a = sw - i as f32 * 0.016 * sp.signum().max(-1.); v.push((c, at(a, r), w * 1.4, dim(c1, 0.35 * (1. - i as f32 / 60.).powi(2) * done))) }
            v.push((c, at(sw, r), w * 1.2, c1));
            for i in 0..n { let (a, q) = (rnd(sd, i as u64 * 2) as f32 * TAU, (rnd(sd, i as u64 * 2 + 1) as f32).sqrt() * 0.92 * r); let f = (1. - (sw - a).rem_euclid(TAU) / TAU).powi(3) * done; if f > 0.02 { let e = at(a, q); v.push((e, [e[0] + 0.01, e[1]], w * 4., dim(c1, f))) } }
        }
        // Siku pembidik.
        4 => {
            let k = r * (1.6 - 0.6 * done);
            for (x, y) in [(-1f32, -1f32), (1., -1.), (1., 1.), (-1., 1.)] {
                let e = [x * k, y * k];
                let f = |q: [f32; 2]| { let (sn, cs) = rot.sin_cos(); [c[0] + q[0] * cs - q[1] * sn, c[1] + q[0] * sn + q[1] * cs] };
                v.push((f(e), f([e[0] - x * r * 0.45, e[1]]), w * 1.6, c1));
                v.push((f(e), f([e[0], e[1] - y * r * 0.45]), w * 1.6, c1));
            }
            arc(&mut v, 0., TAU, r * 0.08, w, c2);
        }
        // Grafik batang yang bergerak.
        _ => {
            let st = r * 2. / n as f32;
            for i in 0..n {
                let e = fbm(i as f32 * 0.37, lt as f32 * p.f("speed") / 60., 0., 3, sd as u32) * 0.9 + 0.5;
                let h = r * e.clamp(0.04, 1.) * done;
                let x = c[0] - r + (i as f32 + 0.5) * st;
                v.push(([x, c[1] + r * 0.5], [x, c[1] + r * 0.5 - h], (st * 0.3).max(0.3), if i % 5 == 0 { c2 } else { c1 }));
            }
            v.push(([c[0] - r, c[1] + r * 0.5 + w * 3.], [c[0] + r, c[1] + r * 0.5 + w * 3.], w, dim(c2, 0.7)));
        }
    }
    let mut g = b.like();
    lines(&mut g, &v, false);
    // Garis yang bertumpuk tidak melebihi warnanya sendiri.
    g.map(|_, _, q| { let k = if q[3] > op.max(1e-4) { op / q[3] } else { 1. }; q.map(|v| v * k) });
    let gl = p.f("glow") / 100.;
    let h = (gl > 0.).then(|| gauss(&g, 9. * s, 9. * s, false));
    let ov = p.b("over");
    let w = b.w;
    let mut o = b;
    o.map(|x, y, q| {
        let i = y * w + x;
        let r = over(g.px[i], if ov { q } else { [0.; 4] });
        h.as_ref().map_or(r, |h| { let h = h.px[i]; light(r, [h[0] * gl, h[1] * gl, h[2] * gl]) })
    });
    o
}
/// Cahaya latar merembes ke tepi objek, dan warna objek ditarik ke suasana latarnya.
fn lightwrap(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let Some(g) = other(cx, p, "back", b.scale) else { return b };
    let s = b.scale;
    let (wd, am, soft, mt, bl) = ((p.f("width") * s).max(0.5), p.f("amount") / 100., p.f("soft") * s, p.f("match") / 100., p.f("blur") * s);
    let g = if bl > 0.3 { gauss(&g, bl, bl, true) } else { (*g).clone() };
    let (dx, dy) = ((b.ox - g.ox) as f32, (b.oy - g.oy) as f32);
    let mut b = b;
    if soft > 0.2 {
        // Hanya alfa yang dilembutkan, ke arah dalam, supaya latar lama tidak ikut muncul.
        let m = gauss(&b, soft, soft, false);
        let w = b.w;
        b.map(|x, y, q| { let k = smooth(0.35, 1., m.px[y * w + x][3]); q.map(|v| v * k) });
    }
    let hole = { let mut h = b.pad((wd * 3.).ceil().min(2000.) as usize); h.map(|_, _, q| [0., 0., 0., 1. - q[3]]); gauss(&h, wd, wd, true) };
    let (hx, hy) = (b.ox - hole.ox, b.oy - hole.oy);
    let mean = |v: &Buf| { let (mut c, mut a) = ([0f64; 3], 1e-6f64); for q in &v.px { for i in 0..3 { c[i] += q[i] as f64 } a += q[3] as f64 } c.map(|c| (c / a) as f32) };
    let (mf, mb) = (mean(&b), mean(&g));
    let gain: [f32; 3] = std::array::from_fn(|i| lerp(1., ((mb[i] + 0.05) / (mf[i] + 0.05)).clamp(0.3, 2.5), mt));
    b.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let k = (hole.get(x as i32 + hx, y as i32 + hy)[3] * 2.).min(1.) * am;
        let l = g.sample_clamp(x as f32 + 0.5 + dx, y as f32 + 0.5 + dy);
        let v: [f32; 3] = std::array::from_fn(|i| { let c = q[i] * gain[i]; let w = l[i] * k * q[3]; if c < q[3] { c + w - c * w / q[3] } else { c } });
        [v[0], v[1], v[2], q[3]]
    });
    b
}
fn clone(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (f, t) = (b.to_px(p.v2("from")), b.to_px(p.v2("to")));
    let (rx, ry) = ((p.f("size") * s).max(0.5), (p.f("size") * s * p.f("aspect") / 100.).max(0.5));
    let (fe, sq, op, mt) = ((p.f("feather") / 100.).clamp(0.01, 1.), p.i("shape") == 1, p.f("opacity") / 100., p.i("match"));
    let d = [f[0] - t[0], f[1] - t[1]];
    // Pencocokan: selisih warna rata tepi, atau hanya bentuk besarnya, antara tempat asal dan tujuan.
    let low = (mt > 0).then(|| gauss(&b, rx * 0.5, ry * 0.5, true));
    let tex = mt == 2;
    let ring = |c: [f32; 2]| { let mut v = [0f32; 3]; let mut a = 0f32; for i in 0..32 { let (y, x) = (i as f32 / 32. * TAU).sin_cos(); let q = b.sample_clamp(c[0] + x * rx * 1.05, c[1] + y * ry * 1.05); for k in 0..3 { v[k] += q[k] } a += q[3] } v.map(|v| v / a.max(1e-4)) };
    let (ra, rb) = (ring(f), ring(t));
    let w = b.w;
    let mut o = b.clone();
    o.map(|x, y, q| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let (u, v) = ((px - t[0]) / rx, (py - t[1]) / ry);
        let r = if sq { u.abs().max(v.abs()) } else { u.hypot(v) };
        let k = (1. - smooth(1. - fe, 1., r)) * op;
        if k <= 0. { return q }
        let mut n = b.sample_clamp(px + d[0], py + d[1]);
        if mt == 1 { for c in 0..3 { n[c] = (n[c] + (rb[c] - ra[c]) * n[3]).max(0.) } }
        else if let (true, Some(l)) = (tex, &low) { let (a, z) = (l.sample_clamp(px + d[0], py + d[1]), l.px[y * w + x]); for c in 0..3 { n[c] = (n[c] - a[c] + z[c]).max(0.) } }
        mix(q, n, k)
    });
    o
}
/// Hitam menjadi tembus; warna premultiplied tidak berubah sehingga hasilnya sama di atas hitam.
fn unmult(b: Buf, p: &Params) -> Buf {
    let (lo, by, k) = (p.f("black") / 100., p.i("by"), p.f("boost") / 100.);
    let mut b = b;
    b.map(|_, _, q| {
        let m = if by == 1 { luma(q) } else { q[0].max(q[1]).max(q[2]) };
        let a = (((m - lo * q[3]) / (1. - lo).max(1e-3)) * k).clamp(0., 1.).min(q[3]);
        if a <= 1e-4 { return [0.; 4] }
        let f = if m > 1e-5 { ((m - lo * q[3]) / (1. - lo).max(1e-3) / m).max(0.) } else { 0. };
        [q[0] * f, q[1] * f, q[2] * f, a]
    });
    b
}
fn muzzle(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let b = canvas(b, cx);
    let s = b.scale;
    // Satu tembakan per putaran; nyalanya hanya beberapa milidetik.
    let rate = p.n("rate").max(0.01);
    let n = (lt * rate).floor();
    let age = ((lt - n / rate) / p.n("hold").max(0.005)) as f32;
    let base = if p.b("over") { b.clone() } else { b.like() };
    if lt < 0. || age >= 1. { return base }
    let id = hash(p.n("seed") as u64 ^ (n as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let r = |k: u64| rnd(id, k) as f32;
    let (c, len, wd) = (b.to_px(p.v2("center")), p.f("length") * s * (0.75 + 0.5 * r(1)), p.f("width") * s * (0.8 + 0.4 * r(2)));
    let (sn, cs) = (p.f("angle").to_radians() + (r(3) - 0.5) * 0.12).sin_cos();
    let (c1, c2, br) = (rgb(p.c("c1")), rgb(p.c("c2")), p.f("bright") / 100. * (1. - age * age));
    let petals = p.i("petals").min(8);
    let sd = (id & 0xFFFF) as u32;
    let mut o = base;
    if len > 0.5 && wd > 0.2 {
        o.map(|x, y, q| {
            let (dx, dy) = (x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]);
            let (u, v) = ((dx * sn - dy * cs) / len, (dx * cs + dy * sn) / wd);
            if u.abs() > 1.6 || dx.hypot(dy) > len * 1.7 + wd * 3. { return q }
            // Lidah utama: melebar di tengah lalu meruncing, tepinya terkoyak derau.
            let t = fbm(u * 5., v * 2.5, age * 2., 4, sd) * 0.55;
            let body = |u: f32, v: f32| if u <= -0.02 { 0. } else { let w = (u.max(0.).powf(0.45) * (1. - u).max(0.).powf(0.8)) * 1.9; (1. - v.abs() / (w + 0.02) + t).clamp(0., 1.) * smooth(1.05, 0.75, u + t * 0.3) };
            let mut k = body(u, v);
            // Percikan samping dari rem moncong.
            for i in 0..petals {
                let a = (if i % 2 == 0 { 1. } else { -1. }) * (0.7 + 0.45 * (i / 2) as f32 + 0.3 * r(10 + i as u64));
                let (sa, ca) = a.sin_cos();
                let (px, py) = (dx * sn - dy * cs, dx * cs + dy * sn);
                let l = len * (0.35 + 0.25 * r(20 + i as u64));
                k = k.max(body((px * ca + py * sa) / l, (py * ca - px * sa) / (wd * 0.5)) * 0.9);
            }
            let d = dx.hypot(dy);
            let halo = (-d * d / (len * 0.5).powi(2)).exp() * 0.35 + (-d * d / (wd * 0.8).powi(2)).exp() * 0.9;
            let hot = smooth(0.25, 0.85, k);
            light(q, std::array::from_fn(|i| (lerp(c2[i], c1[i], hot) * k.powf(0.8) * 1.5 + lerp(c2[i], c1[i], 0.4) * halo) * br))
        });
    }
    let m = p.i("sparks").min(400);
    let v: Vec<_> = (0..m).map(|i| {
        let q = |k: u64| rnd(id, 100 + i as u64 * 4 + k) as f32;
        let a = (q(0) - 0.5) * 0.9 * (0.3 + q(1));
        let (sa, ca) = a.sin_cos();
        let (fx, fy) = (sn * ca + cs * sa, -cs * ca + sn * sa);
        let d = len * (0.4 + 1.3 * q(2)) * (0.45 + 0.55 * age);
        let l = len * 0.08 * (0.5 + q(3));
        let k = br.min(1.) * (1. - age) * q(1);
        ([c[0] + fx * d, c[1] + fy * d], [c[0] + fx * (d + l), c[1] + fy * (d + l)], (1.2 * s).max(0.4), [c1[0] * k, c1[1] * k, c1[2] * k, k])
    }).collect();
    if !v.is_empty() { lines(&mut o, &v, true) }
    o
}
