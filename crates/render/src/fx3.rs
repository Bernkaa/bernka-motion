//! Efek kreatif: cahaya, retro, glitch, kabur berkedalaman, lengkungan waktu, dan pembangkit pola.
use crate::buf::*;
use crate::fx::{at_time, draw_sprites, other, pad_for, rot2, Ctx, Sprite};
use crate::{vector, Buf};
use bm_core::eval::Params;
use bm_core::noise::{hash, noise1, noise3, rnd};
use bm_core::Value;
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex};

pub(crate) fn add(a: Px, b: Px) -> Px {
    std::array::from_fn(|c| a[c] + b[c])
}
/// Layar: menambah cahaya tanpa terpotong mendadak; alpha ikut tumbuh seperti cahaya nyata.
pub(crate) fn light(q: Px, l: [f32; 3]) -> Px {
    let v: [f32; 3] = std::array::from_fn(|c| { let (a, b) = (q[c].max(0.), l[c].max(0.)); if a < 1. { a + b - a * b.min(1.) } else { a } });
    let m = v[0].max(v[1]).max(v[2]);
    [v[0], v[1], v[2], q[3].max(m.min(1.))]
}
pub(crate) fn fbm(x: f32, y: f32, z: f32, oct: i32, seed: u32) -> f32 {
    let (mut s, mut a, mut f, mut w) = (0., 1., 1., 0.);
    for i in 0..oct.clamp(1, 10) {
        s += noise3(x * f, y * f, z + i as f32 * 7.3, seed.wrapping_add(i as u32)) * a;
        w += a;
        a *= 0.5;
        f *= 2.03;
    }
    s / w
}
/// Nomor undian: tetap selama satu selang, berganti `rate` kali per detik. Dihitung dari waktu layer.
pub(crate) fn tick(lt: f64, rate: f64) -> u64 {
    if rate <= 0. { 0 } else { (lt * rate + 1e-4).floor().max(0.) as u64 }
}

pub fn time_dependent(k: &str) -> bool {
    matches!(k, "fx.energy" | "fx.blockglitch" | "fx.twitch" | "fx.film" | "fx.match" | "fx.deflicker" | "fx.lens" | "fx.vmblur" | "fx.heat" | "fx.slit" | "fx.nodes" | "fx.wavelines" | "fx.nebula" | "fx.slime" | "fx.form" | "fx.loop" | "fx.dither" | "fx.pixelsort" | "fx.freegrad")
}
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let lt = cx.layer.local(cx.t);
    match p.group.kind.as_str() {
        "fx.deepglow" => deepglow(b, p),
        "fx.pixelsort" => pixelsort(b, p, lt),
        "fx.dither" => dither(b, p, lt),
        "fx.lowpoly" => lowpoly(b, p),
        "fx.quadmosaic" => quadmosaic(b, p),
        "fx.contour" => contour(b, p),
        "fx.energy" => energy(b, p, cx, lt),
        "fx.blockglitch" => blockglitch(b, p, lt),
        "fx.twitch" => twitch(b, p, cx, lt),
        "fx.film" => film(b, p, lt),
        "fx.clarity" => clarity(b, p),
        "fx.lumacolor" => lumacolor(b, p),
        "fx.match" => colormatch(b, p, cx),
        "fx.deflicker" => deflicker(b, p, cx),
        "fx.lens" => lens(b, p, cx),
        "fx.vmblur" => vmblur(b, p, cx),
        "fx.splitblur" => splitblur(b, p),
        "fx.heat" => heat(b, p, cx, lt),
        "fx.slit" => slit(b, p, cx),
        "fx.pixstretch" => pixstretch(b, p),
        "fx.bend" => bend(b, p),
        "fx.cylinder" => cylinder(b, p, cx),
        "fx.slice" => slice(b, p),
        "fx.nodes" => nodes(b, p, cx, lt),
        "fx.wavelines" => wavelines(b, p, cx, lt),
        "fx.nebula" => nebula(b, p, lt),
        "fx.slime" => slime(b, p, cx, lt),
        "fx.form" => form(b, p, cx, lt),
        "fx.freegrad" => freegrad(b, p, lt),
        "fx.chart" => chart(b, p, cx),
        "fx.motiontrans" => motiontrans(b, p, cx),
        "fx.loop" => seamless(b, p, cx),
        "fx.colorrange" => colorrange(b, p),
        "fx.softshadow" => softshadow(b, p),
        _ => crate::fx4::apply(b, p, cx),
    }
}

// ---------- Cahaya ----------
fn deepglow(b: Buf, p: &Params) -> Buf {
    let (r, k, th, fall) = (p.f("radius") * b.scale, p.f("intensity"), p.f("threshold") / 100., p.f("falloff").max(0.05));
    if k <= 0. || r < 0.5 { return b }
    let (ch, tint, c) = (p.f("chroma") / 100., p.b("tint"), p.c("color"));
    let b = b.pad(pad_for(r * 1.6));
    // Dihitung di ruang linear: kabur berlapis meniru peluruhan cahaya yang tajam di pusat dan panjang di tepi.
    let mut src = b.clone();
    src.map(|_, _, q| {
        let l = luma(q);
        let g = smooth(th - 0.12, th + 0.12, l);
        [q[0].max(0.).powf(2.2) * g, q[1].max(0.).powf(2.2) * g, q[2].max(0.).powf(2.2) * g, q[3] * g]
    });
    let mut mips = vec![src];
    const N: usize = 7;
    let (mut acc, mut w) = (b.like(), 0.);
    for i in 0..N {
        let u = i as f32 / (N - 1) as f32;
        let s = r * 0.5f32.powi((N - 1 - i) as i32) * 0.5;
        let wt = (0.03 + 1. - u).powf(fall * 1.6);
        w += wt;
        // Panjang gelombang panjang menyebar lebih jauh.
        let shift = [1. + ch * (u - 0.35), 1., 1. - ch * (u - 0.35)].map(|v| v.max(0.) * wt);
        // Kabur lebar dihitung di resolusi kecil: hasilnya halus, jadi tidak ada detail yang hilang.
        let lv = if s > 6. { ((s / 6.).log2().floor() as usize + 1).min(5) } else { 0 };
        while mips.len() <= lv && mips[mips.len() - 1].w > 16 && mips[mips.len() - 1].h > 16 { let h = mips[mips.len() - 1].half(); mips.push(h) }
        let lv = lv.min(mips.len() - 1);
        let d = 1. / (1 << lv) as f32;
        let g = if s > 0.3 { gauss(&mips[lv], s * d, s * d, false) } else { mips[0].clone() };
        if lv == 0 { acc.px.par_iter_mut().zip(&g.px).for_each(|(a, g)| for c in 0..3 { a[c] += g[c] * shift[c] }) } else {
            acc.map(|x, y, mut a| { let q = g.sample((x as f32 + 0.5) * d, (y as f32 + 0.5) * d); for c in 0..3 { a[c] += q[c] * shift[c] } a })
        }
    }
    let k = k * 3. / w;
    let mut o = b;
    let ow = o.w;
    o.map(|x, y, q| {
        let g = acc.px[y * ow + x];
        let mut l = [g[0] * k, g[1] * k, g[2] * k];
        if tint { let m = 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2]; l = [c[0] * m, c[1] * m, c[2] * m] }
        light(q, l.map(|v| (1. - (-v).exp()).max(0.).powf(1. / 2.2)))
    });
    o
}
fn softshadow(b: Buf, p: &Params) -> Buf {
    let (len, soft, op, c) = (p.f("length") * b.scale, p.f("soft") / 100., p.f("opacity") / 100., p.c("color"));
    let (sn, cs) = p.f("angle").to_radians().sin_cos();
    let (dx, dy) = (sn, -cs);
    if op <= 0. { return b }
    let b = b.pad(pad_for(len * (1. + soft) + 2.));
    let mut sh = vec![0f32; b.px.len()];
    // Bayangan makin jauh makin kabur dan pudar, seperti cahaya dari sumber yang punya luas.
    const N: usize = 14;
    for i in 0..N {
        let u = i as f32 / (N - 1) as f32;
        let (d, s) = (len * u, len * soft * u * 0.35 + 0.01);
        let g = if s > 0.4 { gauss(&b, s, s, false) } else { b.clone() };
        let k = (1. - u).powf(1.3) * 0.9 + 0.1 * (1. - u);
        let w = b.w;
        sh.par_iter_mut().enumerate().for_each(|(j, v)| { let (x, y) = ((j % w) as f32 + 0.5, (j / w) as f32 + 0.5); *v = v.max(g.sample(x - dx * d, y - dy * d)[3] * k) });
    }
    let mut o = b;
    let w = o.w;
    o.map(|x, y, q| over(q, premul([c[0], c[1], c[2], 1.], sh[y * w + x] * op)));
    o
}
fn energy(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    let (core, glow, k) = (p.f("core") * s, p.f("glow") * s, p.f("intensity"));
    let (a, z) = (p.n("start") / 100., p.n("end") / 100.);
    let fl = 1. - p.f("flicker") / 100. * (0.5 + 0.5 * noise1(lt * p.n("speed") * 8., 91) as f32).clamp(0., 1.);
    let (dist, dsz, ev) = (p.f("distort") * s, (p.f("dsize") * s).max(1.), (lt * p.n("speed")) as f32);
    let b = b.pad(pad_for(core + glow * 2. + dist));
    // Garis inti: mask layer bila ada, atau tepi alpha (teks, shape, gambar terpotong).
    let mut paths = vec![];
    for g in cx.layer.masks().filter(|g| g.enabled) {
        if let Value::Path(x) = (Params { group: g, ..*p }).get("path") { if x.pts.len() > 1 { paths.push(x) } }
    }
    let line: Vec<f32> = if p.i("source") == 1 && !paths.is_empty() {
        let v = if a > 0. || z < 1. { vector::trim(&paths, a.min(z), z, p.n("offset") / 360., false) } else { paths };
        vector::to_skia(&v).and_then(|q| crate::fx2::ink(&b, &q, (core / s).max(0.3), crate::fx2::mask_offset(cx))).map_or_else(|| vec![0.; b.px.len()], |m| m.px.iter().map(|q| q[3]).collect())
    } else {
        let r = core.max(1.) * 0.5;
        let g = gauss(&b, r, r, false);
        b.px.iter().zip(&g.px).map(|(_, g)| (1. - (g[3] * 2. - 1.).abs()).max(0.).powf(1.5)).collect()
    };
    let mut m = b.like();
    let (w, sd) = (m.w, p.n("seed") as u32);
    let mut src = b.like();
    src.px.iter_mut().zip(&line).for_each(|(q, l)| *q = [*l; 4]);
    m.map(|x, y, _| {
        let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
        if dist < 0.05 { return src.px[y * w + x] }
        let (u, v) = ((fx + b.ox as f32) / dsz, (fy + b.oy as f32) / dsz);
        src.sample(fx + fbm(u, v, ev, 3, sd) * dist, fy + fbm(u + 31.7, v, ev, 3, sd + 9) * dist)
    });
    let g: Vec<Buf> = [0.12, 0.35, 1.].iter().map(|k| gauss(&m, (glow * k * 0.5).max(0.01), (glow * k * 0.5).max(0.01), false)).collect();
    let (c, only, white) = (p.c("color"), p.b("only"), p.c("core_color"));
    let mut o = if only { b.like() } else { b };
    o.map(|x, y, q| {
        let i = y * w + x;
        let h = (g[0].px[i][0] * 2.2 + g[1].px[i][0] * 3.2 + g[2].px[i][0] * 6.) * k * fl;
        let e = m.px[i][0] * fl.max(0.4);
        let l: [f32; 3] = std::array::from_fn(|j| 1. - (-(c[j].powf(1.6) * h * 1.5)).exp() * (1. - (white[j] * e).min(1.)));
        light(q, l)
    });
    o
}

// ---------- Retro dan gaya ----------
fn pixelsort(b: Buf, p: &Params, lt: f64) -> Buf {
    let (lo, hi, vert, by, rev) = (p.f("low") / 100., p.f("high") / 100., p.i("dir") == 1, p.i("by"), p.b("reverse"));
    let (max, jit) = ((p.f("length") * b.scale).max(1.), p.f("random") / 100.);
    let sd = hash(p.n("seed") as u64 ^ tick(lt, p.n("speed")) << 20);
    let (off, step) = (if vert { b.ox } else { b.oy }, (b.scale * 2.).max(1.) as i32);
    let mut t = if vert { transpose(&b) } else { b };
    let key = |q: &Px| -> f32 {
        let u = unmul(*q);
        match by { 0 => luma(u), 1 => { let (mx, mn) = (u[0].max(u[1]).max(u[2]), u[0].min(u[1]).min(u[2])); if mx - mn < 1e-5 { 0. } else if mx == u[0] { ((u[1] - u[2]) / (mx - mn)).rem_euclid(6.) } else if mx == u[1] { 2. + (u[2] - u[0]) / (mx - mn) } else { 4. + (u[0] - u[1]) / (mx - mn) } } _ => u[0].max(u[1]).max(u[2]) - u[0].min(u[1]).min(u[2]) }
    };
    let w = t.w.max(1);
    t.px.par_chunks_mut(w).enumerate().for_each(|(y, r)| {
        // Baris berdekatan berbagi panjang acak supaya hasil di pratinjau kecil mirip render penuh.
        let row = (y as i32 + off).div_euclid(step) as u64;
        let len = (max * (1. - jit * rnd(sd, row) as f32)).max(1.) as usize;
        let mut i = 0;
        while i < r.len() {
            let ok = |q: &Px| q[3] > 0.02 && { let l = luma(unmul(*q)); l >= lo && l <= hi };
            if !ok(&r[i]) { i += 1; continue }
            let mut j = i;
            while j < r.len() && j - i < len && ok(&r[j]) { j += 1 }
            let mut v: Vec<(f32, Px)> = r[i..j].iter().map(|q| (key(q), *q)).collect();
            v.sort_by(|a, b| a.0.total_cmp(&b.0));
            if rev { v.reverse() }
            r[i..j].iter_mut().zip(v).for_each(|(a, b)| *a = b.1);
            i = j;
        }
    });
    if vert { transpose(&t) } else { t }
}
const PALS: [&[[u8; 3]]; 5] = [
    &[[15, 56, 15], [48, 98, 48], [139, 172, 15], [155, 188, 15]],
    &[[0, 0, 0], [85, 255, 255], [255, 85, 255], [255, 255, 255]],
    &[[0, 0, 0], [255, 255, 255], [136, 0, 0], [170, 255, 238], [204, 68, 204], [0, 204, 85], [0, 0, 170], [238, 238, 119], [221, 136, 85], [102, 68, 0], [255, 119, 119], [51, 51, 51], [119, 119, 119], [170, 255, 102], [0, 136, 255], [187, 187, 187]],
    &[[20, 12, 28], [68, 36, 52], [48, 52, 109], [78, 74, 78], [133, 76, 48], [52, 101, 36], [208, 70, 72], [117, 113, 97], [89, 125, 206], [210, 125, 44], [133, 149, 161], [109, 170, 44], [210, 170, 153], [109, 194, 202], [218, 212, 94], [222, 238, 214]],
    &[[43, 15, 84], [171, 31, 101], [255, 79, 105], [255, 129, 66], [255, 218, 69], [255, 247, 248]],
];
fn dither(b: Buf, p: &Params, lt: f64) -> Buf {
    let cell = (p.f("size") * b.scale).max(1.);
    let (ty, pal, lv, am) = (p.i("type"), p.i("palette"), p.f("levels").round().max(2.), p.f("amount") / 100.);
    let (w, h) = (((b.w as f32 / cell).ceil() as usize).max(1), ((b.h as f32 / cell).ceil() as usize).max(1));
    // Gambar diperkecil dulu: satu sel satu warna.
    let mut s = Buf::new(w, h, 1.);
    s.map(|x, y, _| {
        let n = (cell as i32).clamp(1, 6);
        let mut a = [0f32; 4];
        for i in 0..n * n { a = add(a, b.sample((x as f32 + ((i % n) as f32 + 0.5) / n as f32) * cell, (y as f32 + ((i / n) as f32 + 0.5) / n as f32) * cell)) }
        mul(a, 1. / (n * n) as f32)
    });
    let (dk, lt_c) = (p.c("dark"), p.c("light"));
    let table: Vec<[f32; 3]> = match pal { 0 => vec![], 1 => vec![[dk[0], dk[1], dk[2]], [lt_c[0], lt_c[1], lt_c[2]]], n => PALS[(n - 2).min(4)].iter().map(|c| c.map(|v| v as f32 / 255.)).collect() };
    let near = |c: [f32; 3]| -> [f32; 3] {
        if pal == 0 { return c.map(|v| (v.clamp(0., 1.) * (lv - 1.)).round() / (lv - 1.)) }
        if pal == 1 { return table[(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2] >= 0.5) as usize] }
        *table.iter().min_by(|a, b| { let d = |t: &[f32; 3]| (t[0] - c[0]).powi(2) * 0.3 + (t[1] - c[1]).powi(2) * 0.59 + (t[2] - c[2]).powi(2) * 0.11; d(a).total_cmp(&d(b)) }).unwrap()
    };
    let spread = if pal == 0 { 1. / (lv - 1.) } else if pal == 1 { 1. } else { 0.45 } * am;
    let bayer = |x: usize, y: usize, n: u32| -> f32 { let (mut v, mut x, mut y) = (0u32, x as u32, y as u32); for _ in 0..n { v = v * 4 + [[0, 2], [3, 1]][(y & 1) as usize][(x & 1) as usize]; x >>= 1; y >>= 1 } (v as f32 + 0.5) / 4f32.powi(n as i32) - 0.5 };
    let sd = tick(lt, p.n("speed"));
    if ty <= 3 {
        s.map(|x, y, q| {
            if q[3] < 0.5 { return [0.; 4] }
            let u = unmul(q);
            let d = match ty { 0 => bayer(x, y, 1), 1 => bayer(x, y, 2), 2 => bayer(x, y, 3), _ => rnd(sd ^ 77, (y * w + x) as u64) as f32 - 0.5 } * spread;
            let c = near([u[0] + d, u[1] + d, u[2] + d]);
            [c[0], c[1], c[2], 1.]
        });
    } else {
        // Difusi galat: sisa pembulatan diteruskan ke tetangga yang belum dihitung.
        let ker: &[(i32, i32, f32)] = if ty == 4 { &[(1, 0, 7. / 16.), (-1, 1, 3. / 16.), (0, 1, 5. / 16.), (1, 1, 1. / 16.)] } else { &[(1, 0, 0.125), (2, 0, 0.125), (-1, 1, 0.125), (0, 1, 0.125), (1, 1, 0.125), (0, 2, 0.125)] };
        let mut e: Vec<[f32; 3]> = vec![[0.; 3]; w * h];
        for y in 0..h { for x in 0..w {
            let i = y * w + x;
            if s.px[i][3] < 0.5 { s.px[i] = [0.; 4]; continue }
            let u = unmul(s.px[i]);
            let c: [f32; 3] = std::array::from_fn(|k| u[k] + e[i][k] * am);
            let n = near(c);
            s.px[i] = [n[0], n[1], n[2], 1.];
            for (dx, dy, f) in ker {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if nx < 0 || nx >= w as i32 || ny >= h as i32 { continue }
                for k in 0..3 { e[ny as usize * w + nx as usize][k] += (c[k] - n[k]).clamp(-1., 1.) * f }
            }
        } }
    }
    b.gen(|x, y| s.clamped((x / cell) as i32, (y / cell) as i32))
}
fn lowpoly(b: Buf, p: &Params) -> Buf {
    let (cell, att, line, lc) = ((p.f("size") * b.scale).max(3.), p.f("edge") / 100., p.f("line") * b.scale, p.c("line_color"));
    let sd = p.n("seed") as u64;
    let (nx, ny) = ((b.w as f32 / cell).ceil() as i32 + 2, (b.h as f32 / cell).ceil() as i32 + 2);
    let lum = |x: f32, y: f32| luma(b.clamped(x as i32, y as i32));
    let grad = |x: f32, y: f32| { let d = (cell * 0.08).max(1.); (lum(x + d, y) - lum(x - d, y)).abs() + (lum(x, y + d) - lum(x, y - d)).abs() };
    // Titik ditarik ke tepi terkuat di sekitarnya supaya segitiga mengikuti bentuk gambar.
    let pt: Vec<[f32; 2]> = (0..nx * ny).into_par_iter().map(|i| {
        let (gx, gy) = ((i % nx) as f32 - 0.5, (i / nx) as f32 - 0.5);
        let base = [(gx + (rnd(sd, i as u64 * 2) as f32 - 0.5) * 0.8) * cell, (gy + (rnd(sd, i as u64 * 2 + 1) as f32 - 0.5) * 0.8) * cell];
        let mut best = (0.04, base);
        for k in 0..24u64 {
            let (a, r) = (k as f32 * 2.4, ((k as f32 + 0.5) / 24.).sqrt() * cell * 0.48);
            let q = [base[0] + a.cos() * r, base[1] + a.sin() * r];
            let g = grad(q[0], q[1]) * (1. - 0.4 * r / cell);
            if g > best.0 { best = (g, q) }
        }
        [lerp(base[0], best.1[0], att), lerp(base[1], best.1[1], att)]
    }).collect();
    let mut o = b.like();
    let (w, h) = (b.w as f32, b.h as f32);
    for j in 0..ny - 1 { for i in 0..nx - 1 {
        let q = [j * nx + i, j * nx + i + 1, (j + 1) * nx + i + 1, (j + 1) * nx + i].map(|k| pt[k as usize]);
        let alt = (i + j) % 2 == 0;
        for t in if alt { [[0, 1, 2], [0, 2, 3]] } else { [[0, 1, 3], [1, 2, 3]] } {
            let v = t.map(|k| q[k]);
            // Warna = rata-rata sepuluh titik di dalam segitiga.
            let mut c = [0f32; 4];
            for (u, w) in [(0.33, 0.33), (0.6, 0.2), (0.2, 0.6), (0.2, 0.2), (0.45, 0.45), (0.45, 0.1), (0.1, 0.45), (0.8, 0.1), (0.1, 0.8), (0.1, 0.1)] {
                let z = 1. - u - w;
                c = add(c, b.clamped((v[0][0] * u + v[1][0] * w + v[2][0] * z) as i32, (v[0][1] * u + v[1][1] * w + v[2][1] * z) as i32));
            }
            let c = mul(c, 0.1);
            let e = |a: [f32; 2], b: [f32; 2], x: f32, y: f32| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
            let ar = e(v[0], v[1], v[2][0], v[2][1]);
            if ar.abs() < 0.01 { continue }
            let len = [(v[1], v[2]), (v[2], v[0]), (v[0], v[1])].map(|(a, b)| (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-3));
            let (x0, x1) = (v.iter().map(|p| p[0]).fold(f32::MAX, f32::min).floor().clamp(0., w), v.iter().map(|p| p[0]).fold(f32::MIN, f32::max).ceil().clamp(0., w));
            let (y0, y1) = (v.iter().map(|p| p[1]).fold(f32::MAX, f32::min).floor().clamp(0., h), v.iter().map(|p| p[1]).fold(f32::MIN, f32::max).ceil().clamp(0., h));
            for y in y0 as usize..y1 as usize { for x in x0 as usize..x1 as usize {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let d = [e(v[1], v[2], fx, fy), e(v[2], v[0], fx, fy), e(v[0], v[1], fx, fy)].map(|k| k * ar.signum());
                // Sedikit tumpang tindih menutup celah di antara segitiga.
                if d.iter().zip(&len).any(|(d, l)| *d < -0.01 * l) { continue }
                let mut c = c;
                if line > 0. { let m = d.iter().zip(&len).map(|(d, l)| d / l).fold(f32::MAX, f32::min); c = over(premul([lc[0], lc[1], lc[2], 1.], (line * 0.5 - m + 0.5).clamp(0., 1.) * c[3]), c) }
                o.px[y * b.w + x] = c;
            } }
        }
    } }
    // Siluet mengikuti alpha sumber.
    let ow = o.w;
    o.map(|x, y, q| { let (u, a) = (unmul(q), b.px[y * ow + x][3]); [u[0] * a, u[1] * a, u[2] * a, a] });
    o
}
fn quadmosaic(b: Buf, p: &Params) -> Buf {
    let (big, small, det, gap) = ((p.f("max") * b.scale).max(2.), (p.f("min") * b.scale).max(1.), p.f("detail") / 100., p.f("gap") * b.scale);
    let (gc, round) = (p.c("gap_color"), p.b("round"));
    // Jumlah kumulatif membuat rata-rata dan ragam kotak apa pun murah dihitung.
    let (w, h) = (b.w + 1, b.h + 1);
    let mut sum = vec![[0f64; 5]; w * h];
    for y in 0..b.h { let mut r = [0f64; 5]; for x in 0..b.w {
        let q = b.px[y * b.w + x];
        for c in 0..4 { r[c] += q[c] as f64 }
        r[4] += (luma(q) as f64).powi(2);
        sum[(y + 1) * w + x + 1] = std::array::from_fn(|c| sum[y * w + x + 1][c] + r[c]);
    } }
    let area = |x0: usize, y0: usize, x1: usize, y1: usize| -> ([f64; 5], f64) { let n = ((x1 - x0) * (y1 - y0)).max(1) as f64; (std::array::from_fn(|c| (sum[y1 * w + x1][c] - sum[y0 * w + x1][c] - sum[y1 * w + x0][c] + sum[y0 * w + x0][c]) / n), n) };
    let th = (0.16 * (1. - det).powi(2) + 0.004) as f64;
    let mut stack = vec![];
    // Kisi menempel ke layer, bukan ke tepi buffer, supaya tidak bergeser antar frame.
    let start = |o: i32| -((o as f32).rem_euclid(big));
    let (mut y, x_s) = (start(b.oy), start(b.ox));
    while y < b.h as f32 { let mut x = x_s; while x < b.w as f32 { stack.push((x, y, big)); x += big } y += big }
    let mut o = b.like();
    while let Some((x, y, z)) = stack.pop() {
        let c = |v: f32, m: usize| (v.round().max(0.) as usize).min(m);
        let (x0, y0, x1, y1) = (c(x, b.w), c(y, b.h), c(x + z, b.w), c(y + z, b.h));
        if x1 <= x0 || y1 <= y0 { continue }
        let (m, _) = area(x0, y0, x1, y1);
        let l = 0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2];
        if (m[4] - l * l).max(0.).sqrt() > th && z * 0.5 >= small { let k = z / 2.; stack.extend([(x, y, k), (x + k, y, k), (x, y + k, k), (x + k, y + k, k)]); continue }
        let q = [m[0] as f32, m[1] as f32, m[2] as f32, m[3] as f32];
        let g = premul([gc[0], gc[1], gc[2], 1.], q[3]);
        for j in y0..y1 { for i in x0..x1 {
            let (dx, dy) = ((i as f32 + 0.5 - x - z / 2.).abs(), (j as f32 + 0.5 - y - z / 2.).abs());
            let k = if round { (z / 2. - gap / 2. - dx.hypot(dy) + 0.5).clamp(0., 1.) } else if gap > 0. { (z / 2. - gap / 2. - dx.max(dy) + 0.5).clamp(0., 1.) } else { 1. };
            o.px[j * b.w + i] = mix(g, q, k);
        } }
    }
    o
}
fn contour(b: Buf, p: &Params) -> Buf {
    let (n, th, sm, c, mode) = (p.f("count").max(1.), (p.f("width") * b.scale).max(0.3), p.f("smooth") * b.scale, p.c("color"), p.i("mode"));
    let g = if sm > 0.3 { gauss(&b, sm, sm, true) } else { b.clone() };
    let ph = p.f("phase") / 360.;
    let bg = p.c("back");
    let mut o = b;
    let l = |x: i32, y: i32| luma(g.clamped(x, y)) * n + ph;
    o.map(|x, y, q| {
        let (x, y) = (x as i32, y as i32);
        let v = l(x, y);
        let gr = ((l(x + 1, y) - l(x - 1, y)) * 0.5).hypot((l(x, y + 1) - l(x, y - 1)) * 0.5);
        // Jarak piksel ke garis ketinggian terdekat; bidang datar tidak punya garis.
        let d = (v - v.round()).abs() / gr.max(1e-4);
        let k = (th * 0.5 - d + 0.5).clamp(0., 1.) * smooth(0.002, 0.01, gr);
        let u = unmul(q);
        let ink = if mode == 2 { [u[0], u[1], u[2], 1.] } else { [c[0], c[1], c[2], 1.] };
        let base = if mode == 1 { q } else { premul([bg[0], bg[1], bg[2], 1.], q[3]) };
        over(premul(ink, k * q[3]), base)
    });
    o
}

// ---------- Glitch ----------
fn blockglitch(b: Buf, p: &Params, lt: f64) -> Buf {
    let s = b.scale;
    let (am, bw, bh, off, smear, split) = (p.f("amount") / 100., (p.f("w") * s).max(2.), (p.f("h") * s).max(2.), p.f("offset") * s, p.f("smear") / 100., p.f("split") * s);
    let sd = hash(p.n("seed") as u64 * 7919 ^ tick(lt, p.n("speed")));
    if am <= 0. { return b }
    b.gen(|x, y| {
        let (gx, gy) = (x + b.ox as f32, y + b.oy as f32);
        let mut u = [x, y];
        let mut sp = 0.;
        // Tiga ukuran blok: besar jarang, kecil sering.
        for (lv, z) in [2.7f32, 1., 0.37].iter().enumerate() {
            let (i, j) = ((gx / (bw * z)).floor() as i64, (gy / (bh * z)).floor() as i64);
            let id = hash(sd ^ (i as u64).wrapping_mul(0x9E37) ^ (j as u64).wrapping_mul(0xC2B2_AE35) ^ (lv as u64) << 50);
            if rnd(id, 1) as f32 > am * [0.18, 0.28, 0.22][lv] { continue }
            u[0] += (rnd(id, 2) as f32 - 0.5) * 2. * off;
            u[1] += (rnd(id, 3) as f32 - 0.5) * off * 0.4;
            if (rnd(id, 4) as f32) < smear { u[0] = (gx / (bw * z)).floor() * bw * z - b.ox as f32 + rnd(id, 5) as f32 * 4. }
            sp += (rnd(id, 6) as f32 - 0.5) * 2. * split;
        }
        if u == [x, y] && sp == 0. { return b.get(x as i32, y as i32) }
        let (r, g, l) = (b.sample_clamp(u[0] + sp, u[1]), b.sample_clamp(u[0], u[1]), b.sample_clamp(u[0] - sp, u[1]));
        [r[0], g[1], l[2], g[3].max(r[3]).max(l[3])]
    })
}
/// Keadaan keenam operator Twitch pada satu saat; dipakai CPU dan GPU.
pub(crate) struct Jolt {
    pub d: [f32; 2],
    pub zoom: f32,
    pub rot: f32,
    pub blur: [f32; 2],
    pub light: f32,
    pub split: f32,
    pub tint: [f32; 3],
    pub slip: f64,
    /// Titik jangkar skala sebagai pecahan ukuran layer dari tengah.
    pub anchor: [f32; 2],
    pub mb: [f32; 2],
}
impl Jolt {
    pub fn calm(&self) -> bool {
        self.d == [0.; 2] && self.zoom == 1. && self.rot == 0. && self.blur == [0.; 2] && self.light == 1. && self.split == 0. && self.tint == [1.; 3] && self.slip == 0.
    }
    /// Bisa digambar kernel GPU sederhana.
    #[cfg(feature = "gpu")]
    pub fn plain(&self, p: &Params) -> bool {
        self.slip == 0. && self.mb == [0.; 2] && self.anchor == [0.; 2] && p.i("border") == 0 && p.i("blur_mode") == 0 && p.f("blur_op") >= 100.
    }
}
/// Hentakan otomatis sepanjang `len` detik sebagai (waktu, lama): dipakai untuk mengubahnya menjadi keyframe.
pub fn twitches(p: &Params, len: f64) -> Vec<(f64, f64)> {
    let (sp, sd, ch) = (p.n("speed").max(0.01), p.n("seed") as u64, p.f("chance") / 100.);
    let dec = (p.f("attack").clamp(0., 0.95) + p.f("decay").clamp(0.05, 1.)).min(1.) as f64;
    (0..((len * sp).ceil() as i64).min(4000)).filter(|i| (rnd(hash(sd ^ (*i as u64).wrapping_mul(0x1234_5677)), 0) as f32) < ch).map(|i| (i as f64 / sp, dec / sp)).collect()
}
pub(crate) fn jolt(p: &Params, cx: &Ctx, lt: f64, s: f32) -> Jolt {
    let (am, sp, sd) = (p.f("amount") / 100., p.n("speed").max(0.01), p.n("seed") as u64);
    let beat = if p.i("trigger") == 1 { Some(crate::fx4::beat(cx)) } else { None };
    // Manual: tiap keyframe bernilai di atas nol adalah satu hentakan, dengan undian menurut waktunya.
    let hand = (p.i("trigger") == 2).then(|| (p.group.prop("pulse").map_or(0, |q| q.keys.iter().filter(|k| k.t <= lt + 1e-6 && k.v.num() > 0.).map(|k| (k.t * 1000.).round() as i64).next_back().unwrap_or(0)), { let early = p.group.prop("pulse").is_some_and(|q| q.keys.first().is_some_and(|k| k.t > lt + 1e-6)); if early { 0. } else { p.f("pulse") / 100. } }));
    let (att, dec) = (p.f("attack").clamp(0., 0.95), p.f("decay").clamp(0.05, 1.));
    // Tiap operator punya jam dan undian sendiri; bila kecepatan dan benihnya sama, semuanya serempak.
    let op = |k: &str| -> Option<(u64, f32)> {
        if !p.b(&format!("on_{k}")) { return None }
        if let Some((i, e)) = hand {
            let sd = sd ^ (p.n(&format!("seed_{k}")) as u64).wrapping_mul(0x9E37_79B9);
            return (e * am > 1e-3).then(|| (hash(sd ^ (i as u64).wrapping_mul(0x1234_5677)), e * am));
        }
        let v = p.n(&format!("speed_{k}")).max(1.) / 100. * sp;
        // Hentakan mengikuti waktu, atau tepat di marker komposisi (misalnya dari Mark Music Beats).
        let (i, u) = match beat { Some(None) => return None, Some(Some((i, d))) => (i as i64, (d * v) as f32), None => { let i = (lt * v).floor() as i64; (i, (lt * v - i as f64) as f32) } };
        let sd = sd ^ (p.n(&format!("seed_{k}")) as u64).wrapping_mul(0x9E37_79B9);
        let id = hash(sd ^ (i as u64).wrapping_mul(0x1234_5677));
        if (rnd(id, 0) as f32) >= p.f("chance") / 100. { return None }
        // Tiap hentakan naik lalu mereda sebelum yang berikutnya.
        let e = if u < att { smooth(0., 1., u / att) } else { (1. - (u - att) / dec).max(0.).powi(2) } * am;
        (e > 1e-3).then_some((id, e))
    };
    let mut j = Jolt { d: [0.; 2], zoom: 1., rot: 0., blur: [0.; 2], light: 1., split: 0., tint: [1.; 3], slip: 0., anchor: [0.; 2], mb: [0.; 2] };
    let r = |id: u64, k: u64| rnd(id, k) as f32 * 2. - 1.;
    if let Some((id, e)) = op("slide") {
        let (ax, z) = (p.i("axis"), p.f("slide") * s * e);
        // Kecenderungan menarik undian ke satu sisi tanpa menghilangkan acaknya.
        let t = |v: f32, k: &str| { let t = p.f(k) / 100.; v * (1. - t.abs()) + v.abs() * t };
        j.d = [if ax == 2 { 0. } else { t(r(id, 1), "tend_x") * z }, if ax == 1 { 0. } else { t(r(id, 2), "tend_y") * z }];
        j.split = r(id, 7) * p.f("split") * s * e;
        j.mb[0] = p.f("mb_slide") / 100.;
    }
    if let Some((id, e)) = op("scale") {
        let k = rnd(id, 3) as f32 * p.f("zoom") / 100. * e;
        j.zoom = match p.i("zoom_dir") { 0 => 1. + k, 1 => 1. / (1. + k), _ => if r(id, 11) > 0. { 1. + k } else { 1. / (1. + k) } };
        j.rot = r(id, 4) * p.f("rotate").to_radians() * e;
        let a = p.f("anchor") / 100.;
        j.anchor = [r(id, 12) * a * 0.5, r(id, 13) * a * 0.5];
        j.mb[1] = p.f("mb_scale") / 100.;
    }
    if let Some((id, e)) = op("blur") {
        let v = p.f("blur") * s * e * rnd(id, 5) as f32;
        j.blur = match p.i("blur_dir") { 0 => [v, v * 0.3], 1 => [v * 0.3, v], _ => [v, v] };
        if v <= 0.3 { j.blur = [0.; 2] }
    }
    if let Some((id, e)) = op("light") { let v = r(id, 6); let v = match p.i("light_dir") { 1 => v.abs(), 2 => -v.abs(), _ => v }; j.light = (1. + v * p.f("light") / 100. * e).max(0.) }
    if let Some((id, e)) = op("color") {
        let t = p.f("tint") / 100. * e;
        if t > 0. { let c = p.c("tint_color"); j.tint = std::array::from_fn(|k| if p.i("color_mode") == 1 { lerp(1., c[k] * 1.4, t.min(1.)) } else { 1. + t * (rnd(id, 9 + k as u64) as f32 * 1.6 - 0.8) }) }
    }
    if let Some((id, e)) = op("time") { let v = p.n("slip"); if v > 0. && e > 0.05 { let q = rnd(id, 8) * 2. - 1.; j.slip = match p.i("time_dir") { 1 => q.abs(), 2 => -q.abs(), _ => q } * v } }
    j
}
fn twitch(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    let j = jolt(p, cx, lt, s);
    if j.calm() { return b }
    let b = if j.slip != 0. { crate::fx::at_time(cx, cx.t + j.slip, s).unwrap_or(b) } else { b };
    let [dx, dy] = j.d;
    let (z, a, ca, edge) = (j.zoom, j.rot, j.split, p.i("border"));
    let bl = j.blur[0].max(j.blur[1]);
    let m = if edge == 0 { pad_for(dx.abs().max(dy.abs()) * (1. + j.mb[0]) + ca.abs() + (z - 1.).max(0.) * b.w.max(b.h) as f32 * 0.5 * (1. + j.mb[1] + j.anchor[0].abs() + j.anchor[1].abs()) + bl) } else { 0 };
    let c = [b.w as f32 / 2. + m as f32, b.h as f32 / 2. + m as f32];
    let an = [c[0] + j.anchor[0] * b.w as f32, c[1] + j.anchor[1] * b.h as f32];
    let mut b = b.pad(m);
    if bl > 0. {
        let g = gauss(&b, j.blur[0], j.blur[1], edge > 0);
        let (k, md) = (p.f("blur_op") / 100., p.i("blur_mode"));
        if md == 0 && k >= 1. { b = g } else {
            let w = b.w;
            b.map(|x, y, q| { let v = g.px[y * w + x]; let t = match md { 0 => v, 1 => std::array::from_fn(|i| (q[i] + v[i]).min(1.)), 2 => std::array::from_fn(|i| q[i] + v[i] - q[i] * v[i]), _ => std::array::from_fn(|i| q[i].max(v[i])) }; mix(q, t, k) });
        }
    }
    let (w, h) = (b.w as f32, b.h as f32);
    let fold = |v: f32, n: f32| match edge { 1 => v.clamp(0.5, n - 0.5), 2 => { let q = v.rem_euclid(2. * n); (if q > n { 2. * n - q } else { q }).clamp(0.5, n - 0.5) } 3 => v.rem_euclid(n).clamp(0.5, n - 0.5), _ => v };
    let n = if j.mb[0] > 0. || j.mb[1] > 0. { 14 } else { 1 };
    b.gen(|x, y| {
        let mut o = [0f32; 4];
        for i in 0..n {
            let f = if n > 1 { i as f32 / (n - 1) as f32 - 0.5 } else { 0. };
            let (mx, z) = (1. + f * j.mb[0], 1. + (z - 1.) * (1. + f * j.mb[1]));
            let (u, v) = rot2(x - an[0] - dx * mx, y - an[1] - dy * mx, -a);
            let q = |o: f32| b.sample(fold(an[0] + u / z + o, w), fold(an[1] + v / z, h));
            let (r, g, l) = (q(ca), q(0.), q(-ca));
            let a = r[3].max(g[3]).max(l[3]);
            let v = [(r[0] * j.light * j.tint[0]).max(0.).min(a), (g[1] * j.light * j.tint[1]).max(0.).min(a), (l[2] * j.light * j.tint[2]).max(0.).min(a), a];
            for k in 0..4 { o[k] += v[k] / n as f32 }
        }
        o
    })
}

// ---------- Warna ----------
/// Tiap gaya: kontras, saturasi, warna bayangan, warna terang, pudar.
pub(crate) type Look = (f32, f32, [f32; 3], [f32; 3], f32);
pub(crate) const LOOKS: [Look; 24] = [
    (0.35, 1.12, [-0.01, 0.0, 0.025], [0.03, 0.012, -0.02], 0.02),
    (0.3, 0.92, [-0.03, 0.012, 0.03], [0.05, 0.02, -0.045], 0.01),
    (0.15, 0.85, [0.03, 0.01, 0.03], [0.03, 0.015, -0.03], 0.08),
    (0.55, 0.45, [-0.01, 0.0, 0.01], [0.01, 0.005, -0.01], 0.),
    (0.25, 1.05, [0.0, 0.02, 0.035], [-0.01, 0.015, 0.02], 0.015),
    (0.3, 1.2, [0.03, -0.01, 0.03], [0.06, 0.0, -0.02], 0.03),
    (0.4, 0., [0.0; 3], [0.0; 3], 0.02),
    // Blockbuster, Thriller, Desert, Arctic, Romance, Horror, Vintage 60s, Vintage 80s
    (0.5, 1.08, [-0.05, 0.015, 0.05], [0.08, 0.03, -0.07], 0.),
    (0.45, 0.7, [-0.02, 0.01, 0.02], [-0.015, 0.012, 0.0], 0.),
    (0.35, 0.95, [0.02, 0.0, -0.02], [0.09, 0.045, -0.06], 0.02),
    (0.3, 0.75, [0.0, 0.015, 0.045], [-0.03, 0.01, 0.06], 0.02),
    (0.1, 1.05, [0.04, 0.0, 0.025], [0.05, 0.015, 0.01], 0.05),
    (0.6, 0.55, [-0.01, 0.02, 0.0], [-0.02, 0.02, -0.03], 0.),
    (0.2, 0.9, [0.02, 0.015, 0.0], [0.05, 0.03, -0.05], 0.07),
    (0.25, 1.25, [0.03, -0.01, 0.05], [0.05, -0.01, 0.03], 0.05),
    // War, Sunrise, Matrix Green, Autumn, Deep Ocean, Cross Process, Clean Commercial, Sepia, Infrared Mono
    (0.5, 0.4, [0.0, 0.005, -0.005], [0.03, 0.02, -0.02], 0.02),
    (0.2, 1.15, [0.03, 0.0, 0.03], [0.1, 0.04, -0.04], 0.03),
    (0.4, 0.6, [-0.02, 0.035, -0.01], [-0.05, 0.05, -0.05], 0.),
    (0.3, 1.1, [0.015, 0.0, -0.015], [0.07, 0.015, -0.06], 0.02),
    (0.35, 0.9, [-0.03, 0.02, 0.06], [-0.06, 0.03, 0.05], 0.01),
    (0.45, 1.3, [-0.03, 0.0, 0.07], [0.05, 0.06, -0.1], 0.),
    (0.18, 1.12, [0.0, 0.0, 0.008], [0.01, 0.006, -0.004], 0.),
    (0.25, 0.08, [0.05, 0.02, -0.02], [0.09, 0.04, -0.07], 0.04),
    (0.75, 0., [0.0; 3], [0.02, 0.015, 0.0], 0.),
];
fn film(b: Buf, p: &Params, lt: f64) -> Buf {
    let k = p.f("strength") / 100.;
    let (con, sat, sh, hi, fade) = LOOKS[p.i("look").min(LOOKS.len() - 1)];
    let s = b.scale;
    let (hal, hr) = (p.f("halation") / 100., 9. * s);
    let halo = (hal > 0.).then(|| {
        let mut m = b.clone();
        m.map(|_, _, q| mul(q, smooth(0.7, 1., luma(q))));
        gauss(&m, hr, hr, true)
    });
    // Rangkaian lensa sebelum warna: aberasi, tepi kabur, difusi, goresan anamorfik, bocoran cahaya.
    let (ca, eb, dif, stk, lk) = (p.f("chroma") / 100., p.f("edge") / 100., p.f("diffusion") / 100., p.f("streak") / 100., p.f("leak") / 100.);
    let b = if ca > 0. { let (cx, cy) = (b.w as f32 / 2., b.h as f32 / 2.); b.gen(|x, y| { let (dx, dy) = ((x - cx) * ca * 0.02, (y - cy) * ca * 0.02); let q = b.sample_clamp(x, y); [b.sample_clamp(x + dx, y + dy)[0], q[1], b.sample_clamp(x - dx, y - dy)[2], q[3]] }) } else { b };
    let soft = (eb > 0.).then(|| gauss(&b, 9. * s * eb + 0.3, 9. * s * eb + 0.3, true));
    let mist = (dif > 0.).then(|| { let r = 26. * s; let mut m = b.clone(); m.map(|_, _, q| mul(q, 0.25 + 0.75 * smooth(0.3, 0.95, luma(q)))); gauss(&m, r, r, true) });
    let anam = (stk > 0.).then(|| { let mut m = b.clone(); m.map(|_, _, q| mul(q, smooth(0.8, 1., luma(q)))); gauss(&m, 170. * s, 1.6 * s, true) });
    let (expo, cont, satu) = (2f32.powf(p.f("exposure")), 1. + p.f("contrast") / 100., 1. + p.f("saturation") / 100.);
    let lc = [[1., 0.35, 0.08, 1.], [1., 0.65, 0.2, 1.], [0.9, 0.12, 0.3, 1.]];
    let lkm = (lk > 0.).then(|| crate::fx4::leak_map(lt as f32, 3, &lc));
    let (gr, gs, vg) = (p.f("grain") / 100. * 0.14, (p.f("grain_size") * s).max(0.5), p.f("vignette") / 100.);
    let f = tick(lt, 24.) as f32 * 13.37;
    let (cw, ch, w) = (b.w as f32 / 2., b.h as f32 / 2., b.w);
    let mut o = b;
    let (ox, oy) = (o.ox as f32, o.oy as f32);
    o.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let u = unmul(q);
        let mut c = [u[0], u[1], u[2]];
        let i = y * w + x;
        let (nx, ny) = ((x as f32 + 0.5 - cw) / cw, (y as f32 + 0.5 - ch) / ch);
        if let Some(h) = &soft { let g = unmul(h.px[i]); let k = smooth(0.45, 1.3, nx.hypot(ny)); for j in 0..3 { c[j] = lerp(c[j], g[j], k) } }
        for j in 0..3 { c[j] = (((c[j] * expo).max(0.) / 0.435).powf(cont)) * 0.435 }
        if satu != 1. { let l = luma([c[0], c[1], c[2], 1.]); for j in 0..3 { c[j] = (l + (c[j] - l) * satu).max(0.) } }
        if let Some(h) = &mist { let g = h.px[i]; for j in 0..3 { let v = g[j] * dif * 0.75; c[j] = c[j] + v - c[j].min(1.) * v } }
        if let Some(h) = &anam { let g = h.px[i]; let m = (g[0] + g[1] + g[2]) * stk * 1.4; for (c, t) in c.iter_mut().zip([0.35, 0.6, 1.]) { let v = 1. - (-m * t).exp(); *c = *c + v - c.min(1.) * v } }
        if lk > 0. { let g = lkm.as_ref().unwrap().at(nx * 0.5 + 0.5, ny * 0.5 + 0.5); for j in 0..3 { let v = 1. - (-g[j] * lk * 1.4).exp(); c[j] = c[j] + v - c[j].min(1.) * v } }
        if let Some(h) = &halo { let g = h.px[y * w + x]; for (c, m) in c.iter_mut().zip([1., 0.28, 0.08]) { let v = g[0].max(g[1]) * hal * m; *c = *c + v - *c * v } }
        let c0 = c;
        // Kurva S film: kaki lembut, bahu landai.
        c = c.map(|v| { let v = v.clamp(0., 1.2); let t = v.min(1.); lerp(v, t * t * (3. - 2. * t), con) });
        let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        for i in 0..3 { c[i] = l + (c[i] - l) * sat + sh[i] * (1. - l).powi(2) + hi[i] * l; c[i] = fade + c[i] * (1. - fade * 1.4) }
        for i in 0..3 { c[i] = lerp(c0[i], c[i], k) }
        if vg > 0. { let d = ((x as f32 - cw) / cw).hypot((y as f32 - ch) / ch); let v = 1. - vg * smooth(0.5, 1.5, d); c = c.map(|k| k * v) }
        if gr > 0. {
            let (gx, gy) = ((x as f32 + ox) / gs, (y as f32 + oy) / gs);
            let n = noise3(gx, gy, f, 5) * 0.7 + noise3(gx * 2.1, gy * 2.1, f, 9) * 0.5;
            // Bintik film paling terlihat di nada tengah.
            let m = gr * (0.35 + 2.6 * l.clamp(0., 1.) * (1. - l.clamp(0., 1.)));
            c = c.map(|v| v + n * m);
        }
        let c = c.map(|v| v.max(0.) * q[3]);
        [c[0], c[1], c[2], q[3]]
    });
    o
}
fn clarity(b: Buf, p: &Params) -> Buf {
    let (cl, tx, dz) = (p.f("clarity") / 100., p.f("texture") / 100., p.f("dehaze") / 100.);
    if cl == 0. && tx == 0. && dz == 0. { return b }
    let s = b.scale;
    let g = |r: f32| { let r = (r * s).max(0.3); gauss(&b, r, r, true) };
    let (wide, fine) = (g(p.f("radius")), g(2.));
    // Kabut = nilai kanal tergelap yang merata di sekitar; dikurangi lalu kontras dipulihkan.
    let mut dark = b.clone();
    if dz != 0. { dark.map(|_, _, q| { let u = unmul(q); let m = u[0].min(u[1]).min(u[2]) * q[3]; [m, m, m, q[3]] }); dark = gauss(&dark, 25. * s, 25. * s, true) }
    let w = b.w;
    let mut o = b;
    o.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let i = y * w + x;
        let (u, l) = (unmul(q), luma(unmul(q)));
        let mid = 1. - (2. * l.clamp(0., 1.) - 1.).powi(4);
        let d = (l - luma(unmul(wide.px[i]))) * cl * 1.1 * mid + (l - luma(unmul(fine.px[i]))) * tx * 1.6;
        let mut c = [u[0], u[1], u[2]];
        if dz != 0. { let t = (1. - dz * 0.9 * unmul(dark.px[i])[0]).clamp(0.12, 2.); c = c.map(|v| (v - 0.97) / t + 0.97); }
        let c = c.map(|v| (v + d).max(0.) * q[3]);
        [c[0], c[1], c[2], q[3]]
    });
    o
}
fn lumacolor(mut b: Buf, p: &Params) -> Buf {
    let (c, vib, gam, am) = (p.c("color"), p.f("vibrance") / 100., p.f("gamma").max(0.05), p.f("amount") / 100.);
    b.map_rgb(|v| {
        let l = (0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2]).clamp(0., 1.).powf(1. / gam);
        // Gelap menjenuh ke warna, terang mekar ke putih, seperti sumber cahaya berwarna.
        let k = std::array::from_fn::<f32, 3, _>(|i| { let q = c[i].max(0.001).powf(1. + vib * (1. - l) * 2.); let lit = q * l * (1. + vib); lit + (1. - lit).max(0.) * smooth(0.55, 1.05, l) * l });
        std::array::from_fn(|i| lerp(v[i], k[i].clamp(0., 1.), am))
    });
    b
}
/// Rata-rata dan simpangan warna di ruang lawan-warna, dihitung dari sampel merata.
fn stats(b: &Buf) -> Option<([f32; 3], [f32; 3])> {
    let st = (b.px.len() / 60_000).max(1);
    let (mut n, mut m, mut v) = (0f64, [0f64; 3], [0f64; 3]);
    for q in b.px.iter().step_by(st).filter(|q| q[3] > 0.5) {
        let o = opp(unmul(*q));
        n += 1.;
        for c in 0..3 { m[c] += o[c] as f64; v[c] += (o[c] as f64).powi(2) }
    }
    if n < 4. { return None }
    let m = m.map(|x| x / n);
    Some((m.map(|x| x as f32), std::array::from_fn(|c| (v[c] / n - m[c] * m[c]).max(0.).sqrt() as f32)))
}
fn opp(u: Px) -> [f32; 3] {
    let l = luma(u);
    [l, u[0] - l, u[2] - l]
}
fn from_opp(o: [f32; 3]) -> [f32; 3] {
    let (r, b) = (o[0] + o[1], o[0] + o[2]);
    [r, (o[0] - 0.2126 * r - 0.0722 * b) / 0.7152, b]
}
fn colormatch(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let Some(r) = other(cx, p, "layer", b.scale) else { return b };
    let (am, lu) = (p.f("amount") / 100., p.f("luma") / 100.);
    let (Some(a), Some(z)) = (stats(&b), stats(&r)) else { return b };
    let k: [f32; 3] = std::array::from_fn(|c| (z.1[c] / a.1[c].max(0.004)).clamp(0.35, 2.8));
    b.map_rgb(|v| {
        let o = opp([v[0], v[1], v[2], 1.]);
        let t = from_opp(std::array::from_fn(|c| { let m = (o[c] - a.0[c]) * k[c] + z.0[c]; if c == 0 { lerp(o[0], m, lu) } else { m } }));
        std::array::from_fn(|c| lerp(v[c], t[c], am))
    });
    b
}
fn deflicker(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (n, am) = (p.f("frames").round().clamp(1., 15.) as i32, p.f("amount") / 100.);
    let mean = |b: &Buf| -> Option<[f32; 3]> { let st = (b.px.len() / 20_000).max(1); let (mut k, mut m) = (0f32, [0f32; 3]); for q in b.px.iter().step_by(st) { k += q[3]; for c in 0..3 { m[c] += q[c] } } (k > 0.5).then(|| m.map(|v| (v / k).max(1e-4).ln())) };
    let Some(me) = mean(&b) else { return b };
    let (mut a, mut w) = (me, 1f32);
    let s = b.scale.min(0.25);
    for k in (-n..=n).filter(|k| *k != 0) {
        let t = cx.t + k as f64 / cx.comp.fps.max(1.);
        if !cx.layer.active(t) { continue }
        let Some(m) = at_time(cx, t, s).and_then(|e| mean(&e)) else { continue };
        let g = (-(k as f32 / n as f32).powi(2) * 1.5).exp();
        for c in 0..3 { a[c] += m[c] * g }
        w += g;
    }
    // Hanya penguatan per kanal: gerak dan detail tidak tersentuh.
    let k: [f32; 3] = std::array::from_fn(|c| ((a[c] / w - me[c]) * am).clamp(-1., 1.).exp());
    b.map(|_, _, q| [q[0] * k[0], q[1] * k[1], q[2] * k[2], q[3]]);
    b
}
fn colorrange(mut b: Buf, p: &Params) -> Buf {
    let (c, tol, soft, view, inv) = (p.c("color"), p.f("tolerance") / 100., p.f("soft") / 100. + 0.002, p.i("view"), p.b("invert"));
    let (rep, lw) = (p.c("replace"), 1. - p.f("ignore") / 100.);
    let t = opp(c);
    b.map(|_, _, q| {
        if q[3] <= 0. { return q }
        let u = unmul(q);
        let o = opp(u);
        // Kecerahan boleh diabaikan supaya bagian teduh dan terang dari warna yang sama ikut terpilih.
        let d = ((o[1] - t[1]).powi(2) + (o[2] - t[2]).powi(2) + ((o[0] - t[0]) * lw).powi(2)).sqrt();
        let mut m = 1. - smooth(tol, tol + soft, d);
        if inv { m = 1. - m }
        match view {
            0 => mul(q, m),
            1 => mul(q, 1. - m),
            2 => { let n = from_opp([o[0] + (luma(rep) - t[0]) * 0.6, opp(rep)[1], opp(rep)[2]]); let n = n.map(|v| v.clamp(0., 1.)); mix(q, [n[0] * q[3], n[1] * q[3], n[2] * q[3], q[3]], m) }
            3 => { let g = o[0]; mix([g * q[3], g * q[3], g * q[3], q[3]], q, m) }
            _ => [m * q[3], m * q[3], m * q[3], q[3]],
        }
    });
    b
}

// ---------- Kabur ----------
fn lens(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let (r, fo, rg) = ((p.f("radius") * s).min(90.), p.f("focus") / 100., p.f("range") / 100.);
    if r < 0.5 { return b }
    let (bl, rot, ring, hi, th) = (p.f("blades").round(), p.f("rotate").to_radians(), p.f("ring") / 100., p.f("bright"), p.f("threshold") / 100.);
    let d = other(cx, p, "depth", s);
    let inv = p.b("invert");
    let b = if d.is_none() { b.pad(pad_for(r) + 1) } else { b };
    let (w, h) = (b.w, b.h);
    // Jari-jari kabur tiap piksel dari jaraknya ke bidang fokus.
    let coc: Vec<f32> = match &d {
        None => vec![r; w * h],
        Some(d) => (0..w * h).into_par_iter().map(|i| { let k = d.scale / s; let q = d.sample_clamp(((i % w) as f32 + 0.5 + b.ox as f32) * k - d.ox as f32, ((i / w) as f32 + 0.5 + b.oy as f32) * k - d.oy as f32); let z = if inv { 1. - luma(q) } else { luma(q) }; ((z - fo).abs() - rg * 0.5).max(0.) / (1. - rg * 0.5).max(0.1) * r * 1.4 }).map(|v| v.min(r)).collect(),
    };
    let cnt = ((r * r * 0.8) as usize).clamp(40, 360);
    let pts: Vec<[f32; 3]> = (0..cnt).map(|i| {
        let (d, a) = (((i as f32 + 0.5) / cnt as f32).sqrt(), i as f32 * 2.399_963);
        let k = if bl >= 3. { let w = TAU / bl; (w / 2.).cos() / ((a - rot).rem_euclid(w) - w / 2.).cos() } else { 1. };
        // Lensa lama membuat tepi cakram lebih terang daripada tengahnya.
        [a.cos() * d * k, a.sin() * d * k, lerp(1., 0.15 + 2.6 * d.powi(6), ring)]
    }).collect();
    let src: Vec<[f32; 5]> = b.px.par_iter().map(|q| { let g = 1. + hi * smooth(th, 1., luma(*q)); [q[0] * g, q[1] * g, q[2] * g, q[3] * g, g] }).collect();
    b.gen_near(if d.is_some() { 1e6 } else { r * 1.5 }, |x, y| {
        let (x, y) = (x as usize, y as usize);
        let q = b.px[y * w + x];
        let me = coc[y * w + x];
        // Sampel selalu sejauh jari-jari terbesar bila ada peta: latar depan kabur harus bisa menutupi.
        let reach = if d.is_some() { r } else { me };
        let (mut a, mut k) = ([0f32; 4], 0f32);
        for [dx, dy, wt] in &pts {
            let (sx, sy) = ((x as f32 + dx * reach).round() as i32, (y as f32 + dy * reach).round() as i32);
            if sx < 0 || sy < 0 || sx >= w as i32 || sy >= h as i32 { if d.is_none() { k += wt } continue }
            let i = sy as usize * w + sx as usize;
            let g = if d.is_some() { let c = coc[i].min(me.max(coc[i] * 0.6)); let l = dx.hypot(*dy) * reach; (c - l + 1.).clamp(0., 1.) / (c * c + 1.) } else { 1. } * wt;
            for c in 0..4 { a[c] += src[i][c] * g }
            k += g * src[i][4];
        }
        if d.is_some() {
            let g = 1. / (me * me + 1.) * 0.6;
            let v = &src[y * w + x];
            for c in 0..4 { a[c] += v[c] * g }
            k += g * v[4];
        }
        if k <= 1e-9 { q } else { mul(a, 1. / k) }
    })
}
fn vmblur(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (sh, n) = (p.f("shutter") / 360., p.i("samples").clamp(3, 64));
    if sh <= 0. || b.w < 16 || b.h < 16 { return b }
    let f = 1. / cx.comp.fps.max(1.);
    let me = Arc::new(b);
    // Arah gerak dari frame sebelum dan sesudah; di tepi potongan dipakai yang ada.
    // Isi layer diambil dari cache, jadi aliran frame ini ke berikutnya dipakai lagi saat frame berikutnya digambar.
    let raw = |t: f64| cx.layer.active(t).then(|| cx.r.layer_content(cx.comp, cx.layer, t, me.scale, cx.depth + 1, Some(cx.index))).flatten().filter(|e| (e.w, e.h) == (me.w, me.h));
    let mid = raw(cx.t);
    let nx = mid.as_ref().and_then(|m| raw(cx.t + f).map(|e| cx.r.cache.flow(m, &e)));
    let pv = mid.as_ref().and_then(|m| raw(cx.t - f).map(|e| cx.r.cache.flow(&e, m)));
    if nx.is_none() && pv.is_none() { return Arc::unwrap_or_clone(me) }
    let max = p.f("limit") * me.scale;
    let vel = |x: f32, y: f32| -> [f32; 2] {
        let g = |f: &Option<Arc<(bm_vision::dense::Flow, bm_vision::dense::Flow)>>, back: bool| f.as_ref().map(|f| { let f = if back { &f.1 } else { &f.0 }; let (kx, ky) = (me.w as f32 / f.w as f32, me.h as f32 / f.h as f32); let v = f.sample(x / kx - 0.5, y / ky - 0.5); [v[0] * kx, v[1] * ky] });
        let v = match (g(&nx, false), g(&pv, true)) { (Some(a), Some(b)) => [(a[0] - b[0]) / 2., (a[1] - b[1]) / 2.], (Some(a), None) => a, (None, Some(b)) => [-b[0], -b[1]], _ => [0.; 2] };
        let l = v[0].hypot(v[1]);
        if l > max { v.map(|k| k * max / l) } else { v }
    };
    // Kecepatan terbesar di sekitar: benda bergerak juga mengaburkan latar yang dilewatinya.
    let cell = 12f32;
    let (gw, gh) = ((me.w as f32 / cell).ceil() as usize, (me.h as f32 / cell).ceil() as usize);
    let grid: Vec<[f32; 2]> = (0..gw * gh).into_par_iter().map(|i| vel(((i % gw) as f32 + 0.5) * cell, ((i / gw) as f32 + 0.5) * cell)).collect();
    me.gen(|x, y| {
        let mut v = vel(x, y);
        let (gx, gy) = ((x / cell) as i32, (y / cell) as i32);
        for dy in -2..=2 { for dx in -2..=2 {
            let (i, j) = (gx + dx, gy + dy);
            if i < 0 || j < 0 || i >= gw as i32 || j >= gh as i32 { continue }
            let q = grid[j as usize * gw + i as usize];
            let (l, d) = (q[0].hypot(q[1]) * sh * 0.5, (dx as f32 * cell).hypot(dy as f32 * cell) - cell * 0.7);
            if l > d && l * 2. > v[0].hypot(v[1]) * sh * 1.2 { v = q }
        } }
        if v[0].hypot(v[1]) * sh < 0.4 { return me.get(x as i32, y as i32) }
        let mut a = [0f32; 4];
        for i in 0..n { let u = ((i as f32 + 0.5) / n as f32 - 0.5) * sh; a = add(a, me.sample_clamp(x + v[0] * u, y + v[1] * u)) }
        mul(a, 1. / n as f32)
    })
}
fn splitblur(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (n, am, a, jit, sd) = (p.f("count").max(1.), p.f("amount") * s, p.f("angle").to_radians(), p.f("random") / 100., p.n("seed") as u64);
    if am < 0.3 { return b }
    let (sn, cs) = a.sin_cos();
    let b = b.pad(pad_for(am));
    let cell = (b.w as f32 - 2. * am).max(b.h as f32 - 2. * am).max(1.) / n;
    let steps = (am * 1.5).clamp(6., 90.) as i32;
    let (cx, cy) = (b.w as f32 / 2., b.h as f32 / 2.);
    b.gen_near(am, |x, y| {
        // Lajur sejajar arah kabur; tiap lajur punya panjang sendiri.
        let v = (-(x - cx) * cs - (y - cy) * sn) / cell;
        let i = v.floor();
        let k = rnd(sd, (i as i64 + 5000) as u64) as f32;
        let l = am * (1. - jit * k) * if (i as i64) % 2 == 0 { 1. } else { -1. };
        let mut c = [0f32; 4];
        for j in 0..steps { let u = (j as f32 + 0.5) / steps as f32 * l; c = add(c, b.sample(x + sn * u, y - cs * u)) }
        mul(c, 1. / steps as f32)
    })
}

// ---------- Lengkungan ----------
fn heat(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    let (am, sz, rise, bl) = (p.f("amount") * s, (p.f("size") * s).max(1.), p.f("speed") * lt as f32, p.f("blur") * s);
    let m = other(cx, p, "map", s);
    let soft = (bl > 0.3).then(|| gauss(&b, bl, bl, true));
    let sd = p.n("seed") as u32;
    b.gen(|x, y| {
        let (gx, gy) = (x + b.ox as f32, y + b.oy as f32);
        let k = m.as_ref().map_or(1., |m| { let k = m.scale / s; luma(m.sample(gx * k - m.ox as f32, gy * k - m.oy as f32)) });
        if k < 0.003 { return b.get(x as i32, y as i32) }
        // Udara panas naik: pola bergerak ke atas dan lebih rapat secara vertikal.
        let (u, v) = (gx / sz, gy / sz * 0.7 + rise);
        let (dx, dy) = (fbm(u, v, rise * 0.4, 3, sd), fbm(u + 19.1, v, rise * 0.4, 3, sd + 5));
        let (px, py) = (x + dx * am * k, y + dy * am * 0.6 * k);
        let a = b.sample_clamp(px, py);
        match &soft { Some(g) => mix(a, g.sample_clamp(px, py), (dx.abs() * 2.5).min(1.) * k), None => a }
    })
}
fn slit(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (dur, dir, n) = (p.n("time"), p.i("dir"), p.i("slices").clamp(2, 60));
    if dur.abs() < 1e-4 { return b }
    let m = other(cx, p, "map", b.scale);
    let fr: Vec<Option<Buf>> = (0..n).map(|i| { let t = cx.t + dur * i as f64 / (n - 1) as f64; if i == 0 { Some(b.clone()) } else if cx.layer.active(t) { at_time(cx, t, b.scale) } else { None } }).collect();
    let (w, h, bend) = (b.w as f32, b.h as f32, p.b("smooth"));
    b.gen(|x, y| {
        let u = match (dir, &m) {
            (4, Some(m)) => { let k = m.scale / b.scale; luma(m.sample_clamp((x + b.ox as f32) * k - m.ox as f32, (y + b.oy as f32) * k - m.oy as f32)) }
            (0, _) => y / h, (1, _) => 1. - y / h, (2, _) => x / w, (3, _) => 1. - x / w,
            _ => ((x / w - 0.5).hypot(y / h - 0.5) * 1.414).min(1.),
        }.clamp(0., 1.) * (n - 1) as f32;
        let i = (u as usize).min(n - 2);
        // Frame di luar durasi layer diganti frame terdekat yang ada.
        let g = |i: usize| (0..=i).rev().find_map(|j| fr[j].as_ref()).map_or([0.; 4], |e| e.sample(x + (b.ox - e.ox) as f32, y + (b.oy - e.oy) as f32));
        if bend { mix(g(i), g(i + 1), u - i as f32) } else { g(u.round() as usize) }
    })
}
fn pixstretch(b: Buf, p: &Params) -> Buf {
    let (c, a, len, fan) = (b.to_px(p.v2("center")), p.f("angle").to_radians(), p.f("length") * b.scale, p.f("fan").to_radians());
    let both = p.b("both");
    let b = b.pad(pad_for(len));
    let c = [c[0] + pad_for(len) as f32, c[1] + pad_for(len) as f32];
    let (sn, cs) = a.sin_cos();
    b.gen(|x, y| {
        // u = searah tarikan, v = melintang.
        let (dx, dy) = (x - c[0], y - c[1]);
        let (u, v) = (dx * cs + dy * sn, -dx * sn + dy * cs);
        if fan > 1e-3 {
            // Kipas: separuh garis di atas titik pusat disapukan memutar searah tarikan.
            let sweep = |a: f32| (0. ..=fan).contains(&a.rem_euclid(TAU));
            let r = u.hypot(v);
            if sweep(u.atan2(-v)) { return b.sample(c[0] + r * sn, c[1] - r * cs) }
            if both && sweep((-u).atan2(v)) { return b.sample(c[0] - r * sn, c[1] + r * cs) }
            return b.sample(x, y);
        }
        let q = if both { u.abs() } else { u };
        if q <= 0. { return b.sample(x, y) }
        if q > len { let z = (q - len) * u.signum(); return b.sample(c[0] + z * cs - v * sn, c[1] + z * sn + v * cs) }
        b.sample(c[0] - v * sn, c[1] + v * cs)
    })
}
fn bend(b: Buf, p: &Params) -> Buf {
    let (a, z) = (b.to_px(p.v2("start")), b.to_px(p.v2("end")));
    let am = p.f("amount").to_radians();
    if am.abs() < 1e-3 { return b }
    let l = (z[0] - a[0]).hypot(z[1] - a[1]).max(1.);
    let (ex, ey) = ((z[0] - a[0]) / l, (z[1] - a[1]) / l);
    let m = pad_for(b.w.max(b.h) as f32 * 0.6);
    let b = b.pad(m);
    let a = a.map(|v| v + m as f32);
    let r = l / am;
    let sg = r.signum();
    let (r, am) = (r.abs(), am.abs());
    b.gen(|x, y| {
        let (dx, dy) = (x - a[0], y - a[1]);
        // u = sepanjang garis, v = melintang; tekukan selalu dihitung ke arah v positif.
        let (u, v) = (dx * ex + dy * ey, (-dx * ey + dy * ex) * sg);
        let back = |s: f32, w: f32| b.sample(a[0] + s * ex - w * sg * ey, a[1] + s * ey + w * sg * ex);
        // Pusat lengkung di (0, r). Sudut memberi posisi sepanjang garis, jari-jari memberi jarak melintang.
        let t = u.atan2(r - v);
        let t = if t < 0. && am > PI { t + TAU } else { t };
        if (0. ..=am).contains(&t) { return back(t * r, r - u.hypot(r - v)) }
        // Sesudah ujung: lurus mengikuti arah terakhir.
        let (sn, cs) = am.sin_cos();
        let (px, py) = (u - r * sn, v - (r - r * cs));
        let (s, w) = (px * cs + py * sn, -px * sn + py * cs);
        if s >= 0. && w < r { return back(l + s, w) }
        if u <= 0. && v < r { back(u, v) } else { [0.; 4] }
    })
}
fn cylinder(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let (r, ro, tilt, li) = (p.f("radius") / 100. * cx.size[0] as f32 * s, p.f("rotate").to_radians(), p.f("tilt").to_radians(), p.f("shade") / 100.);
    if r < 1. { return b }
    let (side, rep) = (p.i("side"), p.f("repeat").max(0.1));
    let (z0, z1) = (b.to_px([0., 0.]), b.to_px(cx.size));
    let (w, h, c) = (z1[0] - z0[0], z1[1] - z0[1], [(z0[0] + z1[0]) / 2., (z0[1] + z1[1]) / 2.]);
    let f = w * 1.8;
    let (st, ct) = tilt.sin_cos();
    b.gen(|x, y| {
        // Sinar dari kamera ke silinder tegak yang dimiringkan.
        let (dx, dy) = ((x - c[0]) / f, (y - c[1]) / f);
        let d = [dx, dy * ct - st, dy * st + ct];
        let o = [0., f * st, -f * ct];
        let (a, bb, cc) = (d[0] * d[0] + d[2] * d[2], o[0] * d[0] + o[2] * d[2], o[2] * o[2] - r * r);
        let q = bb * bb - a * cc;
        if q <= 0. || a < 1e-9 { return [0.; 4] }
        let hit = |t: f32| {
            let p = [d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
            let u = ((p[0].atan2(-p[2]) + ro) / TAU + 0.5).rem_euclid(1.) * rep;
            let v = p[1] + h / 2.;
            let mut q = b.sample(z0[0] + u.rem_euclid(1.) * w, z0[1] + v);
            let n = (-p[2] / r).clamp(-1., 1.);
            let k = 1. - li * (1. - n.abs());
            for c in q.iter_mut().take(3) { *c *= k }
            q
        };
        let (n, m) = ((-bb - q.sqrt()) / a, (-bb + q.sqrt()) / a);
        match side { 0 => over(hit(n), hit(m)), 1 => hit(n), _ => hit(m) }
    })
}
fn slice(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (n, a, off, gap, jit, sd) = (p.f("count").max(1.), p.f("angle").to_radians(), p.f("shift") * s, p.f("gap") * s, p.f("random") / 100., p.n("seed") as u64);
    let (sn, cs) = a.sin_cos();
    let c = [b.w as f32 / 2., b.h as f32 / 2.];
    let ext = (b.w as f32 * sn).abs() + (b.h as f32 * cs).abs();
    let m = pad_for(off.abs() + gap * n / 2.) as f32;
    let b = b.pad(m as usize);
    let (cell, c) = ((ext / n).max(1.), [c[0] + m, c[1] + m]);
    b.gen(|x, y| {
        // v = melintang irisan (sudah termasuk celah), u = sepanjang irisan.
        let (dx, dy) = (x - c[0], y - c[1]);
        let (u, v) = (dx * cs + dy * sn, -dx * sn + dy * cs);
        let i = ((v + (ext + gap * n) / 2.) / (cell + gap)).floor();
        if i < 0. || i >= n { return [0.; 4] }
        let v0 = v + (ext + gap * n) / 2. - i * (cell + gap);
        let k = ((cell - v0) + 0.5).clamp(0., 1.) * if gap > 0. { (v0 + 0.5).clamp(0., 1.) } else { 1. };
        if k <= 0. { return [0.; 4] }
        let d = off * lerp(if i as i64 % 2 == 0 { 1. } else { -1. }, rnd(sd, i as u64) as f32 * 2. - 1., jit);
        let (u, v) = (u - d, v0 + i * cell - ext / 2.);
        mul(b.sample(c[0] + u * cs - v * sn, c[1] + u * sn + v * cs), if gap > 0. { k } else { 1. })
    })
}

// ---------- Waktu ----------
fn seamless(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (l, f) = (p.n("length").max(0.04), p.n("fade").max(0.).min(p.n("length")));
    let u = (cx.t - cx.layer.tin).rem_euclid(l);
    let g = |o: f64| at_time(cx, cx.layer.tin + o, b.scale);
    let Some(a) = g(u) else { return b };
    if u >= f { return a }
    // Awal putaran dicampur dengan lanjutan sesudah ujungnya, jadi sambungannya tidak terlihat.
    let Some(z) = g(u + l).filter(|z| (z.w, z.h) == (a.w, a.h)) else { return a };
    let k = smooth(0., 1., (u / f) as f32);
    let mut o = a;
    let w = o.w;
    o.map(|x, y, q| mix(z.px[y * w + x], q, k));
    o
}
fn motiontrans(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (t, ty, k) = ((p.f("done") / 100.).clamp(0., 1.), p.i("type"), p.f("strength") / 100.);
    if t <= 0. { return b }
    if t >= 1. { return b.like() }
    let z = cx.size.map(|v| v as f32 * b.scale);
    let c = b.to_px([cx.size[0] / 2., cx.size[1] / 2.]);
    // Paruh pertama mempercepat, lalu gambar memudar tepat di puncak kecepatan.
    let e = t * t * t;
    let a = 1. - smooth(0.55, 1., t);
    const N: i32 = 24;
    let blur = 3. * t * t * 0.16 * k;
    b.gen(|x, y| {
        let mut s = [0f32; 4];
        for i in 0..N {
            let e = e + ((i as f32 + 0.5) / N as f32 - 0.5) * blur;
            let (dx, dy) = (x - c[0], y - c[1]);
            let q = match ty {
                0 => { let m = 1. + e * 3. * k; b.sample(c[0] + dx / m, c[1] + dy / m) }
                1 => { let m = (1. - e * 0.85 * k.min(1.1)).max(0.05); b.sample(c[0] + dx / m, c[1] + dy / m) }
                2 | 3 => { let u = e * z[0] * 1.2 * k * if ty == 2 { 1. } else { -1. }; b.sample_clamp(x + u, y) }
                4 | 5 => { let u = e * z[1] * 1.2 * k * if ty == 4 { 1. } else { -1. }; b.sample_clamp(x, y + u) }
                _ => { let (u, v) = rot2(dx, dy, e * PI * k * 0.6); let m = 1. + e * 0.8; b.sample(c[0] + u / m, c[1] + v / m) }
            };
            s = add(s, q);
        }
        mul(s, a / N as f32)
    })
}

// ---------- Pembangkit ----------
fn back(b: Buf, p: &Params) -> Buf {
    if p.b("over") { b } else { b.like() }
}
pub(crate) fn canvas(b: Buf, cx: &Ctx) -> Buf {
    // Teks dan gambar kecil diberi kanvas seukuran layer supaya pembangkit tidak terpotong.
    let (w, h) = ((cx.size[0] as f32 * b.scale).round() as i32, (cx.size[1] as f32 * b.scale).round() as i32);
    let (x0, y0, x1, y1) = (b.ox.min(0), b.oy.min(0), (b.ox + b.w as i32).max(w), (b.oy + b.h as i32).max(h));
    if (x0, y0, x1, y1) == (b.ox, b.oy, b.ox + b.w as i32, b.oy + b.h as i32) { b } else { b.window(x0, y0, (x1 - x0) as usize, (y1 - y0) as usize) }
}
/// Garis antialias dengan ujung bulat, dijumlahkan ke kanvas.
pub(crate) fn lines(b: &mut Buf, v: &[([f32; 2], [f32; 2], f32, Px)], glow: bool) {
    let w = b.w.max(1);
    const BAND: usize = 24;
    let mut bands: Vec<Vec<u32>> = vec![vec![]; b.h.div_ceil(BAND)];
    for (i, (a, z, r, _)) in v.iter().enumerate() {
        let (y0, y1) = (a[1].min(z[1]) - r - 1., a[1].max(z[1]) + r + 1.);
        if y1 < 0. || y0 >= b.h as f32 || !(y0.is_finite() && y1.is_finite()) { continue }
        for q in &mut bands[(y0.max(0.) as usize) / BAND..=((y1 as usize).min(b.h - 1)) / BAND] { q.push(i as u32) }
    }
    b.px.par_chunks_mut(w * BAND).zip(&bands).enumerate().for_each(|(k, (rows, list))| for &i in list {
        let (a, z, r, c) = v[i as usize];
        let (dx, dy) = (z[0] - a[0], z[1] - a[1]);
        let l2 = (dx * dx + dy * dy).max(1e-6);
        for (j, row) in rows.chunks_mut(w).enumerate() {
            let y = (k * BAND + j) as f32 + 0.5;
            // Rentang x yang mungkin tersentuh garis pada baris ini.
            let (mut x0, mut x1) = (a[0].min(z[0]) - r - 1., a[0].max(z[0]) + r + 1.);
            if dy.abs() > 1e-3 { let m = (r + 1.) * (l2.sqrt() / dy.abs()); let x = a[0] + dx * ((y - a[1]) / dy); if y >= a[1].min(z[1]) - r - 1. && y <= a[1].max(z[1]) + r + 1. { x0 = x0.max(x - m); x1 = x1.min(x + m) } else { continue } }
            for (x, q) in row.iter_mut().enumerate().take((x1.ceil().max(0.) as usize).min(w)).skip(x0.max(0.) as usize) {
                let (px, py) = (x as f32 + 0.5 - a[0], y - a[1]);
                let t = ((px * dx + py * dy) / l2).clamp(0., 1.);
                let m = (r - (px - dx * t).hypot(py - dy * t) + 0.5).clamp(0., 1.).min((r * 2.).min(1.));
                if m > 0. { let s = mul(c, m); *q = if glow { light(*q, [s[0], s[1], s[2]]) } else { over(s, *q) } }
            }
        }
    });
}
fn nodes(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    let mut b = back(canvas(b, cx), p);
    let (n, dist, dep, sp) = (p.i("count").min(1500), p.f("dist") * s, p.f("depth") * s, p.n("speed"));
    let (c, z) = (b.to_px(p.v2("center")), p.v2("area").map(|v| v as f32 * s));
    let (lw, dot, lc, dc, sd) = (p.f("width") * s, p.f("dot") * s, p.c("color"), p.c("dot_color"), p.n("seed") as u64);
    let (ry, rx) = ((p.n("spin") * lt + p.n("angle")).to_radians() as f32, p.f("tilt").to_radians());
    let f = z[0].max(1.) * 1.8 + dep;
    let v: Vec<[f32; 3]> = (0..n as u64).map(|i| {
        let g = |k: u64| (rnd(sd, i * 3 + k) - 0.5) as f32 + noise1(lt * sp * 0.25 + 100. * k as f64, sd ^ (i * 3 + k)) as f32 * 0.13;
        let q = [g(0) * z[0], g(1) * z[1], g(2) * dep];
        let (x, w) = rot2(q[0], q[2], ry);
        let (y, w) = rot2(q[1], w, rx);
        [x, y, w]
    }).collect();
    // Kisi 3D supaya hanya tetangga dekat yang diperiksa.
    let mut grid: std::collections::HashMap<(i32, i32, i32), Vec<usize>> = Default::default();
    let d = dist.max(1.);
    let key = |q: &[f32; 3]| ((q[0] / d).floor() as i32, (q[1] / d).floor() as i32, (q[2] / d).floor() as i32);
    for (i, q) in v.iter().enumerate() { grid.entry(key(q)).or_default().push(i) }
    let to = |q: &[f32; 3]| { let k = f / (f + q[2]).max(f * 0.1); ([c[0] + q[0] * k, c[1] + q[1] * k], k) };
    let mut ln = vec![];
    for (i, q) in v.iter().enumerate() {
        let k = key(q);
        for a in -1..=1 { for e in -1..=1 { for g in -1..=1 { for &j in grid.get(&(k.0 + a, k.1 + e, k.2 + g)).into_iter().flatten() {
            if j <= i { continue }
            let l = ((q[0] - v[j][0]).powi(2) + (q[1] - v[j][1]).powi(2) + (q[2] - v[j][2]).powi(2)).sqrt();
            if l >= d || ln.len() > 40_000 { continue }
            let ((pa, ka), (pb, kb)) = (to(q), to(&v[j]));
            let k = (ka + kb) / 2.;
            ln.push((pa, pb, (lw * k * 0.5).max(0.05), premul([lc[0], lc[1], lc[2], 1.], (1. - l / d) * p.f("opacity") / 100. * k.min(1.))));
        } } } }
    }
    lines(&mut b, &ln, false);
    let sp: Vec<Sprite> = v.iter().map(|q| { let (o, k) = to(q); Sprite { x: o[0], y: o[1], r: dot * k * 0.5, c: [dc[0], dc[1], dc[2], 1.], a: k.min(1.), rot: 0., shape: 1, add: false } }).collect();
    if dot > 0. { draw_sprites(&mut b, &sp) }
    b
}
fn wavelines(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    let src = other(cx, p, "map", s);
    let mut b = back(canvas(b, cx), p);
    let (n, am, fr, sp) = (p.i("lines").clamp(1, 200), p.f("amp") * s, p.f("freq"), p.f("speed") * lt as f32);
    let (th, c, c2, fill) = ((p.f("width") * s * 0.5).max(0.1), p.c("color"), p.c("color2"), p.b("hide"));
    let (ty, env, sd) = (p.i("type"), p.f("envelope") / 100., p.n("seed") as u32);
    let (o, z) = (b.to_px([0., 0.]), b.to_px(cx.size));
    let (w, h) = (z[0] - o[0], z[1] - o[1]);
    let bg = p.c("back");
    let step = (2. * s).max(1.);
    let m = (w / step).ceil() as usize + 1;
    for i in 0..n {
        let v = if n == 1 { 0.5 } else { i as f32 / (n - 1) as f32 };
        let y0 = o[1] + h * (0.12 + 0.76 * v);
        let pts: Vec<[f32; 2]> = (0..m).map(|j| {
            let u = (j as f32 * step / w.max(1.)).min(1.);
            let e = lerp(1., (-((u - 0.5) * 4.2).powi(2)).exp(), env);
            let a = match (&src, ty) {
                (Some(m), _) => { let k = m.scale / s; luma(m.sample((o[0] + u * w + b.ox as f32) * k - m.ox as f32, (y0 + b.oy as f32) * k - m.oy as f32)) }
                (_, 0) => (u * fr * TAU + sp * TAU + v * p.f("phase").to_radians() * n as f32 / 10.).sin() * 0.5,
                // Modulasi frekuensi: gelombang yang lebarnya diatur gelombang lain.
                (_, 1) => (u * fr * TAU * 3. + (u * fr * TAU * 0.5 + sp * TAU + v * 3.).sin() * 5. + sp * 4.).sin() * 0.5 * (0.4 + 0.6 * (v * PI).sin()),
                _ => { let k = noise3(u * fr * 3., v * 7., sp, sd).abs() + noise3(u * fr * 9., v * 13., sp * 1.4, sd + 3).abs() * 0.5; k * k * 1.6 }
            };
            [o[0] + u * w, y0 - a * am * e]
        }).collect();
        if fill {
            // Garis depan menutupi garis di belakangnya.
            let bw = b.w;
            // Tanpa gambar asli di belakangnya, yang tersembunyi cukup dikosongkan.
            let k = if p.b("over") { premul([bg[0], bg[1], bg[2], 1.], 1.) } else { [0.; 4] };
            let base = (y0 + am.abs() * 0.05).max(0.);
            for x in 0..bw { let f = ((x as f32 + 0.5 - o[0]) / step).clamp(0., (m - 1) as f32); let j = (f as usize).min(m.saturating_sub(2)); let y = lerp(pts[j][1], pts[(j + 1).min(m - 1)][1], f - j as f32); for yy in y.max(0.) as usize..(base.min(b.h as f32)) as usize { b.px[yy * bw + x] = k } }
        }
        let q: Px = std::array::from_fn(|k| if k == 3 { 1. } else { lerp(c[k], c2[k], v) });
        let ln: Vec<_> = pts.windows(2).map(|q2| (q2[0], q2[1], th, premul(q, 1.))).collect();
        lines(&mut b, &ln, false);
    }
    b
}
fn nebula(b: Buf, p: &Params, lt: f64) -> Buf {
    let s = b.scale;
    let (z, ev, den, sd) = ((p.f("size") * s).max(2.), p.f("speed") * lt as f32 * 0.2 + p.f("evolution") / 360., p.f("density") / 100., p.n("seed") as u32);
    let (a, c, h) = (p.c("color1"), p.c("color2"), p.c("core"));
    let (st, k, ov) = (p.f("stars") / 100., p.f("bright") / 100., p.b("over"));
    let mut o = b;
    let (ox, oy) = (o.ox as f32, o.oy as f32);
    o.map(|x, y, q| {
        let (gx, gy) = (x as f32 + ox, y as f32 + oy);
        let (u, v) = (gx / z, gy / z);
        // Domain noise dibengkokkan oleh noise lain: serat gas, bukan awan bulat.
        let (wx, wy) = (fbm(u, v, ev, 4, sd), fbm(u + 5.2, v + 1.3, ev, 4, sd + 1));
        let n = fbm(u + wx * 1.4, v + wy * 1.4, ev * 1.3, 6, sd + 2) * 0.5 + 0.5;
        let r = 1. - fbm(u * 1.6 + wy, v * 1.6 - wx, ev, 5, sd + 3).abs() * 2.2;
        let d = smooth(0.62 - den * 0.5, 1.02 - den * 0.25, n) * k;
        let m = smooth(-0.5, 0.6, wx + wy);
        let f = r.max(0.).powi(6) * d;
        let mut l: [f32; 3] = std::array::from_fn(|i| lerp(a[i], c[i], m) * d * (0.55 + 0.7 * n) + h[i] * f * 0.55);
        if st > 0. {
            let cell = 9. * s.max(0.25);
            let (i, j) = ((gx / cell).floor(), (gy / cell).floor());
            let id = hash((i as i64 as u64).wrapping_mul(0x9E37_79B1) ^ (j as i64 as u64).wrapping_mul(0x85EB_CA77) ^ sd as u64);
            if (rnd(id, 0) as f32) < st * 0.25 {
                let (px, py) = ((i + 0.2 + 0.6 * rnd(id, 1) as f32) * cell, (j + 0.2 + 0.6 * rnd(id, 2) as f32) * cell);
                let b = rnd(id, 3) as f32;
                let g = (-((gx - px).powi(2) + (gy - py).powi(2)) / (0.35 + b * b * 1.2) / s.max(0.3).powi(2)).exp() * (0.3 + b * 0.9) * (0.75 + 0.25 * noise1(lt * 3. + b as f64 * 50., id) as f32);
                l = l.map(|v| v + g);
            }
        }
        let l = l.map(|v| (1. - (-v.max(0.) * 1.7).exp()).min(1.));
        if ov { light(q, l) } else { [l[0] * q[3], l[1] * q[3], l[2] * q[3], q[3]] }
    });
    o
}
/// Keadaan simulasi jamur lendir: agen (x, y, arah) dan jejaknya.
struct Slime {
    key: u64,
    step: u32,
    ag: Vec<[f32; 3]>,
    tr: Vec<f32>,
}
static SLIME: Mutex<Vec<Slime>> = Mutex::new(vec![]);
fn slime(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let b = canvas(b, cx);
    let n = (p.f("agents").max(100.) as usize).min(120_000);
    let (sa, sd_, ta, dec) = (p.f("sense").to_radians(), p.f("reach").max(1.), p.f("turn").to_radians(), 1. - p.f("decay") / 100. * 0.35);
    let (seed, mode) = (p.n("seed") as u64, p.i("start"));
    // Ukuran simulasi tetap, jadi hasil sama di semua resolusi pratinjau.
    let asp = (cx.size[1] / cx.size[0].max(1.)) as f32;
    let w = 480usize;
    let h = ((w as f32 * asp).round() as usize).clamp(16, 1600);
    let want = ((lt.max(0.) * p.n("speed").max(0.)).round() as u32).min(4000);
    let mut key = 17u64;
    for v in [n as f64, sa as f64, sd_ as f64, ta as f64, dec as f64, seed as f64, mode as f64, h as f64] { key = hash(key ^ v.to_bits()) }
    let mut st = {
        let mut g = SLIME.lock().unwrap();
        let i = g.iter().enumerate().filter(|(_, s)| s.key == key && s.step <= want).max_by_key(|(_, s)| s.step).map(|(i, _)| i);
        i.map(|i| { let s = &g[i]; let r = Slime { key, step: s.step, ag: s.ag.clone(), tr: s.tr.clone() }; if s.step < want { g.remove(i); } r })
    }.unwrap_or_else(|| Slime {
        key, step: 0, tr: vec![0.; w * h],
        ag: (0..n as u64).map(|i| {
            let r = |k: u64| rnd(seed ^ 0x51, i * 3 + k) as f32;
            let (a, d) = (r(0) * TAU, r(1).sqrt());
            match mode { 0 => { let q = h.min(w) as f32 * 0.32 * d; [w as f32 / 2. + a.cos() * q, h as f32 / 2. + a.sin() * q, r(2) * TAU] } 1 => { let q = h.min(w) as f32 * 0.38; [w as f32 / 2. + a.cos() * q, h as f32 / 2. + a.sin() * q, a + PI * 0.5 + r(2)] } _ => [r(1) * w as f32, r(2) * h as f32, a] }
        }).collect(),
    });
    while st.step < want {
        let sp = st.step as u64;
        let tr = &st.tr;
        let at = |x: f32, y: f32| tr[(y.rem_euclid(h as f32) as usize).min(h - 1) * w + (x.rem_euclid(w as f32) as usize).min(w - 1)];
        st.ag.par_iter_mut().enumerate().for_each(|(i, a)| {
            let s = |o: f32| at(a[0] + (a[2] + o).cos() * sd_, a[1] + (a[2] + o).sin() * sd_);
            let (l, f, r) = (s(-sa), s(0.), s(sa));
            let q = rnd(sp, i as u64) as f32;
            a[2] += if f >= l && f >= r { 0. } else if f < l && f < r { if q < 0.5 { -ta } else { ta } } else if l > r { -ta } else { ta };
            a[0] = (a[0] + a[2].cos()).rem_euclid(w as f32);
            a[1] = (a[1] + a[2].sin()).rem_euclid(h as f32);
        });
        for a in &st.ag { st.tr[(a[1] as usize).min(h - 1) * w + (a[0] as usize).min(w - 1)] += 1. }
        let old = std::mem::take(&mut st.tr);
        st.tr = vec![0.; w * h];
        st.tr.par_chunks_mut(w).enumerate().for_each(|(y, r)| {
            let (u, d) = (if y == 0 { h - 1 } else { y - 1 } * w, if y + 1 == h { 0 } else { y + 1 } * w);
            for x in 0..w { let (l, q) = (if x == 0 { w - 1 } else { x - 1 }, if x + 1 == w { 0 } else { x + 1 }); let y = y * w; r[x] = (old[y + x] + old[y + l] + old[y + q] + old[u + x] + old[u + l] + old[u + q] + old[d + x] + old[d + l] + old[d + q]) / 9. * dec }
        });
        st.step += 1;
    }
    let mut t = Buf::new(w, h, 1.);
    let mean = (n as f32 / (w * h) as f32 / (1. - dec).max(0.01)).max(1e-3);
    t.px.par_iter_mut().zip(&st.tr).for_each(|(q, v)| *q = [1. - (-v / mean * 0.35).exp(); 4]);
    { let mut g = SLIME.lock().unwrap(); if !g.iter().any(|s| s.key == key && s.step == st.step) { if g.len() >= 6 { g.remove(0); } g.push(st) } }
    let (c, c2) = (p.c("color"), p.c("color2"));
    let (z0, z1) = (b.to_px([0., 0.]), b.to_px(cx.size));
    let (kx, ky) = (w as f32 / (z1[0] - z0[0]).max(1.), h as f32 / (z1[1] - z0[1]).max(1.));
    let mut o = back(b, p);
    o.map(|x, y, q| {
        let v = t.sample_clamp((x as f32 + 0.5 - z0[0]) * kx, (y as f32 + 0.5 - z0[1]) * ky)[0].clamp(0., 1.);
        let k = smooth(0.35, 0.95, v);
        light(q, std::array::from_fn(|i| lerp(c[i], c2[i], k) * v))
    });
    o
}
fn form(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    let src = if p.i("source") == 1 { Some(b.clone()) } else { None };
    let mut b = back(canvas(b, cx), p);
    let (nx, ny) = (p.i("nx").clamp(1, 400), p.i("ny").clamp(1, 400));
    let (z, dot, am, fr) = (p.v2("area").map(|v| v as f32 * s), p.f("dot") * s, p.f("amp") * s, p.f("freq") / 100.);
    let (ev, c, c2, sd) = (p.f("speed") * lt as f32, p.c("color"), p.c("color2"), p.n("seed") as u32);
    let (rx, ry) = (p.f("rx").to_radians(), (p.f("ry") + p.f("spin") * lt as f32).to_radians());
    let o = b.to_px(p.v2("center"));
    let f = z[0].max(z[1]).max(1.) * 1.5;
    let (sca, add_) = (p.f("scatter") * s, p.b("add"));
    let bw = src.as_ref().map(|q| (q.w as f32, q.h as f32));
    let mut v: Vec<(f32, Sprite)> = (0..nx * ny).into_par_iter().filter_map(|i| {
        let (u, w) = ((i % nx) as f32 / (nx - 1).max(1) as f32 - 0.5, (i / nx) as f32 / (ny - 1).max(1) as f32 - 0.5);
        let mut col = std::array::from_fn(|k| if k == 3 { 1. } else { lerp(c[k], c2[k], w + 0.5) });
        let mut al = 1.;
        if let (Some(q), Some(z)) = (&src, bw) { let s = q.sample_clamp((u + 0.5) * z.0, (w + 0.5) * z.1); if s[3] < 0.05 { return None } let s = unmul(s); col = [s[0], s[1], s[2], 1.]; al = s[3] }
        let (x, y) = (u * z[0], w * z[1]);
        let g = |k: f32| fbm(u * 10. * fr + k * 9.7, w * 10. * fr, ev + k, 3, sd);
        let j = |k: u64| (rnd(sd as u64 ^ 33, i as u64 * 3 + k) as f32 - 0.5) * 2. * sca;
        let q = [x + g(1.) * am * 0.4 + j(0), y + g(2.) * am * 0.4 + j(1), g(3.) * am + j(2)];
        let (qx, qz) = rot2(q[0], q[2], ry);
        let (qy, qz) = rot2(q[1], qz, rx);
        let k = f / (f + qz).max(f * 0.08);
        Some((qz, Sprite { x: o[0] + qx * k, y: o[1] + qy * k, r: dot * k * 0.5, c: col, a: al * k.min(1.).powf(1.5), rot: 0., shape: 1, add: add_ }))
    }).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    let v: Vec<Sprite> = v.into_iter().map(|q| q.1).collect();
    draw_sprites(&mut b, &v);
    b
}
fn freegrad(b: Buf, p: &Params, lt: f64) -> Buf {
    let n = p.i("count").clamp(2, 6);
    let (dr, sp, soft, am) = (p.f("drift") * b.scale, p.n("speed"), p.f("soft").max(0.2), p.f("amount") / 100.);
    let v: Vec<([f32; 2], Px)> = (1..=n as u64).map(|i| { let q = b.to_px(p.v2(&format!("p{i}"))); ([q[0] + noise1(lt * sp * 0.4, i * 2) as f32 * dr, q[1] + noise1(lt * sp * 0.4, i * 2 + 1) as f32 * dr], p.c(&format!("c{i}"))) }).collect();
    let u = b.w.max(b.h) as f32;
    let mut o = b;
    o.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let (mut c, mut w) = ([0f32; 3], 0f32);
        for (a, k) in &v {
            let d = (((x as f32 + 0.5 - a[0]) / u).powi(2) + ((y as f32 + 0.5 - a[1]) / u).powi(2) + 1e-5).powf(soft);
            for i in 0..3 { c[i] += k[i].max(0.).powf(2.2) / d }
            w += 1. / d;
        }
        let c = c.map(|v| (v / w).powf(1. / 2.2) * q[3]);
        mix(q, [c[0], c[1], c[2], q[3]], am)
    });
    o
}
fn chart(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let mut b = back(canvas(b, cx), p);
    let t = p.get("data");
    let d: Vec<f32> = t.text().split([',', ';', '\n', '\t', ' ']).filter_map(|x| x.trim().parse::<f32>().ok()).filter(|v| v.is_finite()).take(2000).collect();
    if d.len() < 2 { return b }
    let (o, z, m) = (b.to_px([0., 0.]), b.to_px(cx.size), p.f("margin") / 100.);
    let (w, h) = (z[0] - o[0], z[1] - o[1]);
    let (x0, y0, w, h) = (o[0] + w * m, o[1] + h * m, w * (1. - 2. * m), h * (1. - 2. * m));
    let (mut lo, mut hi) = d.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
    if p.b("zero") { lo = lo.min(0.); hi = hi.max(0.) }
    let sp = (hi - lo).max(1e-6);
    let done = (p.f("done") / 100.).clamp(0., 1.);
    let y = |v: f32| y0 + h - (v - lo) / sp * h;
    let (c, f, g) = (p.c("color"), p.c("fill"), p.c("grid_color"));
    let n = d.len();
    if p.b("grid") { let v: Vec<_> = (0..=4).map(|i| { let q = y0 + h * i as f32 / 4.; ([x0, q], [x0 + w, q], (0.6 * s).max(0.3), premul([g[0], g[1], g[2], 1.], 0.5)) }).collect(); lines(&mut b, &v, false) }
    if p.i("type") == 1 {
        let bw = w / n as f32;
        let base = y(lo.max(0.).min(hi));
        let ow = b.w;
        for (i, v) in d.iter().enumerate() {
            // Batang tumbuh bergiliran dari kiri ke kanan.
            let k = smooth(0., 1., (done * (1. + 0.6) - 0.6 * i as f32 / n as f32) / 1.0);
            let q = lerp(base, y(*v), k);
            let (a, e, ya, yb) = (x0 + bw * (i as f32 + 0.15), x0 + bw * (i as f32 + 0.85), q.min(base), q.max(base));
            for yy in ya.max(0.) as usize..(yb.ceil().max(0.) as usize).min(b.h) { for xx in a.max(0.) as usize..(e.ceil().max(0.) as usize).min(ow) {
                let cov = ((xx as f32 + 1.).min(e) - (xx as f32).max(a)).clamp(0., 1.) * ((yy as f32 + 1.).min(yb) - (yy as f32).max(ya)).clamp(0., 1.);
                let i = yy * ow + xx;
                b.px[i] = over(premul([c[0], c[1], c[2], 1.], cov), b.px[i]);
            } }
        }
        return b;
    }
    let pts: Vec<[f32; 2]> = d.iter().enumerate().map(|(i, v)| [x0 + w * i as f32 / (n - 1) as f32, y(*v)]).collect();
    // Garis halus lewat setiap titik data.
    let cv = |u: f32| { let u = u.clamp(0., (n - 1) as f32); let i = (u as usize).min(n - 2); let k = u - i as f32; if !p.b("smooth") { return lerp(pts[i][1], pts[i + 1][1], k) } let g = |j: i64| pts[j.clamp(0, n as i64 - 1) as usize][1]; let (a, b, c, e) = (g(i as i64 - 1), g(i as i64), g(i as i64 + 1), g(i as i64 + 2)); let tan = |p: f32, q: f32, r: f32| if (q - p) * (r - q) <= 0. { 0. } else { (r - p) / 2. }; let (m0, m1) = (tan(a, b, c), tan(b, c, e)); let (k2, k3) = (k * k, k * k * k); (2. * k3 - 3. * k2 + 1.) * b + (k3 - 2. * k2 + k) * m0 + (-2. * k3 + 3. * k2) * c + (k3 - k2) * m1 };
    let end = x0 + w * done;
    let at = |x: f32| cv((x - x0) / w.max(1e-3) * (n - 1) as f32);
    let fo = p.f("fill_opacity") / 100.;
    if fo > 0. { b.map(|x, yy, q| { let fx = x as f32 + 0.5; if fx < x0 || fx > end { return q } let t = at(fx); let v = yy as f32 + 0.5; if v < t || v > y0 + h { return q } over(premul([f[0], f[1], f[2], 1.], fo * (1. - (v - t) / (y0 + h - t).max(1.) * 0.8)), q) }) }
    let st = (1.5 * s).max(0.7);
    let k = ((end - x0) / st).ceil() as usize;
    let lp: Vec<[f32; 2]> = (0..=k).map(|i| { let x = (x0 + i as f32 * st).min(end); [x, at(x)] }).collect();
    let r = (p.f("width") * s * 0.5).max(0.2);
    let ln: Vec<_> = lp.windows(2).map(|q| (q[0], q[1], r, premul([c[0], c[1], c[2], 1.], 1.))).collect();
    lines(&mut b, &ln, false);
    let dot = p.f("dot") * s;
    if dot > 0. { let mut v: Vec<Sprite> = pts.iter().filter(|q| q[0] <= end + 0.5).map(|q| Sprite { x: q[0], y: q[1], r: dot / 2., c: [c[0], c[1], c[2], 1.], a: 1., rot: 0., shape: 1, add: false }).collect(); if done < 1. && done > 0. { v.push(Sprite { x: end, y: at(end), r: dot * 0.75, c: [c[0], c[1], c[2], 1.], a: 1., rot: 0., shape: 1, add: false }) } draw_sprites(&mut b, &v) }
    b
}
