//! Lembar kontak objek 3D: replikator, deformasi, dan lingkungan.
use bm_core::*;
use bm_render::{ContentCache, NoMedia, Renderer};
fn main() {
    let out = std::env::args().nth(1).unwrap();
    let s = [1920., 1080.];
    let n = Value::Num;
    let v3 = |a: f64, b: f64, c: f64| Value::V3([a, b, c]);
    type Fx = Vec<(&'static str, Vec<(&'static str, Value)>)>;
    let e = |k: f64| ("fx.environ", vec![("intensity", n(k))]);
    let sheet: Vec<(f64, f64, f64, Fx)> = vec![
        (1., 180., 100., vec![e(130.), ("fx.replicate", vec![("nx", n(9.)), ("ny", n(5.)), ("spacing", v3(230., 230., 230.)), ("rand_pos", v3(0., 0., 400.)), ("rand_rot", n(12.))])]),
        (0., 170., 100., vec![e(130.), ("fx.replicate", vec![("mode", n(1.)), ("count", n(16.)), ("radius", n(700.))])]),
        (1., 90., 0., vec![e(130.), ("fx.replicate", vec![("mode", n(2.)), ("count", n(260.)), ("radius", n(420.)), ("rand_scale", n(60.))])]),
        (0., 620., 100., vec![e(150.)]),
        (0., 620., 100., vec![e(150.), ("fx.deform", vec![("noise", n(260.)), ("noise_size", n(170.))])]),
        (1., 520., 0., vec![e(130.), ("fx.deform", vec![("twist", n(120.)), ("taper", n(40.))])]),
        (4., 700., 100., vec![e(150.), ("fx.deform", vec![("explode", n(60.))])]),
        (2., 110., 60., vec![e(130.), ("fx.replicate", vec![("mode", n(3.)), ("count", n(90.)), ("radius", n(420.)), ("spacing", v3(150., 90., 0.))])]),
    ];
    // `SATU=6` = gambar hanya nomor itu, resolusi penuh.
    let one: Option<usize> = std::env::var("SATU").ok().and_then(|v| v.parse().ok());
    let (w, h, cols) = (480usize, 270usize, 4usize);
    let rows = sheet.len().div_ceil(cols);
    let mut px = vec![0u8; cols * w * rows * h * 4];
    for (i, (shape, size, metal, fx)) in sheet.into_iter().enumerate() {
        if one.is_some_and(|o| o != i) { continue }
        let mut p = Project::default();
        let mut c = Comp::new(1920, 1080, 25., 6.);
        c.bg = [0.07, 0.075, 0.1];
        let mut env = Layer::new("env", LayerKind::Solid, 6., s);
        env.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2(s);
        env.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.freegrad", s)));
        env.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.flares", s)));
        env.visible = false;
        let mut l = Layer::new("m", LayerKind::Mesh, 6., s);
        l.three_d = true;
        let g = l.root.child_mut("mesh").unwrap();
        for (k, v) in [("size", v3(size, size, size)), ("shape", n(shape)), ("metal", n(metal)), ("rough", n(12.)), ("color", Value::Color([0.95, 0.95, 0.97, 1.])), ("detail", n(if size > 300. { 160. } else { 32. }))] { g.prop_mut(k).unwrap().value = v }
        l.tr_mut("anchor").value = v3(size / 2., size / 2., 0.);
        l.tr_mut("position").value = v3(960., 540., 300.);
        l.tr_mut("orientation").value = v3(-22., 28., 0.);
        for (k, set) in fx { let mut g = new_group(k, s); if k == "fx.environ" { g.prop_mut("layer").unwrap().value = n(env.id as f64) } for (a, b) in set { g.prop_mut(a).unwrap_or_else(|| panic!("{k}.{a}")).value = b } l.root.child_mut("effects").unwrap().items.push(Node::Group(g)); }
        c.layers = vec![l, env];
        let id = p.add("c", ItemKind::Comp(c), None);
        if one.is_some() { let d = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, 1., 1., true).to_rgba8(); image::save_buffer(&out, &d, 1920, 1080, image::ColorType::Rgba8).unwrap(); return }
        let t0 = std::time::Instant::now();
        let d = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, 1., 0.25, true).to_rgba8();
        println!("{i} {} ms", t0.elapsed().as_millis());
        for y in 0..h { let o = ((i / cols * h + y) * cols * w + i % cols * w) * 4; px[o..o + w * 4].copy_from_slice(&d[y * w * 4..(y + 1) * w * 4]); }
    }
    image::save_buffer(&out, &px, (cols * w) as u32, (rows * h) as u32, image::ColorType::Rgba8).unwrap();
}
