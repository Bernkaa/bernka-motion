//! `impor <folder keluaran> <berkas...>`: impor SVG atau PSD, render frame pertama, tulis PNG.
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    for (i, f) in a[1..].iter().enumerate() {
        let p = std::path::Path::new(f);
        let r = if f.ends_with(".psd") || f.ends_with(".psb") { bm_media::psd::import(p) } else { bm_media::svg::import(p) };
        match r {
            Err(e) => println!("GAGAL\t{e}"),
            Ok(s) => {
                let pr = Project { items: s.items.iter().map(|(i, n, k, f)| std::sync::Arc::new(Item { id: *i, name: n.clone(), folder: *f, kind: k.clone(), label: 0, note: String::new() })).collect(), ..Default::default() };
                let (w, h, d) = bm_render::Renderer::new(&pr, &bm_media::MediaStore::default(), &Default::default()).frame_rgba8(s.root, 0., 1., !f.ends_with(".psd"), false);
                let o = format!("{}/{i}.png", a[0]);
                image::save_buffer(&o, &d, w as u32, h as u32, image::ColorType::Rgba8).unwrap();
                println!("{o}\t{}", s.notes.join("; "));
            }
        }
    }
}
