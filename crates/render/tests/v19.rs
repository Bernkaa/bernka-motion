//! Kendali efek yang dilengkapi di versi 1.9.
use bm_core::*;
use bm_render::{Audio, Buf, Media, Renderer};
use std::sync::Arc;
struct S;
impl Media for S {
    fn frame(&self, _: &Footage, _: f64) -> Option<Arc<Buf>> {
        Some(Arc::new(Buf::new(240, 160, 1.).gen(|x, y| [x / 240., y / 160., ((x / 20.) as i32 + (y / 20.) as i32).rem_euclid(2) as f32, 1.])))
    }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
}
fn shot(kind: &str, v: &[(&str, Value)]) -> Buf { shot_at(kind, v, 100.) }
fn shot_at(kind: &str, v: &[(&str, Value)], scale: f64) -> Buf {
    let mut p = Project::default();
    let f = p.add("x", ItemKind::Footage(Footage { path: "v".into(), kind: FootageKind::Image, w: 240, h: 160, fps: 25., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
    let mut c = Comp::new(240, 160, 25., 4.);
    let mut l = Layer::new("x", LayerKind::Item(f), 4., [240., 160.]);
    l.tr_mut("anchor").value = Value::V3([120., 80., 0.]);
    l.tr_mut("scale").value = Value::V3([scale, scale, 100.]);
    let mut g = new_group(kind, [240., 160.]);
    for (k, v) in v { g.prop_mut(k).unwrap_or_else(|| panic!("{kind}.{k}")).value = v.clone() }
    l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    let cc = Default::default();
    Renderer::new(&p, &S, &cc).frame(id, 1., 1., false)
}
fn diff(a: &Buf, b: &Buf) -> f32 { assert_eq!((a.w, a.h), (b.w, b.h)); a.px.iter().zip(&b.px).map(|(a, b)| (0..4).map(|i| (a[i] - b[i]).abs()).sum::<f32>()).sum::<f32>() / a.px.len() as f32 }
/// Mengubah kendali baru sedikit saja tidak boleh membuat gambarnya melompat dari hasil lama.
#[test]
fn jalur_lengkap_menyambung_dengan_yang_lama() {
    let n = Value::Num;
    for (k, base, v) in [
        ("fx.ripple", vec![], ("phase", n(0.01))), ("fx.tile", vec![("tw", n(50.)), ("th", n(50.))], ("phase", n(0.001))), ("fx.kaleido", vec![], ("size", n(100.001))), ("fx.iris", vec![], ("inner", n(51.))), ("fx.iris", vec![("points", n(6.))], ("inner", n(51.))),
        ("fx.optics", vec![], ("reverse", n(0.))), ("fx.cylinder", vec![], ("roll", n(0.001))), ("fx.cylinder", vec![("tilt", n(20.)), ("rotate", n(40.))], ("roll", n(0.001))), ("fx.globe", vec![("rx", n(20.))], ("rough", n(21.))), ("fx.fill", vec![], ("hf", n(1.))), ("fx.roughen", vec![("border", n(30.))], ("influence", n(1.0001))), ("fx.cells", vec![], ("offset", Value::V2([0.001, 0.]))),
    ] {
        let a = shot(k, &base);
        let mut w = base.clone();
        w.push(v.clone());
        let d = diff(&a, &shot(k, &w));
        // Iris bertitik memakai bintang penuh tanpa Inner Radius, sama dengan segi banyak lama.
        assert!(d < 0.02, "{k} {v:?}: {d}");
    }
}
#[test]
fn efek_punya_sifat_yang_dijanjikan() {
    let n = Value::Num;
    let at = |b: &Buf, x: usize, y: usize| b.px[y * b.w + x];
    // Distorsi lalu kebalikannya mengembalikan gambar.
    let a = shot("fx.optics", &[("amount", n(0.))]);
    let (q, r) = (shot("fx.optics", &[("amount", n(20.))]), shot("fx.optics", &[("amount", n(20.)), ("reverse", n(1.))]));
    assert!(at(&q, 180, 80)[0] > at(&a, 180, 80)[0] && at(&r, 180, 80)[0] < at(&a, 180, 80)[0]);
    // Optimal Pixels tidak menyisakan sudut kosong.
    assert!(at(&shot("fx.optics", &[("amount", n(60.))]), 2, 2)[3] < 0.1 && at(&shot("fx.optics", &[("amount", n(60.)), ("optimal", n(1.))]), 2, 2)[3] > 0.9);
    // Preserve Luminosity: terang tiap piksel tetap.
    let l = |p: [f32; 4]| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2];
    let b = shot("fx.balance", &[("mr", n(80.)), ("sb", n(-50.)), ("keep", n(1.))]);
    let worst = a.px.iter().zip(&b.px).map(|(a, b)| (l(*a) - l(*b)).abs()).fold(0., f32::max);
    assert!(worst < 0.01 && diff(&a, &b) > 0.02, "{worst}");
    // Sharp Colors memakai warna yang benar-benar ada di gambar.
    let m = shot("fx.mosaic", &[("h", n(6.)), ("v", n(4.)), ("sharp", n(1.))]);
    assert!(m.px.iter().all(|p| p[2] < 0.01 || p[2] > 0.99));
    for k in ["fx.repetile", "fx.glasswipe"] { assert!(shot(k, &[]).px.iter().flatten().all(|v| v.is_finite())) }
    assert!(diff(&a, &shot("fx.glasswipe", &[("done", n(0.))])) < 1e-4);
}
#[test]
fn isi_boleh_keluar_dari_layer() {
    let n = Value::Num;
    // Layer 50% di tengah: bagian luarnya kosong sebelum efek.
    let luar = |b: &Buf| b.px.iter().enumerate().filter(|(i, p)| { let (x, y) = (i % b.w, i / b.w); !(58..182).contains(&x) | !(38..122).contains(&y) && p[3] > 0.5 && p[3] > 0.5 } ).filter(|q| q.1[3] > 0.5).count();
    assert_eq!(luar(&shot_at("fx.optics", &[("amount", n(-50.))], 50.)), 0);
    assert!(luar(&shot_at("fx.optics", &[("amount", n(-50.)), ("resize", n(3.))], 50.)) > 2000);
    for t in 0..9 { assert!(luar(&shot_at("fx.repetile", &[("tiling", n(t as f64))], 50.)) > 20000, "{t}") }
}
