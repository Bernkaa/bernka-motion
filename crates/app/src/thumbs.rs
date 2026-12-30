//! Pratinjau kecil bergerak untuk template, preset, dan efek; dirender di latar belakang oleh mesin yang sama.
use bm_core::*;
use bm_render::{ContentCache, NoMedia, Renderer};
use eframe::egui;
use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};

pub const FRAMES: u32 = 20;
const FPS: f64 = 10.;
type Key = (String, u32);
pub struct Thumbs {
    tx: mpsc::Sender<Key>,
    done: Arc<Mutex<Vec<(Key, egui::ColorImage)>>>,
    tex: HashMap<Key, Option<egui::TextureHandle>>,
}
fn subject(text: &str, size: f64, s: [f64; 2]) -> Layer {
    let mut l = Layer::new("L", LayerKind::Text, 4., s);
    if let Some(g) = l.root.child_mut("text") {
        for (k, v) in [("text", Value::Text(text.into())), ("size", Value::Num(size)), ("fill", Value::Color([1., 0.68, 0.36, 1.]))] {
            if let Some(p) = g.prop_mut(k) { p.value = v }
        }
    }
    l.tr_mut("position").value = Value::V3([s[0] / 2., s[1] / 2. + size * 0.33, 0.]);
    l
}
fn build(id: &str) -> Option<(Project, u64, f64)> {
    let (kind, id) = id.split_once(':')?;
    let s = [320., 180.];
    let mut p = Project::default();
    let mut c = Comp::new(320, 180, 30., 4.);
    c.bg = [0.13, 0.14, 0.17];
    c.markers = (0..6).map(|i| Marker { t: 0.1 + i as f64 * 0.5, text: String::new() }).collect();
    let d3 = matches!(id, "fx.replicate" | "fx.deform" | "fx.environ" | "fx.ao" | "fx.part") || id.starts_with("d3_");
    let big = d3 || matches!(id, "fx.emitter" | "fx.flares") || ["pt_", "fl_"].iter().any(|k| id.starts_with(k));
    let still = match kind {
        // Ukuran parameternya untuk layar penuh, jadi contohnya dibuat di 1080p lalu dikecilkan.
        "p" | "f" if big => {
            let s = [1920., 1080.];
            c = Comp::new(1920, 1080, 30., 4.);
            c.bg = [0.08, 0.085, 0.11];
            let solid = || { let mut l = Layer::new("L", LayerKind::Solid, 4., s); if let Some(g) = l.root.child_mut("source") { if let Some(q) = g.prop_mut("size") { q.value = Value::V2(s) } if let Some(q) = g.prop_mut("color") { q.value = Value::Color([0.08, 0.085, 0.11, 1.]) } } l.tr_mut("anchor").value = Value::V3([960., 540., 0.]); l };
            let mut l = if d3 { let mut l = Layer::new("L", LayerKind::Mesh, 4., s); l.three_d = true; l.tr_mut("anchor").value = Value::V3([200., 200., 0.]); l.tr_mut("position").value = Value::V3([960., 540., if id == "fx.deform" || id == "fx.environ" || id == "d3_boom" || id == "d3_twist" { 0. } else { 2200. }]); l.tr_mut("orientation").value = Value::V3([-20., 30., 0.]); l } else { solid() };
            let mut env = solid();
            env.visible = false;
            if let Some(g) = env.root.child_mut("effects") { g.items.push(Node::Group(new_group("fx.four", s))) }
            if kind == "p" { ops::apply_preset(&mut l, id, 0., s); } else {
                let mut g = new_group(id, s);
                let set: &[(&str, f64)] = match id { "fx.deform" => &[("twist", 110.), ("taper", 35.)], "fx.part" => &[("rotation_y", 40.)], "fx.environ" => &[("layer", env.id as f64)], _ => &[] };
                for (k, v) in set { if let Some(q) = g.prop_mut(k) { q.value = Value::Num(*v) } }
                if let Some(e) = l.root.child_mut("effects") { e.items.push(Node::Group(g)) }
                if let Some(m) = l.root.child_mut("mesh").filter(|_| id == "fx.environ") { for (k, v) in [("shape", 0.), ("metal", 100.), ("rough", 8.)] { if let Some(q) = m.prop_mut(k) { q.value = Value::Num(v) } } if let Some(q) = m.prop_mut("color") { q.value = Value::Color([1.; 4]) } }
            }
            c.layers = vec![l, env];
            if id == "d3_boom" || id == "d3_twist" { 0.6 } else { 1.6 }
        }
        "t" => { c = templates::build(id, 1920, 1080, 30., None)?; 3.2 }
        "u" => {
            let q = crate::library::load_preset(std::path::Path::new(id)).ok()?;
            let mut l = if q.animators.is_empty() { subject("Aa", 92., s) } else { subject("Halo semua", 40., s) };
            l.tout = 4.;
            q.apply(&mut l, 0., s);
            c.layers.push(l);
            0.9
        }
        "p" => {
            let tx = id.starts_with("tx_");
            let mut l = if tx { subject("Halo semua", 40., s) } else { subject("Aa", 92., s) };
            // Animasi keluar harus selesai di dalam cuplikan.
            l.tout = 2.;
            ops::apply_preset(&mut l, id, 0., s);
            c.layers.push(l);
            if id.starts_with("look") || !tx { 0.9 } else { 0.75 }
        }
        _ => {
            // Efek 0.16 berukuran layar penuh, jadi contohnya dibuat di 1080p.
            let more = bm_core::extra::MORE.iter().any(|g| g.kind == id) || id.starts_with(bm_core::plugin::PREFIX);
            let (s, z) = if more { ([1920., 1080.], 6.) } else { (s, 1.) };
            if more { c = Comp::new(1920, 1080, 30., 4.); c.bg = [0.08, 0.085, 0.11] }
            let mid = Value::V3([s[0] / 2., s[1] / 2., 0.]);
            let mut b = Comp::new(s[0] as u32, s[1] as u32, 30., 4.);
            let mut bg = Layer::new("bg", LayerKind::Solid, 4., s);
            if let Some(q) = bg.root.child_mut("source").and_then(|g| g.prop_mut("size")) { q.value = Value::V2(s) }
            bg.tr_mut("anchor").value = mid.clone();
            if let Some(g) = bg.root.child_mut("effects") { g.items.push(Node::Group(new_group("fx.four", s))) }
            b.layers = vec![subject("Aa", 92. * z, s), bg];
            let n = p.add("b", ItemKind::Comp(b), None);
            let mut l = Layer::new("L", LayerKind::Item(n), 4., s);
            l.tr_mut("anchor").value = mid.clone();
            let mut e = new_group(id, s);
            if id == "fx.stack" { e.items.extend(studio::recipe(0, s)) }
            if more { if let Some((i, _)) = gallery::of(id).next() { let _ = gallery::load(&mut e, i, s); } }
            if let Some(q) = e.prop_mut("done").filter(|_| more) { q.set_key(0.9, Value::Num(0.)); q.set_key(2.9, Value::Num(100.)); }
            if let Some(g) = l.root.child_mut("effects") { g.items.push(Node::Group(e)) }
            c.layers.push(l);
            if more { 1.9 } else { 1. }
        }
    };
    let i = p.add("c", ItemKind::Comp(c), None);
    Some((p, i, still))
}
/// Pratinjau yang tersimpan di dalam berkas template, dipaskan ke bidang 16:9.
fn picture(f: &std::path::Path) -> Option<egui::ColorImage> {
    let (_, png) = bm_media::template::info(f).ok()?;
    let mut r = image::ImageReader::with_format(std::io::Cursor::new(png), image::ImageFormat::Png);
    let mut lim = image::Limits::default();
    lim.max_alloc = Some(256 << 20);
    r.limits(lim);
    let i = r.decode().ok()?.thumbnail(320, 180).to_rgba8();
    let mut o = image::RgbaImage::new(320, 180);
    image::imageops::overlay(&mut o, &i, (320 - i.width() as i64) / 2, (180 - i.height() as i64) / 2);
    Some(egui::ColorImage::from_rgba_unmultiplied([320, 180], &o))
}
impl Thumbs {
    pub fn start(ctx: egui::Context) -> Thumbs {
        let (tx, rx) = mpsc::channel::<Key>();
        let done: Arc<Mutex<Vec<_>>> = Arc::default();
        let out = done.clone();
        let _ = std::thread::Builder::new().name("pratinjau".into()).stack_size(16 << 20).spawn(move || {
            let mut last: Option<(String, Project, u64, f64)> = None;
            while let Ok(k) = rx.recv() {
                if let Some(f) = k.0.strip_prefix("m:") {
                    if let Some(i) = picture(std::path::Path::new(f)) { out.lock().unwrap().push((k, i)); ctx.request_repaint() }
                    continue;
                }
                if last.as_ref().is_none_or(|l| l.0 != k.0 || k.0.contains(bm_core::plugin::PREFIX)) {
                    last = build(&k.0).map(|(p, i, s)| (k.0.clone(), p, i, s));
                }
                let Some((_, p, i, still)) = &last else { continue };
                let t = if k.1 == u32::MAX { *still } else { k.1 as f64 / FPS };
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let c = ContentCache::default();
                    let w = p.comp(*i).map_or(320, |c| c.w);
                    Renderer::new(p, &NoMedia, &c).frame(*i, t, 160. / w as f32, true)
                }));
                if let Ok(b) = r {
                    out.lock().unwrap().push((k, egui::ColorImage::from_rgba_unmultiplied([b.w, b.h], &b.to_rgba8())));
                    ctx.request_repaint();
                }
            }
        });
        Thumbs { tx, done, tex: HashMap::new() }
    }
    /// Buang gambar yang isinya sudah berubah.
    pub fn forget(&mut self, prefix: &str) {
        self.tex.retain(|k, _| !k.0.starts_with(prefix));
    }
    fn get(&mut self, id: &str, f: u32) -> Option<egui::TextureId> {
        let k = (id.to_string(), f);
        match self.tex.get(&k) {
            Some(t) => t.as_ref().map(|t| t.id()),
            None => {
                self.tex.insert(k.clone(), None);
                let _ = self.tx.send(k);
                None
            }
        }
    }
    /// Gambar pratinjau di `r`; bergerak selama `play`.
    pub fn paint(&mut self, ui: &egui::Ui, id: &str, r: egui::Rect, play: bool) {
        for (k, i) in std::mem::take(&mut *self.done.lock().unwrap()) {
            let t = ui.ctx().load_texture(&k.0, i, egui::TextureOptions::LINEAR);
            self.tex.insert(k, Some(t));
        }
        // Batasi memori: mulai lagi dari kosong bila terlalu banyak.
        if self.tex.len() > 1200 {
            self.tex.clear();
        }
        ui.painter().rect_filled(r, 4., crate::theme::BG);
        let mut t = self.get(id, u32::MAX);
        if play {
            let f = (ui.input(|i| i.time) * FPS) as u32 % FRAMES;
            // Bila frame ini belum jadi, pakai frame terdekat sebelumnya.
            self.get(id, f);
            if let Some(x) = (0..FRAMES).find_map(|d| self.tex.get(&(id.to_string(), (f + FRAMES - d) % FRAMES)).and_then(|t| t.as_ref()).map(|t| t.id())) { t = Some(x) }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
        }
        if let Some(t) = t {
            ui.painter().image(t, r, egui::Rect::from_min_max(egui::pos2(0., 0.), egui::pos2(1., 1.)), egui::Color32::WHITE);
        }
    }
}
