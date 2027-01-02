//! Skrip: bahasa yang sama dengan ekspresi, tetapi boleh mengubah proyek lewat objek bergaya After Effects
//! (`app.project`, `comp.layers.addText(...)`, `layer.property("Position").setValueAtTime(...)`, jendela ScriptUI).
//!
//! Skrip bekerja pada salinan proyek di thread sendiri. Aplikasi menerima hasilnya sebagai satu langkah Undo.
use super::*;
use crate::anim::{Handle, Interp, Key};
use crate::essential;
use crate::ops;
use crate::registry::{effects, new_group, Def, PKind};
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) const STOP: &str = "Skrip dihentikan";
/// Awalan kunci objek yang tidak tampak oleh `for..in`.
pub(super) const HIDE: char = '\u{1}';

/// Nama bawaan After Effects: (matchName, jenis grup di sini, [(matchName properti, kunci)]).
pub type Name = (String, &'static str, Vec<(String, &'static str)>);
/// Satu kendali jendela skrip, sudah siap digambar.
#[derive(Clone, Debug, Default)]
pub struct Ui {
    pub id: usize,
    pub kind: String,
    pub text: String,
    pub help: String,
    pub value: f64,
    pub min: f64,
    pub max: f64,
    pub pick: Option<usize>,
    pub items: Vec<String>,
    pub enabled: bool,
    pub visible: bool,
    pub row: bool,
    /// Jendela `dialog`: aplikasi menunggu sampai ditutup.
    pub modal: bool,
    pub multiline: bool,
    pub width: f64,
    pub kids: Vec<Ui>,
}
#[derive(Clone, Debug)]
pub enum Act { Click, Change, Close }
/// Jawaban pengguna: kendali, kejadian, dan isi semua kendali saat itu (id, teks, angka, pilihan).
pub struct Event { pub id: usize, pub act: Act, pub vals: Vec<(usize, String, f64, Option<usize>)>,
    /// Keadaan proyek terbaru bila pengguna sempat mengubahnya.
    pub state: Option<Out>,
}
/// Layanan dari aplikasi untuk skrip.
pub trait Io {
    fn alert(&self, _text: &str) {}
    fn confirm(&self, _text: &str) -> bool { false }
    fn prompt(&self, _text: &str, _value: &str) -> Option<String> { None }
    fn log(&self, _line: &str) {}
    /// Tampilkan jendela dan tunggu satu kejadian. `state` = keadaan proyek saat ini.
    fn show(&self, _w: &Ui, _state: &Out) -> Option<Event> { None }
    fn import(&self, _p: &mut Project, _path: &str) -> Result<u64, String> { Err("Impor tidak tersedia di sini".into()) }
    fn pick(&self, _save: bool, _title: &str) -> Option<String> { None }
    /// Skrip boleh menulis berkas (Preferences > Allow Scripts to Write Files).
    fn may_write(&self) -> bool { false }
}
/// Keadaan yang dibawa masuk dan keluar skrip.
#[derive(Clone)]
pub struct Out {
    pub proj: Project,
    pub comp: Option<u64>,
    pub layers: Vec<u64>,
    pub prop: Option<(u64, u64)>,
    /// Keyframe terpilih: layer, properti, nomor mulai 0.
    pub keys: Vec<(u64, u64, usize)>,
    pub items: Vec<u64>,
    pub time: f64,
    /// Komposisi yang dimasukkan ke Render Queue beserta berkas tujuannya.
    pub queue: Vec<(u64, Option<String>)>,
    pub label: String,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) enum H {
    App, Project, Queue, QueueItem(usize), Module(usize),
    /// Isi folder; `None` = seluruh proyek.
    Items(Option<u64>, bool),
    Item(u64), Layers(u64), Layer(u64, u64), Group(u64, u64, u64), Prop(u64, u64, u64), Marks(u64, u64),
    File(Rc<str>), Folder(Rc<str>), Ui(usize), Layout(usize), Sys,
}
struct Node0 { kind: String, up: Option<usize>, kids: Vec<usize>, vals: BTreeMap<String, V>, done: Option<f64> }
type Open = (Vec<String>, usize, String, bool);
pub(super) struct Host<'a> {
    s: RefCell<Out>,
    names: &'a [Name],
    io: &'a dyn Io,
    stop: &'a AtomicBool,
    own: RefCell<HashMap<usize, Rc<RefCell<BTreeMap<String, V>>>>>,
    ui: RefCell<Vec<Node0>>,
    open: RefCell<Vec<usize>>,
    files: RefCell<HashMap<String, Open>>,
    home: String,
    global: V,
    began: std::time::Instant,
}
impl Host<'_> {
    pub(super) fn tick(&self, n: &Cell<u32>) -> R<()> {
        n.set(n.get().wrapping_add(1));
        if n.get() & 255 == 0 && self.stop.load(Ordering::Relaxed) { return Err(STOP.into()) }
        Ok(())
    }
    /// Properti milik sebuah fungsi, misalnya `prototype`.
    pub(super) fn own(&self, f: &Rc<Fun>) -> Rc<RefCell<BTreeMap<String, V>>> { self.own.borrow_mut().entry(Rc::as_ptr(f) as usize).or_default().clone() }
}
/// Jalankan skrip. `Err` membawa pesan beserta nomor barisnya; perubahan sebelum galat tetap ada di `Out`.
pub fn run(src: &str, name: &str, start: Out, names: &[Name], io: &dyn Io, stop: &AtomicBool) -> (Out, Result<String, String>) {
    // Arahan `#target` dan `#include` milik ExtendScript; baris dipertahankan supaya nomornya cocok.
    let inc = src.lines().any(|l| l.trim_start().starts_with("#include") || l.trim_start().starts_with("//@include"));
    let src: String = src.trim_start_matches('\u{feff}').lines().map(|l| if l.trim_start().starts_with('#') { "\n".to_string() } else { format!("{l}\n") }).collect();
    let ast = match parse_as(&src, true) { Ok(a) => a, Err(e) => return (start, Err(e)) };
    if inc { io.log("#include dilewati: gabungkan isi berkasnya ke dalam skrip ini") }
    let (dp, dc) = (Project::default(), Comp::new(1, 1, 30., 1.));
    let dl = Layer::new("", LayerKind::Null, 1., [1.; 2]);
    let dq = Prop::new(0, "", Value::Num(0.));
    let env = Env { proj: &dp, comp: &dc, layer: &dl, prop: &dq, t: 0. };
    let host = Host { s: RefCell::new(start), names, io, stop, own: Default::default(), ui: Default::default(), open: Default::default(), files: Default::default(), home: name.into(), global: obj([]), began: std::time::Instant::now() };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    let vm = Vm { e: &env, base: RefCell::new(Value::Num(0.)), t: Cell::new(0.), steps: Cell::new(0), seed: Cell::new(hash(now)), calls: Cell::new(1), cid: 0, host: Some(&host), line: Cell::new(0) };
    let old = DEEP.replace(600);
    let sc = Rc::new(Scope::default());
    let mut last = V::U;
    let r = vm.block(&ast, &sc, &mut last).and_then(|_| vm.panels()).and_then(|_| if matches!(last, V::U) { Ok(String::new()) } else { vm.text(&last) }).map_err(|e| if e == STOP { e } else { format!("Baris {}: {e}", vm.line.get()) });
    DEEP.set(old);
    // Fungsi dan lingkupnya saling menunjuk; diputus supaya memorinya kembali.
    sc.vars.borrow_mut().clear();
    drop(vm);
    (host.s.into_inner(), r)
}
/// Tetapan bernama seperti `BlendingMode.ADD` berupa teks supaya bisa dibandingkan dengan nilai yang dibaca.
pub(super) fn constant(n: &str) -> bool { ENUMS.contains(&n) && n != "ScriptUI" }
fn h(x: H) -> V { V::H(x) }
fn nat(k: &str, x: &H) -> V { V::Nat(k.into(), Some(Box::new(V::H(x.clone())))) }
const ENUMS: &[&str] = &["KeyframeInterpolationType", "ParagraphJustification", "BlendingMode", "TrackMatteType", "MaskMode", "PropertyType", "PropertyValueType", "LayerQuality", "FrameBlendingType", "LightType", "AutoOrientType", "ImportAsType", "CloseOptions", "RQItemStatus", "FootageTimecodeDisplayStartType", "TimeDisplayType", "Language", "PurgeTarget", "ScriptUI", "LayerSamplingQuality", "AlphaMode", "FieldSeparationType", "PostRenderAction", "GetSettingsFormat"];
const CLASSES: &[&str] = &["CompItem", "FootageItem", "FolderItem", "AVLayer", "TextLayer", "ShapeLayer", "CameraLayer", "LightLayer", "ThreeDModelLayer", "AVItem", "Layer", "Property", "PropertyGroup", "PropertyBase", "MaskPropertyGroup", "Panel", "Function", "SolidSource", "FileSource", "PlaceholderSource"];
/// matchName grup dan properti yang tidak bergantung pada efek.
const GROUPS: &[(&str, &str)] = &[("ADBE Transform Group", "transform"), ("ADBE Effect Parade", "effects"), ("ADBE Mask Parade", "masks"), ("ADBE Root Vectors Group", "contents"), ("ADBE Vectors Group", "contents"), ("ADBE Text Properties", "text"), ("ADBE Text Animators", "animators"), ("ADBE Material Options Group", "material"), ("ADBE Camera Options Group", "camera"), ("ADBE Light Options Group", "light"), ("ADBE Audio Group", "audio"), ("ADBE Extrsn Options Group", "geometry"), ("ADBE Vector Transform Group", "shape.transform"), ("ADBE Vector Group", "shape.group"), ("ADBE Mask Atom", "mask"), ("ADBE Text Animator", "animator"), ("ADBE Layer Overrides", "essential"), ("ADBE Vector Shape - Group", "shape.path"), ("ADBE Vector Filter - Twist", "shape.twist"), ("ADBE Vector Filter - Wiggler", "shape.wigtf"), ("ADBE Text Selector", "sel.range")];
const PROPS: &[(&str, &str)] = &[("ADBE Anchor Point", "anchor"), ("ADBE Position", "position"), ("ADBE Position_0", "position_x"), ("ADBE Position_1", "position_y"), ("ADBE Position_2", "position_z"), ("ADBE Scale", "scale"), ("ADBE Orientation", "orientation"), ("ADBE Rotate X", "rotation_x"), ("ADBE Rotate Y", "rotation_y"), ("ADBE Rotate Z", "rotation"), ("ADBE Opacity", "opacity"), ("ADBE Mask Shape", "path"), ("ADBE Mask Feather", "feather"), ("ADBE Mask Opacity", "opacity"), ("ADBE Mask Offset", "expansion"), ("ADBE Text Document", "text"), ("ADBE Time Remapping", "time"), ("ADBE Audio Levels", "level"), ("ADBE Camera Zoom", "zoom"), ("ADBE Camera Focus Distance", "focus"), ("ADBE Camera Aperture", "aperture"), ("ADBE Light Intensity", "intensity"), ("ADBE Light Color", "color"), ("ADBE Light Cone Angle", "cone"), ("ADBE Vector Shape", "path"), ("ADBE Vector Anchor", "anchor"), ("ADBE Vector Position", "position"), ("ADBE Vector Scale", "scale"), ("ADBE Vector Rotation", "rotation"), ("ADBE Vector Group Opacity", "opacity"), ("ADBE Vector Skew", "skew"), ("ADBE Text Percent Start", "start"), ("ADBE Text Percent End", "end"), ("ADBE Text Percent Offset", "offset"), ("ADBE Text Position 3D", "position"), ("ADBE Text Scale 3D", "scale"), ("ADBE Text Opacity", "opacity"), ("ADBE Text Rotation", "rotation"), ("ADBE Text Anchor Point 3D", "anchor"), ("ADBE Text Tracking Amount", "tracking"), ("ADBE Text Fill Color", "color"), ("ADBE Text Blur", "blur")];
fn close(a: f64, b: f64) -> bool { (a - b).abs() < 1e-4 }
fn step(a: &Key, b: &Key) -> f64 { let (x, y) = (a.v.comps(), b.v.comps()); if x.len() == 1 && y.len() == 1 { y[0] - x[0] } else { a.v.dist(&b.v) } }
/// Satu ujung segmen a..a+1: kecepatan per detik dan pengaruh dalam persen.
fn ease(p: &mut Prop, a: usize, out: bool, sp: f64, x: f64) {
    if a + 1 >= p.keys.len() { return }
    let (s, x) = (step(&p.keys[a], &p.keys[a + 1]), (x / 100.).clamp(0.001, 1.));
    let dt = p.keys[a + 1].t - p.keys[a].t;
    let hd = Handle { x, y: if s.abs() < 1e-9 { 0. } else { sp * dt / s * x } };
    if p.keys[a].interp != Interp::Bezier {
        let third = Handle { x: 1. / 3., y: 1. / 3. };
        if p.keys[a].interp == Interp::Linear { p.keys[a].hout = third; p.keys[a + 1].hin = third }
        p.keys[a].interp = Interp::Bezier;
    }
    if out { p.keys[a].hout = hd } else { p.keys[a + 1].hin = hd }
}
fn suffix(s: &str) -> &str { s.rsplit('.').next().unwrap_or(s) }
/// Jalur berkas gaya ExtendScript (`/c/Users/...` atau `~/...`) menjadi jalur biasa.
fn path_of(s: &str) -> String {
    let s = s.replace("%20", " ");
    if let Some(r) = s.strip_prefix("~/") { if let Ok(h) = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")) { return format!("{}/{r}", h.replace('\\', "/")) } }
    let b = s.as_bytes();
    if cfg!(windows) && b.len() > 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b'/' { return format!("{}:{}", b[1] as char, &s[2..]) }
    s
}

impl<'a> Vm<'a> {
    fn hs(&self) -> &'a Host<'a> { self.host.expect("hanya di skrip") }
    fn p<X>(&self, f: impl FnOnce(&Project) -> X) -> X { f(&self.hs().s.borrow().proj) }
    fn lay<X>(&self, c: u64, l: u64, f: impl FnOnce(&Project, &Comp, &Layer) -> R<X>) -> R<X> {
        let s = self.hs().s.borrow();
        let m = s.proj.comp(c).ok_or("Komposisi sudah dihapus")?;
        f(&s.proj, m, m.layer(l).ok_or("Layer sudah dihapus")?)
    }
    fn cm<X>(&self, c: u64, f: impl FnOnce(&mut Comp) -> R<X>) -> R<X> { f(self.hs().s.borrow_mut().proj.comp_mut(c).ok_or("Komposisi sudah dihapus")?) }
    fn lm<X>(&self, c: u64, l: u64, f: impl FnOnce(&mut Layer) -> R<X>) -> R<X> { self.cm(c, |m| f(m.layer_mut(l).ok_or("Layer sudah dihapus")?)) }
    fn pr<X>(&self, c: u64, l: u64, u: u64, f: impl FnOnce(&Layer, &Group, &Prop) -> R<X>) -> R<X> { self.lay(c, l, |_, _, y| { let (g, q) = y.root.find_prop(u).ok_or("Properti sudah dihapus")?; f(y, g, q) }) }
    fn pm<X>(&self, c: u64, l: u64, u: u64, f: impl FnOnce(&mut Prop) -> R<X>) -> R<X> { self.lm(c, l, |y| { let q = y.root.find_prop_mut(u).ok_or("Properti sudah dihapus")?; let r = f(q); q.retime(); r }) }
    fn gr<X>(&self, c: u64, l: u64, u: u64, f: impl FnOnce(&Layer, &Group) -> R<X>) -> R<X> { self.lay(c, l, |_, _, y| f(y, y.root.find_group(u).ok_or("Grup sudah dihapus")?)) }
    fn flag(&self, v: &V) -> R<bool> { self.truthy(v) }

    // ---------- Nama global, pembuatan objek ----------
    pub(super) fn host_global(&self, x: &Host, n: &str) -> R<V> {
        Ok(match n {
            "app" => h(H::App),
            "$" => h(H::Sys),
            "this" => x.global.clone(),
            "alert" | "confirm" | "prompt" | "write" | "writeLn" | "writeln" | "clearOutput" | "File" | "Folder" | "Window" | "Shape" | "TextDocument" | "KeyframeEase" | "MarkerValue" | "ImportOptions" | "Date" | "isValid" | "generateRandomNumber" | "encodeURI" | "decodeURI" | "escape" | "unescape" | "encodeURIComponent" | "decodeURIComponent" => V::Nat(n.into(), None),
            "Socket" | "XML" | "ExternalObject" | "BridgeTalk" => return Err(format!("{n} tidak didukung")),
            "system" => return Err("system.callSystem tidak didukung: skrip tidak boleh menjalankan program lain".into()),
            n if ENUMS.contains(&n) || CLASSES.contains(&n) => V::Nat(n.into(), None),
            "time" | "value" | "thisComp" | "thisLayer" | "thisProperty" | "thisProject" => return Err(format!("'{n}' hanya ada di ekspresi, bukan skrip")),
            _ => match self.global(n) { Ok(v @ (V::Nat(_, None) | V::Math | V::N(_) | V::U)) => v, _ => return Err(format!("'{n}' tidak dikenal")) },
        })
    }
    pub(super) fn make(&self, f: V, a: Vec<V>) -> R<V> {
        match &f {
            V::F(c, _) => {
                let own = self.hs().own(c).borrow().get("prototype").cloned();
                let mut m: BTreeMap<String, V> = if let Some(V::O(p)) = own { p.borrow().clone() } else { Default::default() };
                m.insert(format!("{HIDE}kelas"), V::N(Rc::as_ptr(c) as usize as f64));
                let o = V::O(Rc::new(RefCell::new(m)));
                Ok(match self.call_with(f.clone(), Some(o.clone()), a)? { r @ (V::O(_) | V::A(_) | V::H(_)) => r, _ => o })
            }
            V::Nat(n, None) if &**n == "Array" && a.len() == 1 && matches!(a[0], V::N(_)) => Ok(arr(vec![V::U; self.num(&a[0])?.clamp(0., 1e6) as usize])),
            _ => self.call(f, a),
        }
    }
    pub(super) fn instance(&self, a: &V, b: &V) -> bool {
        match (a, b) {
            (V::O(o), V::F(f, _)) => matches!(o.borrow().get(&format!("{HIDE}kelas")), Some(V::N(n)) if *n == Rc::as_ptr(f) as usize as f64),
            (_, V::Nat(n, None)) => match (&**n, a) {
                ("Array", V::A(_)) | ("Function", V::F(..) | V::Nat(..)) | ("Object", V::A(_) | V::O(_) | V::H(_)) | ("File", V::H(H::File(_))) | ("Folder", V::H(H::Folder(_))) | ("RegExp", V::Re(_)) => true,
                ("Window", V::H(H::Ui(i))) => self.hs().ui.borrow()[*i].up.is_none(),
                ("PropertyGroup" | "PropertyBase", V::H(H::Group(..) | H::Layer(..))) | ("Property" | "PropertyBase", V::H(H::Prop(..) | H::Marks(..))) => true,
                ("MaskPropertyGroup", V::H(H::Group(c, l, g))) => self.gr(*c, *l, *g, |_, g| Ok(g.kind == "mask")).unwrap_or(false),
                (k, V::H(H::Item(i))) => self.p(|p| p.item(*i).is_some_and(|i| match &i.kind { ItemKind::Comp(_) => matches!(k, "CompItem" | "AVItem"), ItemKind::Footage(_) => matches!(k, "FootageItem" | "AVItem"), _ => k == "FolderItem" })),
                (k, V::H(H::Layer(c, l))) => self.lay(*c, *l, |_, _, y| Ok(match y.kind { LayerKind::Camera => k == "CameraLayer", LayerKind::Light => k == "LightLayer", LayerKind::Text => k == "TextLayer" || k == "AVLayer", LayerKind::Shape => k == "ShapeLayer" || k == "AVLayer", LayerKind::Mesh => k == "ThreeDModelLayer" || k == "AVLayer", _ => k == "AVLayer" } || k == "Layer")).unwrap_or(false),
                _ => false,
            },
            _ => false,
        }
    }
    /// `f.call(...)`, `f.apply(...)`, `o.hasOwnProperty(...)`.
    pub(super) fn own_method(&self, o: V, n: &str, a: Vec<V>) -> R<V> {
        match (&o, n) {
            (V::F(..), "call") => self.call_with(o, a.first().cloned(), a.into_iter().skip(1).collect()),
            (V::F(..), "apply") => { let v = match a.get(1) { Some(V::U) | None => vec![], Some(v) => self.list(v.clone())? }; self.call_with(o, a.first().cloned(), v) }
            (V::O(m), "hasOwnProperty") => { let k = self.text(&self.arg(&a, 0)?)?; Ok(V::B(m.borrow().contains_key(&k))) }
            (V::O(_), "toString") => Ok(st(self.text(&o)?)),
            _ => self.method(o, n, &a),
        }
    }
    pub(super) fn host_func(&self, n: &str, a: &[V]) -> R<Option<V>> {
        let x = self.hs();
        let t = |i: usize| -> R<String> { match a.get(i) { None | Some(V::U) => Ok(String::new()), Some(v) => self.text(v) } };
        Ok(Some(match n {
            "alert" => { x.io.alert(&t(0)?); V::U }
            "confirm" => V::B(x.io.confirm(&t(0)?)),
            "prompt" => x.io.prompt(&t(0)?, &t(1)?).map_or(V::U, st),
            "write" | "writeLn" | "writeln" => { x.io.log(&t(0)?); V::U }
            "clearOutput" => V::U,
            "isValid" => V::B(match a.first() { Some(V::H(o)) => match o { H::Item(i) => self.p(|p| p.item(*i).is_some()), H::Layer(c, l) => self.lay(*c, *l, |_, _, _| Ok(())).is_ok(), H::Group(c, l, g) => self.gr(*c, *l, *g, |_, _| Ok(())).is_ok(), H::Prop(c, l, g) => self.pr(*c, *l, *g, |_, _, _| Ok(())).is_ok(), _ => true }, Some(V::U) | None => false, _ => true }),
            "generateRandomNumber" => V::N(self.rand()),
            "File" | "Folder" => { let p: Rc<str> = path_of(&t(0)?).into(); h(if n == "File" { H::File(p) } else { H::Folder(p) }) }
            "Shape" => obj([("vertices", arr(vec![])), ("inTangents", arr(vec![])), ("outTangents", arr(vec![])), ("closed", V::B(true))]),
            "TextDocument" => obj([("text", st(t(0)?))]),
            "KeyframeEase" => obj([("speed", V::N(self.n(a, 0, 0.)?)), ("influence", V::N(self.n(a, 1, 33.333)?))]),
            "MarkerValue" => obj([("comment", st(t(0)?)), ("chapter", st(t(1)?)), ("url", st(t(2)?)), ("duration", V::N(0.)), ("label", V::N(0.))]),
            "ImportOptions" => obj([("file", a.first().cloned().unwrap_or(V::U)), ("sequence", V::B(false))]),
            "Error" => obj([("message", st(t(0)?)), ("name", st("Error"))]),
            "Date" => { let ms = match a.first() { Some(v) => self.num(v)?, None => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_millis() as f64) }; self.date(ms) }
            "Window" => h(H::Ui(self.window(a)?)),
            "encodeURI" | "encodeURIComponent" | "escape" => st(t(0)?.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) || n == "encodeURI" && b"/:?&=#;,@+$".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()),
            "decodeURI" | "decodeURIComponent" | "unescape" => { let s = t(0)?; let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0); while i < b.len() { if b[i] == b'%' { if let Some(v) = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(v); i += 3; continue } } o.push(b[i]); i += 1 } st(String::from_utf8_lossy(&o)) }
            n if n.starts_with("Window.") => match suffix(n) { "alert" => return self.host_func("alert", a), "confirm" => return self.host_func("confirm", a), "prompt" => return self.host_func("prompt", a), _ => return Err(format!("{n} tidak didukung")) },
            "File.openDialog" | "File.saveDialog" => x.io.pick(n.ends_with("saveDialog"), &t(0)?).map_or(V::U, |p| h(H::File(p.as_str().into()))),
            "Folder.selectDialog" => return Err("Folder.selectDialog belum didukung".into()),
            n if CLASSES.contains(&n) => return Err(format!("{n} tidak dibuat dengan new; pakai comp.layers.add... atau app.project.items.addComp")),
            _ => return Ok(None),
        }))
    }
    /// Tanggal sebagai objek dengan fungsi bacaannya (UTC).
    fn date(&self, ms: f64) -> V {
        let days = (ms / 86_400_000.).floor();
        let s = ((ms - days * 86_400_000.) / 1000.).floor();
        let z = days as i64 + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
        let y = yoe + era * 400 + (m <= 2) as i64;
        // Nilainya sudah tetap, jadi fungsinya cukup mengembalikan angka.
        let k = |v: f64| V::F(Rc::new(Fun { params: vec![], rest: None, body: vec![S::Ret(Some(E::Num(v)))] }), Rc::new(Scope::default()));
        let (hh, mi, ss) = ((s / 3600.).floor(), (s / 60.).floor() % 60., s % 60.);
        let text = format!("{y:04}-{m:02}-{d:02} {hh:02}:{mi:02}:{ss:02}");
        let say = V::F(Rc::new(Fun { params: vec![], rest: None, body: vec![S::Ret(Some(E::Str(text)))] }), Rc::new(Scope::default()));
        obj([("getTime", k(ms)), ("valueOf", k(ms)), ("getFullYear", k(y as f64)), ("getMonth", k(m as f64 - 1.)), ("getDate", k(d as f64)), ("getDay", k((days as i64 + 4).rem_euclid(7) as f64)), ("getHours", k(hh)), ("getMinutes", k(mi)), ("getSeconds", k(ss)), ("getMilliseconds", k(ms.rem_euclid(1000.))), ("toString", say.clone()), ("toLocaleString", say.clone()), ("toDateString", say)])
    }

    // ---------- Nilai ----------
    fn to_v(&self, y: &Layer, g: &Group, q: &Prop, v: Value) -> V {
        match v {
            Value::Text(s) if g.kind == "text" && q.key == "text" => self.document(g, y, &s),
            Value::Path(p) => { let f = |k: fn(&BPt) -> [f64; 2]| arr(p.pts.iter().map(|q| nums(&k(q))).collect()); obj([("vertices", f(|q| q.p)), ("inTangents", f(|q| q.i)), ("outTangents", f(|q| q.o)), ("closed", V::B(p.closed))]) }
            Value::Text(s) => st(s),
            Value::Num(n) => match prop_spec(&g.kind, &q.key).map(|s| s.kind) { Some(PKind::Choice(_)) => V::N(n + 1.), Some(PKind::Layer) => V::N(0f64.max(n)), _ => V::N(n) },
            v => nums(&v.comps()),
        }
    }
    fn document(&self, g: &Group, y: &Layer, s: &str) -> V {
        let n = |k: &str| g.prop(k).map_or(0., |p| p.at(y.local(0.)).num());
        let c = |k: &str| g.prop(k).map_or(V::U, |p| nums(&p.value.comps()[..3]));
        let j = ["LEFT_JUSTIFY", "CENTER_JUSTIFY", "RIGHT_JUSTIFY", "FULL_JUSTIFY_LASTLINE_LEFT", "FULL_JUSTIFY_LASTLINE_CENTER", "FULL_JUSTIFY_LASTLINE_RIGHT", "FULL_JUSTIFY_LASTLINE_FULL"][(n("align") as usize).min(6)];
        let font = g.prop("font").map_or("", |p| p.value.text()).to_string();
        obj([("text", st(s.replace('\n', "\r"))), ("font", st(&font)), ("fontFamily", st(font.rsplit_once(' ').map_or(font.as_str(), |f| f.0))), ("fontSize", V::N(n("size"))), ("fillColor", c("fill")), ("applyFill", V::B(n("fill_on") > 0.5)), ("strokeColor", c("stroke")), ("strokeWidth", V::N(n("stroke_width"))), ("applyStroke", V::B(n("stroke_width") > 0.)),
            ("tracking", V::N(n("tracking"))), ("leading", V::N(n("leading") * n("size") / 100.)), ("baselineShift", V::N(n("baseline"))), ("justification", st(format!("ParagraphJustification.{j}"))), ("boxText", V::B(n("wrap") > 0.)), ("boxTextSize", nums(&[n("wrap"), n("box_h")])), ("fauxBold", V::B(n("bold") > 0.5)), ("fauxItalic", V::B(n("italic") > 0.5)), ("allCaps", V::B(n("case") == 1.)), ("smallCaps", V::B(n("case") == 3.))])
    }
    /// Nilai skrip menjadi nilai properti `q`, mengikuti jenis nilainya sekarang.
    fn to_value(&self, g: &Group, q: &Prop, v: &V) -> R<Value> {
        let base = q.keys.first().map_or(&q.value, |k| &k.v);
        Ok(match (base, v) {
            (Value::Path(_), V::O(o)) => {
                let o = o.borrow();
                let f = |k: &str| -> R<Vec<[f64; 2]>> { match o.get(k) { Some(V::A(a)) => a.borrow().iter().map(|x| { let v = self.vec(x)?; Ok([v.first().copied().unwrap_or(0.), v.get(1).copied().unwrap_or(0.)]) }).collect(), _ => Ok(vec![]) } };
                let (p, i, t) = (f("vertices")?, f("inTangents")?, f("outTangents")?);
                let z = [0.; 2];
                Value::Path(BPath { pts: p.iter().enumerate().map(|(k, p)| BPt { p: *p, i: *i.get(k).unwrap_or(&z), o: *t.get(k).unwrap_or(&z) }).collect(), closed: o.get("closed").map_or(Ok(true), |v| self.truthy(v))? })
            }
            (Value::Path(_), _) => return Err("Properti ini butuh objek Shape: new Shape()".into()),
            (Value::Text(_), V::O(o)) => Value::Text(self.text(o.borrow().get("text").unwrap_or(&V::S("".into())))?.replace("\r\n", "\n").replace('\r', "\n")),
            (Value::Text(_), v) => Value::Text(self.text(v)?.replace("\r\n", "\n").replace('\r', "\n")),
            (Value::Num(_), v) => {
                let n = self.num(v)?;
                if !n.is_finite() { return Err("Nilai ini bukan angka".into()) }
                Value::Num(match prop_spec(&g.kind, &q.key).map(|s| s.kind) { Some(PKind::Choice(o)) => (n - 1.).clamp(0., o.len() as f64 - 1.), _ => n })
            }
            (Value::Curve(_) | Value::Data(_), _) => return Err("Properti ini tidak bisa diisi lewat skrip".into()),
            (b, v) => {
                let c = self.vec(v)?;
                if c.iter().any(|x| !x.is_finite()) || c.is_empty() { return Err("Nilai ini bukan larik angka".into()) }
                let mut full = b.comps();
                // Warna [r, g, b] dan posisi [x, y] boleh tanpa komponen terakhirnya.
                for (i, x) in c.iter().enumerate().take(full.len()) { full[i] = *x }
                if c.len() == 1 && q.key == "scale" { full.iter_mut().for_each(|x| *x = c[0]) }
                b.with_comps(&full)
            }
        })
    }
    /// Gaya dari TextDocument ditulis ke properti teks lainnya.
    fn style(&self, c: u64, l: u64, o: &BTreeMap<String, V>) -> R<()> {
        let mut set: Vec<(&str, Value)> = vec![];
        for (k, v) in o {
            if matches!(v, V::U) { continue }
            let col = |v: &V| -> R<Value> { let c = self.vec(v)?; Ok(Value::Color([c.first().copied().unwrap_or(0.), c.get(1).copied().unwrap_or(0.), c.get(2).copied().unwrap_or(0.), 1.])) };
            match k.as_str() {
                "font" => set.push(("font", Value::Text(self.text(v)?))),
                "fontSize" => set.push(("size", Value::Num(self.num(v)?))),
                "fillColor" => set.push(("fill", col(v)?)), "strokeColor" => set.push(("stroke", col(v)?)),
                "applyFill" => set.push(("fill_on", Value::Num(self.truthy(v)? as u8 as f64))),
                "tracking" => set.push(("tracking", Value::Num(self.num(v)?))), "baselineShift" => set.push(("baseline", Value::Num(self.num(v)?))),
                "strokeWidth" => set.push(("stroke_width", Value::Num(if o.get("applyStroke").map_or(Ok(true), |v| self.truthy(v))? { self.num(v)? } else { 0. }))),
                "leading" => { let s = o.get("fontSize").map_or(Ok(0.), |v| self.num(v))?; if s > 0. { set.push(("leading", Value::Num(self.num(v)? / s * 100.))) } }
                "fauxBold" => set.push(("bold", Value::Num(self.truthy(v)? as u8 as f64))), "fauxItalic" => set.push(("italic", Value::Num(self.truthy(v)? as u8 as f64))),
                "allCaps" if self.truthy(v)? => set.push(("case", Value::Num(1.))), "smallCaps" if self.truthy(v)? => set.push(("case", Value::Num(3.))),
                "boxTextSize" if o.get("boxText").map_or(Ok(false), |v| self.truthy(v))? => { let c = self.vec(v)?; if c.len() > 1 { set.push(("wrap", Value::Num(c[0]))); set.push(("box_h", Value::Num(c[1]))) } }
                "justification" => { let s = self.text(v)?; let i = ["LEFT_JUSTIFY", "CENTER_JUSTIFY", "RIGHT_JUSTIFY", "FULL_JUSTIFY_LASTLINE_LEFT", "FULL_JUSTIFY_LASTLINE_CENTER", "FULL_JUSTIFY_LASTLINE_RIGHT", "FULL_JUSTIFY_LASTLINE_FULL"].iter().position(|j| *j == suffix(&s)); if let Some(i) = i { set.push(("align", Value::Num(i as f64))) } }
                _ => {}
            }
        }
        self.lm(c, l, |y| { if let Some(g) = y.root.child_mut("text") { for (k, v) in set { if let Some(p) = g.prop_mut(k) { p.value = v; p.keys.clear() } } } Ok(()) })
    }

    // ---------- Mencari properti ----------
    /// Anak grup `g` menurut nomor, nama tampilan, atau matchName.
    fn find(&self, c: u64, l: u64, g: &Group, a: &V) -> R<Option<V>> {
        let to = |n: &Node| match n { Node::Group(x) => h(H::Group(c, l, x.uid)), Node::Prop(p) => h(H::Prop(c, l, p.uid)) };
        if let V::N(n) = a { return Ok(self.shown(g).get((*n as usize).wrapping_sub(1)).map(|n| to(n))) }
        let s = self.text(a)?;
        // Isi grup shape di After Effects dibungkus "Contents"; di sini langsung di dalam grupnya.
        if g.kind == "shape.group" && matches!(s.as_str(), "Contents" | "ADBE Vectors Group") { return Ok(Some(h(H::Group(c, l, g.uid)))) }
        if g.kind == "animator" && matches!(s.as_str(), "Properties" | "ADBE Text Animator Properties" | "Selectors" | "ADBE Text Selectors") { return Ok(Some(h(H::Group(c, l, g.uid)))) }
        if g.kind == "text" && matches!(s.as_str(), "Animators" | "ADBE Text Animators") { return self.lay(c, l, |_, _, y| Ok(y.root.child("animators").map(|x| h(H::Group(c, l, x.uid))))) }
        if let Some(x) = GROUPS.iter().find(|x| x.0 == s) { if let Some(x) = g.groups().find(|y| y.kind == x.1) { return Ok(Some(h(H::Group(c, l, x.uid)))) } }
        let key = PROPS.iter().find(|x| x.0 == s && (g.kind == "shape.transform") == x.0.starts_with("ADBE Vector ")).or_else(|| PROPS.iter().find(|x| x.0 == s)).map(|x| x.1).or_else(|| self.hs().names.iter().filter(|n| n.1 == g.kind).find_map(|n| n.2.iter().find(|p| p.0 == s).map(|p| p.1)));
        if let Some(k) = key { for n in &g.items { if let Node::Prop(p) = n { for p in p.parts() { if p.key == k { return Ok(Some(h(H::Prop(c, l, p.uid)))) } } } } }
        if let Some(n) = self.hs().names.iter().find(|n| n.0 == s) { if let Some(x) = g.groups().find(|x| x.kind == n.1) { return Ok(Some(h(H::Group(c, l, x.uid)))) } }
        // Nomor properti efek After Effects: "ADBE Gaussian Blur 2-0001".
        if let Some((e, i)) = s.rsplit_once("-0") { if let (Some(n), Ok(i)) = (self.hs().names.iter().find(|n| n.0 == e), i.parse::<u32>()) { let k = n.2.iter().find(|p| p.0 == i.to_string()).map(|p| p.1); if let Some(p) = k.and_then(|k| g.prop(k)) { return Ok(Some(h(H::Prop(c, l, p.uid)))) } } }
        let w = norm(&s);
        let w = match w.as_str() { "anchorpoint" if g.kind == "transform" => "anchor", "zrotation" => "rotation", "xrotation" => "rotationx", "yrotation" => "rotationy", "sourcetext" if g.kind == "text" => "text", "maskpath" => "path", "maskopacity" => "opacity", "maskfeather" => "feather", "maskexpansion" => "expansion", "audiolevels" => "level", "timeremap" => "time", "transform" if g.kind == "shape.group" => "grouptransform", x => x }.to_string();
        let prop = |p: &Prop| norm(&p.key) == w || prop_spec(&g.kind, &p.key).is_some_and(|x| norm(x.label) == w);
        for n in &g.items { if let Node::Group(x) = n { if x.name == s { return Ok(Some(to(n))) } } }
        for n in &g.items {
            match n {
                Node::Prop(p) => { if prop(p) && p.split.is_none() { return Ok(Some(to(n))) } if let Some(s) = &p.split { if let Some(p) = s.iter().find(|p| prop(p)) { return Ok(Some(h(H::Prop(c, l, p.uid)))) } } }
                Node::Group(x) => if norm(&x.name) == w || norm(&x.kind) == w || group_spec(&x.kind).is_some_and(|s| norm(s.label) == w) { return Ok(Some(to(n))) },
            }
        }
        Ok(None)
    }
    fn shown<'b>(&self, g: &'b Group) -> Vec<&'b Node> { g.items.iter().collect() }
    fn of_layer(&self, c: u64, l: u64, a: &V) -> R<Option<V>> {
        if let V::S(s) = a { if matches!(&**s, "Marker" | "ADBE Marker") { return Ok(Some(h(H::Marks(c, l)))) } }
        self.lay(c, l, |_, _, y| {
            if let Some(v) = self.find(c, l, &y.root, a)? { return Ok(Some(v)) }
            if matches!(a, V::N(_)) { return Ok(None) }
            // Properti yang biasa dipanggil langsung dari layer: layer.position, layer.property("Opacity").
            for k in ["transform", "text", "camera", "light", "audio", "remap", "material", "source"] { if let Some(g) = y.root.child(k) { if let Some(v) = self.find(c, l, g, a)? { return Ok(Some(v)) } } }
            Ok(None)
        })
    }
    fn up(&self, c: u64, l: u64, u: u64) -> R<Option<(u64, usize)>> {
        fn go(g: &Group, u: u64) -> Option<(u64, usize)> { for (i, n) in g.items.iter().enumerate() { match n { Node::Prop(p) => if p.parts().iter().any(|p| p.uid == u) { return Some((g.uid, i)) }, Node::Group(x) => if x.uid == u { return Some((g.uid, i)) } else if let Some(r) = go(x, u) { return Some(r) } } } None }
        self.lay(c, l, |_, _, y| Ok(go(&y.root, u)))
    }
    fn parent(&self, c: u64, l: u64, u: u64) -> R<V> { let root = self.lay(c, l, |_, _, y| Ok(y.root.uid))?; Ok(match self.up(c, l, u)? { Some((g, _)) if g != root => h(H::Group(c, l, g)), _ => h(H::Layer(c, l)) }) }

    // ---------- Membaca ----------
    pub(super) fn h_text(&self, o: &H) -> String {
        match o {
            H::File(p) | H::Folder(p) => p.to_string(),
            H::Item(i) => format!("[object {}]", self.p(|p| p.item(*i).map_or("Item", |i| match i.kind { ItemKind::Comp(_) => "CompItem", ItemKind::Footage(_) => "FootageItem", _ => "FolderItem" }))),
            H::Layer(..) => "[object AVLayer]".into(), H::Prop(..) => "[object Property]".into(), H::Group(..) => "[object PropertyGroup]".into(), H::App => "[object Application]".into(), H::Project => "[object Project]".into(),
            H::Ui(i) => match self.hs().ui.borrow()[*i].vals.get("text") { Some(V::S(s)) => s.to_string(), _ => "[object Window]".into() },
            _ => "[object]".into(),
        }
    }
    fn ids(&self, f: Option<u64>, all: bool) -> Vec<u64> { self.p(|p| p.items.iter().filter(|i| all || i.folder == f).map(|i| i.id).collect()) }
    pub(super) fn h_index(&self, o: &H, i: &V) -> R<V> {
        let V::N(n) = i else { return self.h_get(o, &self.text(i)?) };
        let k = (*n as usize).wrapping_sub(1);
        let miss = || format!("Nomor {n} di luar daftar (nomor mulai dari 1)");
        Ok(match o {
            H::Items(f, all) => h(H::Item(*self.ids(*f, *all).get(k).ok_or_else(miss)?)),
            H::Layers(c) => h(H::Layer(*c, self.p(|p| p.comp(*c).and_then(|c| c.layers.get(k).map(|l| l.id))).ok_or_else(miss)?)),
            H::Queue => h(H::QueueItem(if k < self.hs().s.borrow().queue.len() { k } else { return Err(miss()) })),
            H::Group(..) | H::Layer(..) => return self.h_call(o, &[i.clone()]),
            _ => return Err("Nilai ini bukan daftar".into()),
        })
    }
    pub(super) fn h_call(&self, o: &H, a: &[V]) -> R<V> {
        let x = self.arg(a, 0)?;
        let v = match o { H::Layer(c, l) => self.of_layer(*c, *l, &x)?, H::Group(c, l, g) => { let g = self.gr(*c, *l, *g, |_, g| Ok(g.clone()))?; self.find(*c, *l, &g, &x)? } _ => return Err("Nilai ini bukan fungsi".into()) };
        v.ok_or(format!("Properti '{}' tidak ada", self.text(&x)?))
    }
    pub(super) fn h_get(&self, o: &H, k: &str) -> R<V> {
        let x = self.hs();
        let bad = |w: &str| Err(format!("{w}.{k} belum didukung"));
        Ok(match o {
            H::App => match k {
                "project" => h(H::Project),
                "version" => st("25.0"), "buildName" => st("Bernka Motion"), "buildNumber" => V::N(1.), "isoLanguage" => st("en_US"), "language" => st("Language.ENGLISH"), "isWatchFolder" | "isRenderEngine" | "disableRendering" => V::B(false), "memoryInUse" => V::N(0.),
                "settings" => h(H::App), "preferences" => h(H::App),
                "beginUndoGroup" | "endUndoGroup" | "beginSuppressDialogs" | "endSuppressDialogs" | "activate" | "purge" | "executeCommand" | "findMenuCommandId" | "newProject" | "scheduleTask" | "cancelTask" | "getSetting" | "saveSetting" | "haveSetting" | "getPrefAsLong" | "getPrefAsString" | "setTimeout" | "exitAfterLaunchAndEval" | "setSavePreferencesOnQuit" => nat(k, o),
                _ => return bad("app"),
            },
            H::Sys => match k { "os" => st(if cfg!(windows) { "Windows" } else { "Linux" }), "fileName" => st(&x.home), "line" => V::N(self.line.get() as f64), "hiresTimer" => V::N(x.began.elapsed().as_micros() as f64), "version" => st("4.5"), "level" => V::N(0.), "global" => x.global.clone(), "writeln" | "write" | "sleep" | "gc" | "bp" | "getenv" => nat(k, o), "evalFile" => return Err("$.evalFile belum didukung".into()), _ => V::U },
            H::Project => match k {
                "items" => h(H::Items(None, true)), "rootFolder" => h(H::Items(None, false)), "numItems" => V::N(self.p(|p| p.items.len()) as f64),
                "activeItem" => { let s = x.s.borrow(); s.comp.or(s.items.first().copied()).map_or(V::U, |c| h(H::Item(c))) }
                "selection" => arr(x.s.borrow().items.iter().map(|i| h(H::Item(*i))).collect()),
                "renderQueue" => h(H::Queue),
                "file" => { let p = HOME.lock().map(|p| p.clone()).unwrap_or_default(); if p.is_empty() { V::U } else { h(H::File(p.as_str().into())) } }
                "bitsPerChannel" => V::N(32.), "linearBlending" | "linearizeWorkingSpace" => V::B(self.p(|p| p.color.linear)), "workingSpace" => st("sRGB"), "dirty" => V::B(true), "expressionEngine" => st("javascript-1.0"), "timeDisplayType" => st("TimeDisplayType.TIMECODE"),
                "item" | "itemByID" | "layerByID" | "importFile" | "importFileWithDialog" | "save" | "saveWithDialog" | "close" | "removeUnusedFootage" | "reduceProject" | "consolidateFootage" | "showWindow" | "autoFixExpressions" => nat(k, o),
                _ => return bad("app.project"),
            },
            H::Queue => match k { "items" => h(H::Queue), "numItems" | "length" => V::N(x.s.borrow().queue.len() as f64), "rendering" => V::B(false), "item" | "add" | "render" | "showWindow" | "queueInAME" => nat(k, o), _ => return bad("renderQueue") },
            H::QueueItem(i) => match k { "comp" => h(H::Item(x.s.borrow().queue.get(*i).ok_or("Antrean sudah dihapus")?.0)), "outputModule" | "remove" | "applyTemplate" | "setSettings" => nat(k, o), "outputModules" => h(H::Module(*i)), "numOutputModules" => V::N(1.), "render" => V::B(true), "status" => st("RQItemStatus.QUEUED"), _ => return bad("RenderQueueItem") },
            H::Module(i) => match k { "file" => x.s.borrow().queue.get(*i).and_then(|q| q.1.clone()).map_or(V::U, |p| h(H::File(p.as_str().into()))), "applyTemplate" | "setSettings" => nat(k, o), "name" => st("Output Module"), "templates" => arr(vec![]), _ => return bad("OutputModule") },
            H::Items(f, all) => match k { "length" | "numItems" => V::N(self.ids(*f, *all).len() as f64), "addComp" | "addFolder" | "item" => nat(k, o), "items" => h(o.clone()), "name" => st("Root"), _ => return bad("items") },
            H::Layers(c) => match k { "length" => V::N(self.p(|p| p.comp(*c).map_or(0, |c| c.layers.len())) as f64), "addSolid" | "addText" | "addBoxText" | "addShape" | "addNull" | "addCamera" | "addLight" | "add" | "byName" | "precompose" => nat(k, o), _ => return bad("layers") },
            H::Item(i) => return self.item_get(*i, k),
            H::Layer(c, l) => return self.layer_get(*c, *l, k),
            H::Group(c, l, u) => {
                match k {
                    "numProperties" => V::N(self.gr(*c, *l, *u, |_, g| Ok(g.items.len()))? as f64),
                    "name" => st(self.gr(*c, *l, *u, |_, g| Ok(g.name.clone()))?), "enabled" | "active" => V::B(self.gr(*c, *l, *u, |_, g| Ok(g.enabled))?),
                    "matchName" => st(self.gr(*c, *l, *u, |_, g| Ok(GROUPS.iter().find(|x| x.1 == g.kind).map(|x| x.0.to_string()).or_else(|| x.names.iter().find(|n| n.1 == g.kind).map(|n| n.0.clone())).unwrap_or_else(|| g.kind.clone())))?),
                    "propertyIndex" => V::N(self.up(*c, *l, *u)?.map_or(0., |x| x.1 as f64 + 1.)), "parentProperty" => self.parent(*c, *l, *u)?, "propertyType" => st("PropertyType.NAMED_GROUP"), "isEffect" => V::B(self.gr(*c, *l, *u, |_, g| Ok(g.kind.starts_with("fx.")))?), "isMask" => V::B(self.gr(*c, *l, *u, |_, g| Ok(g.kind == "mask"))?),
                    "maskMode" => st(self.gr(*c, *l, *u, |_, g| Ok(format!("MaskMode.{}", ["ADD", "SUBTRACT", "INTERSECT", "DIFFERENCE", "NONE", "LIGHTEN", "DARKEN"][g.prop("mode").map_or(0, |p| p.value.num() as usize).min(6)])))?), "inverted" => V::B(self.gr(*c, *l, *u, |_, g| Ok(g.prop("invert").is_some_and(|p| p.value.num() > 0.5)))?),
                    "selected" | "elided" => V::B(false), "canSetEnabled" => V::B(true), "propertyDepth" => V::N(1.),
                    "property" | "addProperty" | "canAddProperty" | "remove" | "moveTo" | "duplicate" | "propertyGroup" => nat(k, o),
                    _ => { let g = self.gr(*c, *l, *u, |_, g| Ok(g.clone()))?; match self.find(*c, *l, &g, &st(k))? { Some(v) => v, None => return bad(&g.name) } }
                }
            }
            H::Prop(c, l, u) => return self.prop_get(*c, *l, *u, k),
            H::Marks(c, l) => match k { "numKeys" => V::N(self.marklist(*c, *l)?.len() as f64), "name" => st("Marker"), "matchName" => st("ADBE Marker"), "setValueAtTime" | "setValueAtKey" | "setValue" | "keyTime" | "keyValue" | "removeKey" | "nearestKeyIndex" | "valueAtTime" => nat(k, o), _ => return bad("Marker") },
            H::File(p) | H::Folder(p) => self.file_get(o, p, k)?,
            H::Layout(_) => nat(k, o),
            H::Ui(i) => self.ui_get(*i, k)?,
        })
    }
    fn item_get(&self, i: u64, k: &str) -> R<V> {
        let o = H::Item(i);
        let s = self.hs().s.borrow();
        let it = s.proj.item(i).ok_or("Item sudah dihapus")?;
        Ok(match k {
            "name" => st(&it.name), "id" => V::N(i as f64), "comment" => st(&it.note), "label" => V::N(it.label as f64), "selected" => V::B(s.items.contains(&i)), "parentFolder" => it.folder.map_or(h(H::Items(None, false)), |f| h(H::Item(f))),
            "remove" | "duplicate" | "openInViewer" | "replace" | "setProxy" | "setProxyToNone" => nat(k, &o),
            "typeName" => st(match it.kind { ItemKind::Comp(_) => "Composition", ItemKind::Footage(_) => "Footage", _ => "Folder" }),
            "usedIn" => arr(s.proj.comps().filter(|c| c.2.layers.iter().any(|l| l.kind == LayerKind::Item(i))).map(|c| h(H::Item(c.0))).collect()),
            _ => match &it.kind {
                ItemKind::Comp(c) => match k {
                    "width" => V::N(c.w as f64), "height" => V::N(c.h as f64), "duration" => V::N(c.dur), "frameRate" => V::N(c.fps), "frameDuration" => V::N(1. / c.fps), "pixelAspect" => V::N(1.), "bgColor" => nums(&c.bg), "numLayers" => V::N(c.layers.len() as f64),
                    "time" => V::N(if s.comp == Some(i) { s.time } else { 0. }), "layers" => h(H::Layers(i)), "workAreaStart" => V::N(c.work.0), "workAreaDuration" => V::N(c.work.1 - c.work.0), "displayStartTime" => V::N(c.start as f64 / c.fps), "displayStartFrame" => V::N(c.start as f64), "dropFrame" => V::B(c.drop),
                    "motionBlur" => V::B(c.motion_blur), "shutterAngle" => V::N(c.shutter), "shutterPhase" => V::N(c.phase), "motionBlurSamplesPerFrame" => V::N(c.mb_samples as f64), "frameBlending" | "hasVideo" => V::B(true), "hasAudio" => V::B(true), "draft3d" | "hideShyLayers" => V::B(false), "resolutionFactor" => nums(&[1., 1.]), "preserveNestedFrameRate" => V::B(c.keep_fps), "preserveNestedResolution" => V::B(c.keep_res), "useProxy" => V::B(false),
                    "activeCamera" => c.layers.iter().find(|l| l.kind == LayerKind::Camera && l.visible).map_or(V::U, |l| h(H::Layer(i, l.id))),
                    "selectedLayers" => arr(if s.comp == Some(i) { c.layers.iter().filter(|l| s.layers.contains(&l.id)).map(|l| h(H::Layer(i, l.id))).collect() } else { vec![] }),
                    "selectedProperties" => { let mut v: Vec<(u64, u64)> = s.keys.iter().map(|k| (k.0, k.1)).chain(s.prop).collect(); let mut seen = std::collections::HashSet::new(); v.retain(|x| seen.insert(*x) && c.layer(x.0).is_some()); arr(if s.comp == Some(i) { v.into_iter().map(|(l, u)| h(H::Prop(i, l, u))).collect() } else { vec![] }) }
                    "markerProperty" => h(H::Marks(i, 0)), "layer" | "openInEssentialGraphics" | "saveFrameToPng" => nat(k, &o),
                    _ => return Err(format!("CompItem.{k} belum didukung")),
                },
                ItemKind::Footage(f) => match k {
                    "width" => V::N(f.w as f64), "height" => V::N(f.h as f64), "duration" => V::N(f.dur), "frameRate" => V::N(f.fps), "frameDuration" => V::N(if f.fps > 0. { 1. / f.fps } else { 0. }), "pixelAspect" => V::N(f.interp.par), "hasVideo" => V::B(f.w > 0), "hasAudio" => V::B(f.has_audio), "footageMissing" => V::B(!std::path::Path::new(&f.path).exists()), "useProxy" => V::B(f.proxy.as_ref().is_some_and(|p| p.1)),
                    "file" => h(H::File(f.path.as_str().into())), "mainSource" => obj([("file", h(H::File(f.path.as_str().into()))), ("isStill", V::B(f.dur <= 0.)), ("conformFrameRate", V::N(0.)), ("loop", V::N(f.loops as f64)), ("nativeFrameRate", V::N(f.fps))]),
                    _ => return Err(format!("FootageItem.{k} belum didukung")),
                },
                ItemKind::Folder => match k { "items" => h(H::Items(Some(i), false)), "numItems" => V::N(s.proj.items.iter().filter(|x| x.folder == Some(i)).count() as f64), "item" => nat(k, &o), _ => return Err(format!("FolderItem.{k} belum didukung")) },
            },
        })
    }
    fn layer_get(&self, c: u64, l: u64, k: &str) -> R<V> {
        let o = H::Layer(c, l);
        let sel = self.hs().s.borrow().layers.contains(&l);
        let v = self.lay(c, l, |p, m, y| {
            let sz = p.layer_size(m, y);
            Ok(Some(match k {
                "name" => st(&y.name), "index" => V::N(m.index_of(l).map_or(0., |i| i as f64 + 1.)), "id" => V::N(l as f64), "comment" => st(&y.note), "label" => V::N(y.color as f64), "inPoint" => V::N(y.tin), "outPoint" => V::N(y.tout), "startTime" => V::N(y.start), "stretch" => V::N(y.stretch), "width" => V::N(sz[0]), "height" => V::N(sz[1]),
                "enabled" => V::B(y.visible), "audioEnabled" => V::B(y.audio), "solo" => V::B(y.solo), "locked" => V::B(y.lock), "shy" => V::B(y.shy), "effectsActive" => V::B(y.fx_on), "motionBlur" => V::B(y.motion_blur), "threeDLayer" => V::B(y.three_d), "adjustmentLayer" => V::B(y.adjustment), "guideLayer" => V::B(y.guide), "collapseTransformation" => V::B(y.collapse), "timeRemapEnabled" => V::B(y.remap), "preserveTransparency" => V::B(y.keep), "selected" => V::B(sel), "active" => V::B(y.visible), "nullLayer" => V::B(y.kind == LayerKind::Null), "isNameSet" => V::B(true), "canSetTimeRemapEnabled" => V::B(matches!(y.kind, LayerKind::Item(_))), "canSetCollapseTransformation" => V::B(true),
                "hasVideo" => V::B(y.is_visual()), "hasAudio" => V::B(matches!(y.kind, LayerKind::Item(i) if p.footage(i).is_some_and(|f| f.has_audio) || p.comp(i).is_some())), "hasTrackMatte" => V::B(y.matte.is_some()), "isTrackMatte" => V::B(m.layers.iter().any(|x| x.matte.is_some_and(|m| m.layer == l))), "trackMatteLayer" => y.matte.map_or(V::U, |m| h(H::Layer(c, m.layer))),
                "trackMatteType" => st(format!("TrackMatteType.{}", match y.matte.map(|m| m.mode) { None => "NO_TRACK_MATTE", Some(MatteMode::Alpha) => "ALPHA", Some(MatteMode::AlphaInv) => "ALPHA_INVERTED", Some(MatteMode::Luma) => "LUMA", _ => "LUMA_INVERTED" })),
                "blendingMode" => st(format!("BlendingMode.{}", y.blend.label().to_uppercase().replace(' ', "_"))), "quality" => st(format!("LayerQuality.{}", ["BEST", "DRAFT", "WIREFRAME"][(y.quality as usize).min(2)])), "frameBlendingType" => st(format!("FrameBlendingType.{}", match y.frame_blend { FrameBlend::Off => "NO_FRAME_BLEND", FrameBlend::Mix => "FRAME_MIX", _ => "PIXEL_MOTION" })), "autoOrient" => st(format!("AutoOrientType.{}", ["NO_AUTO_ORIENT", "ALONG_PATH", "CAMERA_OR_POINT_OF_INTEREST"][(y.orient as usize).min(2)])), "lightType" => st(format!("LightType.{}", ["AMBIENT", "POINT", "SPOT", "PARALLEL"][y.root.child("light").and_then(|g| g.prop("type")).map_or(0, |p| p.value.num() as usize).min(3)])),
                "parent" => y.parent.map_or(V::U, |p| h(H::Layer(c, p))), "containingComp" => h(H::Item(c)), "source" => match y.kind { LayerKind::Item(i) => h(H::Item(i)), LayerKind::Solid => obj([("name", st(&y.name)), ("width", V::N(sz[0])), ("height", V::N(sz[1])), ("mainSource", obj([("color", y.root.child("source").and_then(|g| g.prop("color")).map_or(V::U, |p| nums(&p.value.comps()[..3])))]))]), _ => V::U },
                "numProperties" => V::N(y.root.items.len() as f64), "marker" => h(H::Marks(c, l)), "time" => V::N(0.), "matchName" => st(match y.kind { LayerKind::Text => "ADBE Text Layer", LayerKind::Shape => "ADBE Vector Layer", LayerKind::Camera => "ADBE Camera Layer", LayerKind::Light => "ADBE Light Layer", _ => "ADBE AV Layer" }), "parentProperty" => V::U, "propertyType" => st("PropertyType.NAMED_GROUP"),
                "effect" | "mask" if y.root.child(if k == "effect" { "effects" } else { "masks" }).is_some() => h(H::Group(c, l, y.root.child(if k == "effect" { "effects" } else { "masks" }).map_or(0, |g| g.uid))),
                "property" | "duplicate" | "remove" | "moveToBeginning" | "moveToEnd" | "moveBefore" | "moveAfter" | "setParentWithJump" | "replaceSource" | "copyToComp" | "activeAtTime" | "sourceRectAtTime" | "setTrackMatte" | "removeTrackMatte" | "addProperty" | "applyPreset" | "openInViewer" | "addToMotionGraphicsTemplate" | "effect" | "mask" | "sourcePointToComp" | "compPointToSource" => nat(k, &o),
                _ => return Ok(None),
            }))
        })?;
        if let Some(v) = v { return Ok(v) }
        self.of_layer(c, l, &st(k))?.ok_or(format!("Layer.{k} belum didukung"))
    }
    fn prop_get(&self, c: u64, l: u64, u: u64, k: &str) -> R<V> {
        let o = H::Prop(c, l, u);
        Ok(match k {
            "value" => return self.value_at(c, l, u, self.now(c), false),
            "propertyIndex" => V::N(self.up(c, l, u)?.map_or(0., |x| x.1 as f64 + 1.)), "parentProperty" => self.parent(c, l, u)?,
            "expressionError" => { let t = self.now(c); self.lay(c, l, |p, m, y| { let (_, q) = y.root.find_prop(u).ok_or("Properti sudah dihapus")?; Ok(st(eval_prop_result(p, m, y, q, t).err().unwrap_or_default())) })? }
            "setValue" | "setValueAtTime" | "setValuesAtTimes" | "setValueAtKey" | "valueAtTime" | "keyTime" | "keyValue" | "nearestKeyIndex" | "removeKey" | "addKey" | "setInterpolationTypeAtKey" | "setTemporalEaseAtKey" | "keyInTemporalEase" | "keyOutTemporalEase" | "keyInInterpolationType" | "keyOutInterpolationType" | "setSpatialTangentsAtKey" | "keyInSpatialTangent" | "keyOutSpatialTangent" | "setRovingAtKey" | "keyRoving" | "setTemporalContinuousAtKey" | "setTemporalAutoBezierAtKey" | "setSpatialContinuousAtKey" | "setSpatialAutoBezierAtKey" | "setSelectedAtKey" | "keySelected" | "isInterpolationTypeValid" | "propertyGroup" | "addToMotionGraphicsTemplate" | "canAddToMotionGraphicsTemplate" | "addToMotionGraphicsTemplateAs" | "getSeparationFollower" | "setPropertyParameters" | "remove" => nat(k, &o),
            _ => self.pr(c, l, u, |_, g, q| {
                let s = prop_spec(&g.kind, &q.key);
                Ok(match k {
                    "name" => st(s.map_or(q.key.as_str(), |s| s.label)), "numKeys" => V::N(q.keys.len() as f64), "expression" => st(q.expr.clone().unwrap_or_default()), "expressionEnabled" => V::B(q.expr.is_some() && q.expr_on), "canSetExpression" | "canVaryOverTime" | "enabled" | "active" => V::B(true), "isTimeVarying" => V::B(q.animated() || q.expr.is_some()), "elided" | "selected" => V::B(false), "isSpatial" => V::B(q.spatial()), "dimensionsSeparated" => V::B(q.split.is_some()), "isSeparationFollower" | "isSeparationLeader" => V::B(false),
                    "isModified" => V::B(q.animated() || q.expr.is_some() || new_group(&g.kind, [1.; 2]).prop(&q.key).is_none_or(|d| d.value != q.value)), "numProperties" => V::N(0.), "propertyType" => st("PropertyType.PROPERTY"), "propertyDepth" => V::N(2.), "unitsText" => st(""), "selectedKeys" => nums(&self.hs().s.borrow().keys.iter().filter(|k| k.0 == l && k.1 == u && k.2 < q.keys.len()).map(|k| k.2 as f64 + 1.).collect::<Vec<_>>()),
                    "matchName" => st(PROPS.iter().find(|x| x.1 == q.key && (g.kind == "shape.transform") == x.0.starts_with("ADBE Vector ")).map(|x| x.0.to_string()).or_else(|| self.hs().names.iter().filter(|n| n.1 == g.kind).find_map(|n| n.2.iter().find(|p| p.1 == q.key).map(|p| p.0.parse::<u32>().map_or(p.0.clone(), |i| format!("{}-{i:04}", n.0))))).unwrap_or_else(|| q.key.clone())),
                    "propertyValueType" => st(format!("PropertyValueType.{}", match &q.value { Value::Num(_) => "OneD", Value::V2(_) => if q.spatial() { "TwoD_SPATIAL" } else { "TwoD" }, Value::V3(_) => if q.spatial() { "ThreeD_SPATIAL" } else { "ThreeD" }, Value::Color(_) => "COLOR", Value::Path(_) => "SHAPE", Value::Text(_) if g.kind == "text" => "TEXT_DOCUMENT", _ => "CUSTOM_VALUE" })),
                    "hasMin" | "hasMax" => V::B(matches!(s.map(|s| s.kind), Some(PKind::Num(..) | PKind::Percent(..)))), "minValue" | "maxValue" => match s.map(|s| s.kind) { Some(PKind::Num(a, b, _) | PKind::Percent(a, b)) => V::N(if k == "minValue" { a } else { b }), _ => V::U },
                    "propertyParameters" => match s.map(|s| s.kind) { Some(PKind::Choice(o)) => arr(o.iter().map(st).collect()), _ => V::U }, "defaultValue" => match s.map(|s| s.def) { Some(Def::N(n)) => V::N(n), _ => V::U },
                    _ => return Err(format!("Property.{k} belum didukung")),
                })
            })?,
        })
    }
    fn now(&self, c: u64) -> f64 { let s = self.hs().s.borrow(); if s.comp == Some(c) { s.time } else { 0. } }
    fn value_at(&self, c: u64, l: u64, u: u64, t: f64, pre: bool) -> R<V> {
        // Ekspresi dihitung dengan hitungan kedalamannya sendiri, terpisah dari fungsi skrip.
        let d = DEPTH.replace(0);
        let r = self.lay(c, l, |p, m, y| { let (g, q) = y.root.find_prop(u).ok_or("Properti sudah dihapus")?; let v = if pre { q.at(y.local(t)) } else { crate::eval::eval_prop(p, m, y, q, t) }; Ok(self.to_v(y, g, q, v)) });
        DEPTH.set(d);
        r
    }
    fn marklist(&self, c: u64, l: u64) -> R<Vec<Marker>> { if l == 0 { self.p(|p| p.comp(c).map(|c| c.markers.clone())).ok_or("Komposisi sudah dihapus".into()) } else { self.lay(c, l, |_, _, y| Ok(y.markers.iter().map(|m| Marker { t: y.to_comp(m.t), ..m.clone() }).collect())) } }
    fn put_marks(&self, c: u64, l: u64, mut v: Vec<Marker>) -> R<()> { v.sort_by(|a, b| a.t.total_cmp(&b.t)); if l == 0 { self.cm(c, |c| { c.markers = v; Ok(()) }) } else { self.lm(c, l, |y| { y.markers = v.into_iter().map(|m| Marker { t: y.local(m.t), ..m }).collect(); Ok(()) }) } }

    // ---------- Menulis ----------
    pub(super) fn h_set(&self, o: &H, k: &str, v: V) -> R<()> {
        let v = self.deref(v)?;
        let (n, b, s) = (self.num(&v).unwrap_or(f64::NAN), self.flag(&v)?, self.text(&v)?);
        let num = || if n.is_finite() { Ok(n) } else { Err(format!("'{k}' butuh angka")) };
        match o {
            H::Item(i) => {
                let i = *i;
                if k == "parentFolder" { let f = match v { V::H(H::Item(f)) => Some(f), _ => None }; if f == Some(i) { return Err("Folder tidak bisa berada di dalam dirinya sendiri".into()) } self.hs().s.borrow_mut().proj.item_mut(i).ok_or("Item sudah dihapus")?.folder = f; return Ok(()) }
                if k == "time" { let mut x = self.hs().s.borrow_mut(); if x.comp == Some(i) { x.time = num()?.max(0.) } return Ok(()) }
                if k == "selected" { let mut x = self.hs().s.borrow_mut(); x.items.retain(|x| *x != i); if b { x.items.push(i) } return Ok(()) }
                let mut x = self.hs().s.borrow_mut();
                let it = x.proj.item_mut(i).ok_or("Item sudah dihapus")?;
                match (k, &mut it.kind) {
                    ("name", _) => it.name = s, ("comment", _) => it.note = s, ("label", _) => it.label = num()?.clamp(0., 16.) as u8,
                    ("width", ItemKind::Comp(c)) => c.w = num()?.clamp(1., 30000.) as u32, ("height", ItemKind::Comp(c)) => c.h = num()?.clamp(1., 30000.) as u32,
                    ("duration", ItemKind::Comp(c)) => { c.dur = num()?.clamp(1. / c.fps, 360_000.); c.work = (0., c.dur) }
                    ("frameRate", ItemKind::Comp(c)) => c.fps = num()?.clamp(1., 999.), ("frameDuration", ItemKind::Comp(c)) => c.fps = (1. / num()?).clamp(1., 999.),
                    ("bgColor", ItemKind::Comp(c)) => { let w = self.vec(&v)?; (0..3).for_each(|i| c.bg[i] = w.get(i).copied().unwrap_or(0.).clamp(0., 1.)) }
                    ("workAreaStart", ItemKind::Comp(c)) => { let d = c.work.1 - c.work.0; let a = num()?.clamp(0., c.dur); c.work = (a, (a + d).min(c.dur)) } ("workAreaDuration", ItemKind::Comp(c)) => c.work.1 = (c.work.0 + num()?).min(c.dur),
                    ("motionBlur", ItemKind::Comp(c)) => c.motion_blur = b, ("shutterAngle", ItemKind::Comp(c)) => c.shutter = num()?.clamp(0., 720.), ("shutterPhase", ItemKind::Comp(c)) => c.phase = num()?.clamp(-360., 360.), ("motionBlurSamplesPerFrame", ItemKind::Comp(c)) => c.mb_samples = num()?.clamp(2., 64.) as u32,
                    ("displayStartTime", ItemKind::Comp(c)) => c.start = (num()? * c.fps).round() as i64, ("displayStartFrame", ItemKind::Comp(c)) => c.start = num()? as i64, ("dropFrame", ItemKind::Comp(c)) => c.drop = b, ("preserveNestedFrameRate", ItemKind::Comp(c)) => c.keep_fps = b, ("preserveNestedResolution", ItemKind::Comp(c)) => c.keep_res = b,
                    ("pixelAspect" | "frameBlending" | "draft3d" | "hideShyLayers" | "resolutionFactor", _) => {}
                    _ => return Err(format!("'{k}' pada item ini tidak bisa diubah")),
                }
                Ok(())
            }
            H::Layer(c, l) => {
                let (c, l) = (*c, *l);
                if k == "selected" { let mut x = self.hs().s.borrow_mut(); x.layers.retain(|x| *x != l); if b { x.comp = Some(c); x.layers.push(l) } return Ok(()) }
                if k == "parent" {
                    let to = match v { V::H(H::Layer(_, p)) => Some(p), _ => None };
                    let t = self.now(c);
                    // Seperti di After Effects, letak layer di gambar tidak berubah saat induknya diganti.
                    return if ops::set_parent(&mut self.hs().s.borrow_mut().proj, c, l, to, t) { Ok(()) } else { Err("Layer tidak bisa menjadi anak dari turunannya sendiri".into()) };
                }
                self.lm(c, l, |y| {
                    match k {
                        "name" => y.name = s, "comment" => y.note = s, "label" => y.color = num()?.clamp(0., 16.) as u8, "enabled" => y.visible = b, "audioEnabled" => y.audio = b, "solo" => y.solo = b, "locked" => y.lock = b, "shy" => y.shy = b, "effectsActive" => y.fx_on = b, "motionBlur" => y.motion_blur = b, "threeDLayer" => y.three_d = b, "adjustmentLayer" => y.adjustment = b, "guideLayer" => y.guide = b, "collapseTransformation" => y.collapse = b, "preserveTransparency" => y.keep = b,
                        "startTime" => { let d = num()? - y.start; y.shift(d) } "inPoint" => y.tin = num()?.min(y.tout - 1e-3), "outPoint" => y.tout = num()?.max(y.tin + 1e-3),
                        "stretch" => { let n = num()?; if n.abs() < 1. || n < 0. { return Err("stretch harus 1 atau lebih".into()) } let z = n / y.stretch.abs(); y.tin = y.start + (y.tin - y.start) * z; y.tout = y.start + (y.tout - y.start) * z; y.stretch = n }
                        "timeRemapEnabled" => { let d = y.tout - y.start; ops::enable_remap(y, d, b) }
                        "blendingMode" => { let w = norm(suffix(&s)); y.blend = Blend::ALL.iter().find(|b| norm(b.1) == w).ok_or(format!("Mode {s} tidak ada"))?.0 }
                        "trackMatteType" => match (suffix(&s), &mut y.matte) { ("NO_TRACK_MATTE", m) => *m = None, (t, Some(m)) => m.mode = matte(t), _ => return Err("Pakai layer.setTrackMatte(layerMatte, TrackMatteType.ALPHA)".into()) },
                        "quality" => y.quality = match suffix(&s) { "DRAFT" => 1, "WIREFRAME" => 2, _ => 0 }, "frameBlendingType" => y.frame_blend = match suffix(&s) { "FRAME_MIX" => FrameBlend::Mix, "PIXEL_MOTION" => FrameBlend::Motion, _ => FrameBlend::Off }, "autoOrient" => y.orient = match suffix(&s) { "ALONG_PATH" => 1, "CAMERA_OR_POINT_OF_INTEREST" => 2, _ => 0 },
                        "lightType" => if let Some(p) = y.root.child_mut("light").and_then(|g| g.prop_mut("type")) { p.value = Value::Num(match suffix(&s) { "AMBIENT" => 0., "SPOT" => 2., "PARALLEL" => 3., _ => 1. }) },
                        "samplingQuality" => y.bicubic = suffix(&s) == "BICUBIC",
                        _ => return Err(format!("Layer.{k} tidak bisa diubah")),
                    }
                    Ok(())
                })
            }
            H::Group(c, l, u) => self.lm(*c, *l, |y| {
                let g = y.root.find_group_mut(*u).ok_or("Grup sudah dihapus")?;
                match k {
                    "name" => g.name = s, "enabled" => g.enabled = b,
                    "maskMode" => if let Some(p) = g.prop_mut("mode") { p.value = Value::Num(["ADD", "SUBTRACT", "INTERSECT", "DIFFERENCE", "NONE", "LIGHTEN", "DARKEN"].iter().position(|m| *m == suffix(&s)).unwrap_or(0) as f64) }, "inverted" => if let Some(p) = g.prop_mut("invert") { p.value = Value::Num(b as u8 as f64) },
                    "selected" | "locked" | "rotoBezier" | "maskMotionBlur" | "color" => {}
                    _ => return Err(format!("PropertyGroup.{k} tidak bisa diubah")),
                }
                Ok(())
            }),
            H::Prop(c, l, u) => match k {
                "expression" => { if !s.is_empty() { check(&s)? } self.pm(*c, *l, *u, |q| { q.expr = (!s.is_empty()).then_some(s); q.expr_on = true; Ok(()) }) }
                "expressionEnabled" => self.pm(*c, *l, *u, |q| { q.expr_on = b; Ok(()) }),
                "dimensionsSeparated" => self.pm(*c, *l, *u, |q| { if b && q.split.is_none() { q.separate([next_id(), next_id(), next_id()]) } else if !b && q.split.is_some() { q.join() } Ok(()) }),
                "selected" => { if b { let mut x = self.hs().s.borrow_mut(); x.prop = Some((*l, *u)) } Ok(()) }
                "value" => Err("Pakai setValue(...) untuk mengubah nilai".into()),
                _ => Err(format!("Property.{k} tidak bisa diubah")),
            },
            H::Project => match k { "linearBlending" => { self.hs().s.borrow_mut().proj.color.linear = b; Ok(()) } "bitsPerChannel" | "timeDisplayType" | "expressionEngine" | "workingSpace" | "displayStartFrame" => Ok(()), _ => Err(format!("app.project.{k} tidak bisa diubah")) },
            H::Module(i) => if k == "file" { let p = match v { V::H(H::File(p)) => p.to_string(), _ => path_of(&s) }; if let Some(q) = self.hs().s.borrow_mut().queue.get_mut(*i) { q.1 = Some(p) } Ok(()) } else { Ok(()) },
            H::QueueItem(_) | H::App | H::Sys | H::Layout(_) | H::File(_) => Ok(()),
            H::Ui(i) => self.ui_set(*i, k, v),
            _ => Err(format!("'{k}' tidak bisa diubah")),
        }
    }

    // ---------- Fungsi ----------
    fn put_layer(&self, c: u64, l: Layer) -> R<V> { let id = l.id; self.cm(c, |m| { m.layers.insert(0, l); Ok(()) })?; Ok(h(H::Layer(c, id))) }
    pub(super) fn h_method(&self, o: &H, f: &str, a: &[V]) -> R<V> {
        let x = self.hs();
        let t = |i: usize| -> R<String> { match a.get(i) { None | Some(V::U) => Ok(String::new()), Some(v) => self.text(v) } };
        let col = |v: &V| -> R<[f64; 4]> { let c = self.vec(v)?; Ok([0, 1, 2].map(|i| c.get(i).copied().unwrap_or(0.).clamp(0., 1.))).map(|c| [c[0], c[1], c[2], 1.]) };
        Ok(match o {
            H::App => match f {
                "beginUndoGroup" => { let mut s = x.s.borrow_mut(); if s.label.is_empty() { s.label = t(0)? } V::U }
                "executeCommand" | "findMenuCommandId" => return Err("Menjalankan perintah menu lewat skrip belum didukung".into()),
                "scheduleTask" | "setTimeout" => return Err("Skrip yang berjalan di latar belum didukung".into()), "newProject" => return Err("Skrip tidak boleh menutup proyek yang terbuka".into()),
                "haveSetting" => V::B(false), "getSetting" | "getPrefAsString" => st(""), "getPrefAsLong" => V::N(0.), _ => V::U,
            },
            H::Sys => match f { "writeln" | "write" => { x.io.log(&t(0)?); V::U } "sleep" => { let end = std::time::Instant::now() + std::time::Duration::from_millis(self.n(a, 0, 0.)?.clamp(0., 60_000.) as u64); while std::time::Instant::now() < end { if x.stop.load(Ordering::Relaxed) { return Err(STOP.into()) } std::thread::sleep(std::time::Duration::from_millis(10)) } V::U } "getenv" => std::env::var(t(0)?).map_or(V::U, st), _ => V::U },
            H::Project => match f {
                "item" => self.h_index(&H::Items(None, true), &self.arg(a, 0)?)?,
                "itemByID" => { let i = self.n(a, 0, 0.)? as u64; if self.p(|p| p.item(i).is_some()) { h(H::Item(i)) } else { V::U } }
                "layerByID" => { let i = self.n(a, 0, 0.)? as u64; self.p(|p| p.comps().find(|c| c.2.layer(i).is_some()).map(|c| c.0)).map_or(V::U, |c| h(H::Layer(c, i))) }
                "importFile" => { let p = match self.arg(a, 0)? { V::O(o) => match o.borrow().get("file") { Some(v) => self.text(v)?, None => String::new() }, v => self.text(&v)? }; h(H::Item(x.io.import(&mut x.s.borrow_mut().proj, &path_of(&p))?)) }
                "removeUnusedFootage" => { let s = &mut *x.s.borrow_mut(); let keep: Vec<u64> = s.proj.comps().map(|c| c.0).collect(); let u = ops::unused(&s.proj, &keep); ops::delete_items(&mut s.proj, &u); V::N(u.len() as f64) }
                "reduceProject" => { let keep = self.list(self.arg(a, 0)?)?.iter().filter_map(|v| if let V::H(H::Item(i)) = v { Some(*i) } else { None }).collect::<Vec<_>>(); let s = &mut *x.s.borrow_mut(); let u = ops::unused(&s.proj, &keep); ops::delete_items(&mut s.proj, &u); V::N(u.len() as f64) }
                "consolidateFootage" => V::N(ops::consolidate(&mut x.s.borrow_mut().proj) as f64),
                "showWindow" => V::U,
                _ => return Err(format!("app.project.{f}() belum didukung; simpan atau tutup proyek dari menu File")),
            },
            H::Queue => match f {
                "add" => { let V::H(H::Item(c)) = self.arg(a, 0)? else { return Err("renderQueue.items.add butuh komposisi".into()) }; let mut s = x.s.borrow_mut(); s.queue.push((c, None)); h(H::QueueItem(s.queue.len() - 1)) }
                "item" => self.h_index(o, &self.arg(a, 0)?)?,
                "render" => { x.io.log("Komposisi sudah masuk Render Queue. Klik Render di sana untuk memulainya."); V::U }
                _ => V::U,
            },
            H::QueueItem(i) => match f { "outputModule" => h(H::Module(*i)), "remove" => { let mut s = x.s.borrow_mut(); if *i < s.queue.len() { s.queue.remove(*i); } V::U } _ => V::U },
            H::Module(_) | H::Layout(_) => V::U,
            H::Items(d, all) => match f {
                "addComp" => { let (n, w, hh, fps) = (t(0)?, self.n(a, 1, 1920.)?, self.n(a, 2, 1080.)?, self.n(a, 5, 30.)?.clamp(1., 999.)); if !(1. ..=30000.).contains(&w) || !(1. ..=30000.).contains(&hh) { return Err("Ukuran komposisi harus 1 sampai 30000".into()) } let c = Comp::new(w as u32, hh as u32, fps, self.n(a, 4, 10.)?.clamp(1. / fps, 360_000.)); let mut s = x.s.borrow_mut(); h(H::Item(s.proj.add(&n, ItemKind::Comp(c), *d))) }
                "addFolder" => h(H::Item(x.s.borrow_mut().proj.add(&t(0)?, ItemKind::Folder, *d))),
                _ => self.h_index(&H::Items(*d, *all), &self.arg(a, 0)?)?,
            },
            H::Item(i) => match f {
                "remove" => { let s = &mut *x.s.borrow_mut(); ops::delete_items(&mut s.proj, &[*i]); if s.comp == Some(*i) { s.comp = None } s.items.retain(|x| x != i); V::U }
                "duplicate" => { let s = &mut *x.s.borrow_mut(); let it = s.proj.item(*i).ok_or("Item sudah dihapus")?; let (n, k, d) = (format!("{} 2", it.name), it.kind.clone(), it.folder); h(H::Item(s.proj.add(&n, k, d))) }
                "openInViewer" => { let mut s = x.s.borrow_mut(); if s.proj.comp(*i).is_some() { s.comp = Some(*i); s.layers.clear() } h(H::Item(*i)) }
                "layer" => match self.arg(a, 0)? { V::N(n) => self.h_index(&H::Layers(*i), &V::N(n))?, V::H(H::Layer(c, l)) => { let k = self.lay(c, l, |_, m, _| Ok(m.index_of(l).unwrap_or(0) as f64 + 1.))?; self.h_index(&H::Layers(*i), &V::N(k + self.n(a, 1, 0.)?))? } v => { let n = self.text(&v)?; match self.h_method(&H::Layers(*i), "byName", &[v])? { V::U => return Err(format!("Layer '{n}' tidak ada")), v => v } } },
                "item" => self.h_index(&H::Items(Some(*i), false), &self.arg(a, 0)?)?,
                "replace" => { let p = path_of(&t(0)?); let s = &mut *x.s.borrow_mut(); let n = x.io.import(&mut s.proj, &p)?; let k = s.proj.item(n).map(|i| i.kind.clone()); s.proj.items.retain(|x| x.id != n); if let (Some(k), Some(it)) = (k, s.proj.item_mut(*i)) { it.kind = k } V::U }
                _ => return Err(format!("{f}() pada item belum didukung")),
            },
            H::Layers(c) => {
                let (size, dur) = self.p(|p| p.comp(*c).map(|c| ([c.w as f64, c.h as f64], c.dur))).ok_or("Komposisi sudah dihapus")?;
                match f {
                    "byName" => { let n = t(0)?; self.p(|p| p.comp(*c).and_then(|c| c.layers.iter().find(|l| l.name == n).map(|l| l.id))).map_or(V::U, |l| h(H::Layer(*c, l))) }
                    "addSolid" => {
                        let k = col(&self.arg(a, 0)?)?;
                        let (w, hh) = (self.n(a, 2, size[0])?.clamp(1., 30000.), self.n(a, 3, size[1])?.clamp(1., 30000.));
                        let mut l = Layer::new(&t(1)?, LayerKind::Solid, self.n(a, 5, dur)?.max(0.01), size);
                        if let Some(g) = l.root.child_mut("source") { if let Some(p) = g.prop_mut("color") { p.value = Value::Color(k) } if let Some(p) = g.prop_mut("size") { p.value = Value::V2([w, hh]) } }
                        l.tr_mut("anchor").value = Value::V3([w / 2., hh / 2., 0.]);
                        self.put_layer(*c, l)?
                    }
                    "addText" | "addBoxText" => {
                        let (bx, s) = if f == "addBoxText" { (Some(self.vec(&self.arg(a, 0)?)?), self.arg(a, 1)?) } else { (None, self.arg(a, 0)?) };
                        let doc = if let V::O(o) = &s { Some(o.borrow().clone()) } else { None };
                        let w = match &doc { Some(o) => self.text(o.get("text").unwrap_or(&V::S("".into())))?, None if matches!(s, V::U) => String::new(), None => self.text(&s)? }.replace("\r\n", "\n").replace('\r', "\n");
                        let mut l = Layer::new(if w.is_empty() { "<empty text layer>" } else { w.lines().next().unwrap_or("Text") }, LayerKind::Text, dur, size);
                        if let Some(g) = l.root.child_mut("text") { if let Some(p) = g.prop_mut("text") { p.value = Value::Text(w) } if let Some(p) = g.prop_mut("align") { p.value = Value::Num(0.) } if let Some(b) = bx.filter(|b| b.len() > 1) { for (k, v) in [("wrap", b[0]), ("box_h", b[1])] { if let Some(p) = g.prop_mut(k) { p.value = Value::Num(v) } } } }
                        let v = self.put_layer(*c, l)?;
                        if let (Some(o), V::H(H::Layer(c, l))) = (doc, &v) { self.style(*c, *l, &o)? }
                        v
                    }
                    "addShape" => self.put_layer(*c, Layer::new("Shape Layer", LayerKind::Shape, dur, size))?,
                    "addNull" => { let k = self.p(|p| p.comp(*c).map_or(0, |c| c.layers.iter().filter(|l| l.kind == LayerKind::Null).count())) + 1; self.put_layer(*c, Layer::new(&format!("Null {k}"), LayerKind::Null, self.n(a, 0, dur)?.max(0.01), size))? }
                    "addCamera" | "addLight" => {
                        let mut l = Layer::new(&t(0)?, if f == "addCamera" { LayerKind::Camera } else { LayerKind::Light }, dur, size);
                        if let V::A(_) = self.arg(a, 1)? { let v = self.vec(&self.arg(a, 1)?)?; if v.len() > 1 { let z = l.tr("position").value.v3()[2]; l.tr_mut("position").value = Value::V3([v[0], v[1], z]) } }
                        self.put_layer(*c, l)?
                    }
                    "add" => {
                        let V::H(H::Item(i)) = self.arg(a, 0)? else { return Err("layers.add butuh footage atau komposisi dari app.project".into()) };
                        if self.p(|p| p.contains(i, *c)) { return Err("Komposisi tidak bisa dimasukkan ke dalam dirinya sendiri".into()) }
                        let (n, z, d) = self.p(|p| p.item(i).zip(p.item_size(i)).map(|(i, s)| (i.name.clone(), s.0, s.1))).ok_or("Item sudah dihapus")?;
                        let mut l = Layer::new(&n, LayerKind::Item(i), self.n(a, 1, if d > 0. { d } else { dur })?.max(0.01), size);
                        l.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
                        self.put_layer(*c, l)?
                    }
                    "precompose" => {
                        let ix: Vec<f64> = self.vec(&self.arg(a, 0)?)?;
                        let ids: Vec<u64> = self.p(|p| p.comp(*c).map(|m| ix.iter().filter_map(|i| m.layers.get((*i as usize).wrapping_sub(1)).map(|l| l.id)).collect())).unwrap_or_default();
                        let all = match a.get(2) { None | Some(V::U) => true, Some(v) => self.truthy(v)? };
                        let s = &mut *x.s.borrow_mut();
                        let n = if all || ids.len() != 1 { ops::precompose(&mut s.proj, *c, &ids, &t(1)?).map(|r| r.0) } else { ops::precompose_leave(&mut s.proj, *c, ids[0], &t(1)?) };
                        h(H::Item(n.ok_or("Layer yang dipilih tidak bisa di-precompose")?))
                    }
                    _ => return Err(format!("layers.{f}() belum didukung")),
                }
            }
            H::Layer(c, l) => return self.layer_method(*c, *l, f, a),
            H::Group(c, l, u) => match f {
                "property" => { let g = self.gr(*c, *l, *u, |_, g| Ok(g.clone()))?; self.find(*c, *l, &g, &self.arg(a, 0)?)?.unwrap_or(V::U) }
                "propertyGroup" => self.parent(*c, *l, *u)?,
                "canAddProperty" => V::B(self.kind_for(*c, *l, *u, &t(0)?).is_ok()),
                "addProperty" => return self.add_property(*c, *l, *u, &t(0)?),
                "remove" => { self.lm(*c, *l, |y| if y.root.remove_group(*u) { Ok(()) } else { Err("Grup ini tidak bisa dihapus".into()) })?; V::U }
                "duplicate" => { let (g, i) = self.up(*c, *l, *u)?.ok_or("Grup ini tidak bisa digandakan")?; self.lm(*c, *l, |y| { let g = y.root.find_group_mut(g).ok_or("Grup sudah dihapus")?; let Node::Group(mut n) = g.items[i].clone() else { return Ok(V::U) }; n.renew(); let u = n.uid; g.items.insert(i + 1, Node::Group(n)); Ok(h(H::Group(*c, *l, u))) })? }
                "moveTo" => { let (g, i) = self.up(*c, *l, *u)?.ok_or("Grup ini tidak bisa dipindah")?; let k = self.n(a, 0, 1.)?.max(1.) as usize - 1; self.lm(*c, *l, |y| { let g = y.root.find_group_mut(g).ok_or("Grup sudah dihapus")?; let n = g.items.remove(i); let k = k.min(g.items.len()); g.items.insert(k, n); Ok(()) })?; V::U }
                _ => V::U,
            },
            H::Prop(c, l, u) => return self.prop_method2(*c, *l, *u, f, a),
            H::Marks(c, l) => {
                let mut m = self.marklist(*c, *l)?;
                let mk = |t: f64, v: &V| -> R<Marker> { Ok(match v { V::O(o) => { let o = o.borrow(); let n = |k: &str| o.get(k).map_or(Ok(0.), |v| self.num(v)); Marker { t, text: o.get("comment").map_or(Ok(String::new()), |v| self.text(v))?, dur: n("duration")?.max(0.), color: n("label")?.clamp(0., 16.) as u8 } } v => Marker::at(t, self.text(v)?) }) };
                let val = |m: &Marker| obj([("comment", st(&m.text)), ("duration", V::N(m.dur)), ("label", V::N(m.color as f64)), ("chapter", st("")), ("url", st(""))]);
                let at = |m: &[Marker]| -> R<usize> { let i = self.n(a, 0, 1.)? as usize; if i >= 1 && i <= m.len() { Ok(i - 1) } else { Err(format!("Marker nomor {i} tidak ada")) } };
                match f {
                    "setValueAtTime" => { let t = self.n(a, 0, 0.)?; m.retain(|m| !close(m.t, t)); m.push(mk(t, &self.arg(a, 1)?)?); self.put_marks(*c, *l, m)?; V::U }
                    "setValueAtKey" => { let i = at(&m)?; m[i] = mk(m[i].t, &self.arg(a, 1)?)?; self.put_marks(*c, *l, m)?; V::U }
                    "removeKey" => { let i = at(&m)?; m.remove(i); self.put_marks(*c, *l, m)?; V::U }
                    "keyTime" => V::N(m[at(&m)?].t), "keyValue" => val(&m[at(&m)?]),
                    "nearestKeyIndex" => { let t = self.n(a, 0, 0.)?; V::N((0..m.len()).min_by(|a, b| (m[*a].t - t).abs().total_cmp(&(m[*b].t - t).abs())).map_or(0., |i| i as f64 + 1.)) }
                    _ => return Err(format!("Marker.{f}() belum didukung")),
                }
            }
            H::File(p) | H::Folder(p) => self.file_method(p, f, a)?,
            H::Ui(i) => return self.ui_method(*i, f, a),
        })
    }
    fn layer_method(&self, c: u64, l: u64, f: &str, a: &[V]) -> R<V> {
        let x = self.hs();
        let other = |v: V| match v { V::H(H::Layer(_, l)) => Ok(l), _ => Err(format!("{f} butuh sebuah layer")) };
        let place = |at: &dyn Fn(&Comp) -> usize| self.cm(c, |m| { let i = m.index_of(l).ok_or("Layer sudah dihapus")?; let y = m.layers.remove(i); let k = at(m).min(m.layers.len()); m.layers.insert(k, y); Ok(V::U) });
        Ok(match f {
            "property" => self.of_layer(c, l, &self.arg(a, 0)?)?.unwrap_or(V::U),
            "effect" | "mask" => { let g = self.lay(c, l, |_, _, y| y.root.child(if f == "effect" { "effects" } else { "masks" }).cloned().ok_or("Layer ini tidak bisa diberi efek".into()))?; if a.is_empty() { h(H::Group(c, l, g.uid)) } else { self.find(c, l, &g, &self.arg(a, 0)?)?.unwrap_or(V::U) } }
            "remove" => { self.cm(c, |m| { ops::delete_layers(m, &[l]); Ok(()) })?; x.s.borrow_mut().layers.retain(|i| *i != l); V::U }
            "duplicate" => { let n = self.cm(c, |m| Ok(ops::duplicate(m, &[l])))?; h(H::Layer(c, *n.first().ok_or("Layer ini tidak bisa digandakan")?)) }
            "moveToBeginning" => place(&|_| 0)?, "moveToEnd" => place(&|m| m.layers.len())?,
            "moveBefore" => { let o = other(self.arg(a, 0)?)?; place(&|m| m.index_of(o).unwrap_or(0))? } "moveAfter" => { let o = other(self.arg(a, 0)?)?; place(&|m| m.index_of(o).map_or(0, |i| i + 1))? }
            "setParentWithJump" => { let p = match self.arg(a, 0)? { V::H(H::Layer(_, p)) => Some(p), _ => None }; self.cm(c, |m| { if p.is_some_and(|p| !m.can_parent(l, p)) { return Err("Layer tidak bisa menjadi anak dari turunannya sendiri".into()) } if let Some(y) = m.layer_mut(l) { y.parent = p } Ok(()) })?; V::U }
            "replaceSource" => { let V::H(H::Item(i)) = self.arg(a, 0)? else { return Err("replaceSource butuh item dari app.project".into()) }; if !ops::replace_source(&mut x.s.borrow_mut().proj, c, l, i) { return Err("Isi layer ini tidak bisa diganti".into()) } V::U }
            "copyToComp" => { let V::H(H::Item(d)) = self.arg(a, 0)? else { return Err("copyToComp butuh komposisi".into()) }; let y = self.lay(c, l, |_, _, y| Ok(ops::clone_layers(std::slice::from_ref(y))))?; self.cm(d, |m| { m.layers.splice(0..0, y); Ok(()) })?; V::U }
            "activeAtTime" => { let t = self.n(a, 0, 0.)?; V::B(self.lay(c, l, |_, _, y| Ok(y.visible && y.active(t)))?) }
            "sourceRectAtTime" => { let t = self.n(a, 0, 0.)?; let r = self.lay(c, l, |p, m, y| Ok(BOUNDS.get().and_then(|b| b(p, c, l, t)).unwrap_or_else(|| { let s = p.layer_size(m, y); [0., 0., s[0], s[1]] })))?; obj([("left", V::N(r[0])), ("top", V::N(r[1])), ("width", V::N(r[2])), ("height", V::N(r[3]))]) }
            "setTrackMatte" => { let o = other(self.arg(a, 0)?)?; let k = self.text(&self.arg(a, 1)?)?; self.cm(c, |m| { if m.layer(o).is_none() || o == l { return Err("Matte harus layer lain di komposisi yang sama".into()) } if let Some(y) = m.layer_mut(l) { y.matte = Some(Matte { layer: o, mode: matte(suffix(&k)) }) } if let Some(y) = m.layer_mut(o) { y.visible = false } Ok(()) })?; V::U }
            "removeTrackMatte" => { self.lm(c, l, |y| { y.matte = None; Ok(()) })?; V::U }
            "addProperty" => { let g = self.lay(c, l, |_, _, y| y.root.child("effects").map(|g| g.uid).ok_or("Layer ini tidak bisa diberi efek".into()))?; self.add_property(c, l, g, &self.text(&self.arg(a, 0)?)?)? }
            "openInViewer" => V::U,
            "sourcePointToComp" => { let v = self.vec(&self.arg(a, 0)?)?; let t = self.now(c); self.lay(c, l, |p, m, y| Ok(layer_to_comp(p, m, y, t, [v.first().copied().unwrap_or(0.), v.get(1).copied().unwrap_or(0.), 0.]).map_or(V::U, |q| nums(&q))))? }
            _ => return Err(format!("Layer.{f}() belum didukung")),
        })
    }
    /// Jenis grup yang dimaksud `addProperty(nama)` di dalam grup `u`.
    fn kind_for(&self, c: u64, l: u64, u: u64, n: &str) -> R<(String, bool)> {
        let parent = self.gr(c, l, u, |_, g| Ok(g.kind.clone()))?;
        let w = norm(n);
        let no = || format!("'{n}' tidak bisa ditambahkan di sini");
        Ok(match parent.as_str() {
            "effects" => {
                if let Some(x) = self.hs().names.iter().find(|x| x.0 == n && x.1.starts_with("fx.")) { return Ok((x.1.into(), false)) }
                let e = effects().find(|e| norm(e.label) == w || e.kind == n).or_else(|| effects().find(|e| crate::registry::aliases(e.kind).split(',').any(|a| norm(a) == w)));
                (e.ok_or(format!("Efek '{n}' tidak ada di Bernka Motion"))?.kind.to_string(), false)
            }
            "masks" if matches!(n, "ADBE Mask Atom" | "Mask") => ("mask".into(), false),
            "animators" if matches!(n, "ADBE Text Animator" | "Animator") => ("animator".into(), false),
            "animator" => match n { "ADBE Text Selector" | "Range Selector" => ("sel.range".into(), false), "ADBE Text Wiggly Selector" | "Wiggly Selector" => ("sel.wiggly".into(), false), "ADBE Text Expressible Selector" | "Expression Selector" => ("sel.expr".into(), false), _ => (String::new(), true) },
            "contents" | "shape.group" => {
                if let Some(x) = GROUPS.iter().find(|x| x.0 == n && x.1.starts_with("shape.")) { return Ok((x.1.into(), false)) }
                if let Some(x) = self.hs().names.iter().find(|x| x.0 == n && x.1.starts_with("shape.")) { return Ok((x.1.into(), false)) }
                (crate::registry::all().filter(|g| g.kind.starts_with("shape.") && g.kind != "shape.transform").find(|g| norm(g.label) == w).ok_or_else(no)?.kind.to_string(), false)
            }
            _ => return Err(no()),
        })
    }
    fn add_property(&self, c: u64, l: u64, u: u64, n: &str) -> R<V> {
        let (kind, own) = self.kind_for(c, l, u, n)?;
        if own {
            // Properti animator sudah ada semua; warna perlu dinyalakan dulu.
            let g = self.gr(c, l, u, |_, g| Ok(g.clone()))?;
            let v = self.find(c, l, &g, &st(n))?.ok_or(format!("'{n}' tidak bisa ditambahkan di sini"))?;
            if let V::H(H::Prop(_, _, p)) = &v { let on = g.find_prop(*p).map(|q| format!("{}_on", q.1.key)); self.lm(c, l, |y| { if let Some(q) = on.and_then(|k| y.root.find_group_mut(u)?.prop_mut(&k)) { q.value = Value::Num(1.) } Ok(()) })? }
            return Ok(v);
        }
        let size = self.lay(c, l, |p, m, y| Ok(p.layer_size(m, y)))?;
        self.lm(c, l, |y| {
            let g = y.root.find_group_mut(u).ok_or("Grup sudah dihapus")?;
            let mut x = new_group(&kind, if kind.starts_with("shape.") || kind == "animator" || kind.starts_with("sel.") { [100.; 2] } else { size });
            let k = g.groups().filter(|x| x.kind == kind).count() + 1;
            if kind == "shape.group" { x.items.push(Node::Group(new_group("shape.transform", [100.; 2]))) }
            if matches!(kind.as_str(), "mask" | "shape.group" | "animator") || k > 1 { x.name = format!("{} {k}", x.name.trim_end_matches(|c: char| c.is_ascii_digit() || c == ' ')) }
            if kind == "fx.brightness" { if let Some(p) = x.prop_mut("legacy") { p.value = Value::Num(0.) } }
            if kind == "fx.hue" || kind == "fx.bw" { if let Some(p) = x.prop_mut("ps") { p.value = Value::Num(1.) } }
            let id = x.uid;
            // Transform grup selalu paling akhir; Layer Styles sesudah semua efek.
            let at = g.items.iter().position(|n| matches!(n, Node::Group(x) if x.kind == "shape.transform" || x.kind == "fx.styles")).unwrap_or(g.items.len());
            g.items.insert(at, Node::Group(x));
            Ok(h(H::Group(c, l, id)))
        })
    }
    fn prop_method2(&self, c: u64, l: u64, u: u64, f: &str, a: &[V]) -> R<V> {
        let time = |i: usize| -> R<f64> { let t = self.n(a, i, f64::NAN)?; if t.is_finite() { Ok(t) } else { Err(format!("{f} butuh waktu dalam detik")) } };
        let local = |t: f64| self.lay(c, l, |_, _, y| Ok(y.local(t)));
        let key = |i: usize| -> R<usize> { let n = self.pr(c, l, u, |_, _, q| Ok(q.keys.len()))?; let k = self.n(a, i, 0.)?; if k >= 1. && k as usize <= n { Ok(k as usize - 1) } else { Err(format!("Keyframe nomor {k} tidak ada; properti ini punya {n}")) } };
        let val = |v: &V| self.pr(c, l, u, |_, g, q| self.to_value(g, q, v));
        let doc = |v: &V| -> R<()> { if let V::O(o) = v { if self.pr(c, l, u, |_, g, q| Ok(g.kind == "text" && q.key == "text"))? { self.style(c, l, &o.borrow().clone())? } } Ok(()) };
        let split = || self.pr(c, l, u, |_, _, q| if q.split.is_some() { Err("Dimensi properti ini terpisah; isi X Position dan Y Position".into()) } else { Ok(()) });
        Ok(match f {
            "setValue" => { split()?; let v = self.arg(a, 0)?; let w = val(&v)?; let t = local(self.now(c))?; self.pm(c, l, u, |q| { q.set(t, w); Ok(()) })?; doc(&v)?; V::U }
            "setValueAtTime" => { split()?; let (t, v) = (local(time(0)?)?, self.arg(a, 1)?); let w = val(&v)?; self.pm(c, l, u, |q| { q.set_key(t, w); Ok(()) })?; doc(&v)?; V::U }
            "setValuesAtTimes" => { split()?; let (t, v) = (self.vec(&self.arg(a, 0)?)?, self.list(self.arg(a, 1)?)?); if t.len() != v.len() { return Err("Jumlah waktu dan nilai harus sama".into()) } for (t, v) in t.iter().zip(&v) { let (t, w) = (local(*t)?, val(v)?); self.pm(c, l, u, |q| { q.set_key(t, w); Ok(()) })? } V::U }
            "setValueAtKey" => { let (i, v) = (key(0)?, self.arg(a, 1)?); let w = val(&v)?; self.pm(c, l, u, |q| { q.keys[i].v = w; Ok(()) })?; doc(&v)?; V::U }
            "addKey" => { let t = time(0)?; let w = self.pr(c, l, u, |y, _, q| Ok(q.at(y.local(t))))?; let t = local(t)?; V::N(self.pm(c, l, u, |q| Ok(q.set_key(t, w)))? as f64 + 1.) }
            "valueAtTime" => return self.value_at(c, l, u, time(0)?, match a.get(1) { Some(v) => self.truthy(v)?, None => false }),
            "keyTime" => { let i = key(0)?; V::N(self.pr(c, l, u, |y, _, q| Ok(y.to_comp(q.keys[i].t)))?) }
            "keyValue" => { let i = key(0)?; self.pr(c, l, u, |y, g, q| Ok(self.to_v(y, g, q, q.keys[i].v.clone())))? }
            "nearestKeyIndex" => { let t = local(time(0)?)?; V::N(self.pr(c, l, u, |_, _, q| (0..q.keys.len()).min_by(|a, b| (q.keys[*a].t - t).abs().total_cmp(&(q.keys[*b].t - t).abs())).ok_or("Properti ini belum punya keyframe".into()))? as f64 + 1.) }
            "removeKey" => { let i = key(0)?; let t = self.pr(c, l, u, |_, _, q| Ok(q.keys[i].v.clone()))?; self.pm(c, l, u, |q| { q.keys.remove(i); if q.keys.is_empty() { q.value = t } Ok(()) })?; V::U }
            "setInterpolationTypeAtKey" => {
                let i = key(0)?;
                let kind = |k: usize| -> R<Interp> { Ok(match suffix(&self.text(&self.arg(a, k)?)?) { "HOLD" => Interp::Hold, "BEZIER" => Interp::Bezier, _ => Interp::Linear }) };
                let out = if a.len() > 2 { kind(2)? } else { kind(1)? };
                let inn = kind(1)?;
                self.pm(c, l, u, |q| {
                    // Di sini jenis interpolasi dimiliki ruas antara dua keyframe.
                    q.keys[i].interp = out;
                    if i > 0 && q.keys[i - 1].interp != Interp::Hold { if inn == Interp::Bezier { q.keys[i - 1].interp = Interp::Bezier } else if inn == Interp::Linear && q.keys[i - 1].interp == Interp::Bezier { q.keys[i].hin = Handle { x: 1. / 3., y: 1. / 3. } } }
                    Ok(())
                })?;
                V::U
            }
            "setTemporalEaseAtKey" => {
                let i = key(0)?;
                let one = |v: V| -> R<(f64, f64)> { let v = match v { V::A(x) => x.borrow().first().cloned().unwrap_or(V::U), v => v }; match v { V::O(o) => { let o = o.borrow(); let n = |k: &str| o.get(k).map_or(Ok(0.), |v| self.num(v)); Ok((n("speed")?, n("influence")?)) } _ => Err("setTemporalEaseAtKey butuh [new KeyframeEase(kecepatan, pengaruh)]".into()) } };
                let inn = one(self.arg(a, 1)?)?;
                let out = if a.len() > 2 { one(self.arg(a, 2)?)? } else { inn };
                self.pm(c, l, u, |q| { if i > 0 { ease(q, i - 1, false, inn.0, inn.1) } ease(q, i, true, out.0, out.1); Ok(()) })?;
                V::U
            }
            "keyInTemporalEase" | "keyOutTemporalEase" => {
                let i = key(0)?;
                let (s, x) = self.pr(c, l, u, |_, _, q| {
                    let (a, hd) = if f == "keyInTemporalEase" { (i.checked_sub(1), q.keys[i].hin) } else { (Some(i).filter(|i| i + 1 < q.keys.len()), q.keys[i].hout) };
                    Ok(match a { Some(a) => { let d = step(&q.keys[a], &q.keys[a + 1]) / (q.keys[a + 1].t - q.keys[a].t).max(1e-9); if q.keys[a].interp == Interp::Bezier { (d * hd.y / hd.x.max(1e-6), hd.x * 100.) } else { (if q.keys[a].interp == Interp::Hold { 0. } else { d }, 16.667) } } None => (0., 16.667) })
                })?;
                arr(vec![obj([("speed", V::N(s)), ("influence", V::N(x))])])
            }
            "keyInInterpolationType" | "keyOutInterpolationType" => { let i = key(0)?; let t = self.pr(c, l, u, |_, _, q| Ok(q.keys[if f == "keyInInterpolationType" { i.saturating_sub(1) } else { i }].interp))?; st(format!("KeyframeInterpolationType.{}", match t { Interp::Hold => "HOLD", Interp::Linear => "LINEAR", _ => "BEZIER" })) }
            "setSpatialTangentsAtKey" => { let i = key(0)?; let v = |k: usize| -> R<[f64; 3]> { let v = self.vec(&self.arg(a, k)?)?; Ok([0, 1, 2].map(|i| v.get(i).copied().unwrap_or(0.))) }; let (x, y) = (v(1)?, v(if a.len() > 2 { 2 } else { 1 })?); self.pm(c, l, u, |q| { q.keys[i].ti = Some(x); q.keys[i].to = Some(y); Ok(()) })?; V::U }
            "keyInSpatialTangent" | "keyOutSpatialTangent" => { let i = key(0)?; nums(&self.pr(c, l, u, |_, _, q| Ok(q.tangent(i, f == "keyOutSpatialTangent")))?) }
            "setSpatialAutoBezierAtKey" => { let (i, b) = (key(0)?, self.truthy(&self.arg(a, 1)?)?); self.pm(c, l, u, |q| { q.keys[i].smooth = b; if b { q.keys[i].ti = None; q.keys[i].to = None } Ok(()) })?; V::U }
            "setRovingAtKey" => { let (i, b) = (key(0)?, self.truthy(&self.arg(a, 1)?)?); self.pm(c, l, u, |q| { q.keys[i].rove = b; Ok(()) })?; V::U } "keyRoving" => { let i = key(0)?; V::B(self.pr(c, l, u, |_, _, q| Ok(q.keys[i].rove))?) }
            "isInterpolationTypeValid" | "canAddToMotionGraphicsTemplate" => V::B(true), "keySelected" => V::B(false), "propertyGroup" => self.parent(c, l, u)?,
            "addToMotionGraphicsTemplate" | "addToMotionGraphicsTemplateAs" => {
                let d = self.pr(c, l, u, |y, g, q| if essential::can(g, q) { Ok(format!("{} {}", y.name, prop_spec(&g.kind, &q.key).map_or("", |s| s.label))) } else { Err("Properti ini tidak bisa dijadikan Essential Property".into()) })?;
                let n = if f.ends_with("As") { self.text(&self.arg(a, 1)?)? } else { d };
                self.cm(c, |m| { if !m.essential.iter().any(|e| e.prop == u) { m.essential.push(essential::Essential { name: n, prop: u }) } Ok(()) })?;
                V::B(true)
            }
            "getSeparationFollower" => { let i = self.n(a, 0, 0.)? as usize; h(H::Prop(c, l, self.pr(c, l, u, |_, _, q| q.split.as_ref().and_then(|s| s.get(i)).map(|p| p.uid).ok_or("Dimensi properti ini tidak terpisah".into()))?)) }
            "remove" | "setPropertyParameters" => return Err(format!("Property.{f}() belum didukung")),
            _ => V::U,
        })
    }

    // ---------- Berkas ----------
    fn file_get(&self, o: &H, p: &str, k: &str) -> R<V> {
        let q = std::path::Path::new(p);
        let name = q.file_name().and_then(|n| n.to_str()).unwrap_or("");
        Ok(match k {
            "name" | "displayName" => st(name), "fsName" => st(if cfg!(windows) { p.replace('/', "\\") } else { p.to_string() }), "fullName" | "absoluteURI" | "relativeURI" => st(p.replace('\\', "/")), "exists" => V::B(if matches!(o, H::Folder(_)) { q.is_dir() } else { q.is_file() }), "length" => V::N(std::fs::metadata(q).map_or(0., |m| m.len() as f64)),
            "path" => st(q.parent().and_then(|p| p.to_str()).unwrap_or("").replace('\\', "/")), "parent" => q.parent().and_then(|p| p.to_str()).map_or(V::U, |p| h(H::Folder(p.into()))), "error" => st(""), "encoding" => st("UTF-8"), "eof" => V::B(self.hs().files.borrow().get(p).is_none_or(|f| f.1 >= f.0.len())),
            _ => nat(k, o),
        })
    }
    fn file_method(&self, p: &str, f: &str, a: &[V]) -> R<V> {
        let x = self.hs();
        let may = || if x.io.may_write() { Ok(()) } else { Err("Skrip ini ingin menulis berkas. Nyalakan Preferences > Scripting & Expressions > Allow Scripts to Write Files bila Anda memercayainya".to_string()) };
        let q = std::path::Path::new(p);
        Ok(match f {
            "open" => {
                let m = self.text(&self.arg(a, 0)?)?;
                if m.starts_with('r') { match std::fs::metadata(q) { Ok(m) if m.len() < 64 << 20 => {} _ => return Ok(V::B(false)) } let Ok(b) = std::fs::read(q) else { return Ok(V::B(false)) }; let s = String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string(); x.files.borrow_mut().insert(p.into(), (s.lines().map(|l| l.to_string()).collect(), 0, String::new(), false)); }
                else { may()?; let old = if m.starts_with('a') { std::fs::read_to_string(q).unwrap_or_default() } else { String::new() }; x.files.borrow_mut().insert(p.into(), (vec![], 0, old, true)); }
                V::B(true)
            }
            "read" | "readln" => { let mut w = x.files.borrow_mut(); let w = w.get_mut(p).ok_or("Berkas belum dibuka: panggil open(\"r\")")?; if f == "readln" { let s = w.0.get(w.1).cloned().unwrap_or_default(); w.1 += 1; st(s) } else { let s = w.0[w.1.min(w.0.len())..].join("\n"); w.1 = w.0.len(); st(s) } }
            "write" | "writeln" => { let mut t = String::new(); for v in a { t += &self.text(v)? } let mut w = x.files.borrow_mut(); let w = w.get_mut(p).filter(|w| w.3).ok_or("Berkas belum dibuka untuk ditulis: panggil open(\"w\")")?; w.2 += &t; if f == "writeln" { w.2.push('\n') } if w.2.len() > 256 << 20 { return Err("Berkas yang ditulis terlalu besar".into()) } V::B(true) }
            "close" => { let w = x.files.borrow_mut().remove(p); if let Some((_, _, s, true)) = w { may()?; std::fs::write(q, s).map_err(|e| format!("Gagal menulis {p}: {e}"))? } V::B(true) }
            "create" => { may()?; V::B(std::fs::create_dir_all(q).is_ok()) }
            "getFiles" => { let m = match self.arg(a, 0)? { V::S(s) => Some(s.to_lowercase()), _ => None }; let mut v: Vec<(String, bool)> = std::fs::read_dir(q).map(|d| d.flatten().take(20_000).map(|e| (e.path().to_string_lossy().to_string(), e.path().is_dir())).collect()).unwrap_or_default(); v.sort(); arr(v.into_iter().filter(|(p, _)| m.as_ref().is_none_or(|m| m == "*" || m == "*.*" || p.to_lowercase().ends_with(m.trim_start_matches('*')))).map(|(p, d)| h(if d { H::Folder(p.as_str().into()) } else { H::File(p.as_str().into()) })).collect()) }
            "toString" => st(p), "remove" | "rename" | "copy" | "execute" => return Err(format!("File.{f}() tidak didukung: skrip tidak boleh menghapus, memindah, atau menjalankan berkas")),
            _ => V::U,
        })
    }

    // ---------- ScriptUI ----------
    fn node(&self, kind: &str, up: Option<usize>) -> R<usize> {
        let mut u = self.hs().ui.borrow_mut();
        if u.len() > 5000 { return Err("Jendela skrip berisi terlalu banyak kendali".into()) }
        u.push(Node0 { kind: kind.to_lowercase(), up, kids: vec![], vals: BTreeMap::from([("enabled".to_string(), V::B(true)), ("visible".into(), V::B(true))]), done: None });
        let i = u.len() - 1;
        if let Some(p) = up { u[p].kids.push(i) }
        Ok(i)
    }
    fn window(&self, a: &[V]) -> R<usize> {
        let t = self.text(&self.arg(a, 0)?)?;
        if t.contains('{') { return self.resource(&t, None) }
        let i = self.node("window", None)?;
        self.ui_set(i, "mode", st(t))?;
        let s = self.arg(a, 1)?;
        self.ui_set(i, "text", if matches!(s, V::U) { st("Script") } else { s })?;
        self.ui_opts(i, &self.arg(a, 3)?)?;
        Ok(i)
    }
    fn ui_opts(&self, i: usize, o: &V) -> R<()> { if let V::O(o) = o { for (k, v) in o.borrow().iter() { let k = match k.as_str() { "name" => "name", k => k }; self.ui_set(i, k, v.clone())? } } Ok(()) }
    /// Uraian jendela gaya ScriptUI: `group { orientation: 'row', ok: Button { text: 'OK' } }`.
    fn resource(&self, s: &str, up: Option<usize>) -> R<usize> {
        let mut p = Parser { t: lex(s)?, i: 0, depth: 0, script: true };
        self.res(&mut p, up, 0)
    }
    fn res(&self, p: &mut Parser, up: Option<usize>, deep: usize) -> R<usize> {
        if deep > 30 { return Err("Uraian jendela terlalu dalam".into()) }
        let k = p.id()?.to_lowercase();
        let i = self.node(if matches!(k.as_str(), "dialog" | "palette") { "window" } else { &k }, up)?;
        if up.is_none() { self.ui_set(i, "mode", st(&k))? }
        p.want("{")?;
        while !p.eat("}") {
            let n = match p.next() { T::Id(s) | T::Str(s) => s, _ => return p.err("nama kendali tidak valid") };
            p.want(":")?;
            if matches!(p.peek(), T::Id(_)) && matches!(p.t.get(p.i + 1).map(|t| &t.t), Some(T::P("{"))) { let c = self.res(p, Some(i), deep + 1)?; self.hs().ui.borrow_mut()[i].vals.insert(n, h(H::Ui(c))); }
            else { let e = p.assign()?; let v = self.ev(&e, &Rc::new(Scope::default()))?; if n == "properties" { self.ui_opts(i, &v)? } else { self.ui_set(i, &n, v)? } }
            if !p.is("}") { p.want(",")? }
        }
        Ok(i)
    }
    fn items(&self, i: usize) -> Vec<usize> { let u = self.hs().ui.borrow(); u[i].kids.iter().copied().filter(|k| u[*k].kind == "item").collect() }
    fn ui_get(&self, i: usize, k: &str) -> R<V> {
        let o = H::Ui(i);
        let u = self.hs().ui.borrow();
        let n = &u[i];
        if k == "selection" && matches!(n.kind.as_str(), "dropdownlist" | "listbox") { let v = n.vals.get("selection").cloned(); drop(u); return Ok(match v { Some(V::N(s)) => self.items(i).get(s as usize).map_or(V::U, |k| h(H::Ui(*k))), _ => V::U }) }
        if let Some(v) = n.vals.get(k) { return Ok(v.clone()) }
        Ok(match k {
            "children" => arr(n.kids.iter().map(|k| h(H::Ui(*k))).collect()), "items" => { drop(u); arr(self.items(i).into_iter().map(|k| h(H::Ui(k))).collect()) }
            "parent" => n.up.map_or(V::U, |p| h(H::Ui(p))), "window" => { let mut w = i; while let Some(p) = u[w].up { w = p } h(H::Ui(w)) } "type" => st(&n.kind),
            "index" => n.up.map_or(V::N(0.), |p| V::N(u[p].kids.iter().filter(|k| u[**k].kind == "item").position(|k| *k == i).unwrap_or(0) as f64)),
            "layout" => h(H::Layout(i)), "graphics" => h(H::Layout(i)), "text" => st(""), "value" => if n.kind.contains("slider") || n.kind == "progressbar" { V::N(0.) } else { V::B(false) }, "size" | "bounds" | "preferredSize" | "minimumSize" | "maximumSize" | "location" | "margins" => { drop(u); let v = obj([]); self.hs().ui.borrow_mut()[i].vals.insert(k.into(), v.clone()); v }
            "add" | "show" | "hide" | "close" | "center" | "update" | "notify" | "remove" | "removeAll" | "find" | "findElement" | "addEventListener" | "dispatchEvent" | "toString" => nat(k, &o),
            _ => V::U,
        })
    }
    fn ui_set(&self, i: usize, k: &str, v: V) -> R<()> {
        let v = match (k, &v) { ("selection", V::H(H::Ui(c))) => V::N(self.items(i).iter().position(|x| x == c).unwrap_or(0) as f64), ("selection", V::S(s)) => { let u = self.items(i); let b = self.hs().ui.borrow(); u.iter().position(|k| matches!(b[*k].vals.get("text"), Some(V::S(t)) if t == s)).map_or(V::U, |p| V::N(p as f64)) } _ => v };
        // Hanya satu tombol radio yang menyala dalam satu grup.
        if k == "value" && self.truthy(&v)? { let mut u = self.hs().ui.borrow_mut(); if u[i].kind == "radiobutton" { if let Some(p) = u[i].up { for s in u[p].kids.clone() { if s != i && u[s].kind == "radiobutton" { u[s].vals.insert("value".into(), V::B(false)); } } } } }
        self.hs().ui.borrow_mut()[i].vals.insert(k.into(), v);
        Ok(())
    }
    fn ui_method(&self, i: usize, f: &str, a: &[V]) -> R<V> {
        Ok(match f {
            "add" => {
                let t = self.text(&self.arg(a, 0)?)?;
                if t.contains('{') { return Ok(h(H::Ui(self.resource(&t, Some(i))?))) }
                let c = self.node(&t, Some(i))?;
                if t == "item" { self.ui_set(c, "text", self.arg(a, 1)?)?; return Ok(h(H::Ui(c))) }
                let third = self.arg(a, 2)?;
                match t.to_lowercase().as_str() {
                    "dropdownlist" | "listbox" => { let list = match (&third, self.arg(a, 3)?) { (V::A(_), _) => Some(third.clone()), (_, V::O(o)) => o.borrow().get("items").cloned(), _ => None }; if let Some(l) = list { for s in self.list(l)? { let k = self.node("item", Some(c))?; self.ui_set(k, "text", st(self.text(&s)?))? } } self.ui_opts(c, &self.arg(a, 3)?)? }
                    "slider" | "scrollbar" | "progressbar" => { self.ui_set(c, "value", V::N(self.n(a, 2, 0.)?))?; self.ui_set(c, "minvalue", V::N(self.n(a, 3, 0.)?))?; self.ui_set(c, "maxvalue", V::N(self.n(a, 4, 100.)?))? }
                    "image" | "iconbutton" | "treeview" | "flashplayer" => { self.ui_set(c, "text", st(""))? }
                    _ => { if !matches!(third, V::U) { self.ui_set(c, "text", st(self.text(&third)?))? } self.ui_opts(c, &self.arg(a, 3)?)? }
                }
                h(H::Ui(c))
            }
            "removeAll" => { let mut u = self.hs().ui.borrow_mut(); let k: Vec<usize> = u[i].kids.clone(); let keep = k.into_iter().filter(|k| u[*k].kind != "item").collect(); u[i].kids = keep; u[i].vals.remove("selection"); V::U }
            "remove" => { let c = match self.arg(a, 0)? { V::H(H::Ui(c)) => c, V::N(n) => match self.items(i).get(n as usize) { Some(c) => *c, None => return Ok(V::U) }, _ => return Ok(V::U) }; self.hs().ui.borrow_mut()[i].kids.retain(|k| *k != c); V::U }
            "find" | "findElement" => { let s = self.text(&self.arg(a, 0)?)?; let u = self.hs().ui.borrow(); u[i].kids.iter().find(|k| ["text", "name"].iter().any(|n| matches!(u[**k].vals.get(*n), Some(V::S(t)) if **t == *s))).map_or(V::U, |k| h(H::Ui(*k))) }
            "close" | "hide" => { let r = self.n(a, 0, 0.)?; self.hs().ui.borrow_mut()[i].done = Some(r); V::U }
            "notify" => { let n = match a.first() { Some(v) => self.text(v)?, None => "onClick".into() }; self.fire(i, &n)?; V::U }
            "show" => return self.show(i),
            _ => V::U,
        })
    }
    fn fire(&self, i: usize, n: &str) -> R<bool> {
        let f = self.hs().ui.borrow()[i].vals.get(n).cloned();
        match f { Some(f @ V::F(..)) => { self.call_with(f, Some(h(H::Ui(i))), vec![])?; Ok(true) } _ => Ok(false) }
    }
    fn tree(&self, i: usize) -> Ui {
        let u = self.hs().ui.borrow();
        let n = &u[i];
        let s = |k: &str| match n.vals.get(k) { Some(V::S(s)) => s.to_string(), Some(V::N(x)) => fmt(*x), _ => String::new() };
        let f = |k: &str, d: f64| match n.vals.get(k) { Some(V::N(x)) if x.is_finite() => *x, Some(V::B(b)) => *b as u8 as f64, _ => d };
        let wide = match n.vals.get("preferredSize").or(n.vals.get("size")) { Some(V::A(a)) => match a.borrow().first() { Some(V::N(x)) => *x, _ => 0. }, Some(V::O(o)) => match o.borrow().get("width") { Some(V::N(x)) => *x, _ => 0. }, _ => f("characters", 0.) * 8. };
        let row = match s("orientation").as_str() { "row" => true, "column" | "stack" => false, _ => n.kind == "group" };
        let kids = n.kids.clone();
        let (drop_, items) = (matches!(n.kind.as_str(), "dropdownlist" | "listbox"), kids.iter().filter(|k| u[**k].kind == "item").map(|k| match u[*k].vals.get("text") { Some(V::S(s)) => s.to_string(), Some(V::N(x)) => fmt(*x), _ => String::new() }).collect());
        let mut o = Ui { id: i, kind: n.kind.clone(), text: s("text"), help: s("helpTip"), value: f("value", 0.), min: f("minvalue", 0.), max: f("maxvalue", 100.), pick: match n.vals.get("selection") { Some(V::N(x)) => Some(*x as usize), _ => None }, items, enabled: f("enabled", 1.) > 0.5, visible: f("visible", 1.) > 0.5, row, modal: false, multiline: f("multiline", 0.) > 0.5, width: wide, kids: vec![] };
        drop(u);
        if !drop_ { o.kids = kids.into_iter().map(|k| self.tree(k)).collect() }
        o
    }
    /// `dialog` menahan skrip sampai ditutup; `palette` dan `window` tetap terbuka sesudah skripnya selesai.
    fn show(&self, i: usize) -> R<V> {
        let x = self.hs();
        x.ui.borrow_mut()[i].done = None;
        self.fire(i, "onShow")?;
        if matches!(x.ui.borrow()[i].vals.get("mode"), Some(V::S(m)) if &**m == "dialog") { return self.serve(i, true) }
        let mut o = x.open.borrow_mut();
        o.retain(|w| *w != i);
        o.push(i);
        Ok(V::U)
    }
    /// Layani panel yang masih terbuka, yang terakhir dibuka lebih dulu.
    fn panels(&self) -> R<()> {
        loop { let Some(i) = self.hs().open.borrow().last().copied() else { return Ok(()) }; self.serve(i, false)?; self.hs().open.borrow_mut().retain(|w| *w != i) }
    }
    fn serve(&self, i: usize, modal: bool) -> R<V> {
        let x = self.hs();
        loop {
            if let Some(r) = x.ui.borrow()[i].done { return Ok(V::N(r)) }
            if x.stop.load(Ordering::Relaxed) { return Err(STOP.into()) }
            let mut w = self.tree(i);
            w.modal = modal;
            let Some(e) = ({ let s = x.s.borrow(); x.io.show(&w, &s) }) else { return Ok(V::N(2.)) };
            // Selama panelnya terbuka, pengguna bisa mengubah proyek dan pilihannya.
            if let Some(s) = e.state { *x.s.borrow_mut() = s }
            x.s.borrow_mut().label.clear();
            { let mut u = x.ui.borrow_mut(); for (k, text, v, pick) in e.vals { if let Some(n) = u.get_mut(k) { match n.kind.as_str() { "edittext" => { n.vals.insert("text".into(), st(text)); } "checkbox" | "radiobutton" => { n.vals.insert("value".into(), V::B(v > 0.5)); } "slider" | "scrollbar" => { n.vals.insert("value".into(), V::N(v)); } "dropdownlist" | "listbox" => { n.vals.insert("selection".into(), pick.map_or(V::U, |p| V::N(p as f64))); } _ => {} } } } }
            match self.act(i, e.id, e.act) {
                Ok(Some(r)) => return Ok(V::N(r)),
                Ok(None) => {}
                // Panel tetap terbuka walau satu tombolnya galat.
                Err(e) if !modal && e != STOP => x.io.alert(&format!("Baris {}: {e}", self.line.get())),
                Err(e) => return Err(e),
            }
        }
    }
    fn act(&self, w: usize, id: usize, act: Act) -> R<Option<f64>> {
        match act {
            Act::Close => { self.fire(w, "onClose")?; return Ok(Some(2.)) }
            Act::Change => { self.fire(id, "onChanging")?; self.fire(id, "onChange")?; self.fire(id, "onClick")?; }
            Act::Click => {
                let n = { let u = self.hs().ui.borrow(); let g = |k: &str| match u[id].vals.get(k) { Some(V::S(s)) => s.to_lowercase(), _ => String::new() }; if g("name").is_empty() { g("text") } else { g("name") } };
                // Tombol OK dan Cancel tanpa onClick menutup jendelanya sendiri.
                if !self.fire(id, "onClick")? { if n == "ok" { return Ok(Some(1.)) } if n == "cancel" { return Ok(Some(2.)) } }
            }
        }
        Ok(None)
    }
}
fn matte(s: &str) -> MatteMode { match s { "ALPHA_INVERTED" => MatteMode::AlphaInv, "LUMA" => MatteMode::Luma, "LUMA_INVERTED" => MatteMode::LumaInv, _ => MatteMode::Alpha } }

#[cfg(test)]
mod tests {
    use super::*;
    struct Quiet(RefCell<Vec<String>>, RefCell<Vec<(&'static str, Act)>>);
    impl Io for Quiet {
        fn alert(&self, t: &str) { self.0.borrow_mut().push(t.into()) }
        fn log(&self, t: &str) { self.0.borrow_mut().push(t.into()) }
        fn show(&self, w: &Ui, _: &Out) -> Option<Event> {
            fn find(w: &Ui, t: &str) -> Option<usize> { if w.text == t { Some(w.id) } else { w.kids.iter().find_map(|k| find(k, t)) } }
            let mut q = self.1.borrow_mut();
            if q.is_empty() { return None }
            let (t, act) = q.remove(0);
            Some(Event { id: find(w, t).unwrap(), act, vals: vec![], state: None })
        }
    }
    fn go(src: &str) -> (Out, Result<String, String>, Vec<String>) { with(src, vec![]) }
    /// Skrip memakai thread bertumpukan besar, sama seperti di aplikasi.
    fn with(src: &str, ev: Vec<(&'static str, Act)>) -> (Out, Result<String, String>, Vec<String>) {
        std::thread::scope(|s| std::thread::Builder::new().stack_size(256 << 20).spawn_scoped(s, || with_in(src, ev)).unwrap().join().unwrap())
    }
    fn with_in(src: &str, ev: Vec<(&'static str, Act)>) -> (Out, Result<String, String>, Vec<String>) {
        let mut p = Project::default();
        let c = p.add("Utama", ItemKind::Comp(Comp::new(1920, 1080, 25., 10.)), None);
        let io = Quiet(Default::default(), RefCell::new(ev));
        let names = vec![("ADBE Gaussian Blur 2".to_string(), "fx.gaussian", vec![("1".to_string(), "radius")])];
        let (o, r) = run(src, "uji.jsx", Out { proj: p, comp: Some(c), layers: vec![], prop: None, keys: vec![], items: vec![], time: 0., queue: vec![], label: String::new() }, &names, &io, &AtomicBool::new(false));
        (o, r, io.0.into_inner())
    }
    fn ok(src: &str) -> (Out, String) { let (o, r, _) = go(src); (o, r.unwrap_or_else(|e| panic!("{e}"))) }
    fn comp(o: &Out) -> &Comp { o.proj.comp(o.comp.unwrap()).unwrap() }

    #[test]
    fn layers_properties_and_keys() {
        let (o, _) = ok(r#"#target aftereffects
            (function (thisObj) {
                app.beginUndoGroup("Buat judul");
                var comp = app.project.activeItem;
                if (!(comp && comp instanceof CompItem)) { alert("Pilih komposisi"); return; }
                var s = comp.layers.addSolid([0.1, 0.2, 0.3], "Latar", comp.width, comp.height, 1);
                var t = comp.layers.addText("Halo");
                t.name = "Judul"; t.inPoint = 1; t.label = 3;
                var d = t.property("Source Text").value;
                d.text = "Baris\rDua"; d.fontSize = 80; d.fillColor = [1, 0, 0]; d.justification = ParagraphJustification.CENTER_JUSTIFY;
                t.property("ADBE Text Properties").property("ADBE Text Document").setValue(d);
                var pos = t.transform.position;
                pos.setValueAtTime(0, [100, 200]); pos.setValueAtTime(2, [500, 200]);
                var e = new KeyframeEase(0, 80);
                pos.setTemporalEaseAtKey(1, [e], [e]); pos.setTemporalEaseAtKey(2, [e], [e]);
                t.opacity.setValuesAtTimes([0, 1, 2], [0, 50, 100]);
                t.property("Opacity").setInterpolationTypeAtKey(2, KeyframeInterpolationType.HOLD);
                t.property("ADBE Transform Group").property("ADBE Scale").expression = "[50, 50]";
                s.moveToEnd(); t.parent = s; t.blendingMode = BlendingMode.SCREEN;
                app.endUndoGroup();
            })(this);"#);
        assert_eq!(o.label, "Buat judul");
        let c = comp(&o);
        assert_eq!(c.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Judul", "Latar"]);
        let t = &c.layers[0];
        let g = t.root.child("text").unwrap();
        assert_eq!((g.prop("text").unwrap().value.text(), g.prop("size").unwrap().value.num(), g.prop("align").unwrap().value.num()), ("Baris\nDua", 80., 1.));
        assert_eq!((t.tin, t.color, t.blend, t.parent), (1., 3, Blend::Screen, Some(c.layers[1].id)));
        let p = t.tr("position");
        assert!(p.keys.len() == 2 && p.keys[0].interp == Interp::Bezier && (p.keys[0].hout.x - 0.8).abs() < 1e-9);
        let o = t.tr("opacity");
        assert_eq!((o.keys.len(), o.keys[1].interp, t.tr("scale").expr.as_deref()), (3, Interp::Hold, Some("[50, 50]")));
    }
    #[test]
    fn effects_masks_shapes_and_markers() {
        let (o, v) = ok(r#"
            var comp = app.project.activeItem, l = comp.layers.addShape();
            var grp = l.property("Contents").addProperty("ADBE Vector Group"); grp.name = "Kotak";
            var r = grp.property("Contents").addProperty("ADBE Vector Shape - Group");
            var sh = new Shape(); sh.vertices = [[0,0],[100,0],[100,100]]; sh.closed = true;
            r.property("Path").setValue(sh);
            grp.property("Contents").addProperty("Fill").property("Color").setValue([1, 0.5, 0]);
            grp.property("Transform").property("Position").setValue([10, 20]);
            var s = comp.layers.addSolid([1,1,1], "S", 400, 300, 1);
            var fx = s.property("Effects").addProperty("ADBE Gaussian Blur 2");
            fx.property("ADBE Gaussian Blur 2-0001").setValue(25);
            s.effect("Gaussian Blur")("Blurriness").setValueAtTime(1, 30);
            s.Effects.addProperty("Slider Control").name = "Kendali";
            var m = s.mask.addProperty("Mask"); m.maskMode = MaskMode.SUBTRACT;
            m.property("maskShape") ; m.property("Mask Path").setValue(sh); m.property("maskFeather").setValue(12);
            var mk = new MarkerValue("Mulai"); mk.duration = 0.5; s.marker.setValueAtTime(2, mk); comp.markerProperty.setValueAtTime(1, new MarkerValue("Ketuk"));
            var n = []; for (var i = 1; i <= comp.numLayers; i++) n.push(comp.layer(i).index + ":" + comp.layers[i].name);
            n.join("|") + "|" + fx.matchName + "|" + s.effect.numProperties + "|" + m.property("Mask Path").value.vertices[1][0];
        "#);
        assert_eq!(v, "1:S|2:Shape Layer|ADBE Gaussian Blur 2|2|100");
        let c = comp(&o);
        let s = &c.layers[0];
        assert_eq!(s.effects().map(|e| e.name.as_str()).collect::<Vec<_>>()[1], "Kendali");
        assert_eq!(s.effects().next().unwrap().prop("radius").unwrap().keys[0].v.num(), 30.);
        let m = s.masks().next().unwrap();
        assert_eq!((m.prop("mode").unwrap().value.num(), m.prop("path").unwrap().value.path().unwrap().pts.len(), m.prop("feather").unwrap().value.num()), (1., 3, 12.));
        assert_eq!((s.markers[0].text.as_str(), s.markers[0].dur, c.markers[0].text.as_str()), ("Mulai", 0.5, "Ketuk"));
        let g = c.layers[1].root.child("contents").unwrap().groups().next().unwrap();
        assert_eq!(g.groups().map(|g| g.kind.as_str()).collect::<Vec<_>>(), ["shape.path", "shape.fill", "shape.transform"]);
        assert_eq!(g.groups().last().unwrap().prop("position").unwrap().value.v2(), [10., 20.]);
    }
    #[test]
    fn project_items_and_language() {
        let (o, v) = ok(r#"
            function Kotak(w, h) { this.w = w; this.h = h; }
            Kotak.prototype.luas = function () { return this.w * this.h; };
            var k = new Kotak(3, 4), hasil = [k.luas(), k instanceof Kotak];
            global_x = 5; (function () { lokal = global_x + 1; })(); hasil.push(lokal);
            try { null.x; } catch (e) { hasil.push(typeof e.message); }
            var f = app.project.items.addFolder("Isi"), c = app.project.items.addComp("Anak", 100, 50, 1, 2, 30);
            c.parentFolder = f; c.bgColor = [1, 1, 1];
            var induk = app.project.activeItem, l = induk.layers.add(c);
            hasil.push(f.numItems, c.usedIn.length, l.source.name, typeof tidakAda, String(app.project.item(1).name), isNaN(undefined));
            for (var i in { a: 1, b: 2 }) hasil.push(i);
            hasil.push((function () { return arguments.length; })(1, 2, 3), [3, 1, 2].sort().join(""));
            app.project.renderQueue.items.add(c).outputModule(1).file = new File("/tmp/a.mov");
            c.openInViewer(); hasil.join(",");
        "#);
        assert_eq!(v, "12,true,6,string,1,1,Anak,undefined,Utama,true,a,b,3,123");
        assert_eq!(o.proj.item(o.comp.unwrap()).unwrap().name, "Anak");
        assert_eq!(o.queue[0].1.as_deref(), Some("/tmp/a.mov"));
    }
    #[test]
    fn windows_run_their_handlers() {
        let src = r#"
            var w = new Window("dialog", "Uji"); var g = w.add("group"); var e = g.add("edittext", undefined, "awal");
            var d = w.add("dropdownlist", undefined, ["Satu", "Dua"]); d.selection = 1;
            var b = w.add("button", undefined, "Jalan"); b.onClick = function () { app.project.activeItem.layers.addNull(); alert(e.text + d.selection.text + d.selection.index); };
            w.add("button", undefined, "OK"); var r = w.show();
            var p = new Window("palette { text: 'Panel', isi: Group { orientation: 'row', ok: Button { text: 'Tutup' } } }"); p.isi.ok.onClick = function () { p.close(7); };
            p.show(); r + "";
        "#;
        let (o, r, log) = with(src, vec![("Jalan", Act::Click), ("Jalan", Act::Click), ("OK", Act::Click), ("Tutup", Act::Click)]);
        assert_eq!(r.unwrap(), "1");
        assert_eq!((log, comp(&o).layers.len()), (vec!["awalDua1".to_string(); 2], 2));
    }
    #[test]
    fn errors_name_the_line_and_keep_the_project_safe() {
        let e = |s: &str| go(s).1.unwrap_err();
        assert!(e("var a = 1;\nvar b = a.b.c;").starts_with("Baris 2"), "{}", e("var a = 1;\nvar b = a.b.c;"));
        assert!(e("app.project.activeItem.layer(3)").contains("Nomor 3"));
        assert!(e("app.project.activeItem.layers.addNull().property('Effects').addProperty('Tidak Ada')").contains("Tidak Ada"));
        assert!(e("var f = new File('/tmp/x'); f.open('w')").contains("Allow Scripts"));
        assert!(e("new File('/etc/hosts').remove()").contains("tidak didukung"));
        assert!(e("system.callSystem('ls')").contains("tidak boleh"));
        assert!(e("var i = 1; function f() { return f(); } f();").contains("Rekursi"));
        assert!(e("app.project.activeItem.layers.addNull().opacity.setValue('abc')").contains("angka"));
        // Perubahan sebelum galat tetap tercatat.
        assert_eq!(comp(&go("app.project.activeItem.layers.addNull(); salah();").0).layers.len(), 1);
        let s = AtomicBool::new(true);
        let p = Project::default();
        let io = Quiet(Default::default(), Default::default());
        assert_eq!(run("while (true) {}", "", Out { proj: p, comp: None, layers: vec![], prop: None, keys: vec![], items: vec![], time: 0., queue: vec![], label: String::new() }, &[], &io, &s).1.unwrap_err(), STOP);
    }
}
