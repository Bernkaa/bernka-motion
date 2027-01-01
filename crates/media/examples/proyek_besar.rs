//! Buat proyek besar dan ukur: `proyek_besar <keluaran.bmotion> [layer]`.
use bm_core::registry::new_group;
use bm_core::*;
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a.get(2).map_or(800, |v| v.parse().unwrap());
    let s = [1920., 1080.];
    let (mut p, dur) = (Project::default(), 1800.);
    let build = |n: usize, seed: f64| {
        let mut c = Comp::new(1920, 1080, 30., dur);
        for i in 0..n {
            let t = i as f64 / n as f64 * (dur - 20.);
            let mut l = match i % 4 {
                0 | 1 => { let mut l = Layer::new(&format!("Teks {i}"), LayerKind::Text, dur, s); l.root.child_mut("text").unwrap().prop_mut("text").unwrap().value = Value::Text(format!("Kalimat ke-{i}")); l }
                2 => { let mut l = Layer::new(&format!("Bentuk {i}"), LayerKind::Shape, dur, s); l.root.child_mut("contents").unwrap().items = vec![Node::Group(new_group("shape.rect", s)), Node::Group(new_group("shape.fill", s))]; l }
                _ => Layer::new(&format!("Solid {i}"), LayerKind::Solid, dur, s),
            };
            (l.start, l.tin, l.tout) = (t, t, t + 15.);
            for k in 0..30 { let q = k as f64 * 0.5; l.tr_mut("position").set_key(q, Value::V3([960. + (q * 3. + seed).sin() * 500., 540. + (q * 2.).cos() * 300., 0.])); l.tr_mut("rotation").set_key(q, Value::Num(q * 10.)); }
            if i % 5 == 0 { l.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.shadow", s))) }
            if i % 7 == 0 { l.tr_mut("opacity").expr = Some("linear(time, inPoint, inPoint + 1, 0, 100)".into()) }
            c.layers.push(l);
        }
        c
    };
    let subs: Vec<u64> = (0..4).map(|i| p.add(&format!("Adegan {i}"), ItemKind::Comp(build(n / 4, i as f64)), None)).collect();
    let mut c = build(n, 9.);
    for (i, id) in subs.iter().enumerate() { let mut l = Layer::new(&format!("Adegan {i}"), LayerKind::Item(*id), dur, s); l.collapse = i % 2 == 0; c.layers.push(l) }
    let id = p.add("Utama", ItemKind::Comp(c), None);
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.;
    let t = Instant::now(); let j = p.to_json(); println!("simpan {:.0} ms, {:.1} MB", ms(t), j.len() as f64 / 1e6);
    let t = Instant::now(); let q = Project::from_json(&j).unwrap(); println!("buka {:.0} ms", ms(t));
    let t = Instant::now(); let mut r = q.clone(); r.comp_mut(id).unwrap().layers[3].name = "x".into(); println!("satu suntingan {:.1} ms", ms(t));
    let cache = bm_render::ContentCache::default();
    let m = bm_media::MediaStore::default();
    let v = bm_render::Renderer::new(&q, &m, &cache);
    let mut w = 0f64;
    let t = Instant::now();
    for i in 0..60 { let u = Instant::now(); v.shown(id, i as f64 * 29.7 + 3., 0.5, true); w = w.max(ms(u)) }
    println!("60 frame tersebar: rata {:.0} ms, terlama {w:.0} ms", ms(t) / 60.);
    std::fs::write(&a[1], j).unwrap();
}
