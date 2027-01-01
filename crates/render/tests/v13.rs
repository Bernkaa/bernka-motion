//! Uji fitur 1.3: Guide Layer, Auto-Orient, gaya dalam, garis luar teks, dan potong work area.
use bm_core::*;
use bm_render::{NoMedia, Renderer};
const S: [f64; 2] = [200., 100.];

fn solid(n: &str, w: f64, h: f64) -> Layer {
    let mut l = Layer::new(n, LayerKind::Solid, 4., S);
    l.tr_mut("anchor").value = Value::V3([w / 2., h / 2., 0.]);
    let g = l.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2([w, h]);
    g.prop_mut("color").unwrap().value = Value::Color([1., 1., 1., 1.]);
    l
}
fn proj(l: Vec<Layer>) -> (Project, u64) {
    let mut p = Project::default();
    let mut c = Comp::new(200, 100, 25., 4.);
    c.layers = l;
    let id = p.add("c", ItemKind::Comp(c), None);
    (p, id)
}
#[test]
fn guide_layer_hanya_di_pratinjau() {
    let mut l = solid("a", 200., 100.);
    l.guide = true;
    let (mut p, id) = proj(vec![l]);
    let cc = Default::default();
    let mut r = Renderer::new(&p, &NoMedia, &cc);
    assert!(r.frame(id, 0., 1., false).px.iter().all(|q| q[3] == 0.), "tidak ikut dirender");
    r.guides = true;
    assert!(r.frame(id, 0., 1., false).px.iter().all(|q| q[3] == 1.), "tampak di pratinjau");
    // Di komposisi induk tetap tidak tampak, juga saat pratinjau dan saat di-collapse.
    for collapse in [false, true] {
        let mut o = Comp::new(200, 100, 25., 4.);
        let mut l = Layer::new("n", LayerKind::Item(id), 4., S);
        l.tr_mut("anchor").value = Value::V3([100., 50., 0.]);
        l.collapse = collapse;
        o.layers.push(l);
        let oid = p.add("o", ItemKind::Comp(o), None);
        let cc = Default::default();
        let mut r = Renderer::new(&p, &NoMedia, &cc);
        r.guides = true;
        assert!(r.frame(oid, 0., 1., false).px.iter().all(|q| q[3] == 0.), "collapse {collapse}");
    }
}
#[test]
fn auto_orient_mengikuti_lintasan() {
    let mut l = solid("a", 60., 6.);
    l.orient = 1;
    let p = l.tr_mut("position");
    p.set_key(0., Value::V3([100., 0., 0.]));
    p.set_key(4., Value::V3([100., 100., 0.]));
    let (p, id) = proj(vec![l]);
    let cc = Default::default();
    let b = Renderer::new(&p, &NoMedia, &cc).frame(id, 2., 1., false);
    let at = |x: usize, y: usize| b.px[y * b.w + x][3];
    assert!(at(100, 74) > 0.9 && at(74, 50) < 0.1, "bergerak ke bawah berarti batangnya tegak");
}
#[test]
fn gaya_dalam_tidak_keluar_dari_bentuk() {
    for k in ["fx.innershadow", "fx.innerglow"] {
        let mut l = solid("a", 100., 60.);
        l.root.child_mut("effects").unwrap().items.push(Node::Group(new_group(k, S).with("color", Value::Color([1., 0., 0., 1.]))));
        let (p, id) = proj(vec![l]);
        let cc = Default::default();
        let b = Renderer::new(&p, &NoMedia, &cc).frame(id, 0., 1., false);
        let at = |x: usize, y: usize| b.px[y * b.w + x];
        assert_eq!(at(20, 50)[3], 0., "{k} di luar");
        assert!(at(52, 22)[1] < 0.8 && at(52, 22)[3] > 0.99, "{k} mewarnai tepi {:?}", at(52, 22));
        assert!(at(100, 50)[1] > 0.95, "{k} tengahnya bersih {:?}", at(100, 50));
    }
}
#[test]
fn garis_luar_teks_sama_dengan_teksnya() {
    let mut l = Layer::new("t", LayerKind::Text, 4., S);
    for (k, v) in [("text", Value::Text("Boo".into())), ("size", Value::Num(60.))] { l.root.child_mut("text").unwrap().prop_mut(k).unwrap().value = v }
    let (p, id) = proj(vec![l.clone()]);
    let c = p.comp(id).unwrap();
    let g = l.root.child("text").unwrap();
    let v = bm_render::text::outlines(&eval::Params { proj: &p, comp: c, layer: &l, group: g, t: 0. }, l.root.child("animators"));
    let mut s = Layer::new("s", LayerKind::Shape, 4., S);
    for b in v {
        let mut g = new_group("shape.group", [1., 1.]);
        for q in b { g = g.push(new_group("shape.path", [1., 1.]).with("path", Value::Path(q))) }
        s.root.child_mut("contents").unwrap().items.push(Node::Group(g.push(new_group("shape.fill", [1., 1.]).with("color", Value::Color([1.; 4]))).push(new_group("shape.transform", [1., 1.]))));
    }
    let (q, sid) = proj(vec![s]);
    let (a, b) = (Default::default(), Default::default());
    let (a, b) = (Renderer::new(&p, &NoMedia, &a).frame(id, 0., 1., false), Renderer::new(&q, &NoMedia, &b).frame(sid, 0., 1., false));
    assert!(a.px.iter().filter(|q| q[3] > 0.5).count() > 200, "teksnya tergambar");
    // Penghalusan tepi boleh berbeda sedikit karena kurva kuadrat menjadi kubik.
    let d: Vec<f32> = a.px.iter().zip(&b.px).map(|(a, b)| (a[3] - b[3]).abs()).collect();
    let (far, all) = (d.iter().filter(|d| **d > 0.3).count(), a.px.iter().zip(&b.px).map(|(a, b)| a[3] - b[3]).sum::<f32>());
    assert!(far == 0 && all.abs() < 12., "{far} piksel jauh berbeda, selisih luas {all}");
}
#[test]
fn lift_dan_extract() {
    let mk = || { let mut c = Comp::new(10, 10, 10., 10.); let mut a = solid("a", 1., 1.); a.tout = 10.; let mut b = solid("b", 1., 1.); b.tout = 2.; b.shift(7.); c.layers = vec![a, b]; c.work = (3., 5.); c };
    let mut c = mk();
    ops::cut_range(&mut c, &[], false);
    let v: Vec<_> = c.layers.iter().map(|l| (l.name.as_str(), l.tin, l.tout)).collect();
    assert_eq!(v.len(), 3);
    assert!(v.contains(&("a", 0., 3.)) && v.iter().any(|x| (x.1, x.2) == (5., 10.)) && v.contains(&("b", 7., 9.)), "{v:?}");
    let mut c = mk();
    ops::cut_range(&mut c, &[], true);
    let v: Vec<_> = c.layers.iter().map(|l| (l.tin, l.tout)).collect();
    assert!(v.contains(&(0., 3.)) && v.contains(&(3., 8.)) && v.contains(&(5., 7.)), "{v:?}");
}
#[test]
fn marker_berdurasi_terbaca_ekspresi() {
    let mut l = solid("a", 10., 10.);
    l.tr_mut("rotation").expr = Some("thisComp.marker.key(1).duration * 10 + thisComp.marker.key(\"x\").time".into());
    let (mut p, id) = proj(vec![l]);
    let mut m = Marker::at(2., "x");
    m.dur = 1.5;
    p.comp_mut(id).unwrap().markers.push(m);
    let c = p.comp(id).unwrap();
    assert_eq!(eval::eval_prop(&p, c, &c.layers[0], c.layers[0].tr("rotation"), 0.).num(), 17.);
    let j = p.to_json();
    assert_eq!(Project::from_json(&j).unwrap(), p, "durasi dan warna ikut tersimpan");
}
