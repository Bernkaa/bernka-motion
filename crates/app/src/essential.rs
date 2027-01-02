//! Panel Essential Graphics dan perintah Essential Properties.
use egui_phosphor::regular as ic;
use crate::state::*;
use crate::theme::*;
use bm_core::essential::{self, Essential};
use bm_core::registry::prop_spec;
use bm_core::*;
use eframe::egui::{self, vec2, RichText, Ui};

impl App {
    /// Masukkan properti (layer, uid) ke daftar Essential Graphics komposisi ini.
    pub fn essential_add(&mut self, lid: u64, u: u64) {
        let Some((g, q)) = self.layer(lid).and_then(|l| l.root.find_prop(u)) else { return };
        if !essential::can(g, q) { return self.err("Properti ini tidak bisa dijadikan Essential Property. Pilih angka, warna, teks, titik, atau pilihan") }
        if self.cur().is_some_and(|c| c.essential.iter().any(|e| e.prop == u)) { return self.say("Properti ini sudah ada di Essential Graphics") }
        let label = prop_spec(&g.kind, &q.key).map_or("Property", |s| s.label);
        // Nama layer membedakan properti yang sama dari layer yang berbeda.
        let name = match &self.layer(lid) { Some(l) if g.kind == "text" && q.key == "text" => l.name.clone(), Some(l) => format!("{} {label}", l.name), None => label.to_string() };
        self.edit_comp("Add to Essential Graphics", false, |c| c.essential.push(Essential { name, prop: u }));
        self.open_pane(crate::dock::Pane::Essential);
    }
    pub fn essential_menu(&mut self, ui: &mut Ui, l: &Layer, q: &Prop) {
        if l.root.find_prop(q.uid).is_some_and(|(g, _)| g.kind == essential::KIND) {
            let (lid, u, t) = (l.id, q.uid, self.time);
            if ui.add_enabled(!q.follow, egui::Button::new("Pull from Master Composition")).on_hover_text("Kembali memakai nilai dari komposisi sumbernya").clicked() { self.edit_layers("Pull Essential Property", false, &[lid], |l| essential::pull(l, Some(u))); ui.close_menu() }
            if ui.add_enabled(!q.follow, egui::Button::new("Push to Master Composition")).on_hover_text("Tuliskan nilai ini ke komposisi sumber; semua pemakaian yang masih mengikuti ikut berubah").clicked() {
                if let Some(c) = self.comp { self.edit("Push Essential Property", false, |p| essential::push(p, c, lid, Some(u), t)) }
                ui.close_menu();
            }
            ui.separator();
        } else if ui.button("Add Property to Essential Graphics").clicked() { self.essential_add(l.id, q.uid); ui.close_menu() }
    }
    pub fn essential_panel(&mut self, ui: &mut Ui) {
        let p = self.proj.clone();
        let Some((cid, c)) = self.comp.and_then(|i| Some((i, p.comp(i)?))) else { ui.weak("Belum ada komposisi."); return };
        ui.label(RichText::new(p.item(cid).map_or("", |i| i.name.as_str())).strong());
        ui.label(RichText::new("Properti di daftar ini bisa diisi berbeda-beda setiap kali komposisi dipakai di komposisi lain.").small().color(MUTED));
        ui.add_space(4.);
        ui.horizontal(|ui| {
            let sel = self.prop.filter(|x| c.layer(x.0).is_some_and(|l| l.root.find_prop(x.1).is_some_and(|(g, q)| essential::can(g, q))));
            if ui.add_enabled(sel.is_some(), egui::Button::new(format!("{}  Add Property", ic::PLUS))).on_hover_text("Tambahkan properti yang dipilih di timeline").clicked() { if let Some((l, u)) = sel { self.essential_add(l, u) } }
            if ui.button("Export Template...").on_hover_text("Simpan komposisi beserta medianya sebagai template yang bisa dibagikan").clicked() { self.run(crate::cmds::Cmd::SaveTemplate, ui.ctx()) }
        });
        ui.separator();
        if c.essential.is_empty() { ui.label(RichText::new("Masih kosong. Klik kanan sebuah properti di timeline, lalu pilih Add Property to Essential Graphics.").color(MUTED)); return }
        let (mut list, n) = (c.essential.clone(), c.essential.len());
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut act = None;
            for (i, e) in list.iter_mut().enumerate() {
                ui.push_id(e.prop, |ui| {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut e.name).desired_width((ui.available_width() - 84.).max(60.)));
                        let b = |ui: &mut Ui, i: &str, on: bool, tip: &str| ui.add_enabled(on, egui::Button::new(i).frame(false).min_size(vec2(22., 22.))).on_hover_text(tip).clicked();
                        if b(ui, ic::CARET_UP, i > 0, "Naik") { act = Some((i, 0)) }
                        if b(ui, ic::CARET_DOWN, i + 1 < n, "Turun") { act = Some((i, 1)) }
                        if b(ui, ic::X, true, "Keluarkan dari daftar") { act = Some((i, 2)) }
                    });
                    match c.layers.iter().find_map(|l| l.root.find_prop(e.prop).map(|(g, q)| (l, g, q))) {
                        Some((l, g, q)) => { ui.horizontal(|ui| self.value_editor(ui, &p, c, l, g, q)); }
                        None => { ui.label(RichText::new("Properti asalnya sudah dihapus").small().color(ROSE)); }
                    }
                    ui.add_space(6.);
                });
            }
            match act { Some((i, 0)) => list.swap(i, i - 1), Some((i, 1)) => list.swap(i, i + 1), Some((i, _)) => { list.remove(i); } _ => {} }
        });
        if list != c.essential { self.edit_comp("Essential Graphics", true, |c| c.essential = list) }
    }
}
