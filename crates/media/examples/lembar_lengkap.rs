//! Lembar contoh kendali tambahan: `cargo run --example lembar_lengkap -- gambar.png keluaran.png`.
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n = |v: f64| Value::Num(v);
    let c = |r: f64, g: f64, b: f64| Value::Color([r, g, b, 1.]);
    let p2 = |x: f64, y: f64| Value::V2([x, y]);
    let mut v: Vec<(&str, Vec<(&str, Value)>)> = (3..18).map(|i| ("fx.fractal", vec![("type", n(i as f64)), ("size", n(90.)), ("contrast", n(130.))])).collect();
    v.push(("fx.fractal", vec![("noise", n(0.)), ("size", n(60.)), ("complexity", n(2.))]));
    for i in 1..9 { v.push(("fx.turbulent", vec![("disp", n(i as f64)), ("amount", n(70.)), ("size", n(90.)), ("pin", n(1.))])) }
    for (o, k) in [(2., 0.), (4., 1.), (0., 2.)] { v.push(("fx.glow", vec![("threshold", n(55.)), ("radius", n(40.)), ("intensity", n(1.5)), ("op", n(o)), ("colors", n(1.)), ("comp", n(k)), ("loops", n(2.)), ("ca", c(1., 0.9, 0.4)), ("cb", c(0.9, 0.1, 0.5))])) }
    v.push(("fx.shatter", vec![("pdir", n(30.)), ("reps", n(9.)), ("cam_y", n(35.)), ("side_mode", n(1.)), ("side_color", c(0.9, 0.4, 0.1)), ("extrude", n(30.)), ("force", n(1.2))]));
    v.push(("fx.shatter", vec![("view", n(2.)), ("radius", n(250.)), ("radius2", n(120.)), ("point2", p2(420., 400.))]));
    for i in 1..12 { v.push(("fx.particles", vec![("anim", n(i as f64)), ("rate", n(260.)), ("over", n(0.)), ("cam_x", n(-14.)), ("depth", n(60.)), ("floor", n((i == 1) as u8 as f64)), ("grid", n((i == 1) as u8 as f64)), ("floor_y", n(80.))])) }
    v.push(("fx.grade", vec![("vignette", n(90.)), ("v_round", n(-100.)), ("v_feather", n(15.)), ("hs", Value::Curve(vec![[0., 0.9], [0.1, 0.9], [0.2, 0.1], [1., 0.1]]))]));
    v.push(("fx.selective", vec![("c0x", n(-60.)), ("m0x", n(70.)), ("c8x", n(60.)), ("y6x", n(70.))]));
    v.push(("fx.hue", vec![("h0", n(120.)), ("s4", n(-100.))]));
    v.push(("fx.colorama", vec![("usegrad", n(1.)), ("grad", Value::Text("0:0b1030 0.5:e2456b 1:ffe9a8".into()))]));
    v.push(("fx.caustics", vec![("water", n(99.)), ("wave", n(1.2)), ("depth", n(0.4))]));
    let (w, h) = (256usize, 256usize);
    let cols = 8;
    let mut out = image::RgbaImage::new((cols * w) as u32, (v.len().div_ceil(cols) * h) as u32);
    for (i, (k, s)) in v.iter().enumerate() {
        let mut p = Project::default();
        let f = bm_media::probe(std::path::Path::new(&a[1])).unwrap();
        let z = [f.w as f64, f.h as f64];
        let it = p.add("g", ItemKind::Footage(f), None);
        let mut cm = Comp::new(z[0] as u32, z[1] as u32, 25., 4.);
        let mut l = Layer::new("g", LayerKind::Item(it), 4., z);
        l.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
        let mut g = new_group(k, z);
        for (q, x) in s { g.prop_mut(q).unwrap().value = x.clone() }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        let mut air = Layer::new("air", LayerKind::Solid, 4., z);
        air.id = 99; air.visible = false;
        let mut g = new_group("fx.fractal", z);
        g.prop_mut("size").unwrap().value = n(70.);
        g.prop_mut("complexity").unwrap().value = n(2.);
        air.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        cm.layers = vec![l, air];
        let id = p.add("c", ItemKind::Comp(cm), None);
        let (m, cc) = (bm_media::MediaStore::default(), Default::default());
        let b = bm_render::Renderer::new(&p, &m, &cc).frame(id, 1.4, w as f32 / z[0] as f32, true);
        let t = image::RgbaImage::from_raw(b.w as u32, b.h as u32, b.to_rgba8()).unwrap();
        image::imageops::replace(&mut out, &t, ((i % cols) * w) as i64, ((i / cols) * h) as i64);
    }
    out.save(&a[2]).unwrap();
}
