#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod cmds;
mod crash;
mod designer;
mod dialogs;
mod engine;
mod essential;
mod graph;
mod library;
mod plugins;
mod nulls;
mod prefs;
mod preview;
mod queue;
mod script;
mod panels;
mod paint;
mod pathed;
mod selftest;
mod space;
mod state;
mod textedit;
mod theme;
mod thumbs;
mod footage;
mod markers;
mod menus;
mod timeline;
mod tlx;
mod typo;
mod update;
mod vfx;
mod viewer;
mod views;
mod widgets;

use eframe::egui::{self, vec2, Align2, RichText};
use state::*;
use theme::*;

impl App {
    /// Satu baris petunjuk yang selalu sesuai dengan alat dan keadaan sekarang.
    fn hint_bar(&mut self, ui: &mut egui::Ui) {
        let one = self.sel.len() == 1;
        let mask = one && self.layer(self.sel[0]).is_some_and(|l| matches!(l.kind, bm_core::LayerKind::Item(_) | bm_core::LayerKind::Solid | bm_core::LayerKind::Text));
        let h = match self.tool {
            _ if self.comp.is_none() => "Mulai dengan membuat komposisi atau menyeret media ke jendela ini.",
            _ if self.playing => "Spasi untuk berhenti. Garis hijau di penggaris menandai bagian yang sudah siap diputar mulus.",
            Tool::Select if !self.keys.is_empty() => "Seret keyframe untuk mengubah waktu. F9 memperhalus gerak, Shift+F3 membuka grafik.",
            Tool::Select if one => "Seret untuk memindahkan, tarik sudut untuk mengubah ukuran. P, S, R, T membuka posisi, skala, rotasi, opacity.",
            Tool::Select => "Klik layer untuk memilihnya. Spasi untuk memutar. Ctrl+Shift+P mencari perintah apa pun.",
            Tool::Hand => "Seret untuk menggeser tampilan. Gulir untuk memperbesar.",
            Tool::Rotate => "Seret untuk memutar layer. Tahan Shift untuk kelipatan 15 derajat.",
            Tool::Anchor => "Seret titik jangkar, pusat putar dan skala layer.",
            Tool::Rect | Tool::Ellipse | Tool::Star if mask => "Seret untuk membuat mask pada layer terpilih. Ctrl+Shift+A dulu bila ingin bentuk baru.",
            Tool::Rect | Tool::Ellipse | Tool::Star => "Seret untuk menggambar bentuk. Tahan Shift untuk ukuran sama sisi.",
            Tool::Pen => "Klik menambah titik, seret membuat lengkung, klik titik pertama untuk menutup, Enter selesai.",
            Tool::Feather => "Klik tepi mask lalu seret keluar atau ke dalam untuk mengatur lebar feather di titik itu. Alt + klik menghapus titik.",
            Tool::Text => "Klik di kanvas tempat teks akan dimulai.",
            Tool::Orbit => "Seret untuk mengitari adegan 3D. Tekan C untuk alat kamera berikutnya.",
            Tool::PanCam => "Seret untuk menggeser kamera. Tekan C untuk alat kamera berikutnya.",
            Tool::Dolly => "Seret naik atau turun untuk mendekat dan menjauh.",
            Tool::Roto => "Coret di dalam objek untuk memilihnya. Tahan Alt untuk mengurangi, lalu klik Propagate.",
            Tool::Brush => "Seret untuk mencoret. Ctrl + seret mengubah ukuran kuas. Ctrl+B berganti Clone Stamp dan Eraser.",
            Tool::Clone => "Alt + klik memasang sumber, lalu coret di tempat tujuan. Ctrl + seret mengubah ukuran kuas.",
            Tool::Eraser => "Seret untuk menghapus bagian layer. Coretan tetap bisa diubah atau dihapus di Effect Controls.",
            Tool::Liquify => "Seret untuk mendorong gambar. Pilih alatnya di bilah atas. Ctrl + seret mengubah ukuran kuas.",
            Tool::Roi => "Seret kotak di viewer untuk membatasi daerah yang ditampilkan.",
            Tool::Puppet => "Klik menaruh pin, seret pin menggerakkan gambar. Ctrl + seret merekam gerak sambil waktu berjalan.",
            Tool::Points => "Klik titik di sebuah permukaan, atau seret kotak. Lalu pilih yang ingin ditaruh di sana.",
            Tool::Track => "Klik detail yang kontras, misalnya sudut atau titik terang.",
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(h).small().color(MUTED));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.comp.is_some() || !self.proj.items.is_empty() {
                    ui.label(RichText::new(if self.dirty() { "Belum disimpan" } else { "Tersimpan" }).small().color(MUTED));
                }
            });
        });
    }
}
impl eframe::App for App {
    /// Pustaka jendela mengubah semua Ctrl+C, X, dan V menjadi salin, potong, dan tempel walau Shift atau Alt ditekan,
    /// sehingga pintasan seperti Ctrl+Shift+C (Pre-compose) tidak pernah sampai. Di sini dikembalikan menjadi tombol.
    fn raw_input_hook(&mut self, _: &egui::Context, raw: &mut egui::RawInput) {
        let m = raw.modifiers;
        if !m.command || !(m.shift || m.alt) { return }
        for e in &mut raw.events {
            let key = match e { egui::Event::Copy => egui::Key::C, egui::Event::Cut => egui::Key::X, egui::Event::Paste(_) => egui::Key::V, _ => continue };
            *e = egui::Event::Key { key, physical_key: Some(key), pressed: true, repeat: false, modifiers: m };
        }
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
        self.update_tick(ctx);
        let now = ctx.input(|i| i.time);
        if ctx.input(|i| i.pointer.any_released()) {
            self.gesture += 1;
        }
        self.autosave(now);
        if ctx.input(|i| i.viewport().close_requested()) && !self.force_close {
            if self.dirty() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.dialog = Some(Dialog::Unsaved(After::Quit));
            } else {
                session().clear();
                self.arm_update(false);
            }
        }
        let files: Vec<_> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if let Some(p) = files.iter().find(|f| f.extension().is_some_and(|e| e == "bmotion")) {
            self.guard(After::Open(Some(p.clone())), ctx);
        } else if let Some(p) = files.iter().find(|f| f.extension().is_some_and(|e| ["srt", "vtt", "ass", "ssa"].iter().any(|x| e.eq_ignore_ascii_case(x)))).filter(|_| self.comp.is_some()) {
            self.load_subtitle(p);
        } else {
            let (lib, files): (Vec<_>, Vec<_>) = files.into_iter().partition(|f| crate::library::is_library(f));
            lib.iter().for_each(|f| self.install(f));
            self.import(files, false);
        }
        self.adapt();
        self.shortcuts(ctx);
        self.self_test(ctx);
        if self.foot.is_none() { self.tick(ctx) }
        // Ctrl + dan Ctrl - mengubah ukuran tampilan; pilihan itu diingat.
        let z = ctx.zoom_factor();
        if (z - self.prefs.zoom).abs() > 0.01 && self.test.is_none() {
            self.prefs.zoom = z;
            self.prefs.save();
        }
        let title = format!("{}{} — Bernka Motion", if self.dirty() { "● " } else { "" }, self.path.as_ref().and_then(|p| p.file_stem()).map_or("Tanpa judul".into(), |s| s.to_string_lossy()));
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            if let Ok(mut h) = bm_core::expr::HOME.lock() { *h = self.path.as_ref().map_or(String::new(), |p| p.to_string_lossy().into_owned()) }
            self.title = title;
        }

        let fr = |m: f32| egui::Frame::none().fill(PANEL).inner_margin(m);
        if self.full {
            egui::CentralPanel::default().frame(fr(0.)).show(ctx, |ui| self.viewer(ui));
        } else {
        egui::TopBottomPanel::top("menu").frame(fr(4.)).show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                for m in cmds::MENUS {
                    ui.menu_button(*m, |ui| {
                        ui.set_min_width(260.);
                        egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 60.).min_scrolled_height(ctx.screen_rect().height() - 60.).show(ui, |ui| self.menu(ui, m));
                    });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.update_badge(ui));
            });
        });
        egui::TopBottomPanel::top("tools").frame(fr(5.)).show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("hint").frame(egui::Frame::none().fill(BG).inner_margin(egui::Margin::symmetric(8., 3.))).show(ctx, |ui| self.hint_bar(ui));
        let sc = ctx.screen_rect().size();
        egui::TopBottomPanel::bottom("timeline").frame(fr(0.).inner_margin(egui::Margin { top: 5., ..Default::default() })).resizable(true).default_height((sc.y * 0.35).clamp(200., 380.)).height_range(120. ..=ctx.screen_rect().height() * 0.75).show(ctx, |ui| {
            // Isi digambar di area tetap supaya tidak pernah mendorong tinggi panel.
            let r = ui.available_rect_before_wrap();
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
            c.set_clip_rect(r.intersect(ui.clip_rect()));
            self.timeline(&mut c);
            ui.allocate_rect(r, egui::Sense::hover());
        });
        egui::SidePanel::left("left").frame(fr(8.)).resizable(true).default_width((sc.x * 0.19).clamp(215., 300.)).width_range(200. ..=520.).show(ctx, |ui| self.left_panel(ui));
        egui::SidePanel::right("right").frame(fr(8.)).resizable(true).default_width((sc.x * 0.2).clamp(240., 310.)).width_range(230. ..=520.).show(ctx, |ui| self.right_panel(ui));
        egui::CentralPanel::default().frame(fr(0.)).show(ctx, |ui| self.viewer(ui));
        }
        self.typo_windows(ctx);
        self.info_panel(ctx);
        self.preview_panel(ctx);
        self.designer(ctx);
        self.script_ui(ctx);
        self.dialogs(ctx);
        if self.foot.is_none() { self.request_frame(ctx) }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "drop".into()));
            let r = ctx.screen_rect();
            p.rect(r.shrink(6.), 10., BG.gamma_multiply(0.88), egui::Stroke::new(2f32, EMBER));
            p.text(r.center(), Align2::CENTER_CENTER, "Lepaskan untuk mengimpor", sans(22.), TEXT);
        }

        if let Some((s, bad, t)) = &mut self.toast {
            if *t == 0. {
                *t = now;
            }
            let undo = self.toast_undo && self.hist.undo_label().is_some();
            let gone = now - *t > if *bad || undo { 7. } else { 3. };
            let mut hit = false;
            egui::Area::new("toast".into()).anchor(Align2::CENTER_BOTTOM, vec2(0., -40.)).order(egui::Order::Foreground).interactable(undo).show(ctx, |ui| {
                egui::Frame::none().fill(HOVER).rounding(6.).inner_margin(10.).stroke(egui::Stroke::new(1f32, if *bad { ROSE } else { LINE })).show(ui, |ui| ui.horizontal(|ui| {
                    ui.label(RichText::new(s.as_str()).color(TEXT));
                    if undo { hit = ui.button(RichText::new("Undo").color(EMBER)).clicked() }
                }));
            });
            if hit {
                self.run(cmds::Cmd::Undo, ctx);
                self.toast = None;
                return;
            }
            if gone { self.toast = None } else { ctx.request_repaint_after(std::time::Duration::from_millis(300)) }
        }
        if self.pending > 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

/// Kartu grafis dan jalur gambar yang dipakai, untuk catatan dan jendela Tentang.
pub static GFX: std::sync::OnceLock<String> = std::sync::OnceLock::new();

fn run(renderer: eframe::Renderer, open: Option<std::path::PathBuf>, test: Option<std::path::PathBuf>) -> eframe::Result {
    let icon = image::load_from_memory(include_bytes!("../../../assets/icon.png")).ok().map(|i| {
        let i = i.into_rgba8();
        egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
    });
    let mut vp = egui::ViewportBuilder::default().with_inner_size([1366., 768.]).with_min_inner_size([900., 560.]).with_maximized(test.is_none()).with_drag_and_drop(true).with_app_id("bernka-motion");
    if let Some(i) = icon {
        vp = vp.with_icon(i);
    }
    #[allow(unused_mut)]
    let mut o = eframe::NativeOptions { viewport: vp, renderer, ..Default::default() };
    #[cfg(windows)]
    {
        o.wgpu_options.supported_backends = wgpu::Backends::DX12;
    }
    eframe::run_native("Bernka Motion", o, Box::new(move |cc| {
        let g = if let Some(s) = &cc.wgpu_render_state {
            let i = s.adapter.get_info();
            format!("{:?}, {}", i.backend, i.name)
        } else {
            "OpenGL".to_string()
        };
        crash::log(&format!("mulai, grafis: {g}"));
        let _ = GFX.set(g);
        let mut a = App::new(cc, open);
        if let Some(d) = test {
            a.dialog = None;
            a.test = Some(selftest::SelfTest::new(d));
        }
        Ok(Box::new(a))
    }))
}

#[global_allocator]
static ALLOC: bm_render::pool::Pool = bm_render::pool::Pool::new();

fn main() -> std::process::ExitCode {
    let a: Vec<_> = std::env::args_os().skip(1).collect();
    let test = a.iter().position(|x| x == "--uji-mandiri").map(|i| std::path::PathBuf::from(a.get(i + 1).cloned().unwrap_or_else(|| "uji-mandiri".into())));
    let gl = a.iter().any(|x| x == "--opengl") || Prefs::load().opengl;
    let open = a.iter().map(std::path::PathBuf::from).find(|p| p.is_file());
    crash::install(test.is_some());
    if a.iter().any(|x| x == "--perbarui") { return update::now().into() }
    // Windows: DirectX 12 (atau WARP tanpa kartu grafis), lalu OpenGL. Linux: OpenGL.
    let first = if cfg!(windows) && !gl { eframe::Renderer::Wgpu } else { eframe::Renderer::Glow };
    let mut r = run(first, open.clone(), test.clone());
    if let Err(e) = &r {
        crash::log(&format!("jalur grafis {first:?} gagal: {e}"));
        if GFX.get().is_none() {
            let other = if first == eframe::Renderer::Glow { eframe::Renderer::Wgpu } else { eframe::Renderer::Glow };
            r = run(other, open, test.clone());
        }
    }
    if r.is_ok() && test.is_none() { update::apply() }
    let Err(e) = r else { return std::process::ExitCode::SUCCESS };
    crash::log(&format!("tidak bisa membuka jendela: {e}"));
    if test.is_none() {
        crash::tell("Jendela aplikasi tidak bisa dibuka. Biasanya ini karena driver kartu grafis. Perbarui driver lewat Windows Update, lalu coba lagi.");
    }
    eprintln!("{e}");
    std::process::ExitCode::FAILURE
}
