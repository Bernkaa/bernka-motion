//! Bentuk 3D dan teks/shape yang diekstrusi.
use bm_core::*;
use bm_media::MediaStore;
use bm_render::{Buf, ContentCache, Renderer};

const Z: [f64; 2] = [400., 300.];
fn set(l: &mut Layer, g: &str, k: &str, v: Value) {
    l.root.child_mut(g).unwrap().prop_mut(k).unwrap().value = v;
}
fn num(l: &mut Layer, g: &str, k: &str, v: f64) {
    set(l, g, k, Value::Num(v))
}
/// Bentuk di tengah layar dengan jangkar di pusatnya.
fn shape(kind: usize, size: [f64; 3], ry: f64) -> Layer {
    let mut l = Layer::new("Bentuk", LayerKind::Mesh, 5., Z);
    num(&mut l, "mesh", "shape", kind as f64);
    set(&mut l, "mesh", "size", Value::V3(size));
    l.tr_mut("anchor").value = Value::V3([size[0] / 2., size[1] / 2., 0.]);
    l.tr_mut("position").value = Value::V3([200., 150., 0.]);
    l.tr_mut("rotation_y").value = Value::Num(ry);
    l
}
fn text(s: &str, depth: f64) -> Layer {
    let mut l = Layer::new("Teks", LayerKind::Text, 5., Z);
    set(&mut l, "text", "text", Value::Text(s.into()));
    num(&mut l, "text", "size", 120.);
    num(&mut l, "geometry", "depth", depth);
    l.three_d = true;
    l.tr_mut("position").value = Value::V3([200., 190., 0.]);
    l
}
fn draw_at(layers: Vec<Layer>, s: f32) -> Buf {
    let mut p = Project::default();
    let mut c = Comp::new(400, 300, 25., 5.);
    c.layers = layers;
    let id = p.add("c", ItemKind::Comp(c), None);
    let (m, k) = (MediaStore::default(), ContentCache::default());
    Renderer::new(&p, &m, &k).frame(id, 0., s, false)
}
fn draw(layers: Vec<Layer>) -> Buf {
    draw_at(layers, 1.)
}
fn cover(b: &Buf) -> f64 {
    b.px.iter().map(|q| q[3] as f64).sum()
}
fn view(b: &Buf, n: &str) {
    if let Ok(d) = std::env::var("BERNKA_LIHAT") {
        let v: Vec<u8> = b.px.iter().flat_map(|q| [0, 1, 2].map(|c| ((q[c] + 0.16 * (1. - q[3])).clamp(0., 1.) * 255.) as u8)).collect();
        image::RgbImage::from_raw(b.w as u32, b.h as u32, v).unwrap().save(format!("{d}/{n}.png")).unwrap();
    }
}

#[test]
fn shapes_cover_their_true_silhouette() {
    // Benda tipis dilihat dari depan: siluetnya hampir sama dengan luas bidangnya.
    let pi = std::f64::consts::PI;
    for (k, area) in [(0, pi * 100. * 100.), (1, 200. * 200.), (6, 200. * 200.)] {
        let mut l = shape(k, [200., 200., 2.], 0.);
        num(&mut l, "mesh", "round", 0.);
        num(&mut l, "mesh", "detail", 96.);
        let c = cover(&draw(vec![l]));
        assert!((c / area - 1.).abs() < 0.02, "bentuk {k}: {c} vs {area}");
    }
    for (i, n) in ["bola", "kubus", "silinder", "kerucut", "torus", "kapsul", "bidang"].iter().enumerate() {
        let mut l = shape(i, if i == 5 { [120., 220., 120.] } else { [180.; 3] }, 30.);
        l.tr_mut("rotation_x").value = Value::Num(-25.);
        let b = draw_at(vec![l], 2.);
        view(&b, n);
        // Pusat terisi penuh kecuali torus, dan tidak ada celah di dalam benda cembung.
        let mid = b.px[300 * b.w + 400][3];
        assert!(if i == 4 { mid < 0.01 } else { mid > 0.99 }, "{n}: {mid}");
        if i != 4 {
            let mut holes = 0;
            for y in 0..b.h {
                let r: Vec<f32> = (0..b.w).map(|x| b.px[y * b.w + x][3]).collect();
                let Some(a) = r.iter().position(|v| *v > 0.99) else { continue };
                let z = r.iter().rposition(|v| *v > 0.99).unwrap();
                holes += r[a..=z].iter().filter(|v| **v < 0.9).count();
            }
            assert!(holes < 4, "{n}: {holes} piksel bercelah");
        }
        assert!(b.px.iter().flatten().all(|v| v.is_finite()));
    }
}
#[test]
fn front_of_extruded_text_matches_flat_text() {
    let mut flat = text("Bg8", 0.);
    flat.root.child_mut("text").unwrap().prop_mut("fill").unwrap().value = Value::Color([0.2, 0.7, 0.9, 1.]);
    let mut solid = flat.clone();
    num(&mut solid, "geometry", "depth", 40.);
    num(&mut solid, "geometry", "bevel", 0.);
    let (a, b) = (draw(vec![flat]), draw(vec![solid]));
    view(&b, "teks_depan");
    // Perspektif memperlihatkan sedikit sisi huruf yang jauh dari tengah layar.
    let (ca, cb) = (cover(&a), cover(&b));
    assert!(ca > 2000. && (1. ..1.15).contains(&(cb / ca)), "{ca} {cb}");
    let bad = a.px.iter().zip(&b.px).filter(|(a, b)| a[3] > 0.99 && b[3] < 0.95).count();
    assert!(bad < 30, "{bad} piksel huruf hilang");
}
#[test]
fn turned_text_shows_its_sides() {
    for (n, bevel) in [("teks_rata", 0.), ("teks_sudut", 1.), ("teks_bulat", 2.)] {
        let mut l = text("Aé&", 60.);
        l.tr_mut("rotation_y").value = Value::Num(35.);
        num(&mut l, "geometry", "bevel", bevel);
        num(&mut l, "geometry", "bevel_size", 3.);
        num(&mut l, "geometry", "side_on", 1.);
        set(&mut l, "geometry", "side", Value::Color([0.9, 0.1, 0.1, 1.]));
        let b = draw_at(vec![l], 2.);
        view(&b, n);
        let red = b.px.iter().filter(|q| q[3] > 0.9 && q[0] > q[2] * 2.5).count();
        assert!(red > 3000, "{n}: {red}");
    }
    let mut l = Layer::new("Shape", LayerKind::Shape, 5., Z);
    let c = l.root.child_mut("contents").unwrap();
    c.items.extend([registry::new_group("shape.star", Z), registry::new_group("shape.fill", Z)].map(Node::Group));
    l.three_d = true;
    num(&mut l, "geometry", "depth", 50.);
    num(&mut l, "geometry", "bevel_size", 8.);
    l.tr_mut("position").value = Value::V3([200., 150., 0.]);
    l.tr_mut("rotation_y").value = Value::Num(35.);
    let b = draw_at(vec![l], 2.);
    view(&b, "bintang");
    assert!(cover(&b) > 5000.);
}
