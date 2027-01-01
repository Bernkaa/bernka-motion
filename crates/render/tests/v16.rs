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
