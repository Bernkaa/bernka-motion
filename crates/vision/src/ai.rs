//! Pengenal objek utama: U-2-Net versi kecil (lihat THIRD-PARTY.md), dijalankan di CPU komputer pengguna.
//! Gambar tidak pernah dikirim ke mana pun.
use crate::img::{Gray, Rgb};
use crate::roto::Stroke;
use rayon::prelude::*;
use std::collections::VecDeque;
use std::sync::{Arc, LazyLock, Mutex};
use tract_onnx::prelude::*;

const N: usize = 320;
type Net = Arc<TypedRunnableModel>;
static NET: LazyLock<Option<Net>> = LazyLock::new(|| {
    let bytes: &[u8] = include_bytes!("../model/u2netp.onnx");
    let load = || -> TractResult<Net> {
        tract_onnx::onnx().model_for_read(&mut std::io::Cursor::new(bytes))?.with_input_fact(0, f32::fact([1, 3, N, N]).into())?.into_optimized()?.into_runnable()
    };
    std::panic::catch_unwind(load).ok()?.ok()
});
/// Hasil terakhir, supaya menggeser pengaturan tepi tidak menghitung ulang.
static SEEN: Mutex<VecDeque<(u64, Arc<Vec<f32>>)>> = Mutex::new(VecDeque::new());

pub fn available() -> bool {
    NET.is_some()
}
/// Peluang setiap titik milik objek utama, pada kisi 320 x 320 yang menutupi potongan `r` (x, y, lebar, tinggi).
fn infer(img: &Rgb, r: [f32; 4]) -> Option<Arc<Vec<f32>>> {
    let (sx, sy) = (r[2] / N as f32, r[3] / N as f32);
    // Rata-rata kotak saat mengecilkan supaya detail tidak menjadi bintik.
    let (nx, ny) = ((sx.ceil() as usize).clamp(1, 8), (sy.ceil() as usize).clamp(1, 8));
    let px: Vec<[f32; 3]> = (0..N * N).into_par_iter().map(|i| {
        let (x, y) = ((i % N) as f32, (i / N) as f32);
        let mut s = [0f32; 3];
        for v in 0..ny { for u in 0..nx {
            let c = img.at((r[0] + (x + (u as f32 + 0.5) / nx as f32) * sx) as i32, (r[1] + (y + (v as f32 + 0.5) / ny as f32) * sy) as i32);
            for k in 0..3 { s[k] += c[k] }
        } }
        s.map(|v| v / (nx * ny) as f32)
    }).collect();
    let key = px.iter().flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, v| (h ^ (v * 4095.) as u64).wrapping_mul(0x100_0000_01b3));
    if let Some(v) = SEEN.lock().ok()?.iter().find(|s| s.0 == key) { return Some(v.1.clone()) }
    let top = px.iter().flatten().fold(1e-3f32, |a, b| a.max(*b));
    let (m, s) = ([0.485, 0.456, 0.406], [0.229, 0.224, 0.225]);
    let mut d = vec![0f32; 3 * N * N];
    for (i, c) in px.iter().enumerate() { for k in 0..3 { d[k * N * N + i] = (c[k] / top - m[k]) / s[k] } }
    let x = Tensor::from_shape(&[1, 3, N, N], &d).ok()?;
    let net = NET.as_ref()?;
    let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| net.run(tvec!(x.into())).ok().and_then(|o| Some(o.first()?.to_plain_array_view::<f32>().ok()?.iter().copied().collect::<Vec<f32>>())))).ok()??;
    if out.len() != N * N || out.iter().any(|v| !v.is_finite()) { return None }
    let v = Arc::new(out);
    let mut q = SEEN.lock().ok()?;
    q.push_back((key, v.clone()));
    if q.len() > 48 { q.pop_front(); }
    Some(v)
}
fn spread(v: &[f32], r: [f32; 4], w: usize, h: usize) -> Gray {
    let g = Gray { w: N, h: N, d: v.to_vec() };
    Gray::from_fn(w, h, |x, y| {
        let (u, v) = ((x as f32 + 0.5 - r[0]) / r[2] * N as f32 - 0.5, (y as f32 + 0.5 - r[1]) / r[3] * N as f32 - 0.5);
        if u < -0.5 || v < -0.5 || u > N as f32 - 0.5 || v > N as f32 - 0.5 { 0. } else { g.sample(u, v) }
    })
}
/// Objek utama di seluruh gambar. Setelah letaknya ketahuan, gambar dilihat sekali lagi dari dekat.
pub fn subject(img: &Rgb) -> Option<Gray> {
    let (w, h) = (img.w, img.h);
    let full = [0., 0., w as f32, h as f32];
    let a = spread(&*infer(img, full)?, full, w, h);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
    for (i, p) in a.d.iter().enumerate() { if *p > 0.5 { let (x, y) = (i % w, i / w); x0 = x0.min(x); x1 = x1.max(x + 1); y0 = y0.min(y); y1 = y1.max(y + 1) } }
    if x1 <= x0 { return Some(a) }
    let (bw, bh) = ((x1 - x0) as f32, (y1 - y0) as f32);
    if bw * bh > (w * h) as f32 * 0.55 { return Some(a) }
    let r = window([x0 as f32 + bw / 2., y0 as f32 + bh / 2.], bw * 1.35, bh * 1.35, w, h);
    let b = spread(&*infer(img, r)?, r, w, h);
    // Potongan dekat lebih teliti di tepi, tetapi hanya dipercaya di tempat yang juga dilihat gambar utuh.
    Some(Gray { w, h, d: a.d.iter().zip(&b.d).map(|(a, b)| if *a < 0.05 { a * 0.5 + b * 0.5 * a } else { a * 0.35 + b * 0.65 }).collect() })
}
fn window(c: [f32; 2], w: f32, h: f32, iw: usize, ih: usize) -> [f32; 4] {
    let (w, h) = (w.max(64.).min(iw as f32), h.max(64.).min(ih as f32));
    [(c[0] - w / 2.).clamp(0., iw as f32 - w), (c[1] - h / 2.).clamp(0., ih as f32 - h), w, h]
}
/// Peluang objek yang dicoret. Beberapa jarak pandang dicoba; yang paling cocok dengan coretan yang dipakai.
/// `None` bila model tidak mengenali benda di bawah coretan, dan seleksi kembali ke cara warna.
pub fn guided(img: &Rgb, strokes: &[Stroke]) -> Option<Gray> {
    let (w, h) = (img.w, img.h);
    let pts = |add: bool| strokes.iter().filter(|s| s.add == add).flat_map(|s| s.dabs.windows(2).flat_map(|d| (0..5).map(|i| { let t = i as f32 / 5.; [d[0].x + (d[1].x - d[0].x) * t, d[0].y + (d[1].y - d[0].y) * t] })).chain(s.dabs.last().map(|d| [d.x, d.y])).collect::<Vec<_>>()).collect::<Vec<[f32; 2]>>();
    let (fg, bg) = (pts(true), pts(false));
    let lo = fg.iter().fold([f32::MAX; 2], |a, p| [a[0].min(p[0]), a[1].min(p[1])]);
    let hi = fg.iter().fold([f32::MIN; 2], |a, p| [a[0].max(p[0]), a[1].max(p[1])]);
    if fg.is_empty() { return None }
    let c = [(lo[0] + hi[0]) / 2., (lo[1] + hi[1]) / 2.];
    let side = (hi[0] - lo[0]).max(hi[1] - lo[1]).max(w.min(h) as f32 * 0.12);
    let mut best: Option<(f32, Gray)> = None;
    for k in [0., 2.2, 3.6, 6.] {
        let r = if k == 0. { [0., 0., w as f32, h as f32] } else { let z = side * k; if z > w.max(h) as f32 * 0.95 { continue } window(c, z, z, w, h) };
        let g = spread(&*infer(img, r)?, r, w, h);
        let at = |v: &[[f32; 2]]| v.iter().map(|p| g.sample(p[0], p[1])).sum::<f32>() / v.len().max(1) as f32;
        // Objek yang memenuhi seluruh potongan berarti potongannya terlalu dekat.
        let mut rim = 0f32;
        let m = 40;
        for i in 0..m { let t = (i as f32 + 0.5) / m as f32; for (x, y) in [(r[0] + 1., r[1] + r[3] * t), (r[0] + r[2] - 2., r[1] + r[3] * t), (r[0] + r[2] * t, r[1] + 1.), (r[0] + r[2] * t, r[1] + r[3] - 2.)] {
            let inside = x > 2. && y > 2. && x < w as f32 - 3. && y < h as f32 - 3.;
            if inside { rim += g.sample(x, y) / (4 * m) as f32 }
        } }
        let sure = g.d.iter().map(|p| (p - 0.5).abs() * 2.).sum::<f32>() / g.d.len() as f32;
        let s = at(&fg) - at(&bg) - rim * 1.2 + sure * 0.15;
        if at(&fg) > 0.75 && (bg.is_empty() || at(&bg) < 0.35) && best.as_ref().is_none_or(|b| s > b.0) { best = Some((s, g)) }
    }
    best.filter(|b| b.0 > 0.45).map(|b| b.1)
}
