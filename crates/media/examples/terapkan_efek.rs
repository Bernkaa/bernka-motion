//! Terapkan satu efek ke gambar: terapkan_efek <masuk> <keluar.png> <fx.nama> [kunci=nilai ...]
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let f = bm_media::probe(&std::fs::canonicalize(&a[0]).unwrap()).unwrap();
    let (mut p, mut c) = (Project::default(), Comp::new(f.w, f.h, 25., 1.));
    let s = [f.w as f64, f.h as f64];
    let mut l = Layer::new("a", LayerKind::Item(p.add("a", ItemKind::Footage(f), None)), 1., s);
    l.tr_mut("anchor").value = Value::V3([s[0] / 2., s[1] / 2., 0.]);
    let mut g = new_group(&a[2], s);
    for kv in &a[3..] { let (k, v) = kv.split_once('=').unwrap(); g.prop_mut(k).unwrap().value = Value::Num(v.parse().unwrap()) }
    l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    let (m, k) = (bm_media::MediaStore::default(), bm_render::ContentCache::default());
    let r = bm_render::Renderer::new(&p, &m, &k);
    r.frame(id, 0.16, 0.25, false);
    let t = std::time::Instant::now();
    let b = r.frame(id, 0.16, 1., false);
    eprintln!("{} ms", t.elapsed().as_millis());
    image::save_buffer(&a[1], &b.to_rgba8(), b.w as u32, b.h as u32, image::ColorType::Rgba8).unwrap();
}
