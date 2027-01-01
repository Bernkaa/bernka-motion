//! Jalur GPU harus menghasilkan gambar yang sama dengan CPU. Dilewati bila mesin tidak punya adaptor apa pun.
use bm_core::registry::{self, new_group};
use bm_core::*;
use bm_render::{gpu, Buf, ContentCache, NoMedia, Renderer};

fn z() -> [f64; 2] {
    [320., 180.]
}
fn solid(name: &str, c: [f64; 4], fx: Vec<Group>) -> Layer {
    let mut l = Layer::new(name, LayerKind::Solid, 5., z());
    let s = l.root.child_mut("source").unwrap();
    s.prop_mut("size").unwrap().value = Value::V2(z());
    s.prop_mut("color").unwrap().value = Value::Color(c);
    l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
    l.root.child_mut("effects").unwrap().items = fx.into_iter().map(Node::Group).collect();
    l
}
/// Isi beragam: gradien, tepi tajam, alpha sebagian.
fn busy(fx: Vec<Group>) -> Layer {
    let mut v = vec![new_group("fx.four", z()), new_group("fx.circle", z()).with("radius", Value::Num(55.)).with("over", Value::Num(1.)).with("color", Value::Color([0.95, 0.9, 0.2, 1.]))];
    v.push(new_group("fx.linwipe", z()).with("done", Value::Num(18.)).with("angle", Value::Num(70.)).with("feather", Value::Num(30.)));
    v.extend(fx);
    solid("isi", [0.5, 0.5, 0.5, 1.], v)
}
fn render(layers: Vec<Layer>, more: impl FnOnce(&mut Project, &mut Comp), t: f64) -> Option<(Vec<u8>, Vec<u8>)> {
    let mut p = Project::default();
    let mut c = Comp::new(320, 180, 25., 5.);
    c.layers = layers;
    more(&mut p, &mut c);
    let id = p.add("c", ItemKind::Comp(c), None);
    gpu::force();
    let Some(g) = gpu::shared() else {
        eprintln!("DILEWATI: {}", gpu::status());
        return None;
    };
    let (a, b) = (ContentCache::default(), ContentCache::default());
    let mut r = Renderer::new(&p, &NoMedia, &a);
    let cpu = r.frame_rgba8(id, t, 1., false, true).2;
    r.cache = &b;
    r.gpu = Some(g);
    let got = r.frame_rgba8(id, t, 1., false, true).2;
    assert!(gpu::shared().is_some(), "GPU melaporkan kesalahan");
    Some((cpu, got))
}
/// (rata-rata, bagian piksel yang meleset > 8/255)
fn diff(a: &[u8], b: &[u8]) -> (f64, f64) {
    assert_eq!(a.len(), b.len());
    let d = |i: usize| a[i].abs_diff(b[i]) as f64;
    let n = a.len() as f64;
    ((0..a.len()).map(d).sum::<f64>() / n, (0..a.len()).filter(|i| d(*i) > 8.).count() as f64 / n)
}
fn save(n: &str, a: &[u8]) {
    if let Some(d) = std::env::var_os("SIMPAN") {
        let v: Vec<u8> = a.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let mut f = b"P6 320 180 255\n".to_vec();
        f.extend(v);
        std::fs::write(std::path::Path::new(&d).join(format!("{n}.ppm")), f).unwrap();
    }
}
fn check(n: &str, r: Option<(Vec<u8>, Vec<u8>)>, avg: f64, far: f64, bad: &mut Vec<String>) {
    let Some((a, b)) = r else { return };
    let (m, f) = diff(&a, &b);
    if m > avg || f > far {
        bad.push(format!("{n}: rata {m:.2} meleset {:.2}%", f * 100.));
        save(&format!("{n}_cpu"), &a);
        save(&format!("{n}_gpu"), &b);
    }
}

#[test]
fn every_effect_matches_cpu() {
    let mut bad = vec![];
    for k in gpu::SUPPORTED.iter().chain(gpu::LOOKS).chain(gpu::MORE) {
        for v in 0..3 {
            let mut g = new_group(k, z());
            let spec = registry::all().find(|g| g.kind == *k).unwrap();
            for s in spec.props {
                let p = g.prop_mut(s.key).unwrap();
                match (s.kind, v) {
                    (registry::PKind::Check, 1) => p.value = Value::Num(1. - p.value.num()),
                    (registry::PKind::Choice(o), _) => p.value = Value::Num(((p.value.num() as usize + v) % o.len()) as f64),
                    (registry::PKind::Angle, 2) => p.value = Value::Num(p.value.num() + 37.),
                    (registry::PKind::Percent(lo, hi), 2) => p.value = Value::Num((p.value.num() * 0.6 + 12.).clamp(lo, hi)),
                    (registry::PKind::Num(lo, hi, _), 2) if s.key != "scatter" => p.value = Value::Num((p.value.num() * 1.4 + 0.3).clamp(lo, hi)),
                    (registry::PKind::Point, 2) => { let q = p.value.v2(); p.value = Value::V2([q[0] * 0.8 + 11., q[1] * 0.9 + 7.]) }
                    _ => {}
                }
            }
            // Efek ini memperkuat selisih kecil antara kabur kotak bertumpuk (CPU) dan Gauss murni (GPU).
            let amp = matches!(*k, "fx.zebra" | "fx.bandpass" | "fx.specglow" | "fx.energy");
            if g.prop("done").is_some_and(|p| p.value.num() == 0.) {
                g.prop_mut("done").unwrap().value = Value::Num(40.);
            }
            check(&format!("{k}#{v}"), render(vec![busy(vec![g])], |_, _| (), 0.72), if *k == "fx.lighttrans" { 1.4 } else if amp { 1.5 } else { 0.8 }, if amp || matches!(*k, "fx.bevel" | "fx.lighttrans") { 0.035 } else { 0.012 }, &mut bad);
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

#[test]
fn color_managed_compositing_matches_cpu() {
    let mut bad = vec![];
    for (linear, hdr) in [(true, false), (false, true), (true, true)] {
        for m in [Blend::Normal, Blend::Add, Blend::Screen, Blend::Multiply, Blend::Overlay] {
            let mut a = busy(vec![]);
            a.blend = m;
            a.tr_mut("rotation").value = Value::Num(23.);
            a.tr_mut("opacity").value = Value::Num(70.);
            let mut adj = solid("adj", [1.; 4], vec![new_group("fx.invert", z())]);
            adj.adjustment = true;
            adj.blend = m;
            adj.tr_mut("scale").value = Value::V3([40., 40., 100.]);
            let mut mk = busy(vec![]);
            mk.visible = false;
            let mut c = busy(vec![]);
            c.blend = m;
            c.matte = Some(Matte { layer: mk.id, mode: MatteMode::Luma });
            let b = solid("b", [0.; 4], vec![new_group("fx.ramp", z())]);
            check(&format!("warna {linear} {hdr} {m:?}"), render(vec![adj, c, mk, a, b], |p, _| p.color = ColorSettings { linear, hdr, view: 1, exposure: -0.5, ..Default::default() }, 0.), 0.8, 0.012, &mut bad);
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
#[test]
fn compositing_matches_cpu() {
    let mut bad = vec![];
    for (m, n) in Blend::ALL {
        if *m == Blend::Dissolve { continue }
        let mut a = busy(vec![]);
        a.blend = *m;
        a.tr_mut("rotation").value = Value::Num(23.);
        a.tr_mut("scale").value = Value::V3([70., 85., 100.]);
        a.tr_mut("opacity").value = Value::Num(80.);
        let b = solid("b", [0.; 4], vec![new_group("fx.ramp", z())]);
        check(&format!("blend {n}"), render(vec![a, b], |_, _| (), 0.), 0.6, 0.01, &mut bad);
    }
    // Matte, mask, penyesuaian, nested, motion blur, dan 3D dengan cahaya.
    for (i, md) in [MatteMode::Alpha, MatteMode::AlphaInv, MatteMode::Luma, MatteMode::LumaInv].into_iter().enumerate() {
        let mut m = busy(vec![]);
        m.visible = false;
        m.tr_mut("scale").value = Value::V3([50., 50., 100.]);
        let mut a = busy(vec![new_group("fx.invert", z())]);
        a.matte = Some(Matte { layer: m.id, mode: md });
        check(&format!("matte {i}"), render(vec![a, m, solid("b", [0.1, 0.2, 0.3, 1.], vec![])], |_, _| (), 0.), 0.6, 0.01, &mut bad);
    }
    let mut a = busy(vec![new_group("fx.glow", z())]);
    let mk = new_group("mask", z()).with("path", Value::Path(BPath::ellipse(150., 80., 90., 50.))).with("feather", Value::Num(14.));
    a.root.child_mut("masks").unwrap().items.push(Node::Group(mk));
    let mut adj = solid("adj", [1.; 4], vec![new_group("fx.gaussian", z()), new_group("fx.median", z()), new_group("fx.hue", z()).with("hue", Value::Num(80.))]);
    adj.adjustment = true;
    adj.tr_mut("scale").value = Value::V3([60., 60., 100.]);
    adj.tr_mut("opacity").value = Value::Num(70.);
    check("mask + adjustment", render(vec![adj, a, solid("b", [0.1, 0.2, 0.3, 1.], vec![new_group("fx.grain", z())])], |_, _| (), 0.), 0.6, 0.01, &mut bad);
    let mut mv = busy(vec![]);
    mv.motion_blur = true;
    let p = mv.tr_mut("position");
    p.set_key(0., Value::V3([0., 90., 0.]));
    p.set_key(1., Value::V3([900., 60., 0.]));
    check("motion blur", render(vec![mv], |_, _| (), 0.2), 0.6, 0.01, &mut bad);
    let mut three = vec![];
    for i in 0..3 {
        let mut l = busy(vec![]);
        l.three_d = true;
        l.tr_mut("position").value = Value::V3([90. + 70. * i as f64, 90., 40. * i as f64 - 30.]);
        l.tr_mut("rotation_y").value = Value::Num(35. - 20. * i as f64);
        three.push(l);
    }
    for (k, pos) in [(1., [40., -60., -200.]), (2., [280., -40., -260.]), (0., [0.; 3]), (3., [0., -100., -100.])] {
        let mut l = Layer::new("lampu", LayerKind::Light, 5., z());
        l.tr_mut("position").value = Value::V3(pos);
        let g = l.root.child_mut("light").unwrap();
        g.prop_mut("type").unwrap().value = Value::Num(k);
        g.prop_mut("intensity").unwrap().value = Value::Num(45.);
        g.prop_mut("target").unwrap().value = Value::V3([160., 90., 0.]);
        three.push(l);
    }
    check("3D + cahaya", render(three.clone(), |_, _| (), 0.), 0.6, 0.01, &mut bad);
    let mut cross = three.clone();
    for (i, l) in cross.iter_mut().enumerate() {
        if let Some(g) = l.root.child_mut("light") {
            g.prop_mut("shadows").unwrap().value = Value::Num(1.);
            g.prop_mut("diffusion").unwrap().value = Value::Num(20.);
        }
        if l.three_d {
            l.root.child_mut("material").unwrap().prop_mut("cast").unwrap().value = Value::Num(1.);
            l.tr_mut("rotation_y").value = Value::Num(35. - 70. * (i % 2) as f64);
        }
    }
    check("bayangan dan berpotongan", render(cross, |_, _| (), 0.), 0.6, 0.01, &mut bad);
    let nest = |p: &mut Project, c: &mut Comp| {
        let mut n = Comp::new(320, 180, 25., 5.);
        n.layers = std::mem::take(&mut c.layers);
        let id = p.add("dalam", ItemKind::Comp(n), None);
        let mut l = Layer::new("dalam", LayerKind::Item(id), 5., z());
        l.tr_mut("scale").value = Value::V3([45., 45., 100.]);
        c.layers = vec![l];
    };
    check("nested diperkecil", render(three, nest, 0.), 0.6, 0.01, &mut bad);
    let mut t = Layer::new("teks", LayerKind::Text, 5., z());
    t.root.child_mut("effects").unwrap().items = vec![Node::Group(new_group("fx.shadow", z())), Node::Group(new_group("fx.outline", z())), Node::Group(new_group("fx.glow", z()))];
    check("teks dengan efek campuran", render(vec![t, solid("b", [0.3, 0.1, 0.2, 1.], vec![])], |_, _| (), 0.), 0.6, 0.01, &mut bad);
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
#[test]
fn small_buffers_do_not_crash() {
    let mut l = solid("s", [1.; 4], vec![new_group("fx.glow", z()), new_group("fx.gaussian", z()).with("radius", Value::Num(400.))]);
    l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2([1., 3.]);
    let r = render(vec![l], |_, _| (), 0.);
    let _: Option<Buf> = r.map(|_| Buf::new(1, 1, 1.));
}

#[test]
fn flagship_options_match_cpu() {
    let mut bad = vec![];
    let n = Value::Num;
    let with = |k: &str, v: &[(&str, f64)]| { let mut g = new_group(k, z()); for (a, b) in v { g.prop_mut(a).unwrap_or_else(|| panic!("{k}.{a}")).value = n(*b) } g };
    for shape in 0..6 {
        for blend in 0..2 {
            let g = with("fx.emitter", &[("shape", shape as f64), ("blend", blend as f64), ("size", if shape == 5 { 60. } else { 9. }), ("speed", 130.), ("gravity", 80.), ("trail", if shape == 1 { 0.3 } else { 0. }), ("spin", 90.), ("shutter", if shape == 2 { 0. } else { 180. })]);
            check(&format!("partikel {shape} {blend}"), render(vec![busy(vec![g])], |_, _| (), 1.4), 0.8, 0.015, &mut bad);
        }
    }
    let mut tex = busy(vec![]);
    tex.visible = false;
    let g = with("fx.emitter", &[("shape", 6.), ("sprite", tex.id as f64), ("size", 40.), ("speed", 130.), ("spin", 90.), ("tint", 1.), ("blend", 1.)]);
    check("partikel sprite", render(vec![busy(vec![g]), tex], |_, _| (), 1.4), 0.8, 0.015, &mut bad);
    let mut g = with("fx.flares", &[("dirt", 80.)]);
    for k in bm_core::studio::FLARE.iter().filter(|k| **k != "flare.image") { g.items.push(Node::Group(new_group(k, z()))) }
    check("semua elemen flare", render(vec![busy(vec![g])], |_, _| (), 0.5), 0.8, 0.012, &mut bad);
    let g = with("fx.film", &[("diffusion", 60.), ("streak", 60.), ("leak", 60.), ("edge", 80.), ("chroma", 70.), ("exposure", 0.4), ("contrast", 20.), ("saturation", 30.)]);
    check("film lengkap", render(vec![busy(vec![g])], |_, _| (), 0.5), 0.9, 0.012, &mut bad);
    for ty in 0..4 { for d in [20., 45., 80.] { check(&format!("transisi {ty} {d}"), render(vec![busy(vec![with("fx.lighttrans", &[("type", ty as f64), ("done", d)])])], |_, _| (), 0.5), if ty == 1 { 1.4 } else { 0.8 }, if ty == 1 { 0.035 } else { 0.012 }, &mut bad) } }
    // Effect Stack: penuh (dibuka di GPU) dan sebagian (dicampur di CPU).
    for m in [100., 60.] {
        let mut g = with("fx.stack", &[("mix", m)]);
        g.items.extend(bm_core::studio::recipe(2, z()));
        check(&format!("stack {m}"), render(vec![busy(vec![g])], |_, _| (), 0.5), 0.9, 0.015, &mut bad);
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

fn mesh(shape: f64, size: f64, set: &[(&str, f64)]) -> Layer {
    let mut l = Layer::new("m", LayerKind::Mesh, 5., z());
    l.three_d = true;
    let g = l.root.child_mut("mesh").unwrap();
    g.prop_mut("size").unwrap().value = Value::V3([size; 3]);
    g.prop_mut("shape").unwrap().value = Value::Num(shape);
    for (k, v) in set { g.prop_mut(k).unwrap_or_else(|| panic!("{k}")).value = Value::Num(*v) }
    l.tr_mut("anchor").value = Value::V3([size / 2., size / 2., 0.]);
    l.tr_mut("position").value = Value::V3([160., 90., 0.]);
    l.tr_mut("orientation").value = Value::V3([-25., 35., 0.]);
    l
}
#[test]
fn solid_objects_match_cpu() {
    let mut bad = vec![];
    let n = Value::Num;
    let fx = |l: &mut Layer, k: &str, v: &[(&str, f64)]| { let mut g = new_group(k, z()); for (a, b) in v { g.prop_mut(a).unwrap_or_else(|| panic!("{k}.{a}")).value = n(*b) } l.root.child_mut("effects").unwrap().items.push(Node::Group(g)) };
    let pic = || { let mut l = busy(vec![]); l.visible = false; l };
    for shape in 0..6 { check(&format!("bentuk {shape}"), render(vec![mesh(shape as f64, 110., &[("metal", 60.), ("rough", 20.)])], |_, _| (), 0.), 0.8, 0.01, &mut bad) }
    let mut a = mesh(1., 110., &[("metal", 0.)]);
    fx(&mut a, "fx.ao", &[("radius", 60.), ("samples", 16.)]);
    fx(&mut a, "fx.replicate", &[("nx", 3.), ("ny", 2.), ("scale", 40.)]);
    a.root.child_mut("effects").unwrap().child_mut("fx.replicate").unwrap().prop_mut("spacing").unwrap().value = Value::V3([48.; 3]);
    check("ambient occlusion", render(vec![a], |_, _| (), 0.), 0.8, 0.012, &mut bad);
    let e = pic();
    let mut b = mesh(0., 130., &[("metal", 100.), ("rough", 25.)]);
    fx(&mut b, "fx.environ", &[("layer", e.id as f64), ("rotate", 40.)]);
    check("lingkungan", render(vec![b, e], |_, _| (), 0.), 0.8, 0.012, &mut bad);
    let e = solid("tex", [0.2, 0.5, 0.9, 1.], vec![new_group("fx.grid", z()), new_group("fx.four", z())]);
    let mut e = e;
    e.visible = false;
    let t = mesh(1., 120., &[("texture", e.id as f64)]);
    check("tekstur", render(vec![t, e], |_, _| (), 0.), 0.9, 0.015, &mut bad);
    for soft in [0., 14.] {
        let mut s = mesh(0., 60., &[]);
        s.tr_mut("position").value = Value::V3([130., 60., -60.]);
        let mut f = mesh(1., 150., &[]);
        f.tr_mut("orientation").value = Value::V3([0., 0., 0.]);
        for l in [&mut s, &mut f] { if let Some(p) = l.root.child_mut("material").and_then(|m| m.prop_mut("cast")) { p.value = n(1.) } }
        let mut li = Layer::new("l", LayerKind::Light, 5., z());
        li.tr_mut("position").value = Value::V3([60., -60., -300.]);
        let g = li.root.child_mut("light").unwrap();
        for (k, v) in [("type", 1.), ("shadows", 1.), ("diffusion", soft)] { if let Some(p) = g.prop_mut(k) { p.value = n(v) } }
        let mut am = Layer::new("a", LayerKind::Light, 5., z());
        for (k, v) in [("type", 0.), ("intensity", 30.)] { if let Some(p) = am.root.child_mut("light").unwrap().prop_mut(k) { p.value = n(v) } }
        check(&format!("bayangan {soft}"), render(vec![li, am, s, f], |_, _| (), 0.), 0.9, 0.02, &mut bad);
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}
