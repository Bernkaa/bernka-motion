//! Lembar kontak template dan preset: `cargo run --release -p bm-media --example lembar_template -- <folder>`
use bm_core::*;
use bm_media::MediaStore;
use bm_render::{ContentCache, Renderer};
fn sheet(out: &str, cells: Vec<(usize, usize, Vec<u8>)>, cols: usize) {
    let (cw, ch) = (cells.iter().map(|c| c.0).max().unwrap() + 6, cells.iter().map(|c| c.1).max().unwrap() + 6);
    let rows = cells.len().div_ceil(cols);
    let mut b = vec![40u8; cw * cols * ch * rows * 4];
    for (i, (w, h, d)) in cells.iter().enumerate() {
        let (x, y) = (i % cols * cw, i / cols * ch);
        for r in 0..*h { let o = ((y + r) * cw * cols + x) * 4; b[o..o + w * 4].copy_from_slice(&d[r * w * 4..(r + 1) * w * 4]) }
    }
    image::save_buffer(out, &b, (cw * cols) as u32, (ch * rows) as u32, image::ColorType::Rgba8).unwrap();
}
fn main() {
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    let m = MediaStore::default();
    let mut v = vec![];
    for (w, h) in [(1920, 1080), (1080, 1920)] {
        for (id, ..) in templates::TEMPLATES {
            for t in [0.8, 2.6] {
                let mut p = Project::default();
                let c = p.add("t", ItemKind::Comp(templates::build(id, w, h, 30., None).unwrap()), None);
                let k = ContentCache::default();
                let b = Renderer::new(&p, &m, &k).frame(c, t, 300. / w.max(h) as f32, true);
                v.push((b.w, b.h, b.to_rgba8()));
            }
        }
    }
    let tall = v.split_off(v.len() / 2);
    sheet(&format!("{dir}/lebar.png"), v, 4);
    sheet(&format!("{dir}/tegak.png"), tall, 10);
    let mut v = vec![];
    for (id, _, text) in ops::PRESETS {
        for t in [0.3, 1.0] {
            let s = [480., 270.];
            let mut c = Comp::new(480, 270, 30., 3.);
            c.bg = [0.11, 0.12, 0.14];
            for i in 0..5 { c.markers.push(Marker { t: 0.25 + i as f64 * 0.7, text: String::new() }) }
            let mut l = Layer::new("L", LayerKind::Text, 3., s);
            for (k, x) in [("text", Value::Text(if *text { "Halo semua".into() } else { "Bm".into() })), ("size", Value::Num(if *text { 58. } else { 130. })), ("fill", Value::Color([1., 0.65, 0.3, 1.]))] { l.root.child_mut("text").unwrap().prop_mut(k).unwrap().value = x }
            l.tr_mut("position").value = Value::V3([240., 165., 0.]);
            assert!(ops::apply_preset(&mut l, id, 0., s));
            c.layers.push(l);
            let mut p = Project::default();
            let c = p.add("t", ItemKind::Comp(c), None);
            let k = ContentCache::default();
            let b = Renderer::new(&p, &m, &k).frame(c, t, 0.36, true);
            v.push((b.w, b.h, b.to_rgba8()));
        }
    }
    sheet(&format!("{dir}/preset.png"), v, 12);
}
