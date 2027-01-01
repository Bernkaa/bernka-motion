//! Merender ragam teks ke berkas mentah untuk membandingkan dua versi mesin teks: `teks_uji folder`.
use bm_core::*;
fn main() {
    let dir = std::env::args().nth(1).expect("folder");
    std::fs::create_dir_all(&dir).unwrap();
    let n = Value::Num;
    let t = |s: &str| Value::Text(s.into());
    let long = "Motion graphics yang rapi butuh jarak huruf, baris, dan paragraf yang pas di mata penonton.\nBaris baru: AVATAR To Wa fi.";
    let v: Vec<Vec<(&str, Value)>> = vec![
        vec![("text", t("Halo Dunia"))], vec![("text", t(long)), ("size", n(40.)), ("wrap", n(500.)), ("align", n(0.))], vec![("text", t(long)), ("size", n(40.)), ("wrap", n(500.)), ("align", n(1.)), ("tracking", n(80.))],
        vec![("text", t(long)), ("size", n(30.)), ("align", n(2.)), ("case", n(1.))], vec![("text", t("Kotak\nDua")), ("box_on", n(1.)), ("stroke_width", n(4.))], vec![("text", t("Ketik perlahan")), ("reveal", n(50.)), ("cursor", n(1.)), ("scramble", n(4.))],
        vec![("text", t("naïve ß İ")), ("case", n(1.)), ("baseline", n(10.))], vec![("text", t("abc def")), ("case", n(2.)), ("font", t("Anton Regular"))],
    ];
    for (i, p) in v.iter().enumerate() {
        for anim in [false, true] {
            let mut pr = Project::default();
            let mut c = Comp::new(960, 540, 25., 4.);
            let mut l = Layer::new("t", LayerKind::Text, 4., [960., 540.]);
            l.tr_mut("position").value = Value::V3([480., 200., 0.]);
            for (k, x) in p { l.root.child_mut("text").unwrap().prop_mut(k).unwrap().value = x.clone() }
            if anim { let g = new_group("animator", [1., 1.]).with("position", Value::V2([0., 40.])).with("rotation", n(20.)).with("tracking", n(100.)).with("shape", n(1.)); l.root.child_mut("animators").unwrap().items.push(Node::Group(g)) }
            c.layers.push(l);
            let id = pr.add("c", ItemKind::Comp(c), None);
            let cc = Default::default();
            let b = bm_render::Renderer::new(&pr, &bm_render::NoMedia, &cc).frame(id, 1., 1., false);
            std::fs::write(format!("{dir}/{i}_{anim}.raw"), b.to_rgba8()).unwrap();
        }
    }
}
