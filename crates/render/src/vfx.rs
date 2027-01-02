//! Seleksi Kuas, Pelacak Bidang, dan Pelacak Kamera: efek di renderer serta proses yang mengisi datanya.
use crate::buf::{self, luma, mix, mul, over, premul, unmul};
use crate::fx::{other, quad_homography, Ctx};
use crate::{blend, Buf, ContentCache, Media, Renderer};
use bm_core::data::{Blob, Cam, CamPoint, Data, Plane, Roto};
use bm_core::eval::Params;
use bm_core::{Comp, ItemKind, Key, Layer, LayerKind, Project, Value};
use bm_vision::roto::{from_guide, select_with, work_size, Dab, Mask, Propagator, Stroke};
use bm_vision::{camera, planar, Gray, Pyr, Rgb, Tick};
use glam::{DMat3, DVec2, DVec3};
use rayon::prelude::*;
use std::sync::Arc;

// ---------- Waktu sumber ----------
pub fn source_fps(p: &Project, c: &Comp, l: &Layer) -> f64 {
    match &l.kind {
        LayerKind::Item(i) => match p.item(*i).map(|i| &i.kind) { Some(ItemKind::Footage(f)) if f.dur > 0. => f.fps.max(1.), Some(ItemKind::Footage(_)) => 0., Some(ItemKind::Comp(x)) => x.fps, _ => c.fps },
        _ => c.fps,
    }
}
impl Renderer<'_> {
    /// Nomor frame sumber yang tampil pada waktu komposisi `t`; gambar diam selalu 0.
    pub fn source_frame(&self, c: &Comp, l: &Layer, t: f64) -> i64 {
        let f = source_fps(self.proj, c, l);
        if f == 0. { 0 } else { (self.source_time(c, l, t) * f + 1e-3).floor() as i64 }
    }
    /// Rentang frame sumber yang benar-benar dipakai layer di komposisi.
    pub fn source_span(&self, c: &Comp, l: &Layer) -> (i64, i64) {
        let (a, z) = (c.frame_of(l.tin.max(0.) + 1e-6), c.frame_of(l.tout.min(c.dur) - 0.5 / c.fps).max(0));
        let v: Vec<i64> = (a..=z.max(a)).map(|f| self.source_frame(c, l, c.time_of(f))).collect();
        let last = match &l.kind { LayerKind::Item(i) => self.proj.item_size(*i).map_or(i64::MAX, |s| ((s.1 * source_fps(self.proj, c, l)).round() as i64 - 1).max(0)), _ => i64::MAX };
        (v.iter().copied().min().unwrap_or(0).clamp(0, last), v.iter().copied().max().unwrap_or(0).clamp(0, last))
    }
}
/// Satu layer yang dilepas dari waktunya di komposisi, sehingga bisa dibaca per frame sumber.
pub struct Source {
    proj: Project,
    cid: u64,
    lid: u64,
    until: Option<usize>,
    fps: f64,
    pub size: [f64; 2],
}
impl Source {
    /// `fx` = efek pemilik data; hanya efek sebelumnya yang ikut dirender.
    pub fn new(p: &Project, cid: u64, lid: u64, fx: u64) -> Option<Source> {
        let mut p = p.clone();
        let c = p.comp(cid)?;
        let l = c.layer(lid)?;
        let (fps, size) = (source_fps(&p, c, l), p.layer_size(c, l));
        let until = l.effects().position(|e| e.uid == fx).unwrap_or(0);
        let c = p.comp_mut(cid)?;
        c.dur = 1e7;
        let l = c.layer_mut(lid)?;
        (l.start, l.tin, l.tout, l.stretch, l.remap) = (0., 0., 1e7, 100., false);
        // Mask tidak ikut: pelacakan membaca gambar aslinya.
        if let Some(m) = l.root.child_mut("masks") { m.items.clear() }
        Some(Source { proj: p, cid, lid, until: Some(until), fps, size })
    }
    pub fn frame(&self, m: &dyn Media, cache: &ContentCache, k: i64) -> Option<Arc<Buf>> {
        let c = self.proj.comp(self.cid)?;
        let t = if self.fps > 0. { (k as f64 + 0.01) / self.fps } else { 0. };
        Renderer::new(&self.proj, m, cache).layer_content(c, c.layer(self.lid)?, t, 1., 0, self.until)
    }
}
fn rgb(b: &Buf, size: [f64; 2], w: usize, h: usize) -> Rgb {
    let (fw, fh) = (((size[0] * b.scale as f64).round() as usize).max(1), ((size[1] * b.scale as f64).round() as usize).max(1));
    let take = |b: &Buf| { let mut d = vec![[0f32; 3]; b.w * b.h]; d.par_iter_mut().zip(&b.px).for_each(|(o, p)| { let u = unmul(*p); *o = [u[0].clamp(0., 1.), u[1].clamp(0., 1.), u[2].clamp(0., 1.)] }); Rgb { w: b.w, h: b.h, d } };
    let r = if (b.ox, b.oy, b.w, b.h) == (0, 0, fw, fh) { take(b) } else { take(&b.window(0, 0, fw, fh)) };
    r.resize(w, h)
}
fn gray(b: &Buf, k: f32) -> Gray {
    let mut g = Gray { w: b.w, h: b.h, d: b.px.par_iter().map(|p| luma(*p)).collect() };
    let mut s = 1.;
    while s * 0.75 > k { g = g.half(); s /= 2. }
    g
}

// ---------- Seleksi Kuas ----------
/// Terapkan coretan pada frame `k`. `dabs` dalam piksel layer: (x, y, radius).
#[allow(clippy::too_many_arguments)]
pub fn roto_stroke(src: &Source, m: &dyn Media, cache: &ContentCache, old: Option<&Roto>, k: i64, add: bool, dabs: &[[f32; 3]]) -> Result<Roto, String> {
    let (w, h) = work_size(src.size[0] as usize, src.size[1] as usize);
    let b = src.frame(m, cache, k).ok_or("Frame ini tidak bisa dibaca")?;
    let img = rgb(&b, src.size, w, h);
    let s = w as f32 / src.size[0] as f32;
    let mut list = old.and_then(|r| r.strokes.get(&k)).cloned().unwrap_or_default();
    list.push((add, dabs.to_vec()));
    let st: Vec<Stroke> = list.iter().map(|(add, dabs)| Stroke { add: *add, dabs: dabs.iter().map(|d| Dab { x: d[0] * s, y: d[1] * s, r: d[2] * s }).collect() }).collect();
    let prev = old.and_then(|r| r.at(k)).map(|(_, s)| Mask::decode(w, h, s));
    let guide = if prev.is_none() { bm_vision::ai::guided(&img, &st) } else { None };
    let n = select_with(&img, &st, prev.as_ref(), guide.as_ref());
    Ok(keyed(src, old, k, (w, h), n, list))
}
/// Pilih objek utama pada frame `k` tanpa coretan.
pub fn roto_subject(src: &Source, m: &dyn Media, cache: &ContentCache, old: Option<&Roto>, k: i64) -> Result<Roto, String> {
    let (w, h) = work_size(src.size[0] as usize, src.size[1] as usize);
    let b = src.frame(m, cache, k).ok_or("Frame ini tidak bisa dibaca")?;
    let img = rgb(&b, src.size, w, h);
    let n = match bm_vision::ai::subject_fine(&img, bm_vision::ai::FINE_N) {
        Some(g) => bm_vision::roto::from_sharp(&g),
        None => from_guide(&img, &bm_vision::ai::subject(&img).ok_or("Model pengenal objek tidak bisa dijalankan di komputer ini")?),
    };
    if n.count() < w * h / 2000 { return Err("Tidak ada objek yang menonjol di frame ini. Coret objeknya secara manual.".into()) }
    Ok(keyed(src, old, k, (w, h), n, vec![]))
}
/// Tambah atau kurangi benda yang dikurung kotak `b` (piksel layer: kiri, atas, kanan, bawah) pada frame `k`.
#[allow(clippy::too_many_arguments)]
pub fn roto_box(src: &Source, m: &dyn Media, cache: &ContentCache, old: Option<&Roto>, k: i64, add: bool, b: [f32; 4]) -> Result<Roto, String> {
    let (w, h) = work_size(src.size[0] as usize, src.size[1] as usize);
    let f = src.frame(m, cache, k).ok_or("Frame ini tidak bisa dibaca")?;
    let img = rgb(&f, src.size, w, h);
    let (sx, sy) = (w as f32 / src.size[0] as f32, h as f32 / src.size[1] as f32);
    let b = [(b[0] * sx).clamp(0., w as f32), (b[1] * sy).clamp(0., h as f32), (b[2] * sx).clamp(0., w as f32), (b[3] * sy).clamp(0., h as f32)];
    let g = bm_vision::ai::boxed(&img, b).ok_or("Tidak ada benda yang jelas di dalam kotak itu. Kurung bendanya lebih pas, atau pakai coretan.")?;
    let mut n = if bm_vision::ai::fine_ready() { bm_vision::roto::from_sharp(&g) } else { from_guide(&img, &g) };
    if (n.count() as f32) < (b[2] - b[0]) * (b[3] - b[1]) * 0.03 { return Err("Tidak ada benda yang jelas di dalam kotak itu. Kurung bendanya lebih pas, atau pakai coretan.".into()) }
    // Benda sebelumnya dipertahankan, jadi beberapa benda bisa dipilih satu per satu.
    if let Some((_, s)) = old.and_then(|r| r.at(k)) {
        let p = Mask::decode(w, h, s);
        for (o, q) in n.d.iter_mut().zip(&p.d) { *o = if add { *o || *q } else { *q && !*o } }
    } else if !add { return Err("Pilih bendanya dulu, baru kurangi bagian yang tidak perlu".into()) }
    Ok(keyed(src, old, k, (w, h), n, vec![]))
}
/// Jadikan `n` frame kunci dan buang hasil penerusan yang bergantung pada isi lamanya.
fn keyed(src: &Source, old: Option<&Roto>, k: i64, (w, h): (usize, usize), n: Mask, list: Vec<(bool, Vec<[f32; 3]>)>) -> Roto {
    let mut r = old.cloned().unwrap_or(Roto { w, h, fps: src.fps, ..Default::default() });
    (r.w, r.h) = (w, h);
    // Hasil penerusan di sekitar frame ini sudah usang; frame kunci lain tetap.
    let first = r.keys.iter().all(|x| *x >= k);
    let (lo, hi) = r.reach(k);
    let keys = r.keys.clone();
    r.frames.retain(|f, _| keys.contains(f) || (*f < k && !(first && lo.is_none())) || hi.is_some_and(|h| *f > h));
    if !r.keys.contains(&k) { r.keys.push(k); r.keys.sort_unstable() }
    r.frames.insert(k, n.encode());
    r.strokes.insert(k, list);
    r
}
/// Frame dalam rentang yang belum punya seleksi.
pub fn roto_missing(r: &Roto, (a, z): (i64, i64)) -> usize {
    if r.fps == 0. { return 0 }
    ((z - a + 1).max(0) as usize).saturating_sub(r.frames.range(a..=z).count())
}
/// Teruskan seleksi dari frame kunci ke seluruh rentang.
pub fn roto_spread(src: &Source, m: &dyn Media, cache: &ContentCache, old: &Roto, (a, z): (i64, i64), tick: Tick) -> Result<Roto, String> {
    let mut r = old.clone();
    let total = roto_missing(&r, (a, z)).max(1);
    let mut done = 0;
    let get = |k: i64| src.frame(m, cache, k).map(|b| rgb(&b, src.size, old.w, old.h));
    let keys = r.keys.clone();
    let Some(k0) = keys.first().copied() else { return Err("Coret objeknya dulu".into()) };
    for (i, &k) in keys.iter().enumerate() {
        let end = keys.get(i + 1).map_or(z, |n| (n - 1).min(z));
        if (k + 1..=end).all(|f| r.frames.contains_key(&f)) { continue }
        let Some(img) = get(k) else { continue };
        let mut p = Propagator::new(img, Mask::decode(old.w, old.h, &old.frames[&k]));
        for f in k + 1..=end {
            let Some(g) = get(f) else { break };
            r.frames.insert(f, p.step(g).encode());
            done += 1;
            if !tick(done, total) { return Ok(r) }
        }
    }
    if (a..k0).any(|f| !r.frames.contains_key(&f)) {
        if let Some(img) = get(k0) {
            let mut p = Propagator::new(img, Mask::decode(old.w, old.h, &old.frames[&k0]));
            // Mundur: video hanya cepat dibaca maju, jadi diambil per potongan.
            let mut hi = k0;
            'all: while hi > a {
                let lo = (hi - 32).max(a);
                let part: Vec<Option<Rgb>> = (lo..hi).map(get).collect();
                for (f, g) in (lo..hi).zip(part).collect::<Vec<_>>().into_iter().rev() {
                    let Some(g) = g else { break 'all };
                    r.frames.insert(f, p.step(g).encode());
                    done += 1;
                    if !tick(done, total) { return Ok(r) }
                }
                hi = lo;
            }
        }
    }
    Ok(r)
}
/// Alpha halus dari seleksi hitam-putih, mengikuti tepi gambar (guided filter berwarna).
pub(crate) fn roto(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let Value::Data(d) = p.get("data") else { return b };
    let Some(r) = d.roto() else { return b };
    let k = cx.r.source_frame(cx.comp, cx.layer, cx.t);
    let Some((at, txt)) = r.at(k) else { return b };
    let (w, h) = (r.w, r.h);
    let mut sd = Mask::decode(w, h, txt).distance();
    let sm = p.f("smooth") / 100. * 0.6;
    if sm > 0. && at == k {
        // Rata-rata jarak tepi tiga frame meredam getaran tanpa mengaburkan.
        let side: Vec<Vec<f32>> = [k - 1, k + 1].iter().filter_map(|k| r.frames.get(k)).map(|s| Mask::decode(w, h, s).distance()).collect();
        if side.len() == 2 { sd.par_iter_mut().enumerate().for_each(|(i, v)| { let a = (side[0][i] + side[1][i]) / 2.; if (a - *v).abs() < 3. { *v += (a - *v) * sm } }) }
    }
    let hair = region(r, k, (w, h), w as f32 / cx.size[0] as f32);
    edge(b, p, cx, sd, w, h, hair)
}
/// Daerah Refine Edge pada frame `k`: 0..1 di ukuran kerja `w` x `h`.
fn region(r: &Roto, k: i64, (w, h): (usize, usize), s: f32) -> Option<Vec<f32>> {
    let (k0, list) = r.refine.range(..=k).next_back().or_else(|| r.refine.range(k..).next())?;
    // Kotak batas objek di kedua frame memberi geseran dan perubahan besarnya.
    let spot = |k: i64| {
        let m = Mask::decode(w, h, r.at(k)?.1);
        let (mut n, mut c, mut v) = (0f64, [0f64; 2], 0f64);
        for (i, q) in m.d.iter().enumerate() { if *q { let (x, y) = ((i % w) as f64, (i / w) as f64); n += 1.; c[0] += x; c[1] += y; v += x * x + y * y } }
        if n < 1. { return None }
        let c = c.map(|v| v / n);
        Some((c, (v / n - c[0] * c[0] - c[1] * c[1]).max(1.).sqrt()))
    };
    let (mut z, mut d) = (1f32, [0f32; 2]);
    if *k0 != k { if let (Some((a, ra)), Some((b, rb))) = (spot(*k0), spot(k)) { z = (rb / ra).clamp(0.25, 4.) as f32; d = [(b[0] - a[0] * z as f64) as f32, (b[1] - a[1] * z as f64) as f32] } }
    let mut o = vec![0f32; w * h];
    for (add, dabs) in list {
        // Titik sapuan disambung supaya jalurnya tidak berlubang.
        let q: Vec<[f32; 3]> = dabs.iter().map(|p| [p[0] * s * z + d[0], p[1] * s * z + d[1], (p[2] * s * z).max(0.7)]).collect();
        for i in 0..q.len() {
            let (a, b) = (q[i.saturating_sub(1)], q[i]);
            let (x0, x1) = (a[0].min(b[0]) - b[2] - 2., a[0].max(b[0]) + b[2] + 2.);
            let (y0, y1) = (a[1].min(b[1]) - b[2] - 2., a[1].max(b[1]) + b[2] + 2.);
            let e = [b[0] - a[0], b[1] - a[1]];
            let l = e[0] * e[0] + e[1] * e[1];
            for y in y0.max(0.) as usize..(y1.max(0.) as usize).min(h) { for x in x0.max(0.) as usize..(x1.max(0.) as usize).min(w) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let t = if l > 0. { (((px - a[0]) * e[0] + (py - a[1]) * e[1]) / l).clamp(0., 1.) } else { 0. };
                let v = ((b[2] - (px - a[0] - e[0] * t).hypot(py - a[1] - e[1] * t)) / (b[2] * 0.25).max(1.)).clamp(0., 1.);
                let c = &mut o[y * w + x];
                *c = if *add { c.max(v) } else { c.min(1. - v) };
            } }
        }
    }
    o.iter().any(|v| *v > 0.).then_some(o)
}
/// Warna objek dan latar di sekitar daerah Refine Edge, ditaksir dari piksel yang pasti di kedua sisinya.
fn sides(g: &Rgb, sd: &[f32], hair: &[f32], rad: f32) -> [Vec<Gray>; 2] {
    let (w, h) = (g.w, g.h);
    [1f32, -1.].map(|sg| {
        // Piksel pasti: di luar daerah sapuan, atau cukup dalam di sisinya sendiri.
        let k: Vec<f32> = sd.iter().zip(hair).map(|(d, v)| if d * sg > if *v > 0.02 { rad.max(3.) } else { 1.5 } { 1. } else { 0. }).collect();
        let mut sum: Vec<Gray> = (0..4).map(|_| Gray { w, h, d: vec![1e-9; w * h] }).collect();
        for (r, wt) in [(3usize, 1f32), (9, 0.05), (27, 2e-3), (81, 1e-4)] {
            sum.par_iter_mut().enumerate().for_each(|(c, s)| {
                let v = Gray { w, h, d: k.iter().zip(&g.d).map(|(k, q)| if c < 3 { k * q[c] } else { *k }).collect() }.boxf(r).boxf(r / 2 + 1);
                s.d.iter_mut().zip(&v.d).for_each(|(a, b)| *a += b * wt);
            });
        }
        sum
    })
}
/// Matte otomatis: objek utama dikenali di setiap frame.
pub(crate) fn ai_matte(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (w, h) = work_size(cx.size[0].max(1.) as usize, cx.size[1].max(1.) as usize);
    let size = if p.i("model") == 2 { bm_vision::ai::MID_N } else { bm_vision::ai::FINE_N };
    let fine = p.i("model") > 0 && bm_vision::ai::fine_ready();
    let one = |b: &Buf| { let i = rgb(b, cx.size, w, h); fine.then(|| bm_vision::ai::subject_fine(&i, size)).flatten().or_else(|| bm_vision::ai::subject(&i)).map(|g| (i, g)) };
    let Some((img, mut g)) = one(&b) else { return b };
    let sm = p.f("smooth") / 100.;
    if sm > 0. {
        // Peluang tiga frame dirata-rata berbobot; lubang yang muncul sesaat tertutup.
        let f = 1. / source_fps(cx.r.proj, cx.comp, cx.layer).max(1.);
        let side: Vec<Gray> = [-f, f].iter().filter(|d| cx.layer.active(cx.t + **d)).filter_map(|d| one(&crate::fx::at_time(cx, cx.t + d, b.scale)?)).map(|x| x.1).collect();
        let k = sm * 0.6 / 2.;
        for (i, v) in g.d.iter_mut().enumerate() { let mut s = *v; let mut n = 1.; for o in &side { s += o.d[i] * k; n += k } *v = s / n }
    }
    let m = if fine { bm_vision::roto::from_sharp(&g) } else { from_guide(&img, &g) };
    let mut sd = m.distance();
    // Rambut dan kain tipis: di sekitar tepi, peluang model ikut menentukan.
    for (d, q) in sd.iter_mut().zip(&g.d) { if d.abs() < 6. { *d = *d * 0.6 + (q - 0.5) * 3. } }
    edge(b, p, cx, sd, w, h, None)
}
fn edge(b: Buf, p: &Params, cx: &Ctx, sd: Vec<f32>, w: usize, h: usize, hair: Option<Vec<f32>>) -> Buf {
    let kx = w as f32 / cx.size[0] as f32;
    let sh = p.f("shift") * kx;
    let m = Gray { w, h, d: sd.iter().map(|d| (d + sh + 0.5).clamp(0., 1.)).collect() };
    let rad = (p.f("refine") * kx * 1.2).round() as usize;
    let g = rgb(&b, cx.size, w, h);
    let ch = |k: usize| Gray { w, h, d: g.d.iter().map(|c| c[k]).collect() };
    let coef = (rad > 0).then(|| guided(&[ch(0), ch(1), ch(2)], &m, rad));
    let near = m.boxf(rad.max(1));
    let fine = hair.map(|v| { let deep = v.iter().zip(&sd).filter(|(v, d)| **v > 0.5 && **d > 0.).map(|x| *x.1).fold(0f32, f32::max); let s = sides(&g, &sd, &v, deep * 0.8); (Gray { w, h, d: v }, s) });
    let hue = |s: &[Gray], u: f32, v: f32| { let n = s[3].sample(u, v).max(1e-9); [s[0].sample(u, v) / n, s[1].sample(u, v) / n, s[2].sample(u, v) / n] };
    let clean = p.f("clean") / 100.;
    // Warna objek murni di dekat tepi, untuk mengganti sisa warna latar.
    let pure = (clean > 0.).then(|| {
        let s = Gray { w, h, d: sd.iter().map(|d| if d + sh > 2. { 1. } else { 0. }).collect() };
        let f = |g: Gray| g.boxf(rad + 3).boxf(rad / 2 + 2);
        let n = f(s.clone());
        let c: Vec<Gray> = (0..3).map(|k| f(Gray { w, h, d: ch(k).d.iter().zip(&s.d).map(|(a, b)| a * b).collect() })).collect();
        (n, c)
    });
    let (ct, inv, fe) = (1. + p.f("contrast") / 100. * 4., p.b("invert"), p.f("feather") * b.scale);
    let (ox, oy, q) = (b.ox as f32, b.oy as f32, kx / b.scale);
    let mut a = b.like();
    a.map(|x, y, _| {
        let (u, v) = ((x as f32 + 0.5 + ox) * q - 0.5, (y as f32 + 0.5 + oy) * q - 0.5);
        let n = near.sample(u, v);
        let k = if n <= 1e-4 { 0. } else if n >= 0.9999 { 1. } else {
            match &coef {
                Some(c) => { let i = unmul(b.px[y * b.w + x]); (c[0].sample(u, v) * i[0] + c[1].sample(u, v) * i[1] + c[2].sample(u, v) * i[2] + c[3].sample(u, v)).clamp(0., 1.) }
                None => m.sample(u, v),
            }
        };
        let mut k = ((k - 0.5) * ct + 0.5).clamp(0., 1.);
        if let Some((m, s)) = &fine {
            let t = m.sample(u, v);
            if t > 0. {
                // Letak warna piksel di antara warna objek dan warna latar menentukan alphanya.
                let (f, g, i) = (hue(&s[0], u, v), hue(&s[1], u, v), unmul(b.px[y * b.w + x]));
                let e = [f[0] - g[0], f[1] - g[1], f[2] - g[2]];
                let l = e[0] * e[0] + e[1] * e[1] + e[2] * e[2];
                let a = ((i[0] - g[0]) * e[0] + (i[1] - g[1]) * e[1] + (i[2] - g[2]) * e[2]) / l.max(1e-6);
                let a = ((a - 0.06) / 0.88).clamp(0., 1.);
                // Warna yang hampir sama di kedua sisi tidak bisa dipisahkan: pakai tepi biasa.
                let sure = (l / 0.02).min(1.);
                k += (a * sure + k * (1. - sure) - k) * t;
            }
        }
        [k; 4]
    });
    if fe > 0.2 { a = buf::gauss(&a, fe / 2., fe / 2., true) }
    let view = p.i("view");
    let mut o = b;
    let ow = o.w;
    o.map(|x, y, c| {
        let k = a.px[y * ow + x][3];
        let k = if inv { 1. - k } else { k };
        match view {
            1 => [k, k, k, 1.],
            2 if fine.as_ref().is_some_and(|f| { let (u, v) = ((x as f32 + 0.5 + ox) * q - 0.5, (y as f32 + 0.5 + oy) * q - 0.5); f.0.sample(u, v) > 0.5 }) => mix(over([0.1, 0.35, 0.5, 0.5], c), c, k * 0.6),
            2 => { let l = luma(c) * 0.35; mix(over([0.45 * 0.6, 0.05, 0.3 * 0.6, 0.35], [l, l, l, c[3]]), c, k) }
            _ => {
                if let Some((m, s)) = fine.as_ref().filter(|_| !inv && clean > 0. && k > 0.004 && k < 0.996) {
                    let (u, v) = ((x as f32 + 0.5 + ox) * q - 0.5, (y as f32 + 0.5 + oy) * q - 0.5);
                    let t = m.sample(u, v) * clean;
                    if t > 0. {
                        // Sisa warna latar dikeluarkan dari piksel yang tembus sebagian.
                        let (f, g, e) = (hue(&s[0], u, v), hue(&s[1], u, v), unmul(c));
                        let e: [f32; 3] = std::array::from_fn(|i| { let p = ((e[i] - (1. - k) * g[i]) / k.max(0.15)).clamp(0., 1.); let p = p + (f[i] - p) * (1. - k) * 0.7; e[i] + (p - e[i]) * t });
                        return premul([e[0], e[1], e[2], 1.], c[3] * k);
                    }
                }
                let Some((n, f)) = pure.as_ref().filter(|_| k > 0.004 && k < 0.996 && !inv) else { return mul(c, k) };
                let (u, v) = ((x as f32 + 0.5 + ox) * q - 0.5, (y as f32 + 0.5 + oy) * q - 0.5);
                let z = n.sample(u, v);
                if z < 1e-3 { return mul(c, k) }
                let e = unmul(c);
                let t = clean * (1. - k) * (z * 20.).min(1.);
                let e: [f32; 3] = std::array::from_fn(|i| e[i] + (f[i].sample(u, v) / z - e[i]) * t);
                premul([e[0], e[1], e[2], 1.], c[3] * k)
            }
        }
    });
    o
}
fn guided(i: &[Gray; 3], p: &Gray, r: usize) -> [Gray; 4] {
    let (w, h) = (p.w, p.h);
    let pr = |a: &Gray, b: &Gray| Gray { w, h, d: a.d.iter().zip(&b.d).map(|(a, b)| a * b).collect() }.boxf(r);
    let mi: Vec<Gray> = i.par_iter().map(|g| g.boxf(r)).collect();
    let mp = p.boxf(r);
    let ip: Vec<Gray> = i.par_iter().map(|g| pr(g, p)).collect();
    let ix = [(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)];
    let ii: Vec<Gray> = ix.par_iter().map(|(a, b)| pr(&i[*a], &i[*b])).collect();
    const EPS: f64 = 4e-5;
    let c: Vec<[f32; 4]> = (0..w * h).into_par_iter().map(|k| {
        let q = mp.d[k];
        if q <= 1e-5 || q >= 1. - 1e-5 { return [0., 0., 0., q] }
        let m = [mi[0].d[k] as f64, mi[1].d[k] as f64, mi[2].d[k] as f64];
        let v = |n: usize| { let (a, b) = ix[n]; ii[n].d[k] as f64 - m[a] * m[b] };
        let s = DMat3::from_cols(DVec3::new(v(0) + EPS, v(1), v(2)), DVec3::new(v(1), v(3) + EPS, v(4)), DVec3::new(v(2), v(4), v(5) + EPS));
        let c = DVec3::new(ip[0].d[k] as f64 - m[0] * q as f64, ip[1].d[k] as f64 - m[1] * q as f64, ip[2].d[k] as f64 - m[2] * q as f64);
        let a = s.inverse() * c;
        if !a.is_finite() { return [0., 0., 0., q] }
        [a.x as f32, a.y as f32, a.z as f32, q - (a.x * m[0] + a.y * m[1] + a.z * m[2]) as f32]
    }).collect();
    std::array::from_fn(|j| Gray { w, h, d: c.iter().map(|v| v[j]).collect() }.boxf(r))
}

// ---------- Pelacak Bidang ----------
pub fn mat(h: &[f64; 9]) -> DMat3 {
    DMat3::from_cols_array(h).transpose()
}
/// Lacak bidang `poly` (piksel layer) dari frame `k0` ke dua arah. Hasil kedua: frame tempat pelacakan berhenti lebih awal.
#[allow(clippy::too_many_arguments)]
pub fn track_plane(src: &Source, m: &dyn Media, cache: &ContentCache, poly: &[[f64; 2]], k0: i64, (a, z): (i64, i64), motion: planar::Motion, tick: Tick) -> Result<(Plane, Option<i64>), String> {
    let b = src.frame(m, cache, k0).ok_or("Frame ini tidak bisa dibaca")?;
    let k = (1280. / src.size[0].max(src.size[1])).min(1.) as f32;
    let g0 = gray(&b, k);
    let s = g0.w as f64 / src.size[0];
    // Piksel layer → indeks piksel gambar kerja.
    let to = DMat3::from_cols_array(&[s, 0., 0., 0., s, 0., -0.5, -0.5, 1.]);
    let p: Vec<[f64; 2]> = poly.iter().map(|q| [q[0] * s - 0.5, q[1] * s - 0.5]).collect();
    let first = Pyr::new(g0, 20);
    let total = (z - a).max(1) as usize;
    let mut done = 0;
    let get = |f: i64| src.frame(m, cache, f).map(|b| Pyr::new(gray(&b, k), 20));
    let back = |h: DMat3| { let h = to.inverse() * h * to; let h = h * (1. / h.z_axis.z); h.transpose().to_cols_array() };
    let (mut fw, mut bw, mut lost) = (vec![], vec![], None);
    let mut t = planar::Tracker::new(first.clone(), p.clone(), motion);
    for f in k0 + 1..=z {
        let Some(s) = get(f).and_then(|g| t.step(g)) else { lost = Some(f); break };
        fw.push((back(s.h), s.score as f32));
        done += 1;
        if !tick(done, total) { return Err("Dibatalkan".into()) }
    }
    let mut t = planar::Tracker::new(first, p, motion);
    let mut hi = k0;
    'all: while hi > a {
        let lo = (hi - 24).max(a);
        let part: Vec<Option<Pyr>> = (lo..hi).map(get).collect();
        for (f, g) in (lo..hi).zip(part).collect::<Vec<_>>().into_iter().rev() {
            let Some(s) = g.and_then(|g| t.step(g)) else { lost = lost.or(Some(f)); break 'all };
            bw.push((back(s.h), s.score as f32));
            done += 1;
            if !tick(done, total) { return Err("Dibatalkan".into()) }
        }
        hi = lo;
    }
    if fw.is_empty() && bw.is_empty() { return Err("Permukaan ini tidak bisa dilacak. Pilih daerah datar yang punya detail, bukan warna polos.".into()) }
    let n = bw.len() as i64;
    let all = bw.into_iter().rev().chain([(DMat3::IDENTITY.to_cols_array(), 1.)]).chain(fw);
    let (h, score) = all.unzip();
    Ok((Plane { fps: src.fps, base: k0, first: k0 - n, h, score }, lost))
}
pub(crate) fn plane(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let mode = p.i("mode");
    let Value::Data(d) = p.get("data") else { return b };
    let Some(t) = d.plane().filter(|_| mode > 0) else { return b };
    let k = cx.r.source_frame(cx.comp, cx.layer, cx.t);
    let s = b.scale;
    if mode == 2 {
        let Some(h) = t.clamped(k) else { return b };
        let c = DVec2::new(cx.size[0] / 2., cx.size[1] / 2.);
        let z = 100. / p.n("zoom").max(1.);
        let zm = DMat3::from_cols_array(&[z, 0., 0., 0., z, 0., c.x * (1. - z), c.y * (1. - z), 1.]);
        let h = mat(&h) * zm;
        let (ox, oy) = (b.ox as f64, b.oy as f64);
        return b.gen(|x, y| {
            let v = h * DVec3::new((x as f64 + ox) / s as f64, (y as f64 + oy) / s as f64, 1.);
            if v.z <= 1e-9 { return [0.; 4] }
            b.sample((v.x / v.z * s as f64 - ox) as f32, (v.y / v.z * s as f64 - oy) as f32)
        });
    }
    let (Some(h), Some(mut m)) = (t.at(k), other(cx, p, "layer", s)) else { return b };
    let Some(l) = cx.comp.layer(p.n("layer") as u64) else { return b };
    let h = mat(&h);
    let q = ["tl", "tr", "br", "bl"].map(|k| { let v = planar::ap(&h, DVec2::from_array(p.v2(k))); b.to_px([v.x, v.y]) });
    // Teks dan shape memakai kotak isinya; gambar memakai ukuran penuhnya.
    let size = cx.r.proj.layer_size(cx.comp, l);
    let k = m.scale;
    let mut r = if matches!(l.kind, LayerKind::Shape | LayerKind::Text) { [0., 0., m.w as f32, m.h as f32] } else { [-m.ox as f32, -m.oy as f32, size[0] as f32 * k - m.ox as f32, size[1] as f32 * k - m.oy as f32] };
    // Kecilkan sumber bila bidangnya jauh lebih kecil, supaya tidak berkedip.
    let len = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let big = len(q[0], q[1]).max(len(q[3], q[2])).max(1.) / (r[2] - r[0]).max(1.);
    let mut z = big;
    while z < 0.6 && m.w.min(m.h) > 4 { m = Arc::new(m.half()); r = r.map(|v| v / 2.); z *= 2. }
    let Some(hq) = quad_homography(q, r) else { return b };
    let mut cov = b.like();
    cov.map(|x, y, _| {
        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
        let w = hq[6] * x + hq[7] * y + hq[8];
        if w <= 1e-9 { return [0.; 4] }
        m.sample((hq[0] * x + hq[1] * y + hq[2]) / w, (hq[3] * x + hq[4] * y + hq[5]) / w)
    });
    let fe = p.f("feather") * s;
    if fe > 0.3 {
        // Hanya tepinya yang dilembutkan, isinya tetap tajam.
        let e = buf::gauss(&cov, fe / 2., fe / 2., false);
        let (dx, dy) = (cov.ox - e.ox, cov.oy - e.oy);
        cov.map(|x, y, c| if c[3] <= 0. { c } else { mul(c, ((e.get(x as i32 + dx, y as i32 + dy)[3] / c[3] - 0.5) * 2.).clamp(0., 1.)) });
    }
    use bm_core::Blend::*;
    let bm = [Normal, Multiply, Screen, Add, Overlay][p.i("blend").min(4)];
    let op = p.f("opacity") / 100.;
    let mut o = b;
    let w = o.w;
    o.map(|x, y, d| { let q = cov.px[y * w + x]; if q[3] <= 0. { d } else { blend::blend(bm, d, mul(q, op), 0.) } });
    o
}

// ---------- Pelacak Kamera ----------
/// Sudut Euler (derajat) sesuai urutan orientasi layer: Rx · Ry · Rz.
pub fn euler(r: DMat3) -> [f64; 3] {
    let e = |i: usize, j: usize| r.col(j)[i];
    [(-e(1, 2)).atan2(e(2, 2)).to_degrees(), e(0, 2).clamp(-1., 1.).asin().to_degrees(), (-e(0, 1)).atan2(e(0, 0)).to_degrees()]
}
/// Pecahkan gerak kamera dari layer `lid` dan buat layer kameranya. `focal` = panjang fokus / lebar bila diketahui.
pub fn track_camera(p: &Project, m: &dyn Media, cache: &ContentCache, cid: u64, lid: u64, focal: Option<f64>, tick: Tick) -> Result<(Cam, Layer), String> {
    let mut q = p.clone();
    let c = q.comp_mut(cid).ok_or("Komposisi tidak ada")?;
    c.motion_blur = false;
    c.layers.iter_mut().for_each(|l| l.solo = l.id == lid);
    let c = q.comp(cid).ok_or("Komposisi tidak ada")?;
    let l = c.layer(lid).ok_or("Layer tidak ada")?;
    let (a, z) = (c.frame_of(l.tin.max(c.work.0) + 1e-6), c.frame_of(l.tout.min(c.work.1).min(c.dur) - 0.5 / c.fps));
    let n = (z - a + 1).max(0) as usize;
    if n < 5 { return Err("Klip terlalu pendek. Pelacak kamera butuh minimal 5 frame di dalam work area.".into()) }
    if n > 1200 { return Err("Klip terlalu panjang. Persempit work area sampai paling banyak 1200 frame.".into()) }
    let s = (1280. / c.w.max(c.h) as f32).min(1.);
    let r = Renderer::new(&q, m, cache);
    let mut tr = camera::Tracks::new(420);
    let all = n + n / 3 + 10;
    for i in 0..n {
        let b = r.frame(cid, c.time_of(a + i as i64), s, false);
        let g = Gray { w: b.w, h: b.h, d: b.px.iter().map(|p| luma(*p)).collect() };
        let bw = b.w;
        // Daerah transparan (di luar mask) tidak dilacak, termasuk pinggirannya.
        let solid = |x: f32, y: f32| [(-7., 0.), (7., 0.), (0., -7.), (0., 7.), (0., 0.)].iter().all(|(u, v)| { let (x, y) = ((x + u).clamp(0., bw as f32 - 1.) as usize, (y + v).clamp(0., b.h as f32 - 1.) as usize); b.px[y * bw + x][3] > 0.98 });
        tr.push(g, &solid);
        if !tick(i + 1, all) { return Err("Dibatalkan".into()) }
    }
    let w = (c.w as f32 * s).round() as f64;
    let sol = camera::solve(&tr.trails, n, w, focal, &|k, t| tick(n + (n / 3 + 10) * k / t.max(1), all))?;
    let k = c.w as f64 / w;
    let zoom = sol.focal * k;
    let mut depth: Vec<f64> = sol.points.iter().map(|p| p.x.z).filter(|z| *z > 0.).collect();
    let md = bm_vision::la::median(&mut depth).max(1e-9);
    let base = DVec3::new(c.w as f64 / 2., c.h as f64 / 2., -zoom);
    // Kedalaman tengah ditaruh di z = 0 supaya layer 3D biasa langsung pas ukurannya.
    let sc = if sol.nodal { zoom } else { zoom / md };
    let world = |x: DVec3| base + x * if sol.nodal { zoom / x.z.max(0.2 * x.length()) } else { sc };
    let points = sol.points.iter().map(|p| { let t = &tr.trails[p.trail]; CamPoint { x: world(p.x).to_array(), a: (a as usize + t.start) as u32, b: (a as usize + t.start + t.p.len() - 1) as u32, err: (p.err * k) as f32 } }).collect();
    let size = [c.w as f64, c.h as f64];
    let mut cam = Layer::new("3D Tracker Camera", LayerKind::Camera, c.dur, size);
    (cam.tin, cam.tout) = (c.time_of(a), c.time_of(z + 1));
    let (mut pos, mut ori): (Vec<Key>, Vec<Key>) = (vec![], vec![]);
    let mut last = [0f64; 3];
    for (i, q) in sol.cams.iter().enumerate() {
        let t = c.time_of(a + i as i64);
        let mut e = euler(q.r.transpose());
        // Hindari loncatan 359° → 1° di antara dua keyframe.
        for j in 0..3 { e[j] += ((last[j] - e[j]) / 360.).round() * 360. }
        last = e;
        pos.push(Key::new(t, Value::V3((base + q.center() * if sol.nodal { 0. } else { sc }).to_array())));
        ori.push(Key::new(t, Value::V3(e)));
    }
    (cam.tr_mut("position").value, cam.tr_mut("orientation").value) = (pos[0].v.clone(), ori[0].v.clone());
    if !sol.nodal { cam.tr_mut("position").keys = pos }
    cam.tr_mut("orientation").keys = ori;
    if let Some(g) = cam.root.child_mut("camera") {
        for (k, v) in [("two_node", 0.), ("zoom", zoom), ("focus", zoom)] { if let Some(p) = g.prop_mut(k) { p.value = Value::Num(v) } }
    }
    Ok((Cam { points, rms: sol.rms * k, tripod: sol.nodal, layer: cam.id }, cam))
}
/// Bidang yang paling cocok dengan titik-titik: (tengah, orientasi, skala %). `view` = dunia → kamera.
pub fn plane_from(pts: &[DVec3], view: glam::DMat4, zoom: f64) -> Option<([f64; 3], [f64; 3], f64)> {
    if pts.is_empty() { return None }
    let c = pts.iter().sum::<DVec3>() / pts.len() as f64;
    let inv = view.inverse();
    let (eye, right, fwd) = (inv.transform_point3(DVec3::ZERO), inv.transform_vector3(DVec3::X), inv.transform_vector3(DVec3::Z));
    let mut n = fwd;
    if pts.len() >= 3 {
        let mut a = [[0f64; 3]; 3];
        for p in pts { let e = (*p - c).to_array(); for i in 0..3 { for j in 0..3 { a[i][j] += e[i] * e[j] } } }
        let (ev, v) = bm_vision::la::eig(a);
        // Titik yang segaris tidak menentukan bidang; layer menghadap kamera saja.
        if ev[1] > ev[2] * 1e-3 { n = DVec3::new(v[0][0], v[1][0], v[2][0]).normalize() }
    }
    if n.dot(c - eye) < 0. { n = -n }
    let x = right - n * right.dot(n);
    if x.length() < 1e-3 { return None }
    let x = x.normalize();
    let y = n.cross(x);
    let d = view.transform_point3(c).z.max(1.);
    Some((c.to_array(), euler(DMat3::from_cols(x, y, n)), 100. * d / zoom))
}
/// Bungkus data untuk disimpan di properti efek.
pub fn blob(d: Data) -> Value {
    Value::Data(Blob::new(d))
}
