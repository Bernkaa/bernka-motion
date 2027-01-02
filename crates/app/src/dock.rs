//! Panel yang bebas disusun: ditumpuk sebagai tab, dibagi ke empat sisi, mengambang, atau dilepas ke jendela sendiri.
use crate::state::*;
use crate::theme::*;
use eframe::egui::{self, pos2, vec2, Align2, CursorIcon, Id, Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, Vec2};
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Pane { Project, Effects, Viewer, Timeline, Props, Library, Essential, Preview, Info, Character, Paragraph, Align, Tracker, Scopes, Audio, Paint, Brushes }
impl Pane {
    #[cfg(test)]
    pub const ALL: [Pane; 17] = [Pane::Project, Pane::Effects, Pane::Viewer, Pane::Timeline, Pane::Props, Pane::Library, Pane::Essential, Pane::Preview, Pane::Info, Pane::Character, Pane::Paragraph, Pane::Align, Pane::Tracker, Pane::Scopes, Pane::Audio, Pane::Paint, Pane::Brushes];
    pub fn name(self) -> &'static str {
        match self { Pane::Project => "Project", Pane::Effects => "Effect Controls", Pane::Viewer => "Composition", Pane::Timeline => "Timeline", Pane::Props => "Properties", Pane::Library => "Effects & Presets", Pane::Essential => "Essential Graphics", Pane::Preview => "Preview", Pane::Info => "Info", Pane::Character => "Character", Pane::Paragraph => "Paragraph", Pane::Align => "Align", Pane::Tracker => "Tracker", Pane::Scopes => "Lumetri Scopes", Pane::Audio => "Audio", Pane::Paint => "Paint", Pane::Brushes => "Brushes" }
    }
    /// Ukuran saat mengambang.
    fn size(self) -> Vec2 {
        match self { Pane::Preview => vec2(310., 420.), Pane::Info => vec2(250., 130.), Pane::Character => vec2(300., 340.), Pane::Paragraph => vec2(300., 270.), Pane::Align => vec2(330., 130.), Pane::Tracker => vec2(260., 300.), Pane::Scopes => vec2(330., 420.), Pane::Audio => vec2(340., 240.), Pane::Paint => vec2(320., 260.), Pane::Brushes => vec2(300., 330.), Pane::Viewer => vec2(720., 480.), Pane::Timeline => vec2(1000., 320.), _ => vec2(320., 460.) }
    }
    /// Panel yang biasanya satu grup; panel baru menempel ke sana.
    fn near(self) -> &'static [Pane] {
        match self { Pane::Project | Pane::Effects => &[Pane::Project, Pane::Effects], Pane::Props | Pane::Library | Pane::Essential => &[Pane::Props, Pane::Library, Pane::Essential], _ => &[] }
    }
    fn min(self) -> Vec2 { match self { Pane::Viewer => vec2(300., 160.), Pane::Timeline => vec2(440., 120.), _ => vec2(200., 100.) } }
    /// Panel ini punya kepala sendiri, jadi deret tab hanya tampil bila ada temannya.
    fn bare(self) -> bool { matches!(self, Pane::Viewer | Pane::Timeline) }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Tree {
    Tabs { panes: Vec<Pane>, on: usize },
    /// `row` = berdampingan; `at` = bagian milik `a`, 0 sampai 1.
    Split { row: bool, at: f32, a: Box<Tree>, b: Box<Tree> },
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Float { pub panes: Vec<Pane>, pub on: usize, pub pos: Option<[f32; 2]>, pub size: [f32; 2], pub window: bool }
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Layout {
    pub tree: Tree,
    pub floats: Vec<Float>,
    /// Lebar kiri, kanan, dan tinggi timeline dalam titik selama susunannya masih bawaan; 0 = otomatis.
    pub auto: Option<[f32; 3]>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Zone { Tab, Left, Right, Top, Bottom }
type Path = Vec<bool>;
#[derive(Clone, Debug)]
enum Do { On(Pane), Close(Pane), Float(Pane, Option<Pos2>), Window(Pane), Dock(Pane), Drop(Pane, Pane, Zone), Max(Pane), At(Path, f32) }
pub struct Dock {
    pub lay: Layout,
    drag: Option<Pane>,
    /// Panel yang sedang dimaksimalkan.
    pub max: Option<Pane>,
    /// Letak tiap grup pada frame terakhir.
    leafs: Vec<(Rect, Vec<Pane>, usize)>,
    saved: Option<Layout>,
}
fn tabs(p: &[Pane]) -> Tree { Tree::Tabs { panes: p.to_vec(), on: 0 } }
fn split(row: bool, at: f32, a: Tree, b: Tree) -> Tree { Tree::Split { row, at, a: Box::new(a), b: Box::new(b) } }
impl Default for Layout { fn default() -> Self { Layout::new([0.; 3], &[]) } }
impl Layout {
    /// Susunan bawaan; `more` ditumpuk di bawah Properties.
    pub fn new(auto: [f32; 3], more: &[Pane]) -> Layout {
        let right = tabs(&[Pane::Props, Pane::Library]);
        let right = if more.is_empty() { right } else { split(false, 0.5, right, tabs(more)) };
        let top = split(true, 0.19, tabs(&[Pane::Project, Pane::Effects]), split(true, 0.76, tabs(&[Pane::Viewer]), right));
        Layout { tree: split(false, 0.65, top, tabs(&[Pane::Timeline])), floats: vec![], auto: Some(auto) }
    }
    /// Selama belum diubah pengguna, ukuran panel tetap dalam titik walau jendelanya melebar.
    fn fit(&mut self, s: Vec2) {
        let Some([l, r, t]) = self.auto else { return };
        let l = if l > 0. { l.min(s.x * 0.3) } else { (s.x * 0.19).clamp(215., 300.) };
        let r = if r > 0. { r.min(s.x * 0.3) } else { (s.x * 0.2).clamp(240., 310.) };
        let t = if t > 0. { t.min(s.y * 0.6) } else { (s.y * 0.33).clamp(200., 380.) };
        if let Tree::Split { at, a, .. } = &mut self.tree { *at = 1. - t / s.y.max(1.); if let Tree::Split { at, b, .. } = &mut **a { *at = l / s.x.max(1.); if let Tree::Split { at, .. } = &mut **b { *at = 1. - r / (s.x - l).max(1.) } } }
    }
    pub fn has(&self, p: Pane) -> bool { self.tree.has(p) || self.floats.iter().any(|f| f.panes.contains(&p)) }
    fn take(&mut self, p: Pane) {
        self.auto = None;
        self.floats.iter_mut().for_each(|f| drop_from(&mut f.panes, &mut f.on, p));
        self.floats.retain(|f| !f.panes.is_empty());
        if let Some(t) = std::mem::replace(&mut self.tree, tabs(&[])).without(p) { self.tree = t }
    }
    fn front(&mut self, p: Pane) {
        self.tree.front(p);
        for f in &mut self.floats { if let Some(i) = f.panes.iter().position(|x| *x == p) { f.on = i } }
    }
    fn place(&mut self, p: Pane, to: Pane, z: Zone) {
        if p == to { return }
        self.take(p);
        if !self.tree.place(p, to, z) {
            match self.floats.iter_mut().find(|f| f.panes.contains(&to)) { Some(f) => { f.panes.push(p); f.on = f.panes.len() - 1 } None => self.floats.push(Float::new(p, None)) }
        }
    }
    /// Buka panel di tempat yang wajar: bersama kelompoknya, atau mengambang.
    pub fn open(&mut self, p: Pane, at: Option<[f32; 2]>) {
        if self.has(p) { return self.front(p) }
        if let Some(to) = p.near().iter().find(|x| self.tree.has(**x)).copied() {
            // Menambah tab tidak mengubah ukuran siapa pun.
            self.tree.place(p, to, Zone::Tab);
        } else if p == Pane::Timeline { let t = std::mem::replace(&mut self.tree, tabs(&[])); self.tree = split(false, 0.65, t, tabs(&[p])); self.auto = None }
        else { self.floats.push(Float::new(p, at)) }
    }
    /// Susunan dari berkas bisa kehilangan panel utama atau memuat yang ganda.
    pub fn heal(mut self) -> Layout {
        let mut seen = std::collections::HashSet::new();
        fn go(t: Tree, seen: &mut std::collections::HashSet<Pane>, d: usize) -> Option<Tree> {
            match t {
                Tree::Tabs { mut panes, on } => { panes.retain(|p| seen.insert(*p)); let n = panes.len(); (n > 0).then(|| Tree::Tabs { panes, on: on.min(n - 1) }) }
                Tree::Split { .. } if d > 12 => None,
                Tree::Split { row, at, a, b } => match (go(*a, seen, d + 1), go(*b, seen, d + 1)) { (Some(a), Some(b)) => Some(split(row, if at.is_finite() { at.clamp(0.02, 0.98) } else { 0.5 }, a, b)), (a, b) => a.or(b) },
            }
        }
        let whole = count(&self.tree);
        let t = go(std::mem::replace(&mut self.tree, tabs(&[])), &mut seen, 0);
        for f in &mut self.floats { f.panes.retain(|p| seen.insert(*p)); f.on = f.on.min(f.panes.len().saturating_sub(1)); f.size = f.size.map(|s| if s.is_finite() { s.clamp(120., 4000.) } else { 320. }); f.pos = f.pos.filter(|p| p.iter().all(|v| v.is_finite())) }
        self.floats.retain(|f| !f.panes.is_empty());
        let Some(t) = t.filter(|_| seen.contains(&Pane::Viewer)) else { return Layout::default() };
        self.tree = t;
        if count(&self.tree) != whole { self.auto = None }
        self
    }
}
fn count(t: &Tree) -> usize { match t { Tree::Tabs { panes, .. } => panes.len(), Tree::Split { a, b, .. } => count(a) + count(b) } }
fn drop_from(v: &mut Vec<Pane>, on: &mut usize, p: Pane) { if let Some(i) = v.iter().position(|x| *x == p) { v.remove(i); if *on > i || *on >= v.len() { *on = on.saturating_sub(1) } } }
impl Float { fn new(p: Pane, pos: Option<[f32; 2]>) -> Float { Float { panes: vec![p], on: 0, pos, size: p.size().into(), window: false } } }
impl Tree {
    fn has(&self, p: Pane) -> bool { match self { Tree::Tabs { panes, .. } => panes.contains(&p), Tree::Split { a, b, .. } => a.has(p) || b.has(p) } }
    fn front(&mut self, p: Pane) { match self { Tree::Tabs { panes, on } => if let Some(i) = panes.iter().position(|x| *x == p) { *on = i }, Tree::Split { a, b, .. } => { a.front(p); b.front(p) } } }
    fn without(self, p: Pane) -> Option<Tree> {
        match self {
            Tree::Tabs { mut panes, mut on } => { drop_from(&mut panes, &mut on, p); (!panes.is_empty()).then_some(Tree::Tabs { panes, on }) }
            Tree::Split { row, at, a, b } => match (a.without(p), b.without(p)) { (Some(a), Some(b)) => Some(split(row, at, a, b)), (a, b) => a.or(b) },
        }
    }
    fn place(&mut self, p: Pane, to: Pane, z: Zone) -> bool {
        match self {
            Tree::Tabs { panes, on } => {
                if !panes.contains(&to) { return false }
                if z == Zone::Tab { panes.push(p); *on = panes.len() - 1; return true }
                let old = std::mem::replace(self, tabs(&[]));
                let new = tabs(&[p]);
                // Timeline dan Composition butuh ruang lebih dari panel biasa.
                let k = if p.bare() { 0.5 } else { 0.32 };
                *self = match z { Zone::Left => split(true, k, new, old), Zone::Right => split(true, 1. - k, old, new), Zone::Top => split(false, k, new, old), _ => split(false, 1. - k, old, new) };
                true
            }
            Tree::Split { a, b, .. } => a.place(p, to, z) || b.place(p, to, z),
        }
    }
    fn min(&self) -> Vec2 { match self { Tree::Tabs { panes, .. } => panes.iter().fold(vec2(120., 80.), |m, p| m.max(p.min())), Tree::Split { row, a, b, .. } => { let (a, b) = (a.min(), b.min()); if *row { vec2(a.x + b.x, a.y.max(b.y)) } else { vec2(a.x.max(b.x), a.y + b.y) } } } }
    /// Kotak tiap grup dan tiap pembatas.
    fn walk(&self, r: Rect, path: Path, leafs: &mut Vec<(Rect, Vec<Pane>, usize)>, bars: &mut Vec<(Rect, bool, Path, Rect, [f32; 2])>) {
        match self {
            Tree::Tabs { panes, on } => leafs.push((r, panes.clone(), *on)),
            Tree::Split { row, at, a, b } => {
                let i = if *row { 0 } else { 1 };
                let (len, m, n) = (r.size()[i].max(1.), a.min()[i], b.min()[i]);
                // Jendela yang terlalu kecil membagi kekurangannya sebanding.
                let lim = if m + n < len { [m / len, 1. - n / len] } else { let k = m / (m + n); [k, k] };
                let x = r.min[i] + (len * at.clamp(lim[0], lim[1])).round();
                let (mut ra, mut rb) = (r, r);
                ra.max[i] = x;
                rb.min[i] = x + 1.;
                let bar = if *row { Rect::from_min_max(pos2(x - 3., r.top()), pos2(x + 4., r.bottom())) } else { Rect::from_min_max(pos2(r.left(), x - 3.), pos2(r.right(), x + 4.)) };
                let go = |s: bool| { let mut p = path.clone(); p.push(s); p };
                a.walk(ra, go(false), leafs, bars);
                b.walk(rb, go(true), leafs, bars);
                bars.push((bar, *row, path, r, lim));
            }
        }
    }
    fn set(&mut self, path: &[bool], v: f32) { if let Tree::Split { at, a, b, .. } = self { match path.split_first() { None => *at = v, Some((s, r)) => if *s { b.set(r, v) } else { a.set(r, v) } } } }
}
/// Zona jatuh di dalam sebuah grup: tepi membagi, tengah dan deret tab menumpuk.
fn zone(r: Rect, m: Pos2) -> (Zone, Rect) {
    let (x, y) = ((m.x - r.left()) / r.width().max(1.), (m.y - r.top()) / r.height().max(1.));
    let d = [(x, Zone::Left), (1. - x, Zone::Right), (y, Zone::Top), (1. - y, Zone::Bottom)].into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    if d.0 > 0.25 || m.y < r.top() + 28. { return (Zone::Tab, r) }
    let c = r.center();
    (d.1, match d.1 { Zone::Left => Rect::from_min_max(r.min, pos2(c.x, r.bottom())), Zone::Right => Rect::from_min_max(pos2(c.x, r.top()), r.max), Zone::Top => Rect::from_min_max(r.min, pos2(r.right(), c.y)), _ => Rect::from_min_max(pos2(r.left(), c.y), r.max) })
}
impl Dock {
    pub fn load(l: Option<Layout>) -> Dock { let lay = l.map_or_else(Layout::default, |l| l.heal()); Dock { saved: Some(lay.clone()), lay, drag: None, max: None, leafs: vec![] } }
}

impl App {
    pub fn pane_open(&self, p: Pane) -> bool { self.dock.lay.has(p) }
    pub fn open_pane(&mut self, p: Pane) {
        let a = self.view.area;
        // Panel kecil muncul di tepi gambar, berjajar supaya tidak saling menutupi.
        let n = self.dock.lay.floats.len() as f32;
        let at = (a.width() > 50.).then(|| [(a.right() - p.size().x - 14. - 24. * n).max(a.left()), a.top() + 14. + 28. * n]);
        self.dock.lay.open(p, at);
    }
    pub fn toggle_pane(&mut self, p: Pane) { if self.pane_open(p) { self.dock.lay.take(p) } else { self.open_pane(p) } }
    /// Maksimalkan panel di bawah penunjuk, atau kembalikan.
    pub fn maximize(&mut self, ctx: &egui::Context) {
        if self.full { self.full = false; return }
        let m = ctx.input(|i| i.pointer.hover_pos());
        let p = m.and_then(|m| self.dock.leafs.iter().find(|l| l.0.contains(m))).and_then(|l| l.1.get(l.2).copied());
        self.dock.max = Some(p.unwrap_or(Pane::Viewer));
        self.full = true;
        self.say("Tekan ` atau Esc untuk kembali");
    }
    fn pane_ui(&mut self, p: Pane, ui: &mut Ui) {
        if p.bare() { return if p == Pane::Viewer { self.viewer(ui) } else { self.timeline(ui) } }
        let small = |ui: &mut Ui, f: &mut dyn FnMut(&mut Ui)| { egui::ScrollArea::both().id_salt("isi").auto_shrink([false; 2]).show(ui, |ui| f(ui)); };
        match p {
            Pane::Project => self.project_panel(ui),
            Pane::Effects => self.effect_controls(ui),
            Pane::Props => { egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.props(ui)); }
            Pane::Library => self.library(ui),
            Pane::Essential => self.essential_panel(ui),
            Pane::Preview => small(ui, &mut |ui| self.preview_panel(ui)),
            Pane::Info => small(ui, &mut |ui| self.info_panel(ui)),
            Pane::Character => small(ui, &mut |ui| self.character(ui)),
            Pane::Paragraph => small(ui, &mut |ui| self.paragraph(ui)),
            Pane::Tracker => small(ui, &mut |ui| self.tracker(ui)),
            Pane::Align => small(ui, &mut |ui| if self.sel.is_empty() { ui.label(RichText::new("Pilih layer dulu.").color(MUTED)); } else { self.align(ui) }),
            Pane::Scopes => self.scopes_panel(ui),
            Pane::Audio => self.audio_panel(ui),
            Pane::Paint => small(ui, &mut |ui| self.paint_panel(ui)),
            Pane::Brushes => small(ui, &mut |ui| self.brushes_panel(ui)),
            Pane::Viewer | Pane::Timeline => {}
        }
    }
    /// Satu grup: deret tab lalu isi panel yang aktif.
    fn group(&mut self, ui: &mut Ui, r: Rect, panes: &[Pane], on: usize, float: Option<bool>, out: &mut Vec<Do>) {
        let Some(p) = panes.get(on).copied() else { return };
        ui.painter().rect_filled(r, 0., PANEL);
        let pad = if p.bare() && panes.len() == 1 && float.is_none() { 0. } else { 8. };
        let head = panes.len() > 1 || !p.bare() || float.is_some();
        let mut body = r;
        if head {
            let h = Rect::from_min_size(r.min, vec2(r.width(), 34.));
            body.min.y = h.bottom();
            ui.painter().hline(r.x_range().shrink(8.), h.bottom() - 1., Stroke::new(1f32, LINE));
            let mut t = ui.new_child(UiBuilder::new().id_salt(("tab", panes[0])).max_rect(h.shrink2(vec2(8., 5.))).layout(egui::Layout::left_to_right(egui::Align::Center)));
            t.set_clip_rect(h.intersect(ui.clip_rect()));
            t.spacing_mut().item_spacing.x = 2.;
            // Deret yang sempit memendekkan nama, bukan menyembunyikan tab.
            let font = egui::TextStyle::Button.resolve(ui.style());
            let need: f32 = panes.iter().map(|p| ui.painter().layout_no_wrap(p.name().into(), font.clone(), TEXT).size().x + 18.).sum();
            let room = h.width() - 16. - if float.is_some() { 26. } else { 0. };
            for (i, q) in panes.iter().enumerate() {
                let full = ui.painter().layout_no_wrap(q.name().into(), font.clone(), TEXT).size().x + 18.;
                let w = if need > room { (full * room / need).floor() - 2. } else { full };
                let b = egui::Button::new(RichText::new(q.name()).color(if i == on { EMBER } else { TEXT })).fill(if i == on { t.visuals().selection.bg_fill } else { egui::Color32::TRANSPARENT }).stroke(Stroke::NONE).truncate().sense(Sense::click_and_drag());
                let b = t.add_sized([w, 24.], b);
                self.tab_act(b, *q, float, out);
            }
            if float.is_some() { t.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if p != Pane::Viewer && ui.add(egui::Button::new(ic::X).frame(false)).on_hover_text("Close Panel").clicked() { out.push(Do::Close(p)) }); }
        }
        let inner = Rect::from_min_max(body.min + vec2(pad, if head && !p.bare() { 6. } else if p == Pane::Timeline { 5. } else { 0. }), body.max - vec2(pad, if pad > 0. { 6. } else { 0. }));
        if inner.width() > 20. && inner.height() > 20. {
            // Isi digambar di area tetap supaya tidak pernah mendorong ukuran panel.
            let mut c = ui.new_child(UiBuilder::new().id_salt(("panel", p)).max_rect(inner));
            c.set_clip_rect(inner.expand2(vec2(pad.min(4.), 0.)).intersect(ui.clip_rect()));
            self.pane_ui(p, &mut c);
        }
        if !head {
            // Pegangan kecil di pojok untuk menggeser panel tanpa deret tab.
            let g = Rect::from_min_size(pos2(r.right() - 22., r.top() + 5.), vec2(18., 18.));
            let b = ui.interact(g, Id::new(("grip", p)), Sense::click_and_drag());
            ui.painter().text(g.center(), Align2::CENTER_CENTER, ic::DOTS_SIX, egui::FontId::proportional(15.), if b.hovered() { EMBER } else { MUTED });
            let id = Id::new(("grip-menu", p));
            if b.clicked() { ui.memory_mut(|m| m.toggle_popup(id)) }
            egui::popup_below_widget(ui, id, &b, egui::PopupCloseBehavior::CloseOnClick, |ui| pane_menu(ui, p, float, out));
            self.tab_act(b.on_hover_text(format!("{}: seret untuk memindah, klik untuk pilihan", p.name())), p, float, out);
        }
    }
    fn tab_act(&mut self, b: egui::Response, p: Pane, float: Option<bool>, out: &mut Vec<Do>) {
        if b.clicked() { out.push(Do::On(p)) }
        if b.double_clicked() && !p.bare() { out.push(Do::Max(p)) }
        if b.drag_started() && float != Some(true) { self.dock.drag = Some(p); out.push(Do::On(p)) }
        b.context_menu(|ui| pane_menu(ui, p, float, out));
    }
    pub fn dock_ui(&mut self, ui: &mut Ui) {
        let r = ui.max_rect();
        let mut out = vec![];
        if self.full {
            let p = self.dock.max.filter(|p| self.pane_open(*p)).unwrap_or(Pane::Viewer);
            if p == Pane::Viewer { self.viewer(ui) } else { self.group(ui, r, &[p], 0, None, &mut out) }
            self.dock.drag = None;
        } else {
            self.dock.lay.fit(r.size());
            let (mut leafs, mut bars) = (vec![], vec![]);
            self.dock.lay.tree.walk(r, vec![], &mut leafs, &mut bars);
            ui.painter().rect_filled(r, 0., LINE);
            self.dock.leafs = leafs.clone();
            for (q, panes, on) in &leafs { self.group(ui, *q, panes, *on, None, &mut out) }
            for (b, row, path, all, lim) in bars {
                let i = ui.interact(b, Id::new(("bar", &path)), Sense::drag());
                if i.hovered() || i.dragged() { ui.ctx().set_cursor_icon(if row { CursorIcon::ResizeHorizontal } else { CursorIcon::ResizeVertical }); ui.painter().rect_filled(if row { Rect::from_center_size(b.center(), vec2(2., b.height())) } else { Rect::from_center_size(b.center(), vec2(b.width(), 2.)) }, 0., EMBER); }
                if let (true, Some(m)) = (i.dragged(), i.interact_pointer_pos()) { let v = if row { (m.x - all.left()) / all.width() } else { (m.y - all.top()) / all.height() }; out.push(Do::At(path, v.clamp(lim[0], lim[1]))) }
            }
            self.floats(ui.ctx(), &mut out);
            self.drop_target(ui.ctx(), &mut out);
        }
        for d in out { self.dock_do(d) }
        // Susunan terakhir diingat; ditulis setelah tombol mouse dilepas.
        if !ui.ctx().input(|i| i.pointer.any_down()) && self.test.is_none() && self.dock.saved.as_ref() != Some(&self.dock.lay) {
            // Selama bawaan, ukuran pecahannya hanya mengikuti jendela dan tidak perlu disimpan berulang.
            let quiet = self.dock.lay.auto.is_some() && self.dock.saved.as_ref().is_some_and(|s| s.auto == self.dock.lay.auto && s.floats == self.dock.lay.floats && shape(&s.tree) == shape(&self.dock.lay.tree));
            self.dock.saved = Some(self.dock.lay.clone());
            if !quiet { self.prefs.dock = Some(self.dock.lay.clone()); self.prefs.save() }
        }
    }
    fn floats(&mut self, ctx: &egui::Context, out: &mut Vec<Do>) {
        let mut list = self.dock.lay.floats.clone();
        for f in &mut list {
            let p = f.panes[f.on.min(f.panes.len() - 1)];
            let id = Id::new(("float", f.panes[0]));
            if f.window {
                let vp = egui::ViewportId::from_hash_of(id);
                let b = egui::ViewportBuilder::default().with_title(format!("{} — Bernka Motion", p.name())).with_inner_size(f.size).with_min_inner_size([240., 140.]);
                let (panes, on) = (f.panes.clone(), f.on);
                let done = ctx.show_viewport_immediate(vp, b, |ctx, class| {
                    // Tanpa dukungan banyak jendela, panelnya kembali mengambang di dalam aplikasi.
                    if class == egui::ViewportClass::Embedded { return true }
                    self.shortcuts(ctx);
                    egui::CentralPanel::default().frame(egui::Frame::none().fill(PANEL)).show(ctx, |ui| { let r = ui.max_rect(); self.group(ui, r, &panes, on, Some(true), out) });
                    ctx.input(|i| i.viewport().close_requested())
                });
                if done { f.window = false; f.pos = None; f.size = p.size().into() }
                continue;
            }
            let mut w = egui::Window::new(p.name()).id(id).title_bar(false).resizable(true).min_size([200., 90.]).default_size(f.size).frame(egui::Frame::window(&ctx.style()).inner_margin(3.).fill(PANEL));
            if let Some(at) = f.pos { w = w.default_pos(at) }
            let shown = w.show(ctx, |ui| { let r = ui.available_rect_before_wrap(); let (panes, on) = (f.panes.clone(), f.on); self.group(ui, r, &panes, on, Some(false), out); ui.allocate_rect(r, Sense::hover()); });
            if let Some(s) = shown { f.pos = Some(s.response.rect.min.into()); f.size = (s.response.rect.size() - vec2(6., 6.)).into() }
        }
        // Isi panel bisa membuka panel lain saat digambar.
        for (a, b) in self.dock.lay.floats.iter_mut().zip(list) { if a.panes == b.panes { (a.pos, a.size, a.window) = (b.pos.map(|p| p.map(f32::round)), b.size.map(f32::round), b.window) } }
    }
    fn drop_target(&mut self, ctx: &egui::Context, out: &mut Vec<Do>) {
        let Some(p) = self.dock.drag else { return };
        let (m, down, esc, ctrl) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.any_down(), i.key_pressed(egui::Key::Escape), i.modifiers.command));
        let Some(m) = m else { self.dock.drag = None; return };
        if esc { self.dock.drag = None; return }
        let pt = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, Id::new("dock-drop")));
        let hit = self.dock.leafs.iter().find(|l| l.0.contains(m) && !ctrl).and_then(|l| { let (z, r) = zone(l.0, m); let to = l.1.iter().find(|x| **x != p).copied(); match to { Some(to) => Some((to, z, r)), None => None } });
        let own = self.dock.leafs.iter().any(|l| l.0.contains(m) && l.1 == [p]);
        if let Some((_, z, r)) = &hit { pt.rect(r.shrink(2.), 4., EMBER.gamma_multiply(if *z == Zone::Tab { 0.14 } else { 0.24 }), Stroke::new(2f32, EMBER)); }
        let g = pt.layout_no_wrap(p.name().into(), sans(13.), TEXT);
        let b = Rect::from_min_size(m + vec2(12., 10.), g.size() + vec2(18., 10.));
        pt.rect(b, 5., HOVER, Stroke::new(1f32, EMBER));
        pt.galley(b.min + vec2(9., 5.), g, TEXT);
        ctx.set_cursor_icon(CursorIcon::Grabbing);
        ctx.request_repaint();
        if !down {
            self.dock.drag = None;
            match hit { Some((to, z, _)) => out.push(Do::Drop(p, to, z)), None if own && !ctrl => {} None => out.push(Do::Float(p, Some(m))) }
        }
    }
    fn dock_do(&mut self, d: Do) {
        let l = &mut self.dock.lay;
        match d {
            Do::On(p) => l.front(p),
            Do::Close(p) => l.take(p),
            Do::Float(p, at) => { let a = self.view.area; l.take(p); l.floats.push(Float::new(p, Some(at.map_or([a.left() + 40., a.top() + 30.], |m| [m.x - 40., m.y - 12.])))) }
            Do::Window(p) => { l.take(p); l.floats.push(Float { window: true, size: (p.size() * 1.15).into(), ..Float::new(p, None) }) }
            Do::Dock(p) => {
                // Kembali ke kelompok asalnya; panel tanpa kelompok menempel di bawah Properties.
                l.take(p);
                let t = &l.tree;
                let (to, z) = match p { Pane::Timeline => (Pane::Viewer, Zone::Bottom), Pane::Viewer => (Pane::Timeline, Zone::Top), _ => p.near().iter().chain(&[Pane::Preview, Pane::Info, Pane::Character, Pane::Paragraph, Pane::Align, Pane::Tracker, Pane::Scopes, Pane::Audio, Pane::Paint, Pane::Brushes]).find(|x| t.has(**x)).map(|x| (*x, Zone::Tab)).unwrap_or((if t.has(Pane::Props) { Pane::Props } else { Pane::Viewer }, if t.has(Pane::Props) { Zone::Bottom } else { Zone::Right })) };
                if t.has(to) { l.place(p, to, z) } else { let t = std::mem::replace(&mut l.tree, tabs(&[])); l.tree = split(false, 0.65, t, tabs(&[p])) }
            }
            Do::Drop(p, to, z) => l.place(p, to, z),
            Do::Max(p) => { self.full = !self.full; self.dock.max = Some(p) }
            Do::At(path, v) => { l.auto = None; l.tree.set(&path, v) }
        }
    }
}
fn pane_menu(ui: &mut Ui, p: Pane, float: Option<bool>, out: &mut Vec<Do>) {
    ui.set_min_width(190.);
    (ui.visuals_mut().widgets.inactive.weak_bg_fill, ui.visuals_mut().button_frame) = (egui::Color32::TRANSPARENT, true);
    let mut item = |ui: &mut Ui, n: &str, d: Do| if ui.button(n).clicked() { out.push(d); ui.close_menu() };
    if p != Pane::Viewer { item(ui, "Close Panel", Do::Close(p)) }
    if float.is_none() { item(ui, "Undock Panel", Do::Float(p, None)) } else { item(ui, "Dock Panel", Do::Dock(p)) }
    if float != Some(true) { item(ui, "Move to Separate Window", Do::Window(p)); item(ui, "Maximize Panel", Do::Max(p)) }
}
fn shape(t: &Tree) -> Vec<(Vec<Pane>, usize)> { match t { Tree::Tabs { panes, on } => vec![(panes.clone(), *on)], Tree::Split { a, b, .. } => { let mut v = shape(a); v.extend(shape(b)); v } } }

#[cfg(test)]
mod tests {
    use super::*;
    fn all(l: &Layout) -> usize { count(&l.tree) + l.floats.iter().map(|f| f.panes.len()).sum::<usize>() }
    #[test]
    fn panel_pindah_tanpa_hilang_atau_ganda() {
        let mut l = Layout::default();
        let n = all(&l);
        let z = [Zone::Tab, Zone::Left, Zone::Right, Zone::Top, Zone::Bottom];
        // Pindahkan semua panel ke semua tempat berulang kali.
        for i in 0..400usize {
            let have: Vec<Pane> = Pane::ALL.into_iter().filter(|p| l.has(*p)).collect();
            let (p, to) = (have[i * 7 % have.len()], have[i * 3 % have.len()]);
            match i % 9 { 7 => { l.take(p); l.floats.push(Float::new(p, None)) } 8 => l.front(p), _ => l.place(p, to, z[i % 5]) }
            assert_eq!(all(&l), n, "langkah {i}: {l:?}");
            let (mut a, mut b) = (vec![], vec![]);
            l.tree.walk(Rect::from_min_size(Pos2::ZERO, vec2(1600., 900.)), vec![], &mut a, &mut b);
            assert!(count(&l.tree) == 0 || a.iter().all(|x| x.0.width() >= 1. && x.0.height() >= 1. && x.2 < x.1.len()), "{a:?}");
        }
        let s = serde_json::to_string(&l).unwrap();
        let back: Layout = serde_json::from_str(&s).unwrap();
        assert_eq!(back, l);
    }
    #[test]
    fn susunan_rusak_dipulihkan() {
        let l = Layout { tree: split(true, f32::NAN, tabs(&[Pane::Viewer, Pane::Viewer]), tabs(&[])), floats: vec![Float { panes: vec![Pane::Info, Pane::Viewer], on: 9, pos: None, size: [f32::NAN; 2], window: false }], auto: None }.heal();
        assert!(all(&l) == 2 && l.floats[0].on == 0 && l.floats[0].size == [320.; 2]);
        assert_eq!(Layout { tree: tabs(&[Pane::Info]), floats: vec![], auto: None }.heal(), Layout::default());
        let mut d = Layout::default();
        d.open(Pane::Essential, None);
        d.open(Pane::Preview, None);
        assert!(d.auto.is_some() && d.floats.len() == 1 && d.tree.has(Pane::Essential));
        d.take(Pane::Timeline);
        d.open(Pane::Timeline, None);
        assert!(d.tree.has(Pane::Timeline));
    }
    #[test]
    fn zona_jatuh() {
        let r = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
        for (m, z) in [((200., 200.), Zone::Tab), ((10., 200.), Zone::Left), ((390., 200.), Zone::Right), ((200., 390.), Zone::Bottom), ((200., 60.), Zone::Top), ((200., 10.), Zone::Tab)] { assert_eq!(zone(r, pos2(m.0, m.1)).0, z) }
    }
}
