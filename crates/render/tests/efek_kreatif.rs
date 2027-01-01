//! Sifat terukur efek kreatif.
use bm_core::*;
use bm_render::{Audio, Buf, ContentCache, Media, Renderer};
use std::sync::Arc;

const W: usize = 320;
const H: usize = 180;
/// "Video" buatan; isinya fungsi waktu.
struct Clip(fn(f64, f32, f32) -> [f32; 4]);
impl Media for Clip {
    fn frame(&self, f: &Footage, t: f64) -> Option<Arc<Buf>> {
        let mut b = Buf::new(f.w as usize, f.h as usize, 1.);
        // Frame video sungguhan tidak berubah di antara dua frame.
        let t = (t * 25. + 1e-3).floor() / 25.;
        b.map(|x, y, _| (self.0)(t, x as f32, y as f32));
        Some(Arc::new(b))
    }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
}
fn scene(kind: &str, set: &[(&str, f64)]) -> (Project, u64) {
    let s = [W as f64, H as f64];
    let mut p = Project::default();
    let f = p.add("v", ItemKind::Footage(Footage { path: "v".into(), kind: FootageKind::Video, w: W as u32, h: H as u32, fps: 25., dur: 8., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
    let mut c = Comp::new(W as u32, H as u32, 25., 8.);
    let mut l = Layer::new("L", LayerKind::Item(f), 8., s);
    l.tr_mut("anchor").value = Value::V3([s[0] / 2., s[1] / 2., 0.]);
    if !kind.is_empty() {
        let mut g = new_group(kind, s);
        for (k, v) in set { g.prop_mut(k).unwrap().value = Value::Num(*v) }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
    }
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    (p, id)
}
fn draw(m: &Clip, kind: &str, set: &[(&str, f64)], t: f64) -> Buf {
    let (p, id) = scene(kind, set);
    Renderer::new(&p, m, &ContentCache::default()).frame(id, t, 1., false)
}
fn diff(a: &Buf, b: &Buf) -> f32 {
    a.px.iter().zip(&b.px).flat_map(|(a, b)| (0..4).map(|c| (a[c] - b[c]).abs())).sum::<f32>() / a.px.len() as f32
}
fn photo(_: f64, x: f32, y: f32) -> [f32; 4] {
    let v = |f: f32| 0.5 + 0.4 * (x * f).sin() * (y * f * 1.3).cos();
    [v(0.05), v(0.031), v(0.017), 1.]
}
#[test]
fn pixel_sorter_only_moves_pixels() {
    let m = Clip(photo);
    let (a, b) = (draw(&m, "", &[], 0.), draw(&m, "fx.pixelsort", &[("random", 0.), ("low", 0.), ("high", 100.), ("length", 8000.)], 0.));
    assert!(diff(&a, &b) > 0.05);
    for y in 0..H {
        let mut r: [Vec<u32>; 2] = [&a, &b].map(|q| q.px[y * W..(y + 1) * W].iter().map(|q| (q[0] * 1e5) as u32).collect());
        r.iter_mut().for_each(|r| r.sort());
        assert_eq!(r[0], r[1]);
        let l: Vec<f32> = b.px[y * W..(y + 1) * W].iter().map(|q| 0.2126 * q[0] + 0.7152 * q[1] + 0.0722 * q[2]).collect();
        assert!(l.windows(2).all(|q| q[0] <= q[1] + 1e-5));
    }
}
#[test]
fn seamless_loop_closes_and_repeats() {
    // Gerak yang tidak pernah kembali: tanpa efek, awal dan ujung putaran sangat berbeda.
    let m = Clip(|t, x, y| { let v = 0.5 + 0.45 * ((x - t as f32 * 60.) * 0.04).sin() * (y * 0.05 + t as f32).cos(); [v, v, v, 1.] });
    let set = [("length", 2.), ("fade", 1.)];
    let g = |t| draw(&m, "fx.loop", &set, t);
    let step = diff(&g(1.), &g(1.04));
    let seam = diff(&g(1.96), &g(2.));
    assert!(seam < step * 2., "sambungan {seam}, langkah biasa {step}");
    assert!(diff(&g(0.4), &g(2.4)) < 1e-5);
    assert!(diff(&draw(&m, "", &[], 1.96), &draw(&m, "", &[], 0.)) > step * 4.);
}
#[test]
fn vector_blur_follows_the_motion() {
    // Kotak bergerak 10 piksel per frame ke kanan di atas latar diam bertekstur.
    fn mv(t: f64, x: f32, y: f32) -> [f32; 4] {
        let bx = 60. + t as f32 * 250.;
        let v = if (x - bx).abs() < 40. && (y - 90.).abs() < 40. { 0.55 + 0.4 * ((x - bx) * 0.5).sin() * (y * 0.4).cos() } else { 0.25 + 0.08 * (x * 0.3).sin() * (y * 0.27).sin() };
        [v, v, v, 1.]
    }
    let m = Clip(mv);
    let (a, b) = (draw(&m, "", &[], 0.4), draw(&m, "fx.vmblur", &[("shutter", 360.), ("samples", 32.)], 0.4));
    let v = |b: &Buf, x0: usize, x1: usize, dy: usize| { let mut s = 0.; for y in 65..115 { for x in x0..x1 { s += (b.px[(y + dy) * W + x + 1 - dy][0] - b.px[y * W + x][0]).abs() } } s };
    // Pusat kotak di x=160: detail mendatar hilang, detail tegak bertahan.
    assert!(v(&b, 135, 185, 0) < v(&a, 135, 185, 0) * 0.45, "{} {}", v(&b, 135, 185, 0), v(&a, 135, 185, 0));
    assert!(v(&b, 135, 185, 1) > v(&a, 135, 185, 1) * 0.1);
    // Latar jauh dari kotak tidak berubah.
    let far = |b: &Buf| (0..40).map(|x| b.px[20 * W + x + 270][0]).collect::<Vec<_>>();
    assert!(far(&a).iter().zip(far(&b)).all(|(a, b)| (a - b).abs() < 0.03));
}
#[test]
fn flicker_is_removed_but_detail_stays() {
    let m = Clip(|t, x, y| { let k = 1. + 0.25 * ((t * 25.) as i32 as f32 * 2.1).sin(); let q = photo(0., x, y); [q[0] * k * 0.7, q[1] * k * 0.7, q[2] * k * 0.7, 1.] });
    let mean = |b: &Buf| b.px.iter().map(|q| q[1]).sum::<f32>() / b.px.len() as f32;
    let dev = |k: &str| { let v: Vec<f32> = (20..36).map(|i| mean(&draw(&m, k, if k.is_empty() { &[] } else { &[("frames", 8.)] }, i as f64 / 25.))).collect(); let a = v.iter().sum::<f32>() / 16.; (v.iter().map(|q| (q - a).powi(2)).sum::<f32>() / 16.).sqrt() / a };
    let (a, b) = (dev(""), dev("fx.deflicker"));
    assert!(a > 0.12 && b < a * 0.2, "{a} {b}");
}
#[test]
fn color_match_takes_the_reference_average() {
    let s = [W as f64, H as f64];
    let (mut p, id) = scene("fx.match", &[("luma", 100.)]);
    let ItemKind::Comp(c) = &mut p.item_mut(id).unwrap().kind else { panic!() };
    let mut r = Layer::new("acuan", LayerKind::Solid, 8., s);
    r.visible = false;
    let g = r.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2(s);
    g.prop_mut("color").unwrap().value = Value::Color([0.7, 0.4, 0.3, 1.]);
    let u = c.layers[0].effects().next().unwrap().uid;
    c.layers[0].root.find_group_mut(u).unwrap().prop_mut("layer").unwrap().value = Value::Num(r.id as f64);
    c.layers.push(r);
    let b = Renderer::new(&p, &Clip(photo), &ContentCache::default()).frame(id, 0., 1., false);
    for (i, want) in [0.7, 0.4, 0.3].iter().enumerate() { let m = b.px.iter().map(|q| q[i]).sum::<f32>() / b.px.len() as f32; assert!((m - want).abs() < 0.02, "{i}: {m}") }
}
#[test]
fn time_effects_leave_still_pictures_alone() {
    let m = Clip(photo);
    let a = draw(&m, "", &[], 1.);
    for (k, v) in [("fx.slit", vec![("time", -0.8)]), ("fx.loop", vec![]), ("fx.vmblur", vec![("shutter", 360.)]), ("fx.deflicker", vec![])] {
        let d = diff(&a, &draw(&m, k, &v, 1.));
        assert!(d < 2e-3, "{k}: {d}");
    }
    // Nol berarti tidak ada perubahan.
    for (k, v) in [("fx.bend", ("amount", 0.)), ("fx.splitblur", ("amount", 0.)), ("fx.blockglitch", ("amount", 0.)), ("fx.motiontrans", ("done", 0.)), ("fx.pixstretch", ("length", 0.)), ("fx.film", ("strength", 0.))] {
        let mut s = vec![v];
        if k == "fx.film" { s.extend([("grain", 0.), ("halation", 0.), ("vignette", 0.)]) }
        let d = diff(&a, &draw(&m, k, &s, 1.));
        assert!(d < 1e-3, "{k}: {d}");
    }
}
#[test]
fn two_color_dither_keeps_the_average_brightness() {
    let m = Clip(|_, x, _| { let v = x / W as f32; [v, v, v, 1.] });
    for ty in 0..6 {
        let (mut p, id) = scene("fx.dither", &[("type", ty as f64), ("size", 1.)]);
        let ItemKind::Comp(c) = &mut p.item_mut(id).unwrap().kind else { panic!() };
        let u = c.layers[0].effects().next().unwrap().uid;
        let g = c.layers[0].root.find_group_mut(u).unwrap();
        g.prop_mut("dark").unwrap().value = Value::Color([0., 0., 0., 1.]);
        g.prop_mut("light").unwrap().value = Value::Color([1.; 4]);
        let b = Renderer::new(&p, &m, &ContentCache::default()).frame(id, 0., 1., false);
        assert!(b.px.iter().all(|q| q[0] < 0.01 || q[0] > 0.99));
        // Atkinson memang membuang sebagian galat, jadi kontrasnya lebih tinggi.
        let tol = if ty == 5 { 0.16 } else { 0.07 };
        for (x0, want) in [(60usize, 0.25f32), (140, 0.5), (220, 0.75)] { let mut s = 0.; for y in 0..H { for x in x0..x0 + 40 { s += b.px[y * W + x][0] } } let s = s / (40 * H) as f32; assert!((s - want).abs() < tol, "pola {ty}: {s} {want}") }
    }
}
#[test]
fn echoes_of_text_stay_in_place() {
    // Teks diam: gema harus jatuh tepat di atas aslinya.
    let s = [W as f64, H as f64];
    let mut p = Project::default();
    let mut c = Comp::new(W as u32, H as u32, 25., 4.);
    let mut l = Layer::new("T", LayerKind::Text, 4., s);
    l.root.child_mut("text").unwrap().prop_mut("text").unwrap().value = Value::Text("AB".into());
    l.tr_mut("position").value = Value::V3([160., 110., 0.]);
    c.layers.push(l);
    let a = { let mut q = p.clone(); let i = q.add("c", ItemKind::Comp(c.clone()), None); Renderer::new(&q, &bm_render::NoMedia, &ContentCache::default()).frame(i, 2., 1., false) };
    let mut g = new_group("fx.echo", s);
    g.prop_mut("op").unwrap().value = Value::Num(3.);
    c.layers[0].root.child_mut("effects").unwrap().items.push(Node::Group(g));
    let i = p.add("c", ItemKind::Comp(c), None);
    let b = Renderer::new(&p, &bm_render::NoMedia, &ContentCache::default()).frame(i, 2., 1., false);
    assert!(diff(&a, &b) < 1e-4, "{}", diff(&a, &b));
}
