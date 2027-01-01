//! Plugin di antarmuka: paket bawaan, plugin buatan pengguna, dan OpenFX beserta jendela pengelolaannya.
use crate::dialogs::{primary, window};
use crate::state::*;
use crate::theme::*;
use bm_core::*;
use bm_core::plugin::{self, Effect, Pack};
use eframe::egui::{self, vec2, Align2, Color32, RichText, Sense, Ui};
use egui_phosphor::regular as ic;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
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
    /// Baca ulang plugin buatan pengguna. Dipanggil saat mulai dan tiap kali isinya berubah.
    pub fn load_mine(&mut self) {
        self.pm.mine = plugin::load(&own_folder());
        self.engine.clear();
        self.thumbs.forget("f:fx.my:");
        self.stale();
    }
    /// Pasang berkas yang dipilih atau diseret: paket `.bmplugin` atau plugin OpenFX.
    pub fn add_plugin(&mut self, f: &Path) {
        let ext = f.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
        let d = own_folder();
        if matches!(ext.as_str(), "aex" | "plugin" | "prm") { return self.err("Plugin After Effects (.aex) tidak bisa dipakai di Bernka Motion. Cari versi OpenFX dari pembuatnya, atau pakai paket yang setara di tab Included") }
        let r = std::fs::create_dir_all(&d).map_err(|e| e.to_string()).and_then(|_| {
            if ext == plugin::EXT {
                let p = plugin::read(f)?;
                let n = self.pack_file(&p.name).unwrap_or_else(|| crate::library::free_name(&d, &p.name, plugin::EXT));
                if f != n { write_atomic(&n, &self.joined(&n, p.clone()).to_json()).map_err(|e| e.to_string())? }
                return Ok((format!("{} terpasang: {} efek", p.name, p.effects.len()), true));
            }
            if ext != "ofx" { return Err("Berkas ini bukan plugin. Yang didukung: .bmplugin dan .ofx".into()) }
            // Plugin OpenFX di dalam folder .bundle membawa berkas pendukung, jadi foldernya disalin utuh.
            let from = f.ancestors().find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("bundle"))).unwrap_or(f);
            let to = d.join(from.file_name().ok_or("Nama berkas tidak sah")?);
            if from == to { return Ok(("Plugin sudah terpasang".into(), false)) }
            bm_ofx::close_all();
            copy_all(from, &to, 0).map_err(|e| format!("Plugin gagal disalin: {e}"))?;
            Ok(("Plugin OpenFX disalin, sedang diperiksa".into(), false))
        });
        match r {
            Ok((m, mine)) => { if mine { self.load_mine() } else { self.rescan() } self.pm.tab = Tab::Installed; self.dialog = Some(Dialog::Plugins); self.say(m) }
            Err(e) => self.err(e),
        }
    }
    fn rescan(&mut self) {
        bm_ofx::close_all();
        self.plugin_said.clear();
        let _ = std::fs::remove_file(cache());
        self.find_plugins();
    }
    fn pack_file(&self, name: &str) -> Option<PathBuf> {
        self.pm.mine.iter().find(|x| x.1.as_ref().is_ok_and(|p| p.name == name)).map(|x| x.0.clone())
    }
    /// Gabungkan paket baru dengan yang sudah ada di `f`: efek berpengenal sama diganti, sisanya tetap.
    fn joined(&self, f: &Path, new: Pack) -> Pack {
        let Some(mut p) = plugin::read(f).ok() else { return new };
        for e in new.effects { match p.effects.iter_mut().find(|x| x.id == e.id) { Some(x) => *x = e, None => p.effects.push(e) } }
        if !new.author.is_empty() { p.author = new.author }
        if !new.about.is_empty() { p.about = new.about }
        p
    }
    /// Buka tab Create untuk efek yang ada di layer.
    pub fn make_plugin(&mut self, group: Option<u64>) {
        let ids: Vec<u64> = self.sel.last().and_then(|l| self.layer(*l)).map_or(vec![], |l| l.effects().map(|g| g.uid).collect());
        self.pm.draft = Draft { off: ids.iter().copied().filter(|u| group.is_some_and(|g| g != *u)).collect(), author: self.pm.draft.author.clone(), ..Default::default() };
        self.pm.tab = Tab::Create;
        self.dialog = Some(Dialog::Plugins);
    }
    /// Uraikan efek buatan sendiri ke layer supaya bisa disunting lalu disimpan lagi.
    fn unpack(&mut self, pack: &Pack, e: &Effect) {
        let p = self.proj.clone();
        let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(*self.sel.last()?)?))) else { return self.err("Pilih layer tempat menguraikan efeknya dulu") };
        if l.root.child("effects").is_none() { return self.err("Pilih layer gambar, solid, shape, atau teks dulu") }
        let mut v = e.build(p.layer_size(c, l), &|_| None);
        v.iter_mut().for_each(|g| g.renew());
        let mut show = HashMap::new();
        for c in &e.controls { for t in &c.to { if let Some(u) = seek(&v, &t.at).and_then(|g| g.prop(&t.prop)) { show.insert(u.uid, c.label.clone()); } } }
        self.pm.draft = Draft { id: Some(e.id.clone()), name: e.name.clone(), pack: pack.name.clone(), author: pack.author.clone(), about: e.about.clone(), off: l.effects().map(|g| g.uid).collect(), show, err: None };
        self.pm.tab = Tab::Create;
        self.edit_layers("Unpack Plugin", false, &[l.id], |l| if let Some(g) = l.root.child_mut("effects") { g.items.extend(v.iter().cloned().map(Node::Group)) });
        self.say(format!("{} diuraikan ke layer. Atur di Effect Controls, lalu simpan lagi dari tab Create", e.name));
    }
    fn write_plugin(&mut self) {
        let p = self.proj.clone();
        let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(*self.sel.last()?)?))) else { return };
        let d = self.pm.draft.clone();
        let fx: Vec<Group> = l.effects().filter(|g| !d.off.contains(&g.uid) && allowed(&g.kind)).cloned().collect();
        // Urutan kendali mengikuti urutan pengaturan di efeknya.
        let mut order = vec![];
        fx.iter().for_each(|g| uids(g, &mut order));
        let show: Vec<(u64, String)> = order.into_iter().filter_map(|u| d.show.get(&u).map(|n| (u, n.clone()))).collect();
        let id = d.id.clone().unwrap_or_else(|| plugin::new_id(&d.name));
        let pack = d.pack.trim().to_string();
        let r = plugin::make(&id, &d.name, &d.about, p.layer_size(c, l), &fx, &show, l.local(self.time)).and_then(|e| {
            let dir = own_folder();
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let new = Pack { format: plugin::FORMAT, name: pack.clone(), author: d.author.trim().into(), about: String::new(), effects: vec![e] };
            // Pindah paket: hapus versi lama supaya pengenalnya tidak ganda.
            for (f, q) in &self.pm.mine { if let Ok(q) = q { if q.name != pack && q.effects.iter().any(|e| e.id == id) { drop_effect(f, q, &id)? } } }
            let f = self.pack_file(&pack).unwrap_or_else(|| crate::library::free_name(&dir, &pack, plugin::EXT));
            write_atomic(&f, &self.joined(&f, new).to_json()).map_err(|e| e.to_string())
        });
        match r {
            Ok(()) => {
                self.load_mine();
                self.pm.draft = Draft { id: Some(id), err: None, ..d.clone() };
                self.pm.tab = Tab::Installed;
                self.say(format!("Plugin {} tersimpan di menu Effect > {pack}", d.name.trim()));
            }
            Err(e) => self.pm.draft.err = Some(e),
        }
    }
    pub fn plugin_dialog(&mut self, ctx: &egui::Context) -> bool {
        let mut act = Act::None;
        let sc = ctx.screen_rect().size();
        let h = (sc.y - 190.).clamp(320., 600.);
        let mut keep = window(ctx, "Manage Plugins", (sc.x - 60.).min(940.), |ui| {
            ui.horizontal(|ui| {
                for (t, n) in [(Tab::Included, "Included"), (Tab::Installed, "Installed"), (Tab::Create, "Create")] { if ui.selectable_label(self.pm.tab == t, n).clicked() { self.pm.tab = t } }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(format!("{}  Add Plugin...", ic::PLUS)).on_hover_text("Pasang paket .bmplugin atau plugin OpenFX (.ofx)").clicked() { act = Act::Add }
                    if ui.button("Open Plugin Folder").clicked() { act = Act::Folder }
                });
            });
            ui.separator();
            ui.allocate_ui(vec2(ui.available_width(), h), |ui| {
                ui.set_min_height(h);
                match self.pm.tab { Tab::Included => self.included(ui, h, &mut act), Tab::Installed => self.installed(ui, h, &mut act), Tab::Create => self.create(ui, h, &mut act) }
            });
        });
        match act {
            Act::None => {}
            Act::Add => if let Some(f) = rfd::FileDialog::new().add_filter("Plugin", &[plugin::EXT, "ofx"]).pick_file() { self.add_plugin(&f) },
            Act::Folder => { let d = own_folder(); match std::fs::create_dir_all(&d) { Ok(()) => reveal(&d), Err(e) => self.err(e.to_string()) } }
            Act::Rescan => self.rescan(),
            Act::Apply(k) => { self.add_effect(&k, ctx); keep = false }
            Act::Customize(k) => {
                let old: HashSet<u64> = self.sel.last().and_then(|l| self.layer(*l)).map_or(HashSet::new(), |l| l.effects().map(|g| g.uid).collect());
                self.add_effect(&k, ctx);
                self.designer = None;
                let new = self.sel.last().and_then(|l| self.layer(*l)).and_then(|l| l.effects().map(|g| g.uid).find(|u| !old.contains(u)));
                if new.is_some() { self.make_plugin(new) }
            }
            Act::Edit(p, e) => self.unpack(&p, &e),
            Act::Save => self.write_plugin(),
            Act::Export(f, n) => if let Some(to) = rfd::FileDialog::new().set_file_name(format!("{n}.{}", plugin::EXT)).add_filter("Bernka Motion Plugin", &[plugin::EXT]).save_file() { match std::fs::copy(&f, &to) { Ok(_) => self.say("Paket plugin diekspor. Kirim berkas itu ke pengguna lain"), Err(e) => self.err(e.to_string()) } },
            Act::Drop(f, id) => {
                let r = match (&id, self.pm.mine.iter().find(|x| x.0 == f)) { (Some(id), Some((_, Ok(p)))) if p.effects.len() > 1 => drop_effect(&f, p, id), _ => std::fs::remove_file(&f).map_err(|e| e.to_string()) };
                match r { Ok(()) => { self.load_mine(); self.say("Plugin dihapus") } Err(e) => self.err(e) }
            }
        }
        keep || self.dialog.is_some()
    }
    fn included(&mut self, ui: &mut Ui, h: f32, act: &mut Act) {
        let cur = packs::all().find(|p| p.id == self.pm.pack).unwrap_or(&packs::PACKS[0]);
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(250., h), |ui| egui::ScrollArea::vertical().id_salt("pm_p").max_height(h).auto_shrink([false, false]).show(ui, |ui| ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.;
                for (i, p) in packs::all().enumerate() {
                    if i == 0 { ui.label(RichText::new("Paket utama").small().color(MUTED)); }
                    if i == packs::MAIN { ui.add_space(8.); ui.label(RichText::new("Paket lainnya").small().color(MUTED)); }
                    let on = !self.prefs.off_packs.iter().any(|o| o == p.id);
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width() - 6., 40.), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, p.name));
                    let sel = p.id == cur.id;
                    ui.painter().rect_filled(r, 4., if sel { EMBER_DIM } else if resp.hovered() { HOVER } else { Color32::TRANSPARENT });
                    let q = ui.painter_at(egui::Rect::from_min_max(r.min, r.max - vec2(36., 0.)));
                    let fg = if on { TEXT } else { MUTED };
                    if p.like.is_empty() { q.text(r.left_center() + vec2(10., 0.), Align2::LEFT_CENTER, p.name, sans(13.), fg); } else {
                        q.text(r.left_top() + vec2(10., 13.), Align2::LEFT_CENTER, p.name, sans(13.), fg);
                        q.text(r.left_top() + vec2(10., 28.), Align2::LEFT_CENTER, format!("seperti {}", p.like), sans(11.), MUTED);
                    }
                    if p.id != packs::BASIC.id {
                        let b = ui.interact(egui::Rect::from_min_size(r.right_top() - vec2(36., 0.), vec2(36., 40.)), resp.id.with("on"), Sense::click()).on_hover_text(if on { "Tampil di menu Effect. Klik untuk menyembunyikan" } else { "Tersembunyi dari menu Effect. Proyek yang memakainya tetap normal" });
                        ui.painter().text(b.rect.center(), Align2::CENTER_CENTER, if on { ic::TOGGLE_RIGHT } else { ic::TOGGLE_LEFT }, sans(20.), if on { EMBER } else { MUTED });
                        if b.clicked() { if on { self.prefs.off_packs.push(p.id.into()) } else { self.prefs.off_packs.retain(|o| o != p.id) } self.prefs.save(); continue }
                    }
                    if resp.clicked() { self.pm.pack = p.id.into(); self.pm.pick.clear() }
                }
            })));
            ui.separator();
            ui.vertical(|ui| {
                let v = packs::kinds(cur);
                let n: usize = v.iter().map(|k| gallery::of(k).count()).sum();
                ui.label(RichText::new(cur.name).size(17.).strong());
                ui.label(RichText::new(cur.about).color(MUTED));
                ui.label(RichText::new(if n > 0 { format!("{} efek, {n} preset bergambar", v.len()) } else { format!("{} efek", v.len()) }).small().color(MINT));
                if cur.id == "scene3d" { ui.label(RichText::new("Mulai dari Layer > New 3D Shape > 3D Scene. Efek di bawah ini untuk benda 3D.").small().color(MUTED)); }
                ui.add_space(4.);
                self.grid(ui, "pm_g", &v, h - 118., act);
            });
        });
    }
    /// Petak efek: klik memilih, klik dua kali memasang.
    fn grid(&mut self, ui: &mut Ui, id: &str, v: &[&'static str], h: f32, act: &mut Act) {
        egui::ScrollArea::vertical().id_salt((id, self.pm.pack.clone())).max_height(h).min_scrolled_height(h).auto_shrink([false, false]).show(ui, |ui| {
            let w = ((ui.available_width() - 34.) / 4.).floor();
            for row in v.chunks(4) { ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.;
                for k in row {
                    let n = group_spec(k).map_or(*k, |s| s.label);
                    let resp = crate::panels::fx_card(ui, &mut self.thumbs, w, k, n, self.pm.pick == *k);
                    if resp.clicked() { self.pm.pick = k.to_string() }
                    if resp.double_clicked() { *act = Act::Apply(k.to_string()) }
                }
            }); }
        });
        ui.separator();
        let ok = v.contains(&self.pm.pick.as_str());
        let layer = self.sel.last().and_then(|l| self.layer(*l)).is_some_and(|l| l.root.child("effects").is_some());
        ui.horizontal(|ui| {
            if ui.add_enabled(ok && layer, primary("Apply to Layer")).clicked() { *act = Act::Apply(self.pm.pick.clone()) }
            if ui.add_enabled(ok && layer && allowed(&self.pm.pick), egui::Button::new("Customize as My Plugin...")).on_hover_text("Pasang efek ini di layer, atur sesuka Anda, lalu simpan sebagai plugin sendiri").clicked() { *act = Act::Customize(self.pm.pick.clone()) }
            ui.label(RichText::new(if !layer { "Pilih layer dulu untuk memasang efek" } else if !ok { "Klik sebuah efek" } else { "" }).color(MUTED));
        });
    }
    fn installed(&mut self, ui: &mut Ui, h: f32, act: &mut Act) {
        egui::ScrollArea::vertical().id_salt("pm_i").max_height(h).auto_shrink([false, false]).show(ui, |ui| {
            ui.label(RichText::new("Bernka Motion plugins (.bmplugin)").strong());
            ui.label(RichText::new("Buatan Anda dan yang Anda terima. Isinya hanya pengaturan efek, tanpa kode program, jadi aman dipasang.").small().color(MUTED));
            ui.add_space(4.);
            if self.pm.mine.is_empty() {
                ui.label(RichText::new("Belum ada. Buat di tab Create, atau pasang berkas dengan Add Plugin.").color(MUTED));
                if ui.button("Create a Plugin").clicked() { self.make_plugin(None) }
            }
            for (f, p) in self.pm.mine.clone() {
                egui::Frame::none().fill(RAISED).rounding(5.).inner_margin(8.).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let p = match p {
                        Ok(p) => p,
                        Err(e) => {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(f.file_name().map_or(String::new(), |n| n.to_string_lossy().into())).strong());
                                ui.label(RichText::new(e).color(ROSE));
                                self.confirm(ui, act, &f, None);
                            });
                            return;
                        }
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&p.name).strong()).on_hover_text(f.display().to_string());
                        ui.label(RichText::new(format!("{} efek{}", p.effects.len(), if p.author.is_empty() { String::new() } else { format!(", oleh {}", p.author) })).color(MINT));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.confirm(ui, act, &f, None);
                            if ui.button("Export...").on_hover_text("Simpan sebagai satu berkas untuk dibagikan").clicked() { *act = Act::Export(f.clone(), p.name.clone()) }
                        });
                    });
                    if !p.about.is_empty() { ui.label(RichText::new(&p.about).small().color(MUTED)); }
                    for e in &p.effects {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(71., 40.), Sense::hover());
                            self.thumbs.paint(ui, &format!("f:{}", e.kind()), r, ui.rect_contains_pointer(r));
                            ui.vertical(|ui| {
                                ui.label(&e.name);
                                ui.label(RichText::new(if e.about.is_empty() { format!("{} efek di dalamnya, {} kendali", e.chain.len(), e.controls.len()) } else { e.about.clone() }).small().color(MUTED));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                self.confirm(ui, act, &f, Some(&e.id));
                                if ui.button("Edit").on_hover_text("Uraikan ke layer terpilih, atur, lalu simpan lagi").clicked() { *act = Act::Edit(p.clone(), e.clone()) }
                                if ui.button("Apply").clicked() { *act = Act::Apply(e.kind()) }
                            });
                        });
                    }
                });
                ui.add_space(4.);
            }
            ui.add_space(10.);
            ui.horizontal(|ui| {
                ui.label(RichText::new("OpenFX plugins (.ofx)").strong());
                if ui.add_enabled(!self.scanning, egui::Button::new("Rescan")).on_hover_text("Pindai ulang semua plugin, termasuk yang pernah gagal").clicked() { *act = Act::Rescan }
            });
            ui.label(RichText::new("Dijalankan di proses terpisah. Bila sebuah plugin rusak, aplikasi tetap terbuka dan efeknya dilewati. Pasang hanya dari sumber yang Anda percaya.").small().color(MUTED));
            ui.add_space(4.);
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
            ui.add_space(6.);
            egui::CollapsingHeader::new(RichText::new("Folder yang dicari").small().color(MUTED)).show(ui, |ui| for d in folders() { ui.label(RichText::new(d.display().to_string()).small().color(MUTED)); });
        });
    }
    /// Tombol hapus dua langkah.
    fn confirm(&mut self, ui: &mut Ui, act: &mut Act, f: &Path, id: Option<&String>) {
        let me = (f.to_path_buf(), id.cloned());
        if self.pm.sure.as_ref() == Some(&me) {
            if ui.button("Cancel").clicked() { self.pm.sure = None }
            if ui.add(egui::Button::new(RichText::new("Delete").color(BG)).fill(ROSE)).clicked() { self.pm.sure = None; *act = Act::Drop(me.0, me.1) }
        } else if crate::widgets::icon_button(ui, ic::TRASH, false, "Remove").clicked() { self.pm.sure = Some(me) }
    }
    fn create(&mut self, ui: &mut Ui, h: f32, act: &mut Act) {
        let p = self.proj.clone();
        let l = self.comp.and_then(|i| p.comp(i)).and_then(|c| c.layer(*self.sel.last()?)).filter(|l| l.root.child("effects").is_some());
        let fx: Vec<&Group> = l.map_or(vec![], |l| l.effects().collect());
        ui.horizontal_top(|ui| {
            ui.allocate_ui(vec2(ui.available_width() - 330., h), |ui| ui.vertical(|ui| {
                ui.label(RichText::new("1. Pilih efek dan kendalinya").strong());
                let Some(l) = l else {
                    ui.label(RichText::new("Plugin dibuat dari efek yang ada di sebuah layer. Pilih layer, pasang satu atau beberapa efek, atur sampai hasilnya pas, lalu kembali ke sini.").color(MUTED));
                    return;
                };
                ui.label(RichText::new(format!("Dari layer {}. Centang pengaturan yang boleh diubah pemakai, lalu beri nama yang mudah dimengerti. Nama yang sama menjadi satu kendali.", l.name)).small().color(MUTED));
                ui.horizontal(|ui| {
                    if ui.button(format!("{}  Pixel Formula", ic::PLUS)).on_hover_text("Tambah efek dengan rumus buatan sendiri").clicked() { let c = ui.ctx().clone(); self.add_effect("fx.formula", &c) }
                    if ui.button(format!("{}  From Included Packs", ic::PLUS)).clicked() { self.pm.tab = Tab::Included }
                });
                ui.add_space(4.);
                egui::ScrollArea::vertical().id_salt("pm_c").max_height(h - 92.).auto_shrink([false, false]).show(ui, |ui| {
                    if fx.is_empty() { ui.label(RichText::new("Layer ini belum punya efek.").color(MUTED)); }
                    for g in &fx {
                        let ok = allowed(&g.kind);
                        let mut on = ok && !self.pm.draft.off.contains(&g.uid);
                        ui.horizontal(|ui| {
                            if ui.add_enabled(ok, egui::Checkbox::without_text(&mut on)).changed() { if on { self.pm.draft.off.remove(&g.uid); } else { self.pm.draft.off.insert(g.uid); } }
                            ui.label(RichText::new(&g.name).strong().color(if on { TEXT } else { MUTED }));
                            if !ok { ui.label(RichText::new("terikat pada klip atau benda 3D, tidak bisa dijadikan plugin").small().color(MUTED)); }
                        });
                        if on { ui.indent(g.uid, |ui| self.pick_controls(ui, g)); }
                    }
                });
            }));
            ui.separator();
            ui.vertical(|ui| {
                ui.label(RichText::new("2. Beri identitas").strong());
                let d = &mut self.pm.draft;
                let wide = f32::INFINITY;
                for (n, t, hint) in [("Name", &mut d.name, "Misalnya: Cincin Neon"), ("Pack", &mut d.pack, "Kelompok di menu Effect"), ("Author", &mut d.author, "Nama Anda (opsional)")] { ui.label(n); ui.add(egui::TextEdit::singleline(t).hint_text(hint).desired_width(wide).char_limit(60)); }
                ui.label("Description");
                ui.add(egui::TextEdit::multiline(&mut d.about).hint_text("Satu kalimat tentang kegunaannya (opsional)").desired_rows(2).desired_width(wide).char_limit(300));
                ui.add_space(6.);
                let n = fx.iter().filter(|g| allowed(&g.kind) && !d.off.contains(&g.uid)).count();
                ui.label(RichText::new(format!("{n} efek dipilih")).small().color(MUTED));
                let ok = n > 0 && !d.name.trim().is_empty() && !d.pack.trim().is_empty();
                if let Some(e) = &d.err { ui.label(RichText::new(e).color(ROSE)); }
                if ui.add_enabled(ok, primary(if d.id.is_some() { "Save Changes" } else { "Create Plugin" })).clicked() { *act = Act::Save }
                if d.id.is_some() {
                    ui.label(RichText::new("Menyimpan akan memperbarui efek ini di semua proyek yang memakainya.").small().color(MUTED));
                    if ui.button("Save as New Instead").clicked() { d.id = None }
                }
                ui.add_space(10.);
                ui.label(RichText::new("Nilai yang sekarang terpasang di layer menjadi nilai awal plugin. Pengaturan yang tidak dicentang ikut tersimpan beserta keyframe-nya, tetapi tidak terlihat oleh pemakai.").small().color(MUTED));
            });
        });
    }
    fn pick_controls(&mut self, ui: &mut Ui, g: &Group) {
        for n in &g.items {
            match n {
                Node::Prop(q) if plugin::exposable(&g.kind, &q.key) => {
                    let def = bm_core::prop_spec(&g.kind, &q.key).map_or("", |s| s.label);
                    let mut on = self.pm.draft.show.contains_key(&q.uid);
                    let ink = if on { TEXT } else { MUTED };
                    ui.horizontal(|ui| {
                        if ui.checkbox(&mut on, RichText::new(def).color(ink)).changed() { if on { self.pm.draft.show.insert(q.uid, def.into()); } else { self.pm.draft.show.remove(&q.uid); } }
                        if let Some(t) = self.pm.draft.show.get_mut(&q.uid) { ui.add(egui::TextEdit::singleline(t).id(egui::Id::new(("pmc", q.uid))).desired_width(200.).char_limit(40).hint_text(def)); }
                    });
                }
                Node::Group(x) if g.kind == "fx.stack" || x.kind.starts_with("flare.") || x.kind.starts_with("paint.") || x.kind.starts_with("liq.") || x.kind.starts_with("part.") => { egui::CollapsingHeader::new(&x.name).id_salt(x.uid).show(ui, |ui| self.pick_controls(ui, x)); }
                _ => {}
            }
        }
    }
}
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tab {
    #[default]
    Included,
    Installed,
    Create,
}
#[derive(Clone)]
pub struct Draft {
    /// Terisi saat menyunting efek yang sudah ada.
    id: Option<String>,
    name: String,
    pack: String,
    author: String,
    about: String,
    off: HashSet<u64>,
    show: HashMap<u64, String>,
    err: Option<String>,
}
impl Default for Draft {
    fn default() -> Draft {
        Draft { id: None, name: String::new(), pack: "My Plugins".into(), author: String::new(), about: String::new(), off: HashSet::new(), show: HashMap::new(), err: None }
    }
}
/// Keadaan jendela Manage Plugins; tetap ada walau jendelanya ditutup.
#[derive(Default)]
pub struct Manager {
    pub tab: Tab,
    pack: String,
    pick: String,
    pub mine: Vec<(PathBuf, Result<Pack, String>)>,
    pub draft: Draft,
    sure: Option<(PathBuf, Option<String>)>,
}
enum Act {
    None,
    Add,
    Folder,
    Rescan,
    Save,
    Apply(String),
    Customize(String),
    Edit(Pack, Effect),
    Export(PathBuf, String),
    Drop(PathBuf, Option<String>),
}
fn allowed(k: &str) -> bool {
    plugin::usable(k) || k.starts_with(plugin::PREFIX)
}
fn uids(g: &Group, o: &mut Vec<u64>) {
    for n in &g.items { match n { Node::Prop(p) => o.push(p.uid), Node::Group(g) => uids(g, o) } }
}
fn seek<'a>(v: &'a [Group], at: &[usize]) -> Option<&'a Group> {
    let (i, r) = at.split_first()?;
    r.iter().try_fold(v.get(*i)?, |g, i| g.groups().nth(*i))
}
fn drop_effect(f: &Path, p: &Pack, id: &str) -> Result<(), String> {
    let mut q = p.clone();
    q.effects.retain(|e| e.id != id);
    if q.effects.is_empty() { std::fs::remove_file(f) } else { write_atomic(f, &q.to_json()) }.map_err(|e| e.to_string())
}
fn copy_all(a: &Path, b: &Path, deep: usize) -> std::io::Result<()> {
    if !a.is_dir() { return std::fs::copy(a, b).map(|_| ()) }
    if deep > 12 { return Ok(()) }
    std::fs::create_dir_all(b)?;
    for e in std::fs::read_dir(a)? {
        let e = e?;
        if e.file_type()?.is_symlink() { continue }
        copy_all(&e.path(), &b.join(e.file_name()), deep + 1)?;
    }
    Ok(())
}
