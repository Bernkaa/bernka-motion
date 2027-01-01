//! Render Queue: Render Settings, Output Module, templat, jeda, perkiraan sisa waktu, dan tindakan sesudah render.
use crate::dialogs::{primary, window};
use crate::state::*;
use crate::theme::*;
use bm_core::Project;
use bm_media::export::{Format, OutMod, RenderSet, Settings};
use eframe::egui::{self, RichText, Ui};
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;

/// Templat milik pengguna; yang bawaan ada di `render_tpl` dan `out_tpl`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Templates {
    pub render: Vec<(String, RenderSet)>,
    pub out: Vec<(String, OutTpl)>,
    /// Templat yang dipakai saat komposisi baru masuk antrean.
    pub render_def: String,
    pub out_def: String,
    /// Pola nama berkas, misalnya `[compName]_[width]x[height]`.
    pub name: String,
    pub sound: bool,
}
impl Default for Templates {
    fn default() -> Self { Templates { render: vec![], out: vec![], render_def: "Best Settings".into(), out_def: String::new(), name: "[compName]".into(), sound: true } }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutTpl { pub format: Format, pub scale: f32, pub quality: u32, pub alpha: bool, pub audio: bool, pub om: OutMod }
impl OutTpl {
    fn of(s: &Settings) -> Self { OutTpl { format: s.format, scale: s.scale, quality: s.quality, alpha: s.alpha, audio: s.audio, om: s.om.clone() } }
    pub fn put(&self, s: &mut Settings) {
        s.out.set_extension(self.format.ext());
        (s.format, s.scale, s.quality, s.alpha, s.audio, s.om) = (self.format, self.scale, self.quality, self.alpha, self.audio, self.om.clone());
    }
}
impl Templates {
    pub fn renders(&self) -> Vec<(String, RenderSet)> {
        let d = RenderSet::default();
        [("Best Settings", d.clone()), ("Current Settings", RenderSet { ..d.clone() }), ("Draft Settings", RenderSet { quality: 2, motion_blur: 2, frame_blend: 1, ..d.clone() }), ("Multi-Machine Settings", RenderSet { skip: true, ..d })]
            .into_iter().map(|(n, s)| (n.to_string(), s)).chain(self.render.iter().cloned()).collect()
    }
    pub fn outs(&self) -> Vec<(String, OutTpl)> {
        let b = |format, alpha| OutTpl { format, scale: 1., quality: 18, alpha, audio: true, om: OutMod::default() };
        let a = |mut t: OutTpl| { t.om.channels = 1; t };
        [("H.264 - Match Render Settings", b(Format::Mp4H264, false)), ("High Quality", b(Format::ProRes422Hq, false)), ("High Quality with Alpha", b(Format::MovProRes, true)), ("Lossless", b(Format::Avi, false)), ("Lossless with Alpha", b(Format::MovAnim, true)),
            ("Alpha Only", a(b(Format::MovProRes, false))), ("PNG Sequence with Alpha", b(Format::PngSeq, true)), ("TIFF Sequence with Alpha", b(Format::TiffSeq, true)), ("OpenEXR Sequence", b(Format::ExrSeq, true)), ("Audio Only - WAV", b(Format::Wav, false)), ("Audio Only - MP3", b(Format::Mp3, false)), ("Animated GIF", b(Format::Gif, false))]
            .into_iter().map(|(n, s)| (n.to_string(), s)).chain(self.out.iter().cloned()).collect()
    }
    fn render_name(&self, r: &RenderSet) -> String {
        let bare = RenderSet { span: 0, custom: (0., 0.), ..r.clone() };
        self.renders().into_iter().find(|t| RenderSet { span: 0, custom: (0., 0.), ..t.1.clone() } == bare).map_or("Custom".into(), |t| t.0)
    }
    fn out_name(&self, s: &Settings) -> String { let o = OutTpl::of(s); self.outs().into_iter().find(|t| t.1 == o).map_or(format!("Custom: {}", s.format.label()), |t| t.0) }
}
/// Isi pola nama berkas.
pub fn file_name(pat: &str, p: &Project, comp: u64, proj: &str, s: &Settings) -> String {
    let Some(c) = p.comp(comp) else { return "hasil".into() };
    let r = s.rs.range(c);
    let n = p.item(comp).map_or("", |i| &i.name);
    let t = [("[compName]", n.to_string()), ("[projectName]", proj.into()), ("[width]", ((c.w as f32 * s.scale) as u32).to_string()), ("[height]", ((c.h as f32 * s.scale) as u32).to_string()), ("[frameRate]", format!("{}", (c.fps * 100.).round() / 100.)),
        ("[startFrame]", c.frame_of(r.0).to_string()), ("[endFrame]", (c.frame_of(r.1) - 1).max(0).to_string()), ("[fileExtension]", s.format.ext().into())]
        .iter().fold(pat.to_string(), |a, (k, v)| a.replace(k, v));
    let o: String = t.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let o = o.trim().trim_end_matches('.').to_string();
    if o.is_empty() { "hasil".into() } else { o }
}
pub fn beep() {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        extern "system" { fn MessageBeep(t: u32) -> i32; }
        // SAFETY: fungsi Win32 tanpa pointer.
        unsafe { MessageBeep(0x40); }
    }
}
fn time(s: f64) -> String { let s = s.max(0.).round() as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
fn combo(ui: &mut Ui, id: &str, v: &mut u8, l: &[&str]) {
    egui::ComboBox::from_id_salt(id).selected_text(*l.get(*v as usize).unwrap_or(&"")).width(190.).show_ui(ui, |ui| for (i, n) in l.iter().enumerate() { ui.selectable_value(v, i as u8, *n); });
}
/// Formulir Render Settings; dipakai juga oleh editor templat.
fn render_form(ui: &mut Ui, r: &mut RenderSet, c: Option<&bm_core::Comp>) {
    egui::Grid::new("rs").num_columns(2).spacing([14., 9.]).show(ui, |ui| {
        ui.label("Quality"); combo(ui, "q", &mut r.quality, &["Current Settings", "Best", "Draft", "Wireframe"]); ui.end_row();
        ui.label("Proxy Use"); combo(ui, "px", &mut r.proxy, &["Use No Proxies", "Use All Proxies"]); ui.end_row();
        ui.label("Effects"); combo(ui, "fx", &mut r.effects, &["Current Settings", "All On", "All Off"]); ui.end_row();
        ui.label("Solo Switches"); combo(ui, "so", &mut r.solo, &["Current Settings", "All Off"]); ui.end_row();
        ui.label("Guide Layers"); combo(ui, "gd", &mut r.guides, &["All Off", "Current Settings"]); ui.end_row();
        ui.label("Frame Blending"); combo(ui, "fb", &mut r.frame_blend, &["Current Settings", "Off for All Layers"]); ui.end_row();
        ui.label("Motion Blur"); combo(ui, "mb", &mut r.motion_blur, &["Current Settings", "On for Checked Layers", "Off for All Layers"]); ui.end_row();
        ui.label("Time Span"); combo(ui, "ts", &mut r.span, &["Work Area Only", "Length of Comp", "Custom"]); ui.end_row();
        if r.span == 2 {
            ui.label("");
            ui.horizontal(|ui| {
                let d = c.map_or(86_400., |c| c.dur);
                if r.custom.1 <= r.custom.0 { r.custom = c.map_or((0., 1.), |c| c.work) }
                ui.label("Start"); ui.add(egui::DragValue::new(&mut r.custom.0).range(0. ..=d).speed(0.02).suffix(" s"));
                ui.label("End"); ui.add(egui::DragValue::new(&mut r.custom.1).range(0. ..=d).speed(0.02).suffix(" s"));
            });
            ui.end_row();
        }
        ui.label("Frame Rate");
        ui.horizontal(|ui| {
            let own = r.fps == 0.;
            if ui.radio(own, c.map_or("Use comp's frame rate".to_string(), |c| format!("Use comp's frame rate ({})", (c.fps * 1000.).round() / 1000.))).clicked() { r.fps = 0. }
            if ui.radio(!own, "Use this frame rate").clicked() && own { r.fps = c.map_or(30., |c| c.fps) }
            if r.fps > 0. { ui.add(egui::DragValue::new(&mut r.fps).range(1. ..=240.).speed(0.1)); }
        });
        ui.end_row();
        ui.label("Options"); ui.checkbox(&mut r.skip, "Skip existing files").on_hover_text("Hanya untuk urutan gambar. Beberapa komputer bisa merender ke folder yang sama."); ui.end_row();
    });
}
fn out_form(ui: &mut Ui, s: &mut Settings, size: Option<(u32, u32)>) {
    egui::Grid::new("om").num_columns(2).spacing([14., 9.]).show(ui, |ui| {
        ui.label("Format");
        let old = s.format;
        egui::ComboBox::from_id_salt("f").selected_text(old.label()).width(240.).height(420.).show_ui(ui, |ui| for (f, n, _) in Format::ALL { ui.selectable_value(&mut s.format, *f, *n); });
        if s.format != old { s.out.set_extension(s.format.ext()); }
        ui.end_row();
        ui.label("Post-Render Action"); combo(ui, "pa", &mut s.om.post, &["None", "Import", "Import & Replace Usage", "Set Proxy"]); ui.end_row();
        if !s.format.sound_only() {
            ui.label("Channels");
            ui.horizontal(|ui| {
                let mut v = if s.om.channels == 1 { 1 } else if s.alpha && s.format.alpha() { 2 } else { 0 };
                let l = ["RGB", "Alpha", "RGB + Alpha"];
                egui::ComboBox::from_id_salt("ch").selected_text(l[v]).width(190.).show_ui(ui, |ui| for (i, n) in l.iter().enumerate() { if i < 2 || s.format.alpha() { ui.selectable_value(&mut v, i, *n); } });
                (s.om.channels, s.alpha) = (u8::from(v == 1), v == 2);
            });
            ui.end_row();
            if s.alpha && s.format != Format::ExrSeq {
                ui.label("Color");
                ui.horizontal(|ui| { ui.radio_value(&mut s.om.premul, true, "Premultiplied (Matted)"); ui.radio_value(&mut s.om.premul, false, "Straight (Unmatted)"); });
                ui.end_row();
            }
            if s.format.lossy() {
                ui.label("Quality");
                ui.horizontal(|ui| {
                    if ui.radio(s.om.kbps == 0, "CRF").on_hover_text("Makin kecil makin bagus dan makin besar berkasnya").clicked() { s.om.kbps = 0 }
                    if s.om.kbps == 0 { ui.add(egui::DragValue::new(&mut s.quality).range(0..=51)); }
                    if ui.radio(s.om.kbps > 0, "Bit Rate").clicked() && s.om.kbps == 0 { s.om.kbps = 12_000 }
                    if s.om.kbps > 0 { let mut m = s.om.kbps as f64 / 1000.; if ui.add(egui::DragValue::new(&mut m).range(0.1..=400.).speed(0.1).suffix(" Mbps")).changed() { s.om.kbps = (m * 1000.) as u32 } }
                });
                ui.end_row();
            }
            if s.format == Format::JpgSeq { ui.label("Quality"); let mut q = 100 - s.quality.min(51) * 100 / 60; if ui.add(egui::Slider::new(&mut q, 15..=100)).changed() { s.quality = (100 - q) * 60 / 100 } ui.end_row(); }
            if matches!(s.format, Format::PngSeq | Format::PngSeq16) { ui.label("Compression"); combo(ui, "pz", &mut s.om.png, &["Fastest", "Normal", "Smallest"]); ui.end_row(); }
            if s.format.sequence() {
                ui.label("Starting #");
                ui.horizontal(|ui| {
                    let mut own = s.om.first < 0;
                    if ui.checkbox(&mut own, "Use Comp Frame Number").changed() { s.om.first = if own { -1 } else { 0 } }
                    if !own { ui.add(egui::DragValue::new(&mut s.om.first).range(0..=9_999_999)); }
                });
                ui.end_row();
            }
            ui.label("Resize");
            ui.vertical(|ui| {
                let sc = [(1., "Full"), (0.5, "Half"), (1. / 3., "Third"), (0.25, "Quarter"), (2., "2x")];
                ui.horizontal(|ui| { ui.label("Resolution"); egui::ComboBox::from_id_salt("sc").selected_text(sc.iter().find(|x| (x.0 - s.scale).abs() < 0.01).map_or("Custom", |x| x.1)).width(90.).show_ui(ui, |ui| for (v, n) in sc { ui.selectable_value(&mut s.scale, v, n); }); });
                let mut on = s.om.resize.is_some();
                if ui.checkbox(&mut on, "Resize to").changed() { s.om.resize = on.then(|| size.map_or([1920, 1080], |z| [z.0, z.1])) }
                if let Some(r) = &mut s.om.resize {
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut r[0]).range(2..=16384)); ui.label("x"); ui.add(egui::DragValue::new(&mut r[1]).range(2..=16384));
                        egui::ComboBox::from_id_salt("rz").selected_text("Preset").width(90.).show_ui(ui, |ui| for (n, a) in [("HD 1280x720", [1280, 720]), ("Full HD 1920x1080", [1920, 1080]), ("UHD 4K 3840x2160", [3840, 2160]), ("Vertikal 1080x1920", [1080, 1920]), ("Kotak 1080x1080", [1080, 1080]), ("Potret 1080x1350", [1080, 1350])] { ui.selectable_value(r, a, n); });
                    });
                }
            });
            ui.end_row();
            ui.label("Crop");
            ui.vertical(|ui| {
                ui.horizontal(|ui| for (i, n) in ["Top", "Left", "Bottom", "Right"].into_iter().enumerate() { ui.label(n); ui.add(egui::DragValue::new(&mut s.om.crop[i]).range(0..=16384)); });
                if let Some(z) = size { let c = s.om.crop; if c != [0; 4] { let (w, h) = ((z.0 as f32 * s.scale) as i64 - (c[1] + c[3]) as i64, (z.1 as f32 * s.scale) as i64 - (c[0] + c[2]) as i64); ui.label(RichText::new(if w < 2 || h < 2 { "Potongannya melebihi gambar".into() } else { format!("Final Size: {w} x {h}") }).small().color(if w < 2 || h < 2 { ROSE } else { MUTED })); } }
            });
            ui.end_row();
        }
        if s.format.sound_only() || s.format.needs_ffmpeg() && !s.format.sequence() {
            ui.label("Audio");
            ui.horizontal(|ui| {
                if !s.format.sound_only() { ui.checkbox(&mut s.audio, "Audio Output"); }
                if s.audio || s.format.sound_only() {
                    egui::ComboBox::from_id_salt("ar").selected_text(format!("{} kHz", s.om.rate as f32 / 1000.)).width(90.).show_ui(ui, |ui| for r in [22_050, 32_000, 44_100, 48_000, 96_000] { ui.selectable_value(&mut s.om.rate, r, format!("{} kHz", r as f32 / 1000.)); });
                    ui.selectable_value(&mut s.om.mono, false, "Stereo"); ui.selectable_value(&mut s.om.mono, true, "Mono");
                }
            });
            ui.end_row();
        }
    });
}
/// Lipatan yang sedang dibuka di antrean dan dialog pengaturannya.
#[derive(Default)]
pub struct QueueUi {
    pub edit: Option<Edit>,
    pub names: String,
    pub tpl: Option<(bool, usize)>,
}
pub struct Edit { pub job: usize, pub module: usize, pub render: bool, pub set: Settings }

impl App {
    pub fn queue_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.);
        let states: Vec<JobState> = self.jobs.iter().map(|j| j.state.lock().unwrap().clone()).collect();
        let running = states.contains(&JobState::Running);
        ui.horizontal(|ui| {
            let wait = self.jobs.iter().zip(&states).any(|(j, s)| *s == JobState::Waiting && j.on);
            if running {
                let j = self.jobs.iter().zip(&states).find(|j| *j.1 == JobState::Running).map(|j| j.0.prog.clone());
                let paused = j.as_ref().is_some_and(|j| j.pause.load(Relaxed));
                if ui.button(if paused { "Continue" } else { "Pause" }).clicked() { if let Some(j) = &j { j.pause.store(!paused, Relaxed) } }
                if ui.button("Stop").clicked() { self.queue_stop.store(true, Relaxed); if let Some(j) = &j { j.cancel.store(true, Relaxed) } }
            } else if ui.add_enabled(wait, egui::Button::new(RichText::new("Render").color(BG)).fill(EMBER)).clicked() { self.start_jobs(ui.ctx()) }
            if ui.button("Add Current Comp").clicked() { self.queue() }
            if ui.button("Clear Completed").clicked() { self.jobs.retain(|j| matches!(*j.state.lock().unwrap(), JobState::Waiting | JobState::Running)) }
            ui.menu_button("Templates", |ui| {
                if ui.button("Render Settings...").clicked() { self.qui.tpl = Some((true, 0)); ui.close_menu() }
                if ui.button("Output Module...").clicked() { self.qui.tpl = Some((false, 0)); ui.close_menu() }
            });
            if ui.checkbox(&mut self.prefs.tpl.sound, "Play sound when finished").changed() { self.prefs.save() }
            if !crate::panels::bm_ffmpeg(ui) { ui.label(RichText::new("FFmpeg belum ditemukan. GIF, urutan gambar, dan WAV tetap bisa dirender.").color(ROSE)); if ui.button("FFmpeg Settings").clicked() { self.dialog = Some(Dialog::Prefs) } }
        });
        ui.separator();
        let (mut del, mut dup, mut mv, mut open) = (None, None, None, None);
        let tpl = self.prefs.tpl.clone();
        let proj = self.proj.clone();
        let pname = self.path.as_ref().and_then(|p| p.file_stem()).map_or("Untitled".into(), |n| n.to_string_lossy().into_owned());
        let n = self.jobs.len();
        let mut save_tpl = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if self.jobs.is_empty() { ui.label(RichText::new("Antrean kosong. Tekan Ctrl+M di sebuah komposisi untuk menambahkannya.").color(MUTED)); }
            for (i, j) in self.jobs.iter_mut().enumerate() {
                let st = states[i].clone();
                let edit = st == JobState::Waiting;
                let p = j.proj.as_ref().unwrap_or(&proj);
                let comp = p.comp(j.comp);
                egui::Frame::none().fill(RAISED).rounding(5.).inner_margin(8.).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.add_enabled(edit, egui::Checkbox::without_text(&mut j.on)).on_hover_text("Render");
                        ui.label(RichText::new(format!("{}", i + 1)).color(MUTED));
                        ui.label(RichText::new(&j.name).strong());
                        ui.label(RichText::new(match &st { JobState::Waiting => if j.on { "Queued" } else { "Unqueued" }, JobState::Running => if j.prog.pause.load(Relaxed) { "Paused" } else { "Rendering" }, JobState::Done(_) => "Done", JobState::Failed(e) if e == "Dibatalkan" => "User Stopped", JobState::Failed(_) => "Failed" }).color(MUTED));
                        ui.add_enabled_ui(edit, |ui| {
                            ui.label("Render Settings:");
                            if ui.link(tpl.render_name(&j.set.rs)).clicked() { open = Some(Edit { job: i, module: 0, render: true, set: j.set.clone() }) }
                            ui.menu_button(ic::CARET_DOWN, |ui| for (n, r) in tpl.renders() { if ui.button(n).clicked() { let (s, c) = (j.set.rs.span, j.set.rs.custom); j.set.rs = RenderSet { span: if r.span == 0 { s } else { r.span }, custom: c, ..r }; ui.close_menu() } });
                            if let Some(c) = comp { let r = j.set.rs.range(c); ui.label(RichText::new(format!("{}  ({:.2} s)", ["Work Area", "Length of Comp", "Custom"][(j.set.rs.span as usize).min(2)], r.1 - r.0)).small().color(MUTED)); }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if st != JobState::Running {
                                if ui.button(ic::X).on_hover_text("Remove").clicked() { del = Some(i) }
                                if ui.button(ic::COPY).on_hover_text("Duplicate").clicked() { dup = Some(i) }
                                if ui.add_enabled(i + 1 < n, egui::Button::new(ic::ARROW_DOWN)).clicked() { mv = Some((i, i + 1)) }
                                if ui.add_enabled(i > 0, egui::Button::new(ic::ARROW_UP)).clicked() { mv = Some((i, i - 1)) }
                            }
                        });
                    });
                    let mut drop = None;
                    let total = j.more.len() + 1;
                    for k in 0..total {
                        let s = if k == 0 { &mut j.set } else { &mut j.more[k - 1] };
                        ui.add_enabled_ui(edit, |ui| ui.horizontal(|ui| {
                            ui.add_space(18.);
                            ui.label("Output Module:");
                            if ui.link(tpl.out_name(s)).clicked() { open = Some(Edit { job: i, module: k, render: false, set: s.clone() }) }
                            ui.menu_button(ic::CARET_DOWN, |ui| for (n, t) in tpl.outs() { if ui.button(n).clicked() { t.put(s); ui.close_menu() } });
                            ui.label("Output To:");
                            let file = s.out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            if ui.link(&file).on_hover_text(s.out.display().to_string()).clicked() { if let Some(f) = rfd::FileDialog::new().set_directory(s.out.parent().unwrap_or(std::path::Path::new("."))).set_file_name(&file).add_filter(s.format.label(), &[s.format.ext()]).save_file() { s.out = f } }
                            ui.menu_button(ic::CARET_DOWN, |ui| {
                                for (n, t) in [("Comp Name", "[compName]"), ("Comp and Dimensions", "[compName]_[width]x[height]"), ("Comp and Frame Range", "[compName]_[startFrame]-[endFrame]"), ("Project and Comp Name", "[projectName]_[compName]"), ("Comp, Dimensions and Frame Rate", "[compName]_[width]x[height]_[frameRate]fps")] {
                                    if ui.button(n).clicked() { let f = file_name(t, p, j.comp, &pname, s); s.out.set_file_name(format!("{f}.{}", s.format.ext())); save_tpl = Some(t.to_string()); ui.close_menu() }
                                }
                            });
                            if k + 1 == total && ui.small_button(ic::PLUS).on_hover_text("Add Output Module. Tiap frame tetap dirender sekali").clicked() { drop = Some((k, true)) }
                            if k > 0 && ui.small_button(ic::MINUS).clicked() { drop = Some((k, false)) }
                        }));
                    }
                    match drop {
                        Some((k, true)) => {
                            let mut s = if k == 0 { j.set.clone() } else { j.more[k - 1].clone() };
                            s.format = if s.format == Format::Gif { Format::PngSeq } else { Format::Gif };
                            s.om = OutMod::default();
                            let n = s.out.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            s.out.set_file_name(format!("{n} {}.{}", j.more.len() + 2, s.format.ext()));
                            j.more.push(s);
                        }
                        Some((k, false)) => { j.more.remove(k - 1); }
                        None => {}
                    }
                    match &st {
                        JobState::Waiting => {}
                        JobState::Running => {
                            let (a, b) = (j.prog.done.load(Relaxed), j.prog.total.load(Relaxed).max(1));
                            // Kecepatan dihitung dari waktu yang benar-benar dipakai merender, tanpa masa jeda.
                            let id = egui::Id::new(("eta", std::sync::Arc::as_ptr(&j.prog) as usize));
                            let now = ui.input(|i| i.time);
                            let (mut used, last): (f64, f64) = ui.data(|d| d.get_temp(id)).unwrap_or((0., now));
                            if !j.prog.pause.load(Relaxed) { used += now - last }
                            ui.data_mut(|d| d.insert_temp(id, (used, now)));
                            let left = if a > 1 { format!("  Est. Remain {}", time(used / a as f64 * (b - a) as f64)) } else { String::new() };
                            ui.label(RichText::new(format!("{a} / {b}   Elapsed {}{left}", time(used))).font(mono(11.)));
                            ui.add(egui::ProgressBar::new(a as f32 / b as f32).fill(EMBER).desired_height(6.));
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                        }
                        JobState::Done(s) => { let f = output_file(&j.set); ui.horizontal(|ui| { ui.label(RichText::new(format!("{} Render Time {}", ic::CHECK, time(*s as f64))).color(MINT)); if ui.button(format!("{}  Reveal in Explorer", ic::FOLDER_OPEN)).clicked() { reveal(&f) } }); }
                        JobState::Failed(e) => { ui.horizontal_wrapped(|ui| { ui.label(RichText::new(e).color(ROSE)); if ui.button("Retry").clicked() { j.prog = Default::default(); *j.state.lock().unwrap() = JobState::Waiting } }); }
                    }
                });
            }
        });
        if let Some(t) = save_tpl { self.prefs.tpl.name = t; self.prefs.save() }
        if let Some((a, b)) = mv { self.jobs.swap(a, b) }
        if let Some(i) = dup {
            let j = &self.jobs[i];
            let mut set = j.set.clone();
            let more: Vec<Settings> = j.more.clone();
            let bump = |s: &mut Settings| { let n = s.out.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(); s.out.set_file_name(format!("{n}_2.{}", s.format.ext())) };
            bump(&mut set);
            let more = more.into_iter().map(|mut s| { bump(&mut s); s }).collect();
            let j = Job { proj: j.proj.clone(), comp: j.comp, name: j.name.clone(), set, more, on: true, state: std::sync::Arc::new(std::sync::Mutex::new(JobState::Waiting)), prog: Default::default() };
            self.jobs.insert(i + 1, j);
        }
        if let Some(i) = del { self.jobs.remove(i); }
        if open.is_some() { self.qui.edit = open; self.qui.names.clear() }
        self.queue_dialogs(ui.ctx());
    }
    fn queue_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(mut e) = self.qui.edit.take() {
            let comp = self.jobs.get(e.job).and_then(|j| j.proj.as_ref().unwrap_or(&self.proj).comp(j.comp).cloned());
            let (mut ok, mut save) = (false, false);
            let keep = window(ctx, if e.render { "Render Settings" } else { "Output Module Settings" }, 480., |ui| {
                if e.render { render_form(ui, &mut e.set.rs, comp.as_ref()) } else { out_form(ui, &mut e.set, comp.as_ref().map(|c| (c.w, c.h))) }
                ui.add_space(10.);
                ui.horizontal(|ui| {
                    ok = ui.add(primary("OK")).clicked();
                    ui.separator();
                    ui.add(egui::TextEdit::singleline(&mut self.qui.names).hint_text("Nama templat").desired_width(150.));
                    save = ui.add_enabled(!self.qui.names.trim().is_empty(), egui::Button::new("Save as Template")).clicked();
                });
            });
            if save {
                let n = self.qui.names.trim().to_string();
                let t = &mut self.prefs.tpl;
                if e.render { t.render.retain(|x| x.0 != n); t.render.push((n.clone(), e.set.rs.clone())) } else { t.out.retain(|x| x.0 != n); t.out.push((n.clone(), OutTpl::of(&e.set))) }
                self.prefs.save();
                self.say(format!("Templat \"{n}\" disimpan"));
            }
            if ok {
                if let Some(j) = self.jobs.get_mut(e.job) {
                    if e.render { j.set.rs = e.set.rs } else if let Some(s) = if e.module == 0 { Some(&mut j.set) } else { j.more.get_mut(e.module - 1) } { *s = e.set }
                }
            } else if keep { self.qui.edit = Some(e) }
        }
        if let Some((render, _)) = self.qui.tpl {
            let (mut del, mut t) = (None, self.prefs.tpl.clone());
            let keep = window(ctx, if render { "Render Settings Templates" } else { "Output Module Templates" }, 440., |ui| {
                ui.label(RichText::new("Templat bertanda dipakai untuk komposisi yang baru masuk antrean.").small().color(MUTED));
                let names: Vec<String> = if render { t.renders().into_iter().map(|x| x.0).collect() } else { t.outs().into_iter().map(|x| x.0).collect() };
                let own = if render { t.render.len() } else { t.out.len() };
                let d = if render { &mut t.render_def } else { &mut t.out_def };
                if !render && ui.radio(d.is_empty(), "Automatic").clicked() { d.clear() }
                for (i, n) in names.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.radio(d == n, n).clicked() { *d = n.clone() }
                        if i + own >= names.len() && ui.small_button(ic::TRASH).clicked() { del = Some(n.clone()) }
                    });
                }
                if !render { ui.add_space(6.); ui.horizontal(|ui| { ui.label("File Name Template"); ui.text_edit_singleline(&mut t.name).on_hover_text("[compName] [projectName] [width] [height] [frameRate] [startFrame] [endFrame]"); }); }
            });
            if let Some(n) = del { if render { t.render.retain(|x| x.0 != n); if t.render_def == n { t.render_def = "Best Settings".into() } } else { t.out.retain(|x| x.0 != n); if t.out_def == n { t.out_def.clear() } } }
            if t != self.prefs.tpl { self.prefs.tpl = t; self.prefs.save() }
            if !keep { self.qui.tpl = None }
        }
    }
    /// Pengaturan awal untuk komposisi yang baru masuk antrean.
    pub fn job_settings(&self, p: &Project, comp: u64, dir: PathBuf) -> Settings {
        let t = &self.prefs.tpl;
        let mut s = Settings { format: if bm_media::ffmpeg::available() { Format::Mp4H264 } else { Format::Gif }, ..Default::default() };
        if let Some(r) = t.renders().into_iter().find(|r| r.0 == t.render_def) { s.rs = r.1 }
        if let Some(o) = t.outs().into_iter().find(|r| r.0 == t.out_def) { o.1.put(&mut s) }
        let pn = self.path.as_ref().and_then(|p| p.file_stem()).map_or("Untitled".into(), |n| n.to_string_lossy().into_owned());
        s.out = dir.join(format!("{}.{}", file_name(&t.name, p, comp, &pn, &s), s.format.ext()));
        s
    }
    /// Post-Render Action.
    pub fn post_render(&mut self, comp: u64, s: &Settings) {
        let f = if s.format.sequence() { None } else { Some(s.out.clone()) };
        let Some(f) = f else { return self.say("Urutan gambar selesai. Impor foldernya untuk memakainya.") };
        if s.om.post == 3 {
            let o = f.to_string_lossy().into_owned();
            let at = s.range.0;
            // Proxy komposisi: layer yang memakai komposisi ini menampilkan berkas hasil render.
            return self.edit("Set Proxy", false, |p| { if let Some(i) = p.item_mut(comp) { if let bm_core::ItemKind::Comp(c) = &mut i.kind { c.proxy = Some((o, true, at)) } } });
        }
        match bm_media::probe(&f) {
            Ok(ft) => {
                let n = f.file_name().map_or("hasil".into(), |n| n.to_string_lossy().into_owned());
                let repl = s.om.post == 2;
                self.edit("Import", false, |p| {
                    let id = p.add(&n, bm_core::ItemKind::Footage(ft), None);
                    if repl { for c in p.comps().map(|c| c.0).collect::<Vec<_>>() { if let Some(c) = p.comp_mut(c) { for l in &mut c.layers { if l.kind == bm_core::LayerKind::Item(comp) { l.kind = bm_core::LayerKind::Item(id) } } } } }
                });
            }
            Err(e) => self.err(e),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nama_dan_templat() {
        let mut p = Project::default();
        let id = p.add("Judul: A/B", bm_core::ItemKind::Comp(bm_core::Comp::new(640, 360, 25., 4.)), None);
        let s = Settings { scale: 0.5, ..Default::default() };
        assert_eq!(file_name("[compName]_[width]x[height]_[startFrame]-[endFrame]", &p, id, "x", &s), "Judul_ A_B_320x180_0-99");
        assert_eq!(file_name(" . ", &p, id, "x", &s), "hasil");
        let t = Templates::default();
        assert_eq!(t.render_name(&RenderSet::default()), "Best Settings");
        let mut s = Settings { out: "a/b.mp4".into(), ..Default::default() };
        for (n, o) in t.outs() { o.put(&mut s); assert_eq!(t.out_name(&s), n); assert_eq!(s.out.extension().unwrap().to_str().unwrap(), s.format.ext()) }
        // Pengaturan lama tanpa kolom baru tetap terbuka.
        let o: Settings = serde_json::from_str(r#"{"format":"Gif","out":"x.gif","scale":1.0,"quality":18,"range":[0,1],"alpha":false,"audio":true}"#).unwrap();
        assert!(o.om == OutMod::default() && o.rs == RenderSet::default());
    }
}
