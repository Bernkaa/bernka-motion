//! Bandingkan hasil impor PSD dengan gambar gabungan dari Photoshop: `psd_cek <folder keluaran|-> <berkas...>`.
//! Mencetak selisih rata-rata (0..255) di atas latar putih, lalu catatan impornya.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for f in &a[1..] {
        let p = std::path::Path::new(f);
        let name = p.file_stem().unwrap().to_string_lossy().to_string();
        let (s, d) = match (bm_media::psd::import(p), bm_media::psd::read(p)) { (Ok(s), Ok(d)) => (s, d), (Err(e), _) | (_, Err(e)) => { println!("GAGAL\t{name}\t{e}"); continue } };
        let mut q = bm_core::Project::default();
        q.items = s.items.iter().map(|(id, name, kind, folder)| bm_core::Item { id: *id, name: name.clone(), folder: *folder, kind: kind.clone(), label: 0, note: String::new() }.into()).collect();
        let b = bm_render::Renderer::new(&q, &bm_media::MediaStore::default(), &Default::default()).frame(s.root, 0., 1., true);
        let Ok(m) = d.composite() else { println!("TANPA GABUNGAN\t{name}"); continue };
        if (m.w, m.h) != (b.w, b.h) { println!("UKURAN\t{name}"); continue }
        let over = |q: &[f32; 4]| [0, 1, 2].map(|i| (q[i] + 1. - q[3]).clamp(0., 1.) * 255.);
        let e: f32 = b.px.iter().zip(&m.px).map(|(x, y)| { let (x, y) = (over(x), over(y)); (0..3).map(|i| (x[i] - y[i]).abs()).sum::<f32>() / 3. }).sum::<f32>() / b.px.len() as f32;
        println!("{e:.2}\t{name}\t{}x{}\t{}", b.w, b.h, s.notes.join("; "));
        if a[0] != "-" {
            let mut o = image::RgbImage::new(b.w as u32 * 2 + 8, b.h as u32);
            for y in 0..b.h { for x in 0..b.w { for (k, z) in [(0, &b), (b.w + 8, &m)] { o.put_pixel((x + k) as u32, y as u32, image::Rgb(over(&z.px[y * b.w + x]).map(|v| v.round() as u8))) } } }
            o.save(format!("{}/{name}.png", a[0])).unwrap();
        }
    }
}
