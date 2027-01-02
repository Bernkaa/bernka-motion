//! Fitur 1.7: Layer Styles sejati, rumus warna Photoshop.
use bm_core::registry::new_group;
use bm_core::*;
fn kotak(fx: Vec<Group>) -> bm_render::Buf {
    let mut p = Project::default();
    let mut c = Comp::new(200, 200, 25., 2.);
    let mut l = Layer::new("k", LayerKind::Solid, 2., [200., 200.]);
    let s = l.root.child_mut("source").unwrap();
    s.prop_mut("size").unwrap().value = Value::V2([80., 80.]);
    s.prop_mut("color").unwrap().value = Value::Color([0.5, 0.5, 0.5, 1.]);
    l.tr_mut("anchor").value = Value::V3([40., 40., 0.]);
    l.root.child_mut("effects").unwrap().items = fx.into_iter().map(Node::Group).collect();
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    bm_render::Renderer::new(&p, &bm_render::NoMedia, &Default::default()).frame(id, 0., 1., false)
}
fn gaya(v: &[(&str, &[(&str, f64)])], fill: f64) -> bm_render::Buf {
    let z = [1., 1.];
    let mut o = new_group("fx.styles", z).with("fill", Value::Num(fill));
    for (k, s) in v { let mut g = new_group(k, z); for (k, v) in *s { g = g.with(k, Value::Num(*v)) } o.items.push(Node::Group(g)) }
    kotak(vec![o])
}
#[test]
fn garis_tepi_dan_fill_opacity() {
    let b = gaya(&[("style.stroke", &[("size", 10.)])], 0.);
    // Isi hilang, garis di luar tepi tetap penuh.
    assert!(b.get(100, 100)[3] < 0.01, "{:?}", b.get(100, 100));
    assert!(b.get(55, 100)[0] > 0.99 && b.get(55, 100)[3] > 0.99 && b.get(48, 100)[3] < 0.01 && b.get(63, 100)[3] < 0.01);
    // Sudutnya melengkung sejauh tebal garis.
    assert!(b.get(51, 51)[3] < 0.05 && b.get(54, 54)[3] > 0.9, "{:?} {:?}", b.get(51, 51), b.get(54, 54));
    let b = gaya(&[("style.stroke", &[("size", 10.), ("pos", 1.)])], 100.);
    assert!(b.get(65, 100)[0] > 0.99 && b.get(55, 100)[3] < 0.01 && (b.get(75, 100)[0] - 0.5).abs() < 0.01);
}
#[test]
fn bayangan_jatuh_berlawanan_dengan_cahaya() {
    // Cahaya dari kiri atas: bayangan ke kanan bawah.
    let b = gaya(&[("style.shadow", &[("dist", 20.), ("size", 0.), ("global", 0.), ("angle", 135.), ("opacity", 100.)])], 100.);
    assert!(b.get(147, 147)[3] > 0.99 && b.get(52, 52)[3] < 0.01);
    // Spread penuh membuat tepinya keras sejauh Size.
    let b = gaya(&[("style.shadow", &[("dist", 0.), ("size", 20.), ("spread", 100.), ("opacity", 100.)])], 100.);
    assert!(b.get(43, 100)[3] > 0.99 && b.get(38, 100)[3] < 0.01, "{:?} {:?}", b.get(43, 100), b.get(38, 100));
}
#[test]
fn bevel_terang_di_sisi_cahaya_dan_gradien_ke_atas() {
    for tech in [0., 1., 2.] {
        let b = gaya(&[("style.bevel", &[("size", 12.), ("tech", tech), ("global", 0.), ("angle", 90.)])], 100.);
        assert!(b.get(100, 64)[0] > 0.55 && b.get(100, 136)[0] < 0.45 && (b.get(100, 100)[0] - 0.5).abs() < 0.03, "{tech} {:?} {:?} {:?}", b.get(100, 64), b.get(100, 136), b.get(100, 100));
    }
    let b = gaya(&[("style.gradient", &[])], 100.);
    assert!(b.get(100, 62)[0] > 0.95 && b.get(100, 138)[0] < 0.05);
}
#[test]
fn rumus_photoshop() {
    let z = [1., 1.];
    let f = |k: &str, v: &[(&str, f64)]| { let mut g = new_group(k, z); for (k, v) in v { g = g.with(k, Value::Num(*v)) } kotak(vec![g]).get(100, 100) };
    // Brightness baru tidak mendorong hitam dan putih; abu-abu tengah naik.
    let q = f("fx.brightness", &[("legacy", 0.), ("brightness", 100.)]);
    assert!(q[0] > 0.65 && q[0] < 0.95, "{q:?}");
    assert!((f("fx.brightness", &[("legacy", 0.)])[0] - 0.5).abs() < 0.005);
    // Lightness mencampur ke putih.
    assert!((f("fx.hue", &[("ps", 1.), ("light", 50.)])[0] - 0.75).abs() < 0.01);
    assert!((f("fx.hue", &[("ps", 1.)])[0] - 0.5).abs() < 0.005);
    assert!((f("fx.mixer", &[("rc", 20.)])[0] - 0.7).abs() < 0.01);
    assert!((f("fx.gradmap", &[])[0] - 0.5).abs() < 0.01);
    assert!((f("fx.posterize", &[("levels", 3.)])[0] - 0.5).abs() < 0.01);
}
