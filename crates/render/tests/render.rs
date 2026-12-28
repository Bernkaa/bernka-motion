use bm_core::*;
use bm_render::{Buf, ContentCache, NoMedia, Renderer};

fn proj(layers: Vec<Layer>) -> (Project, u64) {
    let mut p = Project::default();
    let mut c = Comp::new(200, 100, 25., 4.);
    c.layers = layers;
    let id = p.add("Main", ItemKind::Comp(c), None);
    (p, id)
}
fn solid(name: &str, w: f64, h: f64, c: [f64; 4]) -> Layer {
    let mut l = Layer::new(name, LayerKind::Solid, 4., [200., 100.]);
    let g = l.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2([w, h]);
    g.prop_mut("color").unwrap().value = Value::Color(c);
    l.tr_mut("anchor").value = Value::V3([w / 2., h / 2., 0.]);
    l
}
fn render(p: &Project, id: u64, t: f64) -> Buf {
    Renderer::new(p, &NoMedia, &ContentCache::default()).frame(id, t, 1., true)
}
fn px(b: &Buf, x: usize, y: usize) -> [f32; 4] {
    b.px[y * b.w + x]
}
fn near(a: [f32; 4], b: [f32; 4], e: f32) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < e)
}
const RED: [f64; 4] = [1., 0., 0., 1.];
const WHITE: [f64; 4] = [1., 1., 1., 1.];

#[test]
fn solid_is_pixel_exact_and_centered() {
    let (p, id) = proj(vec![solid("S", 50., 20., RED)]);
    let b = render(&p, id, 0.);
    assert_eq!(px(&b, 75, 40), [1., 0., 0., 1.]);
    assert_eq!(px(&b, 124, 59), [1., 0., 0., 1.]);
    assert_eq!(px(&b, 74, 40), [0., 0., 0., 1.]);
    assert_eq!(px(&b, 125, 59), [0., 0., 0., 1.]);
}
#[test]
fn opacity_blend_and_time_range() {
    let mut a = solid("A", 200., 100., WHITE);
    a.tr_mut("opacity").value = Value::Num(50.);
    a.tout = 2.;
    let (p, id) = proj(vec![a, solid("B", 200., 100., RED)]);
    assert!(near(px(&render(&p, id, 1.), 5, 5), [1., 0.5, 0.5, 1.], 1e-4));
    assert!(near(px(&render(&p, id, 2.), 5, 5), [1., 0., 0., 1.], 1e-4));
}
#[test]
fn three_d_default_camera_matches_two_d() {
    let (p, id) = proj(vec![solid("S", 60., 30., RED)]);
    let mut l = solid("S", 60., 30., RED);
    l.three_d = true;
    let (q, iq) = proj(vec![l]);
    let (a, b) = (render(&p, id, 0.), render(&q, iq, 0.));
    assert!(a.px.iter().zip(&b.px).all(|(a, b)| near(*a, *b, 0.01)));
}
#[test]
fn three_d_layers_sort_by_depth() {
    let mut near_l = solid("near", 80., 80., RED);
    near_l.three_d = true;
    near_l.tr_mut("position").value = Value::V3([100., 50., -50.]);
    let mut far = solid("far", 80., 80., WHITE);
    far.three_d = true;
    far.tr_mut("position").value = Value::V3([100., 50., 80.]);
    // Layer jauh berada di atas tumpukan, tetapi yang dekat tetap menang.
    let (p, id) = proj(vec![far, near_l]);
    assert!(near(px(&render(&p, id, 0.), 100, 50), [1., 0., 0., 1.], 1e-3));
}
#[test]
fn track_matte_and_mask() {
    let m = { let mut m = solid("m", 40., 40., WHITE); m.visible = false; m };
    let mut a = solid("a", 200., 100., RED);
    a.matte = Some(Matte { layer: m.id, mode: MatteMode::Alpha });
    let (p, id) = proj(vec![m, a.clone()]);
    let b = render(&p, id, 0.);
    assert!(near(px(&b, 100, 50), [1., 0., 0., 1.], 1e-3) && near(px(&b, 10, 50), [0., 0., 0., 1.], 1e-3));
    a.matte = None;
    let g = new_group("mask", [200., 100.]).with("path", Value::Path(BPath::rect(0., 0., 100., 100.))).with("invert", Value::Num(1.));
    a.root.child_mut("masks").unwrap().items.push(Node::Group(g));
    let (p, id) = proj(vec![a]);
    let b = render(&p, id, 0.);
    assert!(near(px(&b, 50, 50), [0., 0., 0., 1.], 1e-3) && near(px(&b, 150, 50), [1., 0., 0., 1.], 1e-3));
}
#[test]
fn motion_blur_spreads_and_keeps_energy() {
    let mut l = solid("S", 20., 20., WHITE);
    let ps = l.tr_mut("position");
    ps.set_key(0., Value::V3([20., 50., 0.]));
    ps.set_key(1., Value::V3([820., 50., 0.]));
    let sum = |b: &Buf| b.px.iter().map(|p| p[0]).sum::<f32>();
    let (p, id) = proj(vec![l.clone()]);
    let a = render(&p, id, 0.08);
    l.motion_blur = true;
    let (p, id) = proj(vec![l]);
    let b = render(&p, id, 0.08);
    assert!((sum(&a) - sum(&b)).abs() / sum(&a) < 0.03);
    assert!(b.px.iter().filter(|p| p[0] > 0.02 && p[0] < 0.98).count() > 200);
}
#[test]
fn nested_comp_and_adjustment() {
    let (mut p, inner) = proj(vec![solid("S", 200., 100., RED)]);
    let mut c = Comp::new(200, 100, 25., 4.);
    let mut n = Layer::new("N", LayerKind::Item(inner), 4., [200., 100.]);
    n.tr_mut("anchor").value = Value::V3([100., 50., 0.]);
    let mut adj = solid("Adj", 100., 100., WHITE);
    adj.adjustment = true;
    adj.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.invert", [100., 100.])));
    c.layers = vec![adj, n];
    let id = p.add("Outer", ItemKind::Comp(c), None);
    let b = render(&p, id, 0.);
    assert!(near(px(&b, 100, 50), [0., 1., 1., 1.], 1e-3) && near(px(&b, 10, 50), [1., 0., 0., 1.], 1e-3));
}
/// Setiap efek harus jalan pada isi biasa, transparan, dan buffer mungil tanpa panik atau NaN.
#[test]
fn every_effect_is_finite() {
    for e in bm_core::registry::effects() {
        for (w, h, three) in [(120., 60., false), (1., 1., false), (90., 50., true)] {
            let mut l = solid("S", w, h, [0.2, 0.7, 0.4, 1.]);
            l.three_d = three;
            let g = new_group(e.kind, [w, h]);
            let mut g2 = g.clone();
            g2.renew();
            // Nilai ekstrem: semua angka di batas atas yang wajar.
            for n in &mut g2.items {
                if let Node::Prop(p) = n {
                    if let Some(s) = prop_spec(e.kind, &p.key) {
                        if let PKind::Num(_, hi, _) | PKind::Percent(_, hi) = s.kind {
                            p.value = Value::Num(hi.min(150.));
                        }
                    }
                }
            }
            let mut text = Layer::new("T", LayerKind::Text, 4., [200., 100.]);
            for (l, g) in [(&mut l, g), (&mut text, g2)] {
                l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
            }
            let (p, id) = proj(vec![text, l]);
            for t in [0., 1.24] {
                let b = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, t, 0.5, false);
                assert!(b.px.iter().flatten().all(|v| v.is_finite() && *v >= -0.01), "{} {w}x{h} t={t}", e.kind);
            }
        }
    }
}
#[test]
fn time_remap_and_reverse() {
    let mut s = solid("S", 20., 100., WHITE);
    let ps = s.tr_mut("position");
    ps.set_key(0., Value::V3([10., 50., 0.]));
    ps.set_key(4., Value::V3([190., 50., 0.]));
    let (mut p, inner) = proj(vec![s]);
    let mut c = Comp::new(200, 100, 25., 4.);
    let mut n = Layer::new("N", LayerKind::Item(inner), 4., [200., 100.]);
    n.tr_mut("anchor").value = Value::V3([100., 50., 0.]);
    n.stretch = -100.;
    n.start = 0.;
    c.layers = vec![n];
    let id = p.add("Outer", ItemKind::Comp(c), None);
    let b = render(&p, id, 0.);
    assert!(px(&b, 190, 50)[0] > 0.9 && px(&b, 10, 50)[0] < 0.1);
}
