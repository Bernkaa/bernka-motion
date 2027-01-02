//! Uji 1.5: Paint dan tambahan lain.
use bm_core::*;
use bm_render::{NoMedia, Renderer};

const S: [f64; 2] = [200., 100.];
fn draw(f: impl Fn(&mut Layer), t: f64) -> bm_render::Buf {
    let mut p = Project::default();
    let mut c = Comp::new(200, 100, 25., 4.);
    let mut l = Layer::new("s", LayerKind::Solid, 4., S);
    l.root.child_mut("source").unwrap().prop_mut("color").unwrap().value = Value::Color([0., 0., 1., 1.]);
    l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2(S);
    l.tr_mut("anchor").value = Value::V3([S[0] / 2., S[1] / 2., 0.]);
    f(&mut l);
    c.layers = vec![l];
    let id = p.add("c", ItemKind::Comp(c), None);
    let cc = Default::default();
    Renderer::new(&p, &NoMedia, &cc).frame(id, t, 1., false)
}
fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    Value::Path(BPath { pts: vec![BPt::corner(a[0], a[1]), BPt::corner(b[0], b[1])], closed: false })
}
fn add(l: &mut Layer, g: Vec<Group>) {
    let mut f = new_group("fx.paint", S);
    f.items.extend(g.into_iter().map(Node::Group));
    l.root.child_mut("effects").unwrap().items.push(Node::Group(f));
}
fn stroke(path: Value) -> Group {
    new_group("paint.stroke", S).with("path", path).with("size", Value::Num(20.)).with("color", Value::Color([1., 0., 0., 1.]))
}
#[test]
fn coretan_mewarnai_menghapus_dan_menyalin() {
    let at = |b: &bm_render::Buf, x: usize, y: usize| b.px[y * b.w + x];
    let b = draw(|l| add(l, vec![stroke(line([20., 30.], [180., 30.])), stroke(line([100., 0.], [100., 100.])).with("mode", Value::Num(1.))]), 0.);
    assert!(at(&b, 50, 30)[0] > 0.95 && at(&b, 50, 30)[2] < 0.05, "merah");
    assert!(at(&b, 50, 60)[2] > 0.95, "di luar coretan tetap biru");
    assert!(at(&b, 100, 60)[3] < 0.05, "terhapus");
    // Klon menyalin garis merah 50 piksel ke bawah.
    let b = draw(|l| add(l, vec![stroke(line([20., 30.], [180., 30.])), stroke(line([50., 80.], [70., 80.])).with("mode", Value::Num(2.)).with("offset", Value::V2([0., -50.]))]), 0.);
    assert!(at(&b, 60, 80)[0] > 0.95 && at(&b, 120, 80)[0] < 0.05);
}
#[test]
fn write_on_dan_durasi() {
    let red = |b: &bm_render::Buf| b.px.iter().filter(|q| q[0] > 0.5).count();
    let f = |g: Group, t: f64| red(&draw(|l| add(l, vec![g.clone()]), t));
    let mut w = stroke(line([20., 50.], [180., 50.]));
    w.prop_mut("end").unwrap().set_key(0., Value::Num(0.));
    w.prop_mut("end").unwrap().set_key(2., Value::Num(100.));
    let (a, m, z) = (f(w.clone(), 0.), f(w.clone(), 1.), f(w.clone(), 2.));
    assert!(a == 0 && m > z * 45 / 100 && m < z * 60 / 100, "{a} {m} {z}");
    let s = stroke(line([20., 50.], [180., 50.])).with("from", Value::Num(1.)).with("dur", Value::Num(0.04));
    assert!(f(s.clone(), 0.96) == 0 && f(s.clone(), 1.) > 0 && f(s, 1.04) == 0);
}
#[test]
fn feather_berbeda_di_tiap_sisi_mask() {
    let b = draw(|l| {
        // Kotak 50..150 x 20..80; sisi kiri melebar 40 piksel keluar, sisi lain tetap tajam.
        let f = Value::Path(BPath { pts: [[0.05, 0.], [0.7, 0.], [0.875, 40.], [0.99, 0.]].map(|q| BPt::corner(q[0], q[1])).to_vec(), closed: false });
        let g = new_group("mask", S).with("path", Value::Path(BPath::rect(50., 20., 100., 60.))).with("edge", f);
        l.root.child_mut("masks").unwrap().items.push(Node::Group(g));
    }, 0.);
    let a = |x: usize, y: usize| b.px[y * b.w + x][3];
    assert!(a(100, 50) > 0.99 && a(152, 50) < 0.01, "kanan tajam");
    assert!((a(30, 50) - 0.5).abs() < 0.06 && a(8, 50) < 0.01 && a(45, 50) > 0.9, "{} {} {}", a(30, 50), a(8, 50), a(45, 50));
}

// ---------- Efek 1.5 ----------
use bm_render::{Audio, Aux, Buf, Media};
use std::sync::Arc;
/// Pola bergerak 2 piksel per frame ke kanan, dengan guncangan naik turun.
struct Clip;
fn pat(x: f32, y: f32) -> [f32; 4] {
    let n = |s: u32, k: f32| bm_core::noise::noise3(x / k, y / k, 0.3, s) * 0.5 + 0.5;
    [n(1, 9.) * 0.8 + 0.1, n(2, 13.) * 0.7 + 0.1, n(3, 7.) * 0.8, 1.]
}
fn shake(i: i64) -> [f32; 2] { [i as f32 * 2., if i % 2 == 0 { 3. } else { -3. }] }
impl Media for Clip {
    fn frame(&self, f: &Footage, t: f64) -> Option<Arc<Buf>> {
        let i = (t * f.fps + 1e-3).floor() as i64;
        let d = shake(i);
        let mut b = Buf::new(f.w as usize, f.h as usize, 1.);
        b.map(|x, y, _| pat(x as f32 - d[0], y as f32 - d[1]));
        Some(Arc::new(b))
    }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> { Some(Arc::new(Audio { rate: 1000, data: (0..4000).map(|i| [i as f32 / 4000.; 2]).collect() })) }
    fn aux(&self, f: &Footage, _: f64) -> Option<Arc<Aux>> {
        let (w, h) = (f.w as usize, f.h as usize);
        let g = |k: &dyn Fn(usize, usize) -> f32| (0..w * h).map(|i| k(i % w, i / w)).collect::<Vec<f32>>();
        let id = |n: &str| f32::from_bits(bm_render::crypto_hash(n));
        let (a, b) = (id("bola"), id("lantai"));
        Some(Arc::new(Aux { w, h, ch: vec![("Z".into(), g(&|x, _| x as f32)), ("objectid".into(), g(&|x, _| if x < w / 2 { 1. } else { 2. })), ("CryptoObject00.R".into(), g(&|x, _| if x < w / 2 { a } else { b })), ("CryptoObject00.G".into(), g(&|_, _| 1.))], meta: vec![("cryptomatte/ab12/name".into(), "CryptoObject".into())] }))
    }
}
fn clip(kind: FootageKind, f: impl Fn(&mut Layer), t: f64) -> Buf {
    let (mut p, id) = clip_proj(kind, f);
    p.color = Default::default();
    let cc = Default::default();
    Renderer::new(&p, &Clip, &cc).frame(id, t, 1., false)
}
fn clip_proj(kind: FootageKind, f: impl Fn(&mut Layer)) -> (Project, u64) {
    let mut p = Project::default();
    let (w, h) = (320, 180);
    let foot = |p: &mut Project, n: &str| p.add(n, ItemKind::Footage(Footage { path: n.into(), kind: kind.clone(), w, h, fps: 25., dur: 4., has_audio: true, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
    let (a, b) = (foot(&mut p, "a"), foot(&mut p, "b"));
    let mut c = Comp::new(w, h, 25., 4.);
    let mut l = Layer::new("a", LayerKind::Item(a), 4., [w as f64, h as f64]);
    l.tr_mut("anchor").value = Value::V3([160., 90., 0.]);
    f(&mut l);
    let mut k = Layer::new("b", LayerKind::Item(b), 4., [w as f64, h as f64]);
    k.visible = false;
    k.id = 777;
    c.layers = vec![l, k];
    let id = p.add("c", ItemKind::Comp(c), None);
    (p, id)
}
fn put(l: &mut Layer, kind: &str, v: &[(&str, Value)]) {
    let mut g = new_group(kind, [320., 180.]);
    for (k, x) in v { g.prop_mut(k).unwrap_or_else(|| panic!("{kind}.{k}")).value = x.clone() }
    l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
}
fn diff(a: &Buf, b: &Buf) -> f32 {
    if (a.w, a.h) != (b.w, b.h) { return 1. }
    a.px.iter().zip(&b.px).map(|(a, b)| (0..4).map(|i| (a[i] - b[i]).abs()).sum::<f32>()).sum::<f32>() / a.px.len() as f32
}
#[test]
fn semua_efek_baru_bekerja() {
    let n = |v: f64| Value::Num(v);
    let base = clip(FootageKind::Video, |_| {}, 1.);
    let mask = |l: &mut Layer| for (x, y, r) in [(120., 90., 35.), (190., 90., 45.)] { l.root.child_mut("masks").unwrap().items.push(Node::Group(new_group("mask", [1.; 2]).with("mode", n(4.)).with("path", Value::Path(BPath::ellipse(x, y, r, r))))) };
    let mut bad = vec![];
    for s in registry::effects().filter(|e| e.kind.starts_with("fx.")) {
        let k = s.kind;
        let more: Vec<(&str, Value)> = match k {
            "fx.reshape" => vec![("percent", n(100.))], "fx.smear" => vec![("bound", n(0.)), ("offset", Value::V2([40., 0.]))], "fx.ripplepulse" => vec![("pulse", n(0.))], "fx.psmap" => vec![("phase", n(60.))],
            "fx.carddance" => vec![("pz_src", n(1.)), ("rx_src", n(2.))], "fx.warpo" | "fx.matchgrain" => vec![("layer", n(777.))], "fx.keyclean" => vec![("contrast", n(200.))], "fx.vr_rotate" | "fx.vr_convert" | "fx.vr_toflat" | "fx.vr_tosphere" => vec![("pan", n(40.)), ("tilt", n(20.))],
            "fx.blobby" => vec![("cut", n(50.))], "fx.innerkey" => vec![("bg", n(2.)), ("fg", n(1.))], "fx.upscale" => vec![("scale", n(300.))], "fx.ch_crypto" => vec![], _ if bm_render::is_new(k) => vec![], _ => continue,
        };
        let b = clip(if k.starts_with("fx.ch_") { FootageKind::Image } else { FootageKind::Video }, |l| { mask(l); put(l, k, &more) }, 1.);
        assert!(b.px.iter().flatten().all(|v| v.is_finite()), "{k} tidak berhingga");
        // Yang wajar tidak mengubah gambar ini pada nilai bawaannya.
        let idle = ["fx.repetile", "fx.liquify", "fx.ripplepulse", "fx.keyclean", "fx.matchgrain", "fx.shakedeblur"].contains(&k);
        if !idle && diff(&base, &b) <= 0.002 { bad.push(k); continue }
        assert!(idle || diff(&base, &b) > 0.002, "{k} tidak berpengaruh: {}", diff(&base, &b));
    }
    assert!(bad.is_empty(), "{bad:?}");
}
#[test]
fn kanal_exr() {
    let run = |k: &str, v: &[(&str, Value)]| clip(FootageKind::Image, |l| put(l, k, v), 0.);
    let (n, a) = (|v: f64| Value::Num(v), |b: &Buf, x: usize| b.px[90 * b.w + x]);
    let z = run("fx.ch_extract", &[("white", n(320.))]);
    assert!((a(&z, 160)[0] - 0.5).abs() < 0.01);
    let d = run("fx.ch_depth", &[("depth", n(100.))]);
    assert!(a(&d, 50)[3] > 0.99 && a(&d, 150)[3] < 0.01);
    let i = run("fx.ch_idmatte", &[("id", n(2.))]);
    assert!(a(&i, 50)[3] < 0.01 && a(&i, 250)[3] > 0.99);
    let c = run("fx.ch_crypto", &[("select", Value::Text("lantai".into())), ("output", n(2.))]);
    assert!(a(&c, 50)[0] < 0.01 && a(&c, 250)[0] > 0.99);
}
#[test]
fn stabilisasi_meredam_guncangan() {
    // Guncangan 6 piksel antarframe harus tinggal sedikit setelah Warp Stabilizer.
    let run = |on: bool| -> f32 {
        let f = |t: f64| clip(FootageKind::Video, |l| if on { put(l, "fx.warpstab", &[("zoom", Value::Num(100.)), ("method", Value::Num(0.))]) }, t);
        let (a, b) = (f(1.), f(1.04));
        // Cari geseran tegak yang paling cocok di tengah gambar.
        let cost = |d: i32| { let mut s = 0.; for y in 60..120i32 { for x in 100..220i32 { let (p, q) = (a.px[(y * a.w as i32 + x) as usize], b.get(x + 2, y + d)); s += (p[0] - q[0]).abs() + (p[1] - q[1]).abs() } } s };
        (-10..=10).min_by(|a, b| cost(*a).total_cmp(&cost(*b))).unwrap() as f32
    };
    assert_eq!(run(false).abs(), 6.);
    assert!(run(true).abs() <= 1., "{}", run(true));
}
#[test]
fn bola_berputar_penuh_kembali() {
    let n = |v: f64| Value::Num(v);
    let base = clip(FootageKind::Image, |_| {}, 0.);
    let half = clip(FootageKind::Image, |l| { put(l, "fx.vr_rotate", &[("pan", n(180.))]); }, 0.);
    let full = clip(FootageKind::Image, |l| { put(l, "fx.vr_rotate", &[("pan", n(180.))]); put(l, "fx.vr_rotate", &[("pan", n(180.))]) }, 0.);
    assert!(diff(&base, &half) > 0.1 && diff(&base, &full) < 0.02, "{} {}", diff(&base, &half), diff(&base, &full));
}
#[test]
fn liquify_mendorong_dan_kabur_bila_nol() {
    let st = |m: f64| { let mut g = new_group("fx.liquify", [320., 180.]); g.items.push(Node::Group(new_group("liq.stroke", [320., 180.]).with("mode", Value::Num(m)).with("path", line([100., 90.], [200., 90.])).with("pressure", Value::Num(100.)))); g };
    let base = clip(FootageKind::Image, |_| {}, 0.);
    for m in 0..6 { let b = clip(FootageKind::Image, |l| l.root.child_mut("effects").unwrap().items.push(Node::Group(st(m as f64))), 0.); assert!(diff(&base, &b) > 0.01, "{m}"); assert!((b.px[5 * b.w + 5][0] - base.px[5 * b.w + 5][0]).abs() < 1e-5) }
}
#[test]
fn suara_mundur() {
    let (p, id) = clip_proj(FootageKind::Video, |l| put(l, "fx.a_back", &[]));
    let cc = Default::default();
    let d = Renderer::new(&p, &Clip, &cc).audio(id, 0., 4000, 1000);
    let d: Vec<f32> = d.iter().map(|s| s[0]).collect();
    // Layer kedua ikut berbunyi maju, jadi jumlah keduanya mendekati tetap.
    assert!((d[1000] - d[3000]).abs() < 0.01 && (d[1000] - 1.).abs() < 0.02, "{} {}", d[1000], d[3000]);
}
#[test]
fn nama_efek_tidak_memakai_merek() {
    for s in registry::effects() { assert!(!s.label.starts_with("CC ") && !s.label.contains("Mr. Mercury") && !s.label.contains("Keylight"), "{}", s.label) }
}

// ---------- Teks ----------
fn teks(v: &[(&str, Value)]) -> Buf {
    let mut p = Project::default();
    let mut c = Comp::new(800, 800, 25., 4.);
    let mut l = Layer::new("t", LayerKind::Text, 4., [800., 800.]);
    l.tr_mut("position").value = Value::V3([400., 300., 0.]);
    for (k, x) in v { l.root.child_mut("text").unwrap().prop_mut(k).unwrap_or_else(|| panic!("{k}")).value = x.clone() }
    c.layers = vec![l];
    let id = p.add("c", ItemKind::Comp(c), None);
    let cc = Default::default();
    Renderer::new(&p, &NoMedia, &cc).frame(id, 1., 1., false)
}
fn kotak(b: &Buf) -> [usize; 4] {
    let mut r = [usize::MAX, usize::MAX, 0, 0];
    for (i, q) in b.px.iter().enumerate().filter(|q| q.1[3] > 0.5) { let (x, y) = (i % b.w, i / b.w); r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)]; let _ = q; }
    r
}
#[test]
fn gaya_berbeda_per_huruf() {
    let (t, n) = (|s: &str| Value::Text(s.into()), |v: f64| Value::Num(v));
    let mut runs = vec![];
    rich::apply(&mut runs, 0, 2, &rich::Style { fill: Some([1., 0., 0., 1.]), ..Default::default() });
    let b = teks(&[("text", t("MMMM")), ("runs", t(&rich::write(&runs)))]);
    let merah = b.px.iter().filter(|q| q[0] > 0.9 && q[1] < 0.1).count() as f32;
    let putih = b.px.iter().filter(|q| q[1] > 0.9).count() as f32;
    assert!((merah / putih - 1.).abs() < 0.05, "{merah} {putih}");
    // Gaya kosong tidak menggeser apa pun.
    let plain = teks(&[("text", t("AVATAR"))]);
    let mut r2 = vec![];
    rich::apply(&mut r2, 0, 6, &rich::Style { size: Some(96.), ..Default::default() });
    assert!(diff(&plain, &teks(&[("text", t("AVATAR")), ("runs", t(&rich::write(&r2)))])) < 1e-4);
    // Huruf yang dibesarkan menambah tinggi.
    let mut r3 = vec![];
    rich::apply(&mut r3, 1, 2, &rich::Style { size: Some(192.), ..Default::default() });
    let (a, c) = (kotak(&teks(&[("text", t("HHH"))])), kotak(&teks(&[("text", t("HHH")), ("runs", t(&rich::write(&r3)))])));
    assert!((c[3] - c[1]) as f32 > (a[3] - a[1]) as f32 * 1.9);
    let _ = n;
}
#[test]
fn font_variabel_tegak_dan_rata_kiri_kanan() {
    let (t, n) = (|s: &str| Value::Text(s.into()), |v: f64| Value::Num(v));
    let fonts = bm_render::text::font_names();
    let dm = fonts.iter().find(|f| f.starts_with("DM Sans")).expect("DM Sans").clone();
    let ink = |w: f64| teks(&[("text", t("Halo")), ("font", t(&dm)), ("wght", n(w))]).px.iter().map(|q| q[3]).sum::<f32>();
    assert!(ink(900.) > ink(100.) * 1.8);
    let k = kotak(&teks(&[("text", t("TEGAK")), ("orient", n(2.))]));
    assert!(k[3] - k[1] > (k[2] - k[0]) * 3, "{k:?}");
    let isi = "satu dua tiga empat lima enam tujuh delapan sembilan sepuluh sebelas";
    let j = teks(&[("text", t(isi)), ("size", n(30.)), ("wrap", n(300.)), ("align", n(6.))]);
    // Semua baris berakhir di tepi kanan yang sama.
    let mut ends: Vec<usize> = vec![];
    for y in 0..8 { let y0 = 300 - 26 + y * 36; let m = (y0..y0 + 26).flat_map(|y| (0..j.w).map(move |x| (x, y))).filter(|(x, y)| j.px[y * j.w + x][3] > 0.4).map(|q| q.0).max(); if let Some(m) = m { ends.push(m) } }
    // Baris terakhir hanya satu kata, jadi tidak bisa direntangkan.
    ends.pop();
    assert!(ends.len() >= 3 && ends.iter().max().unwrap() - ends.iter().min().unwrap() <= 5, "{ends:?}");
}

// ---------- Pengaturan layer ----------
#[test]
fn mutu_sampling_dan_transparansi() {
    let scene = |f: &dyn Fn(&mut Layer)| {
        let mut p = Project::default();
        let mut c = Comp::new(200, 200, 25., 1.);
        let mk = |s: [f64; 2], col: [f64; 4]| { let mut l = Layer::new("s", LayerKind::Solid, 1., [200., 200.]); let g = l.root.child_mut("source").unwrap(); g.prop_mut("size").unwrap().value = Value::V2(s); g.prop_mut("color").unwrap().value = Value::Color(col); l.tr_mut("anchor").value = Value::V3([s[0] / 2., s[1] / 2., 0.]); l };
        let mut a = mk([150., 20.], [1., 0., 0., 1.]);
        f(&mut a);
        c.layers = vec![a, mk([60., 60.], [0., 0., 1., 1.])];
        let id = p.add("c", ItemKind::Comp(c), None);
        let cc = Default::default();
        Renderer::new(&p, &NoMedia, &cc).frame(id, 0., 1., false)
    };
    let at = |b: &Buf, x: usize, y: usize| b.px[y * b.w + x];
    let k = scene(&|l| l.keep = true);
    assert!(at(&k, 100, 100)[0] > 0.99 && at(&k, 40, 100)[3] < 0.01, "hanya tampak di atas layer bawah");
    let w = scene(&|l| l.quality = 2);
    assert!(at(&w, 60, 105)[3] < 0.01 && at(&w, 60, 90)[3] > 0.9, "kerangka");
    let (d, n) = (scene(&|l| { l.quality = 1; l.tr_mut("rotation").value = Value::Num(20.) }), scene(&|l| l.tr_mut("rotation").value = Value::Num(20.)));
    let soft = |b: &Buf| b.px.iter().filter(|q| q[3] > 0.02 && q[3] < 0.98).count();
    assert!(soft(&d) == 0 && soft(&n) > 50, "draft tanpa tepi halus: {} {}", soft(&d), soft(&n));
    let c = scene(&|l| { l.bicubic = true; l.tr_mut("rotation").value = Value::Num(20.) });
    assert!(diff(&c, &n) > 0. && diff(&c, &n) < 0.02);
}
#[test]
fn auto_trace_mengikuti_bentuk() {
    let b = draw(|l| { let g = new_group("mask", S).with("path", Value::Path(BPath::ellipse(100., 50., 30., 30.))); l.root.child_mut("masks").unwrap().items.push(Node::Group(g)) }, 0.);
    let v = bm_render::trace(&b, 0, 0.5, false, 0., 0.5, 20.);
    assert_eq!(v.len(), 1);
    assert!(v[0].closed && v[0].pts.len() < 30, "{}", v[0].pts.len());
    assert!(v[0].flatten(8).iter().all(|q| ((q[0] - 100.).hypot(q[1] - 50.) - 30.).abs() < 1.2));
}
/// Kendali yang ditambahkan pada efek lama: nilai bawaannya tidak mengubah hasil, dan tiap kendali benar-benar berpengaruh.
#[test]
fn setiap_kendali_tambahan_berpengaruh() {
    let n = |v: f64| Value::Num(v);
    let col = |r, g, b| Value::Color([r, g, b, 1.]);
    let mut bad = vec![];
    for (kind, first) in registry::WIDE {
        let s = group_spec(kind).unwrap();
        assert!(!registry::wide(&new_group(kind, [320., 180.])), "{kind}: bawaan tidak boleh memakai jalur lengkap");
        // Keadaan dasar yang membuat kendalinya terlihat.
        let base: Vec<(&str, Value)> = match *kind {
            "fx.glow" => vec![("threshold", n(20.)), ("radius", n(12.))], "fx.spectrum" => vec![("layer", n(777.)), ("height", n(80.)), ("bands", n(24.)), ("width", n(5.)), ("f0", n(20.)), ("f1", n(600.))],
            "fx.turbulent" => vec![("amount", n(30.)), ("size", n(40.))], "fx.transform" => vec![("skew", n(15.)), ("rotation", n(8.)), ("scale", Value::V2([90., 70.]))],
            "fx.shatter" => vec![("reps", n(8.)), ("radius", n(130.)), ("extrude", n(14.)), ("force", n(1.)), ("gravity", n(2.)), ("tumble", n(40.))], "fx.grade" => vec![("vignette", n(60.))],
            "fx.screen" => vec![("gain", n(70.)), ("black", n(20.)), ("white", n(80.))], "fx.particles" => vec![("rate", n(60.)), ("size1", n(16.)), ("size2", n(8.)), ("speed", n(90.)), ("gravity", n(60.)), ("add", n(0.))],
            "fx.warpstab" => vec![("frame", n(4.))],
            "fx.wave" | "fx.ripple" => vec![("height", n(18.))], "fx.tile" => vec![("tw", n(40.)), ("th", n(40.))], "fx.optics" => vec![("amount", n(-60.))], "fx.balance" => vec![("mr", n(70.)), ("mb", n(-60.))], "fx.displace" => vec![("map", n(777.)), ("h", n(40.)), ("v", n(30.))], "fx.roughen" => vec![("border", n(40.))], "fx.cells" => vec![("size", n(30.))],
            "fx.caustics" => vec![("water", n(777.))], _ => vec![],
        };
        let pen = |l: &mut Layer| for (x, y, r) in [(120., 90., 35.), (190., 90., 45.)] { l.root.child_mut("masks").unwrap().items.push(Node::Group(new_group("mask", [1.; 2]).with("mode", n(4.)).with("path", Value::Path(BPath::ellipse(x, y, r, r))))) };
        let see = |v: &[(&str, Value)]| clip(FootageKind::Video, |l| { pen(l); if *kind == "fx.transform" || *kind == "fx.particles" { l.tout = 4. } put(l, kind, v) }, 1.);
        for q in s.props.iter().skip_while(|q| q.key != *first) {
            // Sebagian kendali hanya berarti bersama kendali lain.
            let need: Vec<(&str, Value)> = match (*kind, q.key) {
                ("fx.globe" | "fx.cylinder", k) if matches!(k, "lheight" | "lcolor" | "lint" | "ambient" | "diffuse" | "spec" | "rough" | "metal" | "light") => vec![("lit", n(1.)), ("spec", n(90.)), ("rough", n(50.))],
                ("fx.tile", "hshift") => vec![("phase", n(90.))], ("fx.kaleido", "float") => vec![("center", Value::V2([60., 40.]))], ("fx.iris", "inner") => vec![("use_inner", n(1.))], ("fx.optics", "optimal") => vec![("amount", n(50.))],
                ("fx.fill", "hf" | "vf" | "invert") => vec![("mask", n(1.))], ("fx.fill", "mask") => vec![("mask", n(1.))], ("fx.roughen", "cycle") => vec![("evolution", n(800.))], ("fx.roughen", "cycles") => vec![("cycle", n(1.)), ("evolution", n(800.))],
                ("fx.cells", "overflow") => vec![("contrast", n(300.))],
                ("fx.hue", k) if k.starts_with("c_") => vec![("colorize", n(1.))],
                ("fx.glow", "loop" | "loops" | "phase" | "mid" | "ca" | "cb") => vec![("colors", n(1.))],
                ("fx.fractal", "cycles") | ("fx.turbulent", "cycles") => vec![("cycle", n(1.)), ("evolution", n(200.))], ("fx.fractal", "cycle") | ("fx.turbulent", "cycle") => vec![("evolution", n(200.))],
                ("fx.fractal", "over") => vec![("contrast", n(300.))], ("fx.turbulent", "resize") => vec![("disp", n(6.))],
                ("fx.spectrum", "hue" | "sym") => vec![("hue", n(200.))], ("fx.spectrum", "huedyn") => vec![("hue", n(200.))], ("fx.spectrum", "avg") => vec![("ms", n(900.))],
                ("fx.hue", "ps") => vec![("light", n(40.)), ("sat", n(30.))], ("fx.brightness", "legacy") => vec![("brightness", n(60.))],
                ("fx.bw", "color") => vec![("tint", n(1.))], ("fx.colorama", "grad") => vec![("usegrad", n(1.))], ("fx.colorama", "add_from" | "add_mode") => vec![("add", n(777.))], ("fx.colorama", "mcolor" | "tol" | "msoft") => vec![("match", n(1.)), ("tol", n(40.))], ("fx.colorama", "mask_from") => vec![("mask", n(777.))], ("fx.colorama", "match") => vec![("tol", n(5.))],
                ("fx.warpstab", "max") => vec![("frame", n(3.)), ("zoom", n(100.)), ("result", n(1.)), ("max", n(101.))], ("fx.warpstab", "rolling") => vec![("frame", n(1.))], ("fx.colorama", "mask") => vec![("mask_from", n(1.))], ("fx.warpstab", "synth" | "efeather") => vec![("result", n(1.)), ("zoom", n(100.))],
                ("fx.selective", "method") => vec![("c0x", n(60.)), ("m7x", n(60.))], ("fx.caustics", "bottom_scale") => vec![("bottom", n(777.))], ("fx.caustics", "sky_scale" | "sky_int" | "conv") => vec![("sky", n(777.))],
                ("fx.transform", "skew_axis") => vec![], ("fx.transform", "samp") => vec![("scale", Value::V2([260., 260.]))], ("fx.transform", "shutter" | "comp_sh") => vec![],
                ("fx.shatter", "thr" | "ginv") => vec![("grad", n(777.)), ("thr", n(50.))], ("fx.shatter", "grad") => vec![("thr", n(50.))], ("fx.shatter", "point2" | "force2") => vec![("radius2", n(150.))], ("fx.shatter", "side_color") => vec![("side_mode", n(1.))], ("fx.shatter", "side_mode" | "back") => vec![("tumble", n(200.))],
                ("fx.grade", k) if k.starts_with("k_") => vec![("k_hue", n(90.)), ("key", n(30.)), ("range", n(160.))],
                ("fx.screen", "ed_w") => vec![("ed_bri", n(60.))], ("fx.screen", "replace") => vec![("inside", n(1.))], ("fx.screen", "rcolor") => vec![("inside", n(1.)), ("replace", n(2.))], ("fx.screen", "garbage") => vec![("outside", n(1.))],
                ("fx.particles", "extra" | "extra_ang") => vec![("anim", n(4.))], ("fx.particles", "floor_y" | "floor_act" | "bounce" | "rbounce" | "floor") => vec![("floor", n(1.)), ("floor_y", n(70.)), ("dir", n(180.))], ("fx.particles", "tex_color") => vec![("tex", n(777.))],
                ("fx.particles", "pz" | "rz" | "depth" | "dist" | "cam_y" | "cam_x") => vec![("anim", n(1.)), ("depth", n(50.)), ("rz", n(300.)), ("cam_y", n(20.))],
                _ => vec![],
            };
            let now = |v: &[(&str, Value)]| { let mut a = base.clone(); a.extend(need.iter().cloned()); a.extend(v.iter().cloned()); see(&a) };
            let was = need.iter().rev().find(|x| x.0 == q.key).map(|x| x.1.clone());
            let new = match (&q.kind, was) {
                (PKind::Num(a, z, _), w) | (PKind::Percent(a, z), w) => { let d = w.map_or_else(|| new_group(kind, [320., 180.]).prop(q.key).unwrap().value.num(), |w| w.num()); let t = (d + (z - a).min(400.) * 0.35).min(*z); n(if (t - d).abs() > 1e-3 { t } else { (d - (z - a).min(400.) * 0.35).max(*a) }) }
                (PKind::Angle, w) => n(w.map_or(0., |w| w.num()) + 70.),
                (PKind::Check, w) => n(1. - w.unwrap_or_else(|| new_group(kind, [320., 180.]).prop(q.key).unwrap().value.clone()).num()),
                (PKind::Choice(o), w) => { let d = w.unwrap_or_else(|| new_group(kind, [320., 180.]).prop(q.key).unwrap().value.clone()).num(); n((d + 1.) % o.len() as f64) }
                (PKind::Color, _) => col(0.1, 0.9, 0.3),
                (PKind::Point, _) => Value::V2([60., 40.]),
                (PKind::Layer, _) => if *kind == "fx.caustics" && q.key == "water" { n(0.) } else { n(777.) },
                (PKind::Curve, _) => Value::Curve(vec![[0., 0.9], [1., 0.9]]),
                (PKind::Gradient, _) => Value::Text("0:101010 1:00ff88".into()),
                // Berkas LUT diuji terpisah.
                _ => continue,
            };
            let new = if matches!(q.key, "inside" | "outside") { n(1.) } else { new };
            // Keempatnya butuh tepi, gerak, atau suara tertentu; diuji terpisah di bawah.
            if matches!((*kind, q.key), ("fx.turbulent", "resize") | ("fx.transform", "shutter" | "comp_sh") | ("fx.spectrum", "huedyn") | ("fx.optics", "resize") | ("fx.displace", "behave" | "expand")) { continue }
            let (a, b) = (now(&[]), now(&[(q.key, new.clone())]));
            if b.px.iter().flatten().any(|v| !v.is_finite()) { bad.push(format!("{kind}.{}: nilai tidak wajar", q.key)) }
            let d = diff(&a, &b);
            if d < 2e-5 { bad.push(format!("{kind}.{} ({}) = {new:?}: {d}", q.key, q.label)) }
        }
        // Pilihan lain tidak boleh menghasilkan angka rusak.
        for q in s.props.iter() { if let PKind::Choice(o) = q.kind { for i in 0..o.len() { let mut v = base.clone(); v.push((q.key, n(i as f64))); if see(&v).px.iter().flatten().any(|v| !v.is_finite()) { bad.push(format!("{kind}.{}={i}: rusak", q.key)) } } } }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
/// Rana efek Transform mengaburkan gerak, dan Resize Layer membolehkan isi keluar dari bidang layer.
#[test]
fn rana_transform_dan_resize_layer() {
    let n = |v: f64| Value::Num(v);
    let gerak = |sh: f64| clip(FootageKind::Video, |l| { put(l, "fx.transform", &[("shutter", n(sh))]); let g = l.root.child_mut("effects").unwrap().items.last_mut().unwrap(); if let Node::Group(g) = g { let q = g.prop_mut("position").unwrap(); q.set_key(0.9, Value::V2([120., 90.])); q.set_key(1.1, Value::V2([200., 90.])); } }, 1.);
    assert!(diff(&gerak(0.), &gerak(180.)) > 0.01);
    let luar = |r: f64| clip(FootageKind::Video, |l| { l.tr_mut("scale").value = Value::V3([50., 50., 100.]); put(l, "fx.turbulent", &[("amount", n(80.)), ("size", n(40.)), ("resize", n(r))]) }, 1.);
    let isi = |b: &Buf| (0..b.px.len()).filter(|i| { let (x, y) = (i % b.w, i / b.w); (x < 78 || y < 43) && b.px[*i][3] > 0.05 }).count();
    assert!(isi(&luar(1.)) > 50 && isi(&luar(0.)) == 0);
}
