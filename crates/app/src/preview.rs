//! Pratinjau: panel Preview, rentang putar, cache saat diam, suara, gelombang suara, dan snapshot.
use crate::engine::{Ahead, Req};
use crate::state::*;
use crate::theme::*;
use crate::widgets::icon_button;
use bm_core::*;
use eframe::egui::{self, pos2, vec2, Key, Rect, RichText, Sense};
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

pub const RANGES: [&str; 4] = ["Work Area", "Work Area Extended By Current Time", "Entire Duration", "Play Around Current Time"];
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaySet {
    pub range: usize,
    /// Mulai dari awal rentang, bukan dari waktu sekarang.
    pub from_start: bool,
    /// Frame yang dilewati di antara dua frame yang tampil.
    pub skip: u32,
    pub cache_first: bool,
    /// Saat berhenti, kembali ke waktu semula.
    pub back: bool,
    pub idle: bool,
    pub wave: bool,
    pub open: bool,
}
impl Default for PlaySet {
    fn default() -> Self {
        PlaySet { range: 1, from_start: false, skip: 0, cache_first: false, back: false, idle: true, wave: true, open: false }
    }
}

/// Puncak suara per 5 milidetik, 0 sampai 255.
pub type Wave = Arc<Vec<u8>>;
pub const WAVE_RATE: f64 = 200.;
#[derive(Default, Clone)]
pub struct Waves(Arc<Mutex<HashMap<String, Option<Wave>>>>);
pub fn peaks(d: &[[f32; 2]], rate: u32) -> Vec<u8> {
    let n = (rate as f64 / WAVE_RATE).max(1.);
    (0..(d.len() as f64 / n).ceil() as usize).map(|i| {
        let (a, b) = ((i as f64 * n) as usize, (((i + 1) as f64 * n) as usize).min(d.len()));
        let p = d[a.min(b)..b].iter().fold(0f32, |m, s| m.max(s[0].abs()).max(s[1].abs()));
        // Akar membuat bagian pelan tetap terlihat.
        (p.min(1.).sqrt() * 255.) as u8
    }).collect()
}

impl App {
    /// Rentang yang diputar bila pemutaran dimulai sekarang.
    pub fn play_span(&self) -> (f64, f64) {
        let Some(c) = self.cur() else { return (0., 0.) };
        let (t, (a, z)) = (self.time, c.work);
        let (a, z) = match self.prefs.play.range {
            0 => (a, z),
            1 => (a.min(t), if t >= z - 0.5 / c.fps { c.dur } else { z }),
            2 => (0., c.dur),
            _ => ((t - 1.).max(0.), (t + 1.).min(c.dur)),
        };
        (c.snap(a), z.max(a + 1. / c.fps))
    }
    fn ahead(&self, idle: bool) -> Option<Ahead> {
        let c = self.cur()?;
        let (a, z) = if idle { self.play_span() } else { self.span };
        let f = |t: f64| c.frame_of(t);
        let (a, z) = (f(a + 0.5 / c.fps), f(z - 0.5 / c.fps));
        Some(Ahead { a, z: z.max(a), fps: c.fps, looping: self.looping || idle, every: self.every_frame || idle || self.warm, step: self.prefs.play.skip as i64 + 1, idle })
    }
    pub fn request_frame(&mut self, ctx: &egui::Context) {
        let Some(key) = self.frame_key() else { return };
        let ahead = if self.playing { if self.only_audio { return } else { self.ahead(false) } } else {
            // Cache Frames When Idle: mulai setelah pengguna berhenti sejenak.
            let (now, busy) = ctx.input(|i| (i.time, i.pointer.any_down() || !i.events.is_empty() && i.events.iter().any(|e| !matches!(e, egui::Event::PointerMoved(_) | egui::Event::MouseMoved(_)))));
            if busy { self.last_touch = now }
            let quiet = now - self.last_touch;
            let run = self.jobs.iter().any(|j| *j.state.lock().unwrap() == JobState::Running);
            if !self.prefs.play.idle || self.task.is_some() || run || self.test.is_some() { None } else if quiet > 0.8 { self.ahead(true) } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(0.85 - quiet.clamp(0., 0.8)));
                None
            }
        };
        if ahead.is_some_and(|a| a.idle) { self.want_audio(false) }
        self.engine.request(Req { proj: self.vproj(), key, ahead, side: self.sides() });
    }
    /// Siapkan suara komposisi bila belum sesuai dengan keadaan sekarang.
    pub fn want_audio(&mut self, now: bool) {
        let (Some(id), Some(dur)) = (self.comp, self.cur().map(|c| c.dur)) else { return };
        let k = (self.look, id);
        if self.audio_key == Some(k) { return }
        let other = self.audio_key.is_none_or(|o| o.1 != id);
        if !bm_media::export::has_audio(&self.proj, id) {
            self.audio.sh.silence();
            self.audio_key = Some(k);
            return;
        }
        let _ = now;
        self.audio_key = Some(k);
        self.audio.sh.mix(self.proj.clone(), self.engine.clone(), id, dur, self.audio.rate, self.time, other);
    }
    pub fn toggle_play(&mut self) {
        if self.foot.is_some() { return self.foot_toggle() }
        if self.comp.is_none() { if let Some(i) = self.items.iter().copied().find(|i| self.proj.footage(*i).is_some()) { return self.open_footage(i) } }
        if self.playing { return self.stop() }
        self.start(false);
    }
    /// Shift+Spasi: putar dengan pengaturan pratinjau kedua.
    pub fn toggle_b(&mut self) {
        if self.playing { return self.stop() }
        if self.comp.is_none() || self.foot.is_some() { return self.toggle_play() }
        self.swap_play();
        self.start(false);
    }
    /// Tukar lima pilihan pemutaran; tampilan panelnya tetap milik pengaturan utama.
    fn swap_play(&mut self) {
        let (a, b) = (&mut self.prefs.play, &mut self.prefs.play_b);
        std::mem::swap(&mut a.range, &mut b.range);
        std::mem::swap(&mut a.from_start, &mut b.from_start);
        std::mem::swap(&mut a.skip, &mut b.skip);
        std::mem::swap(&mut a.cache_first, &mut b.cache_first);
        std::mem::swap(&mut a.back, &mut b.back);
        self.swapped = !self.swapped;
    }
    pub fn stop(&mut self) {
        if !self.playing { return }
        self.halt();
        if self.swapped { self.swap_play() }
    }
    fn halt(&mut self) {
        (self.playing, self.warm, self.only_audio) = (false, false, false);
        self.audio.sh.play.store(false, Relaxed);
        if self.prefs.play.back { self.time = self.play_from } else if let Some(t) = self.cur().map(|c| c.snap(self.time)) { self.time = t }
    }
    pub fn start(&mut self, audio: bool) {
        let Some(c) = self.cur() else { return };
        let (fps, dur) = (c.fps, c.dur);
        // Di frame terakhir, memutar berarti mengulang dari awal.
        if self.time >= dur - 1.5 / fps { self.time = c.work.0 }
        self.play_from = self.time;
        self.span = if audio { (self.time, dur) } else { self.play_span() };
        let (a, z) = self.span;
        if self.prefs.play.from_start && !audio || self.time < a || self.time >= z - 1.5 / fps { self.time = a }
        (self.playing, self.only_audio, self.clock) = (true, audio, None);
        self.warm = self.prefs.play.cache_first && !audio;
        self.want_audio(true);
    }
    /// Majukan jam pemutaran. Waktu berjalan sesuai jam; frame yang terlambat dilewati.
    pub fn tick(&mut self, ctx: &egui::Context) {
        let sh = self.audio.sh.clone();
        if !self.playing {
            if self.swapped { self.swap_play() }
            self.clock = None;
            let on = self.scrub.is_some_and(|t| t > std::time::Instant::now());
            if on { ctx.request_repaint_after(std::time::Duration::from_millis(20)) } else { self.scrub = None }
            sh.play.store(on, Relaxed);
            return;
        }
        let Some(c) = self.cur() else { return self.stop() };
        let (fps, dur) = (c.fps, c.dur);
        let (a, z) = (self.span.0, self.span.1.min(dur));
        ctx.request_repaint_after(std::time::Duration::from_secs_f64((0.5 / fps).clamp(0.004, 0.05)));
        if self.warm {
            let (Some(key), Some(ah)) = (self.frame_key(), self.ahead(false)) else { return };
            if !self.engine.ready(&Req { proj: self.proj.clone(), key, ahead: Some(ah), side: vec![] }) { self.clock = None; return }
            self.warm = false;
        }
        if !ctx.input(|i| i.pointer.any_down()) { self.want_audio(true) }
        let now = std::time::Instant::now();
        let dt = self.clock.map_or(0., |p| now.duration_since(p).as_secs_f64().min(0.5));
        self.clock = Some(now);
        let mut t = self.time + dt;
        if t >= z {
            if !self.looping || self.only_audio {
                self.time = (z - 1. / fps).max(a);
                return self.stop();
            }
            t = a + (t - z).rem_euclid((z - a).max(1. / fps));
        }
        if self.every_frame && !self.only_audio {
            // Setiap frame ditunggu, termasuk yang lebih lambat daripada waktu sebenarnya.
            let key = self.frame_key().map(|k| crate::engine::FrameKey { frame: (t * fps + 1e-6).floor() as i64, ..k });
            if !key.is_some_and(|k| self.engine.get(&k).is_some()) { return sh.play.store(false, Relaxed) }
        }
        self.time = t;
        let want = (t * self.audio.rate as f64) as usize;
        // Koreksi hanya bila selisih terdengar.
        if sh.pos.load(Relaxed).abs_diff(want) > self.audio.rate as usize / 15 || !sh.play.load(Relaxed) { sh.pos.store(want, Relaxed) }
        sh.play.store(true, Relaxed);
    }
    /// Bunyikan sepotong suara di waktu sekarang selagi playhead diseret.
    pub fn scrub_audio(&mut self) {
        self.want_audio(true);
        self.audio.sh.pos.store((self.time * self.audio.rate as f64) as usize, Relaxed);
        self.scrub = Some(std::time::Instant::now() + std::time::Duration::from_millis(110));
    }
    /// Gelombang suara sumber layer; dihitung sekali di latar.
    pub fn wave(&self, l: &Layer, ctx: &egui::Context) -> Option<Wave> {
        let LayerKind::Item(i) = l.kind else { return None };
        let key = match &self.proj.item(i)?.kind { ItemKind::Footage(f) if f.has_audio => f.path.clone(), ItemKind::Comp(c) if c.dur < 1800. && bm_media::export::has_audio(&self.proj, i) => format!("komposisi {i} {}", self.look), _ => return None };
        let mut g = self.waves.0.lock().unwrap();
        if let Some(w) = g.get(&key) { return w.clone() }
        g.insert(key.clone(), None);
        let (p, e, w, ctx) = (self.proj.clone(), self.engine.clone(), self.waves.clone(), ctx.clone());
        let _ = std::thread::Builder::new().name("gelombang".into()).stack_size(16 << 20).spawn(move || {
            use bm_render::Media;
            let v = match &p.item(i).map(|i| &i.kind) {
                Some(ItemKind::Footage(f)) => e.media.audio(f).map(|a| peaks(&a.data, a.rate)),
                Some(ItemKind::Comp(c)) => { const R: u32 = 8000; Some(peaks(&bm_render::Renderer::new(&p, &e.media, &e.content).audio(i, 0., (c.dur * R as f64) as usize, R), R)) }
                _ => None,
            };
            let mut g = w.0.lock().unwrap();
            // Gelombang komposisi dari keadaan lama tidak dipakai lagi.
            if key.starts_with("komposisi") { let head = key.rsplit_once(' ').map_or("", |k| k.0).to_string() + " "; g.retain(|k, _| !k.starts_with(&head) || *k == key) }
            g.insert(key, v.map(Arc::new));
            ctx.request_repaint();
        });
        None
    }
    /// Gambar gelombang suara layer di `r`; `mid` = simetris di tengah, selain itu tumbuh dari dasar.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_wave(&self, pt: &egui::Painter, l: &Layer, w: &[u8], r: Rect, k: egui::Color32, mid: bool, t_of: &dyn Fn(f32) -> f64) {
        let f = match l.kind { LayerKind::Item(i) => self.proj.footage(i).cloned(), _ => None };
        let clip = pt.clip_rect();
        let (a, b) = (r.left().max(clip.left()).floor(), r.right().min(clip.right()));
        let src = |x: f32| {
            let t = l.local(t_of(x));
            let t = if l.remap { l.root.child("remap").and_then(|g| g.prop("time")).map_or(t, |p| p.at(t).num()) } else { t };
            match &f { Some(f) if f.loops > 1 || f.rate != 1. => if t >= 0. && t < f.dur { t % (f.dur / f.loops as f64) * f.rate } else { -1. }, _ => t }
        };
        let mut x = a;
        let mut m = egui::Mesh::default();
        while x < b {
            let (u, v) = (src(x) * WAVE_RATE, src(x + 1.) * WAVE_RATE);
            let (i, j) = (u.min(v).floor().max(0.) as usize, (u.max(v).ceil().max(0.) as usize).min(w.len()));
            if u.max(v) >= 0. && i < j {
                let h = w[i..j.max(i + 1).min(w.len())].iter().copied().max().unwrap_or(0) as f32 / 255. * r.height();
                if h > 0.4 { m.add_colored_rect(if mid { Rect::from_center_size(pos2(x + 0.5, r.center().y), vec2(1., h)) } else { Rect::from_min_max(pos2(x, r.bottom() - h), pos2(x + 1., r.bottom())) }, k) }
            }
            x += 1.;
        }
        pt.add(egui::Shape::mesh(m));
    }
    /// Snapshot: Shift+F5 sampai F8 mengambil, menahan F5 sampai F8 menampilkannya. Mengembalikan gambar yang ditahan.
    pub fn snapshot_keys(&mut self, ctx: &egui::Context) -> Option<Arc<egui::ColorImage>> {
        const F: [Key; 4] = [Key::F5, Key::F6, Key::F7, Key::F8];
        let (take, del, show) = ctx.input(|i| {
            let f = |want: fn(&egui::Modifiers) -> bool| i.events.iter().find_map(|e| match e { egui::Event::Key { key, pressed: true, modifiers, .. } if want(modifiers) => F.iter().position(|k| k == key), _ => None });
            (f(|m| m.shift && !m.command), f(|m| m.shift && m.command), if i.modifiers.any() { None } else { F.iter().position(|k| i.key_down(*k)) })
        });
        if let Some(n) = take {
            self.snaps[n] = self.frame_key().and_then(|k| self.engine.near(&k, 5)).map(|x| x.1);
            self.say(format!("Snapshot {} diambil. Tahan F{} untuk membandingkan.", n + 1, n + 5));
        }
        if let Some(n) = del { self.snaps[n] = None; self.say(format!("Snapshot {} dihapus", n + 1)) }
        show.and_then(|n| self.snaps[n].clone())
    }
    pub fn preview_panel(&mut self, ctx: &egui::Context) {
        if !self.prefs.play.open { return }
        // Saat Shift+Spasi sedang memutar, kedua pengaturan sedang bertukar tempat.
        let other = self.play_tab != self.swapped;
        let (mut p, mut open) = (if other { self.prefs.play_b.clone() } else { self.prefs.play.clone() }, true);
        (p.idle, p.wave) = (self.prefs.play.idle, self.prefs.play.wave);
        let before = serde_json::to_string(&p).ok();
        let at = self.view.area.left_top() + vec2(14., 30.);
        let res = ["Auto", "Full", "Half", "Third", "Quarter"];
        egui::Window::new("Preview").open(&mut open).resizable(false).collapsible(false).default_pos(at).show(ctx, |ui| {
            ui.set_width(286.);
            ui.horizontal(|ui| {
                use crate::cmds::Cmd;
                for (c, i, n) in [(Cmd::Home, ic::SKIP_BACK, "First Frame"), (Cmd::PrevFrame, ic::CARET_LEFT, "Previous Frame"), (Cmd::Play, if self.playing { ic::PAUSE } else { ic::PLAY }, "Play/Stop"), (Cmd::NextFrame, ic::CARET_RIGHT, "Next Frame"), (Cmd::End, ic::SKIP_FORWARD, "Last Frame"), (Cmd::PlayAudio, ic::MUSIC_NOTES, "Audio Only")] {
                    if icon_button(ui, i, c == Cmd::Play && self.playing, n).clicked() { self.run(c, ui.ctx()) }
                }
                if icon_button(ui, ic::REPEAT, self.looping, "Loop").clicked() { self.looping = !self.looping }
                let m = self.audio.sh.mute.load(Relaxed);
                if icon_button(ui, if m { ic::SPEAKER_SLASH } else { ic::SPEAKER_HIGH }, !m, "Mute Audio").clicked() { self.audio.sh.mute.store(!m, Relaxed) }
            });
            // Pengukur suara.
            let on = self.audio.sh.play.load(Relaxed);
            for c in 0..2 {
                let (r, _) = ui.allocate_exact_size(vec2(286., 5.), Sense::hover());
                let v = if on { (self.audio.sh.peak[c].load(Relaxed) as f32 / 1000.).min(1.) } else { 0. };
                ui.painter().rect_filled(r, 2., RAISED);
                ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * v.sqrt(), r.height())), 2., if v > 0.98 { ROSE } else { MINT });
            }
            ui.add_space(4.);
            egui::Grid::new("pv").num_columns(2).spacing([12., 8.]).show(ui, |ui| {
                ui.label("Shortcut");
                egui::ComboBox::from_id_salt("pvk").width(170.).selected_text(if self.play_tab { "Shift+Spacebar" } else { "Spacebar" }).show_ui(ui, |ui| { ui.selectable_value(&mut self.play_tab, false, "Spacebar"); ui.selectable_value(&mut self.play_tab, true, "Shift+Spacebar"); });
                ui.end_row();
                ui.label("Range");
                egui::ComboBox::from_id_salt("pvr").width(170.).selected_text(RANGES[p.range.min(3)]).truncate().show_ui(ui, |ui| for (i, n) in RANGES.iter().enumerate() { ui.selectable_value(&mut p.range, i, *n); });
                ui.end_row();
                ui.label("Play From");
                egui::ComboBox::from_id_salt("pvf").width(170.).selected_text(if p.from_start { "Start Of Range" } else { "Current Time" }).show_ui(ui, |ui| { ui.selectable_value(&mut p.from_start, false, "Current Time"); ui.selectable_value(&mut p.from_start, true, "Start Of Range"); });
                ui.end_row();
                ui.label("Skip");
                ui.add(egui::DragValue::new(&mut p.skip).range(0..=20).suffix(" frame"));
                ui.end_row();
                ui.label("Resolution");
                egui::ComboBox::from_id_salt("pvs").width(110.).selected_text(res[self.view.res.min(4) as usize]).show_ui(ui, |ui| for (i, n) in res.iter().enumerate() { ui.selectable_value(&mut self.view.res, i as u32, *n); });
                ui.end_row();
            });
            ui.add_space(4.);
            ui.checkbox(&mut p.cache_first, "Cache Before Playback").on_hover_text("Siapkan semua frame dulu supaya pemutarannya mulus sejak awal");
            ui.checkbox(&mut self.every_frame, "Play Every Frame").on_hover_text("Tampilkan semua frame walau lebih lambat dari waktu sebenarnya");
            ui.checkbox(&mut p.idle, "Cache Frames When Idle").on_hover_text("Siapkan frame saat Anda berhenti bekerja sejenak");
            let mut stay = !p.back;
            if ui.checkbox(&mut stay, "Move Time to Preview Time").on_hover_text("Saat berhenti, playhead tetap di tempat terakhir. Bila mati, kembali ke tempat mulai").changed() { p.back = !stay }
            if let (Some(k), Some(c)) = (self.frame_key(), self.cur()) {
                let (a, z) = self.play_span();
                let (a, z) = (c.frame_of(a + 0.5 / c.fps), c.frame_of(z - 0.5 / c.fps));
                let n = self.engine.cached(k).iter().filter(|f| (a..=z).contains(*f)).count();
                ui.label(RichText::new(format!("{n} dari {} frame siap di memori", z - a + 1)).small().color(MUTED));
            }
        });
        if !open { self.prefs.play.open = false; self.prefs.save() }
        if serde_json::to_string(&p).ok() != before {
            (self.prefs.play.idle, self.prefs.play.wave) = (p.idle, p.wave);
            if other { self.prefs.play_b = p } else { p.open = open; self.prefs.play = p }
            self.prefs.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn puncak_mengikuti_hentakan() {
        let mut d = vec![[0f32; 2]; 48_000];
        for s in &mut d[24_000..24_100] { *s = [0.25, -0.81] }
        let p = peaks(&d, 48_000);
        assert_eq!(p.len(), 200);
        assert_eq!(p.iter().position(|v| *v > 0), Some(100));
        assert_eq!(p[100], 229);
        assert_eq!(p.iter().filter(|v| **v > 0).count(), 1);
    }
}
