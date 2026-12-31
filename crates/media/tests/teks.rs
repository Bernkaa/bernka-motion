//! Teks: ketikan, huruf acak, kursor, huruf 3D, dan `sampleImage` pada ekspresi.
use bm_core::*;
use bm_media::MediaStore;
use bm_render::{Buf, ContentCache, Renderer};
const S: [f64; 2] = [640., 200.];
fn text(set: &[(&str, Value)]) -> Layer {
    let mut l = Layer::new("t", LayerKind::Text, 4., S);
    let g = l.root.child_mut("text").unwrap();
    g.prop_mut("text").unwrap().value = Value::Text("BERNKA MOTION".into());
    g.prop_mut("size").unwrap().value = Value::Num(60.);
    for (k, v) in set { g.prop_mut(k).unwrap_or_else(|| panic!("{k}")).value = v.clone() }
    l.tr_mut("position").value = Value::V3([320., 120., 0.]);
    l
}
fn see(l: Layer, t: f64) -> Buf {
    let mut p = Project::default();
    let mut c = Comp::new(640, 200, 25., 4.);
    c.layers = vec![l];
    let id = p.add("c", ItemKind::Comp(c), None);
    // Cache dipakai bersama antarwaktu supaya kunci cache yang salah ketahuan.
    let k = ContentCache::default();
    let m = MediaStore::default();
    let r = Renderer::new(&p, &m, &k);
    r.frame(id, 0., 1., true);
    r.frame(id, t, 1., true)
}
fn ink(b: &Buf) -> f64 { b.px.iter().map(|p| p[0] as f64).sum() }
fn right(b: &Buf) -> usize { (0..b.w).rev().find(|x| (0..b.h).any(|y| b.px[y * b.w + x][0] > 0.3)).unwrap_or(0) }
fn n(v: f64) -> Value { Value::Num(v) }

#[test]
fn type_on_reveals_letters_without_moving_them() {
    let full = see(text(&[]), 0.);
    assert_eq!(full.px, see(text(&[("scramble", n(0.)), ("reveal", n(100.))]), 0.).px);
    let half = see(text(&[("reveal", n(50.))]), 0.);
    assert!(ink(&half) < ink(&full) * 0.65 && ink(&half) > ink(&full) * 0.3);
    // Huruf yang sudah tampak berada tepat di tempat akhirnya.
    let edge = right(&half) - 2;
    assert!((0..200).all(|y| (0..edge).all(|x| (half.px[y * 640 + x][0] - full.px[y * 640 + x][0]).abs() < 1e-5)));
    assert_eq!(ink(&see(text(&[("reveal", n(0.))]), 0.)), 0.);
}
#[test]
fn scramble_changes_over_time_and_settles() {
    let s = |r: f64, t: f64| see(text(&[("scramble", n(6.)), ("reveal", n(r))]), t);
    assert_ne!(s(50., 1.).px, s(50., 1.5).px);
    assert_eq!(s(50., 1.).px, s(50., 1.).px);
    assert_eq!(s(100., 1.).px, see(text(&[]), 0.).px);
}
#[test]
fn cursor_follows_the_last_letter_and_blinks() {
    let s = |r: f64, t: f64| see(text(&[("cursor", n(1.)), ("reveal", n(r))]), t);
    assert!(right(&s(50., 0.)) > right(&see(text(&[("reveal", n(50.))]), 0.)));
    assert!(ink(&s(100., 0.1)) > ink(&s(100., 0.7)));
}
#[test]
fn letters_turn_in_three_dimensions() {
    let turn = |k: &str, v: f64| { let mut l = text(&[]); let mut g = new_group("animator", S); g.prop_mut(k).unwrap().value = n(v); l.root.child_mut("animators").unwrap().items.push(Node::Group(g)); see(l, 0.) };
    let full = ink(&see(text(&[]), 0.));
    assert!((ink(&turn("rotation_y", 60.)) / full - 0.5).abs() < 0.08);
    assert!((ink(&turn("rotation_x", 60.)) / full - 0.5).abs() < 0.08);
    assert_eq!(ink(&turn("rotation_y", 90.)), 0.);
}
#[test]
fn sample_image_reads_another_layer() {
    bm_media::enable_sampling();
    let mut p = Project::default();
    let mut c = Comp::new(640, 200, 25., 4.);
    let mut a = Layer::new("Warna", LayerKind::Solid, 4., S);
    let g = a.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2(S);
    g.prop_mut("color").unwrap().value = Value::Color([0.8, 0.4, 0.2, 1.]);
    let mut b = Layer::new("Baca", LayerKind::Null, 4., S);
    b.tr_mut("opacity").expr = Some("var c = thisComp.layer(\"Warna\").sampleImage([100, 100], [2, 2], true, time); c[0] * 100".into());
    // Membaca diri sendiri tidak boleh menggantung.
    b.tr_mut("rotation").expr = Some("sampleImage([5, 5])[3]".into());
    let id = b.id;
    c.layers = vec![b, a];
    let cid = p.add("c", ItemKind::Comp(c), None);
    let c = p.comp(cid).unwrap();
    let l = c.layer(id).unwrap();
    let v = eval_prop_result(&p, c, l, l.transform().prop("opacity").unwrap(), 0.).unwrap().num();
    assert!((v - 80.).abs() < 0.5, "{v}");
    eval_prop_result(&p, c, l, l.transform().prop("rotation").unwrap(), 0.).unwrap();
}
