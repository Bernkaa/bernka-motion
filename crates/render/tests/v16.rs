//! Fitur 1.6: letak kursor teks, kotak teks, mode mask baru.
use bm_core::eval::Params;
use bm_core::*;
use bm_render::text::carets;
fn teks(s: &str, set: &[(&str, f64)]) -> (Project, u64, u64) {
    let mut p = Project::default();
    let mut c = Comp::new(640, 360, 25., 2.);
    let mut l = Layer::new("t", LayerKind::Text, 2., [640., 360.]);
    let g = l.root.child_mut("text").unwrap();
    g.prop_mut("text").unwrap().value = Value::Text(s.into());
    g.prop_mut("size").unwrap().value = Value::Num(40.);
    for (k, v) in set { g.prop_mut(k).unwrap().value = Value::Num(*v) }
    let id = l.id;
    c.layers.push(l);
    let c = p.add("c", ItemKind::Comp(c), None);
    (p, c, id)
}
fn letak(s: &str, set: &[(&str, f64)]) -> Vec<bm_render::text::Caret> {
    let (p, c, l) = teks(s, set);
    let c = p.comp(c).unwrap();
    let l = c.layer(l).unwrap();
    carets(&Params { proj: &p, comp: c, layer: l, group: l.root.child("text").unwrap(), t: 0. })
}
#[test]
fn kursor_ada_di_setiap_huruf() {
    let v = letak("ab\n\ncd", &[("align", 0.)]);
    assert_eq!(v.len(), 7);
    assert_eq!(v.iter().map(|c| c.line).collect::<Vec<_>>(), [0, 0, 0, 1, 2, 2, 2]);
    assert!(v[0].p[0] == 0. && v[1].p[0] > 5. && v[2].p[0] > v[1].p[0] && v[3].p[0] == 0. && v[4].p[0] == 0.);
    assert_eq!(letak("", &[]).len(), 1);
    // Rata kanan berakhir di titik teks; teks tegak berjalan ke bawah.
    assert!(letak("abc", &[("align", 2.)])[3].p[0].abs() < 0.5);
    let t = letak("abc", &[("align", 0.), ("orient", 1.)]);
    assert!(t[2].p[1] > t[1].p[1] && t[2].p[0].abs() < 0.01);
    // Kata terlipat pindah ke baris berikutnya.
    let w = letak("satu dua tiga", &[("align", 0.), ("wrap", 120.)]);
    assert!(w[13].line >= 1 && w[5].p[0] == 0.);
}
#[test]
fn baris_di_luar_kotak_tidak_tampak() {
    let luas = |h: f64| { let (p, c, _) = teks("aa aa aa aa aa", &[("align", 0.), ("wrap", 60.), ("box_h", h)]); let cc = Default::default(); bm_render::Renderer::new(&p, &bm_render::NoMedia, &cc).frame(c, 0., 1., false).px.iter().map(|p| p[3]).sum::<f32>() };
    let (a, b) = (luas(0.), luas(90.));
    assert!(b > 10. && b < a * 0.6, "{a} {b}");
}
#[test]
fn mask_lighten_dan_darken() {
    let isi = |mode: f64| {
        let mut p = Project::default();
        let mut c = Comp::new(100, 100, 25., 1.);
        let mut l = Layer::new("s", LayerKind::Solid, 1., [100., 100.]);
        let m = l.root.child_mut("masks").unwrap();
        for (x, o, k) in [(0., 50., 0.), (0., 80., mode)] { m.items.push(Node::Group(new_group("mask", [100., 100.]).with("path", Value::Path(BPath::rect(x, 0., 100., 100.))).with("opacity", Value::Num(o)).with("mode", Value::Num(k)))) }
        c.layers.push(l);
        let id = p.add("c", ItemKind::Comp(c), None);
        let cc = Default::default();
        bm_render::Renderer::new(&p, &bm_render::NoMedia, &cc).frame(id, 0., 1., false).px[5050][3]
    };
    assert!((isi(5.) - 0.8).abs() < 0.01 && (isi(6.) - 0.5).abs() < 0.01 && (isi(0.) - 0.9).abs() < 0.01);
}
fn gambar(p: &Project, c: u64, t: f64) -> Vec<[f32; 4]> { let cc = Default::default(); bm_render::Renderer::new(p, &bm_render::NoMedia, &cc).frame(c, t, 1., false).px }
#[test]
fn precompose_tidak_mengubah_gambar() {
    let buat = || {
        let mut p = Project::default();
        let mut c = Comp::new(160, 90, 25., 4.);
        let mut l = Layer::new("s", LayerKind::Solid, 4., [160., 90.]);
        l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2([60., 40.]);
        l.tr_mut("anchor").value = Value::V3([30., 20., 0.]);
        let q = l.tr_mut("position");
        q.set_key(0., Value::V3([40., 45., 0.]));
        q.set_key(3., Value::V3([120., 45., 0.]));
        (l.tin, l.tout) = (1., 3.);
        l.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.gaussian", [60., 40.])));
        let id = l.id;
        c.layers.push(l);
        let c = p.add("c", ItemKind::Comp(c), None);
        (p, c, id)
    };
    let (p0, c, id) = buat();
    let sama = |p: &Project| for t in [0.5, 1., 2., 2.9, 3.2] { let e = gambar(&p0, c, t).iter().zip(gambar(p, c, t)).map(|(a, b)| (0..4).map(|k| (a[k] - b[k]).abs()).fold(0., f32::max)).fold(0., f32::max); assert!(e < 0.02, "t {t}: {e}") };
    let mut p = p0.clone();
    let n = ops::precompose_leave(&mut p, c, id, "isi").unwrap();
    assert_eq!((p.comp(n).unwrap().w, p.comp(n).unwrap().h), (60, 40));
    assert!(p.comp(c).unwrap().layer(id).unwrap().effects().count() == 1 && p.comp(n).unwrap().layers[0].effects().count() == 0);
    sama(&p);
    let mut p = p0.clone();
    let (n, l) = ops::precompose(&mut p, c, &[id], "isi").unwrap();
    ops::precomp_span(&mut p, c, n, l);
    assert_eq!(p.comp(n).unwrap().dur, 2.);
    sama(&p);
    // Mengganti isi layer mempertahankan animasi dan menaruh jangkar di tengah isi baru.
    let mut p = p0.clone();
    let k = p.add("lain", ItemKind::Comp(Comp::new(20, 10, 25., 2.)), None);
    assert!(ops::replace_source(&mut p, c, id, k) && !ops::replace_source(&mut p, c, id, c));
    let l = p.comp(c).unwrap().layer(id).unwrap();
    assert!(l.tr("anchor").value.v3() == [10., 5., 0.] && l.tr("position").keys.len() == 2 && l.effects().count() == 1);
}
/// Tiap kendali baru pada animator, selector, shape, dan opsi path benar-benar mengubah gambar.
#[test]
fn kendali_teks_dan_shape_berpengaruh() {
    let n = |v: f64| Value::Num(v);
    let see = |l: Layer| { let mut p = Project::default(); let mut c = Comp::new(640, 360, 25., 2.); let mut l = l; l.tr_mut("position").value = Value::V3([320., 180., 0.]); c.layers.push(l); let id = p.add("c", ItemKind::Comp(c), None); gambar(&p, id, 0.6) };
    let beda = |a: &[[f32; 4]], b: &[[f32; 4]]| a.iter().zip(b).map(|(a, b)| (0..4).map(|i| (a[i] - b[i]).abs()).sum::<f32>()).sum::<f32>() / a.len() as f32;
    let mut bad = vec![];
    let coba = |bad: &mut Vec<String>, kind: &str, from: &str, base: &dyn Fn(&str) -> Vec<(&'static str, Value)>, build: &dyn Fn(Group) -> Layer| {
        for q in group_spec(kind).unwrap().props.iter().skip_while(|q| q.key != from) {
            let make = |extra: Option<Value>| { let mut g = new_group(kind, [640., 360.]); for (k, v) in base(q.key) { g.prop_mut(k).unwrap().value = v } if let Some(v) = extra { g.prop_mut(q.key).unwrap().value = v } g };
            let now = make(None).prop(q.key).unwrap().value.clone();
            let v = match (&q.kind, &now) {
                (PKind::Num(a, z, _) | PKind::Percent(a, z), v) => { let d = (z - a).min(120.) * 0.4; n(if v.num() + d <= *z { v.num() + d } else { v.num() - d }) }
                (PKind::Angle, v) => n(v.num() + 50.), (PKind::Check, v) => n(1. - v.num()), (PKind::Choice(o), v) => n((v.num() + 1.) % o.len() as f64),
                (PKind::Color, _) => Value::Color([0.1, 0.9, 0.3, 1.]), (_, Value::V2(v)) => Value::V2([v[0] + 24., v[1] + 15.]), _ => continue,
            };
            let d = beda(&see(build(make(None))), &see(build(make(Some(v.clone())))));
            // Nilai tetap tidak bergantung pada pembagian unitnya; ekspresinya diuji di tempat lain.
            if (kind, q.key) == ("sel.expr", "based") { continue }
            if d < 1e-4 || !d.is_finite() { bad.push(format!("{kind}.{} = {v:?}: {d}", q.key)) }
        }
    };
    let teks = |f: &dyn Fn(&mut Group)| { let mut l = Layer::new("t", LayerKind::Text, 2., [640., 360.]); let g = l.root.child_mut("text").unwrap(); g.prop_mut("text").unwrap().value = Value::Text("Halo Dunia\nBaris dua".into()); g.prop_mut("size").unwrap().value = n(70.); f(&mut l.root); l };
    // Animator dasar memilih sebagian huruf supaya selector terlihat.
    let adasar = |k: &str| { let mut v: Vec<(&'static str, Value)> = vec![("position", Value::V2([0., 30.])), ("end", n(45.)), ("shape", n(1.)), ("offset", n(5.))]; match k { "smooth" | "units" => { v[2].1 = n(0.); v.push(("smooth", n(60.))) } "chr_range" => v.extend([("chr_off", n(300.)), ("shape", n(0.))]), "chr_val" => v.push(("shape", n(0.))), "skew_axis" => v.push(("skew", n(40.))), "st_color" => v.extend([("st_on", n(1.)), ("st_width", n(8.))]), "st_on" | "st_op" => v.push(("st_width", n(8.))), "f_hue" | "f_sat" => v.extend([("color_on", n(1.)), ("shape", n(0.))]), "anchor" => v.push(("rotation", n(40.))), _ => {} } if k == "f_sat" || k == "f_bri" { v.push(("color", Value::Color([0.7, 0.4, 0.3, 1.]))); v.push(("color_on", n(1.))) } v };
    coba(&mut bad, "animator", "units", &adasar, &|g| teks(&|r| r.child_mut("animators").unwrap().items.push(Node::Group(g.clone()))));
    for k in ["sel.range", "sel.wiggly", "sel.expr"] {
        let first = group_spec(k).unwrap().props[0].key;
        coba(&mut bad, k, first, &|q| match (k, q) { ("sel.range", "seed") => vec![("end", n(40.)), ("random", n(1.))], ("sel.range", "smooth" | "units") => vec![("end", n(43.)), ("smooth", n(50.))], ("sel.range", "ease_hi" | "ease_lo") => vec![("shape", n(1.)), ("end", n(80.))], ("sel.range", "based" | "random" | "shape" | "mode" | "end") => vec![("end", n(40.))], ("sel.wiggly", _) => vec![("max", n(60.)), ("min", n(-60.))], _ => vec![] },
            &|g| teks(&|r| { let mut a = new_group("animator", [1.; 2]).with("position", Value::V2([0., 30.])).with("amount", n(70.)); a.items.push(Node::Group(g.clone())); r.child_mut("animators").unwrap().items.push(Node::Group(a)) }));
    }
    // Opsi path dan pengelompokan di grup teks.
    let t = |k: &'static str, v: Value, more: &[(&str, Value)]| teks(&|r| { let on = k.starts_with("path"); if on { r.child_mut("masks").unwrap().items.push(Node::Group(new_group("mask", [1.; 2]).with("mode", n(4.)).with("path", Value::Path(BPath { pts: vec![BPt::corner(-280., 60.), BPt::corner(0., -60.), BPt::corner(280., 60.)], closed: false })))) } let mut a = new_group("animator", [1.; 2]).with("rotation", n(25.)); a.prop_mut("scale").unwrap().value = Value::V2([120., 120.]); r.child_mut("animators").unwrap().items.push(Node::Group(a)); let g = r.child_mut("text").unwrap(); g.prop_mut("size").unwrap().value = n(44.); if on { g.prop_mut("on_path").unwrap().value = n(1.) } for (k, v) in more { g.prop_mut(k).unwrap().value = v.clone() } g.prop_mut(k).unwrap().value = v.clone() });
    let tebal = [("stroke_width", n(14.)), ("tracking", n(-120.))];
    for (k, a, b, more) in [("path_rev", n(0.), n(1.), &[][..]), ("path_perp", n(1.), n(0.), &[]), ("path_force", n(0.), n(1.), &[]), ("path_first", n(0.), n(60.), &[]), ("path_last", n(0.), n(-60.), &[]), ("group", n(0.), n(1.), &[]), ("group", n(1.), n(2.), &[]), ("galign", Value::V2([0.; 2]), Value::V2([40., 0.]), &[]), ("fs", n(0.), n(1.), &tebal), ("fs", n(1.), n(2.), &tebal), ("blend", n(0.), n(19.), &tebal)] {
        let d = beda(&see(t(k, a.clone(), more)), &see(t(k, b.clone(), more)));
        if d < 1e-4 { bad.push(format!("text.{k} {a:?} -> {b:?}: {d}")) }
    }
    // Shape.
    let shape = |items: Vec<Group>| { let mut l = Layer::new("s", LayerKind::Shape, 2., [640., 360.]); let c = l.root.child_mut("contents").unwrap(); c.items = items.into_iter().map(Node::Group).collect(); l };
    let rect = || new_group("shape.rect", [1.; 2]);
    let isi = |r: f64| new_group("shape.fill", [1.; 2]).with("color", Value::Color([r, 0.5, 0.2, 1.]));
    let sdasar = |k: &str| { let mut v = vec![("width", n(20.))]; if k.starts_with("dash") || k.starts_with("gap") { v.extend([("dash", n(30.)), ("dash2", n(12.)), ("gap2", n(9.)), ("dash3", n(5.))]) } if k.starts_with("t_") { v.extend([("t_start", n(40.)), ("t_end", n(40.))]) } if k.starts_with("w_") { v.extend([("w_amount", n(50.))]) } v };
    for k in ["shape.stroke", "shape.gstroke"] { coba(&mut bad, k, "dash2", &sdasar, &|g| shape(if g.prop("comp").unwrap().value.num() > 0. || g.prop("dash").unwrap().value.num() == 0. && g.prop("w_amount").unwrap().value.num() == 0. && g.prop("t_start").unwrap().value.num() == 0. { vec![rect(), isi(0.9), g] } else { vec![rect(), g, isi(0.9)] })) }
    for k in ["shape.fill", "shape.gfill"] { coba(&mut bad, k, "blend", &|_| vec![("opacity", n(60.))], &|g| shape(vec![rect(), isi(0.2).with("opacity", n(60.)), g])) }
    coba(&mut bad, "shape.twist", "angle", &|_| vec![], &|g| shape(vec![rect(), g, isi(0.9)]));
    coba(&mut bad, "shape.wigtf", "speed", &|k| if k == "anchor" { vec![("rotation", n(60.))] } else { vec![] }, &|g| shape(vec![rect(), new_group("shape.ellipse", [1.; 2]).with("position", Value::V2([-200., 0.])), g, isi(0.9)]));
    coba(&mut bad, "shape.wiggle", "corr", &|_| vec![("size", n(40.))], &|g| shape(vec![rect(), g, isi(0.9)]));
    coba(&mut bad, "shape.offset", "copies", &|k| if k == "copies" { vec![] } else { vec![("copies", n(3.))] }, &|g| shape(vec![rect(), g, new_group("shape.stroke", [1.; 2])]));
    coba(&mut bad, "shape.repeater", "comp", &|_| vec![("position", Value::V2([40., 20.]))], &|g| shape(vec![rect(), new_group("shape.stroke", [1.; 2]).with("width", n(9.)), isi(0.9), g]));
    coba(&mut bad, "shape.transform", "skew", &|k| if k == "skew_axis" { vec![("skew", n(30.))] } else { vec![("opacity", n(70.))] }, &|g| { let mut r = new_group("shape.group", [1.; 2]); r.items = vec![Node::Group(rect()), Node::Group(isi(0.9)), Node::Group(g)]; shape(vec![r, rect().with("size", Value::V2([500., 90.])), isi(0.3)]) });
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
#[test]
fn iris_kamera_dan_falloff_lampu() {
    let n = |v: f64| Value::Num(v);
    let see = |cam: &[(&str, f64)], lamp: &[(&str, f64)]| {
        let mut p = Project::default();
        let mut c = Comp::new(320, 180, 25., 2.);
        let mut l = Layer::new("s", LayerKind::Solid, 2., [320., 180.]);
        l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2([30., 30.]);
        l.tr_mut("anchor").value = Value::V3([15., 15., 0.]);
        l.three_d = true;
        let mut k = Layer::new("k", LayerKind::Camera, 2., [320., 180.]);
        k.tr_mut("position").value = Value::V3([160., 90., -444.]);
        let g = k.root.child_mut("camera").unwrap();
        for (a, v) in [("zoom", 444.), ("dof", 1.), ("focus", 200.), ("aperture", 60.)].iter().chain(cam) { g.prop_mut(a).unwrap().value = n(*v) }
        g.prop_mut("target").unwrap().value = Value::V3([160., 90., 0.]);
        let mut x = Layer::new("l", LayerKind::Light, 2., [320., 180.]);
        x.tr_mut("position").value = Value::V3([160., 90., -300.]);
        for (a, v) in lamp { x.root.child_mut("light").unwrap().prop_mut(a).unwrap().value = n(*v) }
        c.layers = if lamp.is_empty() { vec![k, l] } else { vec![k, x, l] };
        let id = p.add("c", ItemKind::Comp(c), None);
        gambar(&p, id, 0.)
    };
    let beda = |a: &[[f32; 4]], b: &[[f32; 4]]| a.iter().zip(b).map(|(a, b)| (0..4).map(|i| (a[i] - b[i]).abs()).sum::<f32>()).sum::<f32>() / a.len() as f32;
    let dasar = [("iris", 2.)];
    for v in [("iris", 6.), ("iris_rot", 30.), ("iris_round", 100.), ("iris_aspect", 2.), ("iris_fringe", 300.)] { assert!(beda(&see(&dasar, &[]), &see(&[dasar[0], v], &[])) > 1e-3, "{v:?}") }
    let terang = [("iris", 5.), ("hl_gain", 100.), ("hl_th", 100.)];
    assert!(beda(&see(&[("iris", 5.)], &[]), &see(&terang, &[])) > 1e-3);
    let jumlah = |v: Vec<[f32; 4]>| v.iter().map(|p| p[0]).sum::<f32>();
    let off = |t: f64, r: f64| jumlah(see(&[], &[("falloff", t), ("f_radius", r), ("f_dist", 200.)]));
    assert!((off(0., 50.) - off(1., 400.)).abs() < 1. && off(1., 200.) < off(0., 50.) * 0.7 && off(2., 150.) < off(0., 50.) * 0.35 && off(2., 150.) > 0.);
}
