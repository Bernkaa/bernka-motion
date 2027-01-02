//! Teks PSD sebagai layer teks: `psd_teks berkas.psd keluar.png` menggambar semua layer teks yang terbaca.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = std::path::Path::new(&a[1]);
    let d = bm_media::psd::read(p).unwrap();
    let mut c = bm_core::Comp::new(d.w as u32, d.h as u32, 30., 10.);
    c.bg = [1.; 3];
    for i in 0..d.layers.len() { match bm_media::psd::editable(p, i) { Ok((l, _)) => { let g = l.root.child("text").unwrap(); println!("{:?} {:?}", l.name, ["text", "font", "size", "fill", "leading", "tracking", "align", "wrap", "box_h", "runs"].iter().map(|k| (*k, g.prop(k).unwrap().value.clone())).collect::<Vec<_>>()); c.layers.insert(0, l) } Err(e) => if d.layers[i].text.is_some() { println!("{}: {e}", d.layers[i].name) } } }
    let id = bm_core::next_id();
    let mut q = bm_core::Project::default();
    q.items = vec![bm_core::Item { id, name: "T".into(), folder: None, kind: bm_core::ItemKind::Comp(c), label: 0, note: String::new() }.into()];
    let b = bm_render::Renderer::new(&q, &bm_media::MediaStore::default(), &Default::default()).frame(id, 0., 1., true);
    let m = d.composite().unwrap();
    let mut o = image::RgbImage::new(b.w as u32 * 2 + 8, b.h as u32);
    for y in 0..b.h { for x in 0..b.w { for (k, z) in [(0, &b), (b.w + 8, &m)] { let q = z.px[y * b.w + x]; o.put_pixel((x + k) as u32, y as u32, image::Rgb([0, 1, 2].map(|i| ((q[i] + 1. - q[3]).clamp(0., 1.) * 255.) as u8))) } } }
    o.save(&a[2]).unwrap();
}
