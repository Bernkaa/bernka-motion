//! Collapse Transformations.
use bm_core::*;
use bm_render::{Buf, ContentCache, NoMedia, Renderer};
fn solid(n: &str, z: [f64; 2], c: [f64; 3], at: [f64; 2]) -> Layer {
    let mut l = Layer::new(n, LayerKind::Solid, 10., [400., 200.]);
    let s = l.root.child_mut("source").unwrap();
    s.prop_mut("size").unwrap().value = Value::V2(z);
    s.prop_mut("color").unwrap().value = Value::Color([c[0], c[1], c[2], 1.]);
    l.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
    l.tr_mut("position").value = Value::V3([at[0], at[1], 0.]);
    l
}
/// Komposisi luar berisi satu precomp; `f` mengatur precomp dan isinya.
fn nested(f: impl FnOnce(&mut Comp, &mut Layer, &mut Comp)) -> (Project, u64) {
    let mut p = Project::default();
    let mut a = Comp::new(400, 200, 30., 10.);
    a.layers = vec![solid("Kecil", [60., 60.], [1., 0., 0.], [200., 100.]), solid("Besar", [200., 100.], [0., 0., 1.], [200., 100.])];
    let mut b = Comp::new(400, 200, 30., 10.);
    let id = p.add("Dalam", ItemKind::Comp(a.clone()), None);
    let mut l = Layer::new("Isi", LayerKind::Item(id), 10., [400., 200.]);
    l.tr_mut("anchor").value = Value::V3([200., 100., 0.]);
    l.tr_mut("position").value = Value::V3([200., 100., 0.]);
    f(&mut a, &mut l, &mut b);
    *p.comp_mut(id).unwrap() = a;
    b.layers.insert(0, l);
    let o = p.add("Luar", ItemKind::Comp(b), None);
    (p, o)
}
fn draw(p: &Project, id: u64, t: f64, gpu: bool) -> Buf {
    let c = ContentCache::default();
    let r = Renderer::new(p, &NoMedia, &c);
    if gpu { r.with_gpu().frame_f32(id, t, 1., false) } else { r.frame(id, t, 1., false) }
}
fn off(a: &Buf, b: &Buf) -> f32 {
    a.px.iter().zip(&b.px).map(|(a, b)| a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0., f32::max)).sum::<f32>() / a.px.len() as f32
}
#[test]
fn same_picture_as_the_nested_composition() {
    let make = |on: bool| nested(|a, l, _| {
        l.collapse = on;
        l.start = 1.;
        l.tin = 1.;
        l.stretch = 50.;
        l.tr_mut("rotation").value = Value::Num(20.);
        l.tr_mut("scale").value = Value::V3([80., 80., 100.]);
        a.layers[0].tr_mut("position").set_key(0., Value::V3([100., 100., 0.]));
        a.layers[0].tr_mut("position").set_key(4., Value::V3([300., 100., 0.]));
        a.layers[0].tr_mut("rotation").expr = Some("thisComp.layer('Besar').index * 10 + time * 5".into());
        a.layers[0].tin = 1.;
    });
    let ((p, a), (q, b)) = (make(false), make(true));
    for t in [0.5, 1.2, 1.7, 2.4, 5.5] {
        let (x, y) = (draw(&p, a, t, false), draw(&q, b, t, false));
        assert!(off(&x, &y) < 0.004, "t {t}: {}", off(&x, &y));
        assert!(off(&y, &draw(&q, b, t, true)) < 0.004);
    }
}
#[test]
fn content_outside_the_frame_and_depth_are_kept() {
    // Isi di luar bingkai precomp muncul saat diperkecil.
    let wide = |on: bool| { let (p, o) = nested(|a, l, _| { l.collapse = on; l.tr_mut("scale").value = Value::V3([50., 50., 100.]); a.layers[1].root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2([800., 100.]); a.layers[1].tr_mut("anchor").value = Value::V3([400., 50., 0.]); }); draw(&p, o, 1., false).get(20, 100)[3] };
    assert!(wide(false) < 0.1 && wide(true) > 0.9);
    // Layer 3D di dalam ikut urutan kedalaman komposisi luar.
    let (p, o) = nested(|a, l, b| {
        l.collapse = true;
        for x in &mut a.layers { x.three_d = true }
        a.layers[0].tr_mut("position").value = Value::V3([200., 100., -100.]);
        a.layers[1].tr_mut("position").value = Value::V3([200., 100., 100.]);
        let mut m = solid("Tengah", [120., 80.], [0., 1., 0.], [200., 100.]);
        m.three_d = true;
        b.layers.push(m);
    });
    let b = draw(&p, o, 1., false);
    let c = |x: i32| { let q = b.get(x, 100); (0..3).max_by(|a, b| q[*a].total_cmp(&q[*b])).unwrap() };
    assert_eq!((c(200), c(150), c(125)), (0, 1, 2));
}
#[test]
fn layers_with_effects_stay_nested() {
    let (p, o) = nested(|_, l, _| { l.collapse = true; l.blend = Blend::Multiply; });
    assert!(bm_core::flat::flatten(&p, p.comp(o).unwrap(), 1.).is_none());
    let (p, o) = nested(|_, l, _| { l.collapse = true; l.tr_mut("opacity").value = Value::Num(50.); });
    let f = bm_core::flat::flatten(&p, p.comp(o).unwrap(), 1.).unwrap();
    assert_eq!((f.layers.len(), f.layers[0].tr("opacity").value.num()), (3, 50.));
}
