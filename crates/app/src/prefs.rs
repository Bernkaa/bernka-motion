//! Preferences: halaman-halaman pengaturan dan nilai bawaan yang dipakai saat membuat layer, mengimpor, dan menggambar grid.
use crate::dialogs::window;
use crate::state::*;
use crate::theme::*;
use bm_core::{Layer, LayerKind, Project};
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{atomic::Ordering::Relaxed, Mutex};

/// Folder cache pilihan pengguna, dibaca sebelum jendela dibuka.
pub static CACHE: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct More {
    /// Panjang gambar diam dalam detik; 0 = sepanjang komposisi.
    pub still_len: f64,
    /// Frame rate urutan gambar yang diimpor; 0 = mengikuti komposisi aktif.
    pub seq_fps: f64,
    /// Layer baru mulai di awal komposisi, bukan di waktu sekarang.
    pub at_start: bool,
    /// Alpha yang tidak berlabel: 0 straight, 1 premultiplied hitam, 2 diabaikan, 3 ditebak.
    pub alpha: u8,
    /// Warna label menurut jenis (lihat `KINDS`).
    pub labels: [u8; 10],
    pub grid_px: f64,
    pub grid_sub: u32,
    pub grid_color: [u8; 3],
    pub audio_dev: String,
    pub cache_dir: Option<PathBuf>,
    /// Efek yang baru dipasang tertutup di Effect Controls.
    pub fold_fx: bool,
    /// Allow Scripts to Write Files.
    pub script_write: bool,
    /// Scope yang tampil: waveform, parade, vectorscope, histogram.
    pub scopes: [bool; 4],
    /// Align Layers to Selection.
    pub align_sel: bool,
    pub tips: Vec<crate::more::Tip>,
    /// Banyaknya versi lama yang disimpan di Previous Versions.
    pub keep: usize,
    /// Keyframe posisi baru berupa lintasan lurus.
    pub linear: bool,
    /// Ukuran komposisi baru saat proyek kosong.
    pub comp: [u32; 2],
    pub fps: f64,
}
pub const KINDS: [&str; 10] = ["Composition", "Video", "Audio", "Still", "Folder", "Solid", "Text and Shape", "Camera", "Light", "Null and Adjustment"];
impl Default for More {
    fn default() -> Self { More { still_len: 0., seq_fps: 0., at_start: false, alpha: 0, labels: [5, 1, 9, 10, 7, 2, 8, 4, 12, 0], grid_px: 120., grid_sub: 4, grid_color: [255; 3], audio_dev: String::new(), cache_dir: None, fold_fx: false, script_write: false, scopes: [false, true, true, false], align_sel: false, tips: crate::more::tips(), keep: 20, linear: true, comp: [1920, 1080], fps: 30. } }
}
impl More {
    pub fn item_kind(k: &bm_core::ItemKind) -> usize {
        use bm_core::{FootageKind as F, ItemKind as K};
        match k { K::Comp(_) => 0, K::Folder => 4, K::Footage(f) => match f.kind { F::Video | F::Sequence { .. } => 1, F::Audio => 2, _ => 3 } }
    }
    /// Warna label layer yang baru dibuat.
    pub fn fresh(&self, p: &Project, l: &mut Layer) {
        let it = if let LayerKind::Item(i) = l.kind { p.item(i) } else { None };
        // Label item yang dipilih pengguna ikut ke layernya.
        if let Some(i) = it.filter(|i| i.label > 0) { l.color = i.label - 1; return }
        let k = match &l.kind { LayerKind::Solid if !l.adjustment => 5, LayerKind::Text | LayerKind::Shape => 6, LayerKind::Camera => 7, LayerKind::Light => 8, LayerKind::Item(_) => it.map_or(3, |i| Self::item_kind(&i.kind)), _ => 9 };
        l.color = self.labels[k];
    }
}
const PAGES: [&str; 10] = ["General", "Previews", "Display", "Import", "New Compositions", "Grids & Labels", "Media & Disk Cache", "Audio Hardware", "Auto-Save & Updates", "Scripting"];

impl App {
    pub fn prefs_dialog(&mut self, ctx: &egui::Context) -> bool {
        let mut p = self.prefs.clone();
        let mut clear = false;
        let pid = egui::Id::new("halaman-pref");
        let mut page = ctx.data(|d| d.get_temp::<usize>(pid)).unwrap_or(0);
        let keep = window(ctx, "Preferences", 640., |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| { ui.set_width(160.); for (i, n) in PAGES.iter().enumerate() { if ui.add_sized([156., 24.], egui::SelectableLabel::new(page == i, *n)).clicked() { page = i } } });
                ui.separator();
                ui.vertical(|ui| {
                    ui.set_min_size(egui::vec2(430., 320.));
                    egui::Grid::new(("pf", page)).num_columns(2).spacing([14., 10.]).show(ui, |ui| match page {
                        9 => {
                            ui.label("Scripts");
                            ui.checkbox(&mut p.more.script_write, "Allow Scripts to Write Files").on_hover_text("Mati = skrip tetap bisa mengubah proyek dan membaca berkas, tetapi tidak menulis apa pun ke komputer ini. Nyalakan hanya untuk skrip yang Anda percayai.");
                            ui.end_row();
                            ui.label("Installed Scripts");
                            ui.horizontal(|ui| { ui.label(format!("{}", crate::script::installed().len())); if ui.button("Open Folder").clicked() { crate::script::open_folder() } });
                            ui.end_row();
                        }
                        0 => {
                            ui.label("UI Scale");
                            ui.horizontal(|ui| for (z, n) in [(0.85, "Small"), (1., "Normal"), (1.2, "Large"), (1.4, "Extra Large")] { if ui.selectable_label((p.zoom - z).abs() < 0.03, n).clicked() { p.zoom = z; ctx.set_zoom_factor(z) } });
                            ui.end_row();
                            ui.label("New Layers");
                            ui.vertical(|ui| {
                                ui.checkbox(&mut p.more.at_start, "Create Layers at Composition Start Time").on_hover_text("Mati = footage baru diletakkan di waktu sekarang");
                                ui.checkbox(&mut p.more.fold_fx, "Collapse New Effects in Effect Controls");
                                ui.checkbox(&mut p.more.linear, "Default Spatial Interpolation to Linear").on_hover_text("Mati = lintasan Position yang baru dibuat langsung melengkung halus seperti bawaan After Effects");
                            });
                            ui.end_row();
                            ui.label("FFmpeg Folder");
                            ui.horizontal(|ui| {
                                ui.label(p.ffmpeg.as_ref().map_or("Default".into(), |d| d.display().to_string()));
                                if ui.button("Browse...").clicked() { if let Some(d) = rfd::FileDialog::new().pick_folder() { p.ffmpeg = Some(d) } }
                                if p.ffmpeg.is_some() && ui.button("Use Default").clicked() { p.ffmpeg = None }
                            });
                            ui.end_row();
                            ui.label("");
                            ui.add(egui::Label::new(RichText::new("Membaca video dan membuat MP4, MOV, WebM. Sudah disertakan di installer Windows; pilih folder lain hanya bila ingin versi sendiri.").small().color(MUTED)).wrap());
                            ui.end_row();
                        }
                        1 => {
                            ui.label("Rendering");
                            ui.vertical(|ui| {
                                ui.checkbox(&mut p.gpu, "GPU Acceleration").on_hover_text("Dipakai hanya bila hasilnya sama dengan CPU dan lebih cepat di komputer ini. Pemeriksaan berjalan sendiri sekali setiap aplikasi dibuka.");
                                ui.add(egui::Label::new(RichText::new(bm_render::gpu::status()).small().color(MUTED)).wrap());
                            });
                            ui.end_row();
                            ui.label("Video Decoding");
                            ui.checkbox(&mut p.hw, "Hardware Accelerated Decoding").on_hover_text("Video dibuka oleh kartu grafis. Coba nyalakan untuk video 4K; matikan bila gambarnya rusak atau justru lebih lambat.");
                            ui.end_row();
                            ui.label("Preview Memory");
                            ui.add(egui::Slider::new(&mut p.cache_mb, 256..=16384).logarithmic(true).suffix(" MB"));
                            ui.end_row();
                            ui.label("");
                            if ui.button(format!("Empty Memory Cache ({} MB)", self.engine.bytes() >> 20)).clicked() { clear = true }
                            ui.end_row();
                        }
                        2 => {
                            if cfg!(windows) { ui.label("Graphics"); ui.checkbox(&mut p.opengl, "Use OpenGL").on_hover_text("Nyalakan hanya bila tampilan rusak atau berkedip. Berlaku setelah aplikasi dibuka ulang."); ui.end_row(); }
                            ui.label("Timeline Columns");
                            ui.label(RichText::new("Klik kanan judul kolom di Timeline untuk memilih kolom yang tampil.").small().color(MUTED));
                            ui.end_row();
                        }
                        3 => {
                            ui.label("Still Footage");
                            ui.horizontal(|ui| {
                                if ui.radio(p.more.still_len == 0., "Length of Composition").clicked() { p.more.still_len = 0. }
                                if ui.radio(p.more.still_len > 0., "Duration").clicked() && p.more.still_len == 0. { p.more.still_len = 5. }
                                if p.more.still_len > 0. { ui.add(egui::DragValue::new(&mut p.more.still_len).range(0.04..=3600.).speed(0.05).suffix(" s")); }
                            });
                            ui.end_row();
                            ui.label("Sequence Footage");
                            ui.horizontal(|ui| {
                                let mut own = p.more.seq_fps > 0.;
                                if ui.checkbox(&mut own, "Fixed frame rate").on_hover_text("Mati = mengikuti komposisi yang sedang dibuka").changed() { p.more.seq_fps = if own { 30. } else { 0. } }
                                if own { ui.add(egui::DragValue::new(&mut p.more.seq_fps).range(1. ..=240.).speed(0.1).suffix(" fps")); }
                            });
                            ui.end_row();
                            ui.label("Unlabeled Alpha As");
                            let l = ["Straight (Unmatted)", "Premultiplied (Matted with Black)", "Ignore Alpha", "Guess"];
                            egui::ComboBox::from_id_salt("al").selected_text(l[p.more.alpha.min(3) as usize]).width(240.).show_ui(ui, |ui| for (i, n) in l.iter().enumerate() { ui.selectable_value(&mut p.more.alpha, i as u8, *n); });
                            ui.end_row();
                        }
                        4 => {
                            ui.label("Size");
                            ui.horizontal(|ui| { ui.add(egui::DragValue::new(&mut p.more.comp[0]).range(4..=16384)); ui.label("x"); ui.add(egui::DragValue::new(&mut p.more.comp[1]).range(4..=16384)); });
                            ui.end_row();
                            ui.label("Frame Rate");
                            ui.add(egui::DragValue::new(&mut p.more.fps).range(1. ..=240.).speed(0.1).max_decimals(3).suffix(" fps"));
                            ui.end_row();
                            ui.label("");
                            ui.add(egui::Label::new(RichText::new("Dipakai untuk komposisi pertama sebuah proyek. Komposisi berikutnya mengikuti yang sedang dibuka.").small().color(MUTED)).wrap());
                            ui.end_row();
                        }
                        5 => {
                            ui.label("Gridline Every");
                            ui.horizontal(|ui| { ui.add(egui::DragValue::new(&mut p.more.grid_px).range(4. ..=4000.).suffix(" px")); ui.label("Subdivisions"); ui.add(egui::DragValue::new(&mut p.more.grid_sub).range(1..=32)); ui.color_edit_button_srgb(&mut p.more.grid_color); });
                            ui.end_row();
                            for (i, n) in KINDS.iter().enumerate() {
                                ui.label(format!("{n} Label"));
                                ui.horizontal(|ui| for (k, c) in LABELS.iter().enumerate() {
                                    let (b, r) = ui.allocate_exact_size(egui::vec2(15., 15.), egui::Sense::click());
                                    ui.painter().rect_filled(b.shrink(1.), 2., *c);
                                    if p.more.labels[i] as usize == k { ui.painter().rect_stroke(b, 3., egui::Stroke::new(2f32, TEXT)); }
                                    if r.clicked() { p.more.labels[i] = k as u8 }
                                });
                                ui.end_row();
                            }
                        }
                        6 => {
                            ui.label("Disk Cache");
                            ui.horizontal(|ui| {
                                ui.add(egui::Slider::new(&mut p.disk_gb, 0..=200).logarithmic(true).smallest_positive(1.).custom_formatter(|v, _| if v < 1. { "Off".into() } else { format!("{v:.0} GB") }));
                                if ui.button(format!("Empty ({} MB)", self.engine.disk.bytes() >> 20)).clicked() { self.engine.disk.clear(); clear = true }
                            });
                            ui.end_row();
                            ui.label("Cache Folder");
                            ui.vertical(|ui| {
                                ui.add(egui::Label::new(RichText::new(p.more.cache_dir.as_ref().map_or_else(|| "Default".to_string(), |d| d.display().to_string())).font(mono(11.))).truncate());
                                ui.horizontal(|ui| {
                                    if ui.button("Choose Folder...").clicked() { if let Some(d) = rfd::FileDialog::new().pick_folder() { p.more.cache_dir = Some(d) } }
                                    if p.more.cache_dir.is_some() && ui.button("Use Default").clicked() { p.more.cache_dir = None }
                                });
                                ui.label(RichText::new("Folder baru dipakai setelah aplikasi dibuka ulang.").small().color(MUTED));
                            });
                            ui.end_row();
                        }
                        7 => {
                            ui.label("Output Device");
                            let id = egui::Id::new("perangkat-suara");
                            let l = ui.data(|d| d.get_temp::<Vec<String>>(id)).unwrap_or_else(|| { let v = crate::engine::AudioOut::devices(); ui.data_mut(|d| d.insert_temp(id, v.clone())); v });
                            egui::ComboBox::from_id_salt("ad").selected_text(if p.more.audio_dev.is_empty() { "System Default".to_string() } else { p.more.audio_dev.clone() }).width(260.).show_ui(ui, |ui| {
                                ui.selectable_value(&mut p.more.audio_dev, String::new(), "System Default");
                                for n in l { ui.selectable_value(&mut p.more.audio_dev, n.clone(), n); }
                            });
                            ui.end_row();
                            ui.label("Sample Rate");
                            ui.label(format!("{} kHz", self.audio.rate as f32 / 1000.));
                            ui.end_row();
                        }
                        _ => {
                            ui.label("Auto-Save");
                            ui.add(egui::DragValue::new(&mut p.autosave_min).range(0..=60).custom_formatter(|v, _| if v == 0. { "Off".into() } else { format!("tiap {v} menit") }));
                            ui.end_row();
                            ui.label("Maximum Project Versions");
                            ui.add(egui::DragValue::new(&mut p.more.keep).range(1..=200)).on_hover_text("Versi lama yang disimpan tiap proyek, lihat File > Previous Versions");
                            ui.end_row();
                            ui.label("Updates");
                            ui.checkbox(&mut p.auto_update, "Install automatically").on_hover_text("Versi baru diunduh di latar belakang dan dipasang saat aplikasi ditutup.");
                            ui.end_row();
                        }
                    });
                });
            });
        });
        ctx.data_mut(|d| d.insert_temp(pid, page));
        if clear { self.engine.clear(); self.stale() }
        if serde_json::to_string(&p).ok() != serde_json::to_string(&self.prefs).ok() {
            if p.disk_gb != self.prefs.disk_gb { self.engine.disk.set_limit((p.disk_gb as u64) << 30) }
            if p.hw != self.prefs.hw { bm_media::ffmpeg::HW.store(p.hw, Relaxed); self.engine.media.clear() }
            if p.gpu != self.prefs.gpu { bm_render::gpu::set_enabled(p.gpu); self.engine.clear(); self.stale() }
            if p.more.audio_dev != self.prefs.more.audio_dev { self.playing = false; self.audio.sh.silence(); self.audio = crate::engine::AudioOut::new(&p.more.audio_dev); self.audio_key = None }
            self.engine.limit.store(p.cache_mb << 20, Relaxed);
            bm_media::ffmpeg::set_dir(p.ffmpeg.clone());
            self.prefs = p;
            self.prefs.save();
        }
        keep
    }
}
