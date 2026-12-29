//! Perancang: menyusun elemen flare atau rantai efek dengan pratinjau besar.
use crate::state::*;
use crate::theme::*;
use bm_core::preset::Parts;
use bm_core::registry::{categories, effects, AUD, D3};
use bm_core::*;
use bm_render::Renderer;
use eframe::egui::{self, vec2, Align2, Color32, Rect, RichText, Sense, Ui};
use egui_phosphor::regular as ic;
use std::sync::{mpsc, Arc};

pub struct Designer {
    layer: u64,
    group: u64,
    sel: Option<u64>,
    /// Pratinjau di atas komposisi, atau cahayanya saja di layar gelap.
    bg: bool,
    name: String,
    tex: Option<egui::TextureHandle>,
    /// Keadaan yang terakhir diminta: revisi proyek, waktu, latar.
    asked: Option<(u64, i64, bool)>,
    rx: Option<mpsc::Receiver<Option<egui::ColorImage>>>,
    drag: Option<u64>,
}
pub fn designable(kind: &str) -> bool {
    matches!(kind, "fx.flares" | "fx.stack")
}
fn element(k: &str) -> bool {
    k.starts_with("flare.") || k.starts_with("fx.")
}
/// Efek yang boleh masuk Effect Stack.
fn stackable(k: &str, cat: &str) -> bool {
    cat != D3 && cat != AUD && !k.ends_with("ctl") && !matches!(k, "fx.stack" | "fx.roto" | "fx.planar" | "fx.camtrack" | "fx.puppet" | "fx.postime" | "fx.slider" | "fx.angle" | "fx.checkbox" | "fx.color" | "fx.point")
}
fn small(ui: &mut Ui, on: bool, icon: &str, tip: &str) -> bool {
    ui.add_enabled(on, egui::Button::new(RichText::new(icon).size(15.)).min_size(vec2(26., 24.))).on_hover_text(tip).clicked()
}

impl App {
    pub fn open_designer(&mut self, layer: u64, group: u64) {
        self.playing = false;
        self.designer = Some(Designer { layer, group, sel: None, bg: true, name: String::new(), tex: None, asked: None, rx: None, drag: None });
        // Gaya bawaan diuraikan dulu supaya langsung bisa disunting.
        let p = self.proj.clone();
        let Some(g) = self.comp.and_then(|i| p.comp(i)).and_then(|c| c.layer(layer)).and_then(|l| l.effects().find(|g| g.uid == group)) else { return };
        if g.kind == "fx.flares" && !g.groups().any(|g| element(&g.kind)) {
            let style = g.prop("style").map_or(0., |p| p.value.num()).max(0.) as usize;
            self.group_edit(layer, group, "Customize Flare", |g| g.items.extend(studio::flare(style)));
        }
    }
    pub fn designer(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.designer.take() else { return };
        let p = self.proj.clone();
        let Some((c, l, g)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| { let l = c.layer(d.layer)?; Some((c, l, l.effects().find(|g| g.uid == d.group)?)) }) else { return };
        self.preview(ctx, &mut d, c, l, g);
        let flare = g.kind == "fx.flares";
        let mut open = true;
        let sc = ctx.screen_rect().size();
        let size = vec2((sc.x * 0.82).min(1240.), (sc.y * 0.8).min(760.));
        egui::Window::new(if flare { "Flare Designer" } else { "Effect Stack Designer" }).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, vec2(0., -10.)).fixed_size(size).open(&mut open).show(ctx, |ui| {
            ui.set_min_size(size);
            egui::SidePanel::left("ds_l").resizable(false).exact_width(230.).show_inside(ui, |ui| self.pieces(ui, &mut d, c, l, g, flare));
            egui::SidePanel::right("ds_r").resizable(false).exact_width(300.).show_inside(ui, |ui| {
                let e = d.sel.and_then(|u| g.groups().find(|x| x.uid == u)).unwrap_or(g);
                ui.label(RichText::new(if e.uid == g.uid { "Pengaturan umum" } else { &e.name }).strong());
                ui.add_space(4.);
                egui::ScrollArea::vertical().auto_shrink([false, false]).id_salt(e.uid).show(ui, |ui| self.prop_list(ui, &p, c, l, e));
            });
            egui::CentralPanel::default().show_inside(ui, |ui| self.stage(ui, &mut d, c, l, g, flare));
        });
        // Escape menutup hanya bila tidak sedang mengetik.
        if open && !(ctx.input(|i| i.key_pressed(egui::Key::Escape)) && ctx.memory(|m| m.focused().is_none())) { self.designer = Some(d) }
    }
    fn pieces(&mut self, ui: &mut Ui, d: &mut Designer, c: &Comp, l: &Layer, g: &Group, flare: bool) {
        let size = self.proj.layer_size(c, l);
        ui.horizontal(|ui| {
            ui.label(RichText::new(if flare { "Elemen" } else { "Urutan efek" }).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button(format!("{} Add", ic::PLUS), |ui| {
                    if flare {
                        for k in studio::FLARE { if ui.button(group_spec(k).map_or(*k, |s| s.label)).clicked() { self.add_piece(d, k, size); ui.close_menu() } }
                    } else {
                        for cat in categories() {
                            let v: Vec<_> = effects().filter(|e| e.cat == cat && stackable(e.kind, e.cat)).collect();
                            if v.is_empty() { continue }
                            ui.menu_button(cat, |ui| egui::ScrollArea::vertical().max_height(420.).show(ui, |ui| for e in v { if ui.button(e.label).clicked() { self.add_piece(d, e.kind, size); ui.close_menu() } }));
                        }
                    }
                });
            });
        });
        ui.add_space(2.);
        let all = ui.selectable_label(d.sel.is_none(), format!("{}  Pengaturan umum", ic::SLIDERS_HORIZONTAL));
        if all.clicked() { d.sel = None }
        ui.separator();
        let list: Vec<&Group> = g.groups().filter(|g| element(&g.kind)).collect();
        let h = (ui.available_height() - 70.).max(60.);
        let mut rows: Vec<(u64, Rect)> = vec![];
        egui::ScrollArea::vertical().max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, |ui| {
            if list.is_empty() { ui.label(RichText::new(if flare { "Belum ada elemen. Tekan Add, atau pilih gaya awal di bawah pratinjau." } else { "Belum ada efek. Tekan Add, atau pilih resep awal di bawah pratinjau." }).color(MUTED)); }
            for e in &list {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.), Sense::click_and_drag());
                rows.push((e.uid, r));
                let sel = d.sel == Some(e.uid);
                ui.painter().rect_filled(r, 3., if sel { EMBER_DIM } else if resp.hovered() || d.drag == Some(e.uid) { HOVER } else { RAISED });
                let eye = Rect::from_min_size(r.min, vec2(26., 26.));
                let er = ui.interact(eye, resp.id.with("eye"), Sense::click()).on_hover_text("Tampilkan atau sembunyikan");
                ui.painter().text(eye.center(), Align2::CENTER_CENTER, if e.enabled { ic::EYE } else { ic::EYE_SLASH }, sans(14.), if e.enabled { TEXT } else { MUTED });
                ui.painter_at(r).text(r.left_center() + vec2(30., 0.), Align2::LEFT_CENTER, &e.name, sans(12.5), if e.enabled { TEXT } else { MUTED });
                if er.clicked() { self.group_edit(l.id, e.uid, "Toggle Element", |g| g.enabled = !g.enabled) } else if resp.clicked() { d.sel = Some(e.uid) }
                if resp.drag_started() { d.drag = Some(e.uid); d.sel = Some(e.uid) }
                resp.context_menu(|ui| self.group_menu(ui, l.id, e));
            }
            // Seret untuk mengubah urutan: garis menunjukkan tempat jatuhnya.
            if let (Some(u), Some(m)) = (d.drag, ui.input(|i| i.pointer.interact_pos())) {
                let from = rows.iter().position(|r| r.0 == u).unwrap_or(0);
                let to = rows.iter().filter(|r| r.1.center().y < m.y).count();
                if let Some(y) = rows.get(to).map(|r| r.1.top()).or(rows.last().map(|r| r.1.bottom())) { ui.painter().hline(rows[0].1.x_range(), y, (2., EMBER)); }
                if ui.input(|i| i.pointer.any_released()) {
                    let k = if to > from { to as i32 - 1 - from as i32 } else { to as i32 - from as i32 };
                    if k != 0 { self.edit_layers("Reorder Element", false, &[l.id], |l| for _ in 0..k.abs() { l.root.move_group(u, k.signum()); }) }
                }
            }
            if ui.input(|i| !i.pointer.any_down()) { d.drag = None }
        });
        ui.separator();
        let u = d.sel.filter(|u| list.iter().any(|e| e.uid == *u));
        let i = u.and_then(|u| list.iter().position(|e| e.uid == u));
        ui.horizontal(|ui| {
            let id = u.unwrap_or(0);
            if small(ui, i.is_some_and(|i| i > 0), ic::ARROW_UP, "Naik") { self.edit_layers("Reorder Element", false, &[l.id], |l| { l.root.move_group(id, -1); }) }
            if small(ui, i.is_some_and(|i| i + 1 < list.len()), ic::ARROW_DOWN, "Turun") { self.edit_layers("Reorder Element", false, &[l.id], |l| { l.root.move_group(id, 1); }) }
            if small(ui, u.is_some(), ic::COPY, "Duplicate") { self.edit_layers("Duplicate Element", false, &[l.id], |l| crate::timeline::dup_group(&mut l.root, id)) }
            if small(ui, u.is_some(), ic::TRASH, "Delete") { self.edit_layers("Delete Element", false, &[l.id], |l| { l.root.remove_group(id); }); d.sel = None }
        });
    }
    fn add_piece(&mut self, d: &mut Designer, kind: &str, size: [f64; 2]) {
        let n = new_group(kind, size);
        d.sel = Some(n.uid);
        self.group_edit(d.layer, d.group, "Add Element", |g| g.items.push(Node::Group(n.clone())));
    }
    fn stage(&mut self, ui: &mut Ui, d: &mut Designer, c: &Comp, l: &Layer, g: &Group, flare: bool) {
        let foot = 68.;
        let full = Rect::from_min_size(ui.min_rect().min, vec2(ui.available_width(), (ui.available_height() - foot).max(80.)));
        let a = c.w as f32 / c.h.max(1) as f32;
        let sz = if full.width() / full.height() > a { vec2(full.height() * a, full.height()) } else { vec2(full.width(), full.width() / a) };
        let r = Rect::from_center_size(full.center(), sz);
        ui.allocate_rect(full, Sense::hover());
        ui.painter().rect_filled(full, 4., Color32::from_rgb(14, 15, 18));
        if let Some(t) = &d.tex { ui.painter().image(t.id(), r, Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)), Color32::WHITE); } else { ui.painter().text(r.center(), Align2::CENTER_CENTER, "Menyiapkan pratinjau...", sans(13.), MUTED); }
        // Cahaya dipindahkan langsung di pratinjau bila layernya memenuhi komposisi.
        let z = self.proj.layer_size(c, l);
        let pos = g.prop("center");
        if let Some(q) = pos.filter(|_| flare && z == [c.w as f64, c.h as f64] && g.prop("source").is_none_or(|p| p.value.num() < 0.5)) {
            let resp = ui.interact(r, ui.id().with("stage"), Sense::click_and_drag());
            let v = q.at(l.local(self.time)).v2();
            let at = r.min + vec2((v[0] / z[0]) as f32 * r.width(), (v[1] / z[1]) as f32 * r.height());
            ui.painter_at(r).circle_stroke(at, 9., (1.5, EMBER));
            if let Some(m) = resp.interact_pointer_pos().filter(|_| resp.dragged() || resp.clicked()) {
                let f = (m - r.min) / r.size();
                self.set_prop(l.id, q.uid, Value::V2([(f.x as f64 * z[0]).round(), (f.y as f64 * z[1]).round()]));
            }
            resp.on_hover_text("Klik atau seret untuk memindahkan cahaya");
        }
        ui.add_space(6.);
        ui.horizontal(|ui| {
            if flare { ui.checkbox(&mut d.bg, "Show Background"); }
            egui::ComboBox::from_id_salt("ds_from").selected_text("Start From...").width(170.).show_ui(ui, |ui| {
                let names: Vec<&str> = if flare { match g.prop("style").and_then(|_| prop_spec("fx.flares", "style")).map(|s| s.kind) { Some(PKind::Choice(o)) => o.to_vec(), _ => vec![] } } else { studio::RECIPES.iter().map(|r| r.0).collect() };
                for (i, n) in names.iter().enumerate() {
                    if ui.selectable_label(false, *n).clicked() {
                        d.sel = None;
                        self.group_edit(l.id, g.uid, "Load Preset", |g| { g.items.retain(|n| !matches!(n, Node::Group(x) if element(&x.kind))); g.items.extend(if flare { studio::flare(i) } else { studio::recipe(i, z) }) });
                    }
                }
            });
            ui.weak("mengganti susunan sekarang");
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut d.name).hint_text("Nama preset").desired_width(170.));
            if ui.add_enabled(!d.name.trim().is_empty(), egui::Button::new("Save Preset")).clicked() {
                let mut x = l.clone();
                if let Some(e) = x.root.child_mut("effects") { e.items.retain(|n| matches!(n, Node::Group(y) if y.uid == g.uid)) }
                self.store_preset(&x, d.name.trim(), z, Parts { effects: true, animators: false, transform: false });
                d.name.clear();
            }
        });
    }
    /// Minta gambar baru bila ada yang berubah; satu render dalam satu waktu.
    fn preview(&mut self, ctx: &egui::Context, d: &mut Designer, c: &Comp, l: &Layer, g: &Group) {
        if let Some(rx) = &d.rx {
            match rx.try_recv() {
                Ok(Some(i)) => {
                    match &mut d.tex { Some(t) => t.set(i, egui::TextureOptions::LINEAR), None => d.tex = Some(ctx.load_texture("designer", i, egui::TextureOptions::LINEAR)) }
                    d.rx = None;
                }
                Ok(None) | Err(mpsc::TryRecvError::Disconnected) => d.rx = None,
                Err(_) => return,
            }
        }
        let now = (self.rev, c.frame_of(self.time), d.bg);
        if d.asked == Some(now) { return }
        d.asked = Some(now);
        let mut p = self.proj.clone();
        let id = self.comp.unwrap_or(0);
        if !d.bg && g.kind == "fx.flares" {
            // Cahaya saja: efek yang sama di bidang hitam; layer Light dan penghalang tetap ada.
            if let Some(c) = Arc::make_mut(&mut p).comp_mut(id) {
                let z = [c.w as f64, c.h as f64];
                let mut s = Layer::new("Flare", LayerKind::Solid, c.dur, z);
                (s.start, s.tin, s.tout) = (l.start, 0., c.dur);
                if let Some(x) = s.root.child_mut("source") { if let Some(q) = x.prop_mut("size") { q.value = Value::V2(z) } if let Some(q) = x.prop_mut("color") { q.value = Value::Color([0., 0., 0., 1.]) } }
                s.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
                if let Some(e) = s.root.child_mut("effects") { e.items.push(Node::Group(g.clone())) }
                c.layers.iter_mut().filter(|l| l.kind != LayerKind::Light).for_each(|l| l.visible = false);
                c.layers.iter_mut().for_each(|l| l.solo = false);
                c.layers.push(s);
            }
        }
        let (e, t, w, ctx) = (self.engine.clone(), self.time, c.w.max(1), ctx.clone());
        let (tx, rx) = mpsc::channel();
        d.rx = Some(rx);
        let run = move || {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let (w, h, px) = Renderer::new(&p, &e.media, &e.content).frame_rgba8(id, t, (720. / w as f32).min(1.), true, false);
                egui::ColorImage::from_rgba_unmultiplied([w, h], &px)
            }));
            let _ = tx.send(r.ok());
            ctx.request_repaint();
        };
        let _ = std::thread::Builder::new().name("perancang".into()).stack_size(32 << 20).spawn(run);
    }
}
