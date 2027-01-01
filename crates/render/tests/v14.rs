//! Uji 1.4: efek klasik, efek suara, dan pratinjau yang bertahan saat hal yang tidak tampak diubah.
use bm_core::*;
use bm_render::{Audio, Buf, Media, NoMedia, Renderer};
use std::sync::Arc;
const S: [f64; 2] = [160., 90.];

fn solid(c: [f64; 4]) -> Layer {
    let mut l = Layer::new("a", LayerKind::Solid, 4., S);
    l.tr_mut("anchor").value = Value::V3([S[0] / 2., S[1] / 2., 0.]);
    let g = l.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2(S);
    g.prop_mut("color").unwrap().value = Value::Color(c);
    l
}
fn draw(l: Vec<Layer>) -> Buf {
    let mut p = Project::default();
    let mut c = Comp::new(S[0] as u32, S[1] as u32, 25., 4.);
    c.layers = l;
    let id = p.add("c", ItemKind::Comp(c), None);
    let cc = Default::default();
    Renderer::new(&p, &NoMedia, &cc).frame(id, 1., 1., false)
}
fn with(c: [f64; 4], kind: &str, v: &[(&str, f64)]) -> Layer {
    let mut l = solid(c);
    let mut g = new_group(kind, S);
    for (k, x) in v { g.prop_mut(k).unwrap_or_else(|| panic!("{kind}.{k}")).value = Value::Num(*x) }
    l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
    l
}
fn mid(b: &Buf) -> [f32; 4] { b.px[b.h / 2 * b.w + b.w / 2] }
fn near(a: [f32; 4], b: [f32; 4]) -> bool { a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.012) }

#[test]
fn nilai_yang_bisa_dihitung() {
    let c = [0.8, 0.4, 0.2, 1.];
    for (k, v, w) in [
        ("fx.arith", vec![("op", 3.), ("r", 51.), ("g", 51.), ("b", 51.)], [1., 0.6, 0.4, 1.]),
        ("fx.shiftch", vec![("r", 2.), ("g", 0.), ("b", 1.)], [0.2, 0.8, 0.4, 1.]),
        ("fx.chcombine", vec![("mode", 5.)], [0.8, 0.8, 0.8, 1.]),
        ("fx.threshrgb", vec![], [1., 0., 0., 1.]),
        ("fx.coloroffset", vec![("r", 180.)], [0.3, 0.4, 0.2, 1.]),
        ("fx.levelsind", vec![("g_ow", 0.)], [0.8, 0., 0.2, 1.]),
        ("fx.solidcomp", vec![("source", 0.)], [0.1, 0.12, 0.16, 1.]),
        ("fx.hdrcomp", vec![("gain", 2.)], [0.4, 0.2, 0.1, 1.]),
        ("fx.leavecolor", vec![("match", 0.), ("tol", 1.), ("soft", 1.)], [0.47, 0.47, 0.47, 1.]),
        ("fx.extract", vec![("black", 200.)], [0., 0., 0., 0.]),
    ] {
        let r = mid(&draw(vec![with(c, k, &v)]));
        assert!(near(r, w), "{k}: {r:?}, seharusnya {w:?}");
    }
}
/// Transisi: 0% tidak mengubah apa pun, 100% mengosongkan layer, dan di tengah-tengah sebagian hilang.
#[test]
fn transisi_mulai_dan_selesai_tuntas() {
    for k in ["gridwipe", "jaws", "lightwipe", "linesweep", "radscale", "scalewipe", "twister"] {
        let k = format!("fx.{k}");
        let sum = |v: f64| draw(vec![with([1.; 4], &k, &[("complete", v)])]).px.iter().map(|q| q[3] as f64).sum::<f64>() / (S[0] * S[1]);
        let (a, m, z) = (sum(0.), sum(50.), sum(100.));
        assert!(a > 0.995, "{k} awal {a}");
        assert!(z < 0.01, "{k} akhir {z}");
        assert!(m > 0.05 && m < 0.95, "{k} tengah {m}");
    }
}
#[test]
fn minimax_melebarkan_dan_menyempitkan() {
    let f = |op: f64| { let mut l = with([1.; 4], "fx.minimax", &[("op", op), ("radius", 5.), ("ch", 1.)]); l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2([40., 30.]); l.tr_mut("anchor").value = Value::V3([20., 15., 0.]); draw(vec![l]).px.iter().map(|q| q[3]).sum::<f32>() };
    assert!((f(1.) - 50. * 40.).abs() < 2., "melebar {}", f(1.));
    assert!((f(3.) - 40. * 30.).abs() < 2., "lebar lalu sempit kembali semula {}", f(3.));
}
#[test]
fn angka_dan_timecode_tergambar() {
    for k in ["fx.numbers", "fx.timecode"] {
        let b = draw(vec![with([0., 0., 0., 1.], k, &[("size", 20.)])]);
        assert!(b.px.iter().filter(|q| q[0] > 0.8).count() > 15, "{k}");
    }
}

struct Sine;
impl Media for Sine {
    fn frame(&self, _: &Footage, _: f64) -> Option<Arc<Buf>> { None }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> {
        // Setengah detik keras, setengah detik pelan.
        Some(Arc::new(Audio { rate: 48_000, data: (0..96_000).map(|i| { let a = if i / 24_000 % 2 == 0 { 0.8 } else { 0.01 }; [(i as f32 * 0.0576).sin() * a; 2] }).collect() }))
    }
}
#[test]
fn efek_suara_bekerja() {
    let run = |kind: &str, v: &[(&str, f64)]| {
        let mut p = Project::default();
        let f = p.add("s", ItemKind::Footage(Footage { path: "s".into(), kind: FootageKind::Audio, w: 0, h: 0, fps: 0., dur: 2., has_audio: true, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
        let mut c = Comp::new(16, 16, 25., 2.);
        let mut l = Layer::new("s", LayerKind::Item(f), 2., [16., 16.]);
        if !kind.is_empty() { let mut g = new_group(kind, S); for (k, x) in v { g.prop_mut(k).unwrap().value = Value::Num(*x) } l.root.child_mut("effects").unwrap().items.push(Node::Group(g)) }
        c.layers = vec![l];
        let id = p.add("c", ItemKind::Comp(c), None);
        let cc = Default::default();
        let d = Renderer::new(&p, &Sine, &cc).audio(id, 0., 96_000, 48_000);
        assert!(d.iter().all(|s| s[0].is_finite() && s[1].is_finite()), "{kind}");
        let rms = |a: usize, z: usize| (d[a..z].iter().map(|s| s[0] * s[0]).sum::<f32>() / (z - a) as f32).sqrt();
        (rms(60_000, 70_000), rms(84_000, 94_000))
    };
    let (loud, soft) = run("", &[]);
    assert!(loud > 0.5 && soft < 0.01);
    let g = run("fx.a_gate", &[("thresh", -30.)]);
    assert!((g.0 - loud).abs() < 0.03 && g.1 < soft * 0.3, "gate {g:?}");
    let c = run("fx.a_comp", &[("gain", 0.)]);
    assert!(c.0 < loud * 0.5 && (c.1 - soft).abs() < soft * 0.2, "kompresor {c:?}");
    // Nada 440 Hz dipotong low pass 80 Hz, dan lolos high pass.
    assert!(run("fx.a_pass", &[("freq", 80.)]).0 < loud * 0.1);
    assert!(run("fx.a_pass", &[("type", 0.), ("freq", 80.)]).0 > loud * 0.9);
    assert!((run("fx.a_tone", &[("level", 50.)]).1 - 0.3535).abs() < 0.01);
    for k in ["a_bass", "a_flange", "a_mod", "a_mixer", "a_dist", "a_deess"] { assert!(run(&format!("fx.{k}"), &[]).0 > 0.05, "{k}"); }
}
#[test]
fn pratinjau_bertahan_bila_gambarnya_sama() {
    let mut p = Project::default();
    let mut c = Comp::new(16, 16, 25., 2.);
    c.layers = vec![solid([1.; 4])];
    let id = p.add("c", ItemKind::Comp(c), None);
    let ed = |f: &dyn Fn(&mut Comp)| { let mut q = p.clone(); f(q.comp_mut(id).unwrap()); ops::same_look(&p, &q) };
    assert!(ed(&|c| c.markers.push(Marker::at(1., "x"))));
    assert!(ed(&|c| { c.work = (0., 1.); c.layers[0].name = "b".into(); c.layers[0].lock = true; c.layers[0].color = 3 }));
    assert!(!ed(&|c| c.layers[0].visible = false));
    assert!(!ed(&|c| c.layers[0].tr_mut("opacity").value = Value::Num(50.)));
    assert!(!ed(&|c| c.bg = [1.; 3]));
    // Ekspresi yang membaca marker membuat marker ikut menentukan gambar.
    p.comp_mut(id).unwrap().layers[0].tr_mut("opacity").expr = Some("thisComp.marker.numKeys * 10".into());
    let mut q = p.clone();
    q.comp_mut(id).unwrap().markers.push(Marker::at(1., ""));
    assert!(!ops::same_look(&p, &q));
}
