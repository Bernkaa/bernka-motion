//! Ruang 3D: model, perpotongan, dan bayangan.
use bm_core::*;
use bm_media::MediaStore;
use bm_render::{Buf, ContentCache, Renderer};

const Z: [f64; 2] = [400., 300.];
fn card(c: [f64; 4], size: f64, pos: [f64; 3], ry: f64) -> Layer {
    let mut l = Layer::new("Kartu", LayerKind::Solid, 5., Z);
    let s = l.root.child_mut("source").unwrap();
    s.prop_mut("size").unwrap().value = Value::V2([size; 2]);
    s.prop_mut("color").unwrap().value = Value::Color(c);
    l.three_d = true;
    l.tr_mut("anchor").value = Value::V3([size / 2., size / 2., 0.]);
    l.tr_mut("position").value = Value::V3(pos);
    l.tr_mut("rotation_y").value = Value::Num(ry);
    l
}
fn mat(l: &mut Layer, k: &str, v: f64) {
    l.root.child_mut("material").unwrap().prop_mut(k).unwrap().value = Value::Num(v);
}
fn lamp(pos: [f64; 3], shadows: f64, diffusion: f64) -> Layer {
    let mut l = Layer::new("Lampu", LayerKind::Light, 5., Z);
    l.tr_mut("position").value = Value::V3(pos);
    let g = l.root.child_mut("light").unwrap();
    for (k, v) in [("type", 1.), ("shadows", shadows), ("diffusion", diffusion)] {
        g.prop_mut(k).unwrap().value = Value::Num(v);
    }
    l
}
fn cube(p: &mut Project, size: f64, pos: [f64; 3]) -> Layer {
    let f = bm_media::probe(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/kubus.gltf")).unwrap();
    assert_eq!((f.w, f.h), (600, 600));
    let id = p.add("kubus", ItemKind::Footage(f), None);
    let mut l = Layer::new("Kubus", LayerKind::Item(id), 5., Z);
    l.three_d = true;
    l.tr_mut("anchor").value = Value::V3([300., 300., 0.]);
    l.tr_mut("position").value = Value::V3(pos);
    l.tr_mut("scale").value = Value::V3([size / 6.; 3]);
    l
}
fn draw(p: &mut Project, layers: Vec<Layer>) -> Buf {
    let mut c = Comp::new(400, 300, 25., 5.);
    c.layers = layers;
    let id = p.add("c", ItemKind::Comp(c), None);
    let (m, k) = (MediaStore::default(), ContentCache::default());
    let b = Renderer::new(p, &m, &k).frame(id, 0., 1., false);
    assert!(m.errors.lock().unwrap().is_empty());
    b
}
fn at(b: &Buf, x: usize, y: usize) -> [f32; 4] {
    b.px[y * b.w + x]
}
const R: [f64; 4] = [1., 0., 0., 1.];
const B: [f64; 4] = [0., 0., 1., 1.];
const W: [f64; 4] = [1.; 4];

#[test]
fn crossing_cards_split_along_their_line() {
    for order in [false, true] {
        let mut v = vec![card(R, 200., [200., 150., 0.], 45.), card(B, 200., [200., 150., 0.], -45.)];
        if order { v.reverse() }
        let b = draw(&mut Project::default(), v);
        let (l, r) = (at(&b, 160, 150), at(&b, 240, 150));
        assert!(l[3] > 0.99 && r[3] > 0.99);
        assert!(l[0] + r[0] > 0.99 && l[2] + r[2] > 0.99 && (l[0] - r[0]).abs() > 0.99, "{l:?} {r:?}");
        // Pencerminan komposisi: sisi yang sama selalu di depan, apa pun urutan timeline-nya.
        assert!(l[2] > 0.99, "sisi kiri kartu biru lebih dekat ke kamera");
    }
}
#[test]
fn coplanar_cards_keep_timeline_order() {
    let b = draw(&mut Project::default(), vec![card(R, 100., [200., 150., 0.], 0.), card(B, 200., [200., 150., 0.], 0.)]);
    assert_eq!(at(&b, 200, 150), [1., 0., 0., 1.]);
}
#[test]
fn shadow_falls_where_the_light_is_blocked() {
    let scene = |shadows, diff, cast| {
        let mut small = card(R, 60., [200., 150., -100.], 0.);
        mat(&mut small, "cast", cast);
        draw(&mut Project::default(), vec![small, card(W, 390., [200., 150., 0.], 0.), lamp([0., 150., -300.], shadows, diff)])
    };
    // Cahaya dari kiri: bayangan pusat jatuh di x = 0 + 200 * 300 / 200 = 300.
    let (off, on, soft, only) = (scene(0., 0., 1.), scene(1., 0., 1.), scene(1., 60., 1.), scene(1., 0., 2.));
    let l = |b: &Buf, x: usize| at(b, x, 150)[1];
    assert!(l(&off, 300) > 0.2 && l(&on, 300) < 0.01, "{} {}", l(&off, 300), l(&on, 300));
    assert!((l(&off, 100) - l(&on, 100)).abs() < 1e-4, "di luar bayangan tidak berubah");
    // Tepi bayangan (300 ± 45) memudar bila cahayanya lebar.
    let edge = l(&soft, 345) / l(&off, 345);
    assert!((0.2..0.8).contains(&edge), "{edge}");
    let (a, b) = (at(&on, 200, 150), at(&only, 200, 150));
    assert!(a[0] > a[1] + 0.2 && (b[0] - b[1]).abs() < 1e-4 && b[1] > 0.2, "Only: pelempar tidak tampak");
    assert!(l(&only, 300) < 0.01, "Only: bayangannya tetap ada");
    let none = scene(1., 0., 0.);
    assert!((l(&none, 300) - l(&off, 300)).abs() < 1e-4, "Casts Shadows Off");
}
#[test]
fn model_is_placed_hidden_and_casts() {
    let mut p = Project::default();
    let c = cube(&mut p, 100., [200., 150., 0.]);
    let b = draw(&mut p, vec![c.clone()]);
    let q = at(&b, 200, 150);
    assert!(q[3] > 0.99 && q[1] > 2. * q[0], "hijau: {q:?}");
    assert!(at(&b, 100, 150)[3] < 0.01);
    // Kartu di tengah kubus tertutup sisi depannya; kartu di depannya menutupi kubus.
    let hidden = draw(&mut p, vec![card(R, 60., [200., 150., 0.], 0.), c.clone()]);
    assert_eq!(at(&hidden, 200, 150), q);
    let front = draw(&mut p, vec![c.clone(), card(R, 60., [200., 150., -120.], 0.)]);
    assert_eq!(at(&front, 200, 150), [1., 0., 0., 1.]);
    // Bayangan kubus di dinding belakang.
    let wall = |cast, p: &mut Project| {
        let mut k = c.clone();
        mat(&mut k, "cast", cast);
        draw(p, vec![k, card(W, 900., [200., 150., 150.], 0.), lamp([-200., 150., -400.], 1., 0.)])
    };
    let (a, b) = (at(&wall(0., &mut p), 330, 150)[0], at(&wall(1., &mut p), 330, 150)[0]);
    assert!(a > 0.1 && b < 0.01, "{a} {b}");
    // Dipakai sebagai matte.
    let mut m = card(W, 400., [200., 150., 0.], 0.);
    m.three_d = false;
    m.matte = Some(Matte { layer: c.id, mode: MatteMode::Alpha });
    let mut hid = c.clone();
    hid.visible = false;
    let b = draw(&mut p, vec![hid, m]);
    assert!(at(&b, 200, 150)[3] > 0.99 && at(&b, 60, 150)[3] < 0.01);
}
