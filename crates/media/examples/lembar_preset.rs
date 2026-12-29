//! Lembar kontak preset: tiap preset pada beberapa waktu. `lembar_preset <keluar.png> [mulai] [jumlah]`
use bm_core::*;
use bm_render::{ContentCache, NoMedia, Renderer};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v: Vec<_> = presets::MORE.iter().filter(|p| !p.0.starts_with("a_")).skip(a.get(2).map_or(0, |s| s.parse().unwrap())).take(a.get(3).map_or(999, |s| s.parse().unwrap())).collect();
    const T: [f64; 4] = [0.18, 0.45, 1.3, 3.75];
    let (w, h, cols) = (192usize, 108usize, 3usize);
    let rows = v.len().div_ceil(cols);
    let rw = cols * (4 * w + 12);
    let mut out = vec![30u8; rw * rows * (h + 6) * 4];
    for (i, (id, name, text, _)) in v.iter().enumerate() {
        let s = [1920., 1080.];
        let mut c = Comp::new(1920, 1080, 30., 4.);
        c.bg = [0.13, 0.14, 0.17];
        let mut l = if id.starts_with("bg_") || id.starts_with("look") || id.starts_with("o_") && !text {
            let mut l = Layer::new("L", LayerKind::Solid, 4., s);
            l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2(s);
            l.tr_mut("anchor").value = Value::V3([960., 540., 0.]);
            if !id.starts_with("bg_") { l.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.four", s))) }
            l
        } else {
            let mut l = Layer::new("L", LayerKind::Text, 4., s);
            let z = if *text { 210. } else { 420. };
            let g = l.root.child_mut("text").unwrap();
            g.prop_mut("text").unwrap().value = Value::Text(if *text { "Halo semua orang".into() } else { "Aa9".into() });
            g.prop_mut("size").unwrap().value = Value::Num(z);
            g.prop_mut("fill").unwrap().value = Value::Color([1., 0.68, 0.36, 1.]);
            l.tr_mut("position").value = Value::V3([960., 540. + z * 0.33, 0.]);
            l
        };
        presets::apply(&mut l, id, 0., s);
        c.layers.push(l);
        let mut p = Project::default();
        let cid = p.add("c", ItemKind::Comp(c), None);
        for (k, t) in T.iter().enumerate() {
            let b = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(cid, *t, 0.1, true).to_rgba8();
            let (x0, y0) = (i % cols * (4 * w + 12) + k * w, i / cols * (h + 6));
            for y in 0..h { let o = ((y0 + y) * rw + x0) * 4; out[o..o + (w - 2) * 4].copy_from_slice(&b[y * w * 4..(y * w + w - 2) * 4]) }
        }
        println!("{} {}: {name}", i / cols, i % cols);
    }
    image::save_buffer(&a[1], &out, rw as u32, (rows * (h + 6)) as u32, image::ColorType::Rgba8).unwrap();
}
