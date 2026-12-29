//! `uji3d <model> <keluaran.png> [detik] [mode]`: model di atas lantai dengan bayangan. mode: polos | lampu | potong
use bm_core::registry::new_group;
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (t, mode) = (a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.), a.get(3).map_or("lampu", |s| s.as_str()));
    let z = [1280., 720.];
    let mut p = Project::default();
    let mut c = Comp::new(1280, 720, 30., 10.);
    c.bg = [0.16, 0.18, 0.21];
    let f = bm_media::probe(std::path::Path::new(&a[0])).unwrap();
    let (w, h) = (f.w as f64, f.h as f64);
    let id = p.add("m", ItemKind::Footage(f), None);
    let set = |l: &mut Layer, g: &str, k: &str, v: Value| l.root.child_mut(g).unwrap().prop_mut(k).unwrap().value = v;
    let mut m = Layer::new("Model", LayerKind::Item(id), 10., z);
    m.three_d = true;
    m.tr_mut("anchor").value = Value::V3([w / 2., h / 2., 0.]);
    m.tr_mut("position").value = Value::V3([640., 560. - h / 2., 0.]);
    m.tr_mut("rotation_y").value = Value::Num(28.);
    set(&mut m, "material", "cast", Value::Num(1.));
    c.layers.push(m);
    if mode == "potong" {
        for (i, col) in [[0.95, 0.45, 0.25, 1.], [0.2, 0.6, 0.85, 0.7]].into_iter().enumerate() {
            let mut s = Layer::new("Kartu", LayerKind::Solid, 10., z);
            set(&mut s, "source", "size", Value::V2([420., 300.]));
            set(&mut s, "source", "color", Value::Color(col));
            s.three_d = true;
            s.tr_mut("anchor").value = Value::V3([210., 150., 0.]);
            s.tr_mut("position").value = Value::V3([640., 330., 0.]);
            s.tr_mut("rotation_y").value = Value::Num(40. - 85. * i as f64);
            set(&mut s, "material", "cast", Value::Num(1.));
            c.layers.push(s);
        }
    }
    if mode != "polos" {
        let mut s = Layer::new("Lantai", LayerKind::Solid, 10., z);
        set(&mut s, "source", "size", Value::V2([2600., 2600.]));
        set(&mut s, "source", "color", Value::Color([0.75, 0.76, 0.78, 1.]));
        s.three_d = true;
        s.tr_mut("anchor").value = Value::V3([1300., 1300., 0.]);
        s.tr_mut("position").value = Value::V3([640., 561., 0.]);
        s.tr_mut("rotation_x").value = Value::Num(-90.);
        c.layers.push(s);
        for (ty, i, pos) in [(2., 110., [1250., -500., -900.]), (0., 45., [0.; 3])] {
            let mut l = Layer::new("Lampu", LayerKind::Light, 10., z);
            l.tr_mut("position").value = Value::V3(pos);
            let g = l.root.child_mut("light").unwrap();
            for (k, v) in [("type", Value::Num(ty)), ("intensity", Value::Num(i)), ("target", Value::V3([640., 450., 0.])), ("shadows", Value::Num(1.)), ("darkness", Value::Num(85.)), ("diffusion", Value::Num(60.)), ("cone", Value::Num(110.))] { g.prop_mut(k).unwrap().value = v }
            c.layers.push(l);
        }
        let mut k = Layer::new("Kamera", LayerKind::Camera, 10., z);
        k.tr_mut("position").value = Value::V3([640., 150., -1500.]);
        k.root.child_mut("camera").unwrap().prop_mut("target").unwrap().value = Value::V3([640., 380., 0.]);
        k.root.child_mut("camera").unwrap().prop_mut("zoom").unwrap().value = Value::Num(1700.);
        c.layers.push(k);
    }
    let _ = new_group;
    let id = p.add("c", ItemKind::Comp(c), None);
    if let Some(f) = std::env::var_os("PROYEK") { std::fs::write(f, p.to_json()).unwrap() }
    let (ms, k) = (bm_media::MediaStore::default(), bm_render::ContentCache::default());
    let r = bm_render::Renderer::new(&p, &ms, &k);
    r.frame_rgba8(id, t, 1., true, false);
    let t0 = std::time::Instant::now();
    let (w, h, d) = r.frame_rgba8(id, t, 1., true, false);
    eprintln!("{} {} ms {:?}", a[0].rsplit('/').next().unwrap(), t0.elapsed().as_millis(), ms.errors.lock().unwrap().values().next());
    image::save_buffer(&a[1], &d, w as u32, h as u32, image::ColorType::Rgba8).unwrap();
}
