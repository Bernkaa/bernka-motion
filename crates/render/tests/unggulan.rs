//! Sifat terukur efek unggulan: retime, partikel 3D, flare, replikator, cahaya, kulit.
use bm_core::*;
use bm_render::{Audio, Buf, ContentCache, Media, Renderer};
use std::sync::Arc;

struct Clip(fn(f64, f32, f32) -> [f32; 4]);
impl Media for Clip {
    fn frame(&self, f: &Footage, t: f64) -> Option<Arc<Buf>> {
        let mut b = Buf::new(f.w as usize, f.h as usize, 1.);
        let t = (t * 25. + 1e-3).floor() / 25.;
        b.map(|x, y, _| (self.0)(t, x as f32, y as f32));
        Some(Arc::new(b))
    }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
}
const S: [f64; 2] = [320., 180.];
fn put(l: &mut Layer, kind: &str, set: &[(&str, Value)]) {
    let mut g = new_group(kind, S);
    for (k, v) in set { g.prop_mut(k).unwrap_or_else(|| panic!("{kind}.{k}")).value = v.clone() }
    l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
}
fn n(v: f64) -> Value { Value::Num(v) }
fn show(p: &Project, id: u64, m: &Clip, t: f64) -> Buf { Renderer::new(p, m, &ContentCache::default()).frame(id, t, 1., true) }
fn blank(_: f64, _: f32, _: f32) -> [f32; 4] { [0.; 4] }
fn solid(col: [f64; 4]) -> Layer {
    let mut l = Layer::new("s", LayerKind::Solid, 8., S);
    let g = l.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2(S);
    g.prop_mut("color").unwrap().value = Value::Color(col);
    l.tr_mut("anchor").value = Value::V3([S[0] / 2., S[1] / 2., 0.]);
    l
}
fn wrap(v: Vec<Layer>) -> (Project, u64) {
    let mut p = Project::default();
    let mut c = Comp::new(S[0] as u32, S[1] as u32, 25., 8.);
    c.layers = v;
    let id = p.add("c", ItemKind::Comp(c), None);
    (p, id)
}
fn video(set: &[(&str, Value)], m: &Clip, t: f64) -> Buf {
    let mut p = Project::default();
    let f = p.add("v", ItemKind::Footage(Footage { path: "v".into(), kind: FootageKind::Video, w: 320, h: 180, fps: 25., dur: 8., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
    let mut c = Comp::new(320, 180, 25., 8.);
    let mut l = Layer::new("L", LayerKind::Item(f), 8., S);
    l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
    if !set.is_empty() { put(&mut l, "fx.retimer", set) }
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    show(&p, id, m, t)
}
fn psnr(a: &Buf, b: &Buf) -> f64 {
    let (mut e, mut k) = (0f64, 0.);
    for y in 16..164 { for x in 40..280 { for c in 0..3 { let d = (a.px[y * a.w + x][c] - b.px[y * a.w + x][c]) as f64; e += d * d; k += 1. } } }
    -10. * (e / k).max(1e-12).log10()
}
/// Latar yang makin cepat ke bawah (paralaks) dan benda bundar yang bergerak berlawanan.
fn pan(t: f64, x: f32, y: f32) -> [f32; 4] {
    let t = t as f32;
    if (x - 230. + t * 90.).hypot(y - 80. - t * 30.) < 26. { let k = 0.5 + 0.4 * ((x + t * 90.) * 0.25).sin() * ((y - t * 30.) * 0.22).cos(); return [0.9 * k, 0.4, 0.2 + 0.3 * k, 1.] }
    let x = x - t * (40. + y * 0.45);
    let v = |s: u32| 0.5 + 0.9 * bm_core::noise::noise3(x * 0.07, y * 0.07, 0., s) * 0.5 + 0.2 * bm_core::noise::noise3(x * 0.21, y * 0.21, 0., s + 9);
    [v(1), v(2), v(3), 1.]
}
#[test]
fn retime_invents_true_in_between_frames() {
    let m = Clip(pan);
    // Setengah kecepatan pada 0,52 dtk = frame sumber 6,5: bandingkan dengan gambar yang sebenarnya.
    let mut want = Buf::new(320, 180, 1.);
    want.map(|x, y, _| pan(6.5 / 25., x as f32, y as f32));
    let get = |i: f64| video(&[("speed", n(50.)), ("interp", n(i))], &m, 0.52);
    let (near, mix, warp) = (psnr(&get(0.), &want), psnr(&get(1.), &want), psnr(&get(2.), &want));
    println!("PSNR terdekat {near:.1} campur {mix:.1} warp {warp:.1}");
    assert!(warp > mix + 6. && warp > 28., "{near} {mix} {warp}");
    // 100% tidak mengubah apa pun.
    assert!(psnr(&video(&[("speed", n(100.))], &m, 0.52), &video(&[], &m, 0.52)) > 90.);
}
#[test]
fn animated_speed_is_integrated() {
    let m = Clip(|t, _, _| { let v = (t / 8.) as f32; [v, v, v, 1.] });
    let mut p = Project::default();
    let f = p.add("v", ItemKind::Footage(Footage { path: "v".into(), kind: FootageKind::Video, w: 320, h: 180, fps: 25., dur: 8., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
    let mut c = Comp::new(320, 180, 25., 8.);
    let mut l = Layer::new("L", LayerKind::Item(f), 8., S);
    l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
    put(&mut l, "fx.retimer", &[("interp", n(0.))]);
    let q = l.root.child_mut("effects").unwrap().child_mut("fx.retimer").unwrap().prop_mut("speed").unwrap();
    q.set_key(0., n(0.));
    q.set_key(4., n(100.));
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    let r = |t: f64| show(&p, id, &m, t).px[0][0] as f64 * 8.;
    // Laju naik linear: jarak tempuh = t²/8, lalu berjalan normal.
    for (t, want) in [(2., 0.5), (4., 2.), (6., 4.)] { let g = r(t); assert!((g - want).abs() < 0.06, "{t}: {g} bukan {want}") }
}
fn centre(b: &Buf) -> ([f32; 2], f32) {
    let (mut c, mut w) = ([0f32; 2], 0.);
    for y in 0..b.h { for x in 0..b.w { let a = b.px[y * b.w + x][0]; c[0] += (x as f32 + 0.5) * a; c[1] += (y as f32 + 0.5) * a; w += a } }
    ([c[0] / w.max(1e-6), c[1] / w.max(1e-6)], w)
}
fn one(set: &[(&str, Value)]) -> Vec<(&'static str, Value)> {
    // Satu partikel per detik, tanpa keacakan.
    let mut v = vec![("rate", n(1.)), ("life", n(0.99)), ("life_r", n(0.)), ("speed_r", n(0.)), ("size_r", n(0.)), ("drag", n(0.)), ("turb", n(0.)), ("spread", n(0.)), ("shape", n(1.)), ("size", n(8.)), ("op_life", n(0.)), ("shutter", n(0.)), ("blend", n(1.)), ("speed", n(0.)), ("gravity", n(0.))];
    for (k, x) in set { let k = v.iter().position(|q| q.0 == *k).map(|i| v.remove(i).0).unwrap_or(Box::leak(k.to_string().into_boxed_str())); v.push((k, x.clone())) }
    v
}
#[test]
fn particles_obey_gravity_and_the_camera() {
    let m = Clip(blank);
    let at = |set: &[(&str, Value)], t: f64, cam: Option<Layer>| { let mut l = solid([0.; 4]); l.root.child_mut("source").unwrap().prop_mut("color").unwrap().value = Value::Color([0., 0., 0., 0.]); put(&mut l, "fx.emitter", &{ let mut v = one(set); v.push(("over", n(0.))); v }); let mut v = vec![l]; v.extend(cam); let (p, id) = wrap(v); centre(&show(&p, id, &m, t)) };
    // Jatuh bebas 0,6 dtk dengan percepatan 200: 36 piksel.
    let (c, w) = at(&[("gravity", n(200.))], 0.6, None);
    assert!(w > 20. && (c[0] - 160.).abs() < 0.5 && (c[1] - 126.).abs() < 1.5, "{c:?} {w}");
    // Lantai menahan partikel.
    let (c, _) = at(&[("gravity", n(2000.)), ("floor", n(1.)), ("floor_y", n(120.)), ("bounce", n(0.))], 0.9, None);
    assert!((c[1] - 120.).abs() < 1.5, "{c:?}");
    // Partikel yang lebih jauh tampak lebih kecil.
    let (_, near) = at(&[], 0.5, None);
    let (_, far) = at(&[("z", n(S[0] * 50. / 36.))], 0.5, None);
    assert!((near / far - 4.).abs() < 0.7, "{near} {far}");
}
#[test]
fn flare_sits_on_the_light_and_hides_behind_things() {
    let m = Clip(blank);
    let mk = |mask: bool| {
        let mut l = solid([0., 0., 0., 1.]);
        let mut wall = solid([1.; 4]);
        wall.visible = false;
        put(&mut l, "fx.flares", &[("center", Value::V2([230., 60.])), ("ghosts", n(0.)), ("mask", n(if mask { wall.id as f64 } else { 0. }))]);
        let (p, id) = wrap(vec![l, wall]);
        show(&p, id, &m, 0.)
    };
    let a = mk(false);
    let i = a.px.iter().enumerate().max_by(|a, b| (a.1[0] + a.1[1] + a.1[2]).total_cmp(&(b.1[0] + b.1[1] + b.1[2]))).unwrap().0;
    let (x, y) = (i % 320, i / 320);
    assert!(x.abs_diff(230) <= 3 && y.abs_diff(60) <= 3, "{x},{y}");
    assert!(mk(true).px.iter().all(|q| q[0] + q[1] + q[2] < 0.02));
}
#[test]
fn replicator_multiplies_and_reveals_copies() {
    let m = Clip(blank);
    let mk = |set: &[(&str, Value)]| {
        let mut l = Layer::new("m", LayerKind::Mesh, 8., S);
        l.three_d = true;
        let g = l.root.child_mut("mesh").unwrap();
        g.prop_mut("size").unwrap().value = Value::V3([24.; 3]);
        g.prop_mut("shape").unwrap().value = n(0.);
        l.tr_mut("anchor").value = Value::V3([12., 12., 0.]);
        l.tr_mut("position").value = Value::V3([160., 90., 0.]);
        if !set.is_empty() { put(&mut l, "fx.replicate", set) }
        let (p, id) = wrap(vec![l]);
        centre(&show(&p, id, &m, 0.))
    };
    let (c, one) = mk(&[]);
    let v = |x: f64| Value::V3([x; 3]);
    let (c9, nine) = mk(&[("nx", n(3.)), ("ny", n(3.)), ("spacing", v(40.))]);
    assert!((nine / one - 9.).abs() < 0.25, "{one} {nine}");
    assert!((c[0] - c9[0]).abs() < 1. && (c[1] - c9[1]).abs() < 1.);
    let (_, none) = mk(&[("nx", n(3.)), ("ny", n(3.)), ("spacing", v(40.)), ("done", n(0.))]);
    assert_eq!(none, 0.);
}
#[test]
fn environment_colors_the_metal() {
    let m = Clip(blank);
    let mk = |on: bool| {
        let mut l = Layer::new("m", LayerKind::Mesh, 8., S);
        l.three_d = true;
        let g = l.root.child_mut("mesh").unwrap();
        for (k, v) in [("size", Value::V3([120.; 3])), ("shape", n(0.)), ("color", Value::Color([1.; 4])), ("metal", n(100.)), ("rough", n(5.))] { g.prop_mut(k).unwrap().value = v }
        l.tr_mut("anchor").value = Value::V3([60., 60., 0.]);
        l.tr_mut("position").value = Value::V3([160., 90., 0.]);
        let mut e = solid([1., 0., 0., 1.]);
        e.visible = false;
        if on { put(&mut l, "fx.environ", &[("layer", n(e.id as f64))]) }
        let (p, id) = wrap(vec![l, e]);
        show(&p, id, &m, 0.).px[90 * 320 + 160]
    };
    let (a, b) = (mk(false), mk(true));
    assert!((a[0] - a[2]).abs() < 0.05, "{a:?}");
    assert!(b[0] > 0.8 && b[2] < 0.1, "{b:?}");
}
#[test]
fn skin_smoothing_leaves_other_colors_alone() {
    // Kiri kulit, kanan biru; keduanya berbintik sama.
    let m = Clip(|_, x, y| { let k = 1. + 0.12 * (x * 1.9).sin() * (y * 1.7).sin(); let c = if x < 160. { [0.85, 0.62, 0.5] } else { [0.3, 0.4, 0.8] }; [c[0] * k, c[1] * k, c[2] * k, 1.] });
    let mk = |on: bool| {
        let mut p = Project::default();
        let f = p.add("v", ItemKind::Footage(Footage { path: "v".into(), kind: FootageKind::Video, w: 320, h: 180, fps: 25., dur: 8., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
        let mut c = Comp::new(320, 180, 25., 8.);
        let mut l = Layer::new("L", LayerKind::Item(f), 8., S);
        l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
        if on { put(&mut l, "fx.skin", &[("amount", n(100.)), ("texture", n(0.))]) }
        c.layers.push(l);
        let id = p.add("c", ItemKind::Comp(c), None);
        show(&p, id, &m, 0.)
    };
    let dev = |b: &Buf, x0: usize| { let v: Vec<f32> = (40..140).flat_map(|y| (x0..x0 + 100).map(move |x| (x, y))).map(|(x, y)| b.px[y * 320 + x][1]).collect(); let m = v.iter().sum::<f32>() / v.len() as f32; (v.iter().map(|a| (a - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt() };
    let (a, b) = (mk(false), mk(true));
    println!("kulit {} -> {}", dev(&a, 20), dev(&b, 20));
    assert!(dev(&b, 20) < dev(&a, 20) * 0.45);
    assert!((dev(&b, 200) - dev(&a, 200)).abs() < 1e-3);
}
#[test]
fn twitch_can_follow_the_beat() {
    let m = Clip(pan);
    let mk = |t: f64, on: bool| {
        let mut p = Project::default();
        let f = p.add("v", ItemKind::Footage(Footage { path: "v".into(), kind: FootageKind::Video, w: 320, h: 180, fps: 25., dur: 8., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
        let mut c = Comp::new(320, 180, 25., 8.);
        c.markers = vec![Marker::at(1., ""), Marker::at(3., "")];
        let mut l = Layer::new("L", LayerKind::Item(f), 8., S);
        l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
        if on { put(&mut l, "fx.twitch", &[("trigger", n(1.)), ("chance", n(100.)), ("speed", n(4.))]) }
        c.layers.push(l);
        let id = p.add("c", ItemKind::Comp(c), None);
        show(&p, id, &m, t)
    };
    let d = |t: f64| { let (a, b) = (mk(t, false), mk(t, true)); a.px.iter().zip(&b.px).map(|(a, b)| (a[0] - b[0]).abs()).sum::<f32>() / a.px.len() as f32 };
    assert!(d(1.0) > 0.01 && d(3.0) > 0.01);
    assert!(d(0.5) == 0. && d(2.) == 0. && d(5.) == 0.);
}
#[test]
fn matte_guides_the_motion_of_front_and_back() {
    // Benda bergaris melaju cepat ke kiri di depan latar bertekstur yang bergerak ke kanan.
    fn ball(t: f64, x: f32, y: f32) -> bool { (x - 250. + t as f32 * 300.).hypot(y - 90.) < 40. }
    fn scene(t: f64, x: f32, y: f32) -> [f32; 4] {
        if ball(t, x, y) { let u = x - 250. + t as f32 * 300.; let k = 0.5 + 0.4 * (u * 0.3).sin() * (y * 0.25).cos(); return [0.95 * k, 0.35, 0.1 + 0.3 * k, 1.] }
        let u = x - t as f32 * 60.;
        let v = |s: u32| 0.5 + 0.45 * bm_core::noise::noise3(u * 0.08, y * 0.08, 0., s) + 0.2 * bm_core::noise::noise3(u * 0.25, y * 0.25, 0., s + 9);
        [v(1), v(2), v(3), 1.]
    }
    struct Two;
    impl Media for Two {
        fn frame(&self, f: &Footage, t: f64) -> Option<Arc<Buf>> {
            let mut b = Buf::new(320, 180, 1.);
            let t = (t * 25. + 1e-3).floor() / 25.;
            let m = f.path == "m";
            b.map(|x, y, _| if m { if ball(t, x as f32, y as f32) { [1.; 4] } else { [0.; 4] } } else { scene(t, x as f32, y as f32) });
            Some(Arc::new(b))
        }
        fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
    }
    let mk = |guide: bool| {
        let mut p = Project::default();
        let mut add = |n: &str| p.add(n, ItemKind::Footage(Footage { path: n.into(), kind: FootageKind::Video, w: 320, h: 180, fps: 25., dur: 8., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
        let (v, m) = (add("v"), add("m"));
        let mut c = Comp::new(320, 180, 25., 8.);
        let lay = |i: u64| { let mut l = Layer::new("L", LayerKind::Item(i), 8., S); l.tr_mut("anchor").value = Value::V3([160., 90., 0.]); l };
        let (mut l, mut k) = (lay(v), lay(m));
        k.visible = false;
        put(&mut l, "fx.retimer", &[("speed", n(50.)), ("matte", n(if guide { k.id as f64 } else { 0. }))]);
        c.layers = vec![l, k];
        let id = p.add("c", ItemKind::Comp(c), None);
        Renderer::new(&p, &Two, &ContentCache::default()).frame(id, 0.36, 1., true)
    };
    let mut want = Buf::new(320, 180, 1.);
    want.map(|x, y, _| scene(4.5 / 25., x as f32, y as f32));
    let (free, led) = (psnr(&mk(false), &want), psnr(&mk(true), &want));
    println!("PSNR tanpa matte {free:.1} dengan matte {led:.1}");
    assert!(led > free + 2. && led > 26., "{free} {led}");
}
#[test]
fn parts_move_alone_and_corners_get_darker() {
    let m = Clip(blank);
    let mk = |set: &dyn Fn(&mut Layer)| {
        let mut l = Layer::new("m", LayerKind::Mesh, 8., S);
        l.three_d = true;
        let g = l.root.child_mut("mesh").unwrap();
        for (k, v) in [("size", Value::V3([40.; 3])), ("shape", n(1.)), ("color", Value::Color([1.; 4]))] { g.prop_mut(k).unwrap().value = v }
        l.tr_mut("anchor").value = Value::V3([20., 20., 0.]);
        l.tr_mut("position").value = Value::V3([160., 90., 0.]);
        l.tr_mut("orientation").value = Value::V3([-30., 40., 0.]);
        set(&mut l);
        let (p, id) = wrap(vec![l]);
        show(&p, id, &m, 0.)
    };
    let a = centre(&mk(&|_| ())).0;
    let b = centre(&mk(&|l| put(l, "fx.part", &[("position", Value::V3([30., 0., 0.]))]))).0;
    assert!(b[0] > a[0] + 15., "{a:?} {b:?}");
    assert_eq!(centre(&mk(&|l| put(l, "fx.part", &[("hide", n(1.))]))).1, 0.);
    // Kubus yang berdempetan saling menutupi cahaya sekeliling; yang sendirian tidak berubah.
    let grid = |l: &mut Layer| put(l, "fx.replicate", &[("nx", n(3.)), ("ny", n(3.)), ("nz", n(2.)), ("spacing", Value::V3([44.; 3]))]);
    let ao = |l: &mut Layer| put(l, "fx.ao", &[("radius", n(40.))]);
    let one = centre(&mk(&|l| ao(l))).1 / centre(&mk(&|_| ())).1;
    let many = centre(&mk(&|l| { grid(l); ao(l) })).1 / centre(&mk(&|l| grid(l))).1;
    println!("AO sendiri {one:.3} berdempetan {many:.3}");
    assert!(one > 0.985 && many < 0.97, "{one} {many}");
}
#[test]
fn flare_elements_replace_the_preset_and_stack_equals_chain() {
    let m = Clip(blank);
    let mk = |f: &dyn Fn(&mut Layer)| { let mut l = solid([0.1, 0.12, 0.2, 1.]); f(&mut l); let (p, id) = wrap(vec![l]); show(&p, id, &m, 0.4) };
    // Gaya bawaan yang diuraikan harus tampak sama persis.
    for style in 0..10 {
        let a = mk(&|l| put(l, "fx.flares", &[("style", n(style as f64))]));
        let b = mk(&|l| { put(l, "fx.flares", &[("style", n(0.))]); l.root.child_mut("effects").unwrap().child_mut("fx.flares").unwrap().items.extend(bm_core::studio::flare(style)) });
        assert_eq!(a.px, b.px, "gaya {style}");
    }
    let chain = |l: &mut Layer| { for g in bm_core::studio::recipe(1, S) { l.root.child_mut("effects").unwrap().items.push(g) } };
    let stack = |mix: f64| move |l: &mut Layer| { put(l, "fx.stack", &[("mix", n(mix))]); l.root.child_mut("effects").unwrap().child_mut("fx.stack").unwrap().items.extend(bm_core::studio::recipe(1, S)) };
    assert_eq!(mk(&chain).px, mk(&stack(100.)).px);
    assert_eq!(mk(&|_| ()).px, mk(&stack(0.)).px);
}
