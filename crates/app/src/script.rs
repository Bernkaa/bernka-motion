//! File > Scripts: menjalankan skrip gaya After Effects, menggambar jendelanya, dan menyunting skrip.
use crate::dialogs::{primary, window};
use crate::state::*;
use crate::theme::*;
use bm_core::expr::script::{self, Act, Event, Io, Out, Ui as W};
use bm_core::*;
use eframe::egui::{self, vec2, RichText, Ui};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc};

pub const SAMPLES: &[(&str, &str)] = &[
    ("Ease Panel", include_str!("../scripts/Ease Panel.jsx")),
    ("Grid Duplicate", include_str!("../scripts/Grid Duplicate.jsx")),
    ("Rename Layers", include_str!("../scripts/Rename Layers.jsx")),
    ("Stagger Layers", include_str!("../scripts/Stagger Layers.jsx")),
];
/// Permintaan dari thread skrip kepada aplikasi.
enum Ask {
    Alert(String, mpsc::Sender<()>),
    Confirm(String, mpsc::Sender<bool>),
    Prompt(String, String, mpsc::Sender<Option<String>>),
    Pick(bool, String, mpsc::Sender<Option<String>>),
    Show(W, Box<Out>, mpsc::Sender<Option<Event>>),
    Log(String),
    Done(Box<Out>, Result<String, String>),
}
pub struct Running {
    id: u64,
    name: String,
    rx: mpsc::Receiver<Ask>,
    stop: Arc<AtomicBool>,
    now: Option<Ask>,
    /// Proyek yang terakhir diketahui skrip; berbeda berarti pengguna mengubahnya.
    seen: Arc<Project>,
    since: std::time::Instant,
}
#[derive(Default)]
pub struct Editor { pub open: bool, pub src: String, pub file: Option<PathBuf>, pub log: Vec<String> }

struct Link { tx: mpsc::Sender<Ask>, ctx: egui::Context, write: bool }
impl Link {
    fn ask<T>(&self, f: impl FnOnce(mpsc::Sender<T>) -> Ask) -> Option<T> {
        let (tx, rx) = mpsc::channel();
        self.tx.send(f(tx)).ok()?;
        self.ctx.request_repaint();
        rx.recv().ok()
    }
}
impl Io for Link {
    fn alert(&self, t: &str) { self.ask(|s| Ask::Alert(t.into(), s)); }
    fn confirm(&self, t: &str) -> bool { self.ask(|s| Ask::Confirm(t.into(), s)).unwrap_or(false) }
    fn prompt(&self, t: &str, v: &str) -> Option<String> { self.ask(|s| Ask::Prompt(t.into(), v.into(), s)).flatten() }
    fn pick(&self, save: bool, t: &str) -> Option<String> { self.ask(|s| Ask::Pick(save, t.into(), s)).flatten() }
    fn log(&self, t: &str) { let _ = self.tx.send(Ask::Log(t.into())); self.ctx.request_repaint(); }
    fn show(&self, w: &W, o: &Out) -> Option<Event> { self.ask(|s| Ask::Show(w.clone(), Box::new(o.clone()), s)).flatten() }
    fn may_write(&self) -> bool { self.write }
    fn import(&self, p: &mut Project, path: &str) -> Result<u64, String> {
        let f = Path::new(path);
        let n = f.file_name().and_then(|n| n.to_str()).unwrap_or("Footage");
        if bm_media::is_scene(f) {
            let s = bm_media::scene(f).map_err(|e| format!("{n}: {e}"))?;
            let root = s.root;
            p.items.extend(s.items.into_iter().map(|(id, name, kind, folder)| Arc::new(Item { id, name, folder, kind, label: 0, note: String::new() })));
            return Ok(root);
        }
        let x = bm_media::probe(f).map_err(|e| format!("{n}: {e}"))?;
        Ok(p.add(n, ItemKind::Footage(x), None))
    }
}
pub fn folder() -> PathBuf { config_dir().join("Scripts") }
pub fn open_folder() { let _ = std::fs::create_dir_all(folder()); reveal(&folder()) }
fn is_script(p: &Path) -> bool { p.extension().and_then(|e| e.to_str()).is_some_and(|e| ["jsx", "js"].iter().any(|x| e.eq_ignore_ascii_case(x))) }
/// Skrip yang dipasang pengguna, urut nama.
pub fn installed() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(folder()).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_script(p)).collect();
    v.sort();
    v
}
fn read(p: &Path) -> Result<String, String> {
    let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("Skrip").to_string();
    if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jsxbin")) { return Err(format!("{n}: skrip .jsxbin terkunci oleh pembuatnya dan hanya bisa dijalankan After Effects")) }
    if std::fs::metadata(p).map_err(|e| format!("{n}: {e}"))?.len() > 16 << 20 { return Err(format!("{n}: skrip terlalu besar")) }
    let b = std::fs::read(p).map_err(|e| format!("{n}: {e}"))?;
    let s = match b.as_slice() {
        [0xff, 0xfe, r @ ..] => String::from_utf16_lossy(&r.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        b => String::from_utf8_lossy(b).into_owned(),
    };
    if s.trim_start_matches('\u{feff}').starts_with("@JSXBIN@") { return Err(format!("{n}: isi skrip ini terkunci (JSXBIN) dan hanya bisa dijalankan After Effects")) }
    Ok(s)
}

impl App {
    fn script_state(&self) -> Out {
        let mut keys: Vec<(u64, u64, usize)> = self.keys.iter().filter_map(|k| { let (_, p) = self.layer(k.layer)?.root.find_prop(k.prop)?; Some((k.layer, k.prop, p.keys.iter().position(|x| us(x.t) == k.t)?)) }).collect();
        keys.sort();
        Out { proj: (*self.proj).clone(), comp: self.comp, layers: self.cur().map_or(vec![], |c| c.layers.iter().map(|l| l.id).filter(|i| self.sel.contains(i)).collect()), prop: self.prop, keys, items: self.items.clone(), time: self.time, queue: vec![], label: String::new() }
    }
    pub fn script_run(&mut self, ctx: &egui::Context, name: &str, src: String) {
        if let Some(r) = self.script.take() {
            // Panel skrip lain ditutup dulu; skrip yang masih bekerja tidak diganggu.
            if r.now.is_none() { self.script = Some(r); return self.err("Tunggu skrip yang sedang berjalan selesai") }
            r.stop.store(true, Relaxed);
        }
        self.playing = false;
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let (link, st, s2, n) = (Link { tx, ctx: ctx.clone(), write: self.prefs.more.script_write }, self.script_state(), stop.clone(), name.to_string());
        self.gesture += 1;
        self.script = Some(Running { id: self.gesture, name: name.into(), rx, stop, now: None, seen: self.proj.clone(), since: std::time::Instant::now() });
        let names = bm_media::aep::script_names();
        let r = std::thread::Builder::new().name("script".into()).stack_size(256 << 20).spawn(move || {
            let back = st.clone();
            let (o, r) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| script::run(&src, &n, st, &names, &link, &s2))).unwrap_or_else(|_| (back, Err("Skrip ini berhenti karena galat tak terduga. Proyek tetap aman.".into())));
            let _ = link.tx.send(Ask::Done(Box::new(o), r));
            link.ctx.request_repaint();
        });
        if r.is_err() { self.script = None; self.err("Memori tidak cukup untuk menjalankan skrip") }
    }
    pub fn script_file(&mut self, ctx: &egui::Context, p: &Path) {
        let n = p.file_stem().and_then(|n| n.to_str()).unwrap_or("Script").to_string();
        match read(p) { Ok(s) => self.script_run(ctx, &n, s), Err(e) => self.err(e) }
    }
    pub fn script_install(&mut self) {
        let Some(f) = rfd::FileDialog::new().add_filter("Script", &["jsx", "js"]).pick_file() else { return };
        if let Err(e) = read(&f) { return self.err(e) }
        let to = folder().join(f.file_name().unwrap_or_default());
        let r = std::fs::create_dir_all(folder()).and_then(|_| std::fs::copy(&f, &to));
        match r { Ok(_) => self.say(format!("{} terpasang. Jalankan dari File > Scripts.", to.file_stem().unwrap_or_default().to_string_lossy())), Err(e) => self.err(format!("Skrip gagal dipasang: {e}")) }
    }
    pub fn script_menu(&mut self, ui: &mut Ui) {
        let list = installed();
        ui.separator();
        for p in &list { if ui.button(p.file_stem().unwrap_or_default().to_string_lossy()).clicked() { self.script_file(ui.ctx(), p); ui.close_menu() } }
        if !list.is_empty() { ui.separator(); }
        for (n, s) in SAMPLES { if ui.button(*n).clicked() { self.script_run(ui.ctx(), n, s.to_string()); ui.close_menu() } }
    }
    /// Terapkan hasil skrip; semuanya dalam satu dialog menjadi satu langkah Undo.
    fn script_apply(&mut self, o: Out, id: u64, step: Option<u64>) {
        let label = if o.label.trim().is_empty() { "Run Script".to_string() } else { o.label.clone() };
        let same = o.proj.color == self.proj.color && o.proj.items.len() == self.proj.items.len() && o.proj.items.iter().zip(&self.proj.items).all(|(a, b)| Arc::ptr_eq(a, b) || a == b);
        if !same {
            let mut n = o.proj;
            bm_core::essential::sync(Some(&self.proj), &mut n);
            self.hist.record(&label, &self.proj, Some(format!("script{id}-{}", step.unwrap_or(0))));
            self.set_proj(Arc::new(n));
        }
        if let Some(c) = o.comp.filter(|c| self.proj.comp(*c).is_some()) { if self.comp != Some(c) { self.open_comp(c) } }
        if self.comp.is_some() && self.comp == o.comp {
            let sel: Vec<u64> = o.layers.into_iter().filter(|i| self.layer(*i).is_some()).collect();
            if sel.len() != self.sel.len() || sel.iter().any(|i| !self.sel.contains(i)) { self.sel = sel; self.keys.clear() }
            if (o.time - self.time).abs() > 1e-9 { self.time = o.time.clamp(0., self.cur().map_or(0., |c| c.dur)) }
        }
        for (c, f) in o.queue {
            let was = self.comp;
            let n = self.jobs.len();
            self.comp = Some(c);
            self.queue();
            self.comp = was;
            // Jenis berkas mengikuti Output Module; nama dan foldernya dari skrip.
            if let (Some(f), true) = (f, self.jobs.len() > n) { if let Some(j) = self.jobs.last_mut() { let e = j.set.out.extension().map(|e| e.to_os_string()).unwrap_or_default(); j.set.out = PathBuf::from(f).with_extension(e) } }
        }
    }
    /// Skrip sedang bekerja atau menunggu dialognya dijawab: pintasan dan proyek tidak boleh berubah.
    pub fn script_busy(&self) -> bool { self.script.as_ref().is_some_and(|r| !matches!(&r.now, Some(Ask::Show(w, ..)) if !w.modal)) }
    pub fn script_ui(&mut self, ctx: &egui::Context) {
        self.script_editor(ctx);
        let Some(mut r) = self.script.take() else { return };
        while r.now.is_none() {
            match r.rx.try_recv() {
                Ok(Ask::Log(s)) => { self.sed.log.push(s); if self.sed.log.len() > 2000 { self.sed.log.drain(..500); } }
                Ok(Ask::Done(o, e)) => {
                    self.script_apply(*o, r.id, None);
                    match e {
                        Ok(v) => { if !v.is_empty() && self.sed.open { self.sed.log.push(format!("Result: {v}")) } if self.sed.open { self.sed.log.push(format!("{} selesai", r.name)) } }
                        Err(e) if e == "Skrip dihentikan" => self.say("Skrip dihentikan. Ctrl+Z membatalkan yang sudah dikerjakannya."),
                        Err(e) => { self.sed.log.push(format!("{}: {e}", r.name)); self.err(format!("{}: {e}", r.name)) }
                    }
                    return;
                }
                Ok(Ask::Show(w, o, tx)) => {
                    // Panel: tiap tombol satu langkah Undo. Dialog: seluruh skrip satu langkah.
                    if !w.modal { self.gesture += 1 }
                    let step = (!w.modal).then_some(self.gesture);
                    self.script_apply((*o).clone(), r.id, step);
                    r.seen = self.proj.clone();
                    r.now = Some(Ask::Show(w, o, tx));
                }
                Ok(a) => r.now = Some(a),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => return self.err(format!("{} berhenti tanpa hasil", r.name)),
            }
        }
        let Some(mut a) = r.now.take() else {
            // Skrip singkat selesai tanpa kedipan; yang lama menampilkan tombol berhenti.
            if r.since.elapsed().as_millis() > 400 {
                let go = window(ctx, "Running Script", 300., |ui| { ui.horizontal(|ui| { ui.spinner(); ui.label(&r.name); }); if ui.button("Stop").clicked() { r.stop.store(true, Relaxed) } });
                if !go { r.stop.store(true, Relaxed) }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
            self.script = Some(r);
            return;
        };
        let title = r.name.clone();
        let mut wait = true;
        let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
        match &mut a {
            Ask::Alert(t, tx) => { let mut ok = false; let k = window(ctx, &title, 380., |ui| { text(ui, t); ok = ui.add(primary("OK")).clicked() }); if ok || enter || !k { let _ = tx.send(()); wait = false } }
            Ask::Confirm(t, tx) => { let mut v = None; let k = window(ctx, &title, 380., |ui| { text(ui, t); ui.horizontal(|ui| { if ui.add(primary("Yes")).clicked() { v = Some(true) } if ui.button("No").clicked() { v = Some(false) } }); }); if !k { v = Some(false) } if let Some(v) = v { let _ = tx.send(v); wait = false } }
            Ask::Prompt(t, v, tx) => { let mut z = None; let k = window(ctx, &title, 380., |ui| { text(ui, t); ui.add(egui::TextEdit::singleline(v).desired_width(f32::INFINITY)).request_focus(); ui.horizontal(|ui| { if ui.add(primary("OK")).clicked() { z = Some(true) } if ui.button("Cancel").clicked() { z = Some(false) } }); }); if enter { z = Some(true) } if !k { z = Some(false) } if let Some(z) = z { let _ = tx.send(z.then(|| v.clone())); wait = false } }
            Ask::Pick(save, t, tx) => { let d = rfd::FileDialog::new(); let d = if t.is_empty() { d } else { d.set_title(t.as_str()) }; let f = if *save { d.save_file() } else { d.pick_file() }; let _ = tx.send(f.map(|f| f.to_string_lossy().into_owned())); wait = false }
            Ask::Show(w, o, tx) => {
                let mut hit = None;
                let mut open = true;
                let t = if w.text.is_empty() { title.clone() } else { w.text.clone() };
                let mut win = egui::Window::new(t).id(egui::Id::new(("script", r.id, w.id))).collapsible(!w.modal).resizable(false).open(&mut open);
                if w.modal { win = win.anchor(egui::Align2::CENTER_CENTER, vec2(0., -30.)) } else { win = win.default_pos(ctx.screen_rect().center() - vec2(140., 120.)) }
                win.show(ctx, |ui| { ui.set_min_width(220.); for k in &mut w.kids { node(ui, k, &mut hit) } });
                if !open || w.modal && ctx.input(|i| i.key_pressed(egui::Key::Escape)) { hit = Some((w.id, Act::Close)) }
                if let Some((id, act)) = hit {
                    let mut vals = vec![];
                    gather(w, &mut vals);
                    // Panel selalu menerima proyek, pilihan, dan waktu yang terbaru.
                    let fresh = !w.modal || !Arc::ptr_eq(&r.seen, &self.proj);
                    let _ = o;
                    let _ = tx.send(Some(Event { id, act, vals, state: fresh.then(|| self.script_state()) }));
                    (wait, r.since) = (false, std::time::Instant::now());
                }
            }
            Ask::Log(_) | Ask::Done(..) => wait = false,
        }
        if wait { r.now = Some(a) } else { ctx.request_repaint() }
        self.script = Some(r);
    }
    fn script_editor(&mut self, ctx: &egui::Context) {
        if !self.sed.open { return }
        let mut open = true;
        let mut e = std::mem::take(&mut self.sed);
        let name = e.file.as_ref().and_then(|f| f.file_stem()).map_or("Untitled".to_string(), |n| n.to_string_lossy().into_owned());
        egui::Window::new(format!("Script Editor: {name}")).id("sed".into()).default_size([700., 520.]).collapsible(false).open(&mut open).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.add_enabled(self.script.is_none(), primary("Run")).clicked() { e.log.clear(); self.script_run(ctx, &name, e.src.clone()) }
                if ui.button("New").clicked() { (e.src, e.file) = (String::new(), None); e.log.clear() }
                if ui.button("Open...").clicked() { if let Some(f) = rfd::FileDialog::new().add_filter("Script", &["jsx", "js"]).pick_file() { match read(&f) { Ok(s) => (e.src, e.file) = (s, Some(f)), Err(x) => self.err(x) } } }
                if ui.button("Save").clicked() {
                    let f = e.file.clone().or_else(|| { let _ = std::fs::create_dir_all(folder()); rfd::FileDialog::new().add_filter("Script", &["jsx"]).set_directory(folder()).set_file_name("Script.jsx").save_file() });
                    if let Some(f) = f { match std::fs::write(&f, &e.src) { Ok(_) => { self.say("Skrip disimpan"); e.file = Some(f) } Err(x) => self.err(format!("Skrip gagal disimpan: {x}")) } }
                }
                ui.menu_button("Samples", |ui| for (n, s) in SAMPLES { if ui.button(*n).clicked() { (e.src, e.file) = (s.to_string(), None); ui.close_menu() } });
            });
            let h = ui.available_height();
            let mut lay = |ui: &Ui, s: &str, _: f32| { let mut j = crate::tlx::paint_code(s); j.wrap.max_width = f32::INFINITY; ui.fonts(|f| f.layout_job(j)) };
            egui::ScrollArea::both().id_salt("sed-src").max_height(h - 130.).min_scrolled_height(h - 130.).auto_shrink([false; 2]).show(ui, |ui| ui.horizontal_top(|ui| {
                let n = e.src.split('\n').count().max(18);
                ui.add(egui::Label::new(RichText::new((1..=n).map(|i| format!("{i:>3}")).collect::<Vec<_>>().join("\n")).font(mono(13.)).color(MUTED)).selectable(false));
                ui.add(egui::TextEdit::multiline(&mut e.src).id("sed-txt".into()).code_editor().font(mono(13.)).desired_rows(18).desired_width(f32::INFINITY).layouter(&mut lay));
            }));
            ui.separator();
            egui::ScrollArea::vertical().id_salt("sed-log").stick_to_bottom(true).auto_shrink([false; 2]).show(ui, |ui| {
                if e.log.is_empty() { ui.label(RichText::new("Hasil $.writeln() dan pesan galat tampil di sini.").color(MUTED)); }
                for l in &e.log { ui.add(egui::Label::new(RichText::new(l).font(mono(12.)).color(if l.contains("Baris ") { ROSE } else { TEXT })).wrap()); }
            });
        });
        e.open = open;
        // `self.sed` sempat menerima catatan baru saat jendelanya digambar.
        e.log.append(&mut self.sed.log);
        self.sed = e;
    }
}
fn text(ui: &mut Ui, t: &str) { egui::ScrollArea::vertical().max_height(360.).show(ui, |ui| ui.add(egui::Label::new(t.replace('\r', "\n")).wrap())); ui.add_space(6.); }
fn gather(w: &W, out: &mut Vec<(usize, String, f64, Option<usize>)>) { out.push((w.id, w.text.clone(), w.value, w.pick)); w.kids.iter().for_each(|k| gather(k, out)) }
/// Satu kendali ScriptUI beserta isinya.
fn node(ui: &mut Ui, w: &mut W, hit: &mut Option<(usize, Act)>) {
    if !w.visible { return }
    let id = w.id;
    let wide = if w.width > 0. { Some((w.width as f32).clamp(24., 900.)) } else { None };
    let on = w.enabled;
    let mut kids = |ui: &mut Ui, w: &mut W| {
        let row = w.row;
        let mut go = |ui: &mut Ui| for k in &mut w.kids { node(ui, k, hit) };
        if row { ui.horizontal(go); } else { ui.vertical(|ui| go(ui)); }
    };
    let r = match w.kind.as_str() {
        "group" | "tab" => { ui.add_enabled_ui(on, |ui| kids(ui, w)); return }
        "panel" | "tabbedpanel" => { ui.add_enabled_ui(on, |ui| egui::Frame::group(ui.style()).show(ui, |ui| { if !w.text.is_empty() { ui.label(RichText::new(&w.text).small().color(MUTED)); } kids(ui, w) })); return }
        "statictext" => ui.add(egui::Label::new(w.text.replace('\r', "\n"))),
        "button" | "iconbutton" => { let b = if w.text.eq_ignore_ascii_case("ok") { primary(&w.text) } else { egui::Button::new(w.text.as_str()) }; let r = ui.add_enabled(on, b.min_size(vec2(wide.unwrap_or(64.), 24.))); if r.clicked() { *hit = Some((id, Act::Click)) } r }
        "edittext" => { let n = wide.unwrap_or(160.); let r = if w.multiline { ui.add_enabled(on, egui::TextEdit::multiline(&mut w.text).desired_width(n.max(220.)).desired_rows(4)) } else { ui.add_enabled(on, egui::TextEdit::singleline(&mut w.text).desired_width(n)) }; if r.lost_focus() && r.ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.pointer.any_pressed() || i.key_pressed(egui::Key::Tab)) && hit.is_none() { *hit = Some((id, Act::Change)) } r }
        "checkbox" => { let mut v = w.value > 0.5; let r = ui.add_enabled(on, egui::Checkbox::new(&mut v, w.text.as_str())); if r.changed() { w.value = v as u8 as f64; *hit = Some((id, Act::Change)) } r }
        "radiobutton" => { let r = ui.add_enabled(on, egui::RadioButton::new(w.value > 0.5, w.text.as_str())); if r.clicked() { w.value = 1.; *hit = Some((id, Act::Change)) } r }
        "slider" | "scrollbar" => { let (a, b) = (w.min.min(w.max), w.max.max(w.min)); let r = ui.add_enabled(on, egui::Slider::new(&mut w.value, a..=b).max_decimals(2)); if r.drag_stopped() || r.changed() && !r.dragged() { *hit = Some((id, Act::Change)) } r }
        "progressbar" => ui.add(egui::ProgressBar::new(((w.value - w.min) / (w.max - w.min).max(1e-9)) as f32).desired_width(wide.unwrap_or(220.))),
        "dropdownlist" => {
            let t = w.pick.and_then(|p| w.items.get(p)).cloned().unwrap_or_default();
            let mut new = None;
            let r = ui.add_enabled_ui(on, |ui| egui::ComboBox::from_id_salt(("sdd", id)).selected_text(t).width(wide.unwrap_or(150.)).show_ui(ui, |ui| for (i, s) in w.items.iter().enumerate() { if s == "-" { ui.separator(); } else if ui.selectable_label(w.pick == Some(i), s).clicked() { new = Some(i) } })).inner.response;
            if let Some(i) = new { w.pick = Some(i); *hit = Some((id, Act::Change)) }
            r
        }
        "listbox" => {
            let mut new = None;
            let r = ui.add_enabled_ui(on, |ui| egui::Frame::group(ui.style()).show(ui, |ui| { ui.set_width(wide.unwrap_or(220.)); egui::ScrollArea::vertical().id_salt(("slb", id)).max_height(150.).show(ui, |ui| for (i, s) in w.items.iter().enumerate() { if ui.selectable_label(w.pick == Some(i), s).clicked() { new = Some(i) } }) })).response;
            if let Some(i) = new { w.pick = Some(i); *hit = Some((id, Act::Change)) }
            r
        }
        _ => return,
    };
    if !w.help.is_empty() { r.on_hover_text(&w.help); }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// Menjawab semua dialog dengan OK, dan panel dengan satu klik tombol `press`.
    struct Yes { press: &'static str, said: std::cell::RefCell<Vec<String>>, n: std::cell::Cell<usize> }
    impl Io for Yes {
        fn alert(&self, t: &str) { self.said.borrow_mut().push(t.into()) }
        fn show(&self, w: &W, _: &Out) -> Option<Event> {
            fn find(w: &W, t: &str) -> Option<usize> { if w.kind == "button" && w.text == t { Some(w.id) } else { w.kids.iter().find_map(|k| find(k, t)) } }
            self.n.set(self.n.get() + 1);
            if self.n.get() > 1 { return None }
            Some(Event { id: find(w, self.press)?, act: Act::Click, vals: vec![], state: None })
        }
    }
    fn go(i: usize, press: &'static str, pick: usize) -> (Out, Vec<String>) {
        let mut p = Project::default();
        let mut c = Comp::new(1000, 500, 25., 10.);
        for n in ["A", "B", "C"] { let mut l = Layer::new(n, LayerKind::Null, 10., [1000., 500.]); for (t, v) in [(0., 0.), (1., 100.)] { l.tr_mut("opacity").set_key(t, Value::Num(v)); } c.layers.push(l) }
        let (layers, k) = (c.layers.iter().take(pick).map(|l| l.id).collect(), (c.layers[0].id, c.layers[0].tr("opacity").uid));
        let id = p.add("Uji", ItemKind::Comp(c), None);
        let io = Yes { press, said: Default::default(), n: Default::default() };
        let st = Out { proj: p, comp: Some(id), layers, prop: Some(k), keys: vec![(k.0, k.1, 0), (k.0, k.1, 1)], items: vec![], time: 0., queue: vec![], label: String::new() };
        let (o, r) = std::thread::scope(|s| std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || { let io2 = Yes { press: io.press, said: Default::default(), n: Default::default() }; let (o, r) = script::run(SAMPLES[i].1, SAMPLES[i].0, st, &bm_media::aep::script_names(), &io2, &AtomicBool::new(false)); ((o, r), io2.said.into_inner()) }).unwrap().join().unwrap()).into_parts(&io);
        r.unwrap_or_else(|e| panic!("{}: {e}", SAMPLES[i].0));
        (o, io.said.into_inner())
    }
    trait Parts { fn into_parts(self, io: &Yes) -> (Out, Result<String, String>); }
    impl Parts for ((Out, Result<String, String>), Vec<String>) { fn into_parts(self, io: &Yes) -> (Out, Result<String, String>) { io.said.borrow_mut().extend(self.1); self.0 } }
    #[test]
    fn skrip_contoh_bekerja() {
        let c = |o: &Out| o.proj.comp(o.comp.unwrap()).unwrap().clone();
        let (o, s) = go(0, "Terapkan", 1);
        assert!(s.is_empty(), "{s:?}");
        let p = c(&o).layers[0].tr("opacity").clone();
        assert!(p.keys[0].interp == Interp::Bezier && (p.keys[1].hin.x - 0.8).abs() < 1e-6 && (p.keys[0].hout.x - 0.33).abs() < 1e-6, "{:?}", p.keys);
        let (o, _) = go(1, "OK", 1);
        assert_eq!(c(&o).layers.len(), 14);
        let (o, _) = go(2, "OK", 3);
        assert_eq!((c(&o).layers[0].name.as_str(), o.label.as_str()), ("A", "Rename Layers"));
        let (o, _) = go(3, "OK", 3);
        assert_eq!(c(&o).layers.iter().map(|l| (l.start * 25.).round()).collect::<Vec<_>>(), [0., 3., 6.]);
        let (_, s) = go(3, "OK", 1);
        assert_eq!(s.len(), 1);
    }
}
