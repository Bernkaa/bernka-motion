//! Layer Styles: satu susunan gaya yang dihitung bersama dari alpha layer, dengan urutan tetap seperti di Photoshop.
use crate::blend::blend;
use crate::buf::*;
use crate::fx::Ctx;
use crate::Buf;
use bm_core::eval::Params;
use bm_core::{Blend, Group};
use rayon::prelude::*;

fn alpha(b: &Buf) -> Buf { let mut o = b.clone(); o.map(|_, _, p| [p[3]; 4]); o }
fn mode(p: &Params, k: &str) -> Blend { Blend::ALL.get(p.i(k)).map_or(Blend::Normal, |b| b.0) }
/// Jarak (piksel) dari tiap titik ke tepi bentuk terdekat, 0 di dalamnya; tepi halus ikut diperhitungkan.
fn far(a: &[f32], w: usize, h: usize, lim: f32) -> Vec<f32> {
    // Transformasi jarak dua tahap: turun per kolom, lalu amplop parabola per baris.
    let big = 1e12f32;
    let mut g = vec![big; w * h];
    let mut who = vec![u32::MAX; w * h];
    let col: Vec<Vec<(f32, u32)>> = (0..w).into_par_iter().map(|x| {
        let mut v = vec![(big, u32::MAX); h];
        let mut last: Option<usize> = None;
        for y in 0..h { if a[y * w + x] >= 0.5 { last = Some(y) } if let Some(l) = last { v[y] = ((y - l) as f32, l as u32) } }
        last = None;
        for y in (0..h).rev() { if a[y * w + x] >= 0.5 { last = Some(y) } if let Some(l) = last { let d = (l - y) as f32; if d < v[y].0 { v[y] = (d, l as u32) } } }
        v
    }).collect();
    for (x, c) in col.iter().enumerate() { for (y, v) in c.iter().enumerate() { g[y * w + x] = v.0; who[y * w + x] = v.1 } }
    let mut o = vec![0f32; w * h];
    o.par_chunks_mut(w).enumerate().for_each(|(y, r)| {
        let f = |x: usize| { let v = g[y * w + x]; if v >= big { big } else { v * v } };
        let (mut v, mut z) = (Vec::<usize>::with_capacity(w), Vec::<f32>::with_capacity(w));
        for q in 0..w {
            if f(q) >= big { continue }
            loop {
                let Some(&p) = v.last() else { v.push(q); z.push(f32::MIN); break };
                let s = ((f(q) + (q * q) as f32) - (f(p) + (p * p) as f32)) / (2. * (q - p) as f32);
                if s <= *z.last().unwrap() { v.pop(); z.pop(); } else { v.push(q); z.push(s); break }
            }
        }
        if v.is_empty() { r.fill(big); return }
        let mut k = 0;
        for (x, t) in r.iter_mut().enumerate() {
            while k + 1 < v.len() && z[k + 1] <= x as f32 { k += 1 }
            let p = v[k];
            let d = ((x as f32 - p as f32).powi(2) + f(p)).sqrt();
            // Titik tepi yang hanya tertutup sebagian sedikit lebih dekat ke luar.
            let c = a[who[y * w + p] as usize * w + p];
            *t = if d <= 0. { 0. } else if d > lim + 2. { big } else { d + 0.5 - c.min(1.) };
        }
    });
    o
}
/// Bentuk melebar sejauh `r` piksel (menyusut bila negatif), dengan lingkaran yang benar dan tepi halus.
fn widen(b: &Buf, r: f32) -> Buf {
    if r.abs() < 0.01 { return b.clone() }
    let src: Vec<f32> = if r > 0. { b.px.iter().map(|p| p[3]).collect() } else { b.px.iter().map(|p| 1. - p[3]).collect() };
    let d = far(&src, b.w, b.h, r.abs());
    let mut o = b.like();
    o.px.par_iter_mut().zip(&d).enumerate().for_each(|(i, (q, d))| { let v = (r.abs() + 0.5 - d).clamp(0., 1.).max(src[i]); *q = [if r > 0. { v } else { 1. - v }; 4] });
    o
}
/// Cakupan yang dilebarkan dulu lalu diburamkan; sebagian kecil cakupan pun dihitung sebagai bentuk saat melebar.
fn cover(a: &Buf, size: f32, sp: f32) -> Buf {
    if sp <= 0. || size <= 0. { return soft(a, size) }
    let mut g = a.clone();
    g.map(|_, _, p| [(p[3] * 128.).min(1.); 4]);
    soft(&widen(&g, size * sp), size * (1. - sp))
}
/// Kebalikannya untuk gaya di dalam layer: bentuk menyusut dulu.
fn inner(a: &Buf, size: f32, ch: f32) -> Buf { if ch <= 0. || size <= 0. { soft(a, size) } else { soft(&widen(a, -size * ch), size * (1. - ch)) } }
/// Blur berukuran `size` seperti di Photoshop: seluruh pudarnya kira-kira selebar itu.
fn soft(b: &Buf, size: f32) -> Buf { if size > 0.3 { gauss(b, size * 0.45, size * 0.45, true) } else { b.clone() } }
fn noise(x: usize, y: usize, k: f32) -> f32 { if k <= 0. { 1. } else { 1. - k * bm_core::noise::rnd(bm_core::noise::hash((x as u64) << 32 | y as u64), 3) as f32 } }
/// Geseran bayangan dari arah cahaya; derajat berlawanan jarum jam dari kanan.
fn cast(a: f32, d: f32) -> [f32; 2] { let a = a.to_radians(); [-a.cos() * d, a.sin() * d] }

pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let on: Vec<&Group> = p.group.groups().filter(|g| g.enabled).collect();
    let get = |k: &str| on.iter().find(|g| g.kind == k).map(|g| Params { group: g, ..*p });
    let s = b.scale;
    let fo = (p.f("fill") / 100.).clamp(0., 1.);
    let (ga, gh) = (p.f("angle"), p.f("alt"));
    let light = |q: &Params| if q.b("global") { ga } else { q.f("angle") };
    // Ruang tambahan untuk gaya yang keluar dari layer.
    let pad = on.iter().map(|g| { let q = Params { group: g, ..*p }; match g.kind.as_str() { "style.shadow" => q.f("dist") + q.f("size") * 1.3, "style.glow" => q.f("size") * 1.3, "style.stroke" => q.f("size"), "style.bevel" => q.f("size") * 1.3, "style.ishadow" | "style.iglow" | "style.satin" => q.f("size") + 2., _ => 0. } }).fold(0f32, f32::max);
    let pad = (pad * s).min(4000.);
    let b = if pad > 0. { b.pad(pad.ceil() as usize + 2) } else { b };
    let a0 = alpha(&b);
    let w = b.w;
    let mut under = b.like();
    let lay = |under: &mut Buf, c: Px, op: f32, m: &(dyn Fn(usize, usize) -> f32 + Sync), ns: f32| under.px.par_chunks_mut(w).enumerate().for_each(|(y, r)| for (x, q) in r.iter_mut().enumerate() { let v = m(x, y) * op * noise(x, y, ns); if v > 0. { *q = over(premul(c, v), *q) } });
    if let Some(q) = get("style.shadow") {
        let (size, sp) = (q.f("size") * s, q.f("spread") / 100.);
        let g = cover(&a0, size, sp);
        let o = cast(light(&q), q.f("dist") * s);
        let knock = q.b("knock");
        lay(&mut under, q.c("color"), q.f("opacity") / 100., &|x, y| { let v = g.sample(x as f32 + 0.5 - o[0], y as f32 + 0.5 - o[1])[3]; if knock { v * (1. - a0.px[y * w + x][3]) } else { v } }, q.f("noise") / 100.);
    }
    if let Some(q) = get("style.glow") {
        let (size, sp) = (q.f("size") * s, q.f("spread") / 100.);
        let precise = q.i("tech") == 1;
        let g = if precise {
            let mut t = a0.clone();
            t.map(|_, _, p| [(p[3] > 0.) as u8 as f32; 4]);
            let d = far(&t.px.iter().map(|p| p[3]).collect::<Vec<_>>(), w, b.h, size + 2.);
            t.px.iter_mut().zip(&d).for_each(|(p, d)| *p = [(1. - (d + 0.5 - size * sp).max(0.) / (size * (1. - sp) + 1.)).clamp(0., 1.) * 0.5; 4]);
            t
        } else { cover(&a0, size, sp) };
        let rng = (q.f("range") / 100.).max(0.02);
        lay(&mut under, q.c("color"), q.f("opacity") / 100., &|x, y| (g.px[y * w + x][3] / rng).min(1.) * (1. - a0.px[y * w + x][3]), q.f("noise") / 100.);
    }
    let mut top = b.clone();
    if fo < 1. { top.map(|_, _, q| mul(q, fo)) }
    // Gaya di dalam layer, dari bawah ke atas.
    let put = |top: &mut Buf, m: Blend, f: &(dyn Fn(usize, usize, f32) -> (Px, f32) + Sync)| top.px.par_chunks_mut(w).enumerate().for_each(|(y, r)| for (x, q) in r.iter_mut().enumerate() { let a = a0.px[y * w + x][3]; if a <= 0. { continue } let (c, v) = f(x, y, a); if v > 0. { let k = premul(c, v.min(1.)); *q = if m == Blend::Normal { over(k, *q) } else { blend(m, *q, k, 0.5) } } });
    let (lw, lh) = (cx.size[0] as f32 * s, cx.size[1] as f32 * s);
    if let Some(q) = get("style.gradient") {
        // Dipaskan ke isi layer bila Align With Layer menyala.
        let (mut x0, mut y0, mut x1, mut y1) = (-b.ox as f32, -b.oy as f32, lw - b.ox as f32, lh - b.oy as f32);
        if q.b("align") {
            let (mut u0, mut v0, mut u1, mut v1) = (w, b.h, 0, 0);
            for (i, p) in a0.px.iter().enumerate() { if p[3] > 0.02 { let (x, y) = (i % w, i / w); u0 = u0.min(x); u1 = u1.max(x + 1); v0 = v0.min(y); v1 = v1.max(y + 1) } }
            if u1 > u0 { (x0, y0, x1, y1) = (u0 as f32, v0 as f32, u1 as f32, v1 as f32) }
        }
        let of = q.v2("offset");
        let (cx, cy) = ((x0 + x1) / 2. + of[0] as f32 / 100. * (x1 - x0), (y0 + y1) / 2. + of[1] as f32 / 100. * (y1 - y0));
        let t = q.f("angle").to_radians();
        let (sn, cs) = (-t.sin(), t.cos());
        let k = (q.f("scale") / 100.).max(0.01);
        // Panjang gradien = potongan garis arah itu di dalam kotak.
        let half = ((x1 - x0) / cs.abs().max(1e-4)).min((y1 - y0) / sn.abs().max(1e-4)) / 2. * k;
        let st = bm_core::value::gradient(q.get("grad").text());
        let al = Some(bm_core::value::gradient(q.get("alpha").text())).filter(|a| a.iter().any(|s| s.1[0] < 0.999));
        let (ty, rev, op) = (q.i("style"), q.b("reverse"), q.f("opacity") / 100.);
        put(&mut top, mode(&q, "blend"), &|x, y, a| {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let (u, v) = ((dx * cs + dy * sn) / half.max(1e-3), (-dx * sn + dy * cs) / half.max(1e-3));
            let f = match ty { 0 => u * 0.5 + 0.5, 1 => u.hypot(v), 2 => (v.atan2(u) / std::f32::consts::TAU).rem_euclid(1.), 3 => u.abs(), _ => u.abs() + v.abs() }.clamp(0., 1.);
            let f = if rev { 1. - f } else { f };
            let c = bm_core::value::gradient_at(&st, f);
            ([c[0], c[1], c[2], 1.], op * a * al.as_ref().map_or(1., |s| bm_core::value::gradient_at(s, f)[0]))
        });
    }
    if let Some(q) = get("style.color") { let (c, op) = (q.c("color"), q.f("opacity") / 100.); put(&mut top, mode(&q, "blend"), &|_, _, a| (c, op * a)) }
    if let Some(q) = get("style.satin") {
        let g = soft(&a0, q.f("size") * s);
        let o = cast(q.f("angle"), q.f("dist") * s);
        let (c, op, inv) = (q.c("color"), q.f("opacity") / 100., q.b("invert"));
        put(&mut top, mode(&q, "blend"), &|x, y, a| { let (x, y) = (x as f32 + 0.5, y as f32 + 0.5); let d = (g.sample(x - o[0], y - o[1])[3] - g.sample(x + o[0], y + o[1])[3]).abs(); (c, (if inv { 1. - d } else { d }) * op * a) });
    }
    if let Some(q) = get("style.iglow") {
        let (size, ch) = (q.f("size") * s, q.f("choke") / 100.);
        let g = inner(&a0, size, ch);
        let (c, op, mid, rng, ns) = (q.c("color"), q.f("opacity") / 100., q.i("source") == 1, (q.f("range") / 100.).max(0.02), q.f("noise") / 100.);
        put(&mut top, mode(&q, "blend"), &|x, y, a| { let v = g.px[y * w + x][3]; let v = if mid { v } else { 1. - v }; (c, (v / rng).min(1.) * op * a * noise(x, y, ns)) });
    }
    if let Some(q) = get("style.ishadow") {
        let (size, ch) = (q.f("size") * s, q.f("choke") / 100.);
        let g = inner(&a0, size, ch);
        let o = cast(light(&q), q.f("dist") * s);
        let (c, op, ns) = (q.c("color"), q.f("opacity") / 100., q.f("noise") / 100.);
        put(&mut top, mode(&q, "blend"), &|x, y, a| (c, (1. - g.sample(x as f32 + 0.5 - o[0], y as f32 + 0.5 - o[1])[3]) * op * a * noise(x, y, ns)));
    }
    let mut outer: Vec<(Blend, Vec<Px>)> = vec![];
    if let Some(q) = get("style.bevel") {
        let size = (q.f("size") * s).max(0.5);
        let (st, tech) = (q.i("style"), q.i("tech"));
        // Ketinggian: halus dari blur, atau lereng lurus dari tepi yang ditumpuk.
        let h: Vec<f32> = if tech == 0 { { let r = size * if st >= 2 { 0.48 } else { 1.1 }; soft(&soft(&a0, r), r * 0.7) }.px.iter().map(|p| p[3]).collect() } else {
            // Lereng lurus: tinggi sebanding dengan jarak dari tepi.
            let side = |sg: f32| -> Vec<f32> {
                let src: Vec<f32> = a0.px.iter().map(|p| if sg > 0. { p[3] } else { 1. - p[3] }).collect();
                let d = far(&src, w, b.h, size);
                d.iter().map(|d| { let v = (d / size).clamp(0., 1.); if sg > 0. { 1. - v } else { v } }).collect()
            };
            let (i, o) = (if st != 0 { side(-1.) } else { vec![1.; a0.px.len()] }, if st != 1 { side(1.) } else { vec![1.; a0.px.len()] });
            let v: Vec<f32> = i.iter().zip(&o).map(|(a, b)| match st { 0 => *b, 1 => *a, _ => (a + b) / 2. }).collect();
            if tech == 2 { let mut g = a0.clone(); g.px.iter_mut().zip(&v).for_each(|(p, v)| *p = [*v; 4]); gauss(&g, size * 0.12, size * 0.12, true).px.iter().map(|p| p[3]).collect() } else { v }
        };
        let (an, al) = if q.b("global") { (ga, gh) } else { (q.f("angle"), q.f("alt")) };
        let (an, al) = (an.to_radians(), al.clamp(0., 90.).to_radians());
        let l = [an.cos() * al.cos(), -an.sin() * al.cos(), al.sin()];
        let k = q.f("depth") / 100. * size * if q.i("dir") == 1 { -1. } else { 1. } * if tech == 0 { 1.6 } else { 1. } * if st >= 2 { 0.5 } else { 1. };
        let bh = b.h;
        let mut sh: Vec<f32> = (0..h.len()).into_par_iter().map(|i| {
            let (x, y) = (i % w, i / w);
            let at = |x: usize, y: usize| h[y.min(bh - 1) * w + x.min(w - 1)];
            let g = [(at(x + 1, y) - at(x.saturating_sub(1), y)) / 2. * k, (at(x, y + 1) - at(x, y.saturating_sub(1))) / 2. * k];
            // Pillow Emboss: sisi luar ditekan ke arah sebaliknya.
            let g = if st == 3 && a0.px[i][3] < 0.5 { [-g[0], -g[1]] } else { g };
            let n = (g[0] * g[0] + g[1] * g[1] + 1.).sqrt();
            (-g[0] * l[0] - g[1] * l[1] + l[2]) / n - l[2]
        }).collect();
        let so = q.f("soften") * s;
        if so > 0.3 { let mut g = a0.clone(); g.px.iter_mut().zip(&sh).for_each(|(p, v)| *p = [*v; 4]); sh = gauss(&g, so * 0.5, so * 0.5, true).px.iter().map(|p| p[0]).collect() }
        let (hi, lo) = ((1. - l[2]).max(0.15), l[2].max(0.15));
        let sides = [(1f32, mode(&q, "hi_mode"), q.c("hi_color"), q.f("hi_op") / 100., hi), (-1., mode(&q, "lo_mode"), q.c("lo_color"), q.f("lo_op") / 100., lo)];
        for (sg, m, c, op, full) in sides {
            let v = |i: usize| (sh[i] * sg / full).clamp(0., 1.) * op;
            if st != 0 { put(&mut top, m, &|x, y, a| (c, v(y * w + x) * a)) }
            if st != 1 { outer.push((m, (0..sh.len()).map(|i| premul(c, v(i) * (1. - a0.px[i][3]))).collect())) }
        }
    }
    let mut o = under;
    for (m, v) in &outer { o.px.par_iter_mut().zip(v).for_each(|(q, k)| if k[3] > 0. { *q = if q[3] > 0. && *m != Blend::Normal { let r = blend(*m, *q, *k, 0.5); [r[0], r[1], r[2], r[3]] } else { over(*k, *q) } }) }
    o.px.par_iter_mut().zip(&top.px).for_each(|(q, t)| *q = over(*t, *q));
    if let Some(q) = get("style.stroke") {
        let r = q.f("size") * s;
        let (c, op, m) = (q.c("color"), q.f("opacity") / 100., mode(&q, "blend"));
        let (ro, ri) = match q.i("pos") { 0 => (r, 0.), 1 => (0., r), _ => (r / 2., r / 2.) };
        let (g, n) = (widen(&a0, ro), widen(&a0, -ri));
        o.px.par_iter_mut().zip(g.px.par_iter().zip(&n.px)).for_each(|(q, (g, n))| { let v = (g[3] - n[3]).clamp(0., 1.) * op; if v > 0. { let k = premul(c, v); *q = if m == Blend::Normal { over(k, *q) } else { blend(m, *q, k, 0.5) } } });
    }
    o
}
