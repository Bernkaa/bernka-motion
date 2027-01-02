use crate::engine::{AudioOut, Engine, FrameKey};
use bm_core::*;
use bm_media::export;
use eframe::egui;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{mpsc, Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Hand,
    Rotate,
    Anchor,
    Rect,
    Round,
    Ellipse,
    Poly,
    Star,
    Pen,
    /// Mask Feather Tool.
    Feather,
    Text,
    Orbit,
    PanCam,
    Dolly,
    Track,
    Roto,
    Brush,
    Clone,
    Eraser,
    Liquify,
    /// Menggambar Region of Interest.
    Roi,
    Puppet,
    /// Titik 3D hasil pelacakan kamera.
    Points,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub cache_mb: usize,
    pub autosave_min: u32,
    pub ffmpeg: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub seen_welcome: bool,
    /// Skala antarmuka pilihan pengguna (Ctrl + dan Ctrl -).
    pub zoom: f32,
    /// Paksa OpenGL bila DirectX bermasalah.
    pub opengl: bool,
    /// Render memakai GPU bila lolos pemeriksaan.
    pub gpu: bool,
    /// Batas cache frame di disk; 0 = mati.
    pub disk_gb: u32,
    pub auto_update: bool,
    pub play: crate::preview::PlaySet,
    /// Versi yang terakhir dibuka.
    pub version: String,
    /// Versi yang sedang dicoba dipasang dan berapa kali.
    pub update_try: Option<(String, u32)>,
    /// Preset yang diberi bintang, ditulis `jenis/nama`.
    pub stars: Vec<String>,
    /// Paket plugin bawaan yang disembunyikan dari menu.
    pub off_packs: Vec<String>,
    /// Pengaturan pratinjau kedua, dipakai Shift+Spasi.
    pub play_b: crate::preview::PlaySet,
    pub spaces: Vec<crate::space::Space>,
    pub space: String,
    /// Susunan panel terakhir.
    pub dock: Option<crate::dock::Layout>,
    pub keys: crate::space::Saved,
    /// Dekode video di kartu grafis.
    pub hw: bool,
    /// Kolom timeline yang tampil (lihat `tlx`).
    pub cols: u32,
    /// Fill, stroke, dan tebal stroke untuk shape berikutnya; `None` = mati.
    pub shape_fill: Option<[f64; 4]>,
    pub shape_stroke: Option<[f64; 4]>,
    pub shape_width: f64,
    /// Gaya teks terakhir, dipakai layer teks berikutnya.
    pub last_text: Option<bm_core::rich::Style>,
    pub tpl: crate::queue::Templates,
    pub more: crate::prefs::More,
}
impl Default for Prefs {
    fn default() -> Self {
        Prefs { dock: None, cache_mb: 2048, autosave_min: 3, ffmpeg: None, recent: vec![], seen_welcome: false, zoom: 1., opengl: false, gpu: true, disk_gb: 10, auto_update: true, version: String::new(), update_try: None, stars: vec![], play: Default::default(), off_packs: vec![], play_b: crate::preview::PlaySet { range: 0, from_start: true, ..Default::default() }, spaces: vec![], space: "Default".into(), keys: vec![], hw: false, last_text: None, cols: 0, shape_fill: Some([0.95, 0.55, 0.25, 1.]), shape_stroke: None, shape_width: 6., tpl: Default::default(), more: Default::default() }
    }
}
pub fn config_dir() -> PathBuf {
    let base = if cfg!(windows) { std::env::var_os("APPDATA").map(PathBuf::from) } else { std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))) };
    base.unwrap_or_else(std::env::temp_dir).join("BernkaMotion")
}
/// Folder cache frame: data lokal, bukan yang ikut tersinkron antar komputer.
pub fn cache_dir() -> PathBuf {
    if let Some(d) = crate::prefs::CACHE.lock().unwrap().clone() { return d.join("Frame Cache") }
    let base = if cfg!(windows) { std::env::var_os("LOCALAPPDATA").map(PathBuf::from) } else { std::env::var_os("XDG_CACHE_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))) };
    base.unwrap_or_else(std::env::temp_dir).join("BernkaMotion").join("Frame Cache")
}
impl Prefs {
    pub fn load() -> Prefs {
        std::fs::read_to_string(config_dir().join("prefs.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).map(|p: Prefs| { *crate::prefs::CACHE.lock().unwrap() = p.more.cache_dir.clone(); p }).unwrap_or_default()
    }
    pub fn save(&self) {
        let _ = std::fs::create_dir_all(config_dir());
        let _ = write_atomic(&config_dir().join("prefs.json"), &serde_json::to_string_pretty(self).unwrap_or_default());
    }
}
/// Tulis ke berkas sementara lalu ganti nama, supaya berkas lama tidak pernah rusak setengah jalan.
pub use bm_media::backup::write_atomic;

#[derive(Clone, PartialEq)]
pub enum JobState {
    Waiting,
    Running,
    Done(f32),
    Failed(String),
}
pub struct Job {
    /// Proyek khusus versi ini (render massal); kosong = proyek yang sedang dibuka.
    pub proj: Option<Arc<Project>>,
    pub comp: u64,
    pub name: String,
    pub set: export::Settings,
    /// Output Module tambahan; framenya dirender sekali untuk semuanya.
    pub more: Vec<export::Settings>,
    /// Ikut dirender saat tombol Render ditekan.
    pub on: bool,
    pub state: Arc<Mutex<JobState>>,
    pub prog: Arc<export::Progress>,
}
pub struct CompForm {
    /// `None` = komposisi baru.
    pub id: Option<u64>,
    pub name: String,
    pub c: Comp,
    /// Buat dari footage ini.
    pub from: Option<u64>,
    /// Titik yang diam saat ukuran berubah: 0, 1, 2 = awal, tengah, akhir.
    pub anchor: [u8; 2],
}
pub enum Dialog {
    /// Laporan Measure Performance.
    Speed(String),
    /// Yang tidak ikut saat proyek After Effects diimpor.
    Imported { name: String, notes: Vec<String> },
    Comp(CompForm),
    Prefs,
    Color,
    Versions,
    Palette { q: String, sel: usize },
    Expr { layer: u64, prop: u64, src: String, err: Option<String> },
    Precomp { name: String, leave: bool, span: bool, open: bool },
    SavePreset { name: String, what: bm_core::preset::Parts },
    Plugins,
    Update,
    SaveTemplate { comp: u64, name: String, note: String, fields: Vec<(bm_media::template::Field, bool)> },
    UseTemplate { file: PathBuf, meta: bm_media::template::Meta, fit: bool, missing: Vec<String> },
    /// Tindakan yang ditunda sampai perubahan disimpan atau dibuang.
    Unsaved(After),
    Recover(PathBuf),
    About,
    Mini,
    Keys(crate::space::KeyEdit),
    Caption { cues: Vec<bm_core::caption::Cue>, opt: bm_core::caption::Options },
    Reformat { pick: [bool; 4] },
    BeatCut { every: usize },
    Tool(crate::menus::Tool),
    /// Marker Settings; `i` kosong = marker baru.
    Marker { layer: Option<u64>, i: Option<usize>, m: bm_core::Marker },
    Planar { motion: usize },
    PlanarUse { layer: u64, fx: u64, mask: u64, info: String },
    CamTrack { auto: bool, fov: f64 },
    Batch { table: Arc<bm_core::batch::Table>, dir: PathBuf, name: String },
}
#[derive(Clone, PartialEq)]
pub enum After {
    New,
    Open(Option<PathBuf>),
    Quit,
    /// Tutup, pasang versi baru, lalu buka lagi.
    Update,
}
/// Hasil kerja latar belakang yang diterapkan di thread GUI.
pub enum Msg {
    /// Hasil pekerjaan latar yang diterapkan langsung ke aplikasi.
    Do(Box<dyn FnOnce(&mut App) + Send>),
    Import(Vec<Result<(String, Footage), String>>, Option<u64>),
    Tracked { comp: u64, layer: u64, pts: Vec<(f64, [f64; 2])>, lost: bool },
    AudioKeys { comp: u64, name: String, keys: Vec<(f64, f64)> },
    Beats { comp: u64, found: Option<(f64, Vec<f64>)> },
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeySel {
    pub layer: u64,
    pub prop: u64,
    /// Waktu lokal keyframe dalam mikrodetik; tahan terhadap perubahan urutan.
    pub t: i64,
}
pub fn us(t: f64) -> i64 {
    (t * 1e6).round() as i64
}

pub struct App {
    pub proj: Arc<Project>,
    pub hist: History,
    pub rev: u64,
    /// Revisi gambar: hanya naik bila yang tampak berubah, jadi cache pratinjau bertahan saat menaruh marker atau mengganti nama.
    pub look: u64,
    look_last: u64,
    looks: std::collections::VecDeque<(Arc<Project>, u64)>,
    /// Rentang yang sedang diputar dan waktu saat mulai.
    pub span: (f64, f64),
    pub play_from: f64,
    /// Cache Before Playback sedang menunggu.
    pub warm: bool,
    pub only_audio: bool,
    /// Bunyikan potongan pendek sampai saat ini (Ctrl+seret playhead).
    pub scrub: Option<std::time::Instant>,
    pub last_touch: f64,
    pub waves: crate::preview::Waves,
    pub snaps: [Option<Arc<egui::ColorImage>>; 4],
    /// Viewer memenuhi jendela.
    pub full: bool,
    /// Cara tempel berikutnya: 1 = pada waktu sekarang, 2 = keyframe dibalik.
    pub paste_how: u8,
    pub saved: Arc<Project>,
    pub path: Option<PathBuf>,
    pub comp: Option<u64>,
    pub tabs: Vec<u64>,
    pub time: f64,
    pub playing: bool,
    pub looping: bool,
    /// Play Every Frame: tunggu tiap frame, jangan melompat.
    pub every_frame: bool,
    pub clock: Option<std::time::Instant>,
    /// Panel Footage yang sedang terbuka.
    pub foot: Option<crate::footage::Foot>,
    /// Gambar berbeda yang tampil dalam satu detik terakhir saat memutar.
    pub shown: std::collections::VecDeque<std::time::Instant>,
    /// Efek yang terakhir dipasang, untuk Effect > Last Effect.
    pub last_fx: Option<String>,
    /// Perintah terakhir dan waktunya, untuk UU dan EE.
    pub last_cmd: Option<(crate::cmds::Cmd, f64)>,
    pub sel: Vec<u64>,
    pub keys: Vec<KeySel>,
    pub prop: Option<(u64, u64)>,
    /// Efek, mask, atau shape terpilih.
    pub group: Option<u64>,
    pub items: Vec<u64>,
    pub tool: Tool,
    pub dock: crate::dock::Dock,
    pub search: String,
    pub item_search: String,
    /// 0 semua, 1 dipakai, 2 tidak dipakai, 3 hilang.
    pub item_filter: usize,
    pub engine: Arc<Engine>,
    pub audio: AudioOut,
    pub audio_key: Option<(u64, u64)>,
    pub prefs: Prefs,
    pub dialog: Option<Dialog>,
    pub designer: Option<crate::designer::Designer>,
    pub toast: Option<(String, bool, f64)>,
    /// Pemberitahuan ini menawarkan tombol Urungkan.
    pub toast_undo: bool,
    pub test: Option<crate::selftest::SelfTest>,
    pub gesture: u64,
    pub jobs: Vec<Job>,
    pub qui: crate::queue::QueueUi,
    /// Menghentikan seluruh antrean, bukan hanya yang sedang berjalan.
    pub queue_stop: Arc<std::sync::atomic::AtomicBool>,
    pub show_queue: bool,
    pub tx: mpsc::Sender<Msg>,
    pub rx: mpsc::Receiver<Msg>,
    pub pending: usize,
    pub view: crate::viewer::View,
    pub tl: crate::timeline::Timeline,
    pub last_autosave: f64,
    /// Komposisi yang dibuka sebelum ini.
    pub was: Option<u64>,
    pub focus_text: bool,
    /// Huruf yang disorot di Source Text: (layer, awal, akhir).
    pub text_sel: Option<(u64, usize, usize)>,
    pub force_close: bool,
    pub thumbs: crate::thumbs::Thumbs,
    pub lib: crate::library::Library,
    pub plugins: Vec<bm_ofx::Found>,
    pub scanning: bool,
    pub pm: crate::plugins::Manager,
    pub updater: crate::update::Updater,
    /// Galat plugin yang sudah diberitahukan.
    pub plugin_said: std::collections::HashMap<String, String>,
    pub task: Option<crate::vfx::Task>,
    pub fxui: crate::vfx::FxUi,
    pub paint: crate::paint::PaintUi,
    pub seen: crate::views::SeenCache,
    pub adapted: bool,
    /// Sedang memutar dengan pengaturan kedua.
    pub swapped: bool,
    /// Panel Preview memperlihatkan pengaturan kedua.
    pub play_tab: bool,
    /// Tombol pengubah pada frame ini, untuk alat di viewer.
    pub alt: bool,
    pub ctrl: bool,
    pub script: Option<crate::script::Running>,
    pub sed: crate::script::Editor,
    pub scopes: crate::scopes::Scopes,
    pub title: String,
    pub bounds: std::collections::HashMap<u64, (u64, i64, Option<[f64; 4]>)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, open: Option<PathBuf>) -> App {
        crate::theme::setup(&cc.egui_ctx);
        let prefs = Prefs::load();
        cc.egui_ctx.set_zoom_factor(prefs.zoom.clamp(0.6, 2.));
        bm_media::ffmpeg::set_dir(prefs.ffmpeg.clone());
        bm_render::gpu::set_enabled(prefs.gpu);
        bm_media::ffmpeg::HW.store(prefs.hw, std::sync::atomic::Ordering::Relaxed);
        crate::space::load_keys(&prefs.keys);
        let (tx, rx) = mpsc::channel();
        let proj = Arc::new(Project::default());
        let mut a = App {
            saved: proj.clone(), proj, hist: History::default(), rev: 1, path: None, comp: None, tabs: vec![], time: 0., playing: false, looping: true, every_frame: false, clock: None, foot: None, look: 1, looks: Default::default(), look_last: 1, span: (0., 0.), play_from: 0., warm: false, only_audio: false, scrub: None, last_touch: 0., waves: Default::default(), snaps: Default::default(), full: false, paste_how: 0, shown: Default::default(), last_fx: None, last_cmd: None, sel: vec![], keys: vec![], prop: None, group: None,
            items: vec![], tool: Tool::Select, dock: crate::dock::Dock::load(prefs.dock.clone()), search: String::new(), item_search: String::new(), item_filter: 0, engine: Engine::start(cc.egui_ctx.clone(), prefs.cache_mb << 20, (prefs.disk_gb as u64) << 30),
            audio: AudioOut::new(&prefs.more.audio_dev), audio_key: None, prefs, dialog: None, designer: None, toast: None, toast_undo: false, test: None, gesture: 0, jobs: vec![], qui: Default::default(), queue_stop: Arc::default(), script: None, sed: Default::default(), scopes: Default::default(), show_queue: false, tx, rx, pending: 0, view: Default::default(), tl: Default::default(),
            last_autosave: 0., was: None, focus_text: false, text_sel: None, force_close: false, thumbs: crate::thumbs::Thumbs::start(cc.egui_ctx.clone()), lib: crate::library::Library::load(), plugins: vec![], scanning: false, pm: Default::default(), updater: Default::default(), plugin_said: Default::default(), task: None, fxui: Default::default(), paint: Default::default(), seen: Default::default(), adapted: false, swapped: false, play_tab: false, alt: false, ctrl: false, title: String::new(), bounds: Default::default(),
        };
        if a.prefs.dock.is_none() && a.prefs.play.open { a.open_pane(crate::dock::Pane::Preview) }
        a.load_mine();
        a.find_plugins();
        a.after_update();
        let open = open.or_else(crate::update::reopen);
        if let Some(p) = open {
            if crate::library::is_library(&p) { a.install(&p) } else if bm_media::is_scene(&p) || bm_media::is_model(&p) { a.import(vec![p], false) } else { a.open(&p); }
        }
        // Salinan otomatis hanya tersisa bila sesi sebelumnya tidak ditutup normal. Ditawarkan juga saat
        // aplikasi dibuka lewat berkas proyek, supaya pekerjaan yang terputus tidak terlewat.
        if let Some(o) = bm_media::backup::orphans(&config_dir()).into_iter().next() { a.dialog = Some(Dialog::Recover(o)) }
        session();
        a
    }
    pub fn say(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), false, 0.));
        self.toast_undo = false;
    }
    /// Kabar setelah tindakan yang menghilangkan sesuatu: bisa langsung diurungkan.
    pub fn say_undo(&mut self, s: impl Into<String>) {
        self.say(s);
        self.toast_undo = true;
    }
    pub fn err(&mut self, s: impl Into<String>) {
        self.toast = Some((s.into(), true, 0.));
        self.toast_undo = false;
    }
    pub fn dirty(&self) -> bool {
        !Arc::ptr_eq(&self.proj, &self.saved)
    }
    pub fn cur(&self) -> Option<&Comp> {
        self.proj.comp(self.comp?)
    }
    pub fn layer(&self, id: u64) -> Option<&Layer> {
        self.cur()?.layer(id)
    }
    /// Satu-satunya jalan mengubah proyek. `merge` menggabungkan perubahan selama satu seretan.
    pub fn edit(&mut self, label: &str, merge: bool, f: impl FnOnce(&mut Project)) {
        let mut n = (*self.proj).clone();
        f(&mut n);
        bm_core::essential::sync(Some(&self.proj), &mut n);
        let same = n.color == self.proj.color && n.items.len() == self.proj.items.len() && n.items.iter().zip(&self.proj.items).all(|(a, b)| Arc::ptr_eq(a, b));
        if same {
            return;
        }
        self.hist.record(label, &self.proj, merge.then(|| format!("{label}{}", self.gesture)));
        self.set_proj(Arc::new(n));
    }
    pub fn set_proj(&mut self, p: Arc<Project>) {
        crate::crash::watch(&p);
        let seen = self.looks.iter().find(|l| Arc::ptr_eq(&l.0, &p)).map(|l| l.1);
        let now = seen.or_else(|| bm_core::ops::same_look(&self.proj, &p).then_some(self.look));
        if !self.looks.iter().any(|l| Arc::ptr_eq(&l.0, &self.proj)) { self.looks.push_back((self.proj.clone(), self.look)) }
        if self.looks.len() > 24 { self.looks.pop_front(); }
        self.look = now.unwrap_or(self.look_last + 1);
        self.look_last = self.look_last.max(self.look);
        self.proj = p;
        self.rev += 1;
        self.fix_selection();
    }
    /// Semua gambar harus dihitung ulang walau proyeknya sama: berkas, plugin, atau cara render berganti.
    pub fn stale(&mut self) {
        self.rev += 1;
        self.look_last += 1;
        self.look = self.look_last;
        self.looks.clear();
    }
    pub fn fix_selection(&mut self) {
        let p = self.proj.clone();
        self.tabs.retain(|t| p.comp(*t).is_some());
        if self.comp.is_none_or(|c| p.comp(c).is_none()) {
            self.comp = self.tabs.last().copied();
        }
        self.items.retain(|i| p.item(*i).is_some());
        match self.cur() {
            Some(c) => {
                let (ids, dur): (HashSet<u64>, f64) = (c.layers.iter().map(|l| l.id).collect(), c.dur - 1. / c.fps);
                self.sel.retain(|l| ids.contains(l));
                self.keys.retain(|k| ids.contains(&k.layer));
                self.prop = self.prop.filter(|q| ids.contains(&q.0));
                self.time = self.time.clamp(0., dur.max(0.));
            }
            None => {
                self.sel.clear();
                self.keys.clear();
                self.prop = None;
            }
        }
    }
    pub fn edit_comp(&mut self, label: &str, merge: bool, f: impl FnOnce(&mut Comp)) {
        let Some(id) = self.comp else { return };
        self.edit(label, merge, |p| {
            if let Some(c) = p.comp_mut(id) {
                f(c);
                // Layer Styles selalu dikerjakan sesudah semua efek.
                for l in &mut c.layers {
                    let Some(e) = l.root.child_mut("effects") else { continue };
                    let is = |n: &Node| matches!(n, Node::Group(g) if g.kind == "fx.styles");
                    if let Some(i) = e.items.iter().position(is).filter(|i| !e.items[*i..].iter().all(is)) { let s = e.items.remove(i); e.items.push(s) }
                }
            }
        });
    }
    pub fn edit_layers(&mut self, label: &str, merge: bool, ids: &[u64], mut f: impl FnMut(&mut Layer)) {
        if ids.is_empty() {
            return;
        }
        self.edit_comp(label, merge, |c| c.layers.iter_mut().filter(|l| ids.contains(&l.id)).for_each(&mut f));
    }
    pub fn edit_prop(&mut self, label: &str, merge: bool, layer: u64, prop: u64, f: impl FnOnce(&mut Prop, f64)) {
        let t = self.time;
        self.edit_comp(label, merge, |c| {
            if let Some(l) = c.layer_mut(layer) {
                let lt = l.local(t);
                if let Some(p) = l.root.find_prop_mut(prop) {
                    f(p, lt);
                    p.retime();
                }
            }
        });
    }
    pub fn set_prop(&mut self, layer: u64, prop: u64, v: Value) {
        if self.sel.len() > 1 && self.sel.contains(&layer) { return self.set_many(layer, prop, v) }
        self.edit_prop("Change Value", true, layer, prop, |p, t| p.set(t, v));
    }
    pub fn set_time(&mut self, t: f64) {
        if let Some(c) = self.cur() {
            self.time = c.time_of(c.frame_of(t + 0.5 / c.fps).clamp(0, c.frames() - 1));
        }
    }
    pub fn seek(&mut self, t: f64) {
        self.playing = false;
        self.set_time(t);
    }
    pub fn open_comp(&mut self, id: u64) {
        if self.foot.is_some() { self.close_footage() }
        if !self.tabs.contains(&id) {
            self.tabs.push(id);
        }
        if self.comp != Some(id) {
            self.was = self.comp;
            self.comp = Some(id);
            self.sel.clear();
            self.keys.clear();
            self.prop = None;
            self.group = None;
            self.playing = false;
            self.view.fit = true;
            (self.view.layer, self.view.roi) = (None, None);
            self.tl.fit = true;
            self.set_time(self.time);
        }
    }
    pub fn select(&mut self, id: u64, add: bool) {
        if !add {
            self.sel = vec![id];
            self.group = None;
        } else if let Some(i) = self.sel.iter().position(|x| *x == id) {
            self.sel.remove(i);
        } else {
            self.sel.push(id);
        }
        self.keys.clear();
        if self.prop.is_some_and(|p| !self.sel.contains(&p.0)) {
            self.prop = None;
        }
    }
    pub fn frame_key(&self) -> Option<FrameKey> {
        let c = self.cur()?;
        let mut f = c.frame_of(self.time);
        let k = self.prefs.play.skip as i64 + 1;
        if self.playing && k > 1 { let a = c.frame_of(self.span.0 + 0.5 / c.fps); f -= (f - a).rem_euclid(k) }
        Some(FrameKey { rev: self.vlook(), comp: self.comp?, frame: f, res: { let r = self.view.res_for(c); if self.adapted || self.view.fast == 2 { (r / 2).max(250).min(r) } else { r } } })
    }
    /// Sisipkan layer baru di atas pilihan sekarang lalu pilih.
    pub fn add_layer(&mut self, mut l: Layer) -> Option<u64> {
        let Some(c) = self.cur() else {
            self.err("Buat komposisi dulu (Ctrl+N)");
            return None;
        };
        let at = self.sel.iter().filter_map(|s| c.index_of(*s)).min().unwrap_or(0);
        let base = l.name.clone();
        let mut n = 1;
        while c.layers.iter().any(|x| x.name == l.name) {
            n += 1;
            l.name = format!("{base} {n}");
        }
        let id = l.id;
        self.prefs.more.fresh(&self.proj, &mut l);
        self.edit_comp("New Layer", false, |c| c.layers.insert(at, l));
        self.select(id, false);
        Some(id)
    }
    pub fn size(&self) -> [f64; 2] {
        self.cur().map_or([1920., 1080.], |c| [c.w as f64, c.h as f64])
    }
    /// Masukkan item proyek sebagai layer pada waktu sekarang.
    pub fn insert_item(&mut self, item: u64) {
        let Some(cid) = self.comp else {
            // Belum ada komposisi: buat yang cocok dengan footage.
            self.dialog = Some(Dialog::Comp(self.comp_form(Some(item))));
            return;
        };
        if self.proj.contains(item, cid) {
            return self.err("Komposisi tidak bisa memuat dirinya sendiri");
        }
        let (Some((size, dur)), Some(it)) = (self.proj.item_size(item), self.proj.item(item)) else { return };
        let (cs, cd, name, t) = (self.size(), self.cur().map_or(10., |c| c.dur), it.name.clone(), self.time);
        let still = self.prefs.more.still_len;
        let (t, len) = if self.prefs.more.at_start { (0., dur) } else { (t, dur) };
        let mut l = Layer::new(&name, LayerKind::Item(item), if len > 0. { len } else if still > 0. { still } else { cd }, cs);
        l.tr_mut("anchor").value = Value::V3([size[0] / 2., size[1] / 2., 0.]);
        l.three_d = self.is_model(&l);
        if size[0] == 0. {
            l.visible = false;
        }
        // Marker komposisi bersarang menjadi marker layer.
        if let Some(c) = self.proj.comp(item) { l.markers = c.markers.clone() }
        if dur > 0. || still > 0. {
            l.shift(t);
            l.tout = l.tout.min(cd.max(t));
        }
        self.add_layer(l);
    }
    pub fn is_model(&self, l: &Layer) -> bool {
        l.kind == LayerKind::Mesh || matches!(l.kind, LayerKind::Item(i) if self.proj.footage(i).is_some_and(|f| f.kind == FootageKind::Model))
    }
    /// Benda 3D sungguhan: model, 3D Shape, atau teks dan shape yang ditebalkan.
    pub fn is_solid(&self, l: &Layer) -> bool {
        self.is_model(l) || l.three_d && l.root.child("geometry").and_then(|g| g.prop("depth")).is_some_and(|p| p.animated() || p.value.num() > 0.05)
    }
    /// Model 3D tidak punya bentuk 2D, jadi sakelar 3D-nya selalu menyala.
    pub fn keep_3d(&mut self, ids: &[u64]) -> bool {
        let m = ids.iter().filter_map(|i| self.layer(*i)).any(|l| self.is_model(l));
        if m { self.say("Benda 3D selalu berupa layer 3D") }
        m
    }
    pub fn comp_form(&self, from: Option<u64>) -> CompForm {
        let n = self.proj.comps().count() + 1;
        let mut c = self.cur().map_or_else(|| Comp::new(self.prefs.more.comp[0], self.prefs.more.comp[1], self.prefs.more.fps, 10.), |c| Comp { start: 0, proxy: None, layers: vec![], markers: vec![], guides: vec![], ..c.clone() });
        let mut name = format!("Comp {n}");
        if let Some((i, (s, d))) = from.and_then(|i| Some((self.proj.item(i)?, self.proj.item_size(i)?))) {
            name = i.name.rsplit_once('.').map_or(i.name.as_str(), |x| x.0).to_string();
            if s[0] > 0. {
                (c.w, c.h) = (s[0] as u32, s[1] as u32);
            }
            if d > 0. {
                c.dur = d;
            }
            if let ItemKind::Footage(f) = &i.kind {
                if f.fps > 0. {
                    c.fps = f.fps;
                }
            }
        }
        c.work = (0., c.dur);
        CompForm { id: None, name, c, from, anchor: [1, 1] }
    }
    pub fn import(&mut self, files: Vec<PathBuf>, seq: bool) {
        if files.is_empty() {
            return;
        }
        let folder = self.items.first().and_then(|i| self.proj.item(*i)).filter(|i| i.kind == ItemKind::Folder).map(|i| i.id);
        let fps = if self.prefs.more.seq_fps > 0. { self.prefs.more.seq_fps } else { self.cur().map_or(25., |c| c.fps) };
        let tx = self.tx.clone();
        self.pending += 1;
        std::thread::spawn(move || {
            let (deep, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| !seq && bm_media::is_scene(f));
            for f in deep {
                let n = f.file_name().and_then(|n| n.to_str()).unwrap_or("Berkas").to_string();
                let r = std::panic::catch_unwind(|| bm_media::scene(&f)).unwrap_or_else(|_| Err("Berkas ini tidak bisa dibaca".into()));
                let _ = tx.send(Msg::Do(Box::new(move |a| {
                    a.pending += 1;
                    match r { Ok(s) => a.add_scene(&n, s, folder), Err(e) => a.err(format!("{n}: {e}")) }
                })));
            }
            let r = files.iter().map(|f| {
                let n = f.file_name().and_then(|n| n.to_str()).unwrap_or("Footage").to_string();
                let x = if seq { bm_media::sequence(f, fps) } else { bm_media::probe(f) };
                x.map(|x| (if seq { format!("{n} [urutan]") } else { n.clone() }, x)).map_err(|e| format!("{n}: {e}"))
            }).collect();
            let _ = tx.send(Msg::Import(r, folder));
        });
    }
    /// Gabungkan hasil impor berlapis lalu buka komposisinya.
    fn add_scene(&mut self, name: &str, s: bm_media::svg::Scene, folder: Option<u64>) {
        let (root, n) = (s.root, s.items.iter().find_map(|i| if let ItemKind::Comp(c) = &i.2 { (i.0 == s.root).then_some(c.layers.len()) } else { None }).unwrap_or(0));
        self.edit("Import", false, |p| p.items.extend(s.items.into_iter().map(|(id, name, kind, f)| Arc::new(Item { id, name, folder: f.or(folder), kind, label: 0, note: String::new() }))));
        self.open_comp(root);
        self.items = vec![root];
        self.open_pane(crate::dock::Pane::Project);
        let ae = name.rsplit('.').next().is_some_and(|e| e.eq_ignore_ascii_case("aep") || e.eq_ignore_ascii_case("aepx"));
        if ae && !s.notes.is_empty() {
            self.dialog = Some(Dialog::Imported { name: name.into(), notes: s.notes });
            return;
        }
        self.say(if s.notes.is_empty() { format!("{name}: {n} layer siap disunting") } else { format!("{name}: {n} layer. Catatan: {}.", s.notes.join("; ")) });
    }
    pub fn poll(&mut self) {
        self.plugin_errors();
        while let Ok(m) = self.rx.try_recv() {
            self.pending = self.pending.saturating_sub(1);
            match m {
                Msg::Do(f) => f(self),
                Msg::Import(r, folder) => {
                    let (ok, bad): (Vec<_>, Vec<_>) = r.into_iter().partition(|x| x.is_ok());
                    let mut ids = vec![];
                    self.edit("Import", false, |p| {
                        for (n, f) in ok.into_iter().flatten() {
                            ids.push(p.add(&n, ItemKind::Footage(f), folder));
                        }
                    });
                    if !ids.is_empty() {
                        self.say(format!("{} berkas diimpor", ids.len()));
                        self.items = ids;
                        self.open_pane(crate::dock::Pane::Project);
                    }
                    if let Some(Err(e)) = bad.into_iter().next() {
                        self.err(e);
                    }
                }
                Msg::Tracked { comp, layer, pts, lost } => {
                    let n = pts.len();
                    self.edit("Track Motion", false, |p| {
                        let Some(c) = p.comp_mut(comp) else { return };
                        let mut l = Layer::new("Track Point", LayerKind::Null, c.dur, [c.w as f64, c.h as f64]);
                        l.tr_mut("anchor").value = Value::V3([50., 50., 0.]);
                        let ps = l.tr_mut("position");
                        for (t, q) in &pts {
                            ps.set_key(*t, Value::V3([q[0], q[1], 0.]));
                        }
                        let at = c.index_of(layer).unwrap_or(0);
                        c.layers.insert(at, l);
                    });
                    if lost { self.err(format!("Pola hilang setelah {n} frame. Hasil sampai titik itu disimpan ke Null \"Track Point\".")) } else { self.say(format!("{n} frame dilacak ke Null \"Track Point\"")) }
                }
                Msg::AudioKeys { comp, name, keys } => {
                    self.edit("Convert Audio to Keyframes", false, |p| {
                        let Some(c) = p.comp_mut(comp) else { return };
                        let s = [c.w as f64, c.h as f64];
                        let mut l = Layer::new(&name, LayerKind::Null, c.dur, s);
                        let mut g = new_group("fx.slider", s);
                        if let Some(q) = g.prop_mut("slider") {
                            for (t, v) in keys {
                                q.set_key(t, Value::Num(v));
                            }
                        }
                        if let Some(e) = l.root.child_mut("effects") {
                            e.items.push(Node::Group(g));
                        }
                        c.layers.insert(0, l);
                    });
                    self.say("Amplitudo audio tersimpan di Slider Control layer Null baru");
                }
                Msg::Beats { comp, found } => match found {
                    Some((bpm, t)) => {
                        let n = t.len();
                        self.edit("Mark Music Beats", false, |p| if let Some(c) = p.comp_mut(comp) {
                            // Marker tanpa catatan dianggap hasil deteksi sebelumnya.
                            c.markers.retain(|m| !m.text.is_empty());
                            let d = c.dur;
                            c.markers.extend(t.into_iter().filter(|t| *t < d).map(|t| Marker::at(t, "")));
                            c.markers.sort_by(|a, b| a.t.total_cmp(&b.t));
                        });
                        self.say(format!("{n} beat ditandai, sekitar {bpm:.0} BPM. Pakai preset \"Beat\" atau Animation > Beat > Sequence Layers to Beat."));
                    }
                    None => self.err("Beat tidak ditemukan. Pastikan komposisi ini memuat musik dengan ketukan yang jelas."),
                },
            }
        }
    }

    // ---------- Berkas ----------
    pub fn save(&mut self, ask: bool) -> bool {
        let p = match (&self.path, ask) {
            (Some(p), false) => p.clone(),
            _ => {
                let n = self.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("Proyek.bmotion").to_string();
                match rfd::FileDialog::new().add_filter("Proyek Bernka Motion", &["bmotion"]).set_file_name(n).save_file() {
                    Some(p) => if p.extension().is_none() { p.with_extension("bmotion") } else { p },
                    None => return false,
                }
            }
        };
        match bm_media::backup::save(&backup_dir(), &p, &self.proj.to_json()) {
            Ok(()) => {
                self.saved = self.proj.clone();
                self.remember(&p);
                self.path = Some(p);
                session().clear();
                self.say("Proyek disimpan");
                true
            }
            Err(e) => {
                self.err(format!("Proyek tidak bisa disimpan: {e}"));
                false
            }
        }
    }
    fn remember(&mut self, p: &std::path::Path) {
        self.prefs.recent.retain(|x| x != p);
        self.prefs.recent.insert(0, p.into());
        self.prefs.recent.truncate(8);
        self.prefs.save();
    }
    pub fn reset(&mut self, p: Project) {
        self.engine.clear();
        self.stale();
        self.hist = History::default();
        self.tabs.clear();
        self.comp = None;
        self.time = 0.;
        self.set_proj(Arc::new(p));
        self.saved = self.proj.clone();
        self.path = None;
        let first = self.proj.comps().map(|c| c.0).next();
        if let Some(id) = first {
            self.open_comp(id);
        }
    }
    pub fn open(&mut self, path: &std::path::Path) -> bool {
        if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("bmotion") || e.eq_ignore_ascii_case("json")) {
            self.import(vec![path.into()], false);
            return true;
        }
        match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| Project::from_json(&s)) {
            Ok(mut p) => {
                let n = path.parent().map_or(0, |d| bm_media::relink(&mut p, d));
                self.reset(p);
                self.path = Some(path.into());
                self.remember(path);
                self.missing_plugins();
                if n > 0 {
                    self.say(format!("{n} berkas media ditemukan kembali di folder proyek"));
                }
                true
            }
            Err(e) => {
                // Berkasnya rusak tetapi pernah disimpan dari sini: buka versi terbaru yang masih utuh.
                let good = if path.is_file() { bm_media::backup::list(&backup_dir(), path).into_iter().find_map(|(f, _)| Project::from_json(&std::fs::read_to_string(f).ok()?).ok()) } else { None };
                if let Some(mut p) = good {
                    if let Some(d) = path.parent() { bm_media::relink(&mut p, d); }
                    self.reset(p);
                    self.saved = Arc::new(Project::default());
                    self.missing_plugins();
                    self.err("Berkas proyek ini rusak. Yang terbuka adalah versi sebelumnya yang masih utuh; simpan dengan nama baru.");
                    return true;
                }
                self.prefs.recent.retain(|x| x != path);
                self.err(format!("Tidak bisa membuka proyek: {e}"));
                false
            }
        }
    }
    pub fn after(&mut self, a: After, ctx: &egui::Context) {
        match a {
            After::New => self.reset(Project::default()),
            After::Open(p) => {
                if let Some(p) = p.or_else(|| rfd::FileDialog::new().add_filter("Proyek Bernka Motion", &["bmotion", "json"]).pick_file()) {
                    self.open(&p);
                }
            }
            After::Quit | After::Update => {
                self.arm_update(a == After::Update);
                self.force_close = true;
                session().clear();
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }
    pub fn guard(&mut self, a: After, ctx: &egui::Context) {
        if self.dirty() { self.dialog = Some(Dialog::Unsaved(a)) } else { self.after(a, ctx) }
    }
    pub fn autosave(&mut self, now: f64) {
        if self.dirty() && self.prefs.autosave_min > 0 && now - self.last_autosave > self.prefs.autosave_min as f64 * 60. {
            self.last_autosave = now;
            if let Err(e) = session().write(&self.proj.to_json()) { self.err(format!("Salinan otomatis gagal ditulis: {e}. Simpan proyek Anda ke tempat lain.")) }
        }
    }

    // ---------- Alur cepat ----------
    /// Kotak isi layer dalam keadaan utuh, tanpa animator dan efek.
    pub fn rest_bounds(&self, p: &Project, c: &Comp, l: &Layer) -> Option<[f64; 4]> {
        if !matches!(l.kind, LayerKind::Shape | LayerKind::Text) {
            let s = p.layer_size(c, l);
            return l.is_visual().then_some([0., 0., s[0], s[1]]);
        }
        let mut l = l.clone();
        if let Some(g) = l.root.child_mut("animators") { g.items.clear() }
        let r = bm_render::Renderer::new(p, &bm_render::NoMedia, &self.engine.content);
        // Caption kosong di sela ucapan: cari saat ada isinya.
        [0.5, 0.35, 0.65, 0.2, 0.8, 0.1].iter().find_map(|f| r.layer_content(c, &l, l.tin + (l.tout - l.tin) * f, 0.5, 0, Some(0))).map(|b| {
            let s = b.scale as f64;
            [b.ox as f64 / s, b.oy as f64 / s, (b.ox as f64 + b.w as f64) / s, (b.oy as f64 + b.h as f64) / s]
        })
    }
    pub fn make_formats(&mut self, list: &[(u32, u32, &str)]) {
        let Some(cid) = self.comp else { return };
        let p = self.proj.clone();
        let Some(c) = p.comp(cid) else { return };
        let name = p.item(cid).map_or(String::new(), |i| i.name.clone());
        let _ = c;
        let b: std::collections::HashMap<u64, [f64; 4]> = bm_render::dependencies(&p, cid).iter().filter_map(|i| p.comp(*i)).flat_map(|c| c.layers.iter().map(move |l| (c, l))).filter_map(|(c, l)| Some((l.id, self.rest_bounds(&p, c, l)?))).collect();
        let mut made = vec![];
        self.edit("Create Alternate Formats", false, |p| for (w, h, n) in list {
            made.extend(bm_core::reformat::reformat(p, cid, *w, *h, &format!("{name} {n}"), &|l| b.get(&l.id).copied()));
        });
        for m in &made { if !self.tabs.contains(m) { self.tabs.push(*m) } }
        if let Some(f) = made.first() { self.open_comp(*f) }
        self.say(format!("{} format baru dibuat. Periksa tata letaknya, lalu render.", made.len()));
    }
    /// Geser layer terpilih supaya suaranya cocok dengan layer pertama yang dipilih.
    pub fn sync_audio(&mut self) {
        let v: Vec<(u64, f64, Footage)> = self.sel.iter().filter_map(|i| { let l = self.layer(*i)?; let LayerKind::Item(k) = l.kind else { return None }; Some((*i, l.start, self.proj.footage(k).filter(|f| f.has_audio && !l.remap && (l.stretch - 100.).abs() < 1e-6)?.clone())) }).collect();
        if v.len() < 2 { return self.err("Pilih minimal dua layer yang punya suara, dimulai dari yang menjadi patokan") }
        let (e, tx) = (self.engine.clone(), self.tx.clone());
        self.pending += 1;
        self.say("Mencocokkan suara...");
        std::thread::spawn(move || {
            use bm_render::Media;
            let a = e.media.audio(&v[0].2);
            let mut move_by = vec![];
            let mut miss = 0;
            for q in &v[1..] {
                match a.as_ref().and_then(|a| e.media.audio(&q.2).and_then(|b| bm_render::sync::offset(a, &b))) { Some(d) => move_by.push((q.0, v[0].1 + d - q.1)), None => miss += 1 }
            }
            let _ = tx.send(Msg::Do(Box::new(move |s: &mut App| {
                let ids: Vec<u64> = move_by.iter().map(|m| m.0).collect();
                if !ids.is_empty() { s.edit_layers("Synchronize Layers by Audio", false, &ids, |l| if let Some(m) = move_by.iter().find(|m| m.0 == l.id) { l.shift(m.1) }) }
                if miss > 0 { s.err(format!("{} layer diselaraskan. {miss} layer tidak punya bagian suara yang cocok.", ids.len())) } else { s.say(format!("{} layer diselaraskan dengan suara layer pertama", ids.len())) }
            })));
        });
    }
    pub fn find_beats(&mut self) {
        let Some(cid) = self.comp else { return };
        if !export::has_audio(&self.proj, cid) { return self.err("Masukkan musik ke komposisi ini dulu") }
        let (p, e, tx) = (self.proj.clone(), self.engine.clone(), self.tx.clone());
        self.pending += 1;
        self.say("Mencari beat...");
        std::thread::spawn(move || {
            let d = p.comp(cid).map_or(0., |c| c.dur);
            let a = bm_render::Renderer::new(&p, &e.media, &e.content).audio(cid, 0., (d * 44_100.) as usize, 44_100);
            let _ = tx.send(Msg::Beats { comp: cid, found: bm_render::beat::detect(&a, 44_100).map(|b| (b.bpm, b.times)) });
        });
    }
    /// Jejerkan layer terpilih, masing-masing sepanjang `every` beat.
    pub fn cut_to_beats(&mut self, every: usize) {
        let ids = self.sel.clone();
        let Some(m) = self.cur().map(|c| c.markers.iter().map(|m| c.snap(m.t)).collect::<Vec<_>>()) else { return };
        let mut n = 0;
        self.edit_comp("Sequence Layers to Beat", false, |c| for (i, id) in ids.iter().enumerate() {
            let (Some(a), end) = (m.get(i * every).copied(), m.get((i + 1) * every).copied().unwrap_or(c.dur)) else { break };
            // Klip pertama dimulai dari awal supaya tidak ada layar kosong sebelum beat pertama.
            let a = if i == 0 { 0. } else { a };
            if let Some(l) = c.layer_mut(*id).filter(|_| end > a) { l.shift(a - l.tin); l.tout = end; n += 1 }
        });
        self.say(format!("{n} klip disusun, ganti gambar tiap {every} beat"));
    }
    pub fn add_template(&mut self, id: &str) {
        let Some(t) = templates::TEMPLATES.iter().find(|t| t.0 == id) else { return };
        let (w, h, fps) = self.cur().map_or((1080, 1920, 30.), |c| (c.w, c.h, c.fps));
        let audio = |i: &u64| self.proj.footage(*i).filter(|f| f.has_audio).map(|f| (*i, f.dur));
        let music = if t.3 { self.items.iter().find_map(audio).or_else(|| self.proj.items.iter().find_map(|i| audio(&i.id))) } else { None };
        let Some(c) = templates::build(id, w, h, fps, music) else { return };
        let (d, inside) = (c.dur, id == "lower" && self.comp.is_some());
        let mut n = 0;
        self.edit(&format!("Template {}", t.1), false, |p| n = p.add(t.1, ItemKind::Comp(c), None));
        if inside {
            // Nama narasumber dipasang di atas video yang sedang dikerjakan.
            self.insert_item(n);
            return self.say("Nama Narasumber ditambahkan. Klik dua kali layernya untuk mengganti teks.");
        }
        self.open_comp(n);
        let _ = d;
        if t.3 && music.is_none() { self.err("Impor sebuah lagu, masukkan ke komposisi ini, lalu pilih lagu itu di efek Audio Spectrum") } else { self.say(format!("{} siap. Klik teksnya di timeline untuk mengganti isinya.", t.1)) }
    }
    pub fn queue_batch(&mut self, table: &batch::Table, dir: &std::path::Path, name: &str) -> Result<usize, String> {
        let (Some(cid), Some(work)) = (self.comp, self.cur().map(|c| c.work)) else { return Err("Buka komposisi dulu".into()) };
        let base = self.path.as_ref().and_then(|p| p.parent()).map(|p| p.to_path_buf());
        let find = |s: &str| {
            let p = std::path::Path::new(s);
            // Jalur relatif dicari dari folder CSV, lalu folder proyek.
            let c = [Some(p.to_path_buf()), Some(dir.join(p)), base.as_ref().map(|b| b.join(p))];
            bm_media::probe(c.iter().flatten().find(|p| p.is_file()).ok_or(format!("berkas {s} tidak ditemukan"))?)
        };
        let format = if bm_media::ffmpeg::available() { export::Format::Mp4H264 } else { export::Format::Gif };
        let mut v = vec![];
        for (i, r) in table.rows.iter().enumerate() {
            let p = batch::apply(&self.proj, &table.head, r, &find).map_err(|e| format!("Baris {}: {e}", i + 2))?;
            let n = batch::output_name(table, i, name);
            let set = export::Settings { format, out: dir.join("hasil").join(format!("{n}.{}", format.ext())), range: work, ..Default::default() };
            v.push(Job { proj: Some(Arc::new(p)), comp: cid, name: n, set, more: vec![], on: true, state: Arc::new(Mutex::new(JobState::Waiting)), prog: Arc::default() });
        }
        let n = v.len();
        self.jobs.extend(v);
        self.show_queue = true;
        Ok(n)
    }

    // ---------- Antrean render ----------
    pub fn queue(&mut self) {
        let (Some(id), Some(c)) = (self.comp, self.cur()) else { return self.err("Buka komposisi yang ingin dirender") };
        let name = self.proj.item(id).map_or("Comp".into(), |i| i.name.clone());
        let dir = self.path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).or_else(|| std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)).unwrap_or_default();
        let mut set = self.job_settings(&self.proj, id, dir);
        set.range = c.work;
        self.jobs.push(Job { proj: None, comp: id, name, set, more: vec![], on: true, state: Arc::new(Mutex::new(JobState::Waiting)), prog: Arc::default() });
        self.show_queue = true;
        if let Some(n) = self.unfinished(id) { self.err(format!("Roto Brush di layer \"{n}\" belum di-Propagate ke seluruh klip. Frame sisanya akan memakai seleksi terdekat.")) }
    }
    pub fn start_jobs(&mut self, ctx: &egui::Context) {
        if self.jobs.iter().any(|j| *j.state.lock().unwrap() == JobState::Running) {
            return;
        }
        self.playing = false;
        let proj = self.proj.clone();
        let list: Vec<_> = self.jobs.iter().filter(|j| j.on && *j.state.lock().unwrap() == JobState::Waiting).map(|j| {
            let mut s: Vec<export::Settings> = std::iter::once(&j.set).chain(&j.more).cloned().collect();
            let proj = j.proj.clone().unwrap_or(proj.clone());
            let range = proj.comp(j.comp).map_or((0., 0.), |c| j.set.rs.range(c));
            s.iter_mut().for_each(|s| { s.range = range; s.rs = j.set.rs.clone() });
            (j.comp, s, j.state.clone(), j.prog.clone(), proj)
        }).collect();
        if let Some(f) = list.first() {
            *f.2.lock().unwrap() = JobState::Running;
        }
        let (ctx, tx, stop, sound) = (ctx.clone(), self.tx.clone(), self.queue_stop.clone(), self.prefs.tpl.sound);
        stop.store(false, Relaxed);
        std::thread::Builder::new().stack_size(32 << 20).spawn(move || {
            for (id, s, st, pr, proj) in list {
                if stop.load(Relaxed) { if *st.lock().unwrap() == JobState::Running { *st.lock().unwrap() = JobState::Waiting } continue }
                *st.lock().unwrap() = JobState::Running;
                let t = std::time::Instant::now();
                let m = bm_media::MediaStore::default();
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| export::render_all(&proj, &m, id, &s, &pr)));
                *st.lock().unwrap() = match r {
                    Ok(Ok(())) => {
                        for s in s.iter().filter(|s| s.om.post > 0).cloned() { let _ = tx.send(Msg::Do(Box::new(move |a| { a.pending += 1; a.post_render(id, &s) }))); }
                        JobState::Done(t.elapsed().as_secs_f32())
                    }
                    Ok(Err(e)) => JobState::Failed(e),
                    Err(_) => JobState::Failed("Renderer berhenti mendadak".into()),
                };
                ctx.request_repaint();
            }
            if sound { crate::queue::beep() }
            // Tombol di taskbar berkedip bila pengguna sedang di aplikasi lain.
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
        }).expect("thread ekspor");
    }
}
/// Tampilkan berkas di pengelola berkas.
pub fn reveal(p: &std::path::Path) {
    let r = if cfg!(windows) {
        let mut a = std::ffi::OsString::from("/select,");
        a.push(p);
        std::process::Command::new("explorer").arg(a).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(p.parent().unwrap_or(p)).spawn()
    };
    drop(r);
}
/// Nama berkas pertama urutan PNG; format lain memakai tujuan apa adanya.
pub fn output_file(s: &export::Settings) -> PathBuf {
    if !s.format.sequence() {
        return s.out.clone();
    }
    s.out.parent().map(|p| p.to_path_buf()).unwrap_or_default()
}
pub fn backup_dir() -> PathBuf {
    config_dir().join("versi")
}
/// Salinan otomatis milik jendela ini.
pub fn session() -> &'static bm_media::backup::Session {
    static S: std::sync::OnceLock<bm_media::backup::Session> = std::sync::OnceLock::new();
    S.get_or_init(|| bm_media::backup::Session::start(&config_dir()))
}
