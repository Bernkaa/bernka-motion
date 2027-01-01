//! Efek 0.10 diukur, bukan hanya dilihat.
use bm_core::*;
use bm_render::{Audio, Buf, ContentCache, Media, NoMedia, Renderer};
use std::sync::Arc;

const S: [f64; 2] = [320., 180.];
fn rnd(k: u64) -> f32 { bm_core::noise::rnd(9, k) as f32 }
/// Gambar uji: gradasi, garis halus, dan kotak bertepi tajam.
fn pic(x: usize, y: usize) -> [f32; 3] {
    let (u, v) = (x as f32 / 320., y as f32 / 180.);
    if (60..130).contains(&x) && (40..120).contains(&y) { return [0.8, 0.3, 0.2] }
    if x > 200 && y < 90 { let s = if (x / 4) % 2 == 0 { 0.35 } else { 0.65 }; return [s; 3] }
    [0.2 + 0.5 * u, 0.3 + 0.3 * v, 0.5 - 0.2 * u]
}
struct Pic(Vec<Arc<Buf>>);
impl Media for Pic {
    fn frame(&self, _: &Footage, t: f64) -> Option<Arc<Buf>> { Some(self.0[(t * 25. + 0.01) as usize % self.0.len()].clone()) }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { None }
}
fn image(f: impl Fn(usize, usize) -> [f32; 3]) -> Arc<Buf> {
    let mut b = Buf::new(320, 180, 1.);
    for y in 0..180 { for x in 0..320 { let c = f(x, y); b.px[y * 320 + x] = [c[0], c[1], c[2], 1.] } }
    Arc::new(b)
}
fn run(m: &dyn Media, video: bool, fx: Vec<Group>, t: f64) -> Buf {
    let mut p = Project::default();
    let f = p.add("f", ItemKind::Footage(Footage { path: "x".into(), kind: if video { FootageKind::Video } else { FootageKind::Image }, w: 320, h: 180, fps: if video { 25. } else { 0. }, dur: if video { 4. } else { 0. }, has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
    let mut l = Layer::new("L", LayerKind::Item(f), 4., S);
    l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
    l.root.child_mut("effects").unwrap().items = fx.into_iter().map(Node::Group).collect();
    let mut c = Comp::new(320, 180, 25., 4.);
    c.layers = vec![l];
    let id = p.add("c", ItemKind::Comp(c), None);
    Renderer::new(&p, m, &ContentCache::default()).frame(id, t, 1., false)
}
fn psnr(b: &Buf) -> f64 {
    let mut e = 0f64;
    for y in 0..180 { for x in 0..320 { let c = pic(x, y); for i in 0..3 { e += (b.px[y * 320 + x][i] - c[i]).powi(2) as f64 } } }
    -10. * (e / (320. * 180. * 3.)).log10()
}
fn g(k: &str, v: &[(&str, f64)]) -> Group { v.iter().fold(new_group(k, S), |g, (k, v)| g.with(k, Value::Num(*v))) }

#[test]
fn degrain_removes_noise_and_keeps_edges() {
    let noisy = |n: usize| image(move |x, y| { let c = pic(x, y); std::array::from_fn(|i| (c[i] + (0..4).map(|k| rnd((((n * 180 + y) * 320 + x) * 12 + i * 4 + k) as u64) - 0.5).sum::<f32>() * 0.09).clamp(0., 1.)) });
    let m = Pic((0..100).map(|n| if n < 60 { noisy(n % 10) } else { image(pic) }).collect());
    let raw = psnr(&run(&m, true, vec![], 0.2));
    let one = psnr(&run(&m, true, vec![g("fx.degrain", &[("temporal", 0.)])], 0.2));
    let all = psnr(&run(&m, true, vec![g("fx.degrain", &[])], 0.2));
    println!("PSNR berbintik {raw:.1}, per frame {one:.1}, dengan waktu {all:.1}");
    assert!(one > raw + 4. && all > one + 0.5);
    let clean = psnr(&run(&Pic(vec![image(pic)]), false, vec![g("fx.degrain", &[])], 0.));
    println!("gambar bersih {clean:.1}");
    assert!(clean > 38., "gambar bersih tidak boleh ikut dihaluskan");
}
#[test]
fn neutral_settings_change_nothing() {
    let m = Pic(vec![image(pic)]);
    for (k, v) in [("fx.grade", &[][..]), ("fx.mesh", &[]), ("fx.shatter", &[("start", 3.)]), ("fx.cards", &[("done", 0.)]), ("fx.roughen", &[("border", 0.)]), ("fx.stroke", &[])] {
        let q = psnr(&run(&m, false, vec![g(k, v)], 0.5));
        assert!(q > 60., "{k}: {q}");
    }
}
#[test]
fn unmoved_pieces_leave_no_seams() {
    let m = Pic(vec![image(pic)]);
    for pat in 0..5 {
        // Jangkauan benturan sangat kecil: hampir semua kepingan tetap di tempat.
        let b = run(&m, false, vec![g("fx.shatter", &[("start", 0.), ("radius", 1.), ("pattern", pat as f64)])], 0.5);
        let mut worst = 0f32;
        for y in 4..176 { for x in 4..316 { if (x as f32 - 160.).hypot(y as f32 - 90.) > 60. { let (c, q) = (pic(x, y), b.px[y * 320 + x]); if x < 195 { worst = worst.max((0..3).map(|i| (c[i] - q[i]).abs()).fold(1. - q[3], f32::max)) } } } }
        assert!(worst < 0.02, "pola {pat}: {worst}");
    }
}
#[test]
fn card_wipe_ends_on_back_layer() {
    let mut p = Project::default();
    let mut c = Comp::new(320, 180, 25., 4.);
    let solid = |n: &str, col: [f64; 4]| { let mut l = Layer::new(n, LayerKind::Solid, 4., S); let g = l.root.child_mut("source").unwrap(); g.prop_mut("size").unwrap().value = Value::V2(S); g.prop_mut("color").unwrap().value = Value::Color(col); l.tr_mut("anchor").value = Value::V3([160., 90., 0.]); l };
    let (mut a, mut b) = (solid("A", [1., 0., 0., 1.]), solid("B", [0., 0., 1., 1.]));
    b.visible = false;
    let fx = g("fx.cards", &[("done", 60.), ("random", 0.), ("light", 0.)]).with("back", Value::Num(b.id as f64));
    a.root.child_mut("effects").unwrap().items = vec![Node::Group(fx)];
    c.layers = vec![a, b];
    let id = p.add("c", ItemKind::Comp(c), None);
    let f = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, 0., 1., false);
    let q = |x: usize| f.px[90 * 320 + x];
    assert!(q(6)[2] > 0.95 && q(6)[0] < 0.05, "kiri sudah berganti {:?}", q(6));
    assert!(q(314)[0] > 0.95, "kanan belum {:?}", q(314));
}

// ---------- Audio ----------
struct Tone(Arc<Audio>);
impl Media for Tone {
    fn frame(&self, _: &Footage, _: f64) -> Option<Arc<Buf>> { None }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { Some(self.0.clone()) }
}
const R: u32 = 48_000;
fn sound(src: impl Fn(usize) -> f32, fx: Vec<Group>, parts: &[(f64, usize)]) -> Vec<Vec<[f32; 2]>> {
    let m = Tone(Arc::new(Audio { rate: R, data: (0..R as usize * 6).map(|i| [src(i); 2]).collect() }));
    let mut p = Project::default();
    let f = p.add("f", ItemKind::Footage(Footage { path: "x".into(), kind: FootageKind::Audio, w: 0, h: 0, fps: 0., dur: 6., has_audio: true, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
    let mut l = Layer::new("L", LayerKind::Item(f), 6., S);
    l.root.child_mut("effects").unwrap().items = fx.into_iter().map(Node::Group).collect();
    let mut c = Comp::new(320, 180, 25., 6.);
    c.layers = vec![l];
    let id = p.add("c", ItemKind::Comp(c), None);
    let k = ContentCache::default();
    let r = Renderer::new(&p, &m, &k);
    parts.iter().map(|(t, n)| r.audio(id, *t, *n, R)).collect()
}
fn db(v: &[[f32; 2]]) -> f64 { 10. * (v.iter().map(|s| (s[0] * s[0]) as f64).sum::<f64>() / v.len() as f64).max(1e-20).log10() }
fn sine(hz: f64) -> impl Fn(usize) -> f32 { move |i| (i as f64 / R as f64 * hz * std::f64::consts::TAU).sin() as f32 * 0.5 }

#[test]
fn eq_hits_its_decibels() {
    for (hz, set, want) in [(50., ("low", 12.), 12.), (1000., ("mid", -9.), -9.), (14000., ("high", 6.), 6.), (1000., ("low", 12.), 0.), (60., ("lowcut", 600.), -40.)] {
        let a = db(&sound(sine(hz), vec![], &[(1., 24000)])[0]);
        let b = db(&sound(sine(hz), vec![g("fx.a_eq", &[set])], &[(1., 24000)])[0]);
        assert!((b - a - want).abs() < 0.8, "{hz} Hz {set:?}: {:.2} dB", b - a);
    }
}
#[test]
fn delay_and_reverb_have_the_right_timing() {
    let click = |i: usize| if i == 4800 { 1. } else { 0. };
    let v = &sound(click, vec![g("fx.a_delay", &[("time", 250.), ("feedback", 50.), ("damp", 0.), ("mix", 50.)])], &[(0., 48_000)])[0];
    let peaks: Vec<usize> = (0..v.len()).filter(|i| v[*i][0].abs() > 0.05).collect();
    assert_eq!(peaks, [4800, 16_800, 28_800, 40_800]);
    assert!((v[28_800][0] / v[16_800][0] - 0.5).abs() < 0.01);
    // Ekor gema turun 60 dB dalam waktu yang diminta.
    let v = &sound(click, vec![g("fx.a_reverb", &[("decay", 1.5), ("damp", 0.), ("mix", 100.), ("predelay", 0.)])], &[(0., R as usize * 3)])[0];
    let w = |t: f64| { let i = ((0.1 + t) * R as f64) as usize; db(&v[i..i + 4800]) };
    let fall = (w(0.3) - w(1.3)) * 1.5;
    println!("reverb turun {fall:.1} dB per 1,5 dtk");
    assert!((50. ..70.).contains(&fall), "{fall}");
    assert!(v.iter().all(|s| s[0].abs() < 1.5));
}
#[test]
fn chunks_join_without_clicks() {
    // Ekspor meminta suara per detik; hasilnya harus sama dengan satu kali hitung.
    let noise = |i: usize| (rnd(i as u64) - 0.5) * (i % 24_000 < 9000) as u32 as f32;
    for fx in [g("fx.a_eq", &[("mid", 8.)]), g("fx.a_delay", &[]), g("fx.a_reverb", &[("decay", 1.)])] {
        let n = fx.kind.clone();
        let v = sound(noise, vec![fx], &[(0., 192_000), (2., 48_000), (3., 48_000)]);
        let e = (0..96_000).map(|i| { let q = if i < 48_000 { v[1][i][0] } else { v[2][i - 48_000][0] }; (v[0][96_000 + i][0] - q).abs() }).fold(0., f32::max);
        println!("{n}: beda terbesar {e:.5}");
        assert!(e < 0.004, "{n}: {e}");
    }
}
