//! Uji menyeluruh: adegan dirender mesin sendiri, dilacak, lalu dibandingkan dengan jawaban yang diketahui.
use bm_core::data::Data;
use bm_core::*;
use bm_render::vfx::*;
use bm_render::{Buf, ContentCache, NoMedia, Renderer};
use bm_vision::planar::Motion;
use glam::{DVec2, DVec3};

const W: u32 = 480;
const H: u32 = 270;
fn size() -> [f64; 2] {
    [W as f64, H as f64]
}
fn noise(name: &str, w: f64, h: f64, seed: f64, scale: f64, tint: [f64; 3]) -> Layer {
    let mut l = Layer::new(name, LayerKind::Solid, 9., size());
    l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2([w, h]);
    l.tr_mut("anchor").value = Value::V3([w / 2., h / 2., 0.]);
    let f = new_group("fx.fractal", [w, h]).with("size", Value::Num(scale)).with("seed", Value::Num(seed)).with("contrast", Value::Num(170.));
    let t = new_group("fx.tint", [w, h]).with("white", Value::Color([tint[0], tint[1], tint[2], 1.])).with("black", Value::Color([tint[2] * 0.2, tint[0] * 0.15, tint[1] * 0.2, 1.]));
    let e = l.root.child_mut("effects").unwrap();
    e.items.extend([Node::Group(f), Node::Group(t)]);
    l
}
fn nest(p: &mut Project, inner: Comp) -> (u64, u64) {
    let (fps, dur) = (inner.fps, inner.dur);
    let i = p.add("isi", ItemKind::Comp(inner), None);
    let mut c = Comp::new(W, H, fps, dur);
    let mut l = Layer::new("klip", LayerKind::Item(i), dur, size());
    l.tr_mut("anchor").value = Value::V3([W as f64 / 2., H as f64 / 2., 0.]);
    let id = l.id;
    c.layers.push(l);
    (p.add("utama", ItemKind::Comp(c), None), id)
}
fn add_fx(p: &mut Project, cid: u64, lid: u64, g: Group) -> u64 {
    let u = g.uid;
    p.comp_mut(cid).unwrap().layer_mut(lid).unwrap().root.child_mut("effects").unwrap().items.push(Node::Group(g));
    u
}
fn set(p: &mut Project, cid: u64, lid: u64, fx: u64, k: &str, v: Value) {
    p.comp_mut(cid).unwrap().layer_mut(lid).unwrap().root.find_group_mut(fx).unwrap().prop_mut(k).unwrap().value = v;
}
fn frame(p: &Project, c: u64, t: f64) -> Buf {
    Renderer::new(p, &NoMedia, &ContentCache::default()).frame(c, t, 1., false)
}

#[test]
fn selection_brush_cuts_out_a_moving_object() {
    let mut p = Project::default();
    let mut c = Comp::new(W, H, 15., 2.);
    let mut ball = noise("bola", 130., 130., 3., 14., [1., 0.55, 0.3]);
    ball.root.child_mut("masks").unwrap().items.push(Node::Group(new_group("mask", [1.; 2]).with("path", Value::Path(BPath::ellipse(65., 65., 60., 62.)))));
    let q = ball.tr_mut("position");
    q.set_key(0., Value::V3([120., 130., 0.]));
    q.set_key(2., Value::V3([340., 150., 0.]));
    ball.tr_mut("scale").set_key(0., Value::V3([100.; 3]));
    ball.tr_mut("scale").set_key(2., Value::V3([135.; 3]));
    let only = ball.clone();
    let mut bg = noise("latar", W as f64, H as f64, 8., 30., [0.4, 0.8, 1.]);
    bg.tr_mut("position").value = Value::V3([W as f64 / 2., H as f64 / 2., 0.]);
    c.layers = vec![ball, bg];
    let (cid, lid) = nest(&mut p, c);
    let mut tc = Comp::new(W, H, 15., 2.);
    tc.layers.push(only);
    let truth = p.add("kunci", ItemKind::Comp(tc), None);
    let fx = add_fx(&mut p, cid, lid, new_group("fx.roto", size()));
    let (m, cache) = (NoMedia, ContentCache::default());
    let src = Source::new(&p, cid, lid, fx).unwrap();
    // Coretan dimulai di tengah klip supaya kedua arah teruji.
    let k = 14;
    let x = 120. + 220. * (k as f32 / 15.) / 2.;
    let r = roto_stroke(&src, &m, &cache, None, k, true, &[[x - 30., 135., 8.], [x + 30., 145., 8.]]).unwrap();
    let span = { let c = p.comp(cid).unwrap(); Renderer::new(&p, &m, &cache).source_span(c, c.layer(lid).unwrap()) };
    assert_eq!(span, (0, 29));
    let r = roto_spread(&src, &m, &cache, &r, span, &|_, _| true).unwrap();
    assert_eq!(roto_missing(&r, span), 0);
    set(&mut p, cid, lid, fx, "data", blob(Data::Roto(r)));
    // Lewat berkas proyek dan kembali: hasilnya harus sama.
    let p = Project::from_json(&p.to_json()).unwrap();
    for f in [0, 7, 14, 22, 29] {
        let t = f as f64 / 15. + 0.001;
        let (a, b) = (frame(&p, cid, t), frame(&p, truth, t));
        let e: f32 = a.px.iter().zip(&b.px).map(|(a, b)| (a[3] - b[3]).abs()).sum::<f32>() / b.px.iter().map(|b| b[3]).sum::<f32>();
        assert!(e < 0.05, "frame {f}: alpha meleset {:.1}%", e * 100.);
    }
}

#[test]
fn planar_track_pins_a_layer_to_a_tilting_surface() {
    let mut p = Project::default();
    let mut c = Comp::new(W, H, 15., 2.);
    let mut card = noise("papan", 220., 150., 3., 16., [1., 0.9, 0.7]);
    card.three_d = true;
    for (k, a, b) in [("rotation_y", -20., 32.), ("rotation", 0., 14.)] { let q = card.tr_mut(k); q.set_key(0., Value::Num(a)); q.set_key(2., Value::Num(b)); }
    let q = card.tr_mut("position");
    q.set_key(0., Value::V3([190., 130., 0.]));
    q.set_key(2., Value::V3([280., 150., -90.]));
    let mut bg = noise("latar", 700., 500., 8., 30., [0.4, 0.8, 1.]);
    bg.tr_mut("position").value = Value::V3([240., 135., 0.]);
    bg.tr_mut("position").set_key(0., Value::V3([240., 135., 0.]));
    bg.tr_mut("position").set_key(2., Value::V3([200., 135., 0.]));
    c.layers = vec![card.clone(), bg];
    let ic = c.clone();
    let (cid, lid) = nest(&mut p, c);
    let corner = |t: f64| [[0., 0.], [220., 0.], [220., 150.], [0., 150.]].map(|q| bm_core::eval::layer_to_comp(&p, &ic, &card, t, [q[0], q[1], 0.]).unwrap());
    let t0 = 10. / 15.;
    let q0 = corner(t0);
    let want: Vec<_> = (0..30).map(|f| corner(f as f64 / 15.)).collect();
    let fx = add_fx(&mut p, cid, lid, new_group("fx.planar", size()));
    let (m, cache) = (NoMedia, ContentCache::default());
    let src = Source::new(&p, cid, lid, fx).unwrap();
    let ctr = [(q0[0][0] + q0[2][0]) / 2., (q0[0][1] + q0[2][1]) / 2.];
    let poly = q0.map(|q| [ctr[0] + (q[0] - ctr[0]) * 0.93, ctr[1] + (q[1] - ctr[1]) * 0.93]);
    let (d, lost) = track_plane(&src, &m, &cache, &poly, 10, (0, 29), Motion::Perspective, &|_, _| true).unwrap();
    assert_eq!((lost, d.h.len()), (None, 30));
    let mut worst = 0f64;
    for (f, w) in want.iter().enumerate() {
        let h = mat(&d.at(f as i64).unwrap());
        for (q, w) in q0.iter().zip(w) { worst = worst.max((bm_vision::planar::ap(&h, DVec2::from_array(*q)) - DVec2::from_array(*w)).length()) }
    }
    assert!(worst < 1.2, "sudut meleset {worst:.2} piksel");
    // Tempelkan solid merah dan periksa bahwa ia benar-benar menutupi papan.
    let mut red = Layer::new("merah", LayerKind::Solid, 2., size());
    red.root.child_mut("source").unwrap().prop_mut("color").unwrap().value = Value::Color([1., 0., 0., 1.]);
    red.visible = false;
    let rid = red.id;
    p.comp_mut(cid).unwrap().layers.push(red);
    for (k, q) in ["tl", "tr", "br", "bl"].iter().zip(q0) { set(&mut p, cid, lid, fx, k, Value::V2(q)) }
    set(&mut p, cid, lid, fx, "data", blob(Data::Plane(d)));
    set(&mut p, cid, lid, fx, "mode", Value::Num(1.));
    set(&mut p, cid, lid, fx, "layer", Value::Num(rid as f64));
    for f in [0usize, 29] {
        let b = frame(&p, cid, f as f64 / 15. + 0.001);
        let w = want[f];
        let c = [w.iter().map(|q| q[0]).sum::<f64>() / 4., w.iter().map(|q| q[1]).sum::<f64>() / 4.];
        for q in w.iter().filter(|q| q[0] > 8. && q[1] > 8. && q[0] < 472. && q[1] < 262.) {
            let at = |k: f64| b.get((c[0] + (q[0] - c[0]) * k) as i32, (c[1] + (q[1] - c[1]) * k) as i32);
            assert!(at(0.95)[0] > 0.98 && at(0.95)[1] < 0.02, "dalam {:?}", at(0.95));
            assert!(at(1.06)[1] > 0.02 || at(1.06)[0] < 0.9, "luar {:?}", at(1.06));
        }
    }
}

#[test]
fn camera_track_places_layers_in_the_scene() {
    let mut p = Project::default();
    let mut c = Comp::new(W, H, 15., 3.);
    for i in 0..9 {
        let z = [0., 260., 520.][i % 3] - 120.;
        let mut l = noise("kartu", 150., 120., i as f64 + 1., 13., [0.5 + 0.06 * i as f64, 0.9, 1. - 0.08 * i as f64]);
        l.three_d = true;
        l.tr_mut("position").value = Value::V3([60. + 190. * (i / 3) as f64 + 30. * (i % 3) as f64, 60. + 70. * (i % 3) as f64, z]);
        l.tr_mut("rotation_y").value = Value::Num([25., -30., 10.][i / 3]);
        c.layers.push(l);
    }
    let zoom = 520.;
    let mut cam = Layer::new("kamera", LayerKind::Camera, 3., size());
    for (k, v) in [("two_node", 0.), ("zoom", zoom)] { cam.root.child_mut("camera").unwrap().prop_mut(k).unwrap().value = Value::Num(v) }
    let q = cam.tr_mut("position");
    q.set_key(0., Value::V3([150., 135., -560.]));
    q.set_key(1.5, Value::V3([260., 100., -480.]));
    q.set_key(3., Value::V3([370., 150., -430.]));
    let q = cam.tr_mut("orientation");
    q.set_key(0., Value::V3([0., 8., 0.]));
    q.set_key(3., Value::V3([3., -10., 4.]));
    c.layers.push(cam);
    let ic = c.clone();
    let (cid, lid) = nest(&mut p, c);
    let (m, cache) = (NoMedia, ContentCache::default());
    let (d, l) = track_camera(&p, &m, &cache, cid, lid, None, &|_, _| true).unwrap();
    assert!(!d.tripod && d.points.len() > 60, "{} titik", d.points.len());
    let z = l.root.child("camera").unwrap().prop("zoom").unwrap().value.num();
    assert!((z / zoom - 1.).abs() < 0.12, "zoom {z}");
    p.comp_mut(cid).unwrap().layers.insert(0, l);
    // Tiap titik harus menempel pada permukaan yang sama sepanjang klip.
    let oc = p.comp(cid).unwrap().clone();
    let (mut worst, mut n) = (vec![], 0);
    for q in d.points.iter().step_by(4) {
        let x = DVec3::from_array(q.x);
        let t0 = (q.a + q.b) as f64 / 2. / 15.;
        let Some(s) = camera_view(&p, &oc, t0).project(x) else { continue };
        // Cari permukaan sebenarnya di bawah titik ini.
        let v = camera_view(&p, &ic, t0);
        let ray = |pt: [f64; 2]| { let i = v.view.inverse(); (i.transform_point3(DVec3::ZERO), i.transform_vector3(DVec3::new(pt[0] - v.center[0], pt[1] - v.center[1], v.zoom)).normalize()) };
        let (o, r) = ray(s);
        let hit = ic.layers.iter().filter(|l| l.three_d).filter_map(|l| {
            let mt = layer_matrix(&p, &ic, l, t0);
            let (nn, pp) = (mt.transform_vector3(DVec3::Z), mt.transform_point3(DVec3::ZERO));
            let k = (pp - o).dot(nn) / r.dot(nn);
            let h = o + r * k;
            let q = mt.inverse().transform_point3(h);
            (k > 0. && q.x > 6. && q.y > 6. && q.x < 144. && q.y < 114.).then_some((k, h))
        }).min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, h)) = hit else { continue };
        for f in [q.a, q.b] {
            let t = f as f64 / 15.;
            if let (Some(a), Some(b)) = (camera_view(&p, &oc, t).project(x), camera_view(&p, &ic, t).project(h)) { worst.push((a[0] - b[0]).hypot(a[1] - b[1])); n += 1 }
        }
    }
    let md = bm_vision::la::median(&mut worst);
    let bad = worst.iter().filter(|e| **e > 3.).count();
    assert!(n > 40 && md < 0.8 && bad * 6 < n, "median {md:.2} piksel, {bad} dari {n} meleset jauh");
}

#[test]
fn puppet_pins_move_the_drawing() {
    let mut p = Project::default();
    let mut c = Comp::new(W, H, 15., 2.);
    let mut l = Layer::new("lengan", LayerKind::Shape, 2., size());
    l.root.child_mut("contents").unwrap().items.push(Node::Group(new_group("shape.group", [1.; 2]).push(new_group("shape.rect", [1.; 2]).with("size", Value::V2([240., 30.]))).push(new_group("shape.fill", [1.; 2])).push(new_group("shape.transform", [1.; 2]))));
    l.tr_mut("position").value = Value::V3([240., 135., 0.]);
    let mut g = new_group("fx.puppet", size());
    for (r, q) in [([-110., 0.], [-110., 0.]), ([0., 0.], [0., 0.]), ([110., 0.], [60., -90.])] {
        let mut n = new_group("pin", [1.; 2]).with("rest", Value::V2(r)).with("position", Value::V2(r));
        n.prop_mut("position").unwrap().set_key(0., Value::V2(r));
        n.prop_mut("position").unwrap().set_key(1., Value::V2(q));
        g.items.push(Node::Group(n));
    }
    l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
    c.layers.push(l);
    let id = p.add("a", ItemKind::Comp(c), None);
    let (a, b) = (frame(&p, id, 0.), frame(&p, id, 1.));
    assert!(a.get(350, 135)[3] > 0.9 && a.get(300, 45)[3] < 0.1);
    assert!(b.get(300, 45)[3] > 0.9 && b.get(350, 135)[3] < 0.1 && b.get(130, 135)[3] > 0.9);
}

#[test]
fn refine_edge_recovers_thin_hair() {
    let mut p = Project::default();
    let mut c = Comp::new(W, H, 15., 1.);
    // Kepala bundar dengan helai tipis di sekelilingnya, bergeser 40 piksel selama klip.
    let mut head = Layer::new("rambut", LayerKind::Shape, 1., size());
    let star = new_group("shape.star", [1.; 2]).with("points", Value::Num(90.)).with("outer", Value::Num(95.)).with("inner", Value::Num(62.));
    head.root.child_mut("contents").unwrap().items.push(Node::Group(new_group("shape.group", [1.; 2]).push(star).push(new_group("shape.fill", [1.; 2]).with("color", Value::Color([0.25, 0.14, 0.08, 1.]))).push(new_group("shape.transform", [1.; 2]))));
    head.tr_mut("position").set_key(0., Value::V3([200., 135., 0.]));
    head.tr_mut("position").set_key(1., Value::V3([240., 135., 0.]));
    let only = head.clone();
    let mut bg = noise("latar", W as f64, H as f64, 8., 90., [0.5, 0.85, 1.]);
    bg.tr_mut("position").value = Value::V3([W as f64 / 2., H as f64 / 2., 0.]);
    for g in &mut bg.root.child_mut("effects").unwrap().items { if let Node::Group(g) = g { if g.kind == "fx.tint" { g.prop_mut("black").unwrap().value = Value::Color([0.35, 0.6, 0.7, 1.]) } } }
    c.layers = vec![head, bg];
    let (cid, lid) = nest(&mut p, c);
    let mut tc = Comp::new(W, H, 15., 1.);
    tc.layers.push(only);
    let truth = p.add("kunci", ItemKind::Comp(tc), None);
    let fx = add_fx(&mut p, cid, lid, new_group("fx.roto", size()));
    // Seleksi kasar: lingkaran di tengah helai.
    let disc = |x0: f32| { let mut m = bm_vision::roto::Mask { w: W as usize, h: H as usize, d: vec![false; (W * H) as usize] }; for (i, v) in m.d.iter_mut().enumerate() { let (x, y) = ((i as u32 % W) as f32, (i as u32 / W) as f32); *v = (x - x0).hypot(y - 135.) < 74. } m.encode() };
    let mut r = bm_core::data::Roto { w: W as usize, h: H as usize, fps: 15., ..Default::default() };
    r.keys.push(0);
    r.frames.insert(0, disc(200.));
    r.frames.insert(14, disc(200. + 40. * 14. / 15.));
    let err = |p: &Project, t: f64| { let (a, b) = (frame(p, cid, t), frame(p, truth, t)); a.px.iter().zip(&b.px).map(|(a, b)| (a[3] - b[3]).abs()).sum::<f32>() };
    set(&mut p, cid, lid, fx, "data", blob(Data::Roto(r.clone())));
    let before = [err(&p, 0.001), err(&p, 14. / 15. + 0.001)];
    // Satu sapuan keliling di frame pertama; frame lain mengikutinya.
    r.refine.insert(0, vec![(true, (0..=40).map(|i| { let a = i as f32 / 40. * std::f32::consts::TAU; [200. + 78. * a.cos(), 135. + 78. * a.sin(), 22.] }).collect())]);
    set(&mut p, cid, lid, fx, "data", blob(Data::Roto(r)));
    let p = Project::from_json(&p.to_json()).unwrap();
    let after = [err(&p, 0.001), err(&p, 14. / 15. + 0.001)];
    for i in 0..2 { assert!(after[i] < before[i] * 0.3, "{before:?} {after:?}") }
}
