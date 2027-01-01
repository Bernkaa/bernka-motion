//! Fitur 0.20 dan 0.21: pengenal objek, hapus latar, dan Content-Aware Fill.
use bm_core::*;
use bm_render::{Audio, Buf, ContentCache, Media, Renderer};
use std::sync::Arc;

const W: usize = 320;
const H: usize = 180;
const S: [f64; 2] = [W as f64, H as f64];
fn n(v: f64) -> Value { Value::Num(v) }
fn fx(kind: &str, set: &[(&str, Value)]) -> Group {
    let mut g = new_group(kind, S);
    for (k, v) in set { g.prop_mut(k).unwrap_or_else(|| panic!("{kind}.{k}")).value = v.clone() }
    g
}
fn tex(x: f32, y: f32) -> f32 {
    let mut s = 0.;
    for (k, a) in [(0.021, 0.5), (0.057, 0.3), (0.13, 0.2)] { s += a * ((x * k + (y * k * 1.7).sin() * 2.).sin() * (y * k * 1.3 + (x * k * 0.8).cos() * 2.).cos()) }
    0.5 + 0.5 * s
}
/// Latar bertekstur yang digeser kamera; bola merah melintas di depannya.
fn back(t: f32, x: f32, y: f32) -> [f32; 4] {
    let (u, v) = (x + t * 40. + 500., y + t * 6. + 300.);
    let a = tex(u, v);
    let b = tex(v * 1.4 + 90., u * 1.1);
    let g = 0.9 + 0.1 * (t * 2.).sin();
    [(0.2 + 0.6 * a) * g, (0.25 + 0.5 * b) * g, (0.2 + 0.4 * (a + b) / 2.) * g, 1.]
}
fn ball(t: f32) -> [f32; 2] { [60. + t * 90., 90. + 15. * (t * 3.).sin()] }
struct Clip;
impl Media for Clip {
    fn frame(&self, f: &Footage, t: f64) -> Option<Arc<Buf>> {
        let t = ((t * 25. + 1e-3).floor() / 25.) as f32;
        let c = ball(t);
        let mut b = Buf::new(f.w as usize, f.h as usize, 1.);
        b.map(|x, y, _| { let (x, y) = (x as f32, y as f32); if (x - c[0]).hypot(y - c[1]) < 18. { [0.9, 0.1, 0.1, 1.] } else { back(t, x, y) } });
        Some(Arc::new(b))
    }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
}
fn hole(g: Group) -> (Project, u64) {
    let mut p = Project::default();
    let f = p.add("v", ItemKind::Footage(Footage { path: "v".into(), kind: FootageKind::Video, w: W as u32, h: H as u32, fps: 25., dur: 2., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
    let mut l = Layer::new("L", LayerKind::Item(f), 2., S);
    l.tr_mut("anchor").value = Value::V3([W as f64 / 2., H as f64 / 2., 0.]);
    let mut m = fx("mask", &[("mode", n(1.))]);
    let q = m.prop_mut("path").unwrap();
    for i in 0..50 { let t = i as f64 / 25.; let c = ball(t as f32); q.set_key(t, Value::Path(BPath::rect(c[0] as f64 - 21., c[1] as f64 - 21., 42., 42.))); }
    l.root.child_mut("masks").unwrap().items.push(Node::Group(m));
    l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
    let mut c = Comp::new(W as u32, H as u32, 25., 2.);
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    (p, id)
}
fn save(n: &str, b: &Buf) {
    if std::env::var("GAMBAR").is_err() { return }
    let mut o = format!("P6 {} {} 255\n", b.w, b.h).into_bytes();
    for p in &b.px { for c in 0..3 { o.push((p[c].clamp(0., 1.) * 255.) as u8) } }
    std::fs::write(format!("/tmp/o/{n}.ppm"), o).unwrap();
}
#[test]
fn moving_object_disappears_and_the_real_background_returns() {
    let (p, id) = hole(fx("fx.cafill", &[]));
    let c = ContentCache::default();
    let r = Renderer::new(&p, &Clip, &c);
    for t in [0.4f32, 1., 1.6] {
        let b = r.frame(id, t as f64, 1., true);
        save(&format!("isi_{}", (t * 10.) as i32), &b);
        let (mut e, mut n, mut worst) = (0f32, 0f32, 0f32);
        let q = ball(t);
        for y in 0..H { for x in 0..W {
            let w = back(t, x as f32, y as f32);
            let d = (0..3).map(|c| (b.px[y * W + x][c] - w[c]).abs()).sum::<f32>() / 3.;
            if (x as f32 - q[0]).abs() < 30. && (y as f32 - q[1]).abs() < 30. { e += d; n += 1. } else { worst = worst.max(d) }
        } }
        println!("t {t}: galat isian {:.4}, terburuk di luar {worst:.4}", e / n);
        assert!(e / n < 0.02, "isian tidak menyerupai latar: {}", e / n);
        assert!(worst < 0.002, "piksel di luar lubang berubah: {worst}");
        assert!(b.px.iter().all(|p| p[3] > 0.999));
    }
}
#[test]
fn texture_fill_closes_the_hole_with_plausible_colors() {
    let (p, id) = hole(fx("fx.cafill", &[("method", n(1.))]));
    let c = ContentCache::default();
    let b = Renderer::new(&p, &Clip, &c).frame(id, 1., 1., true);
    save("isi_tekstur", &b);
    let again = Renderer::new(&p, &Clip, &ContentCache::default()).frame(id, 1., 1., true);
    assert_eq!(b.px, again.px, "harus sama setiap kali");
    // Tidak ada sisa merah dan tidak ada tambalan rata satu warna.
    let q = ball(1.);
    let v: Vec<[f32; 4]> = (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).filter(|(x, y)| (*x as f32 - q[0]).abs() < 18. && (*y as f32 - q[1]).abs() < 18.).map(|(x, y)| b.px[y * W + x]).collect();
    let m = v.iter().map(|p| p[0]).sum::<f32>() / v.len() as f32;
    let sd = (v.iter().map(|p| (p[0] - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt();
    println!("rata {m} simpang {sd}");
    assert!(v.iter().all(|p| p[0] < 0.85 && p[3] > 0.999) && sd > 0.02);
}
#[test]
fn filled_area_is_steady_when_never_seen() {
    // Kamera diam dan noda diam: tidak ada frame lain yang menolong, jadi teksturnya harus tetap sama antarframe.
    struct Still;
    impl Media for Still {
        fn frame(&self, f: &Footage, _: f64) -> Option<Arc<Buf>> { let mut b = Buf::new(f.w as usize, f.h as usize, 1.); b.map(|x, y, _| back(0.5, x as f32, y as f32)); Some(Arc::new(b)) }
        fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
    }
    let (mut p, id) = hole(fx("fx.cafill", &[("range", n(5.))]));
    let m = p.comp_mut(id).unwrap().layers[0].root.child_mut("masks").unwrap();
    if let Some(Node::Group(g)) = m.items.first_mut() { let q = g.prop_mut("path").unwrap(); q.keys.clear(); q.value = Value::Path(BPath::rect(140., 70., 40., 40.)) }
    let c = ContentCache::default();
    let r = Renderer::new(&p, &Still, &c);
    let (a, b) = (r.frame(id, 0.6, 1., true), r.frame(id, 1.4, 1., true));
    let d = a.px.iter().zip(&b.px).map(|(a, b)| (a[0] - b[0]).abs()).fold(0f32, f32::max);
    assert!(d < 0.02, "berkedip {d}");
}
/// Foto domain publik NASA (Eileen Collins), diperkecil.
struct Photo;
impl Media for Photo {
    fn frame(&self, f: &Footage, _: f64) -> Option<Arc<Buf>> {
        let d = include_bytes!("data/orang.rgb");
        let mut b = Buf::new(f.w as usize, f.h as usize, 1.);
        b.map(|x, y, _| { let i = (y * 256 + x) * 3; [d[i] as f32 / 255., d[i + 1] as f32 / 255., d[i + 2] as f32 / 255., 1.] });
        Some(Arc::new(b))
    }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
}
#[test]
fn background_is_removed_from_a_photo() {
    assert!(bm_vision::ai::available());
    let mut p = Project::default();
    let f = p.add("f", ItemKind::Footage(Footage { path: "f".into(), kind: FootageKind::Image, w: 256, h: 256, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
    let mut l = Layer::new("L", LayerKind::Item(f), 1., [256.; 2]);
    l.tr_mut("anchor").value = Value::V3([128., 128., 0.]);
    l.tr_mut("position").value = Value::V3([128., 128., 0.]);
    l.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.aimatte", [256.; 2])));
    let mut c = Comp::new(256, 256, 25., 1.);
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    let b = Renderer::new(&p, &Photo, &ContentCache::default()).frame(id, 0., 1., false);
    save("hapuslatar", &b);
    let a = |x: usize, y: usize| b.px[y * 256 + x][3];
    for q in [(110, 40), (110, 110), (60, 170), (190, 210)] { assert!(a(q.0, q.1) > 0.95, "{q:?} {}", a(q.0, q.1)) }
    for q in [(20, 30), (170, 30), (240, 90), (200, 110)] { assert!(a(q.0, q.1) < 0.05, "{q:?} {}", a(q.0, q.1)) }
}
