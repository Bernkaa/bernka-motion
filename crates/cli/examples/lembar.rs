use bm_core::*;
// lembar <gambar> <spek> <keluaran.png> [kolom] [w] [h] [t]
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (col, w, h, t) = (a.get(4).map_or(6, |v| v.parse().unwrap()), a.get(5).map_or(480u32, |v| v.parse().unwrap()), a.get(6).map_or(270u32, |v| v.parse().unwrap()), a.get(7).map_or(1.2f64, |v| v.parse().unwrap()));
    let spec = std::fs::read_to_string(&a[2]).unwrap();
    let (fw, fh) = (1920u32, 1920 * h / w);
    let s = [fw as f64, fh as f64];
    let mut out = vec![];
    for l in spec.lines().filter(|l| !l.trim().is_empty()) {
        let (k, r) = l.split_once(' ').unwrap_or((l, ""));
        let mut p = Project::default();
        let mut c = Comp::new(fw, fh, 30., 6.); c.bg = [0.05, 0.05, 0.07];
        let (r, bare) = r.strip_prefix('!').map_or((r, false), |r| (r, true));
        let mut ly = if bare { let mut l = Layer::new("s", LayerKind::Solid, 6., s); let g = l.root.child_mut("source").unwrap(); g.prop_mut("size").unwrap().value = Value::V2(s); g.prop_mut("color").unwrap().value = Value::Color([0.03, 0.035, 0.06, 1.]); l.tr_mut("anchor").value = Value::V3([s[0] / 2., s[1] / 2., 0.]); l } else {
            let f = bm_media::probe(std::path::Path::new(&a[1])).unwrap();
            let z = [f.w as f64, f.h as f64];
            let i = p.add("img", ItemKind::Footage(f), None);
            // Dibungkus komposisi seukuran layar supaya mengisi penuh.
            let mut q = Comp::new(fw, fh, 30., 6.);
            let mut m = Layer::new("m", LayerKind::Item(i), 6., z);
            m.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
            let k = (s[0] / z[0]).max(s[1] / z[1]) * 100.;
            m.tr_mut("scale").value = Value::V3([k, k, 100.]);
            m.tr_mut("position").value = Value::V3([s[0] / 2., s[1] / 2. + (z[1] * k / 100. - s[1]) * 0.3, 0.]);
            q.layers.push(m);
            let n = p.add("q", ItemKind::Comp(q), None);
            let mut l = Layer::new("l", LayerKind::Item(n), 6., s);
            l.tr_mut("anchor").value = Value::V3([s[0] / 2., s[1] / 2., 0.]);
            l
        };
        if k == "mesh" {
            let mut m = Layer::new("3D", LayerKind::Mesh, 6., s); m.three_d = true;
            m.tr_mut("position").value = Value::V3([s[0] / 2., s[1] / 2. + 60., 200.]); m.tr_mut("orientation").value = Value::V3([18., 28., 0.]);
            let (r, fx) = r.split_once('&').unwrap_or((r, ""));
            let g = gallery::parse(k, r, s).unwrap(); m.root.child_mut("mesh").unwrap().items = g.items;
            for f in fx.split('&').filter(|f| !f.trim().is_empty()) { let (k, a) = f.trim().split_once(' ').unwrap_or((f.trim(), "")); m.root.child_mut("effects").unwrap().items.push(Node::Group(gallery::parse(k, a, s).unwrap())) }
            c.layers.push(m); c.bg = [0.42, 0.47, 0.55];
            let mut g = Layer::new("k", LayerKind::Light, 6., s); g.tr_mut("position").value = Value::V3([400., -300., -900.]); let q = g.root.child_mut("light").unwrap(); q.prop_mut("type").unwrap().value = Value::Num(1.); q.prop_mut("intensity").unwrap().value = Value::Num(130.); c.layers.push(g);
            let mut g = Layer::new("a", LayerKind::Light, 6., s); let q = g.root.child_mut("light").unwrap(); q.prop_mut("type").unwrap().value = Value::Num(0.); q.prop_mut("intensity").unwrap().value = Value::Num(35.); c.layers.push(g);
        } else {
        ly.root.child_mut("effects").unwrap().items.push(Node::Group(gallery::parse(k, r, s).unwrap_or_else(|e| panic!("{l}: {e}"))));
        c.layers.push(ly); }
        if k == "fx.lux" { let mut g = Layer::new("lampu", LayerKind::Light, 6., s); g.tr_mut("position").value = Value::V3([500., 60., -200.]); let q = g.root.child_mut("light").unwrap(); q.prop_mut("type").unwrap().value = Value::Num(2.); q.prop_mut("cone").unwrap().value = Value::Num(40.); q.prop_mut("target").unwrap().value = Value::V3([1100., 900., 300.]); c.layers.push(g) }
        let id = p.add("c", ItemKind::Comp(c), None);
        let e = bm_media::MediaStore::default();
        let cache = Default::default();
        let t0 = std::time::Instant::now();
        let (x, y, px) = bm_render::Renderer::new(&p, &e, &cache).frame_rgba8(id, t, w as f32 / fw as f32, true, false);
        println!("{:>6} ms  {k}", t0.elapsed().as_millis());
        out.push((x, y, px));
    }
    let rows = out.len().div_ceil(col);
    let mut o = bm_media::image::RgbaImage::from_pixel(col as u32 * (w + 4), rows as u32 * (h + 4), bm_media::image::Rgba([255, 255, 255, 255]));
    for (i, (x, y, px)) in out.into_iter().enumerate() { bm_media::image::imageops::overlay(&mut o, &bm_media::image::RgbaImage::from_raw(x as u32, y as u32, px).unwrap(), ((i % col) as u32 * (w + 4)) as i64, ((i / col) as u32 * (h + 4)) as i64) }
    o.save(&a[3]).unwrap();
}
