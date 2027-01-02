//! Pustaka milik pengguna: preset dan template yang disimpan sendiri dan yang diterima dari orang lain.
use crate::state::*;
use bm_core::preset::{Parts, Preset, EXT};
use bm_core::*;
use bm_media::template::{self, Field, FieldKind, Meta};
use eframe::egui;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Library {
    pub presets: Vec<(PathBuf, String)>,
    pub templates: Vec<(PathBuf, String)>,
}
pub fn preset_dir() -> PathBuf {
    config_dir().join("Presets")
}
pub fn template_dir() -> PathBuf {
    config_dir().join("Templates")
}
/// Nama berkas aman di Windows; tidak pernah menimpa berkas yang ada.
pub fn free_name(dir: &Path, name: &str, ext: &str) -> PathBuf {
    let s: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(80).collect();
    let s = s.trim().trim_end_matches('.');
    let s = if s.is_empty() { "Tanpa Nama" } else { s };
    (1..).map(|i| dir.join(if i == 1 { format!("{s}.{ext}") } else { format!("{s} {i}.{ext}") })).find(|p| !p.exists()).unwrap_or_default()
}
pub fn load_preset(p: &Path) -> Result<Preset, String> {
    let m = std::fs::metadata(p).map_err(|e| e.to_string())?;
    if m.len() > 32 << 20 { return Err("Berkas preset terlalu besar".into()) }
    Preset::from_json(&std::fs::read_to_string(p).map_err(|e| e.to_string())?)
}
impl Library {
    pub fn load() -> Library {
        let mut l = Library::default();
        l.refresh();
        l
    }
    pub fn refresh(&mut self) {
        let list = |d: PathBuf, ext: &str| -> Vec<PathBuf> { std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))).collect() };
        let named = |d: PathBuf, ext: &str| { let mut v: Vec<(PathBuf, String)> = list(d, ext).into_iter().map(|p| { let n = p.file_stem().map_or(String::new(), |s| s.to_string_lossy().into()); (p, n) }).collect(); v.sort_by_key(|p| p.1.to_lowercase()); v };
        self.presets = named(preset_dir(), EXT);
        self.templates = named(template_dir(), template::EXT);
    }
}
pub const EXTS: &[&str] = &[EXT, template::EXT, bm_core::plugin::EXT, "ofx", "aex"];
pub fn is_library(p: &Path) -> bool {
    p.extension().is_some_and(|e| EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}
impl App {
    pub fn save_preset(&mut self, name: &str, what: Parts) {
        let (t, ids) = (self.time, self.sel.clone());
        let p = self.proj.clone();
        let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| ids.first().and_then(|i| c.layer(*i)).map(|l| (c, l))) else { return self.err("Pilih satu layer dulu") };
        let z = p.layer_size(c, l);
        self.store_at(l, name, t, z, what);
    }
    pub fn store_preset(&mut self, l: &Layer, name: &str, size: [f64; 2], what: Parts) {
        self.store_at(l, name, self.time, size, what)
    }
    fn store_at(&mut self, l: &Layer, name: &str, t: f64, size: [f64; 2], what: Parts) {
        let q = Preset::capture(l, name, t, size, what);
        let d = preset_dir();
        let f = free_name(&d, name, EXT);
        match std::fs::create_dir_all(&d).and_then(|_| write_atomic(&f, &q.to_json())) {
            Ok(()) => { self.lib.refresh(); self.say(format!("Preset {name} tersimpan di My Presets")) }
            Err(e) => self.err(format!("Preset gagal disimpan: {e}")),
        }
    }
    pub fn use_preset(&mut self, f: &Path) {
        let q = match load_preset(f) { Ok(q) => q, Err(e) => return self.err(e) };
        let (ids, t, p) = (self.sel.clone(), self.time, self.proj.clone());
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        if ids.is_empty() { return self.err("Pilih layer dulu") }
        let mut ok = false;
        self.edit_layers(&format!("Apply Preset {}", q.name), false, &ids, |l| { let s = c.layer(l.id).map_or([1920., 1080.], |x| p.layer_size(c, x)); ok |= q.apply(l, t, s) });
        if ok { self.say(format!("{} diterapkan", q.name)) } else { self.err("Preset ini tidak cocok untuk layer terpilih") }
    }
    /// Pasang berkas pustaka yang diseret atau diimpor.
    pub fn install(&mut self, f: &Path) {
        if f.extension().is_some_and(|e| [bm_core::plugin::EXT, "ofx", "aex"].iter().any(|x| e.eq_ignore_ascii_case(x))) { return self.add_plugin(f) }
        if f.extension().is_some_and(|e| e.eq_ignore_ascii_case(template::EXT)) {
            let d = template_dir();
            let r = template::info(f).and_then(|(m, _)| {
                std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
                if f.parent() == Some(&d) { return Ok(f.to_path_buf()) }
                let to = free_name(&d, &m.name, template::EXT);
                std::fs::copy(f, &to).map_err(|e| e.to_string())?;
                Ok(to)
            });
            return match r {
                Ok(f) => { self.lib.refresh(); self.open_pane(crate::dock::Pane::Library); self.open_template(&f) }
                Err(e) => self.err(e),
            };
        }
        let r = load_preset(f).and_then(|q| {
            let d = preset_dir();
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            // Berkas yang sudah berada di pustaka tidak digandakan.
            if f.parent() != Some(&d) { std::fs::copy(f, free_name(&d, &q.name, EXT)).map_err(|e| e.to_string())?; }
            Ok(q.name)
        });
        match r {
            Ok(n) => { self.lib.refresh(); self.open_pane(crate::dock::Pane::Library); self.say(format!("Preset {n} masuk ke My Presets")) }
            Err(e) => self.err(e),
        }
    }
    pub fn forget(&mut self, f: &Path) {
        if let Err(e) = std::fs::remove_file(f) { return self.err(format!("Tidak bisa dihapus: {e}")) }
        self.lib.refresh();
        self.say("Dihapus dari pustaka");
    }
    /// Tanyakan nama dan bagian yang boleh diganti sebelum komposisi disimpan sebagai template.
    pub fn ask_template(&mut self) {
        let Some(comp) = self.comp else { return };
        let name = self.proj.item(comp).map_or(String::new(), |i| i.name.clone());
        let fields = template::fields(&self.proj, comp).into_iter().map(|f| (f, true)).collect();
        self.dialog = Some(Dialog::SaveTemplate { comp, name, note: String::new(), fields });
    }
    pub fn save_template(&mut self, comp: u64, name: &str, note: &str, fields: Vec<Field>) {
        let (p, e, tx, t) = (self.proj.clone(), self.engine.clone(), self.tx.clone(), self.time);
        let (name, note, d) = (name.to_string(), note.to_string(), template_dir());
        let out = free_name(&d, &name, template::EXT);
        self.pending += 1;
        self.say("Menyimpan template beserta medianya...");
        std::thread::spawn(move || {
            let r = (|| -> Result<(), String> {
                std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
                let c = p.comp(comp).ok_or("Komposisi sudah tidak ada")?;
                // Pratinjau diambil dari frame yang sedang dilihat pengguna.
                let b = bm_render::Renderer::new(&p, &e.media, &e.content).frame(comp, t.clamp(0., c.dur), (640. / c.w.max(c.h) as f32).min(1.), true);
                let mut png = vec![];
                image::ImageEncoder::write_image(image::codecs::png::PngEncoder::new(&mut png), &b.to_rgba8(), b.w as u32, b.h as u32, image::ExtendedColorType::Rgba8).map_err(|e| e.to_string())?;
                template::pack(&p, comp, &name, &note, fields, &png, &out)
            })();
            let _ = tx.send(Msg::Do(Box::new(move |a: &mut App| match r {
                Ok(()) => { a.lib.refresh(); a.open_pane(crate::dock::Pane::Library); a.search.clear(); a.say(format!("Template {name} tersimpan di My Templates. Klik kanan > Show in Folder untuk membagikan berkasnya.")) }
                Err(e) => a.err(format!("Template gagal disimpan: {e}")),
            })));
        });
    }
    pub fn open_template(&mut self, f: &Path) {
        match template::info(f) {
            Ok((mut meta, _)) => {
                meta.fields.iter_mut().filter(|f| f.kind == FieldKind::Media).for_each(|f| f.value = MEDIA.into());
                let have = bm_render::text::font_names();
                let missing = meta.fonts.iter().filter(|f| !have.iter().any(|h| h.eq_ignore_ascii_case(f))).cloned().collect();
                let fit = self.cur().is_some_and(|c| (c.w, c.h) != (meta.w, meta.h));
                self.dialog = Some(Dialog::UseTemplate { file: f.into(), meta, fit, missing });
            }
            Err(e) => self.err(e),
        }
    }
    /// Bongkar template, isi bidangnya, lalu gabungkan ke proyek yang terbuka.
    pub fn place_template(&mut self, f: &Path, fields: &[Field], fit: bool) {
        let size = self.cur().filter(|_| fit).map(|c| (c.w, c.h));
        let (f, fields, tx) = (f.to_path_buf(), fields.to_vec(), self.tx.clone());
        self.pending += 1;
        self.say("Menyiapkan template...");
        std::thread::spawn(move || {
            let r = (|| -> Result<(Project, Meta), String> {
                let (mut p, m) = template::load(&f, &template::media_dir(&config_dir().join("Template Media"), &f))?;
                // Nomor bidang di berkas sudah dipetakan ulang; urutannya tetap.
                let v: Vec<Field> = m.fields.iter().zip(&fields).map(|(n, o)| Field { value: if n.kind == FieldKind::Media && o.value == MEDIA { n.value.clone() } else { o.value.clone() }, ..n.clone() }).collect();
                template::fill(&mut p, &v)?;
                Ok((p, m))
            })();
            let _ = tx.send(Msg::Do(Box::new(move |a: &mut App| match r {
                Ok((mut p, m)) => {
                    let mut root = m.root;
                    if let Some((w, h)) = size.filter(|s| *s != (m.w, m.h)) {
                        let q = p.clone();
                        let b: std::collections::HashMap<u64, [f64; 4]> = q.comps().flat_map(|(_, _, c)| c.layers.iter().map(move |l| (c, l))).filter_map(|(c, l)| Some((l.id, a.rest_bounds(&q, c, l)?))).collect();
                        if let Some(n) = bm_core::reformat::reformat(&mut p, root, w, h, &m.name, &|l| b.get(&l.id).copied()) { root = n }
                    }
                    let keep = bm_render::dependencies(&p, root);
                    a.edit(&format!("Template {}", m.name), false, |d| d.items.extend(p.items.into_iter().filter(|i| keep.contains(&i.id))));
                    a.open_comp(root);
                    a.say(format!("{} siap disunting", m.name));
                }
                Err(e) => a.err(e),
            })));
        });
    }
    pub fn template_dialogs(&mut self, ctx: &egui::Context, d: &mut Dialog, enter: bool) -> bool {
        use crate::dialogs::{primary, window};
        use crate::theme::*;
        let wide = |ui: &mut egui::Ui, s: &mut String| ui.add(egui::TextEdit::singleline(s).desired_width(f32::INFINITY));
        let mut ok = false;
        match d {
            Dialog::SaveTemplate { comp, name, note, fields } => {
                let keep = window(ctx, "Save as Template", 420., |ui| {
                    ui.label("Template Name");
                    wide(ui, name);
                    ui.add_space(4.);
                    ui.label("Description");
                    wide(ui, note);
                    ui.add_space(8.);
                    if fields.is_empty() { ui.label(egui::RichText::new("Komposisi ini tidak punya teks atau media yang bisa diganti.").color(MUTED)); } else {
                        ui.label("Bagian yang ditawarkan untuk diganti saat template dipakai:");
                        egui::ScrollArea::vertical().max_height(240.).show(ui, |ui| for (f, on) in fields.iter_mut() {
                            let k = if f.kind == FieldKind::Text { "Teks" } else { "Media" };
                            let v: String = f.value.rsplit(['/', '\\']).next().unwrap_or("").chars().take(40).collect();
                            ui.horizontal(|ui| {
                                ui.checkbox(on, "");
                                ui.add_enabled(*on, egui::TextEdit::singleline(&mut f.label).desired_width(150.));
                                ui.label(egui::RichText::new(format!("{k}: {}", v.replace('\n', " "))).color(MUTED));
                            });
                        });
                    }
                    ui.add_space(8.);
                    ok = ui.add_enabled(!name.trim().is_empty(), primary("Save Template")).clicked() || enter && !name.trim().is_empty();
                });
                if ok { self.save_template(*comp, name.trim(), note.trim(), fields.iter().filter(|f| f.1).map(|f| f.0.clone()).collect()) }
                keep && !ok
            }
            Dialog::UseTemplate { file, meta, fit, missing } => {
                let cur = self.cur().map(|c| (c.w, c.h)).filter(|s| *s != (meta.w, meta.h));
                let keep = window(ctx, &meta.name.clone(), 420., |ui| {
                    if !meta.note.is_empty() { ui.label(&meta.note); }
                    ui.label(egui::RichText::new(format!("{} x {}, {} fps, {:.1} detik", meta.w, meta.h, (meta.fps * 1000.).round() / 1000., meta.dur)).color(MUTED));
                    ui.add_space(6.);
                    egui::ScrollArea::vertical().max_height(320.).show(ui, |ui| for f in &mut meta.fields {
                        ui.label(&f.label);
                        match f.kind {
                            FieldKind::Text => { let n = f.value.lines().count().clamp(1, 4); ui.add(egui::TextEdit::multiline(&mut f.value).desired_rows(n).desired_width(f32::INFINITY)); }
                            FieldKind::Media => { ui.horizontal(|ui| {
                                if ui.button("Replace...").clicked() { if let Some(p) = rfd::FileDialog::new().add_filter("Media", &[bm_media::IMAGE_EXT, bm_media::VIDEO_EXT, bm_media::AUDIO_EXT].concat()).pick_file() { f.value = p.display().to_string() } }
                                let n = if f.value == MEDIA { "Bawaan template".into() } else { Path::new(&f.value).file_name().map_or(String::new(), |n| n.to_string_lossy().to_string()) };
                                ui.label(egui::RichText::new(n).color(MUTED));
                            }); }
                        }
                        ui.add_space(4.);
                    });
                    if let Some((w, h)) = cur { ui.checkbox(fit, format!("Sesuaikan ke ukuran komposisi yang terbuka ({w} x {h})")); }
                    if !missing.is_empty() { ui.label(egui::RichText::new(format!("Font tidak ada di komputer ini, akan diganti font bawaan: {}", missing.join(", "))).color(EMBER)); }
                    ui.add_space(8.);
                    ok = ui.add(primary("Use Template")).clicked();
                });
                if ok { self.place_template(file, &meta.fields, *fit) }
                keep && !ok
            }
            _ => false,
        }
    }
}
/// Penanda bidang media yang tidak diganti.
pub const MEDIA: &str = "";
