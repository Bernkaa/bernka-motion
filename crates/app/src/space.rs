//! Ruang kerja yang bisa disimpan, pintasan yang bisa diubah, proxy, Auto-trace, dan pengaturan layer tambahan.
use crate::cmds::{Cmd, ALIAS, ALL};
use crate::dock::{Dock, Layout, Pane};
use crate::state::*;
use crate::theme::*;
use crate::typo::Wins;
use bm_core::*;
use eframe::egui::{self, Key, KeyboardShortcut as Sc, Modifiers, RichText, Ui};
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};
use std::sync::RwLock;

// ---------- Ruang kerja ----------
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Space {
    pub name: String,
    pub left: f32,
    pub right: f32,
    pub timeline: f32,
    /// Lebar kolom layer di timeline.
    pub names: f32,
    pub effects: bool,
    pub library: bool,
    pub ess: bool,
    pub preview: bool,
    pub info: bool,
    pub layout: usize,
    pub wins: Wins,
    pub dock: Option<Layout>,
    /// Panel tambahan di bawah Properties.
    pub more: Vec<Pane>,
}
impl Default for Space {
    fn default() -> Self { Space { name: "Default".into(), left: 0., right: 0., timeline: 0., names: 560., effects: false, library: false, ess: false, preview: false, info: false, layout: 0, wins: Wins::default(), dock: None, more: vec![] } }
}
/// Susunan bawaan; ukuran 0 = ukuran bawaan panelnya.
pub fn builtin() -> Vec<Space> {
    let d = Space::default;
    let w = Wins::default;
    vec![
        d(),
        Space { name: "Animation".into(), timeline: 420., preview: true, ..d() },
        Space { name: "Effects".into(), effects: true, library: true, left: 330., right: 330., ..d() },
        Space { name: "Text".into(), timeline: 240., wins: Wins { character: true, paragraph: true, ..w() }, ..d() },
        Space { name: "Motion Tracking".into(), wins: Wins { tracker: true, ..w() }, info: true, ..d() },
        Space { name: "3D".into(), layout: 3, timeline: 240., ..d() },
        Space { name: "Color".into(), more: vec![Pane::Scopes], right: 360., ..d() },
        Space { name: "Essential Graphics".into(), ess: true, right: 340., ..d() },
        Space { name: "Audio".into(), more: vec![Pane::Audio], timeline: 380., ..d() },
        Space { name: "Paint".into(), more: vec![Pane::Paint, Pane::Brushes], right: 330., ..d() },
        Space { name: "Small Screen".into(), left: 205., right: 235., timeline: 200., names: 430., ..d() },
    ]
}
impl Space {
    /// Susunan panel; ruang kerja dari versi lama dibangun dari ukurannya.
    fn layout(&self) -> Layout {
        if let Some(l) = &self.dock { return l.clone().heal() }
        let mut more = self.more.clone();
        for (on, p) in [(self.preview, Pane::Preview), (self.wins.character, Pane::Character), (self.wins.paragraph, Pane::Paragraph), (self.wins.tracker, Pane::Tracker), (self.info, Pane::Info), (self.wins.align, Pane::Align)] { if on { more.push(p) } }
        let mut l = Layout::new([self.left, self.right, self.timeline], &more);
        if self.effects { l.open(Pane::Effects, None) }
        if self.library { l.open(Pane::Library, None) }
        if self.ess { l.open(Pane::Essential, None) }
        l
    }
}
impl App {
    fn space_now(&self, name: &str) -> Space {
        Space { name: name.into(), names: self.tl.left, layout: self.view.layout, dock: Some(self.dock.lay.clone()), ..Space::default() }
    }
    pub fn space_use(&mut self, s: &Space) {
        self.dock = Dock::load(Some(s.layout()));
        self.prefs.dock = Some(self.dock.lay.clone());
        self.tl.left = s.names;
        (self.show_queue, self.full) = (false, false);
        if self.comp.is_some() && self.view.layout != s.layout { self.set_layout(s.layout) }
        self.prefs.space = s.name.clone();
        self.prefs.save();
    }
    pub fn spaces(&self) -> Vec<Space> {
        // Perubahan pengguna pada susunan bawaan menggantikan yang bawaan.
        let mut v: Vec<Space> = builtin().into_iter().map(|b| self.prefs.spaces.iter().find(|s| s.name == b.name).cloned().unwrap_or(b)).collect();
        v.extend(self.prefs.spaces.iter().filter(|s| !builtin().iter().any(|b| b.name == s.name)).cloned());
        v
    }
    pub fn space_save(&mut self, name: &str) {
        let s = self.space_now(name);
        self.prefs.spaces.retain(|x| x.name != name);
        self.prefs.spaces.push(s);
        self.prefs.space = name.into();
        self.prefs.save();
        self.say(format!("Ruang kerja \"{name}\" disimpan"));
    }
    pub fn space_menu(&mut self, ui: &mut Ui) {
        ui.separator();
        let (mut go, mut del) = (None, None);
        for s in self.spaces() {
            ui.horizontal(|ui| {
                let on = self.prefs.space == s.name;
                if ui.button(if on { format!("{}  {}", ic::CHECK, s.name) } else { s.name.clone() }).clicked() { go = Some(s.clone()) }
                if self.prefs.spaces.iter().any(|x| x.name == s.name) && ui.small_button(ic::X).on_hover_text("Hapus simpanan ini").clicked() { del = Some(s.name.clone()) }
            });
        }
        if let Some(s) = go { self.space_use(&s); ui.close_menu() }
        if let Some(n) = del { self.prefs.spaces.retain(|s| s.name != n); if self.prefs.space == n { self.prefs.space = "Default".into() } self.prefs.save() }
    }
    pub fn space_reset(&mut self) {
        let n = self.prefs.space.clone();
        let s = self.spaces().into_iter().find(|s| s.name == n).unwrap_or_default();
        self.space_use(&s);
    }
}

// ---------- Pintasan ----------
/// Pintasan yang diubah pengguna; `None` = dikosongkan.
static OWN: RwLock<Vec<(Cmd, Option<Sc>)>> = RwLock::new(vec![]);
/// Bentuk tersimpan: nama perintah dan tombolnya, misalnya ("Save", "Ctrl+Shift+S").
pub type Saved = Vec<(String, Option<String>)>;
pub fn write_sc(s: &Sc) -> String {
    let m = s.modifiers;
    format!("{}{}{}{}", if m.command || m.ctrl { "Ctrl+" } else { "" }, if m.alt { "Alt+" } else { "" }, if m.shift { "Shift+" } else { "" }, s.logical_key.name())
}
pub fn read_sc(s: &str) -> Option<Sc> {
    let mut m = Modifiers::NONE;
    let mut key = None;
    for p in s.split('+') { match p { "Ctrl" => m = m | Modifiers::COMMAND, "Alt" => m = m | Modifiers::ALT, "Shift" => m = m | Modifiers::SHIFT, k => key = Key::from_name(k) } }
    Some(Sc::new(m, key?))
}
pub fn load_keys(v: &Saved) {
    *OWN.write().unwrap() = v.iter().filter_map(|(c, s)| { let c = ALL.iter().find(|x| format!("{:?}", x.0) == *c)?.0; match s { None => Some((c, None)), Some(s) => Some((c, Some(read_sc(s)?))) } }).collect();
}
/// Pintasan yang berlaku untuk perintah ini.
pub fn sc_of(c: Cmd) -> Option<Sc> {
    if let Some(o) = OWN.read().unwrap().iter().find(|o| o.0 == c) { return o.1 }
    ALL.iter().find(|x| x.0 == c)?.3
}
fn fits(s: &Sc, key: Key, phys: Option<Key>, m: Modifiers) -> bool {
    (key == s.logical_key || phys == Some(s.logical_key)) && m.matches_exact(s.modifiers)
}
/// Perintah untuk ketukan ini.
pub fn find(key: Key, phys: Option<Key>, m: Modifiers) -> Option<Cmd> {
    if let Some(c) = ALL.iter().find(|x| sc_of(x.0).is_some_and(|s| fits(&s, key, phys, m))) { return Some(c.0) }
    ALIAS.iter().find(|x| fits(&x.1, key, phys, m)).map(|x| x.0)
}
pub struct KeyEdit { pub q: String, pub rec: Option<Cmd>, pub note: String }
impl App {
    pub fn keys_dialog(&mut self, ui: &mut Ui, e: &mut KeyEdit) {
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut e.q).hint_text("Cari perintah").desired_width(240.));
            if ui.add_enabled(!self.prefs.keys.is_empty(), egui::Button::new("Reset All")).clicked() { self.prefs.keys.clear(); load_keys(&vec![]); self.prefs.save(); e.note = "Semua pintasan kembali ke bawaan".into() }
        });
        ui.label(RichText::new(if let Some(c) = e.rec { format!("Tekan tombol baru untuk \"{}\". Esc batal, Delete mengosongkan.", crate::cmds::name(c)) } else if e.note.is_empty() { "Klik pintasan untuk menggantinya.".into() } else { e.note.clone() }).color(if e.rec.is_some() { EMBER } else { MUTED }));
        if let Some(c) = e.rec {
            let hit = ui.input_mut(|i| { let mut h = None; i.events.retain(|ev| match ev { egui::Event::Key { key, pressed: true, modifiers, .. } => { h = Some((*key, *modifiers)); false } _ => true }); h });
            if let Some((k, m)) = hit {
                e.rec = None;
                let new = match k { Key::Escape => None, Key::Delete | Key::Backspace if m.is_none() => Some(None), _ => Some(Some(Sc::new(Modifiers { alt: m.alt, shift: m.shift, command: m.command || m.ctrl, ctrl: false, mac_cmd: false }, k))) };
                if let Some(s) = new {
                    // Perintah lain yang memakai tombol itu dikosongkan supaya tidak bentrok.
                    let other = s.and_then(|s| ALL.iter().find(|x| x.0 != c && sc_of(x.0) == Some(s)).map(|x| x.0));
                    let mut set = |c: Cmd, s: Option<Sc>| { let n = format!("{c:?}"); self.prefs.keys.retain(|x| x.0 != n); self.prefs.keys.push((n, s.as_ref().map(write_sc))) };
                    if let Some(o) = other { set(o, None) }
                    set(c, s);
                    load_keys(&self.prefs.keys);
                    self.prefs.save();
                    e.note = match other { Some(o) => format!("Tersimpan. \"{}\" sekarang tanpa pintasan.", crate::cmds::name(o)), None => "Tersimpan".into() };
                }
            }
        }
        let q = e.q.to_lowercase();
        egui::ScrollArea::vertical().max_height(440.).auto_shrink([false, true]).show(ui, |ui| for m in crate::cmds::MENUS.iter().filter(|m| **m != "Effect").chain(&["Tools"]) {
            let list: Vec<_> = ALL.iter().filter(|c| c.1.split('>').next() == Some(*m) && (q.is_empty() && (sc_of(c.0).is_some() || c.3.is_some()) || !q.is_empty() && c.2.to_lowercase().contains(&q))).collect();
            if list.is_empty() { continue }
            ui.add_space(6.);
            ui.label(RichText::new(*m).strong());
            egui::Grid::new(*m).num_columns(2).min_col_width(250.).show(ui, |ui| for c in list {
                ui.label(match c.1.split_once('>') { Some((_, s)) => format!("{s} > {}", c.2), None => c.2.to_string() });
                let t = crate::cmds::shortcut(c.0, ui.ctx());
                let own = self.prefs.keys.iter().any(|k| k.0 == format!("{:?}", c.0));
                if ui.add(egui::Button::new(RichText::new(if e.rec == Some(c.0) { "...".into() } else if t.is_empty() { "-".to_string() } else { t }).font(mono(12.)).color(if own { EMBER } else { MUTED })).frame(false)).clicked() { e.rec = Some(c.0); e.note.clear() }
                ui.end_row();
            });
        });
    }

    // ---------- Proxy ----------
    fn proxy_target(&self) -> Option<(u64, Footage)> {
        let i = self.items.iter().copied().find(|i| self.proj.footage(*i).is_some()).or_else(|| self.sel.iter().filter_map(|i| self.layer(*i)).find_map(|l| match l.kind { LayerKind::Item(i) if self.proj.footage(i).is_some() => Some(i), _ => None }))?;
        self.proj.footage(i).filter(|f| f.kind == FootageKind::Video).map(|f| (i, f.clone()))
    }
    pub fn proxy_ready(&self, set: bool) -> bool { self.proxy_target().is_some_and(|f| !set || f.1.proxy.is_some()) }
    pub fn proxy_on(&self) -> bool { self.proxy_target().is_some_and(|f| matches!(f.1.proxy, Some((_, true)))) }
    fn proxy_put(&mut self, label: &str, id: u64, v: Option<(String, bool)>) {
        self.edit(label, false, |p| if let Some(i) = p.item_mut(id) { if let ItemKind::Footage(f) = &mut i.kind { f.proxy = v } });
        self.engine.clear();
        self.stale();
    }
    pub fn proxy_make(&mut self) {
        let Some((id, f)) = self.proxy_target() else { return self.err("Pilih satu footage video dulu") };
        let src = std::path::PathBuf::from(&f.path);
        let out = src.with_file_name(format!("{}_proxy.mp4", src.file_stem().unwrap_or_default().to_string_lossy()));
        // Folder sumber bisa saja tidak boleh ditulisi.
        let free = |o: std::path::PathBuf| { let s = o.file_stem().unwrap_or_default().to_string_lossy().into_owned(); let mut q = o.clone(); let mut n = 2; while q.exists() { q = o.with_file_name(format!("{s}_{n}.mp4")); n += 1 } q };
        let out = if std::fs::OpenOptions::new().create(true).append(true).open(out.with_extension("coba")).is_ok() { let _ = std::fs::remove_file(out.with_extension("coba")); out } else { config_dir().join("proxy").join(out.file_name().unwrap_or_default()) };
        // Proxy lama bisa sedang dibaca; Windows tidak mengizinkannya ditimpa.
        let out = free(out);
        if let Some(d) = out.parent() { let _ = std::fs::create_dir_all(d); }
        let (w, fps, dur) = (f.w, f.fps / f.rate, f.dur * f.rate / f.loops.max(1) as f64);
        self.work("Creating Proxy", move |_, _, tick| {
            bm_media::ffmpeg::make_proxy(&src, &out, w, fps, &|t| tick((t * 100.) as usize, (dur * 100.).max(1.) as usize))?;
            Ok(out.to_string_lossy().into_owned())
        }, move |a, p| { a.proxy_put("Create Proxy", id, Some((p, true))); a.say("Proxy dipakai selama bekerja. Render akhir tetap memakai video aslinya.") });
    }
    pub fn proxy_file(&mut self) {
        let Some((id, _)) = self.proxy_target() else { return };
        if let Some(f) = rfd::FileDialog::new().add_filter("Video", bm_media::VIDEO_EXT).pick_file() { self.proxy_put("Set Proxy", id, Some((f.to_string_lossy().into_owned(), true))) }
    }
    pub fn proxy_toggle(&mut self, remove: bool) {
        let Some((id, f)) = self.proxy_target() else { return };
        let Some((p, on)) = f.proxy else { return };
        self.proxy_put(if remove { "Remove Proxy" } else { "Use Proxy" }, id, (!remove).then_some((p, !on)));
    }

    // ---------- Auto-trace ----------
    #[allow(clippy::too_many_arguments)]
    pub fn auto_trace(&mut self, o: Trace) {
        let (Some(cid), Some(l)) = (self.comp, self.one().filter(|l| l.is_visual() && !l.lock)) else { return self.err("Pilih satu layer dulu") };
        let (lid, t) = (l.id, self.time);
        self.work("Auto-trace", move |p, e, tick| {
            let c = p.comp(cid).ok_or("Komposisi tidak ditemukan")?;
            let l = c.layer(lid).ok_or("Layer tidak ditemukan")?;
            let r = bm_render::Renderer::new(p, &e.media, &e.content);
            let fs: Vec<f64> = if o.work { (c.frame_of(c.work.0 + 0.5 / c.fps)..c.frame_of(c.work.1 - 0.5 / c.fps) + 1).map(|f| c.time_of(f)).filter(|t| l.active(*t)).collect() } else { vec![t] };
            let mut out: Vec<(f64, Vec<BPath>)> = vec![];
            for (i, t) in fs.iter().enumerate() {
                if !tick(i, fs.len()) { return Err("Dibatalkan".into()) }
                let Some(b) = r.layer_content(c, l, *t, 1., 0, None) else { continue };
                out.push((l.local(*t), bm_render::trace(&b, o.channel, o.thresh as f32 / 100., o.invert, o.blur as f32, o.tol, o.area)));
            }
            Ok(out)
        }, move |a, v| {
            let n = v.iter().map(|x| x.1.len()).max().unwrap_or(0).min(24);
            if n == 0 { return a.err("Tidak ada bentuk yang terbaca. Ubah Threshold atau kanalnya.") }
            a.edit_layers("Auto-trace", false, &[lid], |l| if let Some(m) = l.root.child_mut("masks") {
                for k in 0..n {
                    let mut g = new_group("mask", [1., 1.]);
                    g.name = format!("Trace {}", k + 1);
                    if let Some(p) = g.prop_mut("path") {
                        let none = BPath { pts: vec![BPt::corner(-1e4, -1e4), BPt::corner(-1e4 + 1., -1e4), BPt::corner(-1e4, -1e4 + 1.)], closed: true };
                        let of = |x: &Vec<BPath>| Value::Path(x.get(k).cloned().unwrap_or_else(|| none.clone()));
                        if v.len() == 1 { p.value = of(&v[0].1) } else { p.keys = v.iter().map(|(t, x)| { let mut q = bm_core::Key::new(*t, of(x)); q.interp = Interp::Hold; q }).collect() }
                    }
                    m.items.push(Node::Group(g));
                }
            });
            a.tl.open.insert(lid);
            a.say_undo(format!("{n} mask dibuat dari {} frame", v.len()));
        });
    }
    /// Tuang marker komposisi sumber ke layer terpilih.
    pub fn markers_from_source(&mut self) {
        let (p, ids) = (self.proj.clone(), self.sel.clone());
        let mut n = 0;
        self.edit_layers("Update Markers From Source", false, &ids, |l| if let LayerKind::Item(i) = l.kind { if let Some(c) = p.comp(i) { l.markers = c.markers.clone(); n += 1 } });
        if n == 0 { self.err("Hanya layer komposisi yang punya marker sumber") } else { self.say("Marker layer disamakan dengan komposisi sumbernya") }
    }
    /// Nilai untuk layer terpilih lain saat satu properti diubah: bertambah sama banyak, atau sebanding dengan Ctrl.
    pub fn set_many(&mut self, layer: u64, prop: u64, v: Value) {
        let Some((kind, key, old)) = self.layer(layer).and_then(|l| { let (g, p) = l.root.find_prop(prop)?; Some((g.kind.clone(), p.key.clone(), p.at(l.local(self.time)))) }) else { return };
        let (t, ids, ratio) = (self.time, self.sel.clone(), self.ctrl);
        let (a, b) = (old.comps(), v.comps());
        self.edit_layers("Change Value", true, &ids, |l| {
            let lt = l.local(t);
            if l.id == layer { if let Some(p) = l.root.find_prop_mut(prop) { p.set(lt, v.clone()) } return }
            let mut uid = None;
            l.root.visit(&mut |g, p| if uid.is_none() && g.kind == kind && p.key == key { uid = Some(p.uid) });
            let Some(p) = uid.and_then(|u| l.root.find_prop_mut(u)) else { return };
            let c = p.at(lt).comps();
            if c.len() != a.len() || a.is_empty() || matches!(v, Value::Color(_)) { return p.set(lt, v.clone()) }
            let n: Vec<f64> = (0..c.len()).map(|i| if ratio && a[i].abs() > 1e-9 { c[i] * b[i] / a[i] } else { c[i] + b[i] - a[i] }).collect();
            let q = p.value.with_comps(&n);
            p.set(lt, q);
        });
    }
    /// Gambar ringan selama menyeret (Fast Previews > Adaptive Resolution).
    pub fn adapt(&mut self) {
        let hands = self.view.busy() || self.scrub.is_some();
        if self.view.fast != 1 || !hands || self.playing { self.adapted = false } else if !self.adapted { self.adapted = self.engine.ms.load(std::sync::atomic::Ordering::Relaxed) > 45 }
    }
}
#[derive(Clone)]
pub struct Trace { pub channel: usize, pub thresh: f64, pub invert: bool, pub blur: f64, pub tol: f64, pub area: f64, pub work: bool }
impl Default for Trace { fn default() -> Self { Trace { channel: 1, thresh: 50., invert: false, blur: 0., tol: 1., area: 64., work: false } } }
/// Tampilan ringan: 2 tanpa motion blur, depth of field, dan cahaya; 3 hanya kerangka.
pub fn lighten(c: &mut Comp, fast: usize) {
    c.motion_blur = false;
    for l in &mut c.layers {
        if fast == 3 { l.quality = 2; continue }
        if l.kind == LayerKind::Light { l.visible = false }
        if let Some(p) = l.root.child_mut("camera").and_then(|g| g.prop_mut("dof")) { p.keys.clear(); p.value = Value::Num(0.) }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pintasan_tersimpan_dan_terbaca() {
        for s in [Sc::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::S), Sc::new(Modifiers::NONE, Key::F9), Sc::new(Modifiers::ALT, Key::OpenBracket), Sc::new(Modifiers::COMMAND, Key::Semicolon), Sc::new(Modifiers::NONE, Key::Space)] { assert_eq!(read_sc(&write_sc(&s)), Some(s), "{}", write_sc(&s)) }
        load_keys(&vec![("Save".into(), Some("Ctrl+Alt+F8".into())), ("Undo".into(), None)]);
        assert_eq!(find(Key::F8, None, Modifiers { ctrl: true, alt: true, command: true, ..Default::default() }), Some(Cmd::Save));
        assert!(sc_of(Cmd::Undo).is_none());
        load_keys(&vec![]);
        assert!(sc_of(Cmd::Undo).is_some());
    }
}
