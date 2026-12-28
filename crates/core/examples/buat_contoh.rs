//! Membuat proyek contoh `examples/pembuka.bmotion`: jalankan `cargo run -p bm-core --example buat_contoh`.
use bm_core::ops::{apply_ease, apply_preset, EaseKind};
use bm_core::*;
use Value::{Color as C, Num as N, Text as T, V2, V3};

const S: [f64; 2] = [1920., 1080.];
fn hex(h: u32) -> Value {
    C([(h >> 16 & 255) as f64 / 255., (h >> 8 & 255) as f64 / 255., (h & 255) as f64 / 255., 1.])
}
fn keys(p: &mut Prop, k: &[(f64, Value)], e: EaseKind) {
    k.iter().for_each(|(t, v)| { p.set_key(*t, v.clone()); });
    let i: Vec<usize> = (0..p.keys.len()).collect();
    apply_ease(p, &i, e);
}
fn fx(l: &mut Layer, g: Group) {
    l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
}
fn solid(n: &str, d: f64, c: Value) -> Layer {
    let mut l = Layer::new(n, LayerKind::Solid, d, S);
    l.tr_mut("anchor").value = V3([960., 540., 0.]);
    let g = l.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = V2(S);
    g.prop_mut("color").unwrap().value = c;
    l
}
fn text(n: &str, d: f64, s: &str, font: &str, size: f64, pos: [f64; 2]) -> Layer {
    let mut l = Layer::new(n, LayerKind::Text, d, S);
    l.tr_mut("position").value = V3([pos[0], pos[1], 0.]);
    let g = l.root.child_mut("text").unwrap();
    for (k, v) in [("text", T(s.into())), ("font", T(font.into())), ("size", N(size))] {
        g.prop_mut(k).unwrap().value = v;
    }
    l
}
fn shape(n: &str, d: f64, pos: [f64; 2], items: Vec<Group>) -> Layer {
    let mut l = Layer::new(n, LayerKind::Shape, d, S);
    l.tr_mut("position").value = V3([pos[0], pos[1], 0.]);
    let mut g = new_group("shape.group", S);
    for i in items { g = g.push(i) }
    g = g.push(new_group("shape.transform", S));
    l.root.child_mut("contents").unwrap().items.push(Node::Group(g));
    l
}

fn main() {
    let mut p = Project::default();
    let d = 6.;
    // --- Adegan 3D berisi kartu ---
    let mut c3 = Comp::new(1920, 1080, 30., d);
    for (i, col) in [0xff8a4c, 0x5fd3b3, 0xf0d9a8, 0xd9515e, 0x3f6f8a].into_iter().enumerate() {
        let k = i as f64 - 2.;
        let mut l = shape(&format!("Kartu {}", i + 1), d, [960. + k * 330., 560.], vec![
            new_group("shape.rect", S).with("size", V2([260., 360.])).with("round", N(28.)),
            new_group("shape.fill", S).with("color", hex(col)),
        ]);
        l.three_d = true;
        l.motion_blur = true;
        l.tr_mut("position").value = V3([960. + k * 330., 560., k.abs() * -90.]);
        l.tr_mut("rotation_y").value = N(k * 16.);
        let y = l.tr("position").value.v3();
        keys(l.tr_mut("position"), &[(0.1 * i as f64, V3([y[0], y[1] + 900., y[2] + 400.])), (0.9 + 0.1 * i as f64, V3(y))], EaseKind::Expo);
        c3.layers.push(l);
    }
    let mut lantai = solid("Lantai", d, hex(0x2a2f36));
    lantai.three_d = true;
    lantai.tr_mut("rotation_x").value = N(90.);
    lantai.tr_mut("position").value = V3([960., 770., 300.]);
    lantai.tr_mut("scale").value = V3([900., 700., 100.]);
    c3.layers.push(lantai);
    let mut cam = Layer::new("Kamera", LayerKind::Camera, d, S);
    let g = cam.root.child_mut("camera").unwrap();
    g.prop_mut("target").unwrap().value = V3([960., 560., 0.]);
    g.prop_mut("zoom").unwrap().value = N(2000.);
    g.prop_mut("dof").unwrap().value = N(1.);
    g.prop_mut("focus").unwrap().value = N(2050.);
    g.prop_mut("aperture").unwrap().value = N(60.);
    keys(cam.tr_mut("position"), &[(0., V3([200., 150., -2000.])), (d, V3([1650., 330., -1900.]))], EaseKind::Easy);
    let mut lamp = Layer::new("Lampu kunci", LayerKind::Light, d, S);
    lamp.tr_mut("position").value = V3([1300., -200., -1100.]);
    let g = lamp.root.child_mut("light").unwrap();
    g.prop_mut("intensity").unwrap().value = N(130.);
    let mut amb = Layer::new("Cahaya ruang", LayerKind::Light, d, S);
    let g = amb.root.child_mut("light").unwrap();
    g.prop_mut("type").unwrap().value = N(0.);
    g.prop_mut("intensity").unwrap().value = N(38.);
    c3.layers.splice(0..0, [cam, lamp, amb]);
    let i3 = p.add("Kartu 3D", ItemKind::Comp(c3), None);

    // --- Komposisi utama ---
    let mut m = Comp::new(1920, 1080, 30., d);
    let mut judul = text("Judul", d, "GERAK ITU CERITA", "Anton Regular", 190., [960., 330.]);
    judul.root.child_mut("text").unwrap().prop_mut("tracking").unwrap().value = N(20.);
    apply_preset(&mut judul, "tx_bounce", 0.4, S);
    fx(&mut judul, new_group("fx.shadow", S).with("dist", N(10.)).with("soft", N(26.)));
    judul.motion_blur = true;
    let mut sub = text("Subjudul", d, "Dibuat dengan Bernka Motion", "Poppins Medium", 44., [960., 945.]);
    sub.root.child_mut("text").unwrap().prop_mut("fill").unwrap().value = hex(0xf0d9a8);
    apply_preset(&mut sub, "tx_words", 1.6, S);
    let mut garis = shape("Garis", d, [960., 875.], vec![
        new_group("shape.path", S).with("path", Value::Path(BPath { pts: vec![BPt::corner(-330., 0.), BPt::corner(330., 0.)], closed: false })),
        new_group("shape.wiggle", S).with("size", N(7.)).with("detail", N(18.)).with("speed", N(1.5)),
        new_group("shape.trim", S),
        new_group("shape.stroke", S).with("color", hex(0xff8a4c)).with("width", N(7.)),
    ]);
    garis.root.visit_mut(&mut |q| if q.key == "end" { keys(q, &[(1.4, N(0.)), (2.3, N(100.))], EaseKind::Expo) });
    let mut orbit = shape("Titik orbit", d, [960., 330.], vec![
        new_group("shape.ellipse", S).with("size", V2([16., 16.])).with("position", V2([760., 0.])),
        new_group("shape.fill", S).with("color", hex(0x5fd3b3)),
        new_group("shape.repeater", S).with("copies", N(14.)).with("position", V2([0., 0.])).with("rotation", N(360. / 14.)).with("end_opacity", N(10.)),
    ]);
    orbit.tr_mut("rotation").expr = Some("time * 24".into());
    orbit.tr_mut("opacity").expr = Some("linear(time, 1, 2, 0, 80)".into());
    let mut kartu = Layer::new("Kartu 3D", LayerKind::Item(i3), d, S);
    kartu.tr_mut("anchor").value = V3([960., 540., 0.]);
    let mut api = solid("Percik", d, hex(0x000000));
    api.blend = Blend::Screen;
    fx(&mut api, new_group("fx.particles", S).with("over", N(0.)).with("pos", V2([960., 1100.])).with("area", V2([900., 20.])).with("rate", N(34.)).with("life", N(4.)).with("speed", N(210.)).with("gravity", N(-20.)).with("size1", N(12.)).with("size2", N(3.)).with("turb", N(70.)));
    let mut latar = solid("Latar", d, hex(0x14171b));
    fx(&mut latar, new_group("fx.four", S).with("c1", hex(0x1c2a33)).with("c2", hex(0x4a2a2a)).with("c3", hex(0x10151a)).with("c4", hex(0x7a3b22)));
    fx(&mut latar, new_group("fx.grain", S).with("amount", N(8.)));
    let mut grade = solid("Grading", d, hex(0xffffff));
    grade.adjustment = true;
    fx(&mut grade, new_group("fx.vignette", S).with("amount", N(45.)));
    fx(&mut grade, new_group("fx.glow", S).with("threshold", N(82.)).with("intensity", N(0.35)));
    m.layers = vec![grade, judul, sub, garis, orbit, api, kartu, latar];
    m.markers.push(Marker { t: 1.6, text: "Subjudul".into() });
    m.work = (0., d);
    p.add("Pembuka", ItemKind::Comp(m), None);
    // Komposisi utama di urutan pertama supaya langsung terbuka.
    p.items.rotate_right(1);
    let f = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/pembuka.bmotion");
    std::fs::write(f, p.to_json()).unwrap();
}
