//! Lembar contoh efek yang ditambahkan di 1.5: `lembar_baru foto.png keluar.png`.
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = bm_media::probe(std::path::Path::new(&a[1])).unwrap();
    let store = bm_media::MediaStore::default();
    let (w, h) = (256u32, 192u32);
    let (fw, fh) = (f.w as f64, f.h as f64);
    let list: Vec<&str> = registry::effects().map(|e| e.kind).filter(|k| bm_render::is_new(k) && !k.starts_with("fx.ch_")).filter(|k| !matches!(*k, "fx.shakedeblur" | "fx.rollshutter" | "fx.warpstab" | "fx.psmap" | "fx.matchgrain")).collect();
    let cols = 7;
    let mut out = image::RgbaImage::new(w * cols, (list.len() as u32).div_ceil(cols) * h);
    let n = Value::Num;
    for (i, k) in list.iter().enumerate() {
        let mut p = Project::default();
        let id = p.add("f", ItemKind::Footage(f.clone()), None);
        let size = [fw, fh];
        let mut c = Comp::new(f.w, f.h, 25., 6.);
        c.bg = [0.12, 0.13, 0.16];
        let mut l = Layer::new("a", LayerKind::Item(id), 6., size);
        l.tr_mut("anchor").value = Value::V3([fw / 2., fh / 2., 0.]);
        let mut b = Layer::new("b", LayerKind::Solid, 6., size);
        b.visible = false;
        b.tr_mut("anchor").value = Value::V3([fw / 2., fh / 2., 0.]);
        if let Some(s) = b.root.child_mut("source") { s.prop_mut("size").unwrap().value = Value::V2(size) }
        b.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.fractal", size)));
        for (x, y, r) in [(0.43, 0.25, 0.16), (0.43, 0.25, 0.26)] { l.root.child_mut("masks").unwrap().items.push(Node::Group(new_group("mask", [1.; 2]).with("mode", n(4.)).with("path", Value::Path(BPath::ellipse(fw * x, fh * y, fw * r, fw * r))))) }
        let mut g = new_group(k, size);
        let v: Vec<(&str, Value)> = match *k {
            "fx.reshape" => vec![("percent", n(80.))], "fx.smear" => vec![("offset", Value::V2([fw * 0.07, -fh * 0.05])), ("scale", n(130.))], "fx.carddance" => vec![("g1", n(b.id as f64)), ("pz_src", n(1.)), ("pz_mul", n(0.6)), ("rx_src", n(1.)), ("cam_x", n(30.)), ("cam_y", n(25.)), ("cam_dist", n(1.3))],
            "fx.warpo" => vec![("layer", n(b.id as f64))], "fx.vr_rotate" => vec![("pan", n(90.)), ("tilt", n(30.))], "fx.keyclean" => vec![("contrast", n(200.))], "fx.threads" => vec![("coverage", n(70.))], "fx.bender" => vec![("amount", n(60.))], "fx.mercury" => vec![("rate", n(3.)), ("influence", n(150.))],
            "fx.vectorblur" => vec![("amount", n(50.))], "fx.vr_noise" | "fx.vr_grad" => vec![("opacity", n(80.))], "fx.foam" => vec![("size", n(70.)), ("rate", n(20.)), ("prod_x", n(150.))], "fx.bubbles" => vec![("size", n(30.))], "fx.hair" => vec![("length", n(40.))], "fx.vegas" => vec![("width", n(8.))], "fx.waveworld" => vec![("view", n(1.)), ("amp2", n(0.5)), ("freq1", n(3.)), ("freq2", n(2.))], "fx.vr_blur" => vec![("amount", n(40.))], "fx.blobby" => vec![("cut", n(45.)), ("soft", n(14.))], "fx.glue" => vec![("paint", n(1.)), ("span", n(3.))],
            _ => vec![],
        };
        for (q, x) in v { g.prop_mut(q).unwrap_or_else(|| panic!("{k}.{q}")).value = x }
        if *k == "fx.ripplepulse" { let q = g.prop_mut("pulse").unwrap(); for (t, v) in [(0.9, 0.), (1.1, 120.), (1.3, -80.), (1.6, 0.)] { q.set_key(t, n(v)); } g.prop_mut("bump").unwrap().value = n(1.) }
        if *k == "fx.glue" { let q = g.prop_mut("pos").unwrap(); for (t, x, y) in [(0., 0.1, 0.2), (0.6, 0.5, 0.8), (1.1, 0.8, 0.3), (1.6, 0.5, 0.5)] { q.set_key(t, Value::V2([fw * x, fh * y])); } }
        if *k == "fx.liquify" { for (m, x) in [(0., 0.3), (1., 0.7), (4., 0.5)] { g.items.push(Node::Group(new_group("liq.stroke", size).with("mode", n(m)).with("pressure", n(90.)).with("size", n(fw * 0.35)).with("path", Value::Path(BPath { pts: vec![BPt::corner(fw * x, fh * 0.5), BPt::corner(fw * x + 60., fh * 0.35)], closed: false })))) } }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        c.layers = vec![b, l];
        let cid = p.add("c", ItemKind::Comp(c), None);
        let cc = Default::default();
        let t = std::time::Instant::now();
        let r = bm_render::Renderer::new(&p, &store, &cc).frame(cid, 1.6, h as f32 / f.h as f32 * 1., true);
        println!("{} {k} {} ms", i, t.elapsed().as_millis());
        let im = image::RgbaImage::from_raw(r.w as u32, r.h as u32, r.to_rgba8()).unwrap();
        image::imageops::overlay(&mut out, &im, (i as u32 % cols * w) as i64, (i as u32 / cols * h) as i64);
    }
    out.save(&a[2]).unwrap();
}
