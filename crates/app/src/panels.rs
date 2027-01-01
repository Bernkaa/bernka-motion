use crate::cmds::Cmd;
use crate::state::*;
use crate::theme::*;
use crate::timeline::{has_sound, label, visible_prop};
use crate::widgets::icon_button;
use bm_core::registry::{categories, effects};
use bm_core::*;
use bm_media::export::Format;
use eframe::egui::{self, vec2, Align2, Color32, Rect, RichText, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;
use std::sync::atomic::Ordering::Relaxed;

impl App {
    pub fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            for (t, i, n, c) in [
                (Tool::Select, ic::CURSOR, "Selection Tool", Some(Cmd::ToolSelect)),
                (Tool::Hand, ic::HAND, "Hand Tool", Some(Cmd::ToolHand)),
                (Tool::Rotate, ic::ARROW_CLOCKWISE, "Rotation Tool", Some(Cmd::ToolRotate)),
                (Tool::Anchor, ic::CROSSHAIR_SIMPLE, "Pan Behind (Anchor Point) Tool", Some(Cmd::ToolAnchor)),
                (Tool::Rect, ic::RECTANGLE, "Rectangle Tool", Some(Cmd::ToolRect)),
                (Tool::Ellipse, ic::CIRCLE, "Ellipse Tool", None),
                (Tool::Star, ic::STAR, "Star Tool", None),
                (Tool::Pen, ic::PEN_NIB, "Pen Tool", Some(Cmd::ToolPen)),
                (Tool::Feather, ic::FEATHER, "Mask Feather Tool", Some(Cmd::ToolFeather)),
                (Tool::Text, ic::TEXT_T, "Horizontal Type Tool", Some(Cmd::ToolText)),
                (Tool::Brush, ic::PAINT_BRUSH_BROAD, "Brush Tool", Some(Cmd::ToolPaint)),
                (Tool::Clone, ic::STAMP, "Clone Stamp Tool", Some(Cmd::ToolPaint)),
                (Tool::Eraser, ic::ERASER, "Eraser Tool", Some(Cmd::ToolPaint)),
                (Tool::Roto, ic::PAINT_BRUSH, "Roto Brush Tool", Some(Cmd::ToolRoto)),
                (Tool::Puppet, ic::PUSH_PIN, "Puppet Position Pin Tool", Some(Cmd::ToolPuppet)),
                (Tool::Orbit, ic::CUBE_FOCUS, "Orbit Around Scene Tool", Some(Cmd::ToolOrbit)),
                (Tool::PanCam, ic::ARROWS_OUT_CARDINAL, "Pan Under Cursor Tool", None),
                (Tool::Dolly, ic::ARROWS_IN_LINE_VERTICAL, "Dolly to Camera POI Tool", None),
            ] {
                if matches!(t, Tool::Rect | Tool::Brush | Tool::Roto | Tool::Orbit) {
                    ui.add_space(8.);
                }
                let k = c.map(|c| crate::cmds::shortcut(c, ui.ctx())).filter(|s| !s.is_empty()).map_or(n.to_string(), |s| format!("{n} ({s})"));
                if icon_button(ui, i, self.tool == t, &k).clicked() {
                    match t { Tool::Brush | Tool::Clone | Tool::Eraser => self.start_paint(t), Tool::Roto => self.start_roto(), Tool::Puppet => self.start_puppet(), t => self.set_tool(t) }
                }
            }
            self.shape_bar(ui);
            ui.add_space(20.);
            for (c, i, n) in [(Cmd::Home, ic::SKIP_BACK, "First Frame"), (Cmd::PrevFrame, ic::CARET_LEFT, "Previous Frame"), (Cmd::Play, if self.playing { ic::PAUSE } else { ic::PLAY }, "Play/Stop (Spacebar)"), (Cmd::NextFrame, ic::CARET_RIGHT, "Next Frame"), (Cmd::End, ic::SKIP_FORWARD, "Last Frame")] {
                if icon_button(ui, i, c == Cmd::Play && self.playing, n).clicked() {
                    self.run(c, ui.ctx());
                }
            }
            if icon_button(ui, ic::REPEAT, self.looping, "Loop").clicked() {
                self.looping = !self.looping;
            }
            let m = self.audio.sh.mute.load(Relaxed);
            if icon_button(ui, if m { ic::SPEAKER_SLASH } else { ic::SPEAKER_HIGH }, !m, "Mute Audio").clicked() {
                self.audio.sh.mute.store(!m, Relaxed);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(self.comp.is_some(), egui::Button::new(RichText::new(format!("{}  Render", ic::EXPORT)).color(BG)).fill(EMBER)).clicked() {
                    self.queue();
                }
                if self.pending > 0 {
                    ui.spinner();
                }
            });
        });
    }

    // ---------- Kiri ----------
    pub fn left_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.left, LeftTab::Project, "Project");
            ui.selectable_value(&mut self.left, LeftTab::Effects, "Effect Controls");
        });
        ui.separator();
        match self.left {
            LeftTab::Project => self.project_panel(ui),
            LeftTab::Effects => self.effect_controls(ui),
        }
    }
    fn project_panel(&mut self, ui: &mut Ui) {
        let p = self.proj.clone();
        // Kepala panel selalu dua baris: daftar yang bergeser membuat klik kedua mengenai tombol lain.
        let it = self.items.first().and_then(|i| p.item(*i));
        if it.is_none() {
            ui.label(RichText::new("Project").strong());
            ui.label(RichText::new(format!("{} item", p.items.len())).small().color(MUTED));
        }
        if let Some(it) = it {
            let d = match &it.kind {
                ItemKind::Comp(c) => format!("{}x{}, {} fps, {:.2} dtk", c.w, c.h, c.fps, c.dur),
                ItemKind::Footage(f) => match f.kind { FootageKind::Audio => format!("Audio, {:.2} dtk", f.dur), FootageKind::Image | FootageKind::Psd { .. } => format!("{}x{}", f.w, f.h), FootageKind::Model => "Model 3D".into(), _ => format!("{}x{}, {:.3} fps, {:.2} dtk", f.w, f.h, f.fps, f.dur) },
                ItemKind::Folder => format!("{} item", p.items.iter().filter(|x| x.folder == Some(it.id)).count()),
            };
            ui.add(egui::Label::new(RichText::new(&it.name).strong()).truncate());
            ui.label(RichText::new(d).small().color(MUTED));
        }
        ui.horizontal(|ui| {
            for (i, c, t) in [(ic::DOWNLOAD_SIMPLE, Cmd::Import, "Import File"), (ic::FILM_STRIP, Cmd::NewComp, "New Composition"), (ic::FOLDER_PLUS, Cmd::NewFolder, "New Folder")] {
                if icon_button(ui, i, false, t).clicked() { self.run(c, ui.ctx()) }
            }
            if icon_button(ui, ic::TRASH, false, "Delete Selected Items").clicked() && !self.items.is_empty() {
                let it = std::mem::take(&mut self.items);
                self.edit("Delete Items", false, |p| ops::delete_items(p, &it));
                self.say_undo("Item dihapus dari proyek, beserta layer yang memakainya");
            }
            ui.add(egui::TextEdit::singleline(&mut self.item_search).hint_text("Search").desired_width(f32::INFINITY));
        });
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if p.items.is_empty() {
                ui.add_space(12.);
                ui.label(RichText::new("Belum ada media. Seret berkas ke sini atau pakai Impor.").color(MUTED));
            }
            self.item_rows(ui, &p, None, 0);
        });
    }
    fn item_rows(&mut self, ui: &mut Ui, p: &Project, folder: Option<u64>, d: usize) {
        let q = self.item_search.to_lowercase();
        let mut v: Vec<&Item> = p.items.iter().map(|i| &**i).filter(|i| if q.is_empty() { i.folder == folder } else { i.name.to_lowercase().contains(&q) && i.kind != ItemKind::Folder }).collect();
        v.sort_by_key(|i| (i.kind != ItemKind::Folder, i.name.to_lowercase()));
        for it in v {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::click_and_drag());
            let sel = self.items.contains(&it.id);
            ui.painter().rect_filled(r, 3., if sel { EMBER_DIM } else if resp.hovered() { RAISED } else { Color32::TRANSPARENT });
            let open = self.tl.open.contains(&it.id);
            let miss = matches!(&it.kind, ItemKind::Footage(f) if self.engine.media.errors.lock().unwrap().contains_key(&f.path));
            let i = match &it.kind { ItemKind::Folder => if open { ic::FOLDER_OPEN } else { ic::FOLDER }, ItemKind::Comp(_) => ic::FILM_STRIP, ItemKind::Footage(f) => match f.kind { FootageKind::Audio => ic::WAVEFORM, FootageKind::Video => ic::VIDEO, FootageKind::Sequence { .. } => ic::STACK, FootageKind::Model => ic::CUBE, _ => ic::IMAGE } };
            let x = r.left() + 6. + d as f32 * 14.;
            let pt = ui.painter_at(r);
            pt.text(egui::pos2(x, r.center().y), Align2::LEFT_CENTER, i, sans(14.), if miss { ROSE } else { MUTED });
            pt.text(egui::pos2(x + 20., r.center().y), Align2::LEFT_CENTER, if miss { format!("{} (missing)", it.name) } else { it.name.clone() }, sans(13.), TEXT);
            resp.dnd_set_drag_payload(it.id);
            if resp.dragged() {
                if let Some(m) = ui.ctx().pointer_latest_pos() {
                    ui.ctx().debug_painter().text(m + vec2(14., 4.), Align2::LEFT_TOP, &it.name, sans(12.), TEXT);
                }
            }
            if it.kind == ItemKind::Folder {
                if let Some(x) = resp.dnd_release_payload::<u64>() {
                    let ids = if self.items.contains(&x) { self.items.clone() } else { vec![*x] };
                    let me = it.id;
                    self.edit("Move to Folder", false, |p| for i in ids { if i != me { if let Some(q) = p.item_mut(i) { if q.kind != ItemKind::Folder { q.folder = Some(me) } } } });
                }
            }
            if resp.clicked() || (resp.secondary_clicked() && !sel) {
                if ui.input(|i| i.modifiers.command) { if sel { self.items.retain(|x| *x != it.id) } else { self.items.push(it.id) } } else { self.items = vec![it.id] }
                if it.kind == ItemKind::Folder && resp.clicked() { if open { self.tl.open.remove(&it.id); } else { self.tl.open.insert(it.id); } }
            }
            if resp.double_clicked() {
                match it.kind { ItemKind::Comp(_) => self.open_comp(it.id), ItemKind::Footage(_) => self.open_footage(it.id), _ => {} }
            }
            resp.context_menu(|ui| {
                let nid = ui.id().with("nm");
                let mut n = ui.data(|d| d.get_temp::<String>(nid)).unwrap_or(it.name.clone());
                ui.horizontal(|ui| {
                    ui.text_edit_singleline(&mut n);
                    if ui.button("Rename").clicked() && !n.trim().is_empty() {
                        let s = n.trim().to_string();
                        self.edit("Rename Item", false, |p| if let Some(i) = p.item_mut(it.id) { i.name = s });
                        ui.close_menu();
                    }
                });
                ui.data_mut(|d| d.insert_temp(nid, n));
                if it.kind != ItemKind::Folder {
                    if ui.button("Add to Current Comp").clicked() { self.insert_item(it.id); ui.close_menu() }
                    if matches!(it.kind, ItemKind::Footage(_)) && ui.button("Open in Footage Panel").clicked() { self.open_footage(it.id); ui.close_menu() }
                    if ui.button("New Comp from Selection").clicked() { let v = if self.items.contains(&it.id) { self.items.clone() } else { vec![it.id] }; let v: Vec<u64> = v.into_iter().filter(|i| self.proj.item_size(*i).is_some()).collect(); self.comp_from(&v); ui.close_menu() }
                }
                if let ItemKind::Footage(_) = it.kind {
                    if ui.button("Replace Footage...").clicked() {
                        if let Some(f) = rfd::FileDialog::new().pick_file() {
                            match bm_media::probe(&f) { Ok(x) => { self.edit("Replace Footage", false, |p| if let Some(i) = p.item_mut(it.id) { i.kind = ItemKind::Footage(x) }); self.engine.clear() } Err(e) => self.err(e) }
                        }
                        ui.close_menu();
                    }
                }
                if let ItemKind::Comp(_) = it.kind {
                    if ui.button("Duplicate Composition").clicked() {
                        self.edit("Duplicate Composition", false, |p| if let Some(Item { kind: ItemKind::Comp(c), name, folder, .. }) = p.item(it.id).cloned() { let mut c = c; c.layers = ops::clone_layers(&c.layers); p.add(&format!("{name} 2"), ItemKind::Comp(c), folder); });
                        ui.close_menu();
                    }
                }
                if it.folder.is_some() && ui.button("Move Out of Folder").clicked() { self.edit("Move Out of Folder", false, |p| if let Some(i) = p.item_mut(it.id) { i.folder = None }); ui.close_menu() }
                if ui.button("Delete").clicked() { self.edit("Delete Items", false, |p| ops::delete_items(p, &[it.id])); ui.close_menu() }
            });
            if it.kind == ItemKind::Folder && open && d < 16 {
                self.item_rows(ui, p, Some(it.id), d + 1);
            }
        }
    }

    fn effect_controls(&mut self, ui: &mut Ui) {
        let p = self.proj.clone();
        let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(*self.sel.last()?)?))) else {
            ui.weak("Pilih layer untuk melihat efeknya.");
            return;
        };
        ui.label(RichText::new(&l.name).strong());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if l.effects().next().is_none() {
                ui.label(RichText::new("Belum ada efek. Klik + pada efek di tab Effects & Presets, atau pakai menu Effect.").color(MUTED));
            }
            for g in l.effects() {
                self.group_box(ui, &p, c, l, g);
            }
        });
    }
    fn group_box(&mut self, ui: &mut Ui, p: &Project, c: &Comp, l: &Layer, g: &Group) {
        let id = egui::Id::new(("fxbox", g.uid));
        let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(true);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 25.), Sense::click());
        let sel = self.group == Some(g.uid);
        ui.painter().rect_filled(r, 3., if sel { EMBER_DIM } else { RAISED });
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(4., 1.))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        if u.add(egui::Label::new(RichText::new(if open { ic::CARET_DOWN } else { ic::CARET_RIGHT }).color(MUTED)).sense(Sense::click())).clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_temp(id, open));
        }
        if u.add(egui::Label::new(RichText::new(ic::FUNCTION).color(if g.enabled { EMBER } else { MUTED })).sense(Sense::click())).on_hover_text("Toggle Effect").clicked() {
            self.group_edit(l.id, g.uid, "Toggle Effect", |g| g.enabled = !g.enabled);
        }
        u.label(RichText::new(&g.name).color(if g.enabled { TEXT } else { MUTED }));
        u.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Label::new(RichText::new(ic::X).color(MUTED)).sense(Sense::click())).on_hover_text("Delete").clicked() { self.edit_layers("Delete Effect", false, &[l.id], |l| { l.root.remove_group(g.uid); }) }
        });
        if resp.clicked() { self.group = Some(g.uid) }
        resp.context_menu(|ui| self.group_menu(ui, l.id, g));
        if !open { return }
        if bm_core::registry::outside(&g.kind) && group_spec(&g.kind).is_none() {
            ui.label(RichText::new(if self.scanning { "Plugin sedang dicari...".into() } else { format!("Plugin {} tidak terpasang di komputer ini. Pengaturannya tetap tersimpan di proyek.", g.name) }).color(ROSE));
            return;
        }
        if crate::designer::designable(&g.kind) && ui.add_sized([ui.available_width(), 26.], egui::Button::new(format!("{}  {}", ic::MAGIC_WAND, crate::designer::label(&g.kind)))).clicked() { self.open_designer(l.id, g.uid) }
        if g.kind == "fx.formula" { self.formula_help(ui, l, g) }
        if g.kind == "fx.ocio" { self.ocio_help(ui, l, g) }
        if g.kind == "fx.twitch" && g.prop("trigger").is_some_and(|p| p.value.num() == 0.) && ui.button("Convert to Keyframes").on_hover_text("Ubah hentakan otomatis menjadi keyframe pada Twitch Now, supaya tiap hentakan bisa digeser, dihapus, atau dikuatkan di timeline").clicked() { self.bake_twitch(l.id, g.uid) }
        if g.kind == "fx.clone" && ui.add_enabled(self.pending == 0, egui::Button::new("Track Target")).on_hover_text("Ikuti gerak gambar di Target Point dari waktu sekarang sampai akhir work area. Source Point ikut bergerak dengan jarak yang sama").clicked() { self.track_clone(l.id, g.uid) }
        if g.kind == "fx.aimatte" && !bm_vision::ai::fine_ready() && ui.add_enabled(self.task.is_none(), egui::Button::new(format!("{}  Get Detailed Model (170 MB)", ic::DOWNLOAD_SIMPLE))).on_hover_text("Tepi, rambut, dan celah halus lebih rapi. Diunduh sekali dari GitHub, lalu berjalan tanpa internet").clicked() { self.get_model() }
        self.prop_list(ui, p, c, l, g);
        if g.kind == "opt.mask" && g.prop("mask").is_some_and(|m| m.value.num() > l.masks().count() as f64) { ui.label(RichText::new("Mask itu belum ada di layer ini. Gambar mask dulu dengan Pen atau Rectangle Tool.").small().color(ROSE)); }
        ui.add_space(4.);
        for x in g.groups().filter(|x| x.kind.starts_with("fx.") || x.kind.starts_with("flare.") || x.kind.starts_with("paint.") || x.kind.starts_with("liq.") || x.kind.starts_with("part.") || x.kind.starts_with("opt.")) {
            ui.horizontal(|ui| { ui.add_space(12.); ui.vertical(|ui| self.group_box(ui, p, c, l, x)) });
        }
    }
    /// Hentakan otomatis menjadi pasangan keyframe: puncak lalu nol, ditahan sampai hentakan berikutnya.
    fn bake_twitch(&mut self, layer: u64, group: u64) {
        let p = self.proj.clone();
        let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(layer)?))) else { return };
        let Some(g) = l.root.find_group(group) else { return };
        let r = bm_render::Renderer::new(&p, &self.engine.media, &self.engine.content);
        let v = bm_render::twitches(&r.params(c, l, g, self.time), l.local(l.tout).max(0.));
        if v.is_empty() { return self.err("Tidak ada hentakan pada pengaturan ini") }
        let n = v.len();
        self.group_edit(layer, group, "Convert to Keyframes", |g| {
            if let Some(q) = g.prop_mut("pulse") {
                q.keys.clear();
                q.expr = None;
                for (i, (t, d)) in v.iter().enumerate() {
                    let next = v.get(i + 1).map_or(f64::MAX, |x| x.0);
                    q.set_key(*t, Value::Num(100.));
                    if t + d < next - 1e-4 { q.set_key(t + d, Value::Num(0.)); }
                }
                for k in &mut q.keys { k.interp = if k.v.num() > 0. { bm_core::Interp::Linear } else { bm_core::Interp::Hold } }
            }
            if let Some(q) = g.prop_mut("trigger") { q.value = Value::Num(2.) }
        });
        self.say(format!("{n} hentakan menjadi keyframe pada Twitch Now"));
    }
    pub fn prop_list(&mut self, ui: &mut Ui, p: &Project, c: &Comp, l: &Layer, g: &Group) {
        self.prop_part(ui, p, c, l, g, None)
    }
    /// Daftar parameter; `only` membatasi ke satu bagian ("" = sebelum bagian pertama).
    pub fn prop_part(&mut self, ui: &mut Ui, p: &Project, c: &Comp, l: &Layer, g: &Group, only: Option<&str>) {
        let (mut part, mut shown, mut head, mut first) = ("", true, None, true);
        for q in g.items.iter().filter_map(|n| if let Node::Prop(q) = n { Some(q.parts()) } else { None }).flatten() {
            if let Some(s) = bm_core::extra::section(&g.kind, &q.key) { part = s; head = Some(s) }
            if !visible_prop(l, g, q) { continue }
            if let Some(o) = only { if o != part { continue } }
            else {
                if let Some(s) = head.take() {
                    // Judul bagian bisa dilipat, seperti segitiga di Effect Controls.
                    let id = egui::Id::new(("bagian", g.uid, s));
                    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(first);
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.), Sense::click());
                    if resp.hovered() { ui.painter().rect_filled(r, 3., HOVER); }
                    ui.painter().text(r.left_center() + vec2(2., 0.), Align2::LEFT_CENTER, if open { ic::CARET_DOWN } else { ic::CARET_RIGHT }, sans(11.), MUTED);
                    ui.painter().text(r.left_center() + vec2(18., 0.), Align2::LEFT_CENTER, s, sans(12.5), TEXT);
                    if resp.clicked() { open = !open; ui.data_mut(|d| d.insert_temp(id, open)) }
                    shown = open;
                    first = false;
                }
                if !shown { continue }
            }
            let kind = prop_spec(&g.kind, &q.key).map(|s| s.kind);
            let tall = matches!(q.value, Value::Curve(_)) || matches!(kind, Some(PKind::Wheel | PKind::Gradient));
            let h = match kind { Some(PKind::Wheel) => 84., Some(PKind::Gradient) => 66., _ if tall => if q.key.ends_with("_curve") { 138. } else { 116. }, _ if matches!(q.value, Value::Text(_)) && q.key == "text" => 60., _ if q.key == "code" && matches!(q.value, Value::Text(_)) => 200., _ => 23. };
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
            if self.prop == Some((l.id, q.uid)) { ui.painter().rect_filled(r, 3., EMBER_DIM.gamma_multiply(0.5)); }
            self.key_controls(ui, c, l, q, Rect::from_min_size(r.min, vec2(18., 23.)));
            let w = (r.width() * 0.42).min(150.);
            ui.painter_at(Rect::from_min_size(r.min, vec2(20. + w - 4., h))).text(r.min + vec2(20., 11.5), Align2::LEFT_CENTER, label(g, q), sans(12.), if q.expr.is_some() { EMBER } else if q.animated() { MINT } else { TEXT });
            if resp.clicked() { self.prop = Some((l.id, q.uid)) }
            resp.context_menu(|ui| self.prop_menu(ui, l, q));
            let mut u = ui.new_child(egui::UiBuilder::new().id_salt(("pl", q.uid)).max_rect(Rect::from_min_max(egui::pos2(r.left() + 20. + w, r.top() + 1.), r.max)).layout(if tall && kind != Some(PKind::Wheel) || h > 30. && !tall { egui::Layout::top_down(egui::Align::LEFT) } else { egui::Layout::left_to_right(egui::Align::Center) }));
            if (q.key == "text" || q.key == "code") && matches!(q.value, Value::Text(_)) {
                self.text_box(&mut u, l, q);
            } else {
                self.value_editor(&mut u, p, c, l, g, q);
            }
        }
    }
    /// Pemilih berkas dan ruang warna untuk OpenColorIO Transform.
    fn ocio_help(&mut self, ui: &mut Ui, l: &Layer, g: &Group) {
        let (Some(c), Some(s)) = (g.prop("config"), g.prop("space")) else { return };
        let (own, now) = (c.value.text().to_string(), s.value.text().to_string());
        let used = if own.trim().is_empty() { self.proj.color.ocio.clone() } else { own.clone() };
        ui.horizontal(|ui| {
            if ui.button("Choose Config...").clicked() { if let Some(f) = crate::dialogs::pick_ocio() { self.set_prop(l.id, c.uid, Value::Text(f)) } }
            if !own.is_empty() && !self.proj.color.ocio.is_empty() && ui.button("Use Project Config").clicked() { self.set_prop(l.id, c.uid, Value::Text(String::new())) }
        });
        if let Ok(k) = bm_render::ocio::Config::open(&used) {
            egui::ComboBox::from_id_salt(("ocio", g.uid)).selected_text(if now.is_empty() { "Choose Color Space" } else { &now }).width(ui.available_width() - 8.).height(360.).show_ui(ui, |ui| for n in k.spaces() {
                if ui.selectable_label(n == now, &n).clicked() { self.set_prop(l.id, s.uid, Value::Text(n)) }
            });
        }
        if let Err(e) = bm_render::ocio_proc(&own, &self.proj.color.ocio, &now, g.prop("dir").is_some_and(|d| d.value.num() == 1.)) { ui.add(egui::Label::new(RichText::new(format!("Belum berpengaruh: {e}.")).small().color(MUTED)).wrap()); }
    }
    /// Contoh, daftar nama, dan pesan kesalahan untuk Pixel Formula.
    fn formula_help(&mut self, ui: &mut Ui, l: &Layer, g: &Group) {
        let Some(q) = g.prop("code") else { return };
        ui.horizontal(|ui| {
            ui.menu_button("Examples", |ui| for (n, s) in bm_render::formula::EXAMPLES { if ui.button(*n).clicked() { self.set_prop(l.id, q.uid, Value::Text(s.to_string())); ui.close_menu() } });
            ui.menu_button("Reference", |ui| {
                ui.set_max_width(340.);
                ui.label("Tiap baris berbentuk nama = rumus. Hasilnya dibaca dari r, g, b, a (0 sampai 1).");
                for (n, d) in bm_render::formula::INPUTS { ui.horizontal(|ui| { ui.add_sized([110., 16.], egui::Label::new(RichText::new(*n).font(mono(11.)))); ui.label(RichText::new(*d).color(MUTED)); }); }
                ui.label(RichText::new(bm_render::formula::FUNCTIONS).font(mono(11.)));
                ui.label(RichText::new("red(x, y) dan kawannya membaca warna gambar di letak lain. Pilihan ditulis syarat ? ya : tidak.").color(MUTED));
            });
        });
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 190.), Sense::hover());
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(r));
        u.style_mut().override_font_id = Some(mono(11.5));
        self.text_box(&mut u, l, q);
        if let Err(e) = bm_render::formula::compile(q.at(l.local(self.time)).text()) { ui.label(RichText::new(e).color(ROSE)); }
    }
    fn text_box(&mut self, ui: &mut Ui, l: &Layer, q: &Prop) {
        let mut s = q.at(l.local(self.time)).text().to_string();
        let r = egui::ScrollArea::vertical().id_salt(q.uid).show(ui, |ui| ui.add(egui::TextEdit::multiline(&mut s).id(egui::Id::new(("srctext", q.uid))).desired_rows(if q.key == "code" { 13 } else { 3 }).desired_width(f32::INFINITY))).inner;
        if std::mem::take(&mut self.focus_text) {
            r.request_focus();
            if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), r.id) {
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(s.chars().count()))));
                st.store(ui.ctx(), r.id);
            }
        }
        if q.key != "text" { if r.changed() { self.set_prop(l.id, q.uid, Value::Text(s)) } return }
        if r.has_focus() {
            self.text_sel = egui::TextEdit::load_state(ui.ctx(), r.id).and_then(|s| s.cursor.char_range()).map(|c| { let (a, b) = (c.primary.index, c.secondary.index); (l.id, a.min(b), a.max(b)) });
        }
        if r.changed() {
            self.type_text(l.id, &s);
        }
    }
    /// Ganti isi Source Text; gaya per huruf ikut bergeser bersama ketikannya.
    pub fn type_text(&mut self, id: u64, s: &str) {
        let t = self.time;
        self.edit_layers("Source Text", true, &[id], |l| {
            let lt = l.local(t);
            let Some(g) = l.root.child_mut("text") else { return };
            let old = g.prop("text").map_or(String::new(), |p| p.at(lt).text().to_string());
            if let Some(p) = g.prop_mut("runs").filter(|p| !p.value.text().is_empty()) { let mut v = bm_core::rich::parse(p.value.text()); bm_core::rich::retype(&mut v, &old, s); p.value = Value::Text(bm_core::rich::write(&v)) }
            if let Some(p) = g.prop_mut("text") { p.set(lt, Value::Text(s.into())) }
        });
    }

    // ---------- Kanan ----------
    pub fn right_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.right, RightTab::Props, "Properties");
            ui.selectable_value(&mut self.right, RightTab::Library, "Effects & Presets");
        });
        ui.separator();
        match self.right {
            RightTab::Library => self.library(ui),
            RightTab::Props => {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| self.props(ui));
            }
        }
    }
    fn props(&mut self, ui: &mut Ui) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else {
            ui.weak("Belum ada komposisi.");
            self.first_steps(ui);
            return;
        };
        let Some(l) = self.sel.last().and_then(|i| c.layer(*i)) else {
            ui.label(RichText::new("Composition").strong());
            let mut b = c.bg;
            ui.horizontal(|ui| {
                ui.label("Background Color");
                if let Some(n) = crate::widgets::color_edit(ui, [b[0], b[1], b[2], 1.]) { b = [n[0], n[1], n[2]] }
            });
            if b != c.bg { self.edit_comp("Background Color", true, |c| c.bg = b) }
            if ui.button("Composition Settings...").clicked() { self.run(Cmd::CompSettings, ui.ctx()) }
            ui.add_space(8.);
            ui.label(RichText::new("Pilih layer untuk mengubah propertinya.").color(MUTED));
            self.first_steps(ui);
            return;
        };
        ui.label(RichText::new(if self.sel.len() > 1 { format!("{} Layers Selected", self.sel.len()) } else { l.name.clone() }).strong());
        self.align(ui);
        for k in ["text", "source", "mesh", "camera", "light"] {
            if k == "mesh" {
                if let Some(g) = l.root.child(k) { ui.add_space(6.); if ui.add_sized([ui.available_width(), 28.], egui::Button::new(format!("{}  Scene Setup", ic::CUBE))).on_hover_text("Susun banyak objek, grup, dan bahan").clicked() { self.open_designer(l.id, g.uid) } }
            }
            if let Some(g) = l.root.child(k) { self.section(ui, &p, c, l, g) }
        }
        self.section(ui, &p, c, l, l.transform());
        if l.three_d { if let Some(g) = l.root.child("geometry") { self.section(ui, &p, c, l, g) } }
        if l.three_d { if let Some(g) = l.root.child("material") { self.section(ui, &p, c, l, g) } }
        if has_sound(&p, l) { if let Some(g) = l.root.child("audio") { self.section(ui, &p, c, l, g) } }
        // Isi shape atau animator yang terpilih.
        if let Some(g) = self.group.and_then(|g| l.root.find_group(g)).filter(|g| !g.kind.starts_with("fx.") && !matches!(g.kind.as_str(), "text" | "source")) {
            self.section(ui, &p, c, l, g);
            for x in g.groups() { self.section(ui, &p, c, l, x) }
        }
        ui.add_space(6.);
        ui.label(RichText::new("Time").small().color(MUTED));
        ui.horizontal(|ui| {
            let mut s = l.stretch;
            ui.label("Speed");
            let mut v = 10_000. / s;
            if ui.add(egui::DragValue::new(&mut v).suffix("%").speed(1.).range(-1000. ..=1000.)).changed() && v.abs() >= 1. {
                s = 10_000. / v;
                let k = s / l.stretch;
                self.edit_layers("Time Stretch", true, &[l.id], |l| { if k > 0. { l.tout = l.tin + (l.tout - l.tin) * k; l.start = l.tin + (l.start - l.tin) * k } l.stretch = s });
            }
        });
        if l.kind == LayerKind::Shape || l.kind == LayerKind::Text {
            let (k, t) = if l.kind == LayerKind::Shape { ("contents", "Add (Shape)") } else { ("animators", "Add Animator") };
            if let Some(g) = l.root.child(k) { ui.menu_button(t, |ui| self.add_menu(ui, l.id, g)); }
        }
    }
    fn section(&mut self, ui: &mut Ui, p: &Project, c: &Comp, l: &Layer, g: &Group) {
        if !g.items.iter().any(|n| matches!(n, Node::Prop(q) if visible_prop(l, g, q))) { return }
        ui.add_space(6.);
        ui.label(RichText::new(&g.name).small().color(MUTED));
        self.prop_list(ui, p, c, l, g);
    }
    pub fn align(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 1.;
            for (i, t, ax, f) in [(ic::ALIGN_LEFT, "Align Left", 0, 0.), (ic::ALIGN_CENTER_HORIZONTAL, "Align Horizontally", 0, 0.5), (ic::ALIGN_RIGHT, "Align Right", 0, 1.), (ic::ALIGN_TOP, "Align Top", 1, 0.), (ic::ALIGN_CENTER_VERTICAL, "Align Vertically", 1, 0.5), (ic::ALIGN_BOTTOM, "Align Bottom", 1, 1.)] {
                if icon_button(ui, i, false, t).clicked() { self.align_to(ax, f) }
            }
            for (i, t, ax) in [(ic::ARROWS_OUT_LINE_HORIZONTAL, "Distribute Horizontally", 0), (ic::ARROWS_OUT_LINE_VERTICAL, "Distribute Vertically", 1)] {
                if icon_button(ui, i, false, t).clicked() {
                    let (t, mut v) = (self.time, self.sel.iter().filter_map(|i| self.layer(*i)).map(|l| (l.id, l.tr("position").at(l.local(self.time)).v3()[ax])).collect::<Vec<_>>());
                    if v.len() < 3 { self.err("Pilih minimal tiga layer"); continue }
                    v.sort_by(|a, b| a.1.total_cmp(&b.1));
                    let (a, z, n) = (v[0].1, v[v.len() - 1].1, v.len() - 1);
                    let ids: Vec<u64> = v.iter().map(|x| x.0).collect();
                    self.edit_layers("Distribute Layers", false, &ids, |l| { let k = v.iter().position(|x| x.0 == l.id).unwrap_or(0); let lt = l.local(t); let p = l.tr_mut("position"); let mut q = p.at(lt).v3(); q[ax] = a + (z - a) * k as f64 / n as f64; p.set(lt, Value::V3(q)) });
                }
            }
        });
    }
    fn align_to(&mut self, ax: usize, f: f64) {
        let (p, t) = (self.proj.clone(), self.time);
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        for id in self.sel.clone() {
            let (Some(b), Some(l)) = (self.layer_bounds(id), c.layer(id)) else { continue };
            let pl = crate::viewer::Plane::new(&p, c, l, t);
            let v: Vec<f64> = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].iter().filter_map(|q| pl.fwd(*q)).map(|q| q[ax]).collect();
            let (lo, hi) = (v.iter().copied().fold(f64::MAX, f64::min), v.iter().copied().fold(f64::MIN, f64::max));
            let s = self.size()[ax];
            let d = s * f - (lo + (hi - lo) * f);
            self.edit_layers("Align Layers", true, &[id], |l| { let lt = l.local(t); let p = l.tr_mut("position"); let mut q = p.at(lt).v3(); q[ax] += d; p.set(lt, Value::V3(q)) });
        }
        self.gesture += 1;
    }
    /// Langkah pertama: tercentang sendiri saat pengguna benar-benar melakukannya.
    fn first_steps(&mut self, ui: &mut Ui) {
        if self.prefs.seen_welcome { return }
        let c = self.cur();
        let mut animated = false;
        if let Some(c) = c { c.layers.iter().for_each(|l| l.root.visit(&mut |_, p| animated |= p.animated() || p.expr.is_some())) }
        let steps = [
            ("New Composition", "Kanvas tempat semua layer disusun.", c.is_some(), "Create", Cmd::NewComp),
            ("New Layer", "Teks, bentuk, gambar, atau video.", c.is_some_and(|c| !c.layers.is_empty()), "New Text Layer", Cmd::NewText),
            ("Gerakkan sesuatu", "Klik ikon jam di samping properti, pindahkan playhead, lalu ubah nilainya. Atau klik dua kali sebuah preset animasi.", animated, "Browse Presets", Cmd::Presets),
            ("Render hasilnya", "Simpan sebagai MP4 untuk dibagikan.", self.jobs.iter().any(|j| matches!(*j.state.lock().unwrap(), JobState::Done(_))), "Add to Render Queue", Cmd::Queue),
        ];
        let done = steps.iter().filter(|s| s.2).count();
        let mut run = None;
        ui.add_space(14.);
        egui::Frame::none().fill(RAISED).rounding(8.).inner_margin(12.).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(if done == 4 { "Semua langkah beres" } else { "Langkah pertama" }).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if icon_button(ui, ic::X, false, "Tutup. Bisa dibuka lagi dari menu Help").clicked() { self.prefs.seen_welcome = true; self.prefs.save() });
            });
            let next = steps.iter().position(|s| !s.2);
            for (i, (t, d, ok, b, c)) in steps.into_iter().enumerate() {
                ui.add_space(4.);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if ok { ic::CHECK_CIRCLE } else { ic::CIRCLE }).size(16.).color(if ok { MINT } else { MUTED }));
                    ui.label(RichText::new(t).color(if ok { MUTED } else { TEXT }));
                });
                // Hanya langkah berikutnya yang dijelaskan supaya tidak ramai.
                if next == Some(i) {
                    ui.label(RichText::new(d).color(MUTED));
                    if ui.add_enabled(self.enabled(c), egui::Button::new(b).fill(HOVER)).clicked() { run = Some(c) }
                }
            }
        });
        if let Some(c) = run { self.run(c, ui.ctx()) }
    }
    fn library(&mut self, ui: &mut Ui) {
        ui.add(egui::TextEdit::singleline(&mut self.search).hint_text(format!("{} Cari efek atau preset", ic::MAGNIFYING_GLASS)).desired_width(f32::INFINITY));
        let q = self.search.to_lowercase();
        let usable = self.sel.iter().any(|i| self.layer(*i).is_some_and(|l| l.root.child("effects").is_some()));
        if !usable { ui.label(RichText::new("Pilih layer dulu, lalu klik + pada efek atau preset.").color(MUTED)); }
        // Baris dengan pratinjau; benar bila tombol + diklik atau barisnya diklik dua kali.
        fn row(ui: &mut Ui, th: &mut crate::thumbs::Thumbs, usable: bool, id: &str, n: &str) -> (bool, egui::Response) {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, usable, n));
            if !ui.is_rect_visible(r) { return (false, resp) }
            let b = Rect::from_min_max(egui::pos2(r.right() - 28., r.top()), r.max);
            let br = ui.interact(b, resp.id.with("+"), Sense::click()).on_hover_text("Tambahkan ke layer terpilih");
            let hot = resp.hovered() || br.hovered();
            if hot { ui.painter().rect_filled(r, 4., RAISED); }
            let t = Rect::from_min_size(r.min + vec2(3., 3.), vec2(64., 36.));
            th.paint(ui, id, t, hot);
            ui.painter_at(Rect::from_min_max(r.min, b.left_bottom())).text(egui::pos2(t.right() + 8., r.center().y), Align2::LEFT_CENTER, n, sans(13.), if usable { TEXT } else { MUTED });
            ui.painter().text(b.center(), Align2::CENTER_CENTER, ic::PLUS_CIRCLE, sans(16.), if br.hovered() && usable { EMBER } else if hot { MUTED } else { LINE });
            (br.clicked() || resp.double_clicked(), resp)
        }
        fn card(ui: &mut Ui, th: &mut crate::thumbs::Thumbs, w: f32, id: &str, n: &str, play: bool) -> egui::Response {
            let (r, resp) = ui.allocate_exact_size(vec2(w, w * 0.5625 + 24.), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Template {n}")));
            let img = Rect::from_min_size(r.min, vec2(w, w * 0.5625));
            if ui.is_rect_visible(r) { th.paint(ui, id, img, play && resp.hovered()); }
            if resp.hovered() || resp.has_focus() { ui.painter().rect_stroke(img, 4., Stroke::new(1.5f32, EMBER)); }
            ui.painter_at(r).text(r.left_bottom() + vec2(2., -10.), Align2::LEFT_CENTER, n, sans(12.), TEXT);
            resp
        }
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let force = if q.is_empty() { None } else { Some(true) };
            let mt: Vec<_> = self.lib.templates.iter().filter(|p| format!("my template {}", p.1.to_lowercase()).contains(&q)).cloned().collect();
            if !mt.is_empty() {
                let (mut on, mut del) = (None, None);
                egui::CollapsingHeader::new(format!("My Templates ({})", mt.len())).id_salt("mt").open(force).default_open(true).show(ui, |ui| {
                    let w = ((ui.available_width() - 8.) / 2.).floor();
                    for c in mt.chunks(2) { ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.;
                        for (f, n) in c {
                            let resp = card(ui, &mut self.thumbs, w, &format!("m:{}", f.display()), n, false);
                            resp.context_menu(|ui| {
                                if ui.button("Show in Folder").clicked() { reveal(f); ui.close_menu() }
                                if ui.button("Delete Template").clicked() { del = Some(f.clone()); ui.close_menu() }
                            });
                            if resp.on_hover_text("Klik untuk mengisi dan memakai. Klik kanan untuk membagikan berkasnya atau menghapus.").clicked() { on = Some(f.clone()) }
                        }
                    }); }
                });
                if let Some(f) = on { self.open_template(&f) }
                if let Some(f) = del { self.forget(&f) }
            }
            let my: Vec<_> = self.lib.presets.iter().filter(|p| format!("my preset {}", p.1.to_lowercase()).contains(&q)).cloned().collect();
            if !my.is_empty() {
                let (mut on, mut del) = (None, None);
                egui::CollapsingHeader::new(format!("My Presets ({})", my.len())).id_salt("my").open(force).default_open(true).show(ui, |ui| for (f, n) in &my {
                    let (hit, r) = row(ui, &mut self.thumbs, usable, &format!("u:{}", f.display()), n);
                    if hit { on = Some(f.clone()) }
                    r.context_menu(|ui| {
                        if ui.button("Show in Folder").clicked() { reveal(f); ui.close_menu() }
                        if ui.button("Delete Preset").clicked() { del = Some(f.clone()); ui.close_menu() }
                    });
                });
                if let Some(f) = on { self.use_preset(&f) }
                if let Some(f) = del { self.forget(&f) }
            }
            let tp: Vec<_> = templates::TEMPLATES.iter().filter(|t| format!("template {} {}", t.1, t.2).to_lowercase().contains(&q)).collect();
            let mut pick = None;
            if !tp.is_empty() {
                egui::CollapsingHeader::new("Template").open(force).default_open(true).show(ui, |ui| {
                    let w = ((ui.available_width() - 8.) / 2.).floor();
                    for c in tp.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.;
                            for (id, n, d, _) in c {
                                let resp = card(ui, &mut self.thumbs, w, &format!("t:{id}"), n, true);
                                if resp.on_hover_text(format!("{d}. Klik untuk memakai; ukurannya mengikuti komposisi yang terbuka.")).clicked() { pick = Some(*id) }
                            }
                        });
                    }
                });
            }
            if let Some(id) = pick { self.add_template(id) }
            let pr: Vec<_> = bm_core::presets::all().filter(|p| p.1.to_lowercase().contains(&q)).collect();
            if !pr.is_empty() {
                egui::CollapsingHeader::new(format!("Animation Presets ({})", pr.len())).id_salt("pr").open(force).show(ui, |ui| for (id, n, text) in &pr {
                    if row(ui, &mut self.thumbs, usable, &format!("p:{id}"), &if *text { format!("Text: {n}") } else { n.to_string() }).0 {
                        let (ids, t, s) = (self.sel.clone(), self.time, self.size());
                        if ids.is_empty() { self.err("Pilih layer dulu"); return }
                        if id.starts_with("d3_") && !ids.iter().filter_map(|i| self.layer(*i)).any(|l| self.is_solid(l)) { self.err("Preset ini untuk benda 3D: 3D Shape, model 3D, atau teks dan shape 3D dengan Extrusion Depth di atas 0"); return }
                        let mut ok = false;
                        self.edit_layers(&format!("Apply Preset {n}"), false, &ids, |l| ok |= ops::apply_preset(l, id, t, s));
                        if !ok { self.err(if id.starts_with("a_") { "Preset ini khusus layer yang punya suara" } else { "Preset ini khusus layer teks" }) } else if id.starts_with("beat") && self.cur().is_some_and(|c| c.markers.is_empty()) { self.err("Preset terpasang. Jalankan Animation > Beat > Mark Music Beats supaya bergerak mengikuti lagu.") } else { self.say(format!("{n} diterapkan")) }
                    }
                });
            }
            for cat in categories() {
                let v: Vec<_> = effects().filter(|e| e.cat == cat && bm_core::registry::matches(e, &q) && !bm_core::packs::hidden(&self.prefs.off_packs, e.kind)).collect();
                if v.is_empty() { continue }
                egui::CollapsingHeader::new(cat).open(force).show(ui, |ui| for e in v {
                    if row(ui, &mut self.thumbs, usable, &format!("f:{}", e.kind), e.label).0 { self.add_effect(e.kind, ui.ctx()) }
                });
            }
        });
    }
    pub fn add_effect(&mut self, kind: &str, ctx: &egui::Context) {
        self.last_fx = Some(kind.into());
        if self.after_add(kind, ctx) { return }
        let (p, ids) = (self.proj.clone(), self.sel.clone());
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        if !ids.iter().any(|i| c.layer(*i).is_some_and(|l| l.root.child("effects").is_some())) { return self.err("Pilih layer gambar, solid, shape, atau teks dulu") }
        if effects().any(|e| e.kind == kind && e.cat == bm_core::registry::D3) {
            if !ids.iter().filter_map(|i| c.layer(*i)).any(|l| self.is_solid(l)) { return self.err("Efek ini untuk benda 3D: 3D Shape, model 3D, atau teks dan shape 3D dengan Extrusion Depth di atas 0") }
        } else if ids.iter().filter_map(|i| c.layer(*i)).any(|l| self.is_model(l)) { return self.err("Efek tidak bisa dipasang langsung pada benda 3D. Pakai Layer > Pre-compose dulu, atau pasang di adjustment layer") }
        if kind.starts_with("fx.a_") && !ids.iter().filter_map(|i| c.layer(*i)).any(|l| crate::timeline::has_sound(&p, l)) { return self.err("Efek audio butuh layer yang punya suara") }
        let (mut last, mut cut, mut bare) = (None, false, false);
        self.edit_layers("Add Effect", false, &ids, |l| {
            // Model teliti dipakai sejak awal bila sudah diunduh.
            let fine = kind == "fx.aimatte" && bm_vision::ai::fine_ready();
            // Mask di sekeliling benda yang mau dihapus biasanya masih bermode Add: jadikan lubang.
            if kind == "fx.cafill" {
                let m = l.root.child_mut("masks");
                bare = m.as_ref().map_or(true, |m| m.items.is_empty());
                if let Some(m) = m.filter(|m| m.groups().all(|g| g.prop("mode").is_some_and(|p| p.value.num() == 0. && p.keys.is_empty()) && g.prop("invert").is_some_and(|p| p.value.num() == 0.))) {
                    for i in &mut m.items { if let Node::Group(g) = i { if let Some(p) = g.prop_mut("mode") { p.value = Value::Num(1.); cut = true } } }
                }
            }
            let s = c.layer(l.id).map_or([1920., 1080.], |x| p.layer_size(c, x));
            if let Some(g) = l.root.child_mut("effects") {
                let mut n = new_group(kind, s);
                let k = g.groups().filter(|x| x.kind == kind).count();
                if k > 0 { n.name = format!("{} {}", n.name, k + 1) }
                if let (true, Some(p)) = (fine, n.prop_mut("model")) { p.value = Value::Num(1.) }
                last = Some(n.uid);
                g.items.push(Node::Group(n));
            }
        });
        self.group = last;
        self.left = LeftTab::Effects;
        if cut { self.say("Mask diubah ke Subtract: bagian di dalamnya yang diisi.") } else if bare { self.say("Buat mask di sekeliling benda yang ingin dihapus; bagian di dalamnya akan diisi.") }
        if let ("fx.stack", Some(g)) = (kind, last) { if let Some(l) = self.sel.last().copied() { self.open_designer(l, g) } }
    }
    pub fn layer_menu(&mut self, ui: &mut Ui) {
        if self.sel.is_empty() {
            for c in [Cmd::NewText, Cmd::NewSolid, Cmd::NewShape, Cmd::NewCube, Cmd::NewSphere, Cmd::NewNull, Cmd::NewAdjust, Cmd::NewCamera, Cmd::NewLight, Cmd::CompSettings] { self.item(ui, c) }
            return;
        }
        ui.menu_button("Add Effect", |ui| for cat in categories() {
            ui.menu_button(cat, |ui| for e in effects().filter(|e| e.cat == cat && !bm_core::packs::hidden(&self.prefs.off_packs, e.kind)).collect::<Vec<_>>() { if ui.button(e.label).clicked() { self.add_effect(e.kind, ui.ctx()); ui.close_menu() } });
        });
        for c in [Cmd::Duplicate, Cmd::Split, Cmd::Precompose, Cmd::Toggle3d, Cmd::Remap, Cmd::Reverse, Cmd::CenterAnchor, Cmd::FitComp, Cmd::Sequence, Cmd::Marker, Cmd::Delete] { self.item(ui, c) }
        if self.enabled(Cmd::BlendMix) { ui.menu_button("Frame Blending", |ui| for c in [Cmd::BlendOff, Cmd::BlendMix, Cmd::BlendMotion] { self.item(ui, c) }); }
    }
    fn item(&mut self, ui: &mut Ui, c: Cmd) {
        let n = crate::cmds::ALL.iter().find(|x| x.0 == c).map_or("", |x| x.2);
        if ui.add_enabled(self.enabled(c), egui::Button::new(n).shortcut_text(crate::cmds::shortcut(c, ui.ctx()))).clicked() { self.group = if c == Cmd::Duplicate || c == Cmd::Delete { None } else { self.group }; self.run(c, ui.ctx()); ui.close_menu() }
    }

    // ---------- Render queue ----------
    pub fn queue_panel(&mut self, ui: &mut Ui) {
        ui.add_space(4.);
        let running = self.jobs.iter().any(|j| *j.state.lock().unwrap() == JobState::Running);
        ui.horizontal(|ui| {
            let wait = self.jobs.iter().any(|j| *j.state.lock().unwrap() == JobState::Waiting);
            if ui.add_enabled(wait && !running, egui::Button::new(RichText::new("Render").color(BG)).fill(EMBER)).clicked() { self.start_jobs(ui.ctx()) }
            if ui.button("Add Current Comp").clicked() { self.queue() }
            if ui.button("Clear Completed").clicked() { self.jobs.retain(|j| matches!(*j.state.lock().unwrap(), JobState::Waiting | JobState::Running)) }
            if !bm_ffmpeg(ui) { ui.label(RichText::new("FFmpeg belum ditemukan. GIF, urutan PNG, dan WAV tetap bisa dirender.").color(ROSE)); if ui.button("FFmpeg Settings").clicked() { self.dialog = Some(Dialog::Prefs) } }
        });
        ui.separator();
        let mut del = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if self.jobs.is_empty() { ui.label(RichText::new("Antrean kosong. Tekan Ctrl+M di sebuah komposisi untuk menambahkannya.").color(MUTED)); }
            for (i, j) in self.jobs.iter_mut().enumerate() {
                let st = j.state.lock().unwrap().clone();
                egui::Frame::none().fill(RAISED).rounding(5.).inner_margin(8.).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&j.name).strong());
                        ui.add_enabled_ui(st == JobState::Waiting, |ui| {
                            let old = j.set.format;
                            egui::ComboBox::from_id_salt(("fmt", i)).selected_text(old.label()).width(190.).show_ui(ui, |ui| for (f, n, _) in Format::ALL { ui.selectable_value(&mut j.set.format, *f, *n); });
                            if j.set.format != old { j.set.out.set_extension(j.set.format.ext()); }
                            let sc = [(1., "Full"), (0.5, "Half"), (1. / 3., "Third"), (0.25, "Quarter"), (2., "2x")];
                            egui::ComboBox::from_id_salt(("sc", i)).selected_text(sc.iter().find(|s| (s.0 - j.set.scale).abs() < 0.01).map_or("", |s| s.1)).width(90.).show_ui(ui, |ui| for (s, n) in sc { ui.selectable_value(&mut j.set.scale, s, n); });
                            if matches!(j.set.format, Format::Mp4H264 | Format::Mp4H265 | Format::Mp4H265x10 | Format::WebmVp9) { ui.add(egui::DragValue::new(&mut j.set.quality).range(0..=51).prefix("CRF ")).on_hover_text("Makin kecil makin bagus dan makin besar berkasnya. 18 hampir tanpa rugi."); }
                            ui.checkbox(&mut j.work, "Work Area Only");
                            if j.set.format.alpha() { ui.checkbox(&mut j.set.alpha, "Alpha"); }
                            if j.set.format.needs_ffmpeg() { ui.checkbox(&mut j.set.audio, "Audio"); }
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if st == JobState::Running { if ui.button("Stop").clicked() { j.prog.cancel.store(true, Relaxed) } } else if ui.button(ic::X).on_hover_text("Remove").clicked() { del = Some(i) }
                        });
                    });
                    ui.horizontal(|ui| {
                        if ui.add_enabled(st == JobState::Waiting, egui::Button::new("Output To...")).clicked() {
                            let n = j.set.out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            if let Some(f) = rfd::FileDialog::new().set_file_name(n).add_filter(j.set.format.label(), &[j.set.format.ext()]).save_file() { j.set.out = f }
                        }
                        ui.label(RichText::new(j.set.out.display().to_string()).font(mono(11.)).color(MUTED));
                        if st == JobState::Waiting && ui.button("Add Output Module").on_hover_text("Simpan juga dalam format lain. Tiap frame tetap dirender sekali").clicked() {
                            let mut s = j.set.clone();
                            s.format = if s.format == Format::Gif { Format::PngSeq } else { Format::Gif };
                            let n = s.out.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            s.out.set_file_name(format!("{n} {}.{}", j.more.len() + 2, s.format.ext()));
                            j.more.push(s);
                        }
                    });
                    let mut drop = None;
                    for (k, s) in j.more.iter_mut().enumerate() {
                        ui.add_enabled_ui(st == JobState::Waiting, |ui| ui.horizontal(|ui| {
                            ui.add_space(18.);
                            let old = s.format;
                            egui::ComboBox::from_id_salt(("fmt", i, k)).selected_text(old.label()).width(190.).show_ui(ui, |ui| for (f, n, _) in Format::ALL { ui.selectable_value(&mut s.format, *f, *n); });
                            if s.format != old { s.out.set_extension(s.format.ext()); }
                            if s.format.alpha() { ui.checkbox(&mut s.alpha, "Alpha"); }
                            if ui.button("Output To...").clicked() { if let Some(f) = rfd::FileDialog::new().set_file_name(s.out.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()).add_filter(s.format.label(), &[s.format.ext()]).save_file() { s.out = f } }
                            ui.label(RichText::new(s.out.display().to_string()).font(mono(11.)).color(MUTED));
                            if ui.small_button(ic::X).clicked() { drop = Some(k) }
                        }));
                    }
                    if let Some(k) = drop { j.more.remove(k); }
                    match &st {
                        JobState::Waiting => {}
                        JobState::Running => { let (a, b) = (j.prog.done.load(Relaxed), j.prog.total.load(Relaxed).max(1)); ui.add(egui::ProgressBar::new(a as f32 / b as f32).fill(EMBER).text(format!("{a} / {b}"))); ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); }
                        JobState::Done(s) => { let f = output_file(&j.set); ui.horizontal(|ui| { ui.label(RichText::new(format!("{} Done ({s:.1} s)", ic::CHECK)).color(MINT)); if ui.button(format!("{}  Reveal in Explorer", ic::FOLDER_OPEN)).clicked() { reveal(&f) } }); }
                        JobState::Failed(e) => { ui.horizontal_wrapped(|ui| { ui.label(RichText::new(e).color(ROSE)); if ui.button("Retry").clicked() { j.prog = Default::default(); *j.state.lock().unwrap() = JobState::Waiting } }); }
                    }
                });
            }
        });
        if let Some(i) = del { self.jobs.remove(i); }
        let _ = Stroke::NONE;
    }
}
/// Ketersediaan FFmpeg, diperiksa sesekali saja karena menjalankan proses.
fn bm_ffmpeg(ui: &Ui) -> bool {
    let id = egui::Id::new("ffok");
    let now = ui.input(|i| i.time);
    if let Some((t, v)) = ui.data(|d| d.get_temp::<(f64, bool)>(id)) { if now - t < 10. { return v } }
    let v = bm_media::ffmpeg::available();
    ui.data_mut(|d| d.insert_temp(id, (now, v)));
    v
}

/// Petak efek dengan pratinjau bergerak saat ditunjuk.
pub fn fx_card(ui: &mut Ui, th: &mut crate::thumbs::Thumbs, w: f32, kind: &str, n: &str, on: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(w, w * 0.5625 + 22.), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, n));
    let img = Rect::from_min_size(r.min, vec2(w, w * 0.5625));
    if ui.is_rect_visible(r) { th.paint(ui, &format!("f:{kind}"), img, resp.hovered()); }
    if on || resp.hovered() || resp.has_focus() { ui.painter().rect_stroke(img, 4., Stroke::new(if on { 2f32 } else { 1f32 }, EMBER)); }
    ui.painter_at(r).text(r.left_bottom() + vec2(2., -9.), Align2::LEFT_CENTER, n, sans(12.), if on { TEXT } else { MUTED });
    resp.on_hover_text(n)
}
