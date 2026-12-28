#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod cmds;
mod dialogs;
mod engine;
mod graph;
mod panels;
mod state;
mod theme;
mod timeline;
mod viewer;
mod widgets;

use eframe::egui::{self, vec2, Align2, RichText};
use state::*;
use std::sync::atomic::Ordering::Relaxed;
use theme::*;

impl App {
    /// Majukan jam pemutaran; berhenti menunggu bila frame berikutnya belum siap.
    fn tick(&mut self, ctx: &egui::Context) {
        let sh = self.audio.sh.clone();
        let Some(c) = self.cur().filter(|_| self.playing) else {
            sh.play.store(false, Relaxed);
            return;
        };
        let (fps, (a, z)) = (c.fps, c.work);
        let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
        let mut t = self.time + dt;
        if t >= z {
            if !self.looping {
                self.playing = false;
                self.time = z - 1. / fps;
                sh.play.store(false, Relaxed);
                return;
            }
            t = a + (t - z).min(1. / fps);
        }
        let key = self.frame_key().map(|k| engine::FrameKey { frame: c.frame_of(t), ..k });
        let ready = key.is_some_and(|k| self.engine.get(&k).is_some());
        if ready {
            self.time = t;
            let want = (t * self.audio.rate as f64) as usize;
            // Koreksi hanya bila selisih terdengar.
            if sh.pos.load(Relaxed).abs_diff(want) > self.audio.rate as usize / 20 || !sh.play.load(Relaxed) {
                sh.pos.store(want, Relaxed);
            }
        }
        sh.play.store(ready, Relaxed);
        ctx.request_repaint();
    }
    fn request_frame(&mut self) {
        let (Some(key), Some(c)) = (self.frame_key(), self.cur()) else { return };
        let (a, z) = (c.frame_of(c.work.0 + 0.5 / c.fps), c.frame_of(c.work.1 - 0.5 / c.fps));
        self.engine.request(engine::Req { proj: self.proj.clone(), key, ahead: self.playing.then_some((a, z)) });
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.poll();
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
                let _ = std::fs::remove_file(autosave_path());
            }
        }
        let files: Vec<_> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if let Some(p) = files.iter().find(|f| f.extension().is_some_and(|e| e == "bmotion")) {
            self.guard(After::Open(Some(p.clone())), ctx);
        } else {
            self.import(files, false);
        }
        self.shortcuts(ctx);
        self.tick(ctx);
        let title = format!("{}{} — Bernka Motion", if self.dirty() { "● " } else { "" }, self.path.as_ref().and_then(|p| p.file_stem()).map_or("Tanpa judul".into(), |s| s.to_string_lossy()));
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }

        let fr = |m: f32| egui::Frame::none().fill(PANEL).inner_margin(m);
        egui::TopBottomPanel::top("menu").frame(fr(4.)).show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                for m in cmds::MENUS {
                    ui.menu_button(*m, |ui| {
                        ui.set_min_width(260.);
                        egui::ScrollArea::vertical().max_height(ctx.screen_rect().height() - 60.).show(ui, |ui| self.menu(ui, m));
                        if *m == "Berkas" && !self.prefs.recent.is_empty() {
                            ui.menu_button("Proyek terakhir", |ui| for p in self.prefs.recent.clone() {
                                if ui.button(p.display().to_string()).clicked() {
                                    self.guard(After::Open(Some(p)), ctx);
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                }
            });
        });
        egui::TopBottomPanel::top("tools").frame(fr(5.)).show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("timeline").frame(fr(0.).inner_margin(egui::Margin { top: 5., ..Default::default() })).resizable(true).default_height(330.).height_range(120. ..=ctx.screen_rect().height() * 0.75).show(ctx, |ui| {
            // Isi digambar di area tetap supaya tidak pernah mendorong tinggi panel.
            let r = ui.available_rect_before_wrap();
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r));
            c.set_clip_rect(r.intersect(ui.clip_rect()));
            self.timeline(&mut c);
            ui.allocate_rect(r, egui::Sense::hover());
        });
        egui::SidePanel::left("left").frame(fr(8.)).resizable(true).default_width(300.).width_range(200. ..=520.).show(ctx, |ui| self.left_panel(ui));
        egui::SidePanel::right("right").frame(fr(8.)).resizable(true).default_width(310.).width_range(230. ..=520.).show(ctx, |ui| self.right_panel(ui));
        egui::CentralPanel::default().frame(fr(0.)).show(ctx, |ui| self.viewer(ui));
        self.dialogs(ctx);
        self.request_frame();

        if let Some((s, bad, t)) = &mut self.toast {
            if *t == 0. {
                *t = now;
            }
            let gone = now - *t > if *bad { 6. } else { 3. };
            egui::Area::new("toast".into()).anchor(Align2::CENTER_BOTTOM, vec2(0., -24.)).order(egui::Order::Foreground).interactable(false).show(ctx, |ui| {
                egui::Frame::none().fill(HOVER).rounding(6.).inner_margin(10.).stroke(egui::Stroke::new(1f32, if *bad { ROSE } else { LINE })).show(ui, |ui| ui.label(RichText::new(s.as_str()).color(TEXT)));
            });
            if gone { self.toast = None } else { ctx.request_repaint_after(std::time::Duration::from_millis(300)) }
        }
        if self.pending > 0 {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
    }
}

fn main() -> eframe::Result {
    let open = std::env::args_os().nth(1).map(std::path::PathBuf::from).filter(|p| p.is_file());
    let icon = image::load_from_memory(include_bytes!("../../../assets/icon.png")).ok().map(|i| {
        let i = i.into_rgba8();
        egui::IconData { width: i.width(), height: i.height(), rgba: i.into_raw() }
    });
    let mut vp = egui::ViewportBuilder::default().with_inner_size([1500., 900.]).with_min_inner_size([960., 600.]).with_drag_and_drop(true).with_app_id("bernka-motion");
    if let Some(i) = icon {
        vp = vp.with_icon(i);
    }
    let o = eframe::NativeOptions { viewport: vp, renderer: eframe::Renderer::Glow, ..Default::default() };
    eframe::run_native("Bernka Motion", o, Box::new(move |cc| Ok(Box::new(App::new(cc, open)))))
}
