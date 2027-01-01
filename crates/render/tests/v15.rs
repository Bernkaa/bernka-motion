//! Uji 1.5: Paint dan tambahan lain.
use bm_core::*;
use bm_render::{NoMedia, Renderer};

const S: [f64; 2] = [200., 100.];
fn draw(f: impl Fn(&mut Layer), t: f64) -> bm_render::Buf {
    let mut p = Project::default();
    let mut c = Comp::new(200, 100, 25., 4.);
    let mut l = Layer::new("s", LayerKind::Solid, 4., S);
    l.root.child_mut("source").unwrap().prop_mut("color").unwrap().value = Value::Color([0., 0., 1., 1.]);
    l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2(S);
    l.tr_mut("anchor").value = Value::V3([S[0] / 2., S[1] / 2., 0.]);
    f(&mut l);
    c.layers = vec![l];
    let id = p.add("c", ItemKind::Comp(c), None);
    let cc = Default::default();
    Renderer::new(&p, &NoMedia, &cc).frame(id, t, 1., false)
}
fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    Value::Path(BPath { pts: vec![BPt::corner(a[0], a[1]), BPt::corner(b[0], b[1])], closed: false })
}
fn add(l: &mut Layer, g: Vec<Group>) {
    let mut f = new_group("fx.paint", S);
    f.items.extend(g.into_iter().map(Node::Group));
    l.root.child_mut("effects").unwrap().items.push(Node::Group(f));
}
fn stroke(path: Value) -> Group {
    new_group("paint.stroke", S).with("path", path).with("size", Value::Num(20.)).with("color", Value::Color([1., 0., 0., 1.]))
}
#[test]
fn coretan_mewarnai_menghapus_dan_menyalin() {
    let at = |b: &bm_render::Buf, x: usize, y: usize| b.px[y * b.w + x];
    let b = draw(|l| add(l, vec![stroke(line([20., 30.], [180., 30.])), stroke(line([100., 0.], [100., 100.])).with("mode", Value::Num(1.))]), 0.);
    assert!(at(&b, 50, 30)[0] > 0.95 && at(&b, 50, 30)[2] < 0.05, "merah");
    assert!(at(&b, 50, 60)[2] > 0.95, "di luar coretan tetap biru");
    assert!(at(&b, 100, 60)[3] < 0.05, "terhapus");
    // Klon menyalin garis merah 50 piksel ke bawah.
    let b = draw(|l| add(l, vec![stroke(line([20., 30.], [180., 30.])), stroke(line([50., 80.], [70., 80.])).with("mode", Value::Num(2.)).with("offset", Value::V2([0., -50.]))]), 0.);
    assert!(at(&b, 60, 80)[0] > 0.95 && at(&b, 120, 80)[0] < 0.05);
}
#[test]
fn write_on_dan_durasi() {
    let red = |b: &bm_render::Buf| b.px.iter().filter(|q| q[0] > 0.5).count();
    let f = |g: Group, t: f64| red(&draw(|l| add(l, vec![g.clone()]), t));
    let mut w = stroke(line([20., 50.], [180., 50.]));
    w.prop_mut("end").unwrap().set_key(0., Value::Num(0.));
    w.prop_mut("end").unwrap().set_key(2., Value::Num(100.));
    let (a, m, z) = (f(w.clone(), 0.), f(w.clone(), 1.), f(w.clone(), 2.));
    assert!(a == 0 && m > z * 45 / 100 && m < z * 60 / 100, "{a} {m} {z}");
    let s = stroke(line([20., 50.], [180., 50.])).with("from", Value::Num(1.)).with("dur", Value::Num(0.04));
    assert!(f(s.clone(), 0.96) == 0 && f(s.clone(), 1.) > 0 && f(s, 1.04) == 0);
}
