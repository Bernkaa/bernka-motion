//! Efek 0.16: semua berjalan di ukuran apa pun, preset pustaka sama di GPU dan CPU, retime berpemandu, adegan 3D.
use bm_core::*;
use bm_render::{gpu, Audio, Buf, ContentCache, Media, NoMedia, Renderer};
use std::sync::Arc;

const S: [f64; 2] = [320., 180.];
fn n(v: f64) -> Value { Value::Num(v) }
fn comp(z: [f64; 2], v: Vec<Layer>) -> (Project, u64) {
    let mut p = Project::default();
    let mut c = Comp::new(z[0] as u32, z[1] as u32, 25., 5.);
    c.layers = v;
    let id = p.add("c", ItemKind::Comp(c), None);
    (p, id)
}
fn solid(z: [f64; 2], fx: Vec<Group>) -> Layer {
    let mut l = Layer::new("s", LayerKind::Solid, 5., z);
    if let Some(s) = l.root.child_mut("source") { s.prop_mut("size").unwrap().value = Value::V2(z); s.prop_mut("color").unwrap().value = Value::Color([0.5, 0.5, 0.5, 1.]) }
    l.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
    l.root.child_mut("effects").unwrap().items = fx.into_iter().map(Node::Group).collect();
    l
}
fn picture(z: [f64; 2]) -> Vec<Group> {
    let mut c = new_group("fx.circle", z);
    for (k, v) in [("radius", n(z[1] * 0.3)), ("over", n(1.)), ("color", Value::Color([0.95, 0.9, 0.2, 1.]))] { c.prop_mut(k).unwrap().value = v }
    vec![new_group("fx.four", z), c]
}
#[test]
fn new_effects_draw_something_at_any_size() {
    let mut idle = vec![];
    for s in bm_core::extra::MORE.iter().filter(|s| s.kind.starts_with("fx.")) {
        for z in [S, [1., 1.], [3., 2.], [2., 40.]] {
            let mut g = new_group(s.kind, z);
            if let Some(p) = g.prop_mut("done") { p.value = n(45.) }
            let mut v = picture(z);
            let (p0, i0) = comp(z, vec![solid(z, v.clone())]);
            v.push(g);
            let (p, id) = comp(z, vec![solid(z, v)]);
            let far = [0., 0.52, 3.].iter().map(|t| {
                let a = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, *t, 1., true);
                assert!(a.px.iter().flatten().all(|v| v.is_finite()), "{} {z:?} menghasilkan nilai rusak", s.kind);
                let b = Renderer::new(&p0, &NoMedia, &ContentCache::default()).frame(i0, *t, 1., true);
                a.px.iter().flatten().zip(b.px.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max)
            }).fold(0f32, f32::max);
            if z == S && far < 0.02 { idle.push(s.kind) }
        }
    }
    println!("tanpa perubahan pada nilai awal: {idle:?}");
    // Yang memang menunggu masukan: roda warna netral, layer lain, mask, warna yang dipilih.
    assert!(idle.iter().all(|k| matches!(*k, "fx.reflect3d" | "fx.lightwrap" | "fx.unmult" | "fx.wheels" | "fx.selective" | "fx.shadhigh" | "fx.parallax" | "fx.magnify" | "fx.lux" | "fx.stroke3d" | "fx.mosh" | "fx.gradexp" | "fx.card3d" | "fx.horizon" | "fx.edgesoft" | "fx.floor" | "fx.ocio")), "{idle:?}");
}
#[test]
fn gallery_presets_match_on_gpu() {
    gpu::force();
    if gpu::shared().is_none() { eprintln!("DILEWATI: {}", gpu::status()); return }
    let mut bad = vec![];
    for (i, e) in gallery::GALLERY.iter().enumerate().filter(|(_, e)| matches!(e.0, "fx.emitter" | "fx.flares" | "fx.twitch" | "mesh")) {
        let (kind, name) = (e.0, e.2);
        let l = if kind == "mesh" {
            let mut l = Layer::new("m", LayerKind::Mesh, 5., S);
            l.three_d = true;
            gallery::load(l.root.child_mut("mesh").unwrap(), i, S).unwrap();
            l.tr_mut("position").value = Value::V3([160., 90., 900.]);
            l.tr_mut("orientation").value = Value::V3([15., 25., 0.]);
            l
        } else {
            let mut g = new_group(kind, S);
            gallery::load(&mut g, i, S).unwrap();
            let mut v = picture(S);
            v.push(g);
            solid(S, v)
        };
        let (p, id) = comp(S, vec![l]);
        let (a, b) = (ContentCache::default(), ContentCache::default());
        let mut r = Renderer::new(&p, &NoMedia, &a);
        let x = r.frame_rgba8(id, 1.72, 1., false, true).2;
        (r.cache, r.gpu) = (&b, gpu::shared());
        let y = r.frame_rgba8(id, 1.72, 1., false, true).2;
        assert!(gpu::shared().is_some(), "GPU melaporkan kesalahan di {kind} {name}");
        let d = x.iter().zip(&y).map(|(a, b)| a.abs_diff(*b) as f64);
        let (m, f) = (d.clone().sum::<f64>() / x.len() as f64, d.filter(|d| *d > 12.).count() as f64 / x.len() as f64);
        if m > 1.2 || f > 0.02 { bad.push(format!("{kind} {name}: rata {m:.2} meleset {:.2}%", f * 100.)) }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
fn bright(l: Layer, t: f64) -> f64 {
    let (p, id) = comp(S, vec![l]);
    Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, t, 1., true).px.iter().filter(|p| p[0] > 0.05).count() as f64
}
#[test]
fn child_particles_are_born_from_their_parents() {
    // Induk satu titik diam; anaknya baru ada sesudah induk mati, atau di sepanjang jejaknya.
    let mk = |parent: Option<f64>, t: f64| {
        let mut g = new_group("fx.emitter", S);
        for (k, v) in [("rate", 1.), ("life", 1.), ("life_r", 0.), ("speed", 0.), ("gravity", 0.), ("size", 6.), ("size_r", 0.), ("over", 0.), ("turb", 0.), ("shutter", 0.)] { g.prop_mut(k).unwrap_or_else(|| panic!("{k}")).value = n(v) }
        if let Some(k) = parent {
            let mut c = new_group("part.system", S);
            for (k, v) in [("parent", k), ("per", 40.), ("life", 0.9), ("speed", 90.), ("gravity", 0.), ("size", 5.), ("dir", 0.)] { c.prop_mut(k).unwrap_or_else(|| panic!("{k}")).value = n(v) }
            g.items.push(Node::Group(c));
        }
        let mut l = solid(S, vec![g]);
        l.root.child_mut("source").unwrap().prop_mut("color").unwrap().value = Value::Color([0., 0., 0., 1.]);
        bright(l, t)
    };
    let none = mk(None, 1.4);
    println!("sendiri {none}, sebelum mati {}, sesudah mati {}, jejak {}", mk(Some(2.), 0.8), mk(Some(2.), 1.4), mk(Some(1.), 0.8));
    assert!(mk(Some(2.), 0.8) < none * 1.5 + 5.);
    assert!(mk(Some(2.), 1.4) > none * 4.);
    assert!(mk(Some(1.), 0.8) > none * 3.);
}
#[test]
fn scene_objects_move_and_multiply_by_group() {
    let mk = |f: &dyn Fn(&mut Group)| {
        let mut l = Layer::new("m", LayerKind::Mesh, 5., S);
        l.three_d = true;
        let m = l.root.child_mut("mesh").unwrap();
        m.prop_mut("size").unwrap().value = Value::V3([40.; 3]);
        let mut o = new_group("obj.model", S);
        o.prop_mut("size").unwrap().value = Value::V3([20.; 3]);
        m.items.push(Node::Group(o));
        f(m);
        l.tr_mut("anchor").value = Value::V3([20., 20., 0.]);
        l.tr_mut("position").value = Value::V3([160., 90., 0.]);
        bright(l, 0.)
    };
    let one = mk(&|_| ());
    let hid = mk(&|m| m.child_mut("obj.model").unwrap().enabled = false);
    let many = mk(&|m| { let mut g = new_group("obj.group", S); for (k, v) in [("array", n(2.)), ("count", n(6.)), ("radius", n(70.))] { if let Some(p) = g.prop_mut(k) { p.value = v } } m.items.push(Node::Group(g)) });
    println!("satu {one} sembunyi {hid} banyak {many}");
    assert!(one > 100. && hid == 0. && many > one * 1.8);
}
#[test]
fn built_in_environments_light_the_metal() {
    let mk = |map: Option<f64>| {
        let mut l = Layer::new("m", LayerKind::Mesh, 5., S);
        l.three_d = true;
        for (k, v) in [("size", Value::V3([120.; 3])), ("shape", n(0.)), ("metal", n(100.)), ("rough", n(5.)), ("color", Value::Color([1.; 4]))] { l.root.child_mut("mesh").unwrap().prop_mut(k).unwrap().value = v }
        l.tr_mut("anchor").value = Value::V3([60., 60., 0.]);
        l.tr_mut("position").value = Value::V3([160., 90., 0.]);
        if let Some(m) = map { let mut g = new_group("fx.environ", S); g.prop_mut("map").unwrap().value = n(m); l.root.child_mut("effects").unwrap().items.push(Node::Group(g)) }
        let (p, id) = comp(S, vec![l]);
        let b = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, 0., 1., true);
        assert!(b.px.iter().flatten().all(|v| v.is_finite()));
        [0, 1, 2].map(|c| b.px.iter().map(|p| p[c].min(1.)).sum::<f32>())
    };
    let v = [None, Some(1.), Some(2.), Some(3.), Some(4.)].map(mk);
    println!("{v:?}");
    // Siang kebiruan, senja kemerahan, dan semuanya berbeda dari tanpa lingkungan.
    assert!(v[2][2] > v[2][0] && v[3][0] > v[3][2]);
    for a in &v[1..] { assert!((0..3).any(|c| (a[c] - v[0][c]).abs() > 100.)) }
}

struct Jump;
/// Benda kecil di latar polos yang melompat jauh tiap frame: gerak yang tidak bisa ditebak sendiri.
fn jump(t: f64, x: f32, y: f32) -> [f32; 4] {
    let q = t as f32 * 25.;
    let c = [30. + q * 110., 90.];
    if (x - c[0]).abs() < 13. && (y - c[1]).abs() < 13. { let k = 0.5 + 0.5 * ((x - c[0]) * 0.5).sin(); return [1., k, 0.1, 1.] }
    let v = 0.35 + 0.05 * (y * 0.1).sin();
    [v, v, v, 1.]
}
impl Media for Jump {
    fn frame(&self, f: &Footage, t: f64) -> Option<Arc<Buf>> {
        let mut b = Buf::new(f.w as usize, f.h as usize, 1.);
        let t = (t * 25. + 1e-3).floor() / 25.;
        b.map(|x, y, _| jump(t, x as f32, y as f32));
        Some(Arc::new(b))
    }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
}
#[test]
fn guide_points_lead_jumps_that_flow_cannot_follow() {
    let mk = |guide: bool, warp: f64, cut: f64| {
        let mut p = Project::default();
        let f = p.add("v", ItemKind::Footage(Footage { path: "v".into(), kind: FootageKind::Video, w: 320, h: 180, fps: 25., dur: 5., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
        let mut l = Layer::new("L", LayerKind::Item(f), 5., S);
        l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
        let mut g = new_group("fx.retimer", S);
        for (k, v) in [("speed", 50.), ("warp", warp), ("sens", cut)] { if let Some(p) = g.prop_mut(k) { if k != "sens" || cut > 0. { p.value = n(v) } } }
        if guide {
            g.prop_mut("guides").unwrap().value = n(1.);
            g.prop_mut("reach").unwrap().value = n(40.);
            let q = g.prop_mut("g1").unwrap();
            // Titik mengikuti benda; waktunya waktu layer.
            for k in 0..6 { q.set_key(k as f64 * 0.04, Value::V2([30. + k as f64 * 110., 90.])); }
        }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        let mut c = Comp::new(320, 180, 25., 5.);
        c.layers.push(l);
        let id = p.add("c", ItemKind::Comp(c), None);
        let b = Renderer::new(&p, &Jump, &ContentCache::default()).frame(id, 0.12, 1., true);
        assert!(b.px.iter().flatten().all(|v| v.is_finite()));
        let mut e = 0f64;
        for y in 60..120 { for x in 20..300 { let w = jump(0.06, x as f32, y as f32); for c in 0..3 { e += ((b.px[y * b.w + x][c] - w[c]) as f64).powi(2) } } }
        e / (60. * 280. * 3.)
    };
    let (free, led) = (mk(false, 0., 0.), mk(true, 0., 0.));
    println!("galat tanpa titik {free:.5}, dengan titik {led:.5}, maju {:.5}", mk(true, 1., 0.));
    assert!(led < free * 0.5, "{free} {led}");
}
