//! Tambahan 1.9: Scene Edit Detection, dialog Sequence Layers dan New Comp from Selection, panel Paint dan Brushes, Align, kamera, dan Pre-render.
use crate::dialogs::{primary, window};
use crate::state::*;
use crate::theme::*;
use crate::widgets::icon_button;
use bm_core::*;
use bm_render::Media;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};

pub enum More {
    /// Kepekaan 0 sampai 100; hasil: 0 marker, 1 potong layer, 2 potong lalu Pre-compose.
    Scenes { sens: f64, how: usize },
    Sequence { overlap: bool, dur: f64, fade: usize },
    FromSel { single: bool, still: f64, seq: bool, overlap: bool, dur: f64, fade: usize },
}
/// Ujung kuas di panel Brushes.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Tip { pub size: f64, pub hard: f64 }
pub fn tips() -> Vec<Tip> { [(1., 100.), (3., 100.), (5., 100.), (9., 100.), (13., 100.), (19., 100.), (5., 0.), (9., 0.), (13., 0.), (17., 0.), (21., 0.), (27., 0.), (35., 0.), (45., 0.), (65., 0.), (100., 0.), (200., 0.), (300., 0.)].map(|(size, hard)| Tip { size, hard }).to_vec() }

/// Kesan ringkas satu frame: kisi terang 16x9 dan histogram warna 4x4x4.
pub struct Look { grid: Vec<[f32; 3]>, hist: [f32; 64] }
pub fn look(b: &bm_render::Buf) -> Look {
    let (gw, gh) = (16usize, 9usize);
    let (mut g, mut n, mut h) = (vec![[0f32; 3]; gw * gh], vec![0f32; gw * gh], [0f32; 64]);
    let st = (b.w / 96).max(1);
    let mut all = 0f32;
    for y in (0..b.h).step_by(st) { for x in (0..b.w).step_by(st) {
        let p = b.px[y * b.w + x];
        let i = y * gh / b.h.max(1) * gw + x * gw / b.w.max(1);
        for c in 0..3 { g[i][c] += p[c] }
        n[i] += 1.;
        let q = |v: f32| (v.clamp(0., 0.999) * 4.) as usize;
        h[q(p[0]) * 16 + q(p[1]) * 4 + q(p[2])] += 1.;
        all += 1.;
    } }
    g.iter_mut().zip(&n).for_each(|(g, n)| g.iter_mut().for_each(|v| *v /= n.max(1.)));
    h.iter_mut().for_each(|v| *v /= all.max(1.));
    Look { grid: g, hist: h }
}
/// Beda dua frame, 0 sama sampai sekitar 1. Keduanya harus berubah: gerak kamera mengubah kisi tetapi tidak histogramnya.
pub fn jump(a: &Look, b: &Look) -> f32 {
    let g = a.grid.iter().zip(&b.grid).map(|(a, b)| (0..3).map(|i| (a[i] - b[i]).abs()).sum::<f32>() / 3.).sum::<f32>() / a.grid.len() as f32;
    let h = a.hist.iter().zip(&b.hist).map(|(a, b)| (a - b).abs()).sum::<f32>() / 2.;
    ((g * 4.).min(1.) * h).sqrt()
}
/// Nomor frame awal adegan baru. Lonjakan harus menonjol dari sekitarnya, supaya kilatan dan gerak cepat tidak ikut terpotong.
pub fn cuts(d: &[f32], sens: f64) -> Vec<usize> {
    let th = 0.62 - 0.5 * (sens as f32 / 100.).clamp(0., 1.);
    let mut v: Vec<usize> = vec![];
    for i in 0..d.len() {
        let near = (i.saturating_sub(6)..(i + 7).min(d.len())).filter(|j| *j != i).map(|j| d[j]).fold((0f32, 0f32), |a, x| (a.0 + x, a.1 + 1.));
        let mean = near.0 / near.1.max(1.);
        if d[i] > th && d[i] > mean * 2.2 && v.last().is_none_or(|l| i + 1 - l >= 5) { v.push(i + 1) }
    }
    v
}
fn fade_row(ui: &mut Ui, overlap: &mut bool, dur: &mut f64, fade: &mut usize) {
    ui.label("");
    ui.checkbox(overlap, "Overlap");
    ui.end_row();
    if !*overlap { return }
    ui.label("Duration");
    ui.add(egui::DragValue::new(dur).range(0.04..=3600.).speed(0.05).max_decimals(3).suffix(" dtk"));
    ui.end_row();
    ui.label("Transition");
    let n = ["Off", "Dissolve Front Layer", "Cross Dissolve Front and Back Layers"];
    egui::ComboBox::from_id_salt("seqf").selected_text(n[*fade]).width(250.).show_ui(ui, |ui| for (i, n) in n.iter().enumerate() { ui.selectable_value(fade, i, *n); });
    ui.end_row();
}
/// Urutkan layer satu demi satu. `over` = lama tumpang tindih; `fade` seperti di dialognya.
pub fn sequence(c: &mut Comp, ids: &[u64], over: f64, fade: usize) {
    let mut end: Option<f64> = None;
    for (k, id) in ids.iter().enumerate() {
        let Some(l) = c.layer_mut(*id) else { continue };
        let over = over.min((l.tout - l.tin) * 0.9);
        if let Some(e) = end { l.shift(e - over - l.tin) }
        end = Some(l.tout);
        if fade == 0 || over <= 0. { continue }
        // Layer yang lebih atas menutupi, jadi peralihannya selalu dikerjakan layer depan.
        let (a, z) = (l.local(l.tin), l.local(l.tout));
        let (ia, iz) = (l.local(l.tin + over), l.local(l.tout - over));
        let p = l.tr_mut("opacity");
        let full = p.at((a + z) / 2.);
        let front_first = ids.len() > 1;
        // Dissolve Front: hanya satu sisi; Cross Dissolve: masuk dan keluar.
        if k + 1 < ids.len() && front_first { p.set_key(iz, full.clone()); p.set_key(z, Value::Num(0.)); }
        if fade == 2 && k > 0 { p.set_key(a, Value::Num(0.)); p.set_key(ia, full.clone()); }
    }
}
impl App {
    pub fn more_dialog(&mut self, ctx: &egui::Context, d: &mut More, enter: bool) -> bool {
        let mut ok = enter;
        match d {
            More::Scenes { sens, how } => {
                let keep = window(ctx, "Scene Edit Detection", 400., |ui| {
                    egui::Grid::new("sed").num_columns(2).spacing([14., 10.]).show(ui, |ui| {
                        ui.label("Sensitivity"); ui.add(egui::Slider::new(sens, 0. ..=100.).max_decimals(0)).on_hover_text("Lebih tinggi menemukan lebih banyak potongan, termasuk yang samar"); ui.end_row();
                        ui.label("Result");
                        ui.vertical(|ui| for (i, n) in ["Create Markers at Edit Points", "Split Layer at Edit Points", "Split and Pre-compose Each Scene"].iter().enumerate() { ui.radio_value(how, i, *n); });
                        ui.end_row();
                    });
                    ui.add_space(8.);
                    ok |= ui.add(primary("Detect")).clicked();
                });
                if ok { self.find_scenes(*sens, *how) }
                keep && !ok
            }
            More::Sequence { overlap, dur, fade } => {
                let keep = window(ctx, "Sequence Layers", 400., |ui| {
                    ui.label(RichText::new(format!("{} layer, urut sesuai pilihan Anda", self.sel.len())).color(MUTED));
                    egui::Grid::new("sql").num_columns(2).spacing([14., 10.]).show(ui, |ui| fade_row(ui, overlap, dur, fade));
                    ui.add_space(8.);
                    ok |= ui.add(primary("OK")).clicked();
                });
                if ok { let (ids, o, f) = (self.sel.clone(), if *overlap { *dur } else { 0. }, if *overlap { *fade } else { 0 }); self.edit_comp("Sequence Layers", false, |c| sequence(c, &ids, o, f)) }
                keep && !ok
            }
            More::FromSel { single, still, seq, overlap, dur, fade } => {
                let keep = window(ctx, "New Composition from Selection", 430., |ui| {
                    ui.label(RichText::new(format!("{} item terpilih", self.items.len())).color(MUTED));
                    egui::Grid::new("nfs").num_columns(2).spacing([14., 10.]).show(ui, |ui| {
                        ui.label("Create"); ui.horizontal(|ui| { ui.radio_value(single, true, "Single Composition"); ui.radio_value(single, false, "Multiple Compositions"); }); ui.end_row();
                        ui.label("Still Duration"); ui.add(egui::DragValue::new(still).range(0.04..=3600.).speed(0.05).max_decimals(2).suffix(" dtk")); ui.end_row();
                        if *single { ui.label(""); ui.checkbox(seq, "Sequence Layers"); ui.end_row(); if *seq { fade_row(ui, overlap, dur, fade) } }
                    });
                    ui.add_space(8.);
                    ok |= ui.add(primary("OK")).clicked();
                });
                if ok {
                    let v: Vec<u64> = self.items.iter().copied().filter(|i| self.proj.item_size(*i).is_some()).collect();
                    let len = *still;
                    let (o, f) = if *overlap { (*dur, *fade) } else { (0., 0) };
                    self.gesture += 1;
                    if !*single { for i in &v { self.comp_from(&[*i]); self.fit_still(len) } } else {
                        self.comp_from(&v);
                        self.fit_still(len);
                        if *seq { self.edit_comp("Sequence Layers", false, |c| { let ids: Vec<u64> = c.layers.iter().map(|l| l.id).collect(); sequence(c, &ids, o, f); c.dur = c.layers.iter().map(|l| l.tout).fold(1. / c.fps, f64::max); c.work = (0., c.dur) }) }
                    }
                }
                keep && !ok
            }
        }
    }
    /// Gambar diam di komposisi baru memakai panjang pilihan pengguna.
    fn fit_still(&mut self, len: f64) {
        let p = self.proj.clone();
        self.edit_comp("New Comp from Selection", false, |c| {
            let still = |l: &Layer| matches!(l.kind, LayerKind::Item(i) if p.item_size(i).is_some_and(|s| s.1 <= 0.));
            for l in c.layers.iter_mut().filter(|l| still(l)) { l.tout = l.tin + len }
            if c.layers.iter().all(still) { c.dur = len; c.work = (0., len) }
        });
    }
    fn find_scenes(&mut self, sens: f64, how: usize) {
        let Some((id, item)) = self.one().filter(|l| !l.lock).and_then(|l| if let LayerKind::Item(i) = l.kind { Some((l.id, i)) } else { None }) else { return self.err("Pilih satu layer video dulu") };
        let Some(f) = self.proj.footage(item).filter(|f| f.kind == FootageKind::Video).cloned() else { return self.err("Scene Edit Detection hanya untuk layer video") };
        self.work("Scene Edit Detection", move |_, e, tick| {
            let n = (f.dur * f.fps).round().max(1.) as usize;
            let (mut last, mut d) = (None, Vec::with_capacity(n));
            for i in 0..n {
                if i % 8 == 0 && !tick(i, n) { return Err("Dibatalkan".into()) }
                let Some(b) = e.media.frame_small(&f, (i as f64 + 0.5) / f.fps, 0.125) else { if last.is_some() { d.push(0.) } continue };
                let l = look(&b);
                if let Some(p) = &last { d.push(jump(p, &l)) }
                last = Some(l);
            }
            Ok(cuts(&d, sens).into_iter().map(|i| i as f64 / f.fps).collect::<Vec<f64>>())
        }, move |a, v| {
            let Some(l) = a.layer(id).cloned() else { return };
            if l.remap || l.stretch < 0. { return a.err("Matikan Time Remapping atau pembalikan waktu dulu") }
            // Hanya potongan di dalam bagian layer yang tampil.
            let at: Vec<f64> = v.into_iter().map(|t| l.to_comp(t)).filter(|t| *t > l.tin + 1e-3 && *t < l.tout - 1e-3).collect();
            if at.is_empty() { return a.say("Tidak ada pergantian adegan yang ditemukan. Coba Sensitivity lebih tinggi.") }
            let n = at.len();
            let mut parts = vec![id];
            a.edit_comp("Scene Edit Detection", false, |c| if how == 0 {
                if let Some(l) = c.layer_mut(id) { for (i, t) in at.iter().enumerate() { let lt = l.local(*t); l.markers.push(Marker::at(lt, format!("Scene {}", i + 2))) } l.markers.sort_by(|a, b| a.t.total_cmp(&b.t)) }
            } else { for t in &at { let last = parts[parts.len() - 1]; if let Some(x) = ops::split(c, last, *t) { parts.push(x) } } });
            if how == 2 { if let Some(cid) = a.comp { a.edit("Scene Edit Detection", false, |p| for (i, l) in parts.iter().enumerate() { ops::precompose(p, cid, &[*l], &format!("Scene {}", i + 1)); }) } }
            a.say_undo(format!("{n} pergantian adegan ditemukan"));
        });
    }
    /// Pre-render: hasilnya menggantikan pemakaian komposisi ini.
    pub fn prerender(&mut self) {
        let n = self.jobs.len();
        self.queue();
        if self.jobs.len() > n { if let Some(j) = self.jobs.last_mut() { j.set.om.post = 2 } self.say("Setelah dirender, hasilnya menggantikan komposisi ini di semua tempat yang memakainya. Periksa Output Module lalu klik Render.") }
    }
    /// Fokus kamera selalu mengikuti layer atau Point of Interest, lewat ekspresi.
    pub fn focus_link(&mut self, poi: bool) {
        let Some(cam) = self.camera().map(|l| l.id) else { return };
        let e = if poi { "length(thisLayer.toWorld([0, 0, 0]), pointOfInterest)".to_string() } else {
            let Some(n) = self.sel.iter().filter(|i| **i != cam).find_map(|i| self.layer(*i)).filter(|l| l.kind != LayerKind::Camera).map(|l| l.name.clone()) else { return self.err("Pilih layer yang mau difokuskan juga") };
            format!("target = thisComp.layer({n:?});\nlength(target.toWorld(target.anchorPoint), thisLayer.toWorld([0, 0, 0]))")
        };
        let Some(q) = self.layer(cam).and_then(|l| l.root.child("camera")?.prop("focus")).map(|p| p.uid) else { return };
        self.edit_prop("Link Focus Distance", false, cam, q, |p, _| { p.expr = Some(e); p.expr_on = true });
        self.say_undo("Focus Distance sekarang mengikutinya. Nyalakan Depth of Field untuk melihat hasilnya.");
    }
    pub fn camera_from_view(&mut self) {
        let Some(c) = self.cur() else { return };
        let (e, z) = (self.view.eyes[self.view.eye], eval::default_zoom(c));
        let (s, v, d) = ([c.w as f64, c.h as f64], crate::views::to_view(self.view.eye, &e, c), c.dur);
        let mut l = Layer::new("Camera from View", LayerKind::Camera, d, s);
        l.tr_mut("position").value = Value::V3(v.pos);
        if let Some(g) = l.root.child_mut("camera") { for (k, x) in [("target", Value::V3(e.target.to_array())), ("zoom", Value::Num(z))] { if let Some(p) = g.prop_mut(k) { p.value = x } } }
        if self.add_layer(l).is_some() { self.view.eye = 0; self.say("Kamera dibuat dari sudut pandang ini") }
    }
    // ---------- Align ----------
    /// Tepi layer pada sumbu `ax` di komposisi.
    fn span(&mut self, p: &Project, c: &Comp, id: u64, ax: usize) -> Option<(f64, f64)> {
        let b = self.layer_bounds(id)?;
        let pl = crate::viewer::Plane::new(p, c, c.layer(id)?, self.time);
        let v: Vec<f64> = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].iter().filter_map(|q| pl.fwd(*q)).map(|q| q[ax]).collect();
        (!v.is_empty()).then(|| (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max)))
    }
    fn push(&mut self, label: &str, ax: usize, v: &[(u64, f64)]) {
        // Selisih di komposisi diterjemahkan ke ruang induknya supaya layer yang punya parent tetap tepat.
        let (p, t) = (self.proj.clone(), self.time);
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        let ids: Vec<u64> = v.iter().map(|x| x.0).collect();
        let local: Vec<[f64; 3]> = v.iter().map(|(i, d)| {
            let mut q = glam::DVec3::ZERO;
            q[ax] = *d;
            match c.layer(*i).and_then(|l| l.parent).and_then(|i| c.layer(i)) { Some(l) => eval::layer_matrix(&p, c, l, t).inverse().transform_vector3(q).to_array(), None => q.to_array() }
        }).collect();
        self.edit_layers(label, false, &ids, |l| {
            let Some(k) = ids.iter().position(|i| *i == l.id) else { return };
            let lt = l.local(t);
            let q = l.tr_mut("position");
            let w = q.at(lt).v3();
            q.set(lt, Value::V3([0, 1, 2].map(|i| w[i] + local[k][i])));
        });
    }
    pub fn align(&mut self, ui: &mut Ui) {
        let to_sel = self.prefs.more.align_sel && self.sel.len() > 1;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            let mut go = None;
            for (i, t, ax, f) in [(ic::ALIGN_LEFT, "Align Left", 0, 0.), (ic::ALIGN_CENTER_HORIZONTAL, "Align Horizontally", 0, 0.5), (ic::ALIGN_RIGHT, "Align Right", 0, 1.), (ic::ALIGN_TOP, "Align Top", 1, 0.), (ic::ALIGN_CENTER_VERTICAL, "Align Vertically", 1, 0.5), (ic::ALIGN_BOTTOM, "Align Bottom", 1, 1.)] { if icon_button(ui, i, false, t).clicked() { go = Some((ax, f)) } }
            if let Some((ax, f)) = go { self.align_to(ax, f, to_sel) }
            ui.menu_button(RichText::new(ic::ARROWS_OUT_LINE_HORIZONTAL).size(16.), |ui| for (n, ax, f) in [("Distribute Top", 1, 0.), ("Distribute Vertically", 1, 0.5), ("Distribute Bottom", 1, 1.), ("Distribute Left", 0, 0.), ("Distribute Horizontally", 0, 0.5), ("Distribute Right", 0, 1.)] { if ui.button(n).clicked() { self.distribute(ax, f); ui.close_menu() } }).response.on_hover_text("Distribute Layers");
        });
        if self.sel.len() > 1 { ui.horizontal(|ui| {
            ui.label(RichText::new("Align Layers to").small().color(MUTED));
            let n = if self.prefs.more.align_sel { "Selection" } else { "Composition" };
            egui::ComboBox::from_id_salt("alto").selected_text(n).width(96.).show_ui(ui, |ui| for (v, n) in [(false, "Composition"), (true, "Selection")] { if ui.selectable_label(self.prefs.more.align_sel == v, n).clicked() { self.prefs.more.align_sel = v; self.prefs.save() } });
        }); }
    }
    fn align_to(&mut self, ax: usize, f: f64, sel: bool) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        let v: Vec<(u64, (f64, f64))> = self.sel.clone().into_iter().filter_map(|i| Some((i, self.span(&p, c, i, ax)?))).collect();
        let (lo, hi) = if sel { v.iter().fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x.1.0), a.1.max(x.1.1))) } else { (0., self.size()[ax]) };
        let d: Vec<(u64, f64)> = v.iter().map(|(i, (a, z))| (*i, lo + (hi - lo) * f - (a + (z - a) * f))).collect();
        self.push("Align Layers", ax, &d);
    }
    fn distribute(&mut self, ax: usize, f: f64) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        let mut v: Vec<(u64, f64)> = self.sel.clone().into_iter().filter_map(|i| { let (a, z) = self.span(&p, c, i, ax)?; Some((i, a + (z - a) * f)) }).collect();
        if v.len() < 3 { return self.err("Pilih minimal tiga layer") }
        v.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (a, z, n) = (v[0].1, v[v.len() - 1].1, v.len() as f64 - 1.);
        let d: Vec<(u64, f64)> = v.iter().enumerate().map(|(k, x)| (x.0, a + (z - a) * k as f64 / n - x.1)).collect();
        self.push("Distribute Layers", ax, &d);
    }
    // ---------- Paint dan Brushes ----------
    pub fn paint_panel(&mut self, ui: &mut Ui) {
        let t = self.tool;
        ui.horizontal_wrapped(|ui| for (x, i, n) in [(Tool::Brush, ic::PAINT_BRUSH_BROAD, "Brush"), (Tool::Clone, ic::STAMP, "Clone Stamp"), (Tool::Eraser, ic::ERASER, "Eraser")] { if ui.selectable_label(t == x, format!("{i} {n}")).clicked() { self.start_paint(x) } });
        ui.add_space(4.);
        let on = crate::paint::is_paint(t);
        if !on { ui.label(RichText::new("Pilih satu layer, lalu pilih alatnya untuk mulai melukis.").color(MUTED)); }
        let u = &mut self.paint;
        egui::Grid::new("pnt").num_columns(2).spacing([12., 8.]).show(ui, |ui| {
            ui.label("Foreground"); ui.horizontal(|ui| {
                if let Some(c) = crate::widgets::color_edit(ui, u.color) { u.color = c }
                if icon_button(ui, ic::SWAP, false, "Switch Foreground and Background").clicked() { std::mem::swap(&mut u.color, &mut u.back) }
                if let Some(c) = crate::widgets::color_edit(ui, u.back) { u.back = c }
                if ui.small_button("Default").on_hover_text("Hitam dan putih").clicked() { (u.color, u.back) = ([0., 0., 0., 1.], [1.; 4]) }
            }); ui.end_row();
            ui.label("Opacity"); ui.add(egui::Slider::new(&mut u.opacity, 1. ..=100.).max_decimals(0).suffix("%")); ui.end_row();
            ui.label("Duration");
            let n = ["Constant", "Write On", "Single Frame", "Custom"];
            ui.horizontal(|ui| { egui::ComboBox::from_id_salt("pdur").selected_text(n[u.dur]).width(120.).show_ui(ui, |ui| for (i, n) in n.iter().enumerate() { ui.selectable_value(&mut u.dur, i, *n); }); if u.dur == 3 { ui.add(egui::DragValue::new(&mut u.frames).range(1..=99999).suffix(" f")); } }); ui.end_row();
            if t == Tool::Clone {
                ui.label("Clone Options");
                ui.vertical(|ui| { if ui.checkbox(&mut u.aligned, "Aligned").changed() { u.reset_offset() } ui.checkbox(&mut u.lock, "Lock Source Time"); });
                ui.end_row();
                ui.label("Source"); ui.label(RichText::new(match u.src { Some((_, q, _)) => format!("{:.0}, {:.0}", q[0], q[1]), None => "Alt+klik di gambar".into() }).color(MUTED)); ui.end_row();
            }
        });
    }
    pub fn brushes_panel(&mut self, ui: &mut Ui) {
        let mut list = self.prefs.more.tips.clone();
        let (mut use_, mut drop_, mut add) = (None, None, false);
        let now = Tip { size: self.paint.size.round(), hard: self.paint.hard.round() };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(3., 3.);
            for (i, t) in list.iter().enumerate() {
                let (r, b) = ui.allocate_exact_size(vec2(40., 46.), Sense::click());
                let pt = ui.painter_at(r);
                pt.rect(r, 3., if *t == now { EMBER_DIM } else if b.hovered() { HOVER } else { RAISED }, Stroke::new(1f32, if *t == now { EMBER } else { LINE }));
                let (o, rad) = (pos2(r.center().x, r.top() + 17.), (t.size as f32 / 2.).clamp(1., 13.));
                // Tepi lembut digambar berlapis.
                let n = if t.hard >= 99. { 1 } else { 7 };
                for k in 0..n { let q = 1. - k as f32 / n as f32 * (1. - t.hard as f32 / 100.); pt.circle_filled(o, rad * q, TEXT.gamma_multiply(1. / n as f32 * if n > 1 { 1.5 } else { 1. })); }
                pt.text(pos2(r.center().x, r.bottom() - 7.), Align2::CENTER_CENTER, format!("{:.0}", t.size), mono(9.), MUTED);
                if b.clicked() { use_ = Some(*t) }
                b.on_hover_text(format!("{:.0} px, Hardness {:.0}%", t.size, t.hard)).context_menu(|ui| if ui.button("Delete Brush").clicked() { drop_ = Some(i); ui.close_menu() });
            }
        });
        ui.add_space(6.);
        egui::Grid::new("brs").num_columns(2).spacing([12., 8.]).show(ui, |ui| {
            ui.label("Diameter"); ui.add(egui::Slider::new(&mut self.paint.size, 1. ..=2500.).logarithmic(true).max_decimals(0).suffix(" px")); ui.end_row();
            ui.label("Hardness"); ui.add(egui::Slider::new(&mut self.paint.hard, 0. ..=100.).max_decimals(0).suffix("%")); ui.end_row();
        });
        ui.horizontal(|ui| { add = ui.add_enabled(!list.contains(&now), egui::Button::new("Save as New Brush")).clicked(); if ui.button("Reset").clicked() { list = tips(); add = false; drop_ = None; self.prefs.more.tips = list.clone(); self.prefs.save() } });
        if let Some(t) = use_ { (self.paint.size, self.paint.hard) = (t.size, t.hard) }
        if add { list.push(now) }
        if let Some(i) = drop_ { list.remove(i); }
        if add || drop_.is_some() { self.prefs.more.tips = list; self.prefs.save() }
    }
}
/// Bentuk saat menggambar: jari-jari sudut, sisi poligon, ujung bintang, dan rasio dalamnya.
#[derive(Clone, Copy)]
pub struct DrawOpt { pub round: f64, pub sides: f64, pub tips: f64, pub inner: f64 }
impl Default for DrawOpt { fn default() -> Self { DrawOpt { round: 40., sides: 5., tips: 5., inner: 0.45 } } }
impl DrawOpt {
    /// Panah atas dan bawah mengubah sudut atau jumlah titik; kiri dan kanan ke nilai terkecil atau terbesar.
    pub fn key(&mut self, t: Tool, k: egui::Key, size: f64) {
        use egui::Key::*;
        let d = match k { ArrowUp => 1., ArrowDown => -1., _ => 0. };
        match t {
            Tool::Round => self.round = match k { ArrowLeft => 0., ArrowRight => size / 2., _ => (self.round.min(size / 2.) + d * (size / 40.).max(1.)).clamp(0., size / 2.) },
            Tool::Poly => self.sides = (self.sides + d).clamp(3., 60.),
            Tool::Star => if d == 0. { self.inner = (self.inner + if k == ArrowRight { 0.05 } else { -0.05 }).clamp(0.05, 0.95) } else { self.tips = (self.tips + d).clamp(3., 60.) },
            _ => {}
        }
    }
    pub fn path(&self, t: Tool, c: [f64; 2], r: [f64; 2]) -> BPath {
        let ring = |n: usize, f: &dyn Fn(usize) -> f64| BPath { pts: (0..n).map(|i| { let a = (i as f64 * 360. / n as f64 - 90.).to_radians(); BPt::corner(c[0] + a.cos() * r[0] * f(i), c[1] + a.sin() * r[1] * f(i)) }).collect(), closed: true };
        match t {
            Tool::Ellipse => BPath::ellipse(c[0], c[1], r[0], r[1]),
            Tool::Star => ring(self.tips as usize * 2, &|i| if i % 2 == 0 { 1. } else { self.inner }),
            Tool::Poly => ring(self.sides as usize, &|_| 1.),
            Tool::Round => {
                let q = self.round.min(r[0].min(r[1]));
                if q < 0.01 { return BPath::rect(c[0] - r[0], c[1] - r[1], r[0] * 2., r[1] * 2.) }
                let (k, (x0, y0, x1, y1)) = (q * 0.5523, (c[0] - r[0], c[1] - r[1], c[0] + r[0], c[1] + r[1]));
                let p = |x: f64, y: f64, i: [f64; 2], o: [f64; 2]| BPt { p: [x, y], i, o };
                let z = [0.; 2];
                BPath { pts: vec![p(x0 + q, y0, [-k, 0.], z), p(x1 - q, y0, z, [k, 0.]), p(x1, y0 + q, [0., -k], z), p(x1, y1 - q, z, [0., k]), p(x1 - q, y1, [k, 0.], z), p(x0 + q, y1, z, [-k, 0.]), p(x0, y1 - q, [0., k], z), p(x0, y0 + q, z, [0., -k])], closed: true }
            }
            _ => BPath::rect(c[0] - r[0], c[1] - r[1], r[0] * 2., r[1] * 2.),
        }
    }
}
/// Warna lama render: hijau cepat, kuning sedang, merah lambat.
pub fn heat(ms: f32) -> Color32 { if ms < 10. { MINT } else if ms < 40. { EMBER } else { ROSE } }
pub fn millis(ms: f32) -> String { if ms < 10. { format!("{ms:.1} ms") } else { format!("{ms:.0} ms") } }
pub fn outline(ui: &Ui, clip: Rect, p: &BPath, to: &dyn Fn([f64; 2]) -> egui::Pos2) { let v: Vec<egui::Pos2> = p.flatten(12).into_iter().map(to).collect(); if v.len() > 1 { ui.painter_at(clip).add(crate::widgets::polyline(v, true, Stroke::new(1.5f32, EMBER))); } }
#[cfg(test)]
mod tests {
    use super::*;
    use bm_render::Buf;
    #[test]
    fn adegan_ketemu_tanpa_tertipu_gerak_dan_kilat() {
        // Tiga adegan bergerak; adegan kedua punya satu frame kilat.
        let shot = |s: usize, i: usize| Buf::new(96, 54, 1.).gen(|x, y| {
            let f = ((x + i as f32 * 2.) * [0.15, 0.3, 0.08][s]).sin() * 0.15 + (y * 0.2).cos() * 0.1;
            let c = [[0.2, 0.3, 0.6], [0.8, 0.5, 0.2], [0.1, 0.5, 0.15]][s];
            [c[0] + f, c[1] + f, c[2] + f, 1.].map(|v: f32| v.clamp(0., 1.))
        });
        let mut v: Vec<Look> = vec![];
        for s in 0..3 { for i in 0..20 { v.push(look(&if (s, i) == (1, 10) { shot(s, i).gen(|_, _| [1.; 4]) } else { shot(s, i) })) } }
        let d: Vec<f32> = v.windows(2).map(|w| jump(&w[0], &w[1])).collect();
        let c = cuts(&d, 50.);
        assert!(c.contains(&20) && c.contains(&40), "{c:?} {d:?}");
        assert!(c.len() <= 3, "{c:?}");
        assert!(cuts(&d[..19], 50.).is_empty());
    }
    #[test]
    fn urutan_dengan_tumpang_tindih() {
        let mut c = Comp::new(100, 100, 25., 20.);
        for n in ["a", "b", "c"] { c.layers.push(Layer::new(n, LayerKind::Null, 4., [100.; 2])) }
        let ids: Vec<u64> = c.layers.iter().map(|l| l.id).collect();
        sequence(&mut c, &ids, 1., 2);
        assert_eq!(c.layers.iter().map(|l| (l.tin, l.tout)).collect::<Vec<_>>(), [(0., 4.), (3., 7.), (6., 10.)]);
        let o = |i: usize, t: f64| { let l = &c.layers[i]; l.tr("opacity").at(l.local(t)).num() };
        assert!(o(0, 3.) > 99. && o(0, 4.) < 1. && o(1, 3.) < 1. && o(1, 4.) > 99. && o(1, 7.) < 1. && o(2, 10.) > 99.);
    }
    #[test]
    fn panah_mengubah_bentuk_yang_digambar() {
        let mut o = DrawOpt::default();
        o.key(Tool::Poly, egui::Key::ArrowUp, 100.);
        assert_eq!(o.path(Tool::Poly, [0.; 2], [50.; 2]).pts.len(), 6);
        o.key(Tool::Star, egui::Key::ArrowDown, 100.);
        assert_eq!(o.path(Tool::Star, [0.; 2], [50.; 2]).pts.len(), 8);
        o.key(Tool::Round, egui::Key::ArrowLeft, 100.);
        assert_eq!(o.path(Tool::Round, [0.; 2], [50.; 2]).pts.len(), 4);
        o.key(Tool::Round, egui::Key::ArrowRight, 100.);
        let p = o.path(Tool::Round, [0.; 2], [50.; 2]);
        // Jari-jari terbesar menjadikannya lingkaran.
        assert!(p.flatten(16).iter().all(|q| (q[0].hypot(q[1]) - 50.).abs() < 0.2));
    }
}
