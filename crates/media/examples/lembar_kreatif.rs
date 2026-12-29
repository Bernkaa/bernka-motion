//! Lembar kontak efek tertentu pada adegan 1080p bergerak.
//! Pemakaian: lembar_kreatif keluar.png fx.a,fx.b [waktu]   (parameter: fx.a:kunci=nilai:kunci=nilai)
use bm_core::*;
use bm_render::{ContentCache, NoMedia, Renderer};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t: f64 = a.get(3).and_then(|t| t.parse().ok()).unwrap_or(1.2);
    let s = [1920., 1080.];
    let v: Vec<&str> = a[2].split(',').collect();
    let (w, h, cols) = (480usize, 270usize, 4usize);
    let rows = v.len().div_ceil(cols);
    let mut out = vec![0u8; cols * w * rows * h * 4];
    for (i, e) in v.iter().enumerate() {
        let mut q = e.split(':');
        let kind = q.next().unwrap();
        let mut p = Project::default();
        let mut base = Comp::new(1920, 1080, 25., 6.);
        let solid = |c: &str| { let mut l = Layer::new(c, LayerKind::Solid, 6., s); l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2(s); l.tr_mut("anchor").value = Value::V3([960., 540., 0.]); l };
        let mut bg = solid("bg");
        bg.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.four", s)));
        let mut n = new_group("fx.cells", s);
        n.name = "sel".into();
        let mut tx = Layer::new("t", LayerKind::Text, 6., s);
        let g = tx.root.child_mut("text").unwrap();
        g.prop_mut("text").unwrap().value = Value::Text("GERAK".into());
        g.prop_mut("size").unwrap().value = Value::Num(420.);
        tx.tr_mut("position").set_key(0., Value::V3([700., 690., 0.]));
        tx.tr_mut("position").set_key(3., Value::V3([1220., 690., 0.]));
        let dark = std::env::var("GELAP").is_ok();
        let alpha = !dark && matches!(kind, "fx.energy" | "fx.softshadow" | "fx.twitch" | "fx.lighttrans");
        base.layers = if dark { vec![] } else if alpha { vec![tx] } else { vec![tx, bg] };
        let b = p.add("base", ItemKind::Comp(base), None);
        let mut c = Comp::new(1920, 1080, 25., 6.);
        let mut l = Layer::new("L", LayerKind::Item(b), 6., s);
        l.tr_mut("anchor").value = Value::V3([960., 540., 0.]);
        let mut d = solid("peta");
        d.visible = false;
        d.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.ramp", s)));
        let preset = kind.strip_prefix('=');
        if let Some(id) = preset { bm_core::presets::apply(&mut l, id, 0., s); }
        let mut g = new_group(if preset.is_some() { "fx.slider" } else { kind }, s);
        for kv in q { let (k, x) = kv.split_once('=').unwrap(); let q = g.prop_mut(k).unwrap(); q.value = if x == "peta" { Value::Num(d.id as f64) } else { Value::Num(x.parse().unwrap()) } }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        c.bg = [0.13, 0.14, 0.17];
        c.layers = vec![l, d];
        let id = p.add("c", ItemKind::Comp(c), None);
        let t0 = std::time::Instant::now();
        let f = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, t, if std::env::var("PENUH").is_ok() { 1. } else { 0.25 }, true);
        let ms = t0.elapsed().as_millis();
        let f = if f.w > w { f.gen_size(w, h) } else { f };
        let d = f.to_rgba8();
        for y in 0..h { let o = ((i / cols * h + y) * cols * w + i % cols * w) * 4; out[o..o + w * 4].copy_from_slice(&d[y * w * 4..(y + 1) * w * 4]); }
        println!("{i} {e} {ms} ms");
    }
    image::save_buffer(&a[1], &out, (cols * w) as u32, (rows * h) as u32, image::ColorType::Rgba8).unwrap();
}
