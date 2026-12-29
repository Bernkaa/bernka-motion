//! Plugin OpenFX di antarmuka: pencarian saat aplikasi dibuka, pesan galat, dan jendela pengelolaan.
use crate::dialogs::window;
use crate::state::*;
use crate::theme::*;
use bm_core::*;
use eframe::egui::{self, RichText};
use bm_ofx::{cache_file as cache, folders, own_folder};

impl App {
    pub fn find_plugins(&mut self) {
        if self.scanning { return }
        let (known, left) = bm_ofx::quick(&cache(), &folders());
        self.plugins = known.clone();
        if left.is_empty() { return }
        self.scanning = true;
        self.pending += 1;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let v = bm_ofx::scan(&cache(), known, &left);
            let _ = tx.send(Msg::Do(Box::new(move |a: &mut App| {
                let n: usize = v.iter().flat_map(|f| f.scan.iter()).map(|s| s.plugins.len()).sum();
                a.plugins = v;
                a.scanning = false;
                a.engine.clear();
                if n > 0 && a.toast.is_none() { a.say(format!("{n} efek plugin OpenFX siap dipakai")) }
            })));
        });
    }
    pub fn plugin_errors(&mut self) {
        for (n, e) in bm_ofx::take_errors() {
            // Satu galat cukup diberitahukan sekali, bukan setiap frame.
            if self.plugin_said.get(&n) == Some(&e) { continue }
            self.err(format!("Plugin {n}: {e}"));
            self.plugin_said.insert(n, e);
        }
    }
    pub fn missing_plugins(&mut self) {
        if self.scanning { return }
        let v = bm_ofx::missing(&self.proj);
        if !v.is_empty() { self.err(format!("Plugin tidak terpasang, efeknya dilewati: {}", v.join(", "))) }
    }
    /// Pengguna menekan tombol atau mengganti pilihan; plugin boleh mengatur parameter lain.
    pub fn plugin_changed(&mut self, layer: u64, group: u64, key: &str) {
        let (p, e, tx, t, key) = (self.proj.clone(), self.engine.clone(), self.tx.clone(), self.time, key.to_string());
        let Some(cid) = self.comp else { return };
        self.pending += 1;
        std::thread::spawn(move || {
            let r = (|| -> Result<Vec<(String, Value)>, String> {
                let c = p.comp(cid).ok_or("komposisi tidak ada")?;
                let l = c.layer(layer).ok_or("layer tidak ada")?;
                let (i, g) = l.effects().enumerate().find(|(_, g)| g.uid == group).ok_or("efek tidak ada")?;
                let r = bm_render::Renderer::new(&p, &e.media, &e.content);
                let cx = bm_render::fx::Ctx { r: &r, comp: c, layer: l, t, size: p.layer_size(c, l), depth: 0, index: i };
                bm_ofx::changed(g, &r.params(c, l, g, t), &cx, &key)
            })();
            let _ = tx.send(Msg::Do(Box::new(move |a: &mut App| match r {
                Ok(v) if v.is_empty() => {}
                Ok(v) => a.edit_layers("Change Value", true, &[layer], |l| {
                    let lt = l.local(t);
                    if let Some(g) = l.root.find_group_mut(group) { for (k, v) in &v { if let Some(q) = g.prop_mut(k) { q.set(lt, v.clone()) } } }
                }),
                Err(e) => a.err(format!("Plugin: {e}")),
            })));
        });
    }
    pub fn plugin_dialog(&mut self, ctx: &egui::Context) -> bool {
        let (mut again, mut show) = (false, None);
        let mine = own_folder();
        let keep = window(ctx, "Manage Plugins", 560., |ui| {
            ui.label("Plugin OpenFX dijalankan di proses terpisah. Bila sebuah plugin rusak, aplikasi tetap terbuka dan efeknya dilewati.");
            ui.add_space(6.);
            egui::ScrollArea::vertical().max_height(320.).auto_shrink([false, true]).show(ui, |ui| {
                if self.plugins.is_empty() { ui.label(RichText::new(if self.scanning { "Sedang memindai..." } else { "Belum ada plugin OpenFX yang terpasang." }).color(MUTED)); }
                for f in &self.plugins {
                    let n = f.file.ancestors().find(|p| p.extension().is_some_and(|e| e == "bundle")).unwrap_or(&f.file).file_name().map_or(String::new(), |n| n.to_string_lossy().into());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(n).strong()).on_hover_text(f.file.display().to_string());
                        match &f.scan {
                            Ok(s) => { ui.label(RichText::new(format!("{} efek", s.plugins.len())).color(MINT)); }
                            Err(e) => { ui.label(RichText::new(format!("dilewati: {e}")).color(ROSE)); }
                        }
                    });
                    if let Ok(s) = &f.scan {
                        if !s.skipped.is_empty() {
                            egui::CollapsingHeader::new(RichText::new(format!("{} tidak bisa dipakai", s.skipped.len())).small().color(MUTED)).id_salt(&f.file).show(ui, |ui| for (n, e) in &s.skipped { ui.label(RichText::new(format!("{n}: {e}")).small().color(MUTED)); });
                        }
                    }
                }
            });
            ui.separator();
            ui.label(RichText::new("Folder yang dicari:").color(MUTED));
            for d in folders() { ui.label(RichText::new(d.display().to_string()).small().color(MUTED)); }
            ui.add_space(6.);
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.scanning, egui::Button::new("Rescan")).on_hover_text("Pindai ulang semua plugin, termasuk yang pernah gagal").clicked() { again = true }
                if ui.button("Open Plugin Folder").clicked() { show = Some(mine.clone()) }
            });
        });
        if again {
            bm_ofx::close_all();
            self.plugin_said.clear();
            let _ = std::fs::remove_file(cache());
            self.find_plugins();
        }
        if let Some(d) = show {
            match std::fs::create_dir_all(&d) { Ok(()) => reveal(&d), Err(e) => self.err(e.to_string()) }
        }
        keep
    }
}
