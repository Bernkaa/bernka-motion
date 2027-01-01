//! Waktu tiap efek dengan kendali bawaan pada 1920 x 1080: `cargo run --release -p bm-render --example efek [cpu|gpu]`.
use bm_core::registry::{effects, new_group};
use bm_core::*;
use bm_render::speed::{measure, Scene};
fn main() {
    let gpu = std::env::args().nth(1).as_deref() == Some("gpu");
    let pick = std::env::args().nth(2);
    let s = [1920., 1080.];
    let one = |k: Option<&str>| {
        let mut p = Project::default();
        let mut c = Comp::new(1920, 1080, 30., 4.);
        let mut l = Layer::new("a", LayerKind::Shape, 4., s);
        l.root.child_mut("contents").unwrap().items = vec![Node::Group(new_group("shape.star", s)), Node::Group(new_group("shape.fill", s))];
        // Nilai yang bergerak membuat tiap frame dihitung ulang; layernya memenuhi bidang.
        let q = l.tr_mut("rotation");
        q.set_key(0., Value::Num(0.));
        q.set_key(4., Value::Num(90.));
        let mut b = Layer::new("b", LayerKind::Solid, 4., s);
        b.adjustment = true;
        b.tr_mut("anchor").value = Value::V3([960., 540., 0.]);
        if let Some(k) = k { b.root.child_mut("effects").unwrap().items.push(Node::Group(new_group(k, s))) }
        c.layers = vec![b, l];
        let comp = p.add("c", ItemKind::Comp(c), None);
        measure(&Scene { name: "", proj: p, comp }, gpu, std::time::Duration::from_millis(250)).unwrap_or(0.)
    };
    let base = one(None);
    let mut v: Vec<(f64, &str)> = effects().filter(|e| pick.as_deref().is_none_or(|p| e.kind.contains(p))).map(|e| (one(Some(e.kind)) - base, e.kind)).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    println!("dasar {base:.1} ms");
    for (m, k) in v { println!("{m:9.1} ms  {k}") }
}
