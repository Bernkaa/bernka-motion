//! Memuat plugin contoh lewat proses terpisah, persis seperti di aplikasi.
use bm_core::*;
use bm_render::{Buf, ContentCache, NoMedia, Renderer};
use std::sync::Once;

const GAIN: &str = "fx.ofx:id.bernka.uji.gain";
const ECHO: &str = "fx.ofx:id.bernka.uji.echo";
/// Susun bundle seperti plugin sungguhan lalu pindai.
fn setup() {
    static O: Once = Once::new();
    O.call_once(|| {
        std::env::set_var("BERNKA_OFX", env!("CARGO_BIN_EXE_bernka-ofx"));
        let name = format!("{}uji_ofx{}", std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
        let me = std::env::current_exe().unwrap();
        let lib = me.ancestors().map(|d| d.join("examples").join(&name)).find(|p| p.is_file()).expect("contoh plugin belum dibangun");
        let d = std::env::temp_dir().join(format!("bm-ofx-uji-{}", std::process::id()));
        let arch = if cfg!(windows) { "Win64" } else if cfg!(target_os = "macos") { "MacOS" } else { "Linux-x86-64" };
        let b = d.join("Merek Ä").join("Uji.ofx.bundle").join("Contents").join(arch);
        std::fs::create_dir_all(&b).unwrap();
        std::fs::copy(lib, b.join("Uji.ofx")).unwrap();
        std::fs::write(d.join("rusak.ofx"), b"bukan plugin").unwrap();
        let c = d.join("cache.json");
        let (k, left) = bm_ofx::quick(&c, std::slice::from_ref(&d));
        assert!(k.is_empty() && left.len() == 2, "{left:?}");
        let v = bm_ofx::scan(&c, k, &left);
        assert_eq!(v.iter().filter(|f| f.scan.is_ok()).count(), 1, "{v:?}");
        // Kedua kali langsung dari catatan.
        let (k, left) = bm_ofx::quick(&c, &[d]);
        assert!(k.len() == 2 && left.is_empty());
    });
}
fn scene(kind: &str, f: impl FnOnce(&mut Group)) -> (Project, u64) {
    setup();
    let s = [80., 60.];
    let mut p = Project::default();
    let mut c = Comp::new(80, 60, 10., 4.);
    let mut l = Layer::new("L", LayerKind::Solid, 4., s);
    let g = l.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2(s);
    let q = g.prop_mut("color").unwrap();
    q.set_key(0., Value::Color([0., 0.4, 0.8, 1.]));
    q.set_key(1., Value::Color([1., 0.4, 0.8, 1.]));
    l.tr_mut("anchor").value = Value::V3([40., 30., 0.]);
    let mut e = new_group(kind, s);
    f(&mut e);
    l.root.child_mut("effects").unwrap().items.push(Node::Group(e));
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    (p, id)
}
fn draw(p: &Project, id: u64, t: f64, s: f32) -> Buf {
    Renderer::new(p, &NoMedia, &ContentCache::default()).frame(id, t, s, false)
}
fn plain(t: f64) -> [f32; 4] {
    let (mut p, id) = scene(GAIN, |_| {});
    let ItemKind::Comp(c) = &mut p.item_mut(id).unwrap().kind else { panic!() };
    c.layers[0].root.child_mut("effects").unwrap().items.clear();
    draw(&p, id, t, 1.).px[0]
}
#[test]
fn gain_runs_and_axes_point_the_right_way() {
    let (p, id) = scene(GAIN, |_| {});
    let src = plain(0.);
    for s in [1., 0.5] {
        let b = draw(&p, id, 0., s);
        assert_eq!((b.w, b.h), ((80. * s) as usize, (60. * s) as usize));
        for c in 0..3 { assert!((b.px[0][c] - src[c] * 0.5).abs() < 1e-5) }
        // (0,25; 0,75) dari bawah = seperempat dari atas.
        let q = b.px[(15. * s) as usize * b.w + (20. * s) as usize];
        assert_eq!(q, [1.; 4], "skala {s}");
        assert_ne!(b.px[(45. * s) as usize * b.w + (20. * s) as usize], [1.; 4]);
    }
}
#[test]
fn other_frames_and_animated_values_are_served() {
    let (p, id) = scene(ECHO, |g| { let q = g.prop_mut("kuat").unwrap(); q.set_key(0., Value::Num(0.)); q.set_key(1., Value::Num(1.)); });
    let g = p.comp(id).unwrap().layers[0].effects().next().unwrap().prop("kuat").unwrap().at(0.7).num() as f32;
    let (b, want) = (draw(&p, id, 0.2, 1.), plain(0.7));
    for c in 0..3 { assert!((b.px[100][c] - want[c] * g).abs() < 2e-3, "{:?} {want:?} {g}", b.px[100]) }
}
#[test]
fn a_crashing_plugin_never_takes_the_app_down() {
    let (p, id) = scene(GAIN, |g| g.prop_mut("mode").unwrap().value = Value::Num(1.));
    let src = plain(0.);
    // Gambar masuk diteruskan dan galatnya dilaporkan.
    assert_eq!(draw(&p, id, 0., 1.).px[0], src);
    let (p, id) = scene(GAIN, |g| g.prop_mut("mode").unwrap().value = Value::Num(2.));
    assert_eq!(draw(&p, id, 0., 1.).px[0], src);
    // Setelah itu plugin yang sama tetap bisa dipakai lagi.
    let (p, id) = scene(GAIN, |_| {});
    assert!((draw(&p, id, 0., 1.).px[0][1] - src[1] * 0.5).abs() < 1e-5);
}
#[test]
fn a_button_can_change_other_parameters() {
    let (p, id) = scene(GAIN, |_| {});
    let (m, k) = (NoMedia, ContentCache::default());
    let r = Renderer::new(&p, &m, &k);
    let c = p.comp(id).unwrap();
    let (l, g) = (&c.layers[0], c.layers[0].effects().next().unwrap());
    let cx = bm_render::fx::Ctx { r: &r, comp: c, layer: l, t: 0., size: [80., 60.], depth: 0, index: 0 };
    let v = bm_ofx::changed(g, &r.params(c, l, g, 0.), &cx, "tombol").unwrap();
    assert_eq!(v, [("gain".to_string(), Value::Num(0.125))]);
}
#[test]
fn many_frames_at_once() {
    let (p, id) = scene(GAIN, |_| {});
    std::thread::scope(|s| for i in 0..6 {
        let p = &p;
        s.spawn(move || for k in 0..5 { let t = (i * 5 + k) as f64 / 10.; let b = draw(p, id, t, 1.); assert!((b.px[0][1] - 0.5 * plain(t)[1]).abs() < 1e-5) });
    });
}
#[test]
fn projects_keep_missing_plugins() {
    let (p, id) = scene(GAIN, |g| g.prop_mut("gain").unwrap().value = Value::Num(3.));
    let mut p = p;
    let ItemKind::Comp(c) = &mut p.item_mut(id).unwrap().kind else { panic!() };
    c.layers[0].root.child_mut("effects").unwrap().items.iter_mut().for_each(|n| if let Node::Group(g) = n { g.kind = "fx.ofx:tidak.ada".into() });
    let q = Project::from_json(&p.to_json()).unwrap();
    assert_eq!(bm_ofx::missing(&q), ["Uji Gain"]);
    assert_eq!(q.comp(id).unwrap().layers[0].effects().next().unwrap().prop("gain").unwrap().value.num(), 3.);
    assert_eq!(draw(&q, id, 0., 1.).px[0], plain(0.));
}
