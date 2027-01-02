//! Lembar contoh kendali efek 1.9: `lembar_19 foto.png keluar.png`.
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let f = bm_media::probe(std::path::Path::new(&a[1])).unwrap();
    let store = bm_media::MediaStore::default();
    let (w, h, n) = (256u32, 256u32, Value::Num);
    let lit = |k: f64| vec![("lit", Value::Num(1.)), ("spec", Value::Num(80.)), ("rough", Value::Num(k))];
    let mut list: Vec<(&str, Vec<(&str, Value)>)> = (1..10).map(|m| ("fx.kaleido", vec![("mode", n(m as f64)), ("size", n(40.))])).collect();
    for t in 3..10 { list.push(("fx.cells", vec![("type", n(t as f64)), ("size", n(70.))])) }
    list.push(("fx.globe", { let mut v = lit(20.); v.extend([("reflect", n(60.)), ("rx", n(20.))]); v }));
    list.push(("fx.globe", { let mut v = lit(50.); v.extend([("metal", n(100.)), ("lcolor", Value::Color([1., 0.7, 0.3, 1.]))]); v }));
    list.push(("fx.cylinder", { let mut v = lit(25.); v.extend([("roll", n(25.)), ("tilt", n(20.))]); v }));
    for i in [0., 40.] { list.push(("fx.iris", vec![("points", n(5.)), ("use_inner", n(1.)), ("inner", n(i + 20.)), ("done", n(35.))])) }
    for d in [30., 60.] { list.push(("fx.glasswipe", vec![("done", n(d))])) }
    list.push(("fx.optics", vec![("amount", n(60.)), ("optimal", n(1.))]));
    for t in 5..9 { list.push(("fx.wave", vec![("type", n(t as f64)), ("height", n(20.)), ("pin", n(1.))])) }
    let cols = 7;
    let mut out = image::RgbaImage::new(w * cols, (list.len() as u32).div_ceil(cols) * h);
    for (i, (k, v)) in list.iter().enumerate() {
        let mut p = Project::default();
        let id = p.add("f", ItemKind::Footage(f.clone()), None);
        let size = [f.w as f64, f.h as f64];
        let mut c = Comp::new(f.w, f.h, 25., 6.);
        c.bg = [0.12, 0.13, 0.16];
        let mut l = Layer::new("a", LayerKind::Item(id), 6., size);
        l.tr_mut("anchor").value = Value::V3([size[0] / 2., size[1] / 2., 0.]);
        let mut g = new_group(k, size);
        for (q, x) in v { g.prop_mut(q).unwrap_or_else(|| panic!("{k}.{q}")).value = x.clone() }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        c.layers = vec![l];
        let cid = p.add("c", ItemKind::Comp(c), None);
        let r = bm_render::Renderer::new(&p, &store, &Default::default()).frame(cid, 1.6, h as f32 / f.h as f32, true);
        let im = image::RgbaImage::from_raw(r.w as u32, r.h as u32, r.to_rgba8()).unwrap();
        image::imageops::overlay(&mut out, &im, (i as u32 % cols * w) as i64, (i as u32 / cols * h) as i64);
    }
    out.save(&a[2]).unwrap();
}
