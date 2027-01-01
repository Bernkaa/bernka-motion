//! Membuat proyek contoh berisi layer 3D, kamera, dan lampu untuk menguji tampilan 3D.
use bm_core::*;
fn main() {
    let mut p = Project::default();
    let s = [500., 300.];
    let mut c = Comp::new(1280, 720, 30., 5.);
    for (i, col) in [[0.9, 0.3, 0.2, 1.], [0.2, 0.7, 0.4, 1.], [0.2, 0.4, 0.9, 1.]].into_iter().enumerate() {
        let mut l = Layer::new(&format!("Kartu {}", i + 1), LayerKind::Solid, 5., s);
        l.three_d = true;
        let g = l.root.child_mut("source").unwrap();
        g.prop_mut("size").unwrap().value = Value::V2(s);
        g.prop_mut("color").unwrap().value = Value::Color(col);
        l.tr_mut("anchor").value = Value::V3([250., 150., 0.]);
        l.tr_mut("position").value = Value::V3([400. + i as f64 * 240., 360., i as f64 * 300.]);
        c.layers.push(l);
    }
    let mut k = Layer::new("Camera 1", LayerKind::Camera, 5., [1280., 720.]);
    k.tr_mut("position").value = Value::V3([200., 100., -1500.]);
    k.root.child_mut("camera").unwrap().prop_mut("target").unwrap().value = Value::V3([640., 360., 200.]);
    c.layers.insert(0, k);
    p.add("Adegan", ItemKind::Comp(c), None);
    std::fs::write(std::env::args().nth(1).expect("berkas tujuan"), p.to_json()).unwrap();
}
