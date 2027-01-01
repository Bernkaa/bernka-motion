//! Panel Footage: putar video, suara, atau gambar dari panel Project tanpa membuat komposisi.
use crate::engine::{Ahead, FrameKey, Req};
use crate::widgets::icon_button;
use crate::state::*;
use crate::theme::*;
use bm_core::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

pub struct Foot {
    pub item: u64,
    name: String,
    /// Proyek kecil berisi satu komposisi dengan footage ini saja.
    proj: Arc<Project>,
    comp: u64,
    time: f64,
    playing: bool,
    clock: Option<std::time::Instant>,
    tex: Option<egui::TextureHandle>,
    shown: Option<FrameKey>,
    /// Bagian yang dipakai saat ditambahkan ke komposisi.
    range: (f64, f64),
}
impl App {
    pub fn open_footage(&mut self, item: u64) {
        let Some(it) = self.proj.item(item) else { return };
        let ItemKind::Footage(f) = &it.kind else { return };
        if f.kind == FootageKind::Model { return self.insert_item(item) }
        let mut p = Project { color: self.proj.color.clone(), ..Project::default() };
        let (fps, dur) = (if f.fps > 0. { f.fps } else { 30. }, if f.dur > 0. { f.dur } else { 5. });
        let (w, h) = if f.w > 0 { (f.w, f.h) } else { (1280, 720) };
        let inner = p.add(&it.name, it.kind.clone(), None);
        let mut c = Comp::new(w, h, fps, dur);
        let mut l = Layer::new(&it.name, LayerKind::Item(inner), dur, [w as f64, h as f64]);
        l.tr_mut("anchor").value = Value::V3([w as f64 / 2., h as f64 / 2., 0.]);
        c.layers.push(l);
        let comp = p.add("Footage", ItemKind::Comp(c), None);
        self.playing = false;
        self.audio_key = None;
        *self.audio.sh.data.lock().unwrap() = Default::default();
        if f.has_audio {
            let (p, e, sh, r) = (Arc::new(p.clone()), self.engine.clone(), self.audio.sh.clone(), self.audio.rate);
            let mark = comp;
            let now = self.foot_mark.clone();
            now.store(mark, Relaxed);
            std::thread::spawn(move || {
                let d = bm_render::Renderer::new(&p, &e.media, &e.content).audio(mark, 0., (dur * r as f64) as usize, r);
                if now.load(Relaxed) == mark { *sh.data.lock().unwrap() = Arc::new(d) }
            });
        }
        self.foot = Some(Foot { item, name: it.name.clone(), proj: Arc::new(p), comp, time: 0., playing: f.dur > 0., clock: None, tex: None, shown: None, range: (0., dur) });
    }
    pub fn close_footage(&mut self) {
        self.foot = None;
        self.foot_mark.store(0, Relaxed);
        self.audio.sh.play.store(false, Relaxed);
        *self.audio.sh.data.lock().unwrap() = Default::default();
        self.audio_key = None;
    }
    pub fn foot_toggle(&mut self) {
        if let Some(f) = &mut self.foot { f.playing = !f.playing; f.clock = None }
    }
    /// Geser waktu panel Footage sebanyak `n` frame.
    pub fn foot_step(&mut self, n: i64) {
        if let Some(f) = &mut self.foot {
            let Some(c) = f.proj.comp(f.comp) else { return };
            f.playing = false;
            f.time = c.time_of((c.frame_of(f.time) + n).clamp(0, c.frames() - 1));
        }
    }
    pub fn footage_view(&mut self, ui: &mut Ui, full: Rect) {
        let Some(mut f) = self.foot.take() else { return };
        let p = f.proj.clone();
        let Some(c) = p.comp(f.comp) else { return };
        let (bar, head) = (Rect::from_min_max(pos2(full.left(), full.bottom() - 66.), full.max), Rect::from_min_size(full.min, vec2(full.width(), 30.)));
        let area = Rect::from_min_max(pos2(full.left(), head.bottom()), pos2(full.right(), bar.top()));
        ui.painter().rect_filled(full, 0., PANEL);
        ui.painter().rect_filled(area, 0., BG);
        let (mut close, mut add, mut fresh) = (false, false, false);
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(head.shrink2(vec2(10., 2.))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        u.label(RichText::new(format!("{}  Footage: {}", ic::FILM_SLATE, f.name)).color(TEXT));
        u.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if icon_button(ui, ic::X, false, "Tutup panel Footage").clicked() { close = true }
            ui.label(RichText::new(format!("{}x{}   {:.3} fps   {:.2} dtk", c.w, c.h, c.fps, c.dur)).font(mono(11.)).color(MUTED));
        });
        // Jam putar.
        let still = self.proj.footage(f.item).is_some_and(|x| x.dur <= 0.);
        let sh = self.audio.sh.clone();
        if f.playing && !still {
            let now = std::time::Instant::now();
            f.time += f.clock.map_or(0., |p| now.duration_since(p).as_secs_f64().min(0.5));
            f.clock = Some(now);
            if f.time >= f.range.1 { f.time = f.range.0 }
            let want = (f.time * self.audio.rate as f64) as usize;
            if sh.pos.load(Relaxed).abs_diff(want) > self.audio.rate as usize / 15 || !sh.play.load(Relaxed) { sh.pos.store(want, Relaxed) }
            sh.play.store(true, Relaxed);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64((0.5 / c.fps).clamp(0.004, 0.05)));
        } else {
            f.clock = None;
            sh.play.store(false, Relaxed);
        }
        let z = ((area.width() - 24.) / c.w as f32).min((area.height() - 24.) / c.h as f32).max(0.01);
        let res = if z <= 0.26 { 250 } else if z <= 0.53 { 500 } else { 1000 };
        let key = FrameKey { rev: u64::MAX, comp: f.comp, frame: c.frame_of(f.time).clamp(0, c.frames() - 1), res };
        let last = c.frames() - 1;
        self.engine.request(Req { proj: p.clone(), key, ahead: (f.playing && !still).then_some(Ahead { a: 0, z: last, fps: c.fps, looping: true, every: false }) });
        if let Some((k, i)) = self.engine.near(&key, if f.playing { (c.fps * 2.) as i64 } else { 0 }) {
            if f.shown != Some(k) {
                match &mut f.tex { Some(t) => t.set(i, egui::TextureOptions::LINEAR), None => f.tex = Some(ui.ctx().load_texture("footage", i, egui::TextureOptions::LINEAR)) }
                f.shown = Some(k);
            }
        }
        let img = Rect::from_center_size(area.center(), vec2(c.w as f32, c.h as f32) * z);
        let pt = ui.painter_at(area);
        if self.proj.footage(f.item).is_some_and(|x| x.kind == FootageKind::Audio) {
            pt.text(area.center(), Align2::CENTER_CENTER, ic::WAVEFORM, sans(64.), if f.playing { EMBER } else { MUTED });
        } else if let Some(t) = &f.tex {
            pt.rect_filled(img, 0., Color32::BLACK);
            pt.image(t.id(), img, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
        } else {
            pt.text(area.center(), Align2::CENTER_CENTER, "Membaca...", sans(13.), MUTED);
        }
        if let Some(e) = self.proj.footage(f.item).and_then(|x| self.engine.media.errors.lock().unwrap().get(&x.path).cloned()) { pt.text(area.center_bottom() - vec2(0., 14.), Align2::CENTER_BOTTOM, e, sans(12.), ROSE); }
        if ui.interact(area, ui.id().with("footarea"), Sense::click()).clicked() && !still { f.playing = !f.playing; f.clock = None }
        // Penggaris.
        let tr = Rect::from_min_size(bar.min + vec2(14., 8.), vec2(bar.width() - 28., 16.));
        if !still {
            let x = |t: f64| tr.left() + (t / c.dur) as f32 * tr.width();
            let pt = ui.painter_at(bar);
            pt.rect_filled(tr.shrink2(vec2(0., 5.)), 3., RAISED);
            pt.rect_filled(Rect::from_min_max(pos2(x(f.range.0), tr.top() + 5.), pos2(x(f.range.1), tr.bottom() - 5.)), 3., EMBER_DIM);
            let r = ui.interact(tr.expand2(vec2(6., 4.)), ui.id().with("footbar"), Sense::click_and_drag());
            if let Some(m) = r.interact_pointer_pos() { f.time = (((m.x - tr.left()) / tr.width()) as f64 * c.dur).clamp(0., c.dur - 0.5 / c.fps); f.clock = None }
            pt.line_segment([pos2(x(f.time), tr.top() - 2.), pos2(x(f.time), tr.bottom() + 2.)], Stroke::new(2f32, EMBER));
        }
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(bar.left() + 10., tr.bottom() + 4.), bar.max - vec2(10., 2.))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if !still {
            if icon_button(&mut u, ic::CARET_LEFT, false, "Previous Frame").clicked() { f.playing = false; f.time = (f.time - 1. / c.fps).max(0.) }
            if icon_button(&mut u, if f.playing { ic::PAUSE } else { ic::PLAY }, f.playing, "Play/Stop (Spasi)").clicked() { f.playing = !f.playing; f.clock = None }
            if icon_button(&mut u, ic::CARET_RIGHT, false, "Next Frame").clicked() { f.playing = false; f.time = (f.time + 1. / c.fps).min(c.dur - 0.5 / c.fps) }
            u.label(RichText::new(c.timecode(f.time)).font(mono(12.)).color(EMBER));
            if u.button("Set In").on_hover_text("Bagian sebelum titik ini tidak ikut ditambahkan").clicked() { f.range.0 = f.time.min(f.range.1 - 1. / c.fps).max(0.) }
            if u.button("Set Out").on_hover_text("Bagian sesudah titik ini tidak ikut ditambahkan").clicked() { f.range.1 = (f.time + 1. / c.fps).clamp(f.range.0 + 1. / c.fps, c.dur) }
        }
        u.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if self.comp.is_some() && ui.add(egui::Button::new(RichText::new("Add to Comp").color(BG)).fill(EMBER)).on_hover_text("Tambahkan bagian yang dipilih ke komposisi, mulai dari waktu sekarang").clicked() { add = true }
            let b = egui::Button::new(RichText::new("New Composition").color(if self.comp.is_none() { BG } else { TEXT }));
            if ui.add(if self.comp.is_none() { b.fill(EMBER) } else { b }).on_hover_text("Buat komposisi dengan ukuran, fps, dan durasi footage ini").clicked() { fresh = true }
        });
        let (item, range, dur) = (f.item, f.range, c.dur);
        self.foot = Some(f);
        if add {
            self.close_footage();
            self.insert_item(item);
            if range != (0., dur) && !still { self.trim_new(range) }
        } else if fresh {
            self.close_footage();
            self.comp_from(&[item]);
        } else if close {
            self.close_footage();
        }
    }
    /// Pangkas layer yang baru ditambahkan ke bagian sumber `a..b`.
    fn trim_new(&mut self, (a, b): (f64, f64)) {
        let t = self.time;
        self.edit_layers("Trim Layer", true, &self.sel.clone(), |l| { l.start = t - a; l.tin = t; l.tout = l.tout.min(t + b - a) });
    }
    /// Komposisi baru seukuran footage pertama, berisi semua item yang dipilih.
    pub fn comp_from(&mut self, items: &[u64]) {
        let Some(first) = items.first().copied() else { return };
        let f = self.comp_form(Some(first));
        let mut id = 0;
        self.edit("New Comp from Selection", false, |p| id = p.add(&f.name, ItemKind::Comp(f.c), None));
        self.time = 0.;
        self.open_comp(id);
        for i in items.iter().rev() { self.insert_item(*i) }
    }
}
