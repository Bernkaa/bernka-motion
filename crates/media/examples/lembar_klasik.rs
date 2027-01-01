//! Lembar contoh efek dalam paket Classic Effects: `lembar_klasik foto.png keluar.png`.
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = bm_media::probe(std::path::Path::new(&a[1])).unwrap();
    let store = bm_media::MediaStore::default();
    let pack = packs::PACKS.iter().find(|p| p.id == "classic").unwrap();
    let (w, h) = (240u32, 180u32);
    let (fw, fh) = (f.w as f64, f.h as f64);
    let list: Vec<&str> = pack.fx.iter().copied().filter(|k| !["menu", "point3", "growbounds"].contains(k)).collect();
    let cols = 9;
    let mut out = image::RgbaImage::new(w * cols, (list.len() as u32).div_ceil(cols) * h);
    for (i, k) in list.iter().enumerate() {
        let mut p = Project::default();
        let id = p.add("f", ItemKind::Footage(f.clone()), None);
        let size = [fw, fh];
        let mut c = Comp::new(f.w, f.h, 25., 4.);
        c.bg = [0.25, 0.25, 0.3];
        let mut l = Layer::new("a", LayerKind::Item(id), 4., size);
        l.tr_mut("anchor").value = Value::V3([fw / 2., fh / 2., 0.]);
        let mut b = Layer::new("b", LayerKind::Solid, 4., size);
        b.visible = false;
        b.tr_mut("anchor").value = Value::V3([fw / 2., fh / 2., 0.]);
        if let Some(s) = b.root.child_mut("source") { s.prop_mut("size").unwrap().value = Value::V2(size) }
        b.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.fractal", size)));
        let mut g = new_group(&format!("fx.{k}"), size);
        for n in &mut g.items { if let Node::Prop(q) = n { if ["layer", "l1", "right", "back"].contains(&q.key.as_str()) { q.value = Value::Num(b.id as f64) } } }
        for (key, v) in [("fx.chblur", vec![("r", 60.)]), ("fx.arith", vec![("r", 128.), ("b", 64.)]), ("fx.balancehls", vec![("hue", 120.)]), ("fx.coloroffset", vec![("r", 90.)]), ("fx.kernel", vec![("k2", -1.), ("k4", -1.), ("k6", -1.), ("k8", -1.), ("k5", 5.)]), ("fx.changecolor", vec![("hue", 180.)]), ("fx.levelsind", vec![("r_g", 2.), ("b_ow", 120.)]), ("fx.gpg", vec![("rg", 2.), ("bn", 0.4)]), ("fx.numbers", vec![("value", 1234567.)]), ("fx.noisehls", vec![("hue", 40.), ("light", 60.)]), ("fx.ballaction", vec![("scatter", 8.)]), ("fx.scatter", vec![("amount", 20.)]), ("fx.videolimit", vec![("max", 60.)])] {
            if key == g.kind { for (q, x) in v { g.prop_mut(q).unwrap().value = Value::Num(x) } }
        }
        if *k == "bezwarp" { g.prop_mut("p1").unwrap().value = Value::V2([fw * 0.15, fh * 0.2]); g.prop_mut("p8").unwrap().value = Value::V2([fw * 0.66, fh * 0.7]) }
        if *k == "writeon" { let q = g.prop_mut("brush").unwrap(); q.set_key(0., Value::V2([fw * 0.1, fh * 0.2])); q.set_key(1., Value::V2([fw * 0.5, fh * 0.8])); q.set_key(2., Value::V2([fw * 0.9, fh * 0.2])); }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        c.layers = vec![b, l];
        let cid = p.add("c", ItemKind::Comp(c), None);
        let cc = Default::default();
        let t = std::time::Instant::now();
        let r = bm_render::Renderer::new(&p, &store, &cc).frame(cid, 1.6, h as f32 / f.h as f32, true);
        println!("{} {k} {} ms", i, t.elapsed().as_millis());
        let im = image::RgbaImage::from_raw(r.w as u32, r.h as u32, r.to_rgba8()).unwrap();
        image::imageops::overlay(&mut out, &im, (i as u32 % cols * w) as i64, (i as u32 / cols * h) as i64);
    }
    out.save(&a[2]).unwrap();
}
