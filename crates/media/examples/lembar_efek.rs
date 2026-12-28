//! Lembar kontak semua efek untuk pemeriksaan visual: `cargo run --release -p bm-media --example lembar_efek -- keluar.png`
use bm_core::*;
use bm_render::{Buf, ContentCache, NoMedia, Renderer};
fn main() {
    let (w, h, cols) = (240usize, 135usize, 10usize);
    let s = [480., 270.];
    let fx: Vec<_> = registry::effects().filter(|e| e.cat != "Expression Controls").collect();
    let rows = fx.len().div_ceil(cols);
    let mut out = vec![0u8; cols * w * rows * (h + 16) * 4];
    for (i, e) in fx.iter().enumerate() {
        let mut p = Project::default();
        let mut c = Comp::new(480, 270, 25., 4.);
        // Subjek: gradasi empat warna dengan teks, digabung agar efek melihat satu gambar.
        let mut base = Comp::new(480, 270, 25., 4.);
        let mut bg = Layer::new("bg", LayerKind::Solid, 4., s);
        bg.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2(s);
        bg.tr_mut("anchor").value = Value::V3([240., 135., 0.]);
        bg.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.four", s)));
        let mut t = Layer::new("t", LayerKind::Text, 4., s);
        t.root.child_mut("text").unwrap().prop_mut("text").unwrap().value = Value::Text("Aa9".into());
        t.tr_mut("position").value = Value::V3([240., 170., 0.]);
        let alpha = matches!(e.kind, "fx.shadow" | "fx.outline" | "fx.bevel" | "fx.choker" | "fx.echo" | "fx.glow");
        base.layers = if alpha { vec![t] } else { vec![t, bg] };
        let b = p.add("base", ItemKind::Comp(base), None);
        let mut l = Layer::new("L", LayerKind::Item(b), 4., s);
        l.tr_mut("anchor").value = Value::V3([240., 135., 0.]);
        let mut g = new_group(e.kind, s);
        let mut set = |k: &str, v: f64| if let Some(p) = g.prop_mut(k) { p.value = Value::Num(v) };
        match e.kind { "fx.hue" => set("hue", 120.), "fx.levels" => set("gamma", 2.), "fx.brightness" => set("contrast", 60.), "fx.exposure" => set("exposure", 1.), "fx.balance" => set("mr", 80.), "fx.temperature" => set("temp", 80.), "fx.transform" => set("rotation", 20.), "fx.choker" => set("amount", 3.), _ => {} }
        if e.kind == "fx.offset" { g.prop_mut("shift").unwrap().value = Value::V2([330., 170.]) }
        if e.kind == "fx.corner" { g.prop_mut("tr").unwrap().value = Value::V2([420., 60.]) }
        if e.kind == "fx.curves" { g.prop_mut("rgb").unwrap().value = Value::Curve(vec![[0., 0.], [0.3, 0.1], [0.7, 0.9], [1., 1.]]) }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        c.bg = [0.25, 0.27, 0.3];
        c.layers = vec![l];
        let id = p.add("c", ItemKind::Comp(c), None);
        let f: Buf = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, 1.2, 0.5, true);
        let d = f.to_rgba8();
        let (x0, y0) = (i % cols * w, i / cols * (h + 16));
        for y in 0..h { let o = ((y0 + y) * cols * w + x0) * 4; out[o..o + w * 4].copy_from_slice(&d[y * w * 4..(y + 1) * w * 4]); }
        println!("{i}\t{}", e.label);
    }
    let f = std::env::args().nth(1).unwrap_or("lembar_efek.png".into());
    image::save_buffer(f, &out, (cols * w) as u32, (rows * (h + 16)) as u32, image::ColorType::Rgba8).unwrap();
}
