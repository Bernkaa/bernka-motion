//! Fitur 0.18: batas efek, Twitch lewat keyframe, partikel dari permukaan, urutan model, garis pemandu, vektor gerak, pantulan.
use bm_core::*;
use bm_render::{gpu, Audio, Buf, ContentCache, Media, NoMedia, Renderer};
use std::sync::{Arc, Mutex};

const S: [f64; 2] = [320., 180.];
fn n(v: f64) -> Value { Value::Num(v) }
fn fx(kind: &str, set: &[(&str, Value)]) -> Group {
    let mut g = new_group(kind, S);
    for (k, v) in set { g.prop_mut(k).unwrap_or_else(|| panic!("{kind}.{k}")).value = v.clone() }
    g
}
fn solid(col: [f64; 4], fx: Vec<Group>) -> Layer {
    let mut l = Layer::new("s", LayerKind::Solid, 5., S);
    let g = l.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2(S);
    g.prop_mut("color").unwrap().value = Value::Color(col);
    l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
    l.root.child_mut("effects").unwrap().items = fx.into_iter().map(Node::Group).collect();
    l
}
fn wrap(v: Vec<Layer>) -> (Project, u64) {
    let mut p = Project::default();
    let mut c = Comp::new(320, 180, 25., 5.);
    c.layers = v;
    let id = p.add("c", ItemKind::Comp(c), None);
    (p, id)
}
fn see(v: Vec<Layer>, t: f64) -> Buf { let (p, id) = wrap(v); Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, t, 1., true) }
fn at(b: &Buf, x: usize, y: usize) -> [f32; 4] { b.px[y * b.w + x] }
const GREY: [f64; 4] = [0.4, 0.4, 0.4, 1.];

#[test]
fn compositing_options_limit_any_effect() {
    let mk = |set: &[(&str, Value)], mask: bool, gpu_on: bool| {
        let mut g = fx("fx.invert", &[]);
        g.items.push(Node::Group(fx("opt.mask", set)));
        let mut l = solid([0.2, 0.2, 0.2, 1.], vec![g]);
        // Modus None: mask hanya menjadi acuan, layernya tidak ikut terpotong.
        if mask { l.root.child_mut("masks").unwrap().items.push(Node::Group(fx("mask", &[("mode", n(4.)), ("path", Value::Path(BPath::rect(0., 0., 160., 180.)))]))) }
        let (p, id) = wrap(vec![l]);
        let c = ContentCache::default();
        let mut r = Renderer::new(&p, &NoMedia, &c);
        if gpu_on { r.gpu = gpu::shared() }
        r.frame(id, 0., 1., true)
    };
    let full = at(&mk(&[], false, false), 40, 90)[0];
    let half = at(&mk(&[("opacity", n(50.))], false, false), 40, 90)[0];
    let none = at(&mk(&[("opacity", n(0.))], false, false), 40, 90)[0];
    assert!((half - (full + none) / 2.).abs() < 0.01 && full > none + 0.3, "{none} {half} {full}");
    let m = mk(&[("mask", n(1.))], true, false);
    assert!((at(&m, 40, 90)[0] - full).abs() < 0.01 && (at(&m, 280, 90)[0] - none).abs() < 0.01);
    let i = mk(&[("mask", n(1.)), ("invert", n(1.))], true, false);
    assert!((at(&i, 40, 90)[0] - none).abs() < 0.01 && (at(&i, 280, 90)[0] - full).abs() < 0.01);
    gpu::force();
    if gpu::shared().is_some() {
        let g = mk(&[("mask", n(1.))], true, true);
        assert!(g.px.iter().flatten().zip(m.px.iter().flatten()).all(|(a, b)| (a - b).abs() < 0.01));
    }
}
#[test]
fn a_matte_layer_limits_the_effect() {
    let mut dot = solid([1.; 4], vec![]);
    dot.root.child_mut("masks").unwrap().items.push(Node::Group(fx("mask", &[("path", Value::Path(BPath::rect(200., 0., 120., 180.)))])));
    dot.visible = false;
    let mut g = fx("fx.invert", &[]);
    g.items.push(Node::Group(fx("opt.mask", &[("matte", n(dot.id as f64))])));
    let b = see(vec![dot, solid([0.2, 0.2, 0.2, 1.], vec![g])], 0.);
    assert!(at(&b, 260, 90)[0] > at(&b, 40, 90)[0] + 0.3, "{:?} {:?}", at(&b, 260, 90), at(&b, 40, 90));
}
#[test]
fn twitch_obeys_its_keyframes_and_bakes_the_automatic_ones() {
    let mut g = fx("fx.twitch", &[("trigger", n(2.)), ("light", n(200.))]);
    let q = g.prop_mut("pulse").unwrap();
    q.set_key(1., n(100.));
    q.set_key(1.2, n(0.));
    let d = |t: f64| { let (a, b) = (see(vec![solid(GREY, vec![g.clone(), ])], t), see(vec![solid(GREY, vec![])], t)); a.px.iter().zip(&b.px).map(|(a, b)| (a[0] - b[0]).abs()).fold(0f32, f32::max) };
    assert!(d(1.) > 0.05, "{}", d(1.));
    println!("diam {} {} {}", d(0.5), d(1.3), d(3.));
    assert!(d(0.5) == 0. && d(1.3) == 0. && d(3.) == 0.);
    let (p, id) = wrap(vec![solid(GREY, vec![fx("fx.twitch", &[("speed", n(4.)), ("chance", n(100.))])])]);
    let c = p.comp(id).unwrap();
    let k = ContentCache::default();
    let v = bm_render::twitches(&Renderer::new(&p, &NoMedia, &k).params(c, &c.layers[0], c.layers[0].effects().next().unwrap(), 0.), 2.);
    assert_eq!(v.len(), 8);
    assert!(v.iter().enumerate().all(|(i, x)| (x.0 - i as f64 * 0.25).abs() < 1e-9 && x.1 > 0. && x.1 <= 0.25));
}
fn cube(x: f64, y: f64, z: f64, size: [f64; 3]) -> Layer {
    let mut l = Layer::new("m", LayerKind::Mesh, 5., S);
    l.three_d = true;
    l.root.child_mut("mesh").unwrap().prop_mut("size").unwrap().value = Value::V3(size);
    l.tr_mut("anchor").value = Value::V3([size[0] / 2., size[1] / 2., 0.]);
    l.tr_mut("position").value = Value::V3([x, y, z]);
    l
}
#[test]
fn particles_leave_the_surface_of_a_model() {
    let mut m = cube(240., 90., 0., [60.; 3]);
    m.visible = false;
    let e = |set: &[(&str, Value)]| {
        let mut v = vec![("emitter", n(8.)), ("layer", n(m.id as f64)), ("rate", n(400.)), ("speed", n(0.)), ("gravity", n(0.)), ("turb", n(0.)), ("size", n(3.)), ("over", n(0.))];
        v.extend_from_slice(set);
        fx("fx.emitter", &v)
    };
    let b = see(vec![m.clone(), solid(GREY, vec![e(&[])])], 1.);
    let lit = |x0: usize, x1: usize| (0..180).flat_map(|y| (x0..x1).map(move |x| (x, y))).filter(|(x, y)| at(&b, *x, *y)[0] > 0.05).count();
    println!("dekat model {} jauh {}", lit(195, 285), lit(0, 180));
    assert!(lit(195, 285) > 300 && lit(0, 180) == 0);
    // Bayangan diri hanya menggelapkan.
    let sum = |b: &Buf| b.px.iter().map(|p| p[0] as f64).sum::<f64>();
    let s = |k: f64| sum(&see(vec![m.clone(), solid(GREY, vec![e(&[("shade", n(k)), ("size", n(12.)), ("blend", n(1.))])])], 1.));
    assert!(s(100.) < s(0.) * 0.97, "{} {}", s(100.), s(0.));
}
#[test]
fn swarm_is_the_same_whichever_way_you_scrub() {
    let (p, id) = wrap(vec![solid(GREY, vec![fx("fx.swarm", &[("count", n(200.))])])]);
    let one = |t: f64| Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, t, 1., true);
    let c = ContentCache::default();
    let r = Renderer::new(&p, &NoMedia, &c);
    let v: Vec<Buf> = [2., 0.4, 3., 1.2].iter().map(|t| r.frame(id, *t, 1., true)).collect();
    for (b, t) in v.iter().zip([2., 0.4, 3., 1.2]) { assert_eq!(b.px, one(t).px, "berbeda di {t}") }
    assert_ne!(v[0].px, v[1].px);
}
struct Names(Mutex<Vec<String>>);
impl Media for Names {
    fn frame(&self, _: &Footage, _: f64) -> Option<Arc<Buf>> { None }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
    fn model(&self, f: &Footage) -> Option<Arc<bm_render::mesh::Model>> { self.0.lock().unwrap().push(f.path.clone()); None }
}
#[test]
fn numbered_models_play_as_a_sequence() {
    let dir = std::env::temp_dir().join(format!("bm-urut-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = |i: u32| dir.join(format!("kain_{i:04}.obj"));
    for i in 1..=5 { std::fs::write(f(i), "v 0 0 0\n").unwrap() }
    let play = |t: f64, l: bool, on: bool| {
        let mut m = cube(160., 90., 0., [60.; 3]);
        m.root.child_mut("mesh").unwrap().items.push(Node::Group(fx("obj.model", &[("source", n(1.)), ("file", Value::Text(f(1).to_string_lossy().into())), ("seq", n(on as u8 as f64)), ("seq_fps", n(10.)), ("seq_loop", n(l as u8 as f64))])));
        let (p, id) = wrap(vec![m]);
        let k = Names(Mutex::new(vec![]));
        Renderer::new(&p, &k, &ContentCache::default()).frame(id, t, 1., true);
        let v = k.0.into_inner().unwrap();
        v.last().expect("model tidak diminta").clone()
    };
    let s = |i: u32| f(i).to_string_lossy().to_string();
    let got = [play(0., true, true), play(0.21, true, true), play(0.71, true, true), play(0.71, false, true), play(0.21, true, false)];
    std::fs::remove_dir_all(&dir).ok();
    assert_eq!(got, [s(1), s(3), s(3), s(5), s(1)]);
}
struct Jump;
fn jump(t: f64, x: f32, y: f32) -> [f32; 4] {
    let c = [30. + t as f32 * 25. * 110., 90.];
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
fn splines_and_vectors_lead_the_retimer() {
    let mk = |spline: bool, vectors: bool| {
        let mut p = Project::default();
        let f = p.add("v", ItemKind::Footage(Footage { path: "v".into(), kind: FootageKind::Video, w: 320, h: 180, fps: 25., dur: 5., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
        let mut l = Layer::new("L", LayerKind::Item(f), 5., S);
        l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
        let mut c = Comp::new(320, 180, 25., 5.);
        let mut g = fx("fx.retimer", &[("speed", n(50.)), ("splines", n(spline as u8 as f64)), ("reach", n(40.))]);
        if spline {
            let mut m = fx("mask", &[("mode", n(4.))]);
            for k in 0..6 { m.prop_mut("path").unwrap().set_key(k as f64 * 0.04, Value::Path(BPath::rect(16. + k as f64 * 110., 76., 28., 28.))); }
            l.root.child_mut("masks").unwrap().items.push(Node::Group(m));
        }
        if vectors {
            // Latar diam (abu-abu), benda bergerak 110 piksel ke kanan: merah 0,5 + 110 / (2 * 220).
            let mut bg = solid([0.5, 0.5, 0.5, 1.], vec![]);
            let mut v = solid([0.75, 0.5, 0.5, 1.], vec![]);
            v.root.child_mut("masks").unwrap().items.push(Node::Group({ let mut m = fx("mask", &[]); for k in 0..6 { m.prop_mut("path").unwrap().set_key(k as f64 * 0.04, Value::Path(BPath::rect(10. + k as f64 * 110., 70., 40., 40.))); } m }));
            for x in [&mut bg, &mut v] { x.visible = false }
            let mut inner = Comp::new(320, 180, 25., 5.);
            for x in [&mut bg, &mut v] { x.visible = true }
            inner.layers = vec![v, bg];
            let id = p.add("vektor", ItemKind::Comp(inner), None);
            let mut x = Layer::new("vektor", LayerKind::Item(id), 5., S);
            x.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
            x.visible = false;
            g.prop_mut("vectors").unwrap().value = n(x.id as f64);
            g.prop_mut("vec_scale").unwrap().value = n(220.);
            c.layers.push(x);
        }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        c.layers.push(l);
        let id = p.add("c", ItemKind::Comp(c), None);
        let b = Renderer::new(&p, &Jump, &ContentCache::default()).frame(id, 0.12, 1., true);
        assert!(b.px.iter().flatten().all(|v| v.is_finite()));
        let mut e = 0f64;
        for y in 60..120 { for x in 20..300 { let w = jump(0.06, x as f32, y as f32); for c in 0..3 { e += ((b.px[y * b.w + x][c] - w[c]) as f64).powi(2) } } }
        e / (60. * 280. * 3.)
    };
    let (free, sp, ve) = (mk(false, false), mk(true, false), mk(false, true));
    println!("bebas {free:.5}, garis {sp:.5}, vektor {ve:.5}");
    assert!(sp < free * 0.6 && ve < free * 0.6, "{free} {sp} {ve}");
}
#[test]
fn reflections_show_the_neighbour_in_the_mirror() {
    let mk = |on: bool| {
        let mut l = cube(160., 60., 0., [50.; 3]);
        let m = l.root.child_mut("mesh").unwrap();
        m.items.push(Node::Group(fx("obj.model", &[("size", Value::V3([50.; 3])), ("color", Value::Color([0.95, 0.1, 0.05, 1.]))])));
        m.items.push(Node::Group(fx("obj.model", &[("size", Value::V3([260., 6., 260.])), ("position", Value::V3([0., 45., 0.])), ("own", n(1.)), ("color", Value::Color([0.9, 0.9, 0.9, 1.])), ("metal", n(100.)), ("rough", n(2.))])));
        l.tr_mut("orientation").value = Value::V3([20., 0., 0.]);
        if on { l.root.child_mut("effects").unwrap().items.push(Node::Group(fx("fx.reflect3d", &[]))) }
        see(vec![l], 0.)
    };
    let (a, b) = (mk(false), mk(true));
    if std::env::var("GAMBAR").is_ok() { for (n, i) in [("a", &a), ("b", &b)] { let mut o = b"P6 320 180 255\n".to_vec(); for p in &i.px { for c in 0..3 { o.push((p[c].clamp(0., 1.) * 255.) as u8) } } std::fs::write(format!("/tmp/o/r_{n}.ppm"), o).unwrap() } }
    // Lantai cermin di bawah kubus menjadi lebih merah; bentuk (alfa) tidak berubah.
    let red = |b: &Buf| (90 * b.w..b.px.len()).map(|i| (b.px[i][0] - b.px[i][2]).max(0.) as f64).sum::<f64>();
    println!("merah di lantai {} -> {}", red(&a), red(&b));
    assert!(red(&b) > red(&a) + 50.);
    assert!(a.px.iter().zip(&b.px).all(|(a, b)| (a[3] - b[3]).abs() < 1e-4 && b.iter().all(|v| v.is_finite())));
}

#[test]
fn everyday_compositing_tools_do_their_job() {
    // Unmult: hitam menjadi tembus, hasil di atas hitam tetap sama.
    let b = see(vec![solid([0.5, 0.25, 0., 1.], vec![fx("fx.unmult", &[])]), solid([0., 0., 1., 1.], vec![])], 0.);
    let q = at(&b, 160, 90);
    assert!((q[0] - 0.5).abs() < 0.01 && (q[2] - 0.5).abs() < 0.01, "{q:?}");
    // Tambal klon: noda di tujuan tertutup isi dari asal.
    let spot = fx("fx.circle", &[("radius", n(12.)), ("center", Value::V2([220., 90.])), ("over", n(1.)), ("color", Value::Color([1., 0., 0., 1.]))]);
    let fix = fx("fx.clone", &[("from", Value::V2([100., 90.])), ("to", Value::V2([220., 90.])), ("size", n(40.)), ("feather", n(20.)), ("match", n(0.))]);
    let (a, b) = (see(vec![solid(GREY, vec![spot.clone()])], 0.), see(vec![solid(GREY, vec![spot, fix])], 0.));
    assert!(at(&a, 220, 90)[0] > 0.9 && (at(&b, 220, 90)[0] - 0.4).abs() < 0.02 && (at(&b, 20, 20)[0] - 0.4).abs() < 1e-3);
    // Light wrap: tepi objek menerima cahaya latar, tengahnya tidak.
    let back = solid([1.; 4], vec![]);
    let mk = |on: bool| {
        let mut l = solid([0.1, 0.1, 0.1, 1.], if on { vec![fx("fx.lightwrap", &[("back", n(back.id as f64)), ("width", n(5.))])] } else { vec![] });
        l.root.child_mut("masks").unwrap().items.push(Node::Group(fx("mask", &[("path", Value::Path(BPath::rect(80., 30., 160., 120.)))])));
        see(vec![l, back.clone()], 0.)
    };
    let (a, b) = (mk(false), mk(true));
    println!("tepi {} -> {}, tengah {} -> {}", at(&a, 82, 90)[0], at(&b, 82, 90)[0], at(&a, 160, 90)[0], at(&b, 160, 90)[0]);
    assert!(at(&b, 82, 90)[0] > at(&a, 82, 90)[0] + 0.15 && (at(&b, 160, 90)[0] - at(&a, 160, 90)[0]).abs() < 0.01);
}
#[test]
fn explode_emits_once_and_wire_is_hollow() {
    let e = |t: f64| { let b = see(vec![solid(GREY, vec![fx("fx.emitter", &[("behave", n(1.)), ("rate", n(300.)), ("dir", n(0.)), ("speed", n(60.)), ("gravity", n(0.)), ("turb", n(0.)), ("life", n(1.)), ("life_r", n(0.)), ("size", n(3.)), ("op_life", n(0.)), ("over", n(0.))])])], t); b.px.iter().filter(|q| q[0] > 0.05).count() };
    println!("ledakan {} {} {}", e(0.1), e(0.8), e(1.1));
    assert!(e(0.8) > 150 && e(1.1) == 0);
    let m = |set: &[(&str, Value)]| { let mut l = cube(160., 90., 0., [90.; 3]); let mut v = vec![("size", Value::V3([90.; 3])), ("shape", n(0.))]; v.extend_from_slice(set); l.root.child_mut("mesh").unwrap().items.push(Node::Group(fx("obj.model", &v))); see(vec![l], 0.) };
    let full = |b: &Buf| b.px.iter().map(|q| q[0].min(1.) as f64).sum::<f64>();
    let (a, w, s) = (m(&[]), m(&[("wire", n(1.)), ("detail", n(12.))]), m(&[("sss", n(200.))]));
    println!("penuh {} kawat {}", full(&a), full(&w));
    assert!(full(&w) < full(&a) * 0.7 && full(&w) > 10.);
    assert!(s.px.iter().flatten().all(|v| v.is_finite()));
}
