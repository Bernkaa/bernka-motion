//! Ekspresi yang bergantung pada ukuran dan gaya teks yang digambar.
use bm_core::registry::new_group;
use bm_core::*;
use bm_render::{ContentCache, NoMedia, Renderer};
fn text(s: &str) -> Layer {
    let mut l = Layer::new("T", LayerKind::Text, 5., [400., 200.]);
    l.root.child_mut("text").unwrap().prop_mut("text").unwrap().value = Value::Text(s.into());
    l
}
fn draw(layers: Vec<Layer>) -> bm_render::Buf {
    let mut p = Project::default();
    let mut c = Comp::new(400, 200, 30., 5.);
    c.layers = layers;
    let id = p.add("c", ItemKind::Comp(c), None);
    Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, 0., 1., false)
}
/// Kotak piksel yang terisi: x0, y0, x1, y1.
fn area(b: &bm_render::Buf) -> [i32; 4] {
    b.px.iter().enumerate().filter(|q| q.1[3] > 0.5).fold([i32::MAX, i32::MAX, -1, -1], |a, (i, _)| { let (x, y) = ((i % b.w) as i32, (i / b.w) as i32); [a[0].min(x), a[1].min(y), a[2].max(x), a[3].max(y)] })
}
#[test]
fn box_follows_text_size() {
    let mut r = Layer::new("K", LayerKind::Shape, 5., [400., 200.]);
    r.root.child_mut("contents").unwrap().items = vec![Node::Group(new_group("shape.rect", [400., 200.])), Node::Group(new_group("shape.fill", [400., 200.]))];
    let Node::Group(g) = &mut r.root.child_mut("contents").unwrap().items[0] else { panic!() };
    g.prop_mut("size").unwrap().expr = Some("const r = thisComp.layer('T').sourceRectAtTime(); [r.width, r.height]".into());
    let mut t = text("Halo");
    let a = area(&draw(vec![t.clone()]));
    t.visible = false;
    let b = area(&draw(vec![r, t]));
    assert!(((a[2] - a[0]) - (b[2] - b[0])).abs() <= 2 && ((a[3] - a[1]) - (b[3] - b[1])).abs() <= 2, "{a:?} {b:?}");
}
#[test]
fn style_changes_the_letters() {
    let mut t = text("x");
    let p = t.root.child_mut("text").unwrap().prop_mut("text").unwrap();
    p.expr = Some("style.setFontSize(140).setFillColor([0, 1, 0]).setText('O')".into());
    let b = draw(vec![t]);
    let a = area(&b);
    let plain = area(&draw(vec![text("O")]));
    assert!(((a[3] - a[1]) as f64 / (plain[3] - plain[1]) as f64 - 140. / 96.).abs() < 0.05, "{a:?} {plain:?}");
    assert!(b.px.iter().filter(|q| q[3] > 0.9).all(|q| q[0] < 0.05 && q[1] > q[3] * 0.95));
}
#[test]
fn amount_expression_sees_each_letter() {
    let mut t = text("IIII");
    let mut a = new_group("animator", [400., 200.]);
    a.prop_mut("opacity").unwrap().value = Value::Num(0.);
    a.prop_mut("amount").unwrap().expr = Some("textIndex % 2 ? 100 : 0".into());
    t.root.child_mut("animators").unwrap().items = vec![Node::Group(a)];
    let (all, half) = (draw(vec![text("IIII")]), draw(vec![t]));
    let sum = |b: &bm_render::Buf| b.px.iter().map(|q| q[3]).sum::<f32>();
    assert!((sum(&half) / sum(&all) - 0.5).abs() < 0.02, "{} {}", sum(&half), sum(&all));
}
#[test]
fn long_lines_wrap_at_spaces() {
    let mut t = text("satu dua tiga");
    let g = t.root.child_mut("text").unwrap();
    g.prop_mut("size").unwrap().value = Value::Num(30.);
    let one = area(&draw(vec![t.clone()]));
    t.root.child_mut("text").unwrap().prop_mut("wrap").unwrap().value = Value::Num(130.);
    let two = area(&draw(vec![t]));
    assert!(two[2] - two[0] <= 130 && one[2] - one[0] > 180, "{one:?} {two:?}");
    assert!((two[3] - two[1]) > (one[3] - one[1]) + 30, "{one:?} {two:?}");
    // Di tengah: kedua sisi sama jauh dari titik asal.
    assert!(((two[0] + two[2]) / 2 - 200).abs() <= 4, "{two:?}");
}
