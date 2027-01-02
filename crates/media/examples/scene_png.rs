//! Gambar hasil impor SVG, PDF, AI, atau PSD: `cargo run --example scene_png -- masuk.pdf keluar.png`.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = match bm_media::scene(std::path::Path::new(&a[1])) { Ok(s) => s, Err(e) => { println!("{}: GAGAL {e}", a[1]); return } };
    let mut p = bm_core::Project::default();
    p.items = s.items.iter().map(|(id, name, kind, folder)| bm_core::Item { id: *id, name: name.clone(), folder: *folder, kind: kind.clone(), label: 0, note: String::new() }.into()).collect();
    let c = p.comp(s.root).unwrap();
    println!("{}: {} layer {:?} {:?}", a[1], c.layers.len(), c.layers.iter().take(8).map(|l| l.name.as_str()).collect::<Vec<_>>(), s.notes);
    let b = bm_render::Renderer::new(&p, &bm_media::MediaStore::default(), &Default::default()).frame(s.root, 0., 1., true);
    let mut i = image::RgbaImage::from_raw(b.w as u32, b.h as u32, b.to_rgba8()).unwrap();
    for q in i.pixels_mut() { let k = q[3] as f32 / 255.; for c in 0..3 { q[c] = (q[c] as f32 * k + 255. * (1. - k)) as u8 } q[3] = 255 }
    i.save(&a[2]).unwrap();
}
