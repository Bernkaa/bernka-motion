use crate::cmds;
use crate::state::*;
use crate::theme::*;
use bm_core::*;
use eframe::egui::{self, vec2, Align2, Key, RichText};

pub fn window(ctx: &egui::Context, title: &str, w: f32, f: impl FnOnce(&mut egui::Ui)) -> bool {
    let mut open = true;
    egui::Window::new(title).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0., -30.)).open(&mut open).show(ctx, |ui| {
        ui.set_width(w);
        f(ui);
    });
    open && !ctx.input(|i| i.key_pressed(Key::Escape))
}
pub fn primary(t: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(t.to_string()).color(BG)).fill(EMBER)
}

/// Pilih konfigurasi OpenColorIO. Variabel OCIO, bila ada, menentukan folder awalnya.
pub fn pick_ocio() -> Option<String> {
    let d = rfd::FileDialog::new().add_filter("OpenColorIO", &["ocio"]);
    let d = match std::env::var_os("OCIO").map(std::path::PathBuf::from).and_then(|p| p.parent().map(|p| p.to_path_buf())) { Some(p) => d.set_directory(p), None => d };
    d.pick_file().map(|f| f.to_string_lossy().into_owned())
}
impl App {
    pub fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut keep = true;
        let enter = ctx.input(|i| i.key_pressed(Key::Enter));
        match &mut d {
            Dialog::Comp(f) => {
                let mut ok = false;
                keep &= window(ctx, if f.id.is_some() { "Composition Settings" } else { "New Composition" }, 380., |ui| {
                    egui::Grid::new("cf").num_columns(2).spacing([14., 8.]).show(ui, |ui| {
                        ui.label("Composition Name");
                        ui.text_edit_singleline(&mut f.name);
                        ui.end_row();
                        ui.label("Preset");
                        egui::ComboBox::from_id_salt("cp").selected_text("Pilih ukuran").width(210.).show_ui(ui, |ui| {
                            for (n, w, h, r) in [("Full HD 1920x1080, 30", 1920, 1080, 30.), ("Full HD 1920x1080, 60", 1920, 1080, 60.), ("Film 1920x1080, 23.976", 1920, 1080, 24000. / 1001.), ("4K UHD 3840x2160, 30", 3840, 2160, 30.), ("HD 1280x720, 30", 1280, 720, 30.), ("Vertikal 1080x1920, 30 (TikTok/Reels)", 1080, 1920, 30.), ("Persegi 1080x1080, 30", 1080, 1080, 30.), ("Potret 1080x1350, 30", 1080, 1350, 30.)] {
                                if ui.selectable_label(f.c.w == w && f.c.h == h && f.c.fps == r, n).clicked() { (f.c.w, f.c.h, f.c.fps) = (w, h, r) }
                            }
                        });
                        ui.end_row();
                        ui.label("Width x Height");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut f.c.w).range(4..=16384));
                            ui.label("x");
                            ui.add(egui::DragValue::new(&mut f.c.h).range(4..=16384));
                        });
                        ui.end_row();
                        ui.label("Frame Rate");
                        ui.add(egui::DragValue::new(&mut f.c.fps).range(1. ..=240.).speed(0.1).max_decimals(3).suffix(" fps"));
                        ui.end_row();
                        ui.label("Duration");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut f.c.dur).range(0.04..=86400.).speed(0.1).max_decimals(3).suffix(" dtk"));
                            ui.weak(f.c.timecode(f.c.dur));
                        });
                        ui.end_row();
                        ui.label("Background Color");
                        if let Some(n) = crate::widgets::color_edit(ui, [f.c.bg[0], f.c.bg[1], f.c.bg[2], 1.]) { f.c.bg = [n[0], n[1], n[2]] }
                        ui.end_row();
                        ui.label("Motion Blur");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut f.c.shutter).range(0. ..=720.).suffix("° shutter"));
                            ui.add(egui::DragValue::new(&mut f.c.mb_samples).range(2..=64).suffix(" sampel"));
                        });
                        ui.end_row();
                    });
                    ui.add_space(8.);
                    ok = ui.add_enabled(!f.name.trim().is_empty(), primary(if f.id.is_some() { "OK" } else { "New Composition" })).clicked() || (enter && !f.name.trim().is_empty());
                });
                if ok {
                    keep = false;
                    let mut c = f.c.clone();
                    c.dur = c.snap(c.dur).max(1. / c.fps);
                    let n = f.name.trim().to_string();
                    if let Some(id) = f.id {
                        self.edit("Composition Settings", false, |p| {
                            if let Some(i) = p.item_mut(id) { i.name = n }
                            if let Some(o) = p.comp_mut(id) {
                                // Layer yang memenuhi komposisi ikut memanjang.
                                let od = o.dur;
                                let layers = std::mem::take(&mut o.layers);
                                let work = if (o.work.1 - od).abs() < 1e-6 || o.work.1 > c.dur { (o.work.0.min(c.dur - 1. / c.fps), c.dur) } else { o.work };
                                *o = Comp { layers, work, ..c.clone() };
                                for l in &mut o.layers { if (l.tout - od).abs() < 1e-6 && !matches!(l.kind, LayerKind::Item(_)) { l.tout = c.dur } }
                            }
                        });
                        self.tl.fit = true;
                        self.view.fit = true;
                    } else {
                        c.work = (0., c.dur);
                        let mut id = 0;
                        self.edit("New Composition", false, |p| id = p.add(&n, ItemKind::Comp(c), None));
                        self.open_comp(id);
                        self.time = 0.;
                        if let Some(i) = f.from { self.insert_item(i) }
                    }
                }
            }
            Dialog::Caption { cues, opt } => {
                let mut ok = false;
                keep &= window(ctx, "Captions from Subtitles", 420., |ui| {
                    ui.label(format!("{} baris terbaca, mulai {:.1} dtk. Waktu tiap kata diperkirakan dari panjangnya.", cues.len(), cues[0].a));
                    ui.add_space(6.);
                    for (i, (n, d)) in caption::STYLES.iter().enumerate() {
                        ui.radio_value(&mut opt.style, i, *n);
                        ui.indent(i, |ui| ui.label(RichText::new(*d).small().color(MUTED)));
                    }
                    ui.add_space(6.);
                    egui::Grid::new("cap").num_columns(2).spacing([14., 8.]).show(ui, |ui| {
                        if opt.style != 3 {
                            ui.label("Kata per tampilan");
                            ui.add(egui::DragValue::new(&mut opt.words).range(0..=12).custom_formatter(|v, _| if v == 0. { "Ikuti baris".into() } else { format!("{v}") }));
                            ui.end_row();
                            ui.label("Posisi");
                            ui.horizontal(|ui| for (y, n) in [(0.2, "Atas"), (0.5, "Tengah"), (0.72, "Bawah")] { if ui.selectable_label((opt.y - y).abs() < 0.01, n).clicked() { opt.y = y } });
                            ui.end_row();
                        }
                        ui.label("Warna sorot");
                        if let Some(c) = crate::widgets::color_edit(ui, opt.color) { opt.color = c }
                        ui.end_row();
                    });
                    ui.add_space(8.);
                    ok = ui.add(primary("Create Captions")).clicked() || enter;
                });
                if ok {
                    if let Some(l) = self.cur().map(|c| caption::layer(cues, c, opt)) {
                        self.sel.clear();
                        self.add_layer(l);
                        self.seek(cues[0].a + 0.2);
                        self.say("Caption jadi satu layer teks. Font, warna, dan waktunya tetap bisa diubah.");
                    }
                    keep = false;
                }
            }
            Dialog::Reformat { pick } => {
                let mut ok = false;
                keep &= window(ctx, "Create Alternate Formats", 380., |ui| {
                    ui.label("Isi komposisi ini disalin dan ditata ulang ke ukuran baru. Komposisi asli tidak berubah.");
                    ui.add_space(6.);
                    for (p, f) in pick.iter_mut().zip(cmds::FORMATS) { ui.checkbox(p, format!("{}  ({} x {})", f.2, f.0, f.1)); }
                    ui.add_space(4.);
                    ui.label(RichText::new("Animasi yang memakai angka posisi di dalam ekspresi perlu diperiksa sendiri.").small().color(MUTED));
                    ui.add_space(8.);
                    ok = ui.add_enabled(pick.iter().any(|p| *p), primary("Create")).clicked();
                });
                if ok {
                    let v: Vec<_> = cmds::FORMATS.iter().zip(*pick).filter(|x| x.1).map(|(f, _)| (f.0, f.1, f.2)).collect();
                    self.make_formats(&v);
                    keep = false;
                }
            }
            Dialog::Planar { .. } | Dialog::PlanarUse { .. } | Dialog::CamTrack { .. } => {
                keep &= self.vfx_dialog(&mut d, ctx, enter);
                // Langkah berikutnya bisa membuka dialog baru.
                if self.dialog.is_some() { return }
            }
            Dialog::Tool(t) => {
                keep &= self.tool_dialog(ctx, t, enter);
                if self.dialog.is_some() { return }
            }
            Dialog::Marker { layer, i, m } => keep &= self.marker_dialog(ctx, *layer, *i, m, enter),
            Dialog::BeatCut { every } => {
                let mut ok = false;
                keep &= window(ctx, "Sequence Layers to Beat", 340., |ui| {
                    ui.label(format!("{} klip dijejerkan menurut urutan Anda memilihnya. Ganti gambar tiap:", self.sel.len()));
                    ui.horizontal(|ui| for n in [1, 2, 4, 8] { ui.selectable_value(every, n, format!("{n} beat")); });
                    ui.add_space(8.);
                    ok = ui.add(primary("OK")).clicked() || enter;
                });
                if ok { self.cut_to_beats(*every); keep = false }
            }
            Dialog::Batch { table, dir, name } => {
                let mut ok = false;
                keep &= window(ctx, "Render Versions from CSV", 460., |ui| {
                    ui.label(format!("{} video akan dibuat dari komposisi ini.", table.rows.len()));
                    ui.add_space(6.);
                    egui::ScrollArea::both().max_height(180.).show(ui, |ui| egui::Grid::new("csv").striped(true).spacing([16., 4.]).show(ui, |ui| {
                        for h in &table.head { ui.label(RichText::new(h).strong()); }
                        ui.end_row();
                        for r in table.rows.iter().take(6) { for c in r { ui.label(c.chars().take(28).collect::<String>()); } ui.end_row(); }
                    }));
                    if table.rows.len() > 6 { ui.label(RichText::new(format!("dan {} baris lagi", table.rows.len() - 6)).color(MUTED)); }
                    ui.add_space(4.);
                    ui.label(RichText::new(format!("Judul kolom dicocokkan dengan nama layer. Hasil disimpan di {}", dir.join("hasil").display())).small().color(MUTED));
                    ui.add_space(8.);
                    ok = ui.add(primary("Add to Render Queue")).clicked();
                });
                if ok {
                    match self.queue_batch(&table.clone(), &dir.clone(), &name.clone()) { Ok(n) => { self.say(format!("{n} versi masuk antrean. Tekan Render.")); keep = false } Err(e) => self.err(e) }
                }
            }
            Dialog::Prefs => {
                let mut p = self.prefs.clone();
                let mut clear = false;
                keep &= window(ctx, "Preferences", 440., |ui| {
                    egui::Grid::new("pf").num_columns(2).spacing([14., 10.]).show(ui, |ui| {
                        ui.label("Preview Memory");
                        ui.add(egui::Slider::new(&mut p.cache_mb, 256..=16384).logarithmic(true).suffix(" MB"));
                        ui.end_row();
                        ui.label("Disk Cache");
                        ui.horizontal(|ui| {
                            ui.add(egui::Slider::new(&mut p.disk_gb, 0..=200).logarithmic(true).smallest_positive(1.).custom_formatter(|v, _| if v < 1. { "Off".into() } else { format!("{v:.0} GB") }));
                            if ui.button(format!("Empty ({} MB)", self.engine.disk.bytes() >> 20)).clicked() { self.engine.disk.clear(); clear = true }
                        });
                        ui.end_row();
                        ui.label("Rendering");
                        ui.vertical(|ui| {
                            ui.checkbox(&mut p.gpu, "GPU Acceleration").on_hover_text("Dipakai hanya bila hasilnya sama dengan CPU dan lebih cepat di komputer ini. Pemeriksaan berjalan sendiri sekali setiap aplikasi dibuka.");
                            ui.label(RichText::new(bm_render::gpu::status()).small().color(MUTED));
                        });
                        ui.end_row();
                        ui.label("Auto-Save");
                        ui.add(egui::DragValue::new(&mut p.autosave_min).range(0..=60).custom_formatter(|v, _| if v == 0. { "Off".into() } else { format!("tiap {v} menit") }));
                        ui.end_row();
                        ui.label("Updates");
                        ui.checkbox(&mut p.auto_update, "Install automatically").on_hover_text("Versi baru diunduh di latar belakang dan dipasang saat aplikasi ditutup.");
                        ui.end_row();
                        ui.label("UI Scale");
                        ui.horizontal(|ui| for (z, n) in [(0.85, "Small"), (1., "Normal"), (1.2, "Large"), (1.4, "Extra Large")] {
                            if ui.selectable_label((p.zoom - z).abs() < 0.03, n).clicked() { p.zoom = z; ctx.set_zoom_factor(z) }
                        });
                        ui.end_row();
                        if cfg!(windows) {
                            ui.label("Graphics");
                            ui.checkbox(&mut p.opengl, "Use OpenGL").on_hover_text("Nyalakan hanya bila tampilan rusak atau berkedip. Berlaku setelah aplikasi dibuka ulang.");
                            ui.end_row();
                        }
                        ui.label("Video Decoding");
                        ui.checkbox(&mut p.hw, "Hardware Accelerated Decoding").on_hover_text("Video dibuka oleh kartu grafis. Coba nyalakan untuk video 4K; matikan bila gambarnya rusak atau justru lebih lambat.");
                        ui.end_row();
                        ui.label("FFmpeg Folder");
                        ui.horizontal(|ui| {
                            ui.label(p.ffmpeg.as_ref().map_or("Default".into(), |d| d.display().to_string()));
                            if ui.button("Browse...").clicked() { if let Some(d) = rfd::FileDialog::new().pick_folder() { p.ffmpeg = Some(d) } }
                            if p.ffmpeg.is_some() && ui.button("Use Default").clicked() { p.ffmpeg = None }
                        });
                        ui.end_row();
                    });
                    ui.add_space(4.);
                    ui.label(RichText::new("FFmpeg membaca video dan membuat MP4, MOV, WebM. Sudah disertakan di installer Windows; pilih folder lain hanya bila ingin versi sendiri.").small().color(MUTED));
                    ui.add_space(8.);
                    clear = ui.button(format!("Empty Memory Cache ({} MB)", self.engine.bytes() >> 20)).clicked();
                });
                if clear { self.engine.clear(); self.stale() }
                if serde_json::to_string(&p).ok() != serde_json::to_string(&self.prefs).ok() {
                    if p.disk_gb != self.prefs.disk_gb { self.engine.disk.set_limit((p.disk_gb as u64) << 30) }
                    if p.hw != self.prefs.hw { bm_media::ffmpeg::HW.store(p.hw, std::sync::atomic::Ordering::Relaxed); self.engine.media.clear() }
                    if p.gpu != self.prefs.gpu { bm_render::gpu::set_enabled(p.gpu); self.engine.clear(); self.stale() }
                    self.engine.limit.store(p.cache_mb << 20, std::sync::atomic::Ordering::Relaxed);
                    bm_media::ffmpeg::set_dir(p.ffmpeg.clone());
                    self.prefs = p;
                    self.prefs.save();
                }
            }
            Dialog::Color => {
                let mut k = self.proj.color.clone();
                keep &= window(ctx, "Project Settings", 440., |ui| {
                    egui::Grid::new("pc").num_columns(2).spacing([14., 10.]).show(ui, |ui| {
                        ui.label("Blending");
                        ui.vertical(|ui| {
                            ui.checkbox(&mut k.linear, "Blend Colors in Linear Light").on_hover_text("Cahaya, transparansi, dan tepi halus bercampur seperti di kamera. Mengubah tampilan proyek yang sudah jadi.");
                            ui.checkbox(&mut k.hdr, "Keep Values Above White").on_hover_text("Cahaya yang dijumlahkan tidak dipotong di putih, sehingga bisa diturunkan lagi oleh View Transform atau disimpan ke EXR.");
                        });
                        ui.end_row();
                        ui.label("View Transform");
                        egui::ComboBox::from_id_salt("vt").selected_text(ColorSettings::VIEWS[(k.view as usize).min(5)]).width(230.).show_ui(ui, |ui| for (i, n) in ColorSettings::VIEWS.iter().enumerate() { ui.selectable_value(&mut k.view, i as u32, *n); });
                        ui.end_row();
                        if k.view == 5 || !k.ocio.is_empty() {
                            ui.label("OCIO Config");
                            ui.horizontal(|ui| {
                                let n = std::path::Path::new(&k.ocio).file_name().map_or("Belum dipilih".into(), |n| n.to_string_lossy().into_owned());
                                ui.add(egui::Label::new(n).truncate());
                                if ui.button("Browse...").clicked() { if let Some(f) = pick_ocio() { k.ocio = f } }
                            });
                            ui.end_row();
                        }
                        if k.view == 5 && !k.ocio.is_empty() {
                            match bm_render::ocio::Config::open(&k.ocio) {
                                Ok(c) => {
                                    // Pilihan yang tidak ada di konfigurasi ini diganti yang pertama.
                                    let d = c.displays();
                                    if !d.contains(&k.ocio_display) { k.ocio_display = d.first().cloned().unwrap_or_default() }
                                    let v = c.views(&k.ocio_display);
                                    if !v.contains(&k.ocio_view) { k.ocio_view = v.first().cloned().unwrap_or_default() }
                                    for (t, l, s) in [("Display", &d, &mut k.ocio_display), ("View", &v, &mut k.ocio_view)] {
                                        ui.label(t);
                                        egui::ComboBox::from_id_salt(t).selected_text(s.clone()).width(230.).show_ui(ui, |ui| for n in l { ui.selectable_value(s, n.clone(), n); });
                                        ui.end_row();
                                    }
                                    if let Err(e) = c.view(&k.ocio_display, &k.ocio_view) { ui.label(""); ui.add(egui::Label::new(RichText::new(format!("Tampilan ini tidak bisa dipakai: {e}.")).small().color(ROSE)).wrap()); ui.end_row(); }
                                }
                                Err(e) => { ui.label(""); ui.label(RichText::new(e).small().color(ROSE)); ui.end_row(); }
                            }
                        }
                        ui.label("View Exposure");
                        ui.add(egui::Slider::new(&mut k.exposure, -6. ..=6.).suffix(" stop"));
                        ui.end_row();
                    });
                    ui.add_space(4.);
                    ui.label(RichText::new("View Transform berlaku di Composition panel dan semua hasil render, kecuali OpenEXR yang disimpan sebagai cahaya linear apa adanya.").small().color(MUTED));
                    ui.add_space(6.);
                    if ui.add_enabled(!k.plain(), egui::Button::new("Reset to Default")).clicked() { k = ColorSettings::default() }
                });
                if k != self.proj.color { self.edit("Project Settings", true, |p| p.color = k); self.engine.clear() }
            }
            Dialog::Speed(s) => {
                keep &= window(ctx, "Measure Performance", 520., |ui| {
                    ui.label(RichText::new(s.as_str()).font(mono(12.)));
                    ui.add_space(6.);
                    ui.label(RichText::new("Makin besar makin cepat. Hentikan pratinjau dan tutup program berat lain saat mengukur.").small().color(MUTED));
                    ui.add_space(6.);
                    if ui.add(primary("Copy Report")).clicked() { ui.ctx().copy_text(s.clone()) }
                });
            }
            Dialog::Imported { name, notes } => {
                let mut ok = false;
                keep &= window(ctx, "After Effects Project", 480., |ui| {
                    ui.label(format!("{name} sudah diimpor. Periksa bagian berikut karena tidak punya padanan atau bekerja sedikit berbeda:"));
                    ui.add_space(6.);
                    egui::ScrollArea::vertical().max_height(320.).show(ui, |ui| for n in notes.iter() { ui.horizontal_wrapped(|ui| { ui.label(RichText::new("-").color(MUTED)); ui.label(n); }); });
                    ui.add_space(8.);
                    ok = ui.add(primary("OK")).clicked();
                });
                keep &= !ok;
            }
            Dialog::Versions => {
                let Some(path) = self.path.clone() else { return };
                let v = bm_media::backup::list(&backup_dir(), &path);
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                let mut pick = None;
                keep &= window(ctx, "Previous Versions", 440., |ui| {
                    if v.is_empty() { ui.label("Belum ada versi sebelumnya. Setiap kali Anda menyimpan, isi yang lama disimpan di sini."); }
                    else { ui.label("Versi yang dibuka menjadi proyek baru tanpa nama. Berkas aslinya tidak berubah."); }
                    ui.add_space(6.);
                    egui::ScrollArea::vertical().max_height(320.).show(ui, |ui| for (f, t) in &v {
                        let s = now.saturating_sub(*t);
                        let ago = match s { 0..=59 => "baru saja".into(), 60..=3599 => format!("{} menit lalu", s / 60), 3600..=86_399 => format!("{} jam lalu", s / 3600), _ => format!("{} hari lalu", s / 86_400) };
                        ui.horizontal(|ui| {
                            if ui.button("Open").clicked() { pick = Some(f.clone()) }
                            ui.label(ago);
                            ui.label(RichText::new(format!("{} KB", std::fs::metadata(f).map_or(0, |m| m.len() >> 10))).small().color(MUTED));
                        });
                    });
                });
                if let Some(f) = pick {
                    if self.dirty() { self.err("Simpan perubahan Anda dulu, lalu buka versi sebelumnya") } else {
                        match std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|s| Project::from_json(&s)) {
                            Ok(mut p) => { if let Some(d) = path.parent() { bm_media::relink(&mut p, d); } self.reset(p); self.missing_plugins(); self.say("Versi sebelumnya dibuka. Simpan dengan nama baru.") }
                            Err(e) => self.err(format!("Versi itu tidak bisa dibuka: {e}")),
                        }
                        keep = false;
                    }
                }
            }
            Dialog::Palette { q, sel } => {
                let mut run = None;
                keep &= window(ctx, "Quick Search", 440., |ui| {
                    let r = ui.add(egui::TextEdit::singleline(q).hint_text("Ketik nama perintah atau efek").desired_width(f32::INFINITY));
                    r.request_focus();
                    if r.changed() { *sel = 0 }
                    let s = q.to_lowercase();
                    let mut v: Vec<(String, String, Result<cmds::Cmd, &str>)> = cmds::ALL.iter().filter(|c| self.enabled(c.0) && format!("{} {}", c.1, c.2).to_lowercase().contains(&s)).map(|c| (format!("{}: {}", c.1.replace('>', " > "), c.2), cmds::shortcut(c.0, ctx), Ok(c.0))).collect();
                    if !s.is_empty() { v.extend(bm_core::registry::effects().filter(|e| bm_core::registry::matches(e, &s)).map(|e| (format!("Effect: {}", e.label), e.cat.into(), Err(e.kind)))) }
                    // Nama yang persis cocok lebih dulu daripada yang cocok lewat kata kunci.
                    if !s.is_empty() { v.sort_by_key(|(n, ..)| { let n = n.rsplit([':', '>']).next().unwrap_or(n).trim().to_lowercase(); if n == s { 0 } else if n.starts_with(&s) { 1 } else if n.contains(&s) { 2 } else { 3 } }) }
                    ui.input(|i| { if i.key_pressed(Key::ArrowDown) { *sel += 1 } if i.key_pressed(Key::ArrowUp) { *sel = sel.saturating_sub(1) } });
                    *sel = (*sel).min(v.len().saturating_sub(1));
                    egui::ScrollArea::vertical().max_height(320.).show(ui, |ui| for (i, (n, k, c)) in v.iter().enumerate() {
                        let r = ui.add_sized(vec2(ui.available_width(), 22.), egui::SelectableLabel::new(i == *sel, ""));
                        ui.painter().text(r.rect.left_center() + vec2(8., 0.), Align2::LEFT_CENTER, n, sans(13.), TEXT);
                        ui.painter().text(r.rect.right_center() - vec2(8., 0.), Align2::RIGHT_CENTER, k, sans(11.), MUTED);
                        if i == *sel && ui.input(|i| i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp)) { r.scroll_to_me(None) }
                        if r.clicked() || (enter && i == *sel) { run = Some(*c) }
                    });
                });
                if let Some(c) = run {
                    match c { Ok(c) => self.run(c, ctx), Err(e) => self.add_effect(e, ctx) }
                    keep = false;
                }
            }
            Dialog::Expr { layer, prop, src, err } => {
                let mut save = false;
                let p = self.proj.clone();
                let Some((c, l, g, q)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| { let l = c.layer(*layer)?; let (g, q) = l.root.find_prop(*prop)?; Some((c, l, g, q)) }) else { return };
                keep &= window(ctx, &format!("Expression: {} / {}", l.name, crate::timeline::label(g, q)), 640., |ui| {
                    let r = self.expr_editor(ui, src);
                    if ui.memory(|m| m.focused().is_none()) { r.request_focus() }
                    let mut t = q.clone();
                    t.expr = Some(src.clone());
                    t.expr_on = true;
                    if r.changed() || err.is_none() {
                        *err = eval_prop_result(&p, c, l, &t, self.time).err();
                    }
                    match err {
                        Some(e) => ui.label(RichText::new(e.as_str()).color(ROSE)),
                        None => { let v = eval_prop(&p, c, l, &t, self.time); ui.label(RichText::new(match &v { Value::Text(s) => format!("Result: {s}"), v => format!("Result: {}", v.comps().iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(", ")) }).color(MINT)) }
                    };
                    ui.horizontal(|ui| {
                        save = ui.add(primary("Apply Expression")).clicked();
                        ui.menu_button("Expression Examples", |ui| for (n, e) in [("Goyang acak", "wiggle(2, 30)"), ("Ulangi keyframe", "loopOut(\"cycle\")"), ("Ulangi bolak-balik", "loopOut(\"pingpong\")"), ("Berputar terus", "value + time * 90"), ("Ikuti layer dengan jeda", "thisComp.layer(1).transform.position.valueAtTime(time - 0.2)"), ("Dari Slider Control", "effect(\"Slider Control\")(\"Slider\")"), ("Petakan rentang", "linear(time, 0, 2, 0, 100)"), ("Penghitung angka", "Math.round(linear(time, 0, 3, 0, 1000)).toString()"), ("Pegas setelah keyframe", "var n = nearestKey(time).index;\nif (key(n).time > time) n--;\nif (n < 1) value;\nelse {\n  var t = time - key(n).time;\n  var v = velocityAtTime(key(n).time - 0.001);\n  add(value, mul(v, 0.08 * Math.sin(3 * t * 6.283) / Math.exp(5 * t)));\n}")] {
                            if ui.button(n).clicked() { *src = e.into(); *err = None; ui.close_menu() }
                        });
                        self.expr_menus(ui, &p, c, l, r.id, src);
                    });
                });
                if save {
                    let s = src.trim().to_string();
                    self.edit_prop("Expression", false, *layer, *prop, |p, _| { p.expr_on = true; p.expr = (!s.is_empty()).then_some(s) });
                    keep = false;
                }
            }
            Dialog::Precomp { name, leave, span, open } => {
                let one = self.sel.len() == 1 && self.sel.first().and_then(|i| self.layer(*i)).is_some_and(|l| matches!(l.kind, LayerKind::Item(_) | LayerKind::Solid));
                if !one { *leave = false }
                let mut ok = false;
                keep &= window(ctx, "Pre-compose", 430., |ui| {
                    ui.label(format!("{} layer akan dipindahkan ke komposisi baru.", self.sel.len()));
                    ui.text_edit_singleline(name).request_focus();
                    ui.add_space(6.);
                    ui.add_enabled_ui(one, |ui| ui.radio_value(leave, true, "Leave all attributes in this composition").on_hover_text("Hanya isi layernya yang pindah. Animasi, mask, dan efek tetap di sini."));
                    ui.radio_value(leave, false, "Move all attributes into the new composition").on_hover_text("Animasi, mask, dan efek ikut pindah ke komposisi baru.");
                    ui.add_enabled(!*leave, egui::Checkbox::new(span, "Adjust composition duration to the time span of the selected layers"));
                    ui.checkbox(open, "Open New Composition");
                    ui.add_space(6.);
                    ok = ui.add(primary("Pre-compose")).clicked() || enter;
                });
                if ok && !name.trim().is_empty() {
                    let (cid, ids, n) = (self.comp.unwrap_or(0), self.sel.clone(), name.trim().to_string());
                    let mut r = None;
                    let (lv, sp, op) = (*leave, *span, *open);
                    self.edit("Pre-compose", false, |p| r = if lv { ops::precompose_leave(p, cid, ids[0], &n).map(|i| (i, ids[0])) } else { let r = ops::precompose(p, cid, &ids, &n); if let (true, Some((i, l))) = (sp, r) { ops::precomp_span(p, cid, i, l) } r });
                    if let Some((i, l)) = r { self.select(l, false); if op { self.open_comp(i) } }
                    keep = false;
                }
            }
            Dialog::SavePreset { name, what } => {
                let mut ok = false;
                let can = self.sel.first().and_then(|i| self.layer(*i)).map(bm_core::preset::Preset::available);
                keep &= can.is_some() && window(ctx, "Save Animation Preset", 340., |ui| {
                    let Some(can) = can else { return };
                    ui.label("Preset Name");
                    ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY)).request_focus();
                    ui.add_space(4.);
                    ui.add_enabled(can.effects, egui::Checkbox::new(&mut what.effects, "Effects"));
                    ui.add_enabled(can.animators, egui::Checkbox::new(&mut what.animators, "Text Animators"));
                    ui.add_enabled(can.transform, egui::Checkbox::new(&mut what.transform, "Transform keyframes dan ekspresi"));
                    ui.add_space(6.);
                    let any = what.effects && can.effects || what.animators && can.animators || what.transform && can.transform;
                    ok = ui.add_enabled(any && !name.trim().is_empty(), primary("Save Preset")).clicked() || enter && any && !name.trim().is_empty();
                });
                if ok { self.save_preset(name.trim(), *what); keep = false }
            }
            Dialog::Update => keep = self.update_dialog(ctx),
            Dialog::Plugins => keep = self.plugin_dialog(ctx),
            Dialog::SaveTemplate { .. } | Dialog::UseTemplate { .. } => keep = self.template_dialogs(ctx, &mut d, enter),
            Dialog::Unsaved(a) => {
                let mut r = 0;
                keep &= window(ctx, "Perubahan belum disimpan", 360., |ui| {
                    ui.label("Simpan proyek sebelum melanjutkan?");
                    ui.add_space(8.);
                    ui.horizontal(|ui| {
                        if ui.add(primary("Save")).clicked() { r = 1 }
                        if ui.button("Don't Save").clicked() { r = 2 }
                        if ui.button("Cancel").clicked() { r = 3 }
                    });
                });
                if r > 0 { keep = false }
                if r == 2 || (r == 1 && self.save(false)) { self.after(a.clone(), ctx) }
            }
            Dialog::Recover(f) => {
                let mut r = 0;
                window(ctx, "Recover Project", 380., |ui| {
                    ui.label("Sesi terakhir tidak ditutup dengan normal. Ada salinan otomatis yang bisa dipulihkan.");
                    // Memulihkan menggantikan proyek yang terbuka; jangan sampai menelan pekerjaan baru.
                    let busy = self.dirty();
                    if busy { ui.label(RichText::new("Simpan dulu proyek yang sedang terbuka, lalu klik Recover.").color(MUTED)); }
                    ui.add_space(8.);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!busy, primary("Recover")).clicked() { r = 1 }
                        if ui.button("Discard").clicked() { r = 2 }
                    });
                });
                if r == 1 {
                    let f = f.clone();
                    if self.open(&f) {
                        self.path = None;
                        self.prefs.recent.retain(|x| *x != f);
                        self.prefs.save();
                        // Tandai belum disimpan supaya pengguna diminta memilih lokasi.
                        self.saved = std::sync::Arc::new(Project::default());
                        self.say("Proyek dipulihkan. Simpan ke lokasi pilihan Anda.");
                        // Pindah menjadi salinan otomatis jendela ini; salinan lama baru dibuang setelah yang baru tertulis.
                        if session().write(&self.proj.to_json()).is_ok() { let _ = std::fs::remove_file(&f); let _ = std::fs::remove_file(f.with_extension("kunci")); }
                    }
                }
                if r == 2 { bm_media::backup::retire(&backup_dir(), f) }
                keep = r == 0;
            }
            Dialog::Mini => { let mut done = enter; keep &= window(ctx, "Composition Mini-Flowchart", 480., |ui| done |= self.mini_flow(ui)); keep &= !done }
            Dialog::Keys(e) => { let rec = e.rec.is_some(); let open = window(ctx, "Keyboard Shortcuts", 520., |ui| self.keys_dialog(ui, e)); keep &= open || rec }
            Dialog::About => keep &= window(ctx, "About Bernka Motion", 360., |ui| {
                ui.heading("Bernka Motion");
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.label(RichText::new(format!("Graphics: {}", crate::GFX.get().map_or("-", |s| s.as_str()))).small().color(MUTED));
                ui.add_space(6.);
                ui.label("Motion graphics dan compositing, ditulis dengan Rust. Lisensi MIT.");
                ui.label(RichText::new("Produk independen. Tidak berafiliasi dengan Adobe.").small().color(MUTED));
                ui.label(RichText::new("Installer Windows menyertakan FFmpeg (GPL v3) build gyan.dev sebagai program terpisah. Lisensi dan tautan kode sumber ada di folder ffmpeg.").small().color(MUTED));
            }),
        }
        // Tindakan di atas boleh membuka dialog lain.
        if keep && self.dialog.is_none() { self.dialog = Some(d) }
    }
}
