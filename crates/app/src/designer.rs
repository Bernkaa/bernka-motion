//! Perancang: satu jendela untuk look, flare, partikel, adegan 3D, dan preset semua efek.
//! Kiri = laci (preset, alat, scope), tengah = pratinjau besar, kanan = susunan dan pengaturan, bawah = rantai.
use crate::state::*;
use crate::theme::*;
use crate::widgets::icon_button;
use bm_core::preset::Parts;
use bm_core::registry::{categories, effects, AUD, D3};
use bm_core::*;
use bm_render::Renderer;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{mpsc, Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
enum Drawer {
    Presets,
    Tools,
    Scopes,
}
/// Kamera pratinjau adegan 3D.
#[derive(Clone, Copy, PartialEq)]
struct Orbit {
    yaw: f64,
    pitch: f64,
    dist: f64,
    pan: [f64; 2],
}
type Img = egui::ColorImage;
type Shot = (Img, Option<Img>, f64);
/// Yang menentukan isi pratinjau; berubah berarti gambar baru.
type Want = (u64, i64, bool, bool, [i64; 5], bool);
pub struct Designer {
    layer: u64,
    group: u64,
    kind: String,
    sel: Option<u64>,
    drawer: Drawer,
    /// Pratinjau di atas komposisi, atau efeknya saja di layar gelap.
    bg: bool,
    compare: bool,
    split: f32,
    orbit: Orbit,
    /// Adegan 3D dilihat lewat kamera komposisi.
    comp_view: bool,
    name: String,
    search: String,
    folder: String,
    part: Option<&'static str>,
    tex: [Option<egui::TextureHandle>; 2],
    shot: Option<Img>,
    ms: f64,
    asked: Option<Want>,
    rx: Option<mpsc::Receiver<Option<Shot>>>,
    drag: Option<u64>,
    /// Titik yang sedang diseret di pratinjau.
    grip: Option<u64>,
    play: Option<(std::time::Instant, f64)>,
    /// Letak playhead sebelum jendela dibuka, dikembalikan saat ditutup.
    head: f64,
    shelf: Option<Shelf>,
    mine: Vec<(PathBuf, String, Group)>,
    before: Option<Group>,
    scopes: Option<Vec<egui::TextureHandle>>,
}
type Job = (String, Box<dyn FnOnce() -> Option<(Project, u64, Vec<f64>)> + Send>);
/// Gambar kecil preset, dibuat satu per satu di latar.
struct Shelf {
    tx: mpsc::Sender<Job>,
    done: Arc<Mutex<Vec<(String, Img)>>>,
    tex: HashMap<String, egui::TextureHandle>,
    asked: HashSet<String>,
}
impl Shelf {
    fn new(ctx: egui::Context, e: Arc<crate::engine::Engine>) -> Shelf {
        let (tx, rx) = mpsc::channel::<Job>();
        let done: Arc<Mutex<Vec<_>>> = Arc::default();
        let out = done.clone();
        let _ = std::thread::Builder::new().name("rak preset".into()).stack_size(32 << 20).spawn(move || {
            for (k, f) in rx {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let (p, id, v) = f()?;
                    let w = p.comp(id)?.w.max(1);
                    // Efek yang datang dan pergi: ambil saat gambarnya paling berbeda dari yang lain.
                    let t = if v.len() < 2 { v[0] } else {
                        let s: Vec<Img> = v.iter().map(|t| shoot(&p, &e, id, *t, 48. / w as f32)).collect();
                        let d = |a: &Img, b: &Img| a.pixels.iter().zip(&b.pixels).map(|(a, b)| a.r().abs_diff(b.r()) as u64 + a.g().abs_diff(b.g()) as u64 + a.b().abs_diff(b.b()) as u64).sum::<u64>();
                        v[(0..v.len()).max_by_key(|i| s.iter().map(|x| d(&s[*i], x)).sum::<u64>()).unwrap_or(0)]
                    };
                    Some(shoot(&p, &e, id, t, 224. / w as f32))
                }));
                if let Ok(Some(i)) = r { out.lock().unwrap().push((k, i)); ctx.request_repaint() }
            }
        });
        Shelf { tx, done, tex: HashMap::new(), asked: HashSet::new() }
    }
}
fn shoot(p: &Project, e: &crate::engine::Engine, id: u64, t: f64, s: f32) -> Img {
    let (w, h, px) = Renderer::new(p, &e.media, &e.content).frame_rgba8(id, t, s.min(1.), true, false);
    Img::from_rgba_unmultiplied([w, h], &px)
}
pub fn designable(kind: &str) -> bool {
    matches!(kind, "fx.flares" | "fx.stack" | "fx.emitter" | "mesh") || gallery::has(kind)
}
/// Tulisan tombol pembuka di Effect Controls.
pub fn label(kind: &str) -> &'static str {
    match kind { "fx.stack" => "Edit Look", "fx.flares" => "Flare Options", "fx.emitter" => "Designer", "mesh" => "Scene Setup", _ => "Browse Presets" }
}
fn title(kind: &str) -> String {
    match kind { "fx.stack" => "Look Designer".into(), "fx.flares" => "Flare Designer".into(), "fx.emitter" => "Particle Designer".into(), "mesh" => "Scene Setup".into(), k => format!("{} Presets", group_spec(k).map_or("", |s| s.label)) }
}
fn element(k: &str) -> bool {
    gallery::child(k)
}
/// Efek yang boleh masuk rantai look.
fn stackable(k: &str, cat: &str) -> bool {
    cat != D3 && cat != AUD && !k.starts_with("fx.ctl") && !bm_render::fx::inert(k) && !matches!(k, "fx.stack" | "fx.roto" | "fx.planar" | "fx.puppet")
}
fn small(ui: &mut Ui, on: bool, icon: &str, tip: &str) -> bool {
    ui.add_enabled(on, egui::Button::new(RichText::new(icon).size(15.)).min_size(vec2(26., 24.))).on_hover_text(tip).clicked()
}
fn num(g: &Group, k: &str) -> f64 {
    g.prop(k).map_or(0., |p| p.value.num())
}

// ---------- Panggung contoh ----------
fn lamp(ty: f64, pos: [f64; 3], k: f64, c: [f64; 3], dur: f64) -> Layer {
    let mut l = Layer::new("Lampu", LayerKind::Light, dur, [1.; 2]);
    l.tr_mut("position").value = Value::V3(pos);
    if let Some(g) = l.root.child_mut("light") { for (n, v) in [("type", Value::Num(ty)), ("intensity", Value::Num(k)), ("color", Value::Color([c[0], c[1], c[2], 1.]))] { if let Some(p) = g.prop_mut(n) { p.value = v } } }
    l
}
/// Adegan 3D sendirian di depan kamera putar, dengan tiga lampu studio.
fn stage3d(base: &Project, comp: u64, layer: u64, mesh: Group, o: Orbit) -> Option<(Project, u64, f64)> {
    let mut p = base.clone();
    let c0 = base.comp(comp)?;
    let mut c = Comp::new(960, 600, c0.fps, c0.dur);
    c.bg = [0.17, 0.19, 0.23];
    let mut l = c0.layer(layer)?.clone();
    let z = mesh.prop("size").map_or([400.; 3], |p| p.value.v3());
    if let Some(m) = l.root.child_mut("mesh") { *m = mesh }
    (l.parent, l.matte, l.visible, l.solo, l.three_d) = (None, None, true, false, true);
    let f = c.w as f64 * 50. / 36.;
    let set = |l: &mut Layer, k: &str, v: Value| { let p = l.tr_mut(k); p.join(); p.keys.clear(); p.expr = None; p.value = v };
    set(&mut l, "anchor", Value::V3([z[0] / 2., z[1] / 2., 0.]));
    set(&mut l, "position", Value::V3([480. + o.pan[0], 300. + o.pan[1], o.dist - f]));
    set(&mut l, "orientation", Value::V3([o.pitch, o.yaw, 0.]));
    set(&mut l, "scale", Value::V3([100.; 3]));
    for k in ["rotation", "rotation_x", "rotation_y"] { set(&mut l, k, Value::Num(0.)) }
    set(&mut l, "opacity", Value::Num(100.));
    let d = c.dur;
    // Layer yang dirujuk (teks, tekstur) ikut dibawa tanpa ditampilkan.
    c.layers = c0.layers.iter().filter(|x| x.id != layer && !matches!(x.kind, LayerKind::Light | LayerKind::Camera)).cloned().map(|mut x| { x.visible = false; x.solo = false; x }).collect();
    // Lingkungan pantulan sudah memberi cahaya sendiri.
    let k = if l.effects().any(|e| e.enabled && e.kind == "fx.environ") { 0.45 } else { 1. };
    c.layers.push(l);
    c.layers.extend([lamp(1., [-700., -900., -1300.], 95. * k, [1., 0.97, 0.92], d), lamp(1., [1900., 200., -700.], 45. * k, [0.75, 0.85, 1.], d), lamp(0., [0.; 3], 42. * k, [0.9, 0.95, 1.], d)]);
    let id = p.add("Adegan", ItemKind::Comp(c), None);
    Some((p, id, 0.))
}
/// Pantulan studio bawaan supaya logam dan kaca langsung terlihat hidup.
pub fn studio_env() -> Group {
    let mut e = new_group("fx.environ", [1.; 2]);
    if let Some(p) = e.prop_mut("map") { p.value = Value::Num(1.) }
    e
}
/// Bola contoh untuk melihat bahan.
fn ball(e: usize) -> Option<(Project, u64, f64)> {
    let mut p = Project::default();
    let mut c = Comp::new(320, 200, 30., 1.);
    c.bg = [0.2, 0.22, 0.26];
    let mut l = Layer::new("Bola", LayerKind::Mesh, 1., [320., 200.]);
    l.three_d = true;
    let mut o = new_group("obj.model", [320., 200.]);
    gallery::load(&mut o, e, [320., 200.]).ok()?;
    for (k, v) in [("shape", Value::Num(0.)), ("source", Value::Num(0.)), ("size", Value::V3([150.; 3]))] { if let Some(p) = o.prop_mut(k) { p.value = v } }
    let m = l.root.child_mut("mesh")?;
    let z = m.prop("size")?.value.v3();
    m.items.push(Node::Group(o));
    l.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
    l.tr_mut("position").value = Value::V3([160., 100., 0.]);
    if let Some(g) = l.root.child_mut("effects") { g.items.push(Node::Group(studio_env())) }
    c.layers = vec![l, lamp(1., [40., -120., -420.], 45., [1.; 3], 1.), lamp(0., [0.; 3], 8., [1.; 3], 1.)];
    let id = p.add("b", ItemKind::Comp(c), None);
    Some((p, id, 0.))
}
/// Ganti isi grup `u` di layer, untuk pratinjau.
fn swap(p: &mut Project, comp: u64, layer: u64, u: u64, g: Option<Group>) {
    if let Some(l) = p.comp_mut(comp).and_then(|c| c.layer_mut(layer)) {
        match g { Some(n) => if let Some(x) = l.root.find_group_mut(u) { *x = n }, None => if let Some(x) = l.root.find_group_mut(u) { x.enabled = false } }
    }
}
/// Efeknya saja di bidang hitam; layer cahaya tetap ada karena flare dan partikel bisa menempel padanya.
fn alone(p: &mut Project, comp: u64, layer: u64, g: &Group) {
    let Some(c) = p.comp_mut(comp) else { return };
    let z = [c.w as f64, c.h as f64];
    let mut s = Layer::new("Efek", LayerKind::Solid, c.dur, z);
    if let Some(l) = c.layer(layer) { s.start = l.start; if let (Some(a), Some(b)) = (s.root.child_mut("masks"), l.root.child("masks")) { *a = b.clone() } }
    (s.tin, s.tout) = (0., c.dur);
    if let Some(x) = s.root.child_mut("source") { if let Some(q) = x.prop_mut("size") { q.value = Value::V2(z) } if let Some(q) = x.prop_mut("color") { q.value = Value::Color([0., 0., 0., 1.]) } }
    s.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
    if let Some(e) = s.root.child_mut("effects") { e.items.push(Node::Group(g.clone())) }
    c.layers.iter_mut().filter(|l| l.kind != LayerKind::Light).for_each(|l| l.visible = false);
    c.layers.iter_mut().for_each(|l| l.solo = false);
    c.layers.push(s);
}

impl App {
    pub fn open_designer(&mut self, layer: u64, group: u64) {
        self.playing = false;
        let p = self.proj.clone();
        let Some(g) = self.comp.and_then(|i| p.comp(i)).and_then(|c| c.layer(layer)).and_then(|l| l.root.find_group(group)) else { return };
        let kind = g.kind.clone();
        // Preset milik sendiri yang isinya satu efek sejenis.
        let mine = self.lib.presets.iter().take(300).filter_map(|(f, n)| { let q = crate::library::load_preset(f).ok()?; let e = q.effects.iter().find(|e| e.kind == kind).filter(|_| q.effects.len() == 1)?; Some((f.clone(), n.clone(), e.clone())) }).collect();
        self.designer = Some(Designer {
            layer, group, sel: None, drawer: Drawer::Presets, bg: !matches!(kind.as_str(), "fx.emitter" | "fx.flares"), compare: false, split: 0.5, orbit: Orbit { yaw: 28., pitch: 20., dist: 1900., pan: [0.; 2] }, comp_view: false,
            name: String::new(), search: String::new(), folder: String::new(), part: None, tex: [None, None], shot: None, ms: 0., asked: None, rx: None, drag: None, grip: None, head: self.time, play: matches!(kind.as_str(), "fx.emitter" | "fx.twitch").then(|| (std::time::Instant::now(), self.time)), shelf: None, mine, before: Some(g.clone()), scopes: None, kind: kind.clone(),
        });
        // Gaya bawaan dan bentuk tunggal diuraikan dulu supaya langsung bisa disunting.
        if kind == "fx.flares" && !g.groups().any(|g| element(&g.kind)) {
            let style = num(g, "style").max(0.) as usize;
            self.group_edit(layer, group, "Customize Flare", |g| g.items.extend(studio::flare(style)));
        }
        if kind == "mesh" && !g.groups().any(|g| g.kind == "obj.model") {
            let mut o = new_group("obj.model", [1.; 2]);
            for n in &g.items { if let Node::Prop(q) = n { if let Some(x) = o.prop_mut(&q.key) { let id = x.uid; *x = q.clone(); x.uid = id } } }
            o.name = ["Sphere", "Cube", "Cylinder", "Cone", "Torus", "Capsule", "Plane"].get(num(g, "shape") as usize).unwrap_or(&"Object").to_string();
            self.group_edit(layer, group, "Scene Setup", |g| g.items.push(Node::Group(o.clone())));
        }
        if let Some(d) = &mut self.designer { d.sel = None }
    }
    pub fn designer(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.designer.take() else { return };
        let p = self.proj.clone();
        let Some((c, l, g)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| { let l = c.layer(d.layer)?; Some((c, l, l.root.find_group(d.group)?)) }) else { return };
        if let Some((s, t0)) = d.play { let len = (l.tout - l.tin).max(0.1); let t = l.tin + (t0 - l.tin + s.elapsed().as_secs_f64()).rem_euclid(len); self.seek(c.time_of(c.frame_of(t))); ctx.request_repaint() }
        if d.shelf.is_none() { d.shelf = Some(Shelf::new(ctx.clone(), self.engine.clone())) }
        self.preview(ctx, &mut d, c, l, g);
        let mut keep = true;
        let sc = ctx.screen_rect().size();
        let size = vec2((sc.x - 40.).min(1560.), (sc.y - 70.).min(980.));
        egui::Window::new(title(&d.kind)).collapsible(false).resizable(false).title_bar(false).anchor(Align2::CENTER_CENTER, vec2(0., 0.)).fixed_size(size).show(ctx, |ui| {
            ui.set_min_size(size);
            keep = self.head(ui, &mut d);
            if matches!(d.kind.as_str(), "fx.stack" | "fx.emitter") || d.kind != "fx.flares" && parts(&d.kind).len() > 2 { egui::TopBottomPanel::bottom("ds_b").resizable(false).exact_height(if d.kind == "fx.stack" { 96. } else { 62. }).show_inside(ui, |ui| self.chain(ui, &mut d, c, l, g)); }
            egui::SidePanel::left("ds_l").resizable(false).exact_width(262.).show_inside(ui, |ui| self.drawer(ui, &mut d, &p, c, l, g));
            egui::SidePanel::right("ds_r").resizable(false).exact_width(310.).show_inside(ui, |ui| self.controls(ui, &mut d, &p, c, l, g));
            egui::CentralPanel::default().show_inside(ui, |ui| self.stage(ui, &mut d, c, l, g));
        });
        // Escape menutup hanya bila tidak sedang mengetik.
        if keep && !(ctx.input(|i| i.key_pressed(egui::Key::Escape)) && ctx.memory(|m| m.focused().is_none())) { self.designer = Some(d) } else { self.seek(d.head) }
    }
    fn head(&mut self, ui: &mut Ui, d: &mut Designer) -> bool {
        let mut keep = true;
        ui.horizontal(|ui| {
            ui.set_min_height(30.);
            ui.label(RichText::new(title(&d.kind)).size(16.).strong());
            ui.add_space(12.);
            let tools: &[(Drawer, &str)] = match d.kind.as_str() { "fx.stack" => &[(Drawer::Presets, "Looks"), (Drawer::Tools, "Tools"), (Drawer::Scopes, "Scopes")], "fx.flares" => &[(Drawer::Presets, "Presets"), (Drawer::Tools, "Lens Objects")], "mesh" => &[(Drawer::Presets, "Scenes"), (Drawer::Tools, "Models"), (Drawer::Scopes, "Materials")], _ => &[(Drawer::Presets, "Presets")] };
            for (k, n) in tools { if ui.selectable_label(d.drawer == *k, *n).clicked() { d.drawer = *k; d.folder.clear() } }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(egui::Button::new(RichText::new("OK").color(Color32::BLACK)).fill(EMBER).min_size(vec2(64., 26.))).clicked() { keep = false }
                if ui.add(egui::Button::new("Cancel").min_size(vec2(64., 26.))).on_hover_text("Kembalikan seperti sebelum jendela ini dibuka").clicked() {
                    if let Some(b) = d.before.take() { self.group_edit(d.layer, d.group, "Cancel Design", |g| *g = b.clone()) }
                    keep = false;
                }
                if d.kind != "mesh" {
                    if ui.add_enabled(!d.name.trim().is_empty(), egui::Button::new("Save Preset")).clicked() { self.keep_preset(d) }
                    ui.add(egui::TextEdit::singleline(&mut d.name).hint_text("Nama preset").desired_width(150.));
                }
                if icon_button(ui, ic::ARROW_CLOCKWISE, false, "Redo").clicked() { self.run(crate::cmds::Cmd::Redo, ui.ctx()) }
                if icon_button(ui, ic::ARROW_COUNTER_CLOCKWISE, false, "Undo").clicked() { self.run(crate::cmds::Cmd::Undo, ui.ctx()) }
            });
        });
        ui.separator();
        keep
    }
    fn keep_preset(&mut self, d: &mut Designer) {
        let p = self.proj.clone();
        let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(d.layer)?))) else { return };
        let Some(g) = l.root.find_group(d.group) else { return };
        let mut x = l.clone();
        if let Some(e) = x.root.child_mut("effects") { e.items = vec![Node::Group(g.clone())] }
        self.store_preset(&x, d.name.trim(), p.layer_size(c, l), Parts { effects: true, animators: false, transform: false });
        d.mine.push((PathBuf::new(), d.name.trim().into(), g.clone()));
        d.name.clear();
    }

    // ---------- Laci kiri ----------
    fn drawer(&mut self, ui: &mut Ui, d: &mut Designer, p: &Arc<Project>, c: &Comp, l: &Layer, g: &Group) {
        match (d.kind.as_str(), d.drawer) {
            ("fx.stack", Drawer::Tools) => self.ds_tools(ui, d, c, l),
            ("fx.stack", Drawer::Scopes) => scopes(ui, d),
            ("fx.flares", Drawer::Tools) => self.lens_objects(ui, d, c, l),
            ("mesh", Drawer::Tools) => self.models(ui, d, c, l),
            ("mesh", Drawer::Scopes) => self.shelf(ui, d, p, c, l, g, "obj.model"),
            _ => { let k = d.kind.clone(); self.shelf(ui, d, p, c, l, g, &k) }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn shelf(&mut self, ui: &mut Ui, d: &mut Designer, p: &Arc<Project>, c: &Comp, l: &Layer, g: &Group, kind: &str) {
        let Some(sf) = &mut d.shelf else { return };
        for (k, i) in std::mem::take(&mut *sf.done.lock().unwrap()) { let t = ui.ctx().load_texture(&k, i, egui::TextureOptions::LINEAR); sf.tex.insert(k, t); }
        ui.add(egui::TextEdit::singleline(&mut d.search).hint_text(format!("{} Cari preset", ic::MAGNIFYING_GLASS)).desired_width(f32::INFINITY));
        let mut folders: Vec<&str> = vec![];
        for (_, e) in gallery::of(kind) { if !folders.contains(&e.1) { folders.push(e.1) } }
        egui::ComboBox::from_id_salt("ds_folder").selected_text(if d.folder.is_empty() { "Semua kelompok" } else { &d.folder }).width(ui.available_width() - 8.).show_ui(ui, |ui| {
            ui.selectable_value(&mut d.folder, String::new(), "Semua kelompok");
            ui.selectable_value(&mut d.folder, "Favorites".into(), "Favorites");
            if !d.mine.is_empty() && kind == d.kind { ui.selectable_value(&mut d.folder, "My Presets".into(), "My Presets"); }
            for f in &folders { ui.selectable_value(&mut d.folder, f.to_string(), *f); }
        });
        ui.add_space(2.);
        let q = d.search.to_lowercase();
        // Daftar: kelompok, nama, asal (nomor pustaka atau preset sendiri).
        let mut list: Vec<(String, String, Result<usize, usize>)> = vec![];
        if kind == d.kind { list.extend(d.mine.iter().enumerate().map(|(i, m)| ("My Presets".to_string(), m.1.clone(), Err(i)))) }
        list.extend(gallery::of(kind).map(|(i, e)| (e.1.to_string(), e.2.to_string(), Ok(i))));
        let star = |n: &str| format!("{kind}/{n}");
        list.retain(|x| (q.is_empty() || x.1.to_lowercase().contains(&q) || x.0.to_lowercase().contains(&q)) && match d.folder.as_str() { "" => true, "Favorites" => self.prefs.stars.contains(&star(&x.1)), f => x.0 == f });
        let size = p.layer_size(c, l);
        egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(("rak", kind)).show(ui, |ui| {
            if list.is_empty() { ui.label(RichText::new(if d.folder == "Favorites" { "Belum ada favorit. Klik bintang pada gambar preset." } else { "Tidak ada yang cocok." }).color(MUTED)); }
            let w = (ui.available_width() - 12.) / 2.;
            let th = if kind == "mesh" { w * 0.625 } else if kind == "obj.model" { w * 0.625 } else { w * (c.h as f32 / c.w.max(1) as f32).clamp(0.4, 1.2) };
            let mut last = String::new();
            let mut i = 0;
            while i < list.len() {
                if list[i].0 != last { last = list[i].0.clone(); ui.add_space(4.); ui.label(RichText::new(&last).small().color(MUTED)); }
                let n = list[i..].iter().take(2).take_while(|x| x.0 == last).count();
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.;
                    for x in &list[i..i + n] {
                        let (r, resp) = ui.allocate_exact_size(vec2(w, th + 18.), Sense::click());
                        let resp = resp.on_hover_text(&x.1);
                        if !ui.is_rect_visible(r) { continue }
                        let key = format!("{kind}:{:?}:{}", x.2, d.bg);
                        let b = Rect::from_min_size(r.min, vec2(w, th));
                        ui.painter().rect_filled(b, 3., Color32::from_rgb(14, 15, 18));
                        let Some(sf) = &mut d.shelf else { continue };
                        if let Some(t) = sf.tex.get(&key) { ui.painter().image(t.id(), b, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE); } else if sf.asked.insert(key.clone()) {
                            let n = match x.2 { Ok(i) => Ok(i), Err(i) => Err(d.mine[i].2.clone()) };
                            let _ = sf.tx.send((key, thumb(p.clone(), self.comp.unwrap_or(0), l.id, g.clone(), kind.into(), n, size, d.bg, self.time.max(l.tin + if kind == "fx.emitter" { 2.4 } else { 0. }))));
                        }
                        if resp.hovered() { ui.painter().rect_stroke(b, 3., Stroke::new(1.5f32, EMBER)); }
                        ui.painter_at(r).text(pos2(r.left() + 2., r.bottom() - 9.), Align2::LEFT_CENTER, &x.1, sans(11.), TEXT);
                        // Bintang favorit di pojok gambar.
                        let sr = Rect::from_min_size(b.right_top() + vec2(-20., 2.), vec2(18., 18.));
                        let on = self.prefs.stars.contains(&star(&x.1));
                        let s = ui.interact(sr, resp.id.with("star"), Sense::click()).on_hover_text("Favorite");
                        if on || resp.hovered() || s.hovered() { ui.painter().text(sr.center(), Align2::CENTER_CENTER, ic::STAR, sans(14.), if on { EMBER } else { TEXT }); }
                        if s.clicked() { let k = star(&x.1); if on { self.prefs.stars.retain(|v| *v != k) } else { self.prefs.stars.push(k) } self.prefs.save(); }
                        else if resp.clicked() { match x.2 { Ok(i) => self.load_entry(d, i, size, false), Err(i) => { let n = d.mine[i].2.clone(); self.group_edit(d.layer, d.group, "Load Preset", |g| { let u = g.uid; let mut n = n.clone(); n.renew(); n.uid = u; n.name = g.name.clone(); *g = n }); d.sel = None } } }
                        if kind == "fx.flares" || kind == "fx.stack" { if let Ok(i) = x.2 { resp.context_menu(|ui| if ui.button("Combine With Current").clicked() { self.load_entry(d, i, size, true); ui.close_menu() }); } }
                    }
                });
                i += n;
            }
        });
    }
    /// Muat preset pustaka; `add` menambahkan isinya tanpa membuang yang ada.
    fn load_entry(&mut self, d: &mut Designer, i: usize, size: [f64; 2], add: bool) {
        let kind = gallery::GALLERY[i].0;
        let to = if kind == "obj.model" { match d.sel { Some(u) => u, None => return self.err("Pilih objek yang akan diberi bahan ini") } } else { d.group };
        if kind == "obj.model" {
            // Bahan butuh sesuatu untuk dipantulkan, jadi lingkungan studio ikut dipasang bila belum ada.
            self.edit_layers("Load Material", false, &[d.layer], |l| {
                if let Some(g) = l.root.find_group_mut(to) { let _ = gallery::load(g, i, size); }
                if let Some(g) = l.root.child_mut("effects") { if !g.groups().any(|g| g.kind == "fx.environ") { g.items.push(Node::Group(studio_env())) } }
            });
            return;
        }
        d.sel = None;
        self.group_edit(d.layer, to, "Load Preset", |g| {
            if add { let mut n = new_group(kind, size); if gallery::load(&mut n, i, size).is_ok() { g.items.extend(n.items.into_iter().filter(|n| matches!(n, Node::Group(_)))) } return }
            // Kemajuan transisi milik pengguna beserta keyframe-nya tidak disentuh.
            let done = g.prop("done").cloned();
            let _ = gallery::load(g, i, size);
            if let (Some(o), Some(p)) = (done, g.prop_mut("done")) { *p = o }
        });
    }
    fn ds_tools(&mut self, ui: &mut Ui, d: &mut Designer, c: &Comp, l: &Layer) {
        ui.add(egui::TextEdit::singleline(&mut d.search).hint_text(format!("{} Cari alat", ic::MAGNIFYING_GLASS)).desired_width(f32::INFINITY));
        let q = d.search.to_lowercase();
        let size = self.proj.layer_size(c, l);
        let mut add = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (n, _, v) in studio::TOOLS {
                let v: Vec<_> = v.iter().filter_map(|k| group_spec(k)).filter(|s| q.is_empty() || bm_core::registry::matches(s, &q)).collect();
                if v.is_empty() { continue }
                ui.add_space(4.);
                ui.label(RichText::new(*n).small().color(MUTED));
                for s in v { if row(ui, s.label, tool_icon(s.kind)) { add = Some(s.kind) } }
            }
            ui.add_space(6.);
            egui::CollapsingHeader::new("Semua efek lain").open((!q.is_empty()).then_some(true)).show(ui, |ui| for cat in categories() {
                let v: Vec<_> = effects().filter(|e| e.cat == cat && stackable(e.kind, e.cat) && studio::rank(e.kind) == 9 && (q.is_empty() || bm_core::registry::matches(e, &q))).collect();
                if v.is_empty() { continue }
                ui.label(RichText::new(cat).small().color(MUTED));
                for s in v { if row(ui, s.label, ic::FUNCTION) { add = Some(s.kind) } }
            });
        });
        if let Some(k) = add { self.add_tool(d, k, size) }
    }
    /// Pasang alat di tempat yang lazim: selektif, lensa, film, lalu warna.
    fn add_tool(&mut self, d: &mut Designer, kind: &str, size: [f64; 2]) {
        let n = new_group(kind, size);
        d.sel = Some(n.uid);
        let r = studio::rank(kind);
        self.group_edit(d.layer, d.group, "Add Tool", |g| {
            let at = g.items.iter().position(|x| matches!(x, Node::Group(x) if x.kind.starts_with("fx.") && studio::rank(&x.kind) > r)).unwrap_or(g.items.len());
            g.items.insert(at, Node::Group(n.clone()));
        });
    }
    fn lens_objects(&mut self, ui: &mut Ui, d: &mut Designer, c: &Comp, l: &Layer) {
        let size = self.proj.layer_size(c, l);
        ui.label(RichText::new("Klik untuk menambah ke susunan").small().color(MUTED));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| for k in studio::FLARE { if row(ui, group_spec(k).map_or(*k, |s| s.label), ic::SPARKLE) { self.add_piece(d, k, size, &[]) } });
    }
    fn models(&mut self, ui: &mut Ui, d: &mut Designer, c: &Comp, l: &Layer) {
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new("Primitives").small().color(MUTED));
            for (i, n) in ["Sphere", "Cube", "Cylinder", "Cone", "Torus", "Capsule", "Plane"].iter().enumerate() { if row(ui, n, ic::CUBE) { self.add_piece(d, "obj.model", [1.; 2], &[("shape", Value::Num(i as f64)), ("name", Value::Text(n.to_string()))]) } }
            ui.add_space(6.);
            ui.label(RichText::new("Model Browser").small().color(MUTED));
            // Model yang sudah ada di proyek bisa dipakai dengan sekali klik.
            let p = self.proj.clone();
            for it in &p.items { if let ItemKind::Footage(f) = &it.kind { if f.kind == FootageKind::Model && row(ui, &it.name, ic::POLYGON) { self.add_piece(d, "obj.model", [1.; 2], &[("source", Value::Num(1.)), ("file", Value::Text(f.path.clone())), ("own", Value::Num(0.)), ("name", Value::Text(it.name.clone()))]) } } }
            if row(ui, "Import Model...", ic::DOWNLOAD_SIMPLE) {
                if let Some(f) = rfd::FileDialog::new().add_filter("Model 3D", bm_media::MODEL_EXT).pick_file() {
                    match bm_media::model(&f) {
                        Ok(_) => self.add_piece(d, "obj.model", [1.; 2], &[("source", Value::Num(1.)), ("file", Value::Text(f.to_string_lossy().into())), ("own", Value::Num(0.)), ("name", Value::Text(f.file_stem().map_or("Model".into(), |s| s.to_string_lossy().into())))]),
                        Err(e) => self.err(format!("Model tidak bisa dibuka: {e}")),
                    }
                }
            }
            ui.add_space(6.);
            ui.label(RichText::new("Extrude Text and Shape Layers").small().color(MUTED));
            let v: Vec<_> = c.layers.iter().filter(|x| x.id != l.id && matches!(x.kind, LayerKind::Text | LayerKind::Shape)).collect();
            if v.is_empty() { ui.label(RichText::new("Belum ada layer teks atau shape di komposisi ini.").color(MUTED)); }
            for x in v { if row(ui, &x.name, if x.kind == LayerKind::Text { ic::TEXT_T } else { ic::SHAPES }) { self.add_piece(d, "obj.model", [1.; 2], &[("source", Value::Num(2.)), ("layer", Value::Num(x.id as f64)), ("name", Value::Text(x.name.clone()))]); if x.visible { self.say("Sembunyikan layer aslinya bila hanya versi 3D yang ingin ditampilkan") } } }
        });
    }
    fn add_piece(&mut self, d: &mut Designer, kind: &str, size: [f64; 2], set: &[(&str, Value)]) {
        let mut n = new_group(kind, size);
        for (k, v) in set { if *k == "name" { n.name = v.text().into() } else if let Some(p) = n.prop_mut(k) { p.value = v.clone() } }
        d.sel = Some(n.uid);
        self.group_edit(d.layer, d.group, "Add Element", |g| g.items.push(Node::Group(n.clone())));
    }

    // ---------- Kanan ----------
    fn controls(&mut self, ui: &mut Ui, d: &mut Designer, p: &Arc<Project>, c: &Comp, l: &Layer, g: &Group) {
        match d.kind.as_str() {
            "fx.flares" => self.pieces(ui, d, l, g, "Stack", "Global Parameters"),
            "fx.emitter" => {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Systems").strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button(format!("{} Add System", ic::PLUS), |ui| {
                            for (n, k, set) in [("New Emitter", 0., &[][..]), ("Child: Along Path", 1., &[("per", 30.), ("life", 0.8), ("speed", 40.), ("gravity", 0.), ("size", 6.), ("dir", 0.)][..]), ("Child: At Death", 2., &[("per", 60.), ("life", 1.2), ("speed", 380.), ("dir", 0.), ("size", 7.)][..]), ("Child: At Bounce", 3., &[("per", 14.), ("life", 0.6), ("speed", 260.), ("spread", 120.), ("gravity", 700.), ("size", 6.)][..])] {
                                if ui.button(n).clicked() {
                                    let mut v: Vec<(&str, Value)> = set.iter().map(|(k, v)| (*k, Value::Num(*v))).collect();
                                    v.push(("parent", Value::Num(k)));
                                    v.push(("name", Value::Text(n.into())));
                                    let z = p.layer_size(c, l);
                                    self.add_piece(d, "part.system", z, &v);
                                    ui.close_menu();
                                }
                            }
                        });
                    });
                });
                self.ds_rows(ui, d, l, g, "Main System", 120.);
            }
            "mesh" => self.scene_list(ui, d, l, g),
            _ => {}
        }
        ui.separator();
        let e = d.sel.and_then(|u| g.find_group(u)).unwrap_or(g);
        ui.horizontal(|ui| {
            ui.label(RichText::new(if e.uid == g.uid && d.kind == "fx.stack" { "Look" } else { &e.name }).strong());
            if e.uid != g.uid && d.kind == "fx.stack" { ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if ui.small_button("Reset").clicked() { let z = p.layer_size(c, l); self.group_edit(l.id, e.uid, "Reset Tool", |g| { let n = new_group(&g.kind, z); for q in n.items { if let Node::Prop(q) = q { if let Some(p) = g.prop_mut(&q.key) { p.value = q.value; p.keys.clear(); p.expr = None } } } }) }); }
        });
        ui.add_space(2.);
        egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt((e.uid, d.part)).show(ui, |ui| {
            if e.uid == g.uid && d.kind == "fx.stack" { ui.label(RichText::new("Klik alat di rantai bawah untuk mengaturnya. Seret untuk mengubah urutan, seret keluar untuk membuang.").color(MUTED)); return }
            if e.uid == g.uid && d.kind == "mesh" { ui.label(RichText::new("Tambah objek dari Models. Klik objek untuk mengatur letak dan bahannya, atau klik nama grup untuk menggandakan dan menggerakkan seluruh isinya.").color(MUTED)); return }
            let only = if parts(&e.kind).len() > 2 { d.part } else { None };
            self.prop_part(ui, p, c, l, e, only)
        });
    }
    fn pieces(&mut self, ui: &mut Ui, d: &mut Designer, l: &Layer, g: &Group, title: &str, all: &str) {
        ui.label(RichText::new(title).strong());
        self.ds_rows(ui, d, l, g, all, 236.);
    }
    /// Daftar isi yang bisa dinyalakan, disendirikan, dan diseret urutannya.
    fn ds_rows(&mut self, ui: &mut Ui, d: &mut Designer, l: &Layer, g: &Group, all: &str, h: f32) {
        if ui.selectable_label(d.sel.is_none(), format!("{}  {all}", ic::SLIDERS_HORIZONTAL)).clicked() { d.sel = None }
        let list: Vec<&Group> = g.groups().filter(|g| element(&g.kind)).collect();
        let mut rows: Vec<(u64, Rect)> = vec![];
        egui::ScrollArea::vertical().max_height(h).min_scrolled_height(h).auto_shrink([false, false]).id_salt("susunan").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            for e in &list {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::click_and_drag());
                rows.push((e.uid, r));
                let sel = d.sel == Some(e.uid);
                ui.painter().rect_filled(r, 3., if sel { EMBER_DIM } else if resp.hovered() || d.drag == Some(e.uid) { HOVER } else { RAISED });
                let eye = ui.interact(Rect::from_min_size(r.min, vec2(24., 25.)), resp.id.with("eye"), Sense::click()).on_hover_text("Show / Hide");
                ui.painter().text(eye.rect.center(), Align2::CENTER_CENTER, if e.enabled { ic::EYE } else { ic::EYE_SLASH }, sans(13.), if e.enabled { TEXT } else { MUTED });
                let solo = list.len() > 1 && e.enabled && list.iter().all(|x| x.uid == e.uid || !x.enabled);
                let sr = ui.interact(Rect::from_min_size(r.min + vec2(24., 0.), vec2(22., 25.)), resp.id.with("solo"), Sense::click()).on_hover_text("Solo");
                ui.painter().text(sr.rect.center(), Align2::CENTER_CENTER, "S", sans(11.5), if solo { EMBER } else { MUTED });
                ui.painter_at(r).text(r.left_center() + vec2(52., 0.), Align2::LEFT_CENTER, &e.name, sans(12.5), if e.enabled { TEXT } else { MUTED });
                if eye.clicked() { self.group_edit(l.id, e.uid, "Toggle Element", |g| g.enabled = !g.enabled) }
                else if sr.clicked() { let u = e.uid; self.group_edit(l.id, d.group, "Solo Element", |g| for n in &mut g.items { if let Node::Group(x) = n { if element(&x.kind) { x.enabled = solo || x.uid == u } } }) }
                else if resp.clicked() { d.sel = Some(e.uid) }
                if resp.drag_started() { d.drag = Some(e.uid); d.sel = Some(e.uid) }
                resp.context_menu(|ui| self.group_menu(ui, l.id, e));
            }
            // Seret untuk mengubah urutan: garis menunjukkan tempat jatuhnya.
            if let (Some(u), Some(m)) = (d.drag, ui.input(|i| i.pointer.interact_pos())) {
                if let Some(from) = rows.iter().position(|r| r.0 == u) {
                    let to = rows.iter().filter(|r| r.1.center().y < m.y).count();
                    if let Some(y) = rows.get(to).map(|r| r.1.top()).or(rows.last().map(|r| r.1.bottom())) { ui.painter().hline(rows[0].1.x_range(), y, (2., EMBER)); }
                    if ui.input(|i| i.pointer.any_released()) { self.shift(l.id, u, from, to) }
                }
            }
        });
        if ui.input(|i| !i.pointer.any_down()) { d.drag = None }
        self.row_buttons(ui, d, l, &list);
    }
    fn shift(&mut self, layer: u64, u: u64, from: usize, to: usize) {
        let k = if to > from { to as i32 - 1 - from as i32 } else { to as i32 - from as i32 };
        if k != 0 { self.edit_layers("Reorder Element", false, &[layer], |l| for _ in 0..k.abs() { l.root.move_group(u, k.signum()); }) }
    }
    fn row_buttons(&mut self, ui: &mut Ui, d: &mut Designer, l: &Layer, list: &[&Group]) {
        let u = d.sel.filter(|u| list.iter().any(|e| e.uid == *u));
        let id = u.unwrap_or(0);
        ui.horizontal(|ui| {
            if small(ui, u.is_some(), ic::COPY, "Duplicate") { self.edit_layers("Duplicate Element", false, &[l.id], |l| crate::timeline::dup_group(&mut l.root, id)) }
            if small(ui, u.is_some(), ic::TRASH, "Delete") { self.edit_layers("Delete Element", false, &[l.id], |l| { l.root.remove_group(id); }); d.sel = None }
            if small(ui, !list.is_empty(), ic::BROOM, "Clear All") { self.group_edit(l.id, d.group, "Clear All", |g| g.items.retain(|n| !matches!(n, Node::Group(x) if element(&x.kind)))); d.sel = None }
        });
    }
    /// Daftar adegan: lima grup, tiap grup berisi objeknya.
    fn scene_list(&mut self, ui: &mut Ui, d: &mut Designer, l: &Layer, g: &Group) {
        ui.label(RichText::new("Scene").strong());
        let objs: Vec<&Group> = g.groups().filter(|x| x.kind == "obj.model").collect();
        egui::ScrollArea::vertical().max_height(230.).min_scrolled_height(230.).auto_shrink([false, false]).id_salt("adegan").show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 3.;
            for k in 0..5 {
                let own = g.groups().find(|x| x.kind == "obj.group" && num(x, "group") as usize == k);
                let mine: Vec<&&Group> = objs.iter().filter(|o| num(o, "group") as usize == k).collect();
                if mine.is_empty() && own.is_none() && k > 0 && !objs.iter().any(|o| num(o, "group") as usize >= k - 1) { continue }
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::click());
                let on = own.is_some_and(|x| d.sel == Some(x.uid));
                ui.painter().rect_filled(r, 3., if on { EMBER_DIM } else if resp.hovered() { HOVER } else { BG });
                ui.painter().text(r.left_center() + vec2(8., 0.), Align2::LEFT_CENTER, format!("{}  Group {}", ic::STACK, k + 1), sans(12.5), TEXT);
                if own.is_some_and(|x| num(x, "array") > 0.5) { ui.painter().text(r.right_center() - vec2(8., 0.), Align2::RIGHT_CENTER, "Replicator", sans(11.), EMBER); }
                if resp.on_hover_text("Gerak dan penggandaan seluruh grup").clicked() {
                    match own { Some(x) => d.sel = Some(x.uid), None => { let n = format!("Group {}", k + 1); self.add_piece(d, "obj.group", [1.; 2], &[("group", Value::Num(k as f64)), ("name", Value::Text(n))]) } }
                }
                for e in mine {
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::click());
                    ui.painter().rect_filled(r, 3., if d.sel == Some(e.uid) { EMBER_DIM } else if resp.hovered() { HOVER } else { RAISED });
                    let eye = ui.interact(Rect::from_min_size(r.min + vec2(14., 0.), vec2(24., 24.)), resp.id.with("eye"), Sense::click());
                    ui.painter().text(eye.rect.center(), Align2::CENTER_CENTER, if e.enabled { ic::EYE } else { ic::EYE_SLASH }, sans(13.), if e.enabled { TEXT } else { MUTED });
                    // Contoh warna bahan.
                    if let Some(c) = e.prop("color") { ui.painter().circle_filled(r.left_center() + vec2(48., 0.), 5., crate::widgets::to32(c.value.color())); }
                    ui.painter_at(r).text(r.left_center() + vec2(60., 0.), Align2::LEFT_CENTER, &e.name, sans(12.5), if e.enabled { TEXT } else { MUTED });
                    if eye.clicked() { self.group_edit(l.id, e.uid, "Toggle Object", |g| g.enabled = !g.enabled) } else if resp.clicked() { d.sel = Some(e.uid) }
                    resp.context_menu(|ui| {
                        ui.menu_button("Move to Group", |ui| for k in 0..5 { if ui.button(format!("Group {}", k + 1)).clicked() { self.group_edit(l.id, e.uid, "Move to Group", |g| if let Some(p) = g.prop_mut("group") { p.value = Value::Num(k as f64) }); ui.close_menu() } });
                        self.group_menu(ui, l.id, e)
                    });
                }
            }
        });
        self.row_buttons(ui, d, l, &g.groups().filter(|x| x.kind.starts_with("obj.")).collect::<Vec<_>>());
    }

    // ---------- Rantai bawah ----------
    fn chain(&mut self, ui: &mut Ui, d: &mut Designer, c: &Comp, l: &Layer, g: &Group) {
        if d.kind != "fx.stack" {
            // Blok: tiap bagian parameter satu kartu.
            let e = d.sel.and_then(|u| g.find_group(u)).unwrap_or(g);
            let v: Vec<_> = parts(&e.kind).into_iter().filter(|n| e.items.iter().filter_map(|n| match n { Node::Prop(p) => Some(p), _ => None }).any(|p| section_of(&e.kind, &p.key) == *n && crate::timeline::visible_prop(l, e, p))).collect();
            ui.add_space(8.);
            egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| ui.horizontal(|ui| {
                if chip(ui, "All", ic::LIST, d.part.is_none(), None).0 { d.part = None }
                for n in v {
                    // Operator Twitch punya sakelar sendiri di kartunya.
                    let key = (e.kind == "fx.twitch" && !n.is_empty() && n != "Enable").then(|| format!("on_{}", n.to_lowercase()));
                    let on = key.as_ref().and_then(|k| e.prop(k)).map(|p| p.value.num() > 0.5);
                    let (a, t) = chip(ui, if n.is_empty() { "Main" } else { n }, ic::CARET_RIGHT, d.part == Some(n), on);
                    if t { if let Some(p) = key.and_then(|k| e.prop(&k)) { self.set_prop(l.id, p.uid, Value::Num(if on == Some(true) { 0. } else { 1. })) } } else if a { d.part = Some(n) }
                }
            }));
            return;
        }
        let list: Vec<&Group> = g.groups().filter(|g| element(&g.kind)).collect();
        let size = self.proj.layer_size(c, l);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Tool Chain").strong());
            ui.add_space(10.);
            if let Some(m) = g.prop("mix") { ui.label("Strength"); let mut v = m.at(l.local(self.time)).num(); if ui.add(egui::Slider::new(&mut v, 0. ..=100.).suffix("%").max_decimals(0)).changed() { self.set_prop(l.id, m.uid, Value::Num(v)) } }
            if ui.small_button("Clear").clicked() { self.group_edit(l.id, d.group, "Clear All", |g| g.items.retain(|n| !matches!(n, Node::Group(x) if element(&x.kind)))); d.sel = None }
        });
        let mut rects: Vec<(u64, Rect)> = vec![];
        egui::ScrollArea::horizontal().auto_shrink([false, true]).show(ui, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            if list.is_empty() { ui.label(RichText::new("Rantai masih kosong. Pilih look di kiri, atau tambah alat dari Tools.").color(MUTED)); }
            for e in &list {
                let (r, resp) = ui.allocate_exact_size(vec2(112., 48.), Sense::click_and_drag());
                rects.push((e.uid, r));
                let sel = d.sel == Some(e.uid);
                ui.painter().rect(r, 5., if sel { EMBER_DIM } else if resp.hovered() || d.drag == Some(e.uid) { HOVER } else { RAISED }, Stroke::new(1f32, if sel { EMBER } else { LINE }));
                // Pita warna menandai tahapnya di kamera.
                let k = [Color32::from_rgb(235, 235, 235), Color32::from_rgb(240, 170, 80), Color32::from_rgb(90, 170, 250), Color32::from_rgb(200, 120, 230), Color32::from_rgb(90, 210, 150)].get(studio::rank(&e.kind) as usize).copied().unwrap_or(MUTED);
                ui.painter().rect_filled(Rect::from_min_size(r.min + vec2(6., 4.), vec2(r.width() - 12., 2.)), 1., k);
                let eye = ui.interact(Rect::from_min_size(r.min + vec2(3., 9.), vec2(22., 18.)), resp.id.with("eye"), Sense::click()).on_hover_text("Bypass");
                ui.painter().text(eye.rect.center(), Align2::CENTER_CENTER, if e.enabled { ic::EYE } else { ic::EYE_SLASH }, sans(12.5), if e.enabled { TEXT } else { MUTED });
                let x = ui.interact(Rect::from_min_size(r.right_top() + vec2(-22., 9.), vec2(20., 18.)), resp.id.with("x"), Sense::click());
                if resp.hovered() || x.hovered() { ui.painter().text(x.rect.center(), Align2::CENTER_CENTER, ic::X, sans(11.), TEXT); }
                ui.painter_at(r.shrink(4.)).text(pos2(r.left() + 7., r.bottom() - 11.), Align2::LEFT_CENTER, &e.name, sans(11.5), if e.enabled { TEXT } else { MUTED });
                if x.clicked() { self.edit_layers("Delete Tool", false, &[l.id], |l| { l.root.remove_group(e.uid); }); if sel { d.sel = None } }
                else if eye.clicked() { self.group_edit(l.id, e.uid, "Toggle Tool", |g| g.enabled = !g.enabled) }
                else if resp.clicked() { d.sel = if sel { None } else { Some(e.uid) } }
                if resp.drag_started() { d.drag = Some(e.uid); d.sel = Some(e.uid) }
                resp.context_menu(|ui| self.group_menu(ui, l.id, e));
            }
            if ui.add_sized([44., 48.], egui::Button::new(RichText::new(ic::PLUS).size(18.))).on_hover_text("Add Tool").clicked() { d.drawer = Drawer::Tools }
            let _ = size;
        }));
        if let (Some(u), Some(m)) = (d.drag, ui.input(|i| i.pointer.interact_pos())) {
            if let Some(from) = rects.iter().position(|r| r.0 == u) {
                let to = rects.iter().filter(|r| r.1.center().x < m.x).count();
                let x = rects.get(to).map(|r| r.1.left() - 2.).or(rects.last().map(|r| r.1.right() + 2.)).unwrap_or(0.);
                // Diseret ke bawah rantai berarti dibuang.
                let out = m.y > rects[0].1.bottom() + 34.;
                if !out { ui.painter().vline(x, rects[0].1.y_range(), (2., EMBER)); }
                if ui.input(|i| i.pointer.any_released()) { if out { self.edit_layers("Delete Tool", false, &[l.id], |l| { l.root.remove_group(u); }); d.sel = None } else { self.shift(l.id, u, from, to) } }
            }
        }
        if ui.input(|i| !i.pointer.any_down()) { d.drag = None }
    }

    // ---------- Pratinjau ----------
    fn stage(&mut self, ui: &mut Ui, d: &mut Designer, c: &Comp, l: &Layer, g: &Group) {
        let foot = 34.;
        let full = Rect::from_min_size(ui.min_rect().min, vec2(ui.available_width(), (ui.available_height() - foot).max(80.)));
        let orbiting = d.kind == "mesh" && !d.comp_view;
        let a = if orbiting { 1.6 } else { c.w as f32 / c.h.max(1) as f32 };
        let sz = if full.width() / full.height() > a { vec2(full.height() * a, full.height()) } else { vec2(full.width(), full.width() / a) };
        let r = Rect::from_center_size(full.center(), sz);
        ui.allocate_rect(full, Sense::hover());
        ui.painter().rect_filled(full, 4., Color32::from_rgb(14, 15, 18));
        let uv = Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        if let Some(t) = &d.tex[0] { ui.painter().image(t.id(), r, uv, Color32::WHITE); } else { ui.painter().text(r.center(), Align2::CENTER_CENTER, "Menyiapkan pratinjau...", sans(13.), MUTED); }
        if d.rx.is_some() { ui.painter().circle_filled(r.right_top() + vec2(-12., 12.), 4., EMBER); }
        let resp = ui.interact(r, ui.id().with("stage"), Sense::click_and_drag());
        let z = self.proj.layer_size(c, l);
        let mut used = false;
        if let (true, Some(t)) = (d.compare, &d.tex[1]) {
            // Sebelum di kiri garis, sesudah di kanan.
            let x = r.left() + r.width() * d.split;
            ui.painter().with_clip_rect(Rect::from_min_max(r.min, pos2(x, r.bottom()))).image(t.id(), r, uv, Color32::WHITE);
            ui.painter().vline(x, r.y_range(), (1.5, TEXT));
            ui.painter().circle_filled(pos2(x, r.center().y), 7., TEXT);
            for (t, a, p) in [("Before", Align2::LEFT_TOP, r.left_top() + vec2(8., 6.)), ("After", Align2::RIGHT_TOP, r.right_top() + vec2(-24., 6.))] { ui.painter().text(p, a, t, sans(12.), TEXT); }
            if let Some(m) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) { d.split = ((m.x - r.left()) / r.width()).clamp(0., 1.); used = true }
        }
        if orbiting {
            let (dl, sc, sh) = (resp.drag_delta(), ui.input(|i| i.smooth_scroll_delta.y), ui.input(|i| i.modifiers.shift));
            if resp.dragged_by(egui::PointerButton::Middle) || resp.dragged() && sh { let k = d.orbit.dist / 1400. * 960. / r.width() as f64; d.orbit.pan[0] += dl.x as f64 * k; d.orbit.pan[1] += dl.y as f64 * k }
            else if resp.dragged() { d.orbit.yaw -= dl.x as f64 * 0.4; d.orbit.pitch = (d.orbit.pitch + dl.y as f64 * 0.4).clamp(-89., 89.) }
            if resp.hovered() && sc != 0. { d.orbit.dist = (d.orbit.dist * (-sc as f64 * 0.0016).exp()).clamp(200., 12000.) }
            if resp.double_clicked() { d.orbit = Orbit { yaw: 28., pitch: 20., dist: 1900., pan: [0.; 2] } }
            resp.on_hover_text("Seret untuk memutar, Shift + seret untuk menggeser, gulir untuk mendekat");
        } else if !used && z == [c.w as f64, c.h as f64] {
            // Titik letak dipindahkan langsung di pratinjau bila layernya memenuhi komposisi.
            let key = match d.kind.as_str() { "fx.flares" if num(g, "source") < 0.5 => "center", "fx.emitter" => "pos", _ => "" };
            let e = d.sel.and_then(|u| g.find_group(u)).filter(|e| e.kind == "part.system" && num(e, "parent") == 0.).unwrap_or(g);
            let e = if d.kind == "fx.stack" { d.sel.and_then(|u| g.find_group(u)).unwrap_or(g) } else { e };
            // Semua titik milik alat terpilih bisa dipegang; yang terdekat dengan kursor yang ikut bergerak.
            let near = |ui: &Ui| ui.input(|i| i.pointer.press_origin().or(i.pointer.hover_pos()));
            if d.kind == "fx.stack" {
                let pts: Vec<(&Prop, egui::Pos2)> = e.items.iter().filter_map(|n| match n { Node::Prop(q) if prop_spec(&e.kind, &q.key).is_some_and(|s| s.kind == PKind::Point) => { let v = q.at(l.local(self.time)).v2(); Some((q, r.min + vec2((v[0] / z[0]) as f32 * r.width(), (v[1] / z[1]) as f32 * r.height()))) } _ => None }).collect();
                for (_, a) in &pts { ui.painter_at(r).circle_stroke(*a, 9., (1.5, EMBER)); }
                if pts.len() == 2 { ui.painter_at(r).line_segment([pts[0].1, pts[1].1], Stroke::new(1f32, EMBER.gamma_multiply(0.5))); }
                if resp.drag_started() { d.grip = near(ui).and_then(|m| pts.iter().min_by(|a, b| a.1.distance(m).total_cmp(&b.1.distance(m))).map(|p| p.0.uid)) }
                if let (true, Some(u), Some(m)) = (resp.dragged(), d.grip, resp.interact_pointer_pos()) { let f = (m - r.min) / r.size(); if pts.iter().any(|p| p.0.uid == u) { self.set_prop(l.id, u, Value::V2([(f.x as f64 * z[0]).round(), (f.y as f64 * z[1]).round()])) } }
            }
            let key = if d.kind == "fx.stack" { "" } else { key };
            if let Some(q) = e.prop(key).filter(|p| matches!(p.value, Value::V2(_))) {
                let v = q.at(l.local(self.time)).v2();
                let at = r.min + vec2((v[0] / z[0]) as f32 * r.width(), (v[1] / z[1]) as f32 * r.height());
                ui.painter_at(r).circle_stroke(at, 9., (1.5, EMBER));
                if let Some(m) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) { let f = (m - r.min) / r.size(); self.set_prop(l.id, q.uid, Value::V2([(f.x as f64 * z[0]).round(), (f.y as f64 * z[1]).round()])) }
                resp.on_hover_text("Klik atau seret untuk memindahkan");
            }
        }
        ui.add_space(4.);
        ui.horizontal(|ui| {
            if icon_button(ui, if d.play.is_some() { ic::PAUSE } else { ic::PLAY }, d.play.is_some(), "Play").clicked() { d.play = if d.play.is_some() { None } else { Some((std::time::Instant::now(), self.time)) } }
            let mut t = (self.time - l.tin).max(0.);
            let len = (l.tout - l.tin).max(0.1);
            ui.spacing_mut().slider_width = (ui.available_width() * 0.32).clamp(80., 260.);
            if ui.add(egui::Slider::new(&mut t, 0. ..=len).show_value(false)).changed() { d.play = None; self.seek(l.tin + t) }
            ui.label(RichText::new(format!("{t:.2} dtk")).monospace().size(11.).color(MUTED));
            ui.separator();
            if d.kind == "mesh" { ui.checkbox(&mut d.comp_view, "Composition View");
                // Pantulan antarbenda hanyalah efek 3D Reflections di layer ini.
                let old = l.effects().find(|e| e.kind == "fx.reflect3d");
                let mut on = old.is_some_and(|e| e.enabled);
                if ui.checkbox(&mut on, "Reflections").on_hover_text("Benda di adegan ini saling memantulkan. Dihitung di CPU").changed() {
                    self.edit_layers("Scene Reflections", false, &[l.id], |l| if let Some(g) = l.root.child_mut("effects") {
                        if let Some(e) = g.items.iter_mut().find_map(|n| match n { Node::Group(e) if e.kind == "fx.reflect3d" => Some(e), _ => None }) { e.enabled = on } else { g.items.push(Node::Group(new_group("fx.reflect3d", [1.; 2]))) }
                    });
                } } else {
                ui.checkbox(&mut d.compare, "Compare");
                if matches!(d.kind.as_str(), "fx.flares" | "fx.emitter") { ui.checkbox(&mut d.bg, "Show Background"); }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(format!("{:.0} ms", d.ms)).monospace().size(11.).color(MUTED)));
        });
    }
    /// Minta gambar baru bila ada yang berubah; satu render dalam satu waktu.
    fn preview(&mut self, ctx: &egui::Context, d: &mut Designer, c: &Comp, l: &Layer, g: &Group) {
        if let Some(rx) = &d.rx {
            match rx.try_recv() {
                Ok(Some((i, b, ms))) => {
                    d.ms = ms;
                    d.scopes = None;
                    if d.kind == "fx.stack" { d.shot = Some(i.clone()) }
                    for (k, i) in [(0, Some(i)), (1, b)] { if let Some(i) = i { match &mut d.tex[k] { Some(t) => t.set(i, egui::TextureOptions::LINEAR), None => d.tex[k] = Some(ctx.load_texture(format!("designer{k}"), i, egui::TextureOptions::LINEAR)) } } }
                    d.rx = None;
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => d.rx = None,
                Err(_) => return,
            }
        }
        let o = d.orbit;
        let now: Want = (self.rev, c.frame_of(self.time), d.bg, d.compare, [o.yaw, o.pitch, o.dist, o.pan[0], o.pan[1]].map(|v| (v * 10.) as i64), d.comp_view);
        if d.asked == Some(now) { return }
        d.asked = Some(now);
        let (base, id) = (self.proj.clone(), self.comp.unwrap_or(0));
        let (e, t, w, ctx) = (self.engine.clone(), self.time, c.w.max(1), ctx.clone());
        let (tx, rx) = mpsc::channel();
        d.rx = Some(rx);
        let (layer, group, g, l) = (l.id, d.group, g.clone(), l.clone());
        let (bg, cmp, scene) = (d.bg, d.compare, d.kind == "mesh" && !d.comp_view);
        // Saat diputar, gambar kecil supaya gerakannya mengalir.
        let wide = if d.play.is_some() { 560. } else { 900. };
        let run = move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let t0 = std::time::Instant::now();
                if scene { let (p, id, _) = stage3d(&base, id, layer, g, o)?; return Some((shoot(&p, &e, id, t, wide / 960.), None, t0.elapsed().as_secs_f64() * 1e3)) }
                let mut p = (*base).clone();
                if !bg { alone(&mut p, id, layer, &g) }
                let s = wide / w as f32;
                let i = shoot(&p, &e, id, t, s);
                let ms = t0.elapsed().as_secs_f64() * 1e3;
                let b = cmp.then(|| { swap(&mut p, id, layer, group, None); if !bg { p.comp_mut(id).into_iter().flat_map(|c| c.layers.last_mut()).for_each(|l| l.fx_on = false) } shoot(&p, &e, id, t, s) });
                let _ = &l;
                Some((i, b, ms))
            }));
            let _ = tx.send(r.ok().flatten());
            ctx.request_repaint();
        };
        let _ = std::thread::Builder::new().name("perancang".into()).stack_size(32 << 20).spawn(run);
    }
}
fn section_of(kind: &str, key: &str) -> &'static str {
    let mut now = "";
    if let Some(s) = group_spec(kind) { for p in s.props { if let Some(n) = bm_core::extra::section(kind, p.key) { now = n } if p.key == key { break } } }
    now
}
/// Bagian parameter sebuah efek, termasuk yang tanpa judul di awal.
fn parts(kind: &str) -> Vec<&'static str> {
    let mut v: Vec<&'static str> = vec![];
    if let Some(s) = group_spec(kind) { for p in s.props { match bm_core::extra::section(kind, p.key) { Some(n) => v.push(n), None if v.is_empty() => v.push(""), _ => {} } } }
    v
}
fn chip(ui: &mut Ui, n: &str, icon: &str, sel: bool, on: Option<bool>) -> (bool, bool) {
    let f = sans(12.5);
    let w = ui.painter().layout_no_wrap(n.into(), f.clone(), TEXT).size().x + if on.is_some() { 44. } else { 32. };
    let (r, resp) = ui.allocate_exact_size(vec2(w, 36.), Sense::click());
    ui.painter().rect(r, 5., if sel { EMBER_DIM } else if resp.hovered() { HOVER } else { RAISED }, Stroke::new(1f32, if sel { EMBER } else { LINE }));
    let mut t = false;
    let x = if let Some(on) = on {
        let b = ui.interact(Rect::from_min_size(r.min, vec2(30., 36.)), resp.id.with("on"), Sense::click()).on_hover_text("On / Off");
        ui.painter().text(b.rect.center(), Align2::CENTER_CENTER, if on { ic::TOGGLE_RIGHT } else { ic::TOGGLE_LEFT }, sans(17.), if on { EMBER } else { MUTED });
        t = b.clicked();
        32.
    } else { ui.painter().text(r.left_center() + vec2(12., 0.), Align2::CENTER_CENTER, icon, sans(12.), MUTED); 22. };
    ui.painter().text(r.left_center() + vec2(x, 0.), Align2::LEFT_CENTER, n, f, if on == Some(false) { MUTED } else { TEXT });
    (resp.clicked(), t)
}
fn row(ui: &mut Ui, n: &str, icon: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.), Sense::click());
    if resp.hovered() { ui.painter().rect_filled(r, 3., HOVER); ui.painter().text(r.right_center() - vec2(12., 0.), Align2::CENTER_CENTER, ic::PLUS, sans(13.), EMBER); }
    ui.painter().text(r.left_center() + vec2(12., 0.), Align2::CENTER_CENTER, icon, sans(13.), MUTED);
    ui.painter_at(r).text(r.left_center() + vec2(26., 0.), Align2::LEFT_CENTER, n, sans(12.5), TEXT);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, n));
    resp.clicked()
}
fn tool_icon(k: &str) -> &'static str {
    match studio::rank(k) { 0 => ic::VIDEO_CAMERA, 1 => ic::SELECTION, 2 => ic::APERTURE, 3 => ic::FILM_STRIP, 4 => ic::PALETTE, _ => ic::FUNCTION }
}
/// Pekerjaan membuat satu gambar kecil preset.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn thumb(p: Arc<Project>, comp: u64, layer: u64, g: Group, kind: String, n: Result<usize, Group>, size: [f64; 2], bg: bool, t: f64) -> Box<dyn FnOnce() -> Option<(Project, u64, Vec<f64>)> + Send> {
    Box::new(move || {
        let one = |x: (Project, u64, f64)| (x.0, x.1, vec![x.2]);
        if kind == "obj.model" { return ball(n.ok()?).map(one) }
        let mut x = g;
        match n { Ok(i) => gallery::load(&mut x, i, size).ok()?, Err(m) => { let u = x.uid; x = m; x.uid = u } }
        if kind == "mesh" { return stage3d(&p, comp, layer, x, Orbit { yaw: 28., pitch: 20., dist: 2100., pan: [0.; 2] }).map(one) }
        // Transisi diperlihatkan di tengah jalan.
        if let Some(q) = x.prop_mut("done").filter(|q| q.keys.is_empty() && !(5. ..95.).contains(&q.value.num())) { q.value = Value::Num(45.) }
        let u = x.uid;
        let mut q = (*p).clone();
        if bg { swap(&mut q, comp, layer, u, Some(x)) } else { alone(&mut q, comp, layer, &x) }
        let v = if matches!(kind.as_str(), "fx.twitch" | "fx.strobe" | "fx.flashbulbs") { (0..14).map(|i| t + i as f64 * 0.13).collect() } else { vec![t] };
        Some((q, comp, v))
    })
}

// ---------- Scope ----------
/// Alat ukur warna dari pratinjau: parade RGB, gelombang terang, rona dan jenuh, sebaran.
fn scopes(ui: &mut Ui, d: &mut Designer) {
    let Some(i) = &d.shot else { ui.label(RichText::new("Menunggu pratinjau...").color(MUTED)); return };
    if d.scopes.is_none() {
        let v = [parade(i), wave(i), vector(i), histogram(i)];
        d.scopes = Some(v.into_iter().enumerate().map(|(k, i)| ui.ctx().load_texture(format!("scope{k}"), i, egui::TextureOptions::LINEAR)).collect());
    }
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| for (k, t) in d.scopes.iter().flatten().enumerate() {
        ui.label(RichText::new(["RGB Parade", "Waveform", "Hue / Saturation", "Histogram"][k]).small().color(MUTED));
        let w = ui.available_width() - 4.;
        let (r, _) = ui.allocate_exact_size(vec2(w, if k == 2 { w * 0.86 } else { 118. }), Sense::hover());
        ui.painter().rect_filled(r, 3., Color32::from_rgb(12, 13, 15));
        let b = if k == 2 { Rect::from_center_size(r.center(), vec2(r.height(), r.height())) } else { r };
        ui.painter().image(t.id(), b, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
        if k < 2 { for j in 0..=4 { ui.painter().hline(r.x_range(), r.top() + r.height() * (0.04 + 0.92 * j as f32 / 4.), Stroke::new(0.5f32, Color32::from_white_alpha(40))); } }
        if k == 2 {
            let (m, q) = (b.center(), b.width() * 0.46);
            ui.painter().circle_stroke(m, q, Stroke::new(0.7f32, Color32::from_white_alpha(60)));
            for (j, n) in ["R", "Y", "G", "C", "B", "M"].iter().enumerate() { let a = j as f32 / 6. * std::f32::consts::TAU; ui.painter().text(m + vec2(a.cos(), -a.sin()) * (q - 8.), Align2::CENTER_CENTER, *n, sans(10.), Color32::from_white_alpha(150)); }
            // Garis rona kulit manusia, sama untuk semua warna kulit.
            let a = 24f32.to_radians();
            ui.painter().line_segment([m, m + vec2(a.cos(), -a.sin()) * q], Stroke::new(1f32, Color32::from_rgba_unmultiplied(255, 180, 120, 120)));
        }
        ui.add_space(4.);
    });
}
const SW: usize = 240;
const SH: usize = 128;
fn plot(n: &[[u32; 3]], w: usize, h: usize, k: f32) -> Img {
    Img { size: [w, h], pixels: n.iter().map(|v| { let f = |v: u32| (255. * (1. - (-(v as f32) * k).exp())) as u8; Color32::from_rgb(f(v[0]), f(v[1]), f(v[2])) }).collect() }
}
fn at(v: f32) -> usize {
    ((SH - 1) as f32 * (0.96 - 0.92 * v.clamp(0., 1.))) as usize
}
fn parade(i: &Img) -> Img {
    let mut n = vec![[0u32; 3]; SW * SH];
    let w = i.size[0].max(1);
    for (j, p) in i.pixels.iter().enumerate().step_by(3) { for (c, v) in [p.r(), p.g(), p.b()].into_iter().enumerate() { let x = c * SW / 3 + (j % w) * (SW / 3 - 4) / w + 2; let q = &mut n[at(v as f32 / 255.) * SW + x]; q[c] += 3; for q in q.iter_mut() { *q += 1 } } }
    plot(&n, SW, SH, 14. / (i.size[1].max(1) as f32))
}
fn wave(i: &Img) -> Img {
    let mut n = vec![[0u32; 3]; SW * SH];
    let w = i.size[0].max(1);
    for (j, p) in i.pixels.iter().enumerate().step_by(3) { let l = (0.2126 * p.r() as f32 + 0.7152 * p.g() as f32 + 0.0722 * p.b() as f32) / 255.; let q = &mut n[at(l) * SW + (j % w) * SW / w]; for q in q.iter_mut() { *q += 1 } }
    plot(&n, SW, SH, 24. / (i.size[1].max(1) as f32))
}
fn vector(i: &Img) -> Img {
    let z = 200usize;
    let mut n = vec![[0u32; 3]; z * z];
    for p in i.pixels.iter().step_by(4) {
        let (r, g, b) = (p.r() as f32 / 255., p.g() as f32 / 255., p.b() as f32 / 255.);
        let (x, y) = (r - 0.5 * (g + b), 0.866 * (g - b));
        let (u, v) = ((0.5 + x * 0.46) * z as f32, (0.5 - y * 0.46) * z as f32);
        let q = &mut n[(v as usize).min(z - 1) * z + (u as usize).min(z - 1)];
        q[0] += 1 + p.r() as u32 / 60;
        q[1] += 1 + p.g() as u32 / 60;
        q[2] += 1 + p.b() as u32 / 60;
    }
    plot(&n, z, z, 2600. / i.pixels.len().max(1) as f32 * 40.)
}
fn histogram(i: &Img) -> Img {
    let mut h = [[0u32; SW]; 3];
    for p in i.pixels.iter().step_by(2) { for (c, v) in [p.r(), p.g(), p.b()].into_iter().enumerate() { h[c][v as usize * (SW - 1) / 255] += 1 } }
    // Puncak di ujung hitam dan putih tidak ikut menentukan skala.
    let m = h.iter().flat_map(|c| c[2..SW - 2].iter()).copied().max().unwrap_or(1).max(1) as f32;
    let mut o = Img::new([SW, SH], Color32::from_rgb(12, 13, 15));
    for y in 0..SH { for x in 0..SW { let k = (SH - 1 - y) as f32 / SH as f32; let f = |c: usize| if (h[c][x] as f32 / m).powf(0.7) * 0.95 > k { 170 } else { 14 }; o.pixels[y * SW + x] = Color32::from_rgb(f(0), f(1), f(2)) } }
    o
}
