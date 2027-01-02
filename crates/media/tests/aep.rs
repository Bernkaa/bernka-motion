//! Impor proyek After Effects. Berkas ujinya dirakit di sini menurut susunan RIFX yang terdokumentasi.
use bm_core::*;
use bm_media::aep::parse;

fn ch(id: &str, d: Vec<u8>) -> Vec<u8> {
    let mut v = id.as_bytes().to_vec();
    v.extend((d.len() as u32).to_be_bytes());
    let odd = d.len() % 2 == 1;
    v.extend(d);
    if odd { v.push(0) }
    v
}
fn list(t: &str, kids: &[Vec<u8>]) -> Vec<u8> {
    ch("LIST", [t.as_bytes().to_vec(), kids.concat()].concat())
}
fn utf(s: &str) -> Vec<u8> {
    ch("Utf8", s.as_bytes().to_vec())
}
fn name(s: &str) -> Vec<u8> {
    let mut d = s.as_bytes().to_vec();
    d.resize(40, 0);
    ch("tdmn", d)
}
struct B(Vec<u8>);
impl B {
    fn new(n: usize) -> B { B(vec![0; n]) }
    fn u32(mut self, i: usize, v: u32) -> B { self.0[i..i + 4].copy_from_slice(&v.to_be_bytes()); self }
    fn u16(mut self, i: usize, v: u16) -> B { self.0[i..i + 2].copy_from_slice(&v.to_be_bytes()); self }
    fn u8(mut self, i: usize, v: u8) -> B { self.0[i] = v; self }
    fn f32(self, i: usize, v: f32) -> B { self.u32(i, v.to_bits()) }
    fn f64(mut self, i: usize, v: f64) -> B { self.0[i..i + 8].copy_from_slice(&v.to_be_bytes()); self }
    fn f64s(mut self, i: usize, v: &[f64]) -> B { for (k, x) in v.iter().enumerate() { self = self.f64(i + 8 * k, *x) } self }
}
const SCALE: u32 = 25600;
fn head(n: u8, spatial: bool, expr: bool) -> Vec<u8> {
    ch("tdb4", B::new(124).u8(0, 0xdb).u8(1, 0x99).u8(3, n).u8(7, spatial as u8 * 3).u32(12, SCALE).u8(120, expr as u8).0)
}
fn flag(v: u32) -> Vec<u8> { ch("tdsb", v.to_be_bytes().to_vec()) }
fn still(m: &str, v: &[f64]) -> Vec<u8> {
    [name(m), list("tdbs", &[flag(1), head(v.len() as u8, false, false), ch("cdat", B::new(8 * v.len()).f64s(0, v).0)])].concat()
}
fn recs(v: Vec<Vec<u8>>) -> Vec<u8> {
    let (n, z) = (v.len() as u32, v[0].len() as u32);
    list("list", &[ch("lhd3", B::new(52).u32(0, 0x00d0_0bee).u32(8, n).u32(16, z).0), ch("ldat", v.concat())])
}
/// Keyframe biasa satu komponen: waktu, masuk, keluar, nilai, [kecepatan masuk, pengaruh masuk, kecepatan keluar, pengaruh keluar].
fn k1(t: f64, i: u8, o: u8, v: f64, e: [f64; 4]) -> Vec<u8> {
    B::new(48).u32(0, (t * SCALE as f64) as u32).u8(4, i).u8(5, o).f64(8, v).f64s(16, &e).0
}
fn k3(t: f64, i: u8, o: u8, v: [f64; 3], e: [f64; 4], a: [f64; 3], b: [f64; 3]) -> Vec<u8> {
    B::new(128).u32(0, (t * SCALE as f64) as u32).u8(4, i).u8(5, o).f64s(24, &e).f64s(56, &v).f64s(80, &a).f64s(104, &b).0
}
fn group(m: &str, kids: &[Vec<u8>]) -> Vec<u8> {
    [name(m), list("tdgp", &[vec![flag(1)], kids.to_vec(), vec![name("ADBE Group End")]].concat())].concat()
}
struct L { id: u32, src: u32, kind: u32, parent: u32, matte: (u8, u32), b: [u8; 3], blend: u8 }
const L0: L = L { id: 0, src: 0, kind: 0, parent: 0, matte: (0, 0), b: [0, 0, 7], blend: 2 };
fn layer(l: L, label: &str, kids: &[Vec<u8>]) -> Vec<u8> {
    let h = B::new(164).u32(0, l.id).u32(8, 1).u32(12, SCALE).u32(16, SCALE).u32(20, 0).u32(24, SCALE).u32(28, 3 * SCALE).u32(32, SCALE).u8(37, l.b[0]).u8(38, l.b[1]).u8(39, l.b[2])
        .u32(40, l.src).u8(99, l.blend).u8(107, l.matte.0).u32(108, 1).u32(128, l.kind).u32(132, l.parent).u32(160, l.matte.1).0;
    list("Layr", &[ch("ldta", h), utf(label), list("tdgp", &[vec![flag(1)], kids.to_vec(), vec![name("ADBE Group End")]].concat())])
}
fn item(kind: u16, id: u32, label: &str, kids: &[Vec<u8>]) -> Vec<u8> {
    list("Item", &[vec![ch("idta", B::new(84).u16(0, kind).u32(16, id).0), utf(label)], kids.to_vec()].concat())
}
fn comp(id: u32, label: &str, layers: &[Vec<u8>]) -> Vec<u8> {
    let c = B::new(204).u32(4, 1024).u32(8, SCALE).u32(36, u32::MAX).u32(44, 5 * SCALE).u32(48, SCALE).u8(52, 255).u16(140, 1920).u16(142, 1080).u32(144, 1).u32(148, 1).u32(172, 180).0;
    item(4, id, label, &[vec![ch("cdta", c)], layers.to_vec()].concat())
}
fn solid(id: u32, w: u32, h: u32, n: &str) -> Vec<u8> {
    let mut o = B::new(282).f32(10, 1.).f32(14, 1.).f32(18, 0.5).f32(22, 0.).0;
    o[..4].copy_from_slice(b"Soli");
    o[26..26 + n.len()].copy_from_slice(n.as_bytes());
    item(7, id, "", &[list("Pin ", &[ch("sspc", B::new(222).u32(30, w).u32(34, h).0), ch("opti", o)])])
}
fn file(items: &[Vec<u8>]) -> Vec<u8> {
    let body = [b"Egg!".to_vec(), list("Fold", items)].concat();
    [b"RIFX".to_vec(), (body.len() as u32).to_be_bytes().to_vec(), body, b"<?xpacket?>".to_vec()].concat()
}
fn sample() -> Vec<u8> {
    let tr = group("ADBE Transform Group", &[
        still("ADBE Anchor Point", &[0.1, 0.2, 0.]),
        [name("ADBE Position"), list("tdbs", &[flag(1), head(3, true, false), recs(vec![
            k3(0., 1, 2, [100., 200., 0.], [0., 0., 0., 0.5], [0.; 3], [0., -100., 0.]), k3(2., 2, 1, [500., 200., 0.], [0., 0.5, 0., 0.], [0., -100., 0.], [0.; 3]),
        ])])].concat(),
        still("ADBE Scale", &[0.5, 0.25, 1.]),
        [name("ADBE Opacity"), list("tdbs", &[flag(1), head(1, false, true), recs(vec![k1(0., 1, 2, 0., [0., 0., 0.2, 0.5]), k1(1., 2, 3, 1., [0., 0.25, 0., 0.]), k1(2., 3, 1, 0.5, [0.; 4])]), utf("value * 1")])].concat(),
    ]);
    // Persegi 40 x 20 di dalam kotak pecahan.
    let corner = [[0f32, 0.], [1., 0.], [1., 1.], [0., 1.]];
    let pts: Vec<Vec<u8>> = (0..4).flat_map(|i| [corner[i], corner[i], corner[(i + 1) % 4]]).map(|p| B::new(8).f32(0, p[0]).f32(4, p[1]).0).collect();
    let shape = list("shap", &[ch("shph", B::new(24).f32(4, 0.1).f32(8, 0.1).f32(12, 0.5).f32(16, 0.3).0), recs(pts)]);
    let mask = [name("ADBE Mask Parade"), list("tdgp", &[flag(1), ch("mkif", B::new(48).u8(0, 1).u32(4, 2).0), name("ADBE Mask Atom"), list("tdgp", &[flag(1), ch("tdsn", utf("Lubang")),
        name("ADBE Mask Shape"), list("om-s", &[list("tdbs", &[flag(1), head(1, true, false)]), list("omks", &[shape])]), still("ADBE Mask Feather", &[8., 8.]), still("ADBE Mask Opacity", &[0.5]), name("ADBE Group End")]), name("ADBE Group End")])].concat();
    let part = |v: &[&str]| list("parT", &v.iter().flat_map(|n| [name(n), ch("pard", vec![0; 148])]).collect::<Vec<_>>());
    let fx = |m: &str, n: &str, p: Vec<u8>, v: &[Vec<u8>]| [name(m), list("sspc", &[ch("fnam", utf(n)), p, list("tdgp", &[vec![flag(1)], v.to_vec()].concat())])].concat();
    let effects = group("ADBE Effect Parade", &[
        fx("ADBE Gaussian Blur 2", "Gaussian Blur", part(&[]), &[still("ADBE Gaussian Blur 2-0001", &[40.])]),
        // Nomor Fill tidak berurutan, persis seperti di After Effects.
        fx("ADBE Fill", "Fill", part(&["ADBE Fill-0000", "ADBE Fill-0001", "ADBE Fill-0007", "ADBE Fill-0002", "ADBE Fill-0006", "ADBE Fill-0003", "ADBE Fill-0004", "ADBE Fill-0005"]), &[still("ADBE Fill-0002", &[255., 0., 255., 51.])]),
        fx("XX Buatan Lain", "Efek Asing", part(&[]), &[]),
    ]);
    let cos = b"<< /0 << /1 << /0 [ << /0 << /0 (\xfe\xff\0P\0o\0p\0p\0i\0n\0s\0-\0B\0o\0l\0d) >> >> ] >> >> /1 << /1 [ << /0 << /0 (\xfe\xff\0H\0a\0l\0o\0\r\0A\0\\(\0B\0\r) /5 << /0 [ << /0 << /0 << /5 << /0 2 >> >> >> /1 9 >> ] >> /6 << /0 [ << /0 << /0 << /6 << /0 0 /1 60 /4 false /5 90 /8 50 /53 << /0 << /1 [ 1 1 0.5 0 ] >> >> /56 true /57 false >> >> >> /1 9 >> ] >> >> >> ] >> >>".to_vec();
    // Kamus "/0 << /0 [...] >>" pada font memakai jalur /0/1/0[i]/0/0/0.
    let cos = String::from_utf8_lossy(&cos.iter().map(|c| if *c == 0xfe { 1 } else if *c == 0xff { 2 } else { *c }).collect::<Vec<_>>()).replace("[ << /0 << /0 (\u{1}\u{2}\0P", "[ << /0 << /0 << /0 (\u{1}\u{2}\0P").replace("d) >> >> ] >>", "d) >> >> >> ] >>");
    let cos: Vec<u8> = cos.bytes().map(|c| match c { 1 => 0xfe, 2 => 0xff, c => c }).collect();
    let text = group("ADBE Text Properties", &[[name("ADBE Text Document"), list("btds", &[list("tdbs", &[flag(1)]), list("btdk", &[cos])])].concat()]);
    let shapes = [name("ADBE Root Vectors Group"), list("tdgp", &[flag(0x401), group("ADBE Vector Group", &[
        group("ADBE Vectors Group", &[group("ADBE Vector Shape - Rect", &[still("ADBE Vector Rect Size", &[400., 300.])]), group("ADBE Vector Graphic - Fill", &[still("ADBE Vector Fill Color", &[255., 0., 255., 0.])]), group("ADBE Vector Filter - Trim", &[still("ADBE Vector Trim End", &[70.])])]),
        group("ADBE Vector Transform Group", &[still("ADBE Vector Scale", &[50., 80.])]),
    ])])].concat();
    file(&[
        item(1, 1, "Solids", &[list("Sfdr", &[solid(2, 200, 100, "Merah"), solid(3, 100, 100, "Null 1")])]),
        comp(10, "Dalam", &[layer(L { id: 20, src: 2, ..L0 }, "", &[])]),
        comp(11, "Utama", &[
            layer(L { id: 30, kind: 3, b: [0, 0, 0x87], ..L0 }, "Judul", &[text]),
            layer(L { id: 31, src: 2, parent: 32, blend: 6, b: [1, 0, 0x0f], ..L0 }, "Kotak", &[mask, effects, tr]),
            layer(L { id: 32, src: 3, b: [0, 0x80, 7], ..L0 }, "", &[]),
            layer(L { id: 33, src: 10, matte: (4, 31), ..L0 }, "", &[]),
            layer(L { id: 34, kind: 4, b: [0, 0, 0x87], ..L0 }, "Bentuk", &[shapes]),
            layer(L { id: 35, kind: 2, b: [0, 0x44, 7], ..L0 }, "", &[group("ADBE Camera Options Group", &[still("ADBE Camera Zoom", &[2000.])])]),
        ]),
    ])
}
fn open(d: &[u8]) -> (Project, u64, Vec<String>) {
    let s = parse(d, None).unwrap();
    let p = Project { items: s.items.into_iter().map(|(id, name, kind, folder)| std::sync::Arc::new(Item { id, name, folder, kind, label: 0, note: String::new() })).collect(), ..Project::default() };
    (p, s.root, s.notes)
}
fn near(a: f64, b: f64) { assert!((a - b).abs() < 1e-6, "{a} != {b}") }

#[test]
fn project_structure_and_switches() {
    let (p, root, notes) = open(&sample());
    assert_eq!(p.item(root).unwrap().name, "Utama");
    assert!(!p.items.iter().any(|i| i.kind == ItemKind::Folder), "folder Solids tidak diperlukan");
    let c = p.comp(root).unwrap();
    assert_eq!((c.w, c.h, c.layers.len()), (1920, 1080, 6));
    (near(c.fps, 25.), near(c.dur, 5.), near(c.bg[0], 1.));
    let (k, n, m) = (&c.layers[1], &c.layers[2], &c.layers[3]);
    assert_eq!((k.kind.clone(), n.kind.clone()), (LayerKind::Solid, LayerKind::Null));
    assert_eq!((k.parent, k.blend, k.motion_blur, n.name.as_str()), (Some(n.id), Blend::Screen, true, "Null 1"));
    assert_eq!(m.matte, Some(Matte { layer: k.id, mode: MatteMode::LumaInv }));
    assert!(matches!(m.kind, LayerKind::Item(i) if p.item(i).unwrap().name == "Dalam"));
    // Titik masuk dan keluar tersimpan relatif terhadap awal layer.
    (near(k.start, 1.), near(k.tin, 1.), near(k.tout, 4.));
    assert!(notes.iter().any(|n| n.contains("Efek Asing")), "{notes:?}");
    let cam = c.layers[5].root.child("camera").unwrap();
    near(cam.prop("zoom").unwrap().value.num(), 2000.);
}
#[test]
fn transform_keys_and_ease() {
    let (p, root, _) = open(&sample());
    let l = &p.comp(root).unwrap().layers[1];
    assert_eq!(l.tr("anchor").value, Value::V3([20., 20., 0.]));
    assert_eq!(l.tr("scale").value, Value::V3([50., 25., 100.]));
    let o = l.tr("opacity");
    assert_eq!(o.keys.iter().map(|k| k.interp).collect::<Vec<_>>()[..2], [Interp::Bezier, Interp::Hold]);
    // Kecepatan 20%/dtk dengan pengaruh 50% selama 1 dtk menuju 100%: gagang setinggi 0,1.
    (near(o.keys[0].hout.x, 0.5), near(o.keys[0].hout.y, 0.1), near(o.keys[1].hin.x, 0.25), near(o.keys[1].hin.y, 0.));
    assert_eq!(o.expr.as_deref(), Some("value * 1"));
    let q = l.tr("position");
    assert_eq!((q.keys[0].to, q.keys[1].ti), (Some([0., -100., 0.]), Some([0., -100., 0.])));
    // Lintasan lengkung simetris: di tengah waktu tepat di puncaknya.
    let v = q.at(1.).v3();
    assert!((v[0] - 300.).abs() < 0.5 && (v[1] - 125.).abs() < 0.5, "{v:?}");
}
#[test]
fn masks_effects_text_and_shapes() {
    let (p, root, _) = open(&sample());
    let c = p.comp(root).unwrap();
    let k = &c.layers[1];
    let m = k.masks().next().unwrap();
    assert_eq!((m.name.as_str(), m.prop("mode").unwrap().value.num(), m.prop("invert").unwrap().value.num(), m.prop("opacity").unwrap().value.num()), ("Lubang", 1., 1., 50.));
    let Value::Path(b) = &m.prop("path").unwrap().value else { panic!() };
    assert!(b.closed && b.pts.len() == 4);
    (near((b.pts[2].p[0] * 100.).round(), 10000.), near((b.pts[2].p[1] * 100.).round(), 3000.));
    assert!(b.pts.iter().all(|q| q.i.iter().chain(&q.o).all(|v| v.abs() < 1e-4)));
    let fx: Vec<_> = k.effects().collect();
    assert_eq!(fx.iter().map(|g| g.kind.as_str()).collect::<Vec<_>>(), ["fx.gaussian", "fx.fill"]);
    assert_eq!((fx[0].prop("radius").unwrap().value.num(), fx[0].prop("edge").unwrap().value.num()), (40., 1.));
    assert_eq!(fx[1].prop("color").unwrap().value, Value::Color([0., 1., 0.2, 1.]));
    let t = c.layers[0].root.child("text").unwrap();
    assert_eq!(t.prop("text").unwrap().value, Value::Text("Halo\nA(B".into()));
    assert_eq!(t.prop("font").unwrap().value, Value::Text("Poppins Bold".into()));
    (near(t.prop("size").unwrap().value.num(), 60.), near(t.prop("leading").unwrap().value.num(), 150.), near(t.prop("align").unwrap().value.num(), 1.), near(t.prop("tracking").unwrap().value.num(), 50.));
    assert_eq!(t.prop("fill").unwrap().value, Value::Color([1., 0.5, 0., 1.]));
    let g = c.layers[4].root.child("contents").unwrap().groups().next().unwrap();
    assert_eq!(g.groups().map(|g| g.kind.as_str()).collect::<Vec<_>>(), ["shape.rect", "shape.fill", "shape.trim", "shape.transform"]);
    assert_eq!(g.groups().last().unwrap().prop("scale").unwrap().value, Value::V2([50., 80.]));
}
#[test]
fn imported_project_renders_and_saves() {
    let (p, root, _) = open(&sample());
    let q = Project::from_json(&p.to_json()).unwrap();
    assert_eq!(q.to_json(), p.to_json());
    let b = bm_render::Renderer::new(&p, &bm_media::MediaStore::default(), &bm_render::ContentCache::default()).shown(root, 2., 0.25, true);
    assert!(b.px.iter().any(|x| x[3] > 0.5));
}
#[test]
fn same_result_from_the_xml_form() {
    // Pohon yang sama ditulis sebagai .aepx.
    fn x(d: &[u8], o: &mut String) {
        let mut i = 0;
        while i + 8 <= d.len() {
            let n = u32::from_be_bytes(d[i + 4..i + 8].try_into().unwrap()) as usize;
            let (id, b) = (std::str::from_utf8(&d[i..i + 4]).unwrap(), &d[i + 8..i + 8 + n]);
            let hex = |b: &[u8]| b.iter().map(|c| format!("{c:02x}")).collect::<String>();
            match id {
                "LIST" if &b[..4] == b"btdk" => *o += &format!("<btdk bdata=\"{}\"/>", hex(&b[4..])),
                "LIST" => { let t = std::str::from_utf8(&b[..4]).unwrap().trim(); *o += &format!("<{t}>"); x(&b[4..], o); *o += &format!("</{t}>") }
                "tdsn" | "fnam" => { *o += &format!("<{id}>"); x(b, o); *o += &format!("</{id}>") }
                "Utf8" => *o += &format!("<string>{}</string>", std::str::from_utf8(b).unwrap()),
                _ => *o += &format!("<{id} bdata=\"{}\"/>", hex(b)),
            }
            i += 8 + n + n % 2;
        }
    }
    let d = sample();
    let n = u32::from_be_bytes(d[4..8].try_into().unwrap()) as usize;
    let mut o = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?><AfterEffectsProject xmlns=\"http://www.adobe.com/products/aftereffects\">");
    x(&d[12..8 + n], &mut o);
    o += "</AfterEffectsProject>";
    let (a, b) = (open(&d), open(o.as_bytes()));
    let sig = |p: &Project| p.items.iter().filter_map(|i| if let ItemKind::Comp(c) = &i.kind { Some(c.layers.iter().map(|l| (l.name.clone(), l.tr("position").value.clone(), l.effects().count(), l.masks().count())).collect::<Vec<_>>()) } else { None }).collect::<Vec<_>>();
    assert_eq!(sig(&a.0), sig(&b.0));
    assert_eq!(a.2, b.2);
}
#[test]
fn damaged_files_never_crash() {
    let d = sample();
    for i in 0..300 { let _ = parse(&d[..d.len() * i / 300], None); }
    let mut r = 7u64;
    let mut next = || { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r as usize };
    for _ in 0..3000 {
        let mut v = d.clone();
        for _ in 0..1 + next() % 6 { let i = next() % v.len(); v[i] = next() as u8 }
        if let Ok(s) = parse(&v, None) { assert!(!s.items.is_empty()) }
    }
    for s in ["", "RIFX", "<AfterEffectsProject/>", "<AfterEffectsProject><Fold/></AfterEffectsProject>", "{}"] { assert!(parse(s.as_bytes(), None).is_err()) }
}
fn pard(kind: u32, label: &str, def: &[f64], max: f64) -> Vec<u8> {
    let mut b = B::new(148).u32(12, kind);
    b.0[16..16 + label.len()].copy_from_slice(label.as_bytes());
    let fx = |v: f64| (v * 65536.) as i32 as u32;
    b = match kind { 10 => b.f64(56, def[0]).f32(108, max as f32), 2 | 3 => b.u32(56, fx(def[0])).u32(128, fx(max)), 6 => b.u32(56, fx(def[0])).u32(60, fx(def[1])), 5 => { for i in 0..4 { b = b.u8(56 + i, def[i] as u8) } b } _ => b.u32(56, def[0] as u32) };
    ch("pard", b.0)
}
#[test]
fn effects_by_name_styles_and_collapse() {
    let par = |m: &str, k: u32, l: &str, d: &[f64], max: f64| [name(m), pard(k, l, d, max)].concat();
    let wave = [name("ADBE Wave Warp"), list("sspc", &[ch("fnam", utf("Wave Warp")), list("parT", &[
        par("ADBE Wave Warp-0000", 0, "", &[0.], 0.),
        par("ADBE Wave Warp-0001", 7, "Wave Type", &[1.], 0.), ch("pdnm", utf("Sine|Square|Triangle|Sawtooth|Circle|Semicircle|Uncircle|Noise|Smooth Noise")),
        par("ADBE Wave Warp-0002", 2, "Wave Height", &[10.], 1000.),
        par("ADBE Wave Warp-0003", 2, "Wave Width", &[40.], 1000.),
        par("ADBE Wave Warp-0004", 3, "Direction", &[90.], 0.),
        par("ADBE Wave Warp-0005", 7, "Pinning", &[1.], 0.), ch("pdnm", utf("None|All Edges")),
    ]), list("tdgp", &[flag(1), still("ADBE Wave Warp-0001", &[8.]), still("ADBE Wave Warp-0002", &[25.]), still("ADBE Wave Warp-0005", &[2.])])])].concat();
    let style = group("ADBE Layer Styles", &[
        group("dropShadow/enabled", &[still("dropShadow/distance", &[20.]), still("dropShadow/useGlobalAngle", &[0.]), still("dropShadow/localLightingAngle", &[90.])]),
        group("bevelEmboss/enabled", &[]),
    ]);
    let d = file(&[
        solid(2, 200, 100, "Merah"),
        comp(10, "Dalam", &[layer(L { id: 20, src: 2, ..L0 }, "", &[])]),
        comp(11, "Utama", &[layer(L { id: 30, src: 10, b: [0, 0, 0x87], ..L0 }, "", &[]), layer(L { id: 31, src: 2, ..L0 }, "", &[group("ADBE Effect Parade", &[wave]), style])]),
    ]);
    let (p, root, notes) = open(&d);
    let c = p.comp(root).unwrap();
    assert!(c.layers[0].collapse && !c.layers[1].collapse);
    let fx: Vec<_> = c.layers[1].effects().collect();
    assert_eq!(fx.iter().map(|g| g.kind.as_str()).collect::<Vec<_>>(), ["fx.wave", "fx.styles"]);
    let v = |g: &Group, k: &str| g.prop(k).unwrap().value.num();
    assert_eq!((v(fx[0], "type"), v(fx[0], "height"), v(fx[0], "width"), v(fx[0], "dir")), (4., 25., 40., 90.));
    let st: Vec<_> = fx[1].groups().collect();
    assert_eq!(st.iter().map(|g| g.kind.as_str()).collect::<Vec<_>>(), ["style.shadow", "style.bevel"]);
    assert_eq!((v(st[0], "dist"), v(st[0], "angle"), v(st[0], "global"), v(st[0], "opacity")), (20., 90., 0., 75.));
    // Pinning ikut terbawa sejak efeknya dilengkapi.
    assert!(v(fx[0], "pin") > 0. && !notes.iter().any(|n| n.contains("Pinning")), "{notes:?} {}", v(fx[0], "pin"));
}
