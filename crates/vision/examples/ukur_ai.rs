//! Waktu dan selisih model teliti pada beberapa ukuran: `ukur_ai <gambar rgb mentah> <w> <h>`.
use bm_vision::{ai, Rgb};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (w, h) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let d = std::fs::read(&a[0]).unwrap().chunks(3).map(|c| [c[0] as f32 / 255., c[1] as f32 / 255., c[2] as f32 / 255.]).collect();
    let img = Rgb { w, h, d };
    let mut full = None;
    for n in [1024, 768, 640, 512] {
        let _ = ai::subject_fine(&Rgb { w: 8, h: 8, d: vec![[0.1; 3]; 64] }, n);
        let t = std::time::Instant::now();
        let g = ai::subject_fine(&img, n).unwrap();
        let ms = t.elapsed().as_millis();
        let f = full.get_or_insert(g.clone());
        let (mut i, mut u) = (0f32, 0f32);
        for (a, b) in f.d.iter().zip(&g.d) { i += a.min(*b); u += a.max(*b) }
        println!("{n}: {ms} ms, kemiripan {:.3}", i / u);
        std::fs::write(format!("{}.{n}", a[0]), g.d.iter().map(|v| (v * 255.) as u8).collect::<Vec<_>>()).unwrap();
    }
}
