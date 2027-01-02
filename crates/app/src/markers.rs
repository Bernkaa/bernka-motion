//! Marker komposisi dan layer: perisai di penggaris waktu, Marker Settings, dan marker bernomor.
use crate::cmds::Cmd;
use crate::dialogs::{primary, window};
use crate::state::*;
use crate::theme::*;
use bm_core::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Key, Pos2, Rect, Sense, Stroke, Ui};

const SHIELD: Color32 = Color32::from_rgb(0xa3, 0xa8, 0xb0);

fn list(c: &mut Comp, layer: Option<u64>) -> Option<&mut Vec<Marker>> {
    match layer { Some(l) => c.layer_mut(l).map(|l| &mut l.markers), None => Some(&mut c.markers) }
}
/// Marker bernomor hasil Shift+angka.
fn digit(m: &Marker) -> bool {
    m.text.len() == 1 && m.text.as_bytes()[0].is_ascii_digit()
}

impl App {
    /// Tambah marker pada waktu sekarang: di layer terpilih, atau di komposisi bila tidak ada yang dipilih.
    /// Bila sudah ada marker di frame itu, pengaturannya dibuka.
    pub fn add_marker(&mut self, comp_only: bool, ask: bool) {
        let Some(c) = self.cur() else { return };
        let (t, e) = (self.time, 0.5 / c.fps);
        let ids: Vec<u64> = if comp_only { vec![] } else { self.sel.iter().copied().filter(|i| c.layer(*i).is_some_and(|l| !l.lock)).collect() };
        let first = ids.first().copied();
        let at = first.and_then(|i| c.layer(i)).map_or(t, |l| l.local(t));
        let have = match first.and_then(|i| c.layer(i)) { Some(l) => l.markers.iter().position(|m| (l.to_comp(m.t) - t).abs() < e), None => c.markers.iter().position(|m| (m.t - t).abs() < e) };
        // Saat lagu berjalan, ketukan kedua di frame yang sama diabaikan, bukan membuka dialog.
        if have.is_some() && self.playing { return }
        if let Some(i) = have {
            let m = match first.and_then(|i| c.layer(i)) { Some(l) => l.markers[i].clone(), None => c.markers[i].clone() };
            self.dialog = Some(Dialog::Marker { layer: first, i: Some(i), m });
            return;
        }
        if ask { self.dialog = Some(Dialog::Marker { layer: first, i: None, m: Marker::at(at, "") }); return }
        if ids.is_empty() {
            self.edit_comp("Add Marker", false, |c| c.markers.push(Marker::at(t, "")));
        } else {
            self.edit_layers("Add Marker", false, &ids, |l| { let t = l.local(t); l.markers.push(Marker::at(t, "")) });
        }
    }
    /// Shift+angka menaruh marker bernomor; angka saja melompat ke sana.
    fn numbered(&mut self, n: usize, put: bool) {
        let (t, s) = (self.time, n.to_string());
        if put {
            self.edit_comp("Set Numbered Marker", false, |c| match c.markers.iter_mut().find(|m| m.text == s) { Some(m) => m.t = t, None => c.markers.push(Marker::at(t, &*s)) });
        } else if let Some(m) = self.cur().and_then(|c| c.markers.iter().find(|m| m.text == s)).map(|m| m.t) {
            self.seek(m);
        } else if n == 0 {
            // Papan angka 0 memutar, seperti di After Effects, selama belum ada marker bernomor 0.
            if self.playing { self.stop() } else { self.start(false) }
        }
    }
    pub fn marker_keys(&mut self, ctx: &egui::Context) {
        if self.comp.is_none() || self.foot.is_some() { return }
        const NUM: [Key; 10] = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        let (mut hit, mut star) = (None, None);
        ctx.input(|i| for e in &i.events {
            match e {
                // F22 = bintang di papan angka (lihat vendor/egui-winit).
                egui::Event::Key { key: Key::F22, pressed: true, repeat: false, modifiers, .. } => star = Some(modifiers.alt),
                // Dengan Shift, tombol logisnya bisa berupa tanda baca; tombol fisiknya tetap angka.
                egui::Event::Key { key, physical_key, pressed: true, repeat: false, modifiers } if !modifiers.command && !modifiers.alt => {
                    if let Some(n) = NUM.iter().position(|k| k == key || Some(*k) == *physical_key) { hit = Some((n, modifiers.shift)) }
                }
                _ => {}
            }
        });
        // Bintang dari Shift+8 adalah marker nomor 8; bintang dari papan angka menambah marker.
        if let Some((n, put)) = hit { self.numbered(n, put) } else if let Some(alt) = star { self.add_marker(false, alt) }
    }
    pub fn clear_markers(&mut self, layer: Option<u64>) {
        self.edit_comp("Delete All Markers", false, |c| if let Some(v) = list(c, layer) { v.clear() });
    }
    /// Gambar dan layani satu marker. `o` = titik tengah perisai, `next` = tepi kanan ruang untuk teksnya.
    #[allow(clippy::too_many_arguments)]
    pub fn marker(&mut self, ui: &mut Ui, pt: &egui::Painter, o: Pos2, m: &Marker, layer: Option<u64>, i: usize, next: f32, t_of: &dyn Fn(f32) -> f64, x_of: &dyn Fn(f64) -> f32) {
        let Some(c) = self.comp.and_then(|i| self.proj.comp(i)) else { return };
        let (fps, dur) = (c.fps, c.dur);
        let (start, rate) = layer.and_then(|l| c.layer(l)).map_or((0., 1.), |l| (l.start, l.stretch / 100.));
        let comp_t = start + m.t * rate;
        let k = if m.color == 0 { SHIELD } else { LABELS[m.color as usize % 16].gamma_multiply(1.35) };
        let s = if layer.is_some() { 0.8 } else { 1. };
        let live = !self.tl.lock_marks;
        let r = ui.interact(Rect::from_center_size(o, vec2(15., 17.) * s), ui.id().with(("mk", layer, i)), if live { Sense::click_and_drag() } else { Sense::click() });
        let hot = r.hovered() || r.dragged();
        if m.dur > 0. {
            let b = Rect::from_min_max(pos2(o.x, o.y - 2.5 * s), pos2(x_of(comp_t + m.dur * rate.abs()).max(o.x + 2.), o.y + 2.5 * s));
            pt.rect_filled(b, 1., k.gamma_multiply(0.55));
            pt.rect_filled(Rect::from_center_size(b.right_center(), vec2(2., 11. * s)), 0., k);
        }
        let v = |x: f32, y: f32| o + vec2(x, y) * s;
        pt.add(egui::Shape::convex_polygon(vec![v(-6.5, -7.), v(6.5, -7.), v(6.5, 2.), v(0., 7.5), v(-6.5, 2.)], if hot { k.gamma_multiply(1.25) } else { k }, Stroke::new(1f32, if hot { TEXT } else { Color32::from_black_alpha(150) })));
        if digit(m) {
            pt.text(o - vec2(0., 1.), Align2::CENTER_CENTER, &m.text, sans(10.5 * s), BG);
        } else if !m.text.is_empty() {
            let room = Rect::from_min_max(pos2(o.x + 9., o.y - 9.), pos2(next.max(o.x + 9.), o.y + 9.));
            let line = m.text.lines().next().unwrap_or("");
            pt.with_clip_rect(room.intersect(pt.clip_rect())).text(pos2(o.x + 10., o.y), Align2::LEFT_CENTER, line, sans(10.5), TEXT);
        }
        // Ujung durasi bisa ditarik langsung.
        if m.dur > 0. && live {
            let x = x_of(comp_t + m.dur * rate.abs());
            let e = ui.interact(Rect::from_center_size(pos2(x, o.y), vec2(9., 16. * s)), ui.id().with(("mkz", layer, i)), Sense::drag());
            if e.hovered() || e.dragged() { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal) }
            if let (true, Some(q)) = (e.dragged(), e.interact_pointer_pos()) {
                let t = (t_of(q.x).clamp(0., dur) * fps).round() / fps;
                let d = ((t - comp_t) / rate.abs().max(1e-6)).max(0.);
                self.edit_comp("Marker Duration", true, |c| if let Some(m) = list(c, layer).and_then(|v| v.get_mut(i)) { m.dur = d });
            }
        }
        let code = self.cur().map_or(String::new(), |c| c.timecode(comp_t));
        let r = r.on_hover_ui(|ui| {
            ui.label(if m.dur > 0. { format!("{code}, {:.2} dtk", m.dur) } else { code.clone() });
            if !m.text.is_empty() { ui.label(&m.text); }
        });
        if live && r.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            if let Some(q) = r.interact_pointer_pos() {
                let t = (t_of(q.x).clamp(0., dur) * fps).round() / fps;
                // Alt menarik panjangnya, seperti membelah marker menjadi awal dan akhir.
                if ui.input(|i| i.modifiers.alt) {
                    let d = ((t - comp_t) / rate.abs().max(1e-6)).max(0.);
                    self.edit_comp("Marker Duration", true, |c| if let Some(m) = list(c, layer).and_then(|v| v.get_mut(i)) { m.dur = d });
                } else {
                    self.edit_comp("Move Marker", true, |c| if let Some(m) = list(c, layer).and_then(|v| v.get_mut(i)) { m.t = (t - start) / if rate.abs() < 1e-6 { 1. } else { rate } });
                }
            }
        }
        if r.clicked() && ui.input(|i| i.modifiers.command) {
            return self.edit_comp("Delete Marker", false, |c| if let Some(v) = list(c, layer) { if i < v.len() { v.remove(i); } });
        }
        if r.double_clicked() { self.dialog = Some(Dialog::Marker { layer, i: Some(i), m: m.clone() }) } else if r.clicked() { self.seek(comp_t) }
        r.context_menu(|ui| {
            ui.set_min_width(170.);
            if ui.button("Settings...").clicked() { self.dialog = Some(Dialog::Marker { layer, i: Some(i), m: m.clone() }); ui.close_menu() }
            ui.separator();
            if ui.button("Delete This Marker").clicked() {
                self.edit_comp("Delete Marker", false, |c| if let Some(v) = list(c, layer) { if i < v.len() { v.remove(i); } });
                ui.close_menu();
            }
            if ui.button("Delete All Markers").clicked() { self.clear_markers(layer); ui.close_menu() }
            ui.separator();
            if ui.checkbox(&mut self.tl.lock_marks, "Lock Markers").clicked() { ui.close_menu() }
        });
    }
    /// Isi dialog Marker Settings. Mengembalikan apakah dialog tetap terbuka.
    pub fn marker_dialog(&mut self, ctx: &egui::Context, layer: Option<u64>, i: Option<usize>, m: &mut Marker, enter: bool) -> bool {
        let Some(c) = self.cur().cloned() else { return false };
        let (start, rate) = match layer { Some(l) => match c.layer(l) { Some(l) => (l.start, if l.stretch.abs() < 1e-4 { 1. } else { l.stretch / 100. }), None => return false }, None => (0., 1.) };
        let (mut ok, mut del) = (false, false);
        let keep = window(ctx, if layer.is_some() { "Layer Marker" } else { "Composition Marker" }, 380., |ui| {
            egui::Grid::new("mks").num_columns(2).spacing([14., 10.]).show(ui, |ui| {
                ui.label("Time");
                ui.horizontal(|ui| {
                    let mut t = start + m.t * rate;
                    if ui.add(egui::DragValue::new(&mut t).range(0. ..=c.dur).speed(1. / c.fps).max_decimals(3).suffix(" dtk")).changed() { m.t = (c.snap(t) - start) / rate }
                    ui.weak(c.timecode(t));
                });
                ui.end_row();
                ui.label("Duration");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut m.dur).range(0. ..=86400.).speed(1. / c.fps).max_decimals(3).suffix(" dtk"));
                    ui.weak(c.length(m.dur));
                });
                ui.end_row();
                ui.label("Comment");
                let r = ui.add(egui::TextEdit::multiline(&mut m.text).desired_rows(3).desired_width(260.).return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter)));
                if ui.memory(|m| m.focused().is_none()) { r.request_focus() }
                ui.end_row();
                ui.label("Label");
                ui.horizontal(|ui| for (n, k) in LABELS.iter().enumerate() {
                    let (b, r) = ui.allocate_exact_size(vec2(18., 18.), Sense::click());
                    ui.painter().rect(b, 3., if n == 0 { SHIELD } else { *k }, if m.color as usize == n { Stroke::new(2f32, TEXT) } else { Stroke::NONE });
                    if r.clicked() { m.color = n as u8 }
                });
                ui.end_row();
            });
            ui.add_space(8.);
            ui.horizontal(|ui| {
                ok = ui.add(primary("OK")).clicked() || enter && !ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: Key::Enter, modifiers, .. } if modifiers.shift)));
                if i.is_some() { del = ui.button("Delete").clicked() }
            });
        });
        if ok || del {
            let m = Marker { text: m.text.trim_end().to_string(), ..m.clone() };
            self.edit_comp(if del { "Delete Marker" } else { "Marker Settings" }, false, |c| if let Some(v) = list(c, layer) {
                match i { Some(i) if i < v.len() => if del { v.remove(i); } else { v[i] = m }, _ => v.push(m) }
            });
            return false;
        }
        keep
    }
    pub fn marker_cmd(&mut self, c: Cmd) {
        let one = self.sel.first().copied();
        match c {
            Cmd::CompMarker => self.add_marker(true, false),
            Cmd::MarkerSet => self.add_marker(false, true),
            Cmd::MarkersDel => self.clear_markers(one),
            Cmd::MarkersLock => { self.tl.lock_marks = !self.tl.lock_marks; self.say(if self.tl.lock_marks { "Marker dikunci" } else { "Marker bisa digeser lagi" }) }
            _ => self.add_marker(false, false),
        }
    }
}
