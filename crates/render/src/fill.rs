//! Content-Aware Fill: daerah transparan diisi dari frame lain yang memperlihatkan latarnya,
//! lalu sisanya disusun dari tekstur di sekitarnya.
use crate::buf::{gauss, luma, mix, smooth, Buf, Px};
use crate::fx::{at_time, Ctx};
use crate::vfx::source_fps;
use bm_core::eval::Params;
use bm_vision::flow::{corners, lk};
use bm_vision::img::{Gray, Pyr};
use bm_vision::planar::{ap, robust, Motion};
use glam::{DMat3, DVec2};
use rayon::prelude::*;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Sisi terpanjang gambar untuk mengukur gerak latar.
const WORK: usize = 640;
/// Isian frame acuan, dipakai ulang oleh semua frame lain supaya teksturnya tidak berganti-ganti.
static ANCHOR: Mutex<VecDeque<(u64, Arc<Buf>)>> = Mutex::new(VecDeque::new());

struct Shot {
    b: Buf,
    /// Piksel yang isinya boleh dipercaya.
    ok: Vec<bool>,
    pyr: Pyr,
    k: f32,
}
impl Shot {
    fn new(b: Buf, grow: f32) -> Shot {
        // Tepi lubang dilebarkan supaya bayangan dan sisa objek di pinggirnya ikut terganti.
        let r = (grow * b.scale).max(0.);
        let soft = if r > 0.5 { Some(gauss(&b, r / 1.7, r / 1.7, true)) } else { None };
        let ok = (0..b.px.len()).into_par_iter().map(|i| b.px[i][3] > 0.985 && soft.as_ref().is_none_or(|s| s.px[i][3] > 0.985)).collect();
        let k = (WORK as f32 / b.w.max(b.h) as f32).min(1.);
        let (w, h) = (((b.w as f32 * k) as usize).max(1), ((b.h as f32 * k) as usize).max(1));
        let g = Gray { w: b.w, h: b.h, d: b.px.iter().map(|p| luma(*p)).collect() };
        let g = if k < 1. { let g = if k < 0.55 { g.blur3().blur3() } else { g.blur3() }; Gray::from_fn(w, h, |x, y| g.sample((x as f32 + 0.5) / k - 0.5, (y as f32 + 0.5) / k - 0.5)) } else { g };
        Shot { pyr: Pyr::new(g, 16), ok, b, k }
    }
    fn good(&self, x: f32, y: f32) -> bool {
        let (i, j) = (x.floor(), y.floor());
        i >= 0. && j >= 0. && (i as usize) + 1 < self.b.w && (j as usize) + 1 < self.b.h && { let k = j as usize * self.b.w + i as usize; self.ok[k] && self.ok[k + 1] && self.ok[k + self.b.w] && self.ok[k + self.b.w + 1] }
    }
}
/// Gerak latar dari `a` ke `b` dalam piksel gambar kerja, dari titik-titik di luar lubang keduanya.
fn motion(a: &Shot, b: &Shot, guess: &DMat3) -> Option<DMat3> {
    let ok = |s: &Shot, x: f32, y: f32| s.good((x + 0.5) / s.k - 0.5, (y + 0.5) / s.k - 0.5);
    let p = corners(&a.pyr.0[0], 420, 9., &|x, y| ok(a, x, y), &[]);
    let v: Vec<(DVec2, DVec2)> = p.par_iter().filter_map(|p| {
        let q = DVec2::new(p[0] as f64, p[1] as f64);
        let g = ap(guess, q);
        let (r, s) = lk(&a.pyr, &b.pyr, *p, [g.x as f32, g.y as f32], 7, None)?;
        (s > 0.8 && ok(b, r[0], r[1])).then_some((q, DVec2::new(r[0] as f64, r[1] as f64)))
    }).collect();
    if v.len() < 6 { return if a.pyr.0[0].d.iter().zip(&b.pyr.0[0].d).filter(|(a, b)| (*a - *b).abs() > 0.03).count() * 50 < a.pyr.0[0].d.len() { Some(DMat3::IDENTITY) } else { None } }
    let (h, on) = robust(if v.len() > 30 { Motion::Perspective } else { Motion::Similarity }, &v, 1.2)?;
    // Terlalu sedikit titik yang sepakat berarti geraknya bukan satu bidang.
    (on.iter().filter(|o| **o).count() * 3 > v.len()).then_some(h)
}
struct Work {
    out: Buf,
    done: Vec<bool>,
}
impl Work {
    fn left(&self) -> usize {
        self.done.iter().filter(|d| !**d).count()
    }
    /// Isi sisa lubang dengan `s` lewat `h` (piksel gambar kerja `cur` ke gambar kerja `s`).
    fn take(&mut self, cur: &Shot, s: &Shot, h: &DMat3, relight: bool) {
        let (w, k, z) = (cur.b.w, cur.k as f64, s.k as f64);
        let pick = |i: usize| {
            let q = ap(h, DVec2::new((i % w) as f64 + 0.5, (i / w) as f64 + 0.5) * k - 0.5);
            let (x, y) = (((q.x + 0.5) / z) as f32, ((q.y + 0.5) / z) as f32);
            s.good(x - 0.5, y - 0.5).then(|| s.b.sample(x, y))
        };
        let hit: Vec<Option<Px>> = (0..cur.b.px.len()).into_par_iter().map(|i| if self.done[i] && !cur.ok[i] { None } else { pick(i) }).collect();
        if !hit.iter().zip(&self.done).any(|(h, d)| h.is_some() && !d) { return }
        // Selisih terang diukur di sekitar lubang, lalu dilanjutkan halus ke dalam.
        let area = self.done.iter().zip(&cur.ok).filter(|(d, o)| !**d || !**o).count() as f32;
        let rad = (area.sqrt() * 0.35).clamp(6., 160.);
        let mut d = cur.b.like();
        d.px.par_iter_mut().enumerate().for_each(|(i, o)| if let (true, Some(h)) = (cur.ok[i], hit[i]) { let c = cur.b.px[i]; *o = [c[0] - h[0], c[1] - h[1], c[2] - h[2], 1.] });
        let n = d.px.iter().filter(|p| p[3] > 0.).count().max(1) as f32;
        let err = d.px.iter().filter(|p| p[3] > 0.).map(|p| ((p[0].abs() + p[1].abs() + p[2].abs()) / 3.).min(0.5)).sum::<f32>() / n;
        // Ganti adegan atau gerak yang salah ukur: isinya tidak dipakai.
        if err > 0.14 { return }
        let e = relight.then(|| gauss(&d, rad, rad, false));
        for i in 0..self.done.len() {
            if self.done[i] { continue }
            let Some(h) = hit[i] else { continue };
            let g = e.as_ref().map_or([0.; 4], |e| e.px[i]);
            let q = 1. / g[3].max(0.004);
            let c = |j: usize| (h[j] + (g[j] * q).clamp(-0.25, 0.25)).max(0.);
            self.out.px[i] = [c(0), c(1), c(2), 1.];
            self.done[i] = true;
        }
    }
}
/// Lubang yang tersisa disusun dari tambalan tekstur, dari kasar ke halus.
fn synth(b: &Buf, done: &[bool], seed: u64) -> Buf {
    let hole = done.iter().filter(|d| !**d).count();
    if hole == 0 || hole == done.len() { return b.clone() }
    let mut lv = vec![(b.clone(), done.to_vec())];
    while lv.len() < 7 {
        let (a, m) = &lv[lv.len() - 1];
        if a.w.min(a.h) < 48 || m.iter().filter(|d| !**d).count() < 120 { break }
        let (w, h) = (a.w / 2, a.h / 2);
        let mut o = Buf::new(w, h, 1.);
        let mut d = vec![false; w * h];
        for y in 0..h { for x in 0..w {
            let (mut s, mut n) = ([0f32; 4], 0f32);
            for (u, v) in [(0, 0), (1, 0), (0, 1), (1, 1)] { let i = (y * 2 + v) * a.w + x * 2 + u; if m[i] { n += 1.; for c in 0..4 { s[c] += a.px[i][c] } } }
            if n > 0. { o.px[y * w + x] = s.map(|v| v / n) }
            d[y * w + x] = n == 4.;
        } }
        lv.push((o, d));
    }
    const R: i32 = 3;
    let mut near: Option<(Vec<[i32; 2]>, usize, usize, Buf)> = None;
    for (z, (a, m)) in lv.iter().enumerate().rev() {
        let (w, h) = (a.w as i32, a.h as i32);
        let mut img = a.clone();
        // Pusat tambalan sumber yang seluruhnya berisi gambar asli.
        let mut sum = vec![0u32; ((w + 1) * (h + 1)) as usize];
        for y in 0..h { for x in 0..w { let i = |x: i32, y: i32| (y * (w + 1) + x) as usize; sum[i(x + 1, y + 1)] = sum[i(x, y + 1)] + sum[i(x + 1, y)] - sum[i(x, y)] + !m[(y * w + x) as usize] as u32 } }
        let whole = |p: [i32; 2]| { let (x, y) = (p[0], p[1]); if x < R || y < R || x >= w - R || y >= h - R { return false } let i = |x: i32, y: i32| (y * (w + 1) + x) as usize; sum[i(x + R + 1, y + R + 1)] + sum[i(x - R, y - R)] == sum[i(x - R, y + R + 1)] + sum[i(x + R + 1, y - R)] };
        let todo: Vec<i32> = (0..w * h).filter(|i| !m[*i as usize]).collect();
        let src: Vec<i32> = (0..w * h).filter(|i| whole([i % w, i / w])).collect();
        if src.is_empty() { continue }
        let rnd = |k: u64| bm_core::noise::hash(seed ^ k.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (z as u64) << 50);
        let mut nn = vec![[0i32; 2]; (w * h) as usize];
        match &near {
            Some((pn, pw, ph, prev)) => for i in &todo {
                let (x, y) = (i % w, i / w);
                let (u, v) = (((x / 2) as usize).min(pw - 1), ((y / 2) as usize).min(ph - 1));
                let q = pn[v * pw + u];
                let c = [q[0] * 2 + (x & 1), q[1] * 2 + (y & 1)];
                nn[*i as usize] = if whole(c) { c } else { let s = src[(rnd(*i as u64) % src.len() as u64) as usize]; [s % w, s / w] };
                img.px[*i as usize] = prev.px[v * pw + u];
            },
            None => {
                // Tingkat terkasar dimulai dari warna sekeliling yang merembes ke dalam.
                let mut e = a.clone();
                for (p, ok) in e.px.iter_mut().zip(m) { if !*ok { *p = [0.; 4] } }
                for r in [2., 5., 12., 40.] { let g = gauss(&e, r, r, false); for i in &todo { let i = *i as usize; if img.px[i][3] < 0.5 || r == 2. { let q = g.px[i]; if q[3] > 0.01 { img.px[i] = q.map(|v| v / q[3]) } } } }
                for i in &todo { let s = src[(rnd(*i as u64) % src.len() as u64) as usize]; nn[*i as usize] = [s % w, s / w] }
            }
        }
        let dist = |img: &Buf, x: i32, y: i32, q: [i32; 2], best: f32| {
            let (mut s, mut n) = (0f32, 0f32);
            for v in -R..=R {
                for u in -R..=R {
                    let (px, py) = (x + u, y + v);
                    if px < 0 || py < 0 || px >= w || py >= h { continue }
                    let i = (py * w + px) as usize;
                    // Piksel asli lebih menentukan daripada isian sementara.
                    let k = if m[i] { 3. } else { 1. };
                    let (a, b) = (img.px[i], img.px[((q[1] + v) * w + q[0] + u) as usize]);
                    s += k * ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2));
                    n += k;
                }
                if s > best * 147. { return f32::MAX }
            }
            s / n.max(1.)
        };
        let rounds = if z == 0 && lv.len() > 1 { 2 } else { 5 };
        for it in 0..rounds {
            // Tetangga menularkan sumbernya; setiap baris dikerjakan terpisah dari salinan putaran sebelumnya.
            for sweep in 0..3 {
                let old = nn.clone();
                let new: Vec<[i32; 2]> = todo.par_iter().map(|i| {
                    let (x, y) = (i % w, i / w);
                    let q = old[*i as usize];
                    let mut top = (dist(&img, x, y, q, f32::MAX), q);
                    let test = |top: &mut (f32, [i32; 2]), c: [i32; 2]| if whole(c) { let e = dist(&img, x, y, c, top.0); if e < top.0 { *top = (e, c) } };
                    for st in [1, 4 >> sweep.min(2)] { for (u, v) in [(-st, 0), (st, 0), (0, -st), (0, st)] {
                        let (a, b) = (x + u, y + v);
                        if a >= 0 && b >= 0 && a < w && b < h && !m[(b * w + a) as usize] { let c = old[(b * w + a) as usize]; test(&mut top, [c[0] - u, c[1] - v]) }
                    } }
                    let mut r = w.max(h);
                    let base = top.1;
                    let mut k = 0;
                    while r >= 1 { let e = rnd((*i as u64) << 20 ^ (it as u64) << 12 ^ (sweep as u64) << 8 ^ k); let f = |s: u32| ((e >> s) % (2 * r as u64 + 1)) as i32 - r; test(&mut top, [base[0] + f(0), base[1] + f(32)]); r /= 3; k += 1 }
                    top.1
                }).collect();
                for (i, q) in todo.iter().zip(new) { nn[*i as usize] = q }
            }
            // Warna baru adalah rata-rata semua tambalan yang menutupinya, condong ke yang paling cocok.
            let new: Vec<Px> = todo.par_iter().map(|i| {
                let (x, y) = (i % w, i / w);
                let (mut s, mut n) = ([0f32; 4], 0f32);
                for v in -R..=R { for u in -R..=R {
                    let (a, b) = (x + u, y + v);
                    if a < 0 || b < 0 || a >= w || b >= h || m[(b * w + a) as usize] { continue }
                    let q = nn[(b * w + a) as usize];
                    let c = img.px[((q[1] - v) * w + q[0] - u) as usize];
                    let k = (-((u * u + v * v) as f32) / if z == 0 { 2. } else { 5. }).exp();
                    for j in 0..4 { s[j] += c[j] * k }
                    n += k;
                } }
                if n > 0. { s.map(|v| v / n) } else { img.px[*i as usize] }
            }).collect();
            for (i, p) in todo.iter().zip(new) { img.px[*i as usize] = p }
        }
        near = Some((nn, w as usize, h as usize, img));
    }
    match near { Some((_, w, h, i)) if (w, h) == (b.w, b.h) => Buf { px: i.px, ..b.clone() }, _ => b.clone() }
}
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    solve(b, p, cx, true)
}
fn solve(b: Buf, p: &Params, cx: &Ctx, outer: bool) -> Buf {
    let clear = b.px.par_iter().filter(|q| q[3] < 0.985).count();
    if clear == 0 || clear == b.px.len() { return b }
    let (grow, light, method) = (p.f("grow"), p.b("light"), p.i("method"));
    let cur = Shot::new(b, grow);
    let mut w = Work { out: cur.b.clone(), done: cur.ok.clone() };
    let fps = source_fps(cx.r.proj, cx.comp, cx.layer);
    if fps > 0. && method == 0 {
        let reach = p.f("range").max(0.) as i64;
        let mut hs = [DMat3::IDENTITY; 2];
        let mut dead = [false; 2];
        for d in [1i64, 2, 3, 5, 8, 12, 17, 24, 34, 48, 68, 96, 136, 200].into_iter().filter(|d| *d <= reach) {
            for (s, sg) in [-1i64, 1].into_iter().enumerate() {
                let t = cx.t + (sg * d) as f64 / fps;
                if dead[s] || w.left() == 0 || !cx.layer.active(t) { continue }
                let Some(o) = at_time(cx, t, cur.b.scale).filter(|o| (o.w, o.h, o.ox, o.oy) == (cur.b.w, cur.b.h, cur.b.ox, cur.b.oy)) else { continue };
                let o = Shot::new(o, grow);
                // Tebakan awal dari jarak sebelumnya supaya gerak panjang tetap terkejar.
                match motion(&cur, &o, &hs[s]) { Some(h) => { hs[s] = h; w.take(&cur, &o, &h, light) } None => dead[s] = true }
            }
        }
    }
    if w.left() > 0 {
        // Yang tidak pernah terlihat: susun sekali di frame acuan, lalu ikuti gerak latarnya.
        let ta = cx.layer.tin.max(cx.comp.work.0).max(0.) + 0.5 / fps.max(1.);
        if outer && fps > 0. && (cx.t - ta).abs() > 0.4 / fps && cx.layer.active(ta) {
            if let Some(a) = at_time(cx, ta, cur.b.scale).filter(|a| (a.w, a.h, a.ox, a.oy) == (cur.b.w, cur.b.h, cur.b.ox, cur.b.oy)) {
                let raw = Shot::new(a.clone(), grow);
                let key = a.px.iter().step_by(7).flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, v| (h ^ v.to_bits() as u64).wrapping_mul(0x100_0000_01b3)) ^ (grow.to_bits() as u64) << 7 ^ (p.f("range").to_bits() as u64) << 21 ^ (method as u64) << 3 ^ light as u64 ^ p.n("seed") as u64;
                let hit = ANCHOR.lock().unwrap().iter().find(|x| x.0 == key).map(|x| x.1.clone());
                let full = hit.unwrap_or_else(|| {
                    let cy = Ctx { r: cx.r, comp: cx.comp, layer: cx.layer, t: ta, size: cx.size, depth: cx.depth, index: cx.index };
                    let f = Arc::new(solve(a, &Params { t: ta, ..*p }, &cy, false));
                    let mut q = ANCHOR.lock().unwrap();
                    q.push_back((key, f.clone()));
                    if q.len() > 6 { q.pop_front(); }
                    f
                });
                if let Some(h) = far(cx, &cur, &raw, ta, fps, grow) {
                    let whole = Shot { ok: vec![true; full.px.len()], b: (*full).clone(), pyr: raw.pyr, k: raw.k };
                    w.take(&cur, &whole, &h, light);
                }
            }
        }
        if w.left() > 0 { w.out = synth(&w.out, &w.done, p.n("seed") as u64) }
    }
    // Sambungan dihaluskan hanya di dalam lubang yang dilebarkan; piksel asli di luar tidak disentuh.
    let view = p.i("view");
    let mut o = cur.b.clone();
    let fe = (p.f("feather") * o.scale).max(0.3);
    let mut e = o.like();
    e.px.par_iter_mut().zip(&cur.ok).for_each(|(e, k)| if !*k { *e = [1.; 4] });
    let e = gauss(&e, fe, fe, true);
    let wd = o.w;
    o.map(|x, y, q| {
        let i = y * wd + x;
        let k = if cur.ok[i] { 0. } else { smooth(0.25, 0.75, e.px[i][3]).max(1. - q[3]) };
        let f = w.out.px[i];
        match view { 1 => [f[0] * k, f[1] * k, f[2] * k, k], _ => { let f = [f[0], f[1], f[2], 1.]; if q[3] >= 0.985 { mix(q, f, k) } else { let r = 1. - k; [q[0] * r + f[0] * k, q[1] * r + f[1] * k, q[2] * r + f[2] * k, q[3] * r + k] } } }
    });
    o
}
/// Gerak dari frame ini ke frame acuan yang mungkin jauh, dirangkai lewat beberapa frame antara.
fn far(cx: &Ctx, cur: &Shot, end: &Shot, ta: f64, fps: f64, grow: f32) -> Option<DMat3> {
    if let Some(h) = motion(cur, end, &DMat3::IDENTITY) { return Some(h) }
    let n = (((cx.t - ta).abs() * fps / 6.).ceil() as usize).clamp(2, 40);
    let mut h = DMat3::IDENTITY;
    let mut last: Option<Shot> = None;
    for i in 1..=n {
        let next = if i == n { None } else { Some(Shot::new(at_time(cx, cx.t + (ta - cx.t) * i as f64 / n as f64, cur.b.scale)?, grow)) };
        let m = motion(last.as_ref().unwrap_or(cur), next.as_ref().unwrap_or(end), &DMat3::IDENTITY)?;
        h = m * h;
        last = next;
    }
    Some(h)
}
