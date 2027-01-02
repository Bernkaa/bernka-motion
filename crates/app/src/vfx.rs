//! Antarmuka Seleksi Kuas, Boneka, Pelacak Bidang, dan Pelacak Kamera 3D.
use crate::cmds::Cmd;
use crate::state::*;
use crate::theme::*;
use crate::viewer::Plane as Map;
use bm_core::data::Data;
use bm_core::eval::{camera_view, Params};
use bm_core::*;
use bm_render::{puppet, vfx};
use bm_vision::planar::{inside, Motion};
use eframe::egui::{self, pos2, Align2, Color32, Pos2, Rect, RichText, Shape, Stroke, Ui};
use egui_phosphor::regular as ic;
use glam::{DMat3, DVec2, DVec3};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Arc;

/// Pekerjaan panjang yang sedang berjalan; hanya satu pada satu waktu.
pub struct Task {
    pub name: &'static str,
    pub done: Arc<AtomicUsize>,
    pub total: Arc<AtomicUsize>,
    pub cancel: Arc<AtomicBool>,
}
type Outline = Vec<Vec<[f64; 2]>>;
pub struct FxUi {
    /// Radius kuas dalam piksel komposisi.
    pub brush: f32,
    pub minus: bool,
    /// Kuas Roto sedang menyapukan Refine Edge.
    pub hair: bool,
    /// Roto Brush memilih benda dengan kotak, bukan coretan.
    pub object: bool,
    /// Jenis pin baru: urutannya sama dengan properti Pin Type.
    pub pin: u8,
    pub mesh_on: bool,
    pub pts: Vec<usize>,
    pub rec: Option<(std::time::Instant, f64)>,
    outline: Option<((u64, i64), Arc<Outline>)>,
    mesh: Option<((u64, i64, u64), Option<Arc<puppet::Mesh>>)>,
    pub insert: u64,
    /// Coretan yang dibuat selagi coretan sebelumnya masih dihitung.
    next: Vec<(bool, Vec<[f64; 2]>)>,
}
impl Default for FxUi {
    fn default() -> Self {
        FxUi { brush: 24., minus: false, hair: false, object: false, pin: 0, mesh_on: true, pts: vec![], rec: None, outline: None, mesh: None, insert: 0, next: vec![] }
    }
}
const PICK: &str = "Roto Brush";
pub const SURFACE: [&str; 4] = ["tl", "tr", "br", "bl"];
pub const MOTIONS: [(Motion, &str); 4] = [(Motion::Perspective, "Perspective"), (Motion::Affine, "Position, Scale, Rotation & Skew"), (Motion::Similarity, "Position, Scale & Rotation"), (Motion::Translate, "Position")];

fn data_of(g: &Group) -> Option<&bm_core::data::Blob> {
    g.prop("data")?.value.data()
}
impl App {
    /// Jalankan pekerjaan berat di latar; hasilnya diterapkan di thread GUI.
    pub fn work<T: Send + 'static>(&mut self, name: &'static str, f: impl FnOnce(&Project, &crate::engine::Engine, bm_vision::Tick) -> Result<T, String> + Send + 'static, then: impl FnOnce(&mut App, T) + Send + 'static) {
        if self.task.is_some() { return self.err("Tunggu pekerjaan yang sedang berjalan selesai, atau batalkan dulu") }
        self.playing = false;
        let t = Task { name, done: Arc::default(), total: Arc::new(AtomicUsize::new(1)), cancel: Arc::default() };
        let (d, n, c) = (t.done.clone(), t.total.clone(), t.cancel.clone());
        let (p, e, tx) = (self.proj.clone(), self.engine.clone(), self.tx.clone());
        self.task = Some(t);
        self.pending += 1;
        let _ = std::thread::Builder::new().name("vfx".into()).stack_size(32 << 20).spawn(move || {
            let tick = |a: usize, b: usize| { d.store(a, Relaxed); n.store(b.max(1), Relaxed); !c.load(Relaxed) };
            // Galat tak terduga tidak boleh meninggalkan penanda "sedang bekerja" selamanya.
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&p, &e, &tick))).unwrap_or_else(|_| Err("Pekerjaan ini berhenti karena galat tak terduga. Proyek tetap aman.".into()));
            let _ = tx.send(Msg::Do(Box::new(move |a: &mut App| {
                a.task = None;
                match r { Ok(v) => then(a, v), Err(e) if e == "Dibatalkan" => a.say("Dibatalkan"), Err(e) => a.err(e) }
            })));
        });
    }
    pub fn one(&self) -> Option<&Layer> {
        match self.sel[..] { [i] => self.layer(i), _ => None }
    }
    /// Efek jenis `kind` pada layer: yang sedang terpilih lebih dulu, lalu yang pertama.
    fn fx_on<'a>(&self, l: &'a Layer, kind: &str) -> Option<&'a Group> {
        l.effects().find(|g| g.kind == kind && Some(g.uid) == self.group).or_else(|| l.effects().find(|g| g.kind == kind && g.groups().any(|p| Some(p.uid) == self.group))).or_else(|| l.effects().find(|g| g.kind == kind))
    }
    /// Pasang efek bila belum ada; kembalikan uid-nya.
    pub fn ensure_fx(&mut self, lid: u64, kind: &str) -> Option<u64> {
        if let Some(g) = self.layer(lid).and_then(|l| self.fx_on(l, kind)) { return Some(g.uid) }
        let c = self.cur()?;
        let g = new_group(kind, self.proj.layer_size(c, c.layer(lid)?));
        let u = g.uid;
        let first = kind == "fx.roto";
        self.edit_layers("Add Effect", false, &[lid], |l| if let Some(e) = l.root.child_mut("effects") {
            // Seleksi bekerja pada gambar asli, jadi dipasang sebelum efek lain.
            if first { e.items.insert(0, Node::Group(g.clone())) } else { e.items.push(Node::Group(g.clone())) }
        });
        Some(u)
    }
    fn set_fx(&mut self, label: &str, comp: u64, lid: u64, fx: u64, v: Vec<(&'static str, Value)>) {
        self.edit(label, false, |p| {
            let Some(g) = p.comp_mut(comp).and_then(|c| c.layer_mut(lid)).and_then(|l| l.root.find_group_mut(fx)) else { return };
            for (k, v) in v { if let Some(p) = g.prop_mut(k) { p.keys.clear(); p.value = v } }
        });
    }
    fn is_clip(l: &Layer) -> bool {
        matches!(l.kind, LayerKind::Item(_))
    }

    // ---------- Seleksi Kuas ----------
    pub fn start_roto(&mut self) {
        match self.one().filter(|l| !l.lock).map(Self::is_clip) {
            Some(true) => { self.set_tool(Tool::Roto); self.open_pane(crate::dock::Pane::Effects); self.say("Coret bagian dalam objek. Tahan Alt untuk membuang bagian yang ikut terpilih.") }
            _ => self.err("Pilih satu layer video atau gambar dulu"),
        }
    }
    pub fn roto_paint(&mut self, add: bool, pts: &[[f64; 2]]) {
        let (Some(cid), Some(l)) = (self.comp, self.one().filter(|l| Self::is_clip(l) && !l.lock)) else { return self.err("Pilih satu layer video atau gambar dulu") };
        let lid = l.id;
        let p = self.proj.clone();
        let Some(c) = p.comp(cid) else { return };
        let t = self.time;
        let map = Map::new(&p, c, l, t);
        let r = self.fxui.brush as f64;
        let dabs: Vec<[f32; 3]> = pts.iter().filter_map(|q| { let a = map.inv(*q)?; let b = map.inv([q[0] + r, q[1]])?; Some([a[0] as f32, a[1] as f32, (b[0] - a[0]).hypot(b[1] - a[1]) as f32]) }).collect();
        if dabs.is_empty() { return }
        let old = self.fx_on(l, "fx.roto").and_then(data_of).and_then(|b| b.roto()).cloned();
        if self.fxui.hair {
            let (Some(mut r), Some(fx)) = (old, self.fx_on(l, "fx.roto").map(|g| g.uid)) else { return self.err("Pilih objeknya dulu dengan Foreground, lalu sapukan Refine Edge di tepi rambut atau bulu") };
            let k = bm_render::Renderer::new(&p, &self.engine.media, &self.engine.content).source_frame(c, l, t);
            // Frame ini mulai dari sapuan yang sedang berlaku supaya tidak ada yang hilang.
            let base = r.refine.range(..=k).next_back().filter(|x| *x.0 == k).map(|x| x.1.clone()).unwrap_or_default();
            if !add && base.is_empty() { return self.say("Belum ada sapuan Refine Edge di frame ini") }
            let list = r.refine.entry(k).or_insert(base);
            list.push((add, dabs));
            self.group = Some(fx);
            return self.set_fx("Refine Edge Stroke", cid, lid, fx, vec![("data", vfx::blob(Data::Roto(r)))]);
        }
        if self.task.as_ref().is_some_and(|t| t.name == PICK) { return self.fxui.next.push((add, pts.to_vec())) }
        if !add && old.is_none() { return self.err("Coret objeknya dulu, baru kurangi bagian yang tidak perlu") }
        let Some(fx) = self.ensure_fx(lid, "fx.roto") else { return };
        self.group = Some(fx);
        self.work(PICK, move |p, e, _| {
            let src = vfx::Source::new(p, cid, lid, fx).ok_or("Layer tidak ditemukan")?;
            let c = p.comp(cid).ok_or("Komposisi tidak ditemukan")?;
            let k = bm_render::Renderer::new(p, &e.media, &e.content).source_frame(c, c.layer(lid).ok_or("Layer tidak ditemukan")?, t);
            vfx::roto_stroke(&src, &e.media, &e.content, old.as_ref(), k, add, &dabs)
        }, move |a, r| {
            let empty = r.frames.values().all(|s| !s.bytes().any(|b| b != b'A') || r.w * r.h == 0);
            a.set_fx("Roto Brush Stroke", cid, lid, fx, vec![("data", vfx::blob(Data::Roto(r)))]);
            if empty { a.err("Tidak ada yang terpilih. Coret lebih panjang di dalam objek.") }
            if !a.fxui.next.is_empty() { let (add, pts) = a.fxui.next.remove(0); a.roto_paint(add, &pts) }
        });
    }
    /// Pilih objek utama di frame ini dengan model pengenal.
    pub fn roto_subject(&mut self) {
        let (Some(cid), Some(l)) = (self.comp, self.one().filter(|l| Self::is_clip(l) && !l.lock)) else { return self.err("Pilih satu layer video atau gambar dulu") };
        if self.task.is_some() { return }
        let (lid, t) = (l.id, self.time);
        let old = self.fx_on(l, "fx.roto").and_then(data_of).and_then(|b| b.roto()).cloned();
        let Some(fx) = self.ensure_fx(lid, "fx.roto") else { return };
        self.group = Some(fx);
        self.set_tool(Tool::Roto);
        self.open_pane(crate::dock::Pane::Effects);
        self.work("Selecting Subject", move |p, e, _| {
            let src = vfx::Source::new(p, cid, lid, fx).ok_or("Layer tidak ditemukan")?;
            let c = p.comp(cid).ok_or("Komposisi tidak ditemukan")?;
            let k = bm_render::Renderer::new(p, &e.media, &e.content).source_frame(c, c.layer(lid).ok_or("Layer tidak ditemukan")?, t);
            vfx::roto_subject(&src, &e.media, &e.content, old.as_ref(), k)
        }, move |a, r| {
            a.set_fx("Select Subject", cid, lid, fx, vec![("data", vfx::blob(Data::Roto(r)))]);
            a.say("Objek utama terpilih. Rapikan dengan coretan bila perlu, lalu klik Propagate.");
        });
    }
    /// Pilih benda di dalam kotak dari `a` ke `b` (piksel komposisi).
    pub fn roto_object(&mut self, add: bool, a: [f64; 2], b: [f64; 2]) {
        let (Some(cid), Some(l)) = (self.comp, self.one().filter(|l| Self::is_clip(l) && !l.lock)) else { return self.err("Pilih satu layer video atau gambar dulu") };
        if self.task.is_some() { return }
        let (lid, t, p) = (l.id, self.time, self.proj.clone());
        let Some(c) = p.comp(cid) else { return };
        let map = Map::new(&p, c, l, t);
        let q: Vec<[f64; 2]> = [a, [b[0], a[1]], b, [a[0], b[1]]].iter().filter_map(|q| map.inv(*q)).collect();
        if q.len() < 4 { return }
        let r = q.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |r, q| [r[0].min(q[0]), r[1].min(q[1]), r[2].max(q[0]), r[3].max(q[1])]).map(|v| v as f32);
        let old = self.fx_on(l, "fx.roto").and_then(data_of).and_then(|b| b.roto()).cloned();
        if !add && old.is_none() { return self.err("Pilih bendanya dulu, baru kurangi bagian yang tidak perlu") }
        let Some(fx) = self.ensure_fx(lid, "fx.roto") else { return };
        self.group = Some(fx);
        self.open_pane(crate::dock::Pane::Effects);
        self.work("Selecting Object", move |p, e, _| {
            let src = vfx::Source::new(p, cid, lid, fx).ok_or("Layer tidak ditemukan")?;
            let c = p.comp(cid).ok_or("Komposisi tidak ditemukan")?;
            let k = bm_render::Renderer::new(p, &e.media, &e.content).source_frame(c, c.layer(lid).ok_or("Layer tidak ditemukan")?, t);
            vfx::roto_box(&src, &e.media, &e.content, old.as_ref(), k, add, r)
        }, move |a, r| {
            a.set_fx("Select Object", cid, lid, fx, vec![("data", vfx::blob(Data::Roto(r)))]);
            a.say("Benda terpilih. Kurung benda lain untuk menambahnya, atau klik Propagate.");
        });
    }
    /// (efek, jumlah frame yang belum diproses) untuk layer terpilih.
    fn roto_left(&self) -> Option<(u64, u64, usize)> {
        let (c, l) = (self.cur()?, self.one()?);
        let g = self.fx_on(l, "fx.roto")?;
        let r = data_of(g)?.roto()?;
        let s = bm_render::Renderer::new(&self.proj, &bm_render::NoMedia, &self.engine.content).source_span(c, l);
        Some((l.id, g.uid, vfx::roto_missing(r, s)))
    }
    pub fn roto_spread(&mut self) {
        let Some(cid) = self.comp else { return };
        let Some((lid, fx, n)) = self.roto_left() else { return self.err("Pilih layer yang sudah dicoret dengan Roto Brush Tool") };
        if n == 0 { return self.say("Seluruh klip sudah terproses") }
        self.work("Propagating Roto Brush", move |p, e, tick| {
            let src = vfx::Source::new(p, cid, lid, fx).ok_or("Layer tidak ditemukan")?;
            let c = p.comp(cid).ok_or("Komposisi tidak ditemukan")?;
            let l = c.layer(lid).ok_or("Layer tidak ditemukan")?;
            let span = bm_render::Renderer::new(p, &e.media, &e.content).source_span(c, l);
            let old = l.root.find_group(fx).and_then(data_of).and_then(|b| b.roto()).ok_or("Coret objeknya dulu")?;
            Ok((vfx::roto_spread(&src, &e.media, &e.content, old, span, tick)?, span))
        }, move |a, (r, span)| {
            // Hasil sebagian tetap disimpan saat dibatalkan.
            let left = vfx::roto_missing(&r, span);
            a.set_fx("Propagate Roto Brush", cid, lid, fx, vec![("data", vfx::blob(Data::Roto(r)))]);
            if left == 0 { a.say("Selesai. Putar klipnya; bila ada frame yang meleset, coret di sana lalu Propagate lagi.") } else { a.err(format!("{left} frame belum terproses. Yang sudah jadi tetap disimpan.")) }
        });
    }

    // ---------- Pelacak Bidang ----------
    /// Mask acuan pada layer terpilih: yang aktif, atau yang terakhir.
    fn plane_mask(&self) -> Option<(u64, u64, BPath)> {
        let l = self.one().filter(|l| Self::is_clip(l) && !l.lock)?;
        let v: Vec<&Group> = l.masks().filter(|m| m.prop("path").and_then(|p| p.at(l.local(self.time)).path().map(|b| b.pts.len() > 2)).unwrap_or(false)).collect();
        let m = v.iter().find(|m| Some(m.uid) == self.group).or(v.last())?;
        Some((l.id, m.uid, m.prop("path")?.at(l.local(self.time)).path()?.clone()))
    }
    pub fn ask_plane(&mut self) {
        if !self.one().is_some_and(Self::is_clip) { return self.err("Pilih satu layer video dulu") }
        if self.plane_mask().is_none() {
            self.set_tool(Tool::Pen);
            return self.say("Klik empat sudut permukaan datar (layar, papan, dinding), tutup di titik pertama, lalu jalankan Animation > Track Mask lagi.");
        }
        self.dialog = Some(Dialog::Planar { motion: 0 });
    }
    /// `direct`: hasilnya langsung menjadi keyframe Mask Path.
    pub fn track_plane(&mut self, motion: usize, direct: bool) {
        let (Some(cid), Some((lid, mask, path))) = (self.comp, self.plane_mask()) else { return };
        let had = self.layer(lid).is_some_and(|l| l.effects().any(|g| g.kind == "fx.planar"));
        let Some(fx) = self.ensure_fx(lid, "fx.planar") else { return };
        let (t, poly) = (self.time, BPath { closed: true, ..path.clone() }.flatten(8));
        let quad = corners_of(&path);
        self.work("Analyzing Mask", move |p, e, tick| {
            let src = vfx::Source::new(p, cid, lid, fx).ok_or("Layer tidak ditemukan")?;
            let c = p.comp(cid).ok_or("Komposisi tidak ditemukan")?;
            let l = c.layer(lid).ok_or("Layer tidak ditemukan")?;
            let r = bm_render::Renderer::new(p, &e.media, &e.content);
            vfx::track_plane(&src, &e.media, &e.content, &poly, r.source_frame(c, l, t), r.source_span(c, l), MOTIONS[motion].0, tick)
        }, move |a, (d, lost)| {
            let n = d.h.len();
            let mut v = vec![("data", vfx::blob(Data::Plane(d)))];
            v.extend(SURFACE.iter().zip(quad).map(|(k, q)| (*k, Value::V2(q))));
            a.set_fx("Track Mask", cid, lid, fx, v);
            if direct {
                a.plane_mask_keys(lid, fx, mask);
                if !had { a.edit_layers("Track Mask", false, &[lid], |l| if let Some(e) = l.root.child_mut("effects") { e.items.retain(|n| !matches!(n, Node::Group(g) if g.uid == fx)) }) }
                a.sel = vec![lid];
                a.group = Some(mask);
                if let Some(k) = lost { a.say(format!("Mask mengikuti sampai frame {}. Setelah itu objeknya hilang atau tertutup.", k + 1)) }
                return;
            }
            // Mask hanya penanda daerah; dimatikan supaya gambarnya tidak terpotong.
            a.edit_layers("Track Mask", true, &[lid], |l| if let Some(p) = l.root.find_group_mut(mask).and_then(|g| g.prop_mut("mode")) { p.value = Value::Num(4.) });
            a.sel = vec![lid];
            a.group = Some(fx);
            a.open_pane(crate::dock::Pane::Effects);
            a.set_tool(Tool::Select);
            a.dialog = Some(Dialog::PlanarUse { layer: lid, fx, mask, info: match lost { None => format!("{n} frame terlacak."), Some(k) => format!("{n} frame terlacak. Pelacakan berhenti di frame {} karena permukaannya hilang atau tertutup.", k + 1) } });
        });
    }
    /// Homografi permukaan pada waktu komposisi `t`.
    fn plane_at(&self, c: &Comp, l: &Layer, g: &Group, t: f64) -> Option<DMat3> {
        let k = bm_render::Renderer::new(&self.proj, &bm_render::NoMedia, &self.engine.content).source_frame(c, l, t);
        Some(vfx::mat(&data_of(g)?.plane()?.at(k)?))
    }
    fn surface(&self, p: &Project, c: &Comp, l: &Layer, g: &Group, t: f64) -> Option<[[f64; 2]; 4]> {
        let h = self.plane_at(c, l, g, t)?;
        let q = Params { proj: p, comp: c, layer: l, group: g, t };
        Some(SURFACE.map(|k| bm_vision::planar::ap(&h, DVec2::from_array(q.v2(k))).to_array()))
    }
    pub fn plane_insert(&mut self, lid: u64, fx: u64, src: u64) {
        let Some(cid) = self.comp else { return };
        self.edit("Insert Layer", false, |p| {
            let Some(c) = p.comp_mut(cid) else { return };
            if let Some(l) = c.layer_mut(src) { l.visible = false }
            if let Some(g) = c.layer_mut(lid).and_then(|l| l.root.find_group_mut(fx)) {
                for (k, v) in [("mode", 1.), ("layer", src as f64)] { if let Some(p) = g.prop_mut(k) { p.value = Value::Num(v) } }
            }
        });
        self.say("Layer ditempel. Seret keempat sudutnya di viewer bila perlu dirapikan.");
    }
    pub fn plane_stabilize(&mut self, lid: u64, fx: u64) {
        if let Some(c) = self.comp { self.set_fx("Stabilize", c, lid, fx, vec![("mode", Value::Num(2.))]) }
        self.say("Permukaan sekarang diam. Naikkan Stabilize Zoom untuk menutup tepi yang kosong.");
    }
    /// Keyframe path mask mengikuti permukaan.
    pub fn plane_mask_keys(&mut self, lid: u64, fx: u64, mask: u64) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        let Some((l, g, m)) = c.layer(lid).and_then(|l| Some((l, l.root.find_group(fx)?, l.root.find_group(mask)?))) else { return };
        let Some(d) = data_of(g).and_then(|b| b.plane()) else { return };
        // Mask dibaca pada frame acuan, saat homografinya identitas.
        let f0 = (0..c.frames()).find(|f| self.plane_at(c, l, g, c.time_of(*f)).is_some_and(|h| (h - DMat3::IDENTITY).to_cols_array().iter().all(|v| v.abs() < 1e-9))).unwrap_or(0);
        let Some(Value::Path(b)) = m.prop("path").map(|p| p.at(l.local(c.time_of(f0)))) else { return };
        let _ = d;
        let keys: Vec<(f64, BPath)> = (0..c.frames()).map(|f| c.time_of(f)).filter(|t| l.active(*t)).filter_map(|t| {
            let h = self.plane_at(c, l, g, t)?;
            let ap = |q: [f64; 2]| bm_vision::planar::ap(&h, DVec2::from_array(q)).to_array();
            Some((l.local(t), BPath { closed: b.closed, pts: b.pts.iter().map(|k| { let q = ap(k.p); let e = |o: [f64; 2]| { let z = ap([k.p[0] + o[0], k.p[1] + o[1]]); [z[0] - q[0], z[1] - q[1]] }; BPt { p: q, i: e(k.i), o: e(k.o) } }).collect() }))
        }).collect();
        let n = keys.len();
        self.edit_layers("Apply Track to Mask", false, &[lid], |l| if let Some(g) = l.root.find_group_mut(mask) {
            if let Some(q) = g.prop_mut("mode").filter(|q| q.value.num() == 4.) { q.value = Value::Num(0.) }
            if let Some(q) = g.prop_mut("path") { q.keys = keys.iter().map(|(t, b)| Key::new(*t, Value::Path(b.clone()))).collect() }
        });
        self.say(format!("Mask mengikuti permukaan di {n} frame"));
    }
    /// Keyframe Corner Pin pada layer lain.
    pub fn plane_corner_pin(&mut self, lid: u64, fx: u64, dst: u64) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        let Some((l, g, d)) = c.layer(lid).and_then(|l| Some((l, l.root.find_group(fx)?, c.layer(dst)?))) else { return };
        let size = p.layer_size(c, d);
        let off = if matches!(d.kind, LayerKind::Shape | LayerKind::Text) { size.map(|v| v / 2.) } else { [0.; 2] };
        let mut pin = new_group("fx.corner", size);
        let mut n = 0;
        for t in (0..c.frames()).map(|f| c.time_of(f)).filter(|t| l.active(*t) && d.active(*t)) {
            let Some(q) = self.surface(&p, c, l, g, t) else { continue };
            let (a, b) = (Map::new(&p, c, l, t), Map::new(&p, c, d, t));
            let v: Vec<[f64; 2]> = q.iter().filter_map(|q| b.inv(a.fwd(*q)?)).collect();
            if v.len() < 4 { continue }
            for (k, v) in SURFACE.iter().zip(v) { if let Some(p) = pin.prop_mut(k) { p.set_key(d.local(t), Value::V2([v[0] + off[0], v[1] + off[1]])); } }
            n += 1;
        }
        if n == 0 { return self.err("Layer itu tidak tampil bersamaan dengan bagian yang terlacak") }
        self.edit_layers("Create Corner Pin", false, &[dst], |l| if let Some(e) = l.root.child_mut("effects") { e.items.push(Node::Group(pin.clone())) });
        self.sel = vec![dst];
        self.say(format!("Corner Pin dibuat dengan {n} keyframe per sudut"));
    }
    /// Seret sudut permukaan; posisi disimpan pada frame acuan.
    pub fn drag_surface(&mut self, lid: u64, fx: u64, i: usize, q: [f64; 2]) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|x| p.comp(x)) else { return };
        let Some((l, g)) = c.layer(lid).and_then(|l| Some((l, l.root.find_group(fx)?))) else { return };
        let (Some(h), Some(x), Some(pr)) = (self.plane_at(c, l, g, self.time), Map::new(&p, c, l, self.time).inv(q), g.prop(SURFACE[i])) else { return };
        let v = bm_vision::planar::ap(&h.inverse(), DVec2::from_array(x));
        self.set_prop(lid, pr.uid, Value::V2(v.to_array()));
    }

    // ---------- Pelacak Kamera ----------
    pub fn ask_camera(&mut self) {
        match self.one().map(|l| l.is_visual() && !l.three_d) {
            Some(true) => self.dialog = Some(Dialog::CamTrack { auto: true, fov: 60. }),
            Some(false) => self.err("Pilih layer video biasa (bukan layer 3D, kamera, atau cahaya)"),
            None => self.err("Pilih satu layer video dulu"),
        }
    }
    pub fn track_camera(&mut self, fov: Option<f64>) {
        let (Some(cid), Some(lid)) = (self.comp, self.one().map(|l| l.id)) else { return };
        let focal = fov.map(|f| 0.5 / (f.to_radians() / 2.).tan());
        self.work("Analyzing in Background", move |p, e, tick| vfx::track_camera(p, &e.media, &e.content, cid, lid, focal, tick), move |a, (d, cam)| {
            let (n, rms, tripod, id) = (d.points.len(), d.rms, d.tripod, cam.id);
            a.edit("Track Camera", false, |p| {
                let Some(c) = p.comp_mut(cid) else { return };
                let s = [c.w as f64, c.h as f64];
                let Some(l) = c.layer_mut(lid) else { return };
                let Some(e) = l.root.child_mut("effects") else { return };
                // Hasil lama diganti, termasuk layer kameranya.
                let old = e.groups().find(|g| g.kind == "fx.camtrack").and_then(|g| Some(data_of(g)?.cam()?.layer));
                e.items.retain(|n| !matches!(n, Node::Group(g) if g.kind == "fx.camtrack"));
                e.items.push(Node::Group(new_group("fx.camtrack", s).with("data", vfx::blob(Data::Cam(d)))));
                if let Some(o) = old { c.layers.retain(|l| l.id != o) }
                c.layers.insert(0, cam);
            });
            let _ = id;
            a.sel = vec![lid];
            a.fxui.pts.clear();
            a.set_tool(Tool::Points);
            a.say(if tripod { format!("Kamera hanya berputar di tempat (tripod). {n} titik siap dipakai, tetapi kedalamannya tidak diketahui.") } else { format!("{n} titik 3D ditemukan, rata-rata meleset {rms:.1} piksel. Klik titik di permukaan, lalu tambahkan layer di sana.") });
        });
    }
    /// Layer sumber dan data titik yang sedang dipakai alat Titik 3D.
    fn cam_data<'a>(&self, c: &'a Comp) -> Option<&'a bm_core::data::Cam> {
        let f = |l: &'a Layer| l.effects().find(|g| g.kind == "fx.camtrack").and_then(data_of).and_then(|b| b.cam());
        self.sel.iter().filter_map(|i| c.layer(*i)).find_map(f).or_else(|| c.layers.iter().find_map(f))
    }
    fn cam_seen(&self, p: &Project, c: &Comp) -> Vec<(usize, [f64; 2], f64)> {
        let Some(d) = self.cam_data(c) else { return vec![] };
        let f = c.frame_of(self.time) as u32;
        let v = camera_view(p, c, self.time);
        d.points.iter().enumerate().filter(|(_, q)| q.a <= f && q.b >= f).filter_map(|(i, q)| { let x = DVec3::from_array(q.x); Some((i, v.project(x)?, v.view.transform_point3(x).z)) }).collect()
    }
    pub fn pick_points(&mut self, a: [f64; 2], b: Option<[f64; 2]>, add: bool) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|x| p.comp(x)) else { return };
        let v = self.cam_seen(&p, c);
        if v.is_empty() { return self.err("Tidak ada titik terlacak di frame ini. Jalankan Animation > Track Camera.") }
        let mut hit: Vec<usize> = match b {
            Some(b) => v.iter().filter(|q| q.1[0] >= a[0].min(b[0]) && q.1[0] <= a[0].max(b[0]) && q.1[1] >= a[1].min(b[1]) && q.1[1] <= a[1].max(b[1])).map(|q| q.0).collect(),
            None => {
                let d = |q: &(usize, [f64; 2], f64)| (q.1[0] - a[0]).hypot(q.1[1] - a[1]);
                let lim = 30. / self.view.zoom as f64;
                let Some(n) = v.iter().filter(|q| d(q) < lim).min_by(|x, y| d(x).total_cmp(&d(y))) else { if !add { self.fxui.pts.clear() } return };
                let mut h = vec![n.0];
                if let Some(d) = self.cam_data(c).filter(|_| !add) {
                    // Klik tunggal memilih juga tetangga 3D terdekat supaya kemiringan bidangnya langsung terbaca.
                    let x = DVec3::from_array(d.points[n.0].x);
                    let mut o: Vec<(f64, usize)> = v.iter().filter(|q| q.0 != n.0).map(|q| ((DVec3::from_array(d.points[q.0].x) - x).length(), q.0)).collect();
                    o.sort_by(|a, b| a.0.total_cmp(&b.0));
                    h.extend(o.into_iter().take(5).map(|q| q.1));
                }
                h
            }
        };
        if add { for h in std::mem::take(&mut hit) { if let Some(i) = self.fxui.pts.iter().position(|x| *x == h) { if b.is_none() { self.fxui.pts.remove(i); } } else { self.fxui.pts.push(h) } } } else { self.fxui.pts = hit }
    }
    /// Bidang dari titik terpilih: posisi, orientasi, skala.
    fn spot(&self, p: &Project, c: &Comp) -> Option<([f64; 3], [f64; 3], f64)> {
        let d = self.cam_data(c)?;
        let v: Vec<DVec3> = self.fxui.pts.iter().filter_map(|i| d.points.get(*i)).map(|q| DVec3::from_array(q.x)).collect();
        let cam = camera_view(p, c, self.time);
        vfx::plane_from(if d.tripod { &v[..v.len().min(2)] } else { &v }, cam.view, cam.zoom)
    }
    pub fn add_at_points(&mut self, kind: Option<LayerKind>, existing: u64) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|x| p.comp(x)) else { return };
        let Some((pos, ori, k)) = self.spot(&p, c) else { return self.err("Klik beberapa titik di permukaan yang sama dulu") };
        let s = self.size();
        let put = |l: &mut Layer, f: f64| {
            l.three_d = true;
            for (n, v) in [("position", Value::V3(pos)), ("orientation", Value::V3(ori)), ("scale", Value::V3([k * f; 3]))] { let q = l.tr_mut(n); q.keys.clear(); q.value = v }
            for n in ["rotation", "rotation_x", "rotation_y"] { let q = l.tr_mut(n); q.keys.clear(); q.value = Value::Num(0.) }
        };
        let Some(kind) = kind else {
            self.edit_layers("Attach to Target", false, &[existing], |l| put(l, 0.5));
            self.sel = vec![existing];
            self.set_tool(Tool::Select);
            return self.say("Layer ditaruh di permukaan itu dan mengikuti gerak kamera");
        };
        let mut l = Layer::new(match kind { LayerKind::Text => "3D Text", LayerKind::Solid => "Track Solid", _ => "Track Null" }, kind.clone(), c.dur, s);
        put(&mut l, if kind == LayerKind::Null { 1. } else { 0.6 });
        match kind {
            LayerKind::Solid => {
                let z = [s[0] * 0.3, s[0] * 0.3];
                l.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
                if let Some(g) = l.root.child_mut("source") { for (k, v) in [("size", Value::V2(z)), ("color", Value::Color([1., 0.54, 0.3, 1.]))] { if let Some(p) = g.prop_mut(k) { p.value = v } } }
            }
            LayerKind::Null => l.tr_mut("anchor").value = Value::V3([50., 50., 0.]),
            _ => {}
        }
        // Layer 3D baru berada di atas videonya.
        self.sel.clear();
        self.add_layer(l);
        self.set_tool(Tool::Select);
        if kind == LayerKind::Text { self.open_pane(crate::dock::Pane::Props); self.focus_text = true }
    }

    // ---------- Boneka ----------
    pub fn start_puppet(&mut self) {
        match self.one().filter(|l| !l.lock).map(|l| l.is_visual() && !l.adjustment) {
            Some(true) => { self.set_tool(Tool::Puppet); self.say("Klik untuk menaruh pin di sendi, lalu seret pin untuk menggerakkannya. Geser playhead dulu untuk membuat animasi.") }
            _ => self.err("Pilih satu layer gambar, shape, atau teks dulu"),
        }
    }
    fn mesh(&mut self, c: &Comp, l: &Layer, g: &Group) -> Option<Arc<puppet::Mesh>> {
        let key = (self.rev, c.frame_of(self.time), g.uid);
        if let Some((k, m)) = &self.fxui.mesh { if *k == key { return m.clone() } }
        let p = self.proj.clone();
        let r = bm_render::Renderer::new(&p, &self.engine.media, &self.engine.content);
        let i = l.effects().position(|e| e.uid == g.uid)?;
        let q = Params { proj: &p, comp: c, layer: l, group: g, t: self.time };
        let m = r.layer_content(c, l, self.time, 0.5, 0, Some(i)).and_then(|b| puppet::solve(&b, &pins(&q), q.f("density"), q.f("expand"))).map(Arc::new);
        self.fxui.mesh = Some((key, m.clone()));
        m
    }
    pub fn add_pin(&mut self, q: [f64; 2]) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|x| p.comp(x)) else { return };
        let Some(l) = self.sel.first().and_then(|i| c.layer(*i)).filter(|l| l.is_visual() && !l.lock && !l.adjustment) else { return self.err("Pilih satu layer gambar, shape, atau teks dulu") };
        let Some(x) = Map::new(&p, c, l, self.time).inv(q) else { return };
        let (lid, t) = (l.id, l.local(self.time));
        // Titik yang diklik dipetakan balik ke bentuk semula lewat jaring.
        let g = self.fx_on(l, "fx.puppet").cloned();
        let rest = match &g { Some(g) if g.groups().any(|p| p.kind == "pin") => match self.mesh(c, l, g).and_then(|m| unbend(&m, x)) { Some(r) => r, None => return self.err("Pin harus ditaruh di atas gambarnya") }, _ => x };
        let Some(fx) = self.ensure_fx(lid, "fx.puppet") else { return };
        let kind = self.fxui.pin;
        let mut n = new_group("pin", [1.; 2]).with("rest", Value::V2(rest)).with("position", Value::V2(x)).with("type", Value::Num(kind as f64));
        let k = g.map_or(0, |g| g.groups().count()) + 1;
        n.name = format!("{} {k}", ["Puppet Pin", "Starch Pin", "Bend Pin", "Advanced Pin"][kind.min(3) as usize]);
        if matches!(kind, 0 | 3) { if let Some(p) = n.prop_mut("position") { p.set_key(t, Value::V2(x)); } }
        if kind >= 2 { for (k, v) in [("rotation", 0.), ("scale", 100.)] { if let Some(p) = n.prop_mut(k) { p.set_key(t, Value::Num(v)); } } }
        let u = n.uid;
        self.edit_layers("New Pin", false, &[lid], |l| if let Some(g) = l.root.find_group_mut(fx) { g.items.push(Node::Group(n.clone())) });
        self.group = Some(u);
        self.tl.open.insert(lid);
    }
    /// Pin di bawah kursor.
    pub fn pin_at(&self, p: &Project, c: &Comp, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2) -> Option<(u64, u64, u64)> {
        let l = self.one().filter(|l| !l.lock)?;
        let map = Map::new(p, c, l, self.time);
        l.effects().filter(|g| g.kind == "fx.puppet" && g.enabled).flat_map(|g| g.groups()).filter_map(|g| {
            let q = g.prop("position")?;
            let d = to(map.fwd(self.pin_spot(p, c, l, g)).filter(|_| g.kind == "pin")?).distance(m);
            (d < 11.).then_some((d, (l.id, g.uid, q.uid)))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1)
    }
    /// Letak pin yang tampak, dalam koordinat layer.
    fn pin_spot(&self, p: &Project, c: &Comp, l: &Layer, g: &Group) -> [f64; 2] {
        let q = Params { proj: p, comp: c, layer: l, group: g, t: self.time };
        match q.i("type") {
            1 => q.v2("rest"),
            2 => { let r = q.v2("rest"); self.fxui.mesh.as_ref().and_then(|m| m.1.clone()).and_then(|m| { let k = (0..m.rest.len()).min_by(|a, b| { let d = |i: usize| (m.rest[i][0] - r[0] as f32).hypot(m.rest[i][1] - r[1] as f32); d(*a).total_cmp(&d(*b)) })?; Some([r[0] + (m.pos[k][0] - m.rest[k][0]) as f64, r[1] + (m.pos[k][1] - m.rest[k][1]) as f64]) }).unwrap_or(r) }
            _ => q.v2("position"),
        }
    }
    /// Pegangan putar (lingkaran) dan skala (kotak) milik pin Bend dan Advanced: (layer, pin, pusat, skala?).
    pub fn pin_ring(&self, p: &Project, c: &Comp, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2) -> Option<(u64, u64, [f64; 2], bool)> {
        let l = self.one().filter(|l| !l.lock)?;
        let map = Map::new(p, c, l, self.time);
        l.effects().filter(|g| g.kind == "fx.puppet" && g.enabled).flat_map(|g| g.groups()).filter(|g| g.kind == "pin").find_map(|g| {
            let q = Params { proj: p, comp: c, layer: l, group: g, t: self.time };
            if q.i("type") < 2 { return None }
            let z = map.fwd(self.pin_spot(p, c, l, g))?;
            let o = to(z);
            if (o + egui::Vec2::angled(q.f("rotation").to_radians()) * RING).distance(m) < 9. { return Some((l.id, g.uid, z, true)) }
            ((o.distance(m) - RING).abs() < 6.).then_some((l.id, g.uid, z, false))
        })
    }
    pub fn turn_pin(&mut self, lid: u64, pin: u64, key: &'static str, v: f64) {
        let now = self.time;
        self.edit_comp(if key == "scale" { "Scale Pin" } else { "Rotate Pin" }, true, |c| if let Some(l) = c.layer_mut(lid) {
            let t = l.local(now);
            if let Some(p) = l.root.find_group_mut(pin).and_then(|g| g.prop_mut(key)) { p.set(t, Value::Num(v)) }
        });
    }
    pub fn drag_pin(&mut self, lid: u64, pin: u64, prop: u64, q: [f64; 2]) {
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|x| p.comp(x)) else { return };
        let mut from = None;
        if let Some((s, t0)) = self.fxui.rec {
            // Rekam: playhead berjalan sesuai waktu nyata selama pin diseret.
            let old = self.time;
            self.set_time((t0 + s.elapsed().as_secs_f64()).min(c.dur - 1. / c.fps));
            from = Some(old);
        }
        let Some((l, g)) = c.layer(lid).and_then(|l| Some((l, l.root.find_group(pin)?))) else { return };
        let Some(x) = Map::new(&p, c, l, self.time).inv(q) else { return };
        let (a, t) = (from.map(|f| l.local(f)), l.local(self.time));
        let stiff = g.prop("type").is_some_and(|p| matches!(p.value.num() as i32, 1 | 2));
        self.edit_comp("Move Pin", true, |c| if let Some(l) = c.layer_mut(lid) {
            if stiff { if let Some(r) = l.root.find_group_mut(pin).and_then(|g| g.prop_mut("rest")) { r.value = Value::V2(x) } return }
            if let Some(p) = l.root.find_prop_mut(prop) {
                if let Some(a) = a { p.keys.retain(|k| k.t <= a + 1e-6 || k.t > t + 1e-6) }
                p.set(t, Value::V2(x));
            }
        });
    }

    // ---------- Gambar di viewer ----------
    fn outline(&mut self, c: &Comp, l: &Layer, g: &Group) -> Option<Arc<Outline>> {
        let b = data_of(g)?;
        let r = b.roto()?;
        let k = bm_render::Renderer::new(&self.proj, &bm_render::NoMedia, &self.engine.content).source_frame(c, l, self.time);
        if let Some((q, o)) = &self.fxui.outline { if *q == (b.stamp, k) { return Some(o.clone()) } }
        let s = self.proj.layer_size(c, l)[0] / r.w as f64;
        let m = bm_vision::roto::Mask::decode(r.w, r.h, r.at(k)?.1);
        let o = Arc::new(chain(&m.outline()).into_iter().map(|v| v.into_iter().map(|q| [q[0] as f64 * s, q[1] as f64 * s]).collect()).collect());
        self.fxui.outline = Some(((b.stamp, k), Arc::clone(&o)));
        Some(o)
    }
    pub fn vfx_overlay(&mut self, pt: &egui::Painter, p: &Project, c: &Comp, to: &dyn Fn([f64; 2]) -> Pos2) {
        if let Some(l) = self.sel.first().and_then(|i| c.layer(*i)) {
            let map = Map::new(p, c, l, self.time);
            if self.tool == Tool::Roto {
                if let Some(o) = self.fx_on(l, "fx.roto").and_then(|g| self.outline(c, l, g)) {
                    for v in o.iter() {
                        let v: Vec<Pos2> = v.iter().filter_map(|q| map.fwd(*q)).map(to).collect();
                        pt.add(crate::widgets::polyline(v.clone(), false, Stroke::new(3f32, Color32::from_black_alpha(140))));
                        pt.add(crate::widgets::polyline(v, false, Stroke::new(1.5f32, MINT)));
                    }
                }
            }
            if let Some(g) = l.effects().find(|g| g.kind == "fx.planar" && Some(g.uid) == self.group) {
                if let Some(q) = self.surface(p, c, l, g, self.time) {
                    let q: Vec<Pos2> = q.iter().filter_map(|q| map.fwd(*q)).map(to).collect();
                    if q.len() == 4 {
                        pt.add(Shape::closed_line(q.clone(), Stroke::new(1.5f32, EMBER)));
                        // Kisi memperlihatkan perspektif yang terbaca.
                        let s = [pos2(0., 0.), pos2(1., 0.), pos2(1., 1.), pos2(0., 1.)];
                        if let Some(h) = bm_vision::planar::fit(Motion::Perspective, &(0..4).map(|i| (DVec2::new(s[i].x as f64, s[i].y as f64), DVec2::new(q[i].x as f64, q[i].y as f64), 1.)).collect::<Vec<_>>()) {
                            let f = |x: f64, y: f64| { let v = bm_vision::planar::ap(&h, DVec2::new(x, y)); pos2(v.x as f32, v.y as f32) };
                            for i in 1..4 { let k = i as f64 / 4.; for (a, b) in [(f(k, 0.), f(k, 1.)), (f(0., k), f(1., k))] { pt.line_segment([a, b], Stroke::new(1f32, EMBER.gamma_multiply(0.45))); } }
                        }
                        for a in q { pt.circle(a, 6., BG, Stroke::new(2f32, EMBER)); }
                    }
                }
            }
            if self.tool == Tool::Puppet {
                if let Some(g) = self.fx_on(l, "fx.puppet").filter(|g| g.enabled) {
                    let m = self.mesh(c, l, g);
                    if self.fxui.mesh_on {
                        if let Some(m) = m {
                            let v: Vec<Pos2> = m.pos.iter().map(|q| to(map.fwd([q[0] as f64, q[1] as f64]).unwrap_or([-1e5; 2]))).collect();
                            for t in &m.tris { pt.add(Shape::closed_line(t.map(|i| v[i as usize]).to_vec(), Stroke::new(1f32, MINT.gamma_multiply(0.35)))); }
                        }
                    }
                    for n in g.groups().filter(|n| n.kind == "pin") {
                        let q = Params { proj: p, comp: c, layer: l, group: n, t: self.time };
                        let stiff = q.i("type") == 1;
                        let Some(o) = map.fwd(self.pin_spot(p, c, l, n)).map(to) else { continue };
                        let on = self.group == Some(n.uid);
                        if stiff { if let Some(e) = map.fwd([q.v2("rest")[0] + q.n("radius"), q.v2("rest")[1]]).map(to) { pt.circle(o, o.distance(e), ROSE.gamma_multiply(0.12), Stroke::new(1f32, ROSE.gamma_multiply(0.6))); } }
                        pt.circle(o, 6., if on { TEXT } else { [EMBER, ROSE, MINT, SKY][q.i("type").min(3)] }, Stroke::new(2f32, BG));
                        if q.i("type") >= 2 {
                            let col = if on { TEXT } else { MUTED };
                            pt.circle_stroke(o, RING, Stroke::new(3f32, Color32::from_black_alpha(120)));
                            pt.circle_stroke(o, RING, Stroke::new(1.5f32, col));
                            pt.rect(Rect::from_center_size(o + egui::Vec2::angled(q.f("rotation").to_radians()) * RING, egui::vec2(8., 8.)), 1., col, Stroke::new(1f32, BG));
                        }
                    }
                }
            }
        }
        if self.tool == Tool::Points {
            let v = self.cam_seen(p, c);
            let (lo, hi) = v.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.2), a.1.max(q.2)));
            for (i, q, z) in &v {
                let k = ((z - lo) / (hi - lo).max(1e-6)) as f32;
                let col = if self.fxui.pts.contains(i) { TEXT } else { let (a, b) = (EMBER, MINT); Color32::from_rgb(egui::lerp(a.r() as f32..=b.r() as f32, k) as u8, egui::lerp(a.g() as f32..=b.g() as f32, k) as u8, egui::lerp(a.b() as f32..=b.b() as f32, k) as u8) };
                let (o, r) = (to(*q), if self.fxui.pts.contains(i) { 5. } else { 3.2 - k * 1.2 });
                pt.circle_filled(o, r + 1., Color32::from_black_alpha(150));
                pt.circle_filled(o, r, col);
            }
            // Kotak sasaran memperlihatkan kemiringan bidang sebelum layer dibuat.
            if let Some((x, o, k)) = self.spot(p, c) {
                let v = camera_view(p, c, self.time);
                let r = 60. * k / 100. * (c.w as f64 / 1920.).max(0.3);
                let m = glam::DMat4::from_translation(DVec3::from_array(x)) * glam::DMat4::from_rotation_x(o[0].to_radians()) * glam::DMat4::from_rotation_y(o[1].to_radians()) * glam::DMat4::from_rotation_z(o[2].to_radians());
                for r in [r, r * 0.55] {
                    let q: Vec<Pos2> = (0..32).filter_map(|i| { let a = i as f64 / 32. * std::f64::consts::TAU; v.project(m.transform_point3(DVec3::new(a.cos() * r, a.sin() * r, 0.))) }).map(to).collect();
                    if q.len() == 32 { pt.add(Shape::closed_line(q.clone(), Stroke::new(4f32, Color32::from_black_alpha(150)))); pt.add(Shape::closed_line(q, Stroke::new(2f32, EMBER))); }
                }
            }
        }
    }
    pub fn surface_at(&self, p: &Project, c: &Comp, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2) -> Option<(u64, u64, usize)> {
        let l = self.one().filter(|l| !l.lock)?;
        let g = l.effects().find(|g| g.kind == "fx.planar" && Some(g.uid) == self.group)?;
        let map = Map::new(p, c, l, self.time);
        let q = self.surface(p, c, l, g, self.time)?;
        (0..4).find(|i| map.fwd(q[*i]).is_some_and(|z| to(z).distance(m) < 11.)).map(|i| (l.id, g.uid, i))
    }

    // ---------- Bilah alat dan kemajuan ----------
    pub fn vfx_bar(&mut self, ctx: &egui::Context, area: Rect) {
        if let Some(t) = &self.task {
            let (a, b) = (t.done.load(Relaxed), t.total.load(Relaxed).max(1));
            let (name, cancel) = (t.name, t.cancel.clone());
            // Pekerjaan sekejap tidak perlu mengedipkan bilah kemajuan.
            if b > 1 {
                bar(ctx, "fxtask", area, Align2::CENTER_BOTTOM, |ui| {
                    ui.label(name);
                    ui.add(egui::ProgressBar::new((a as f32 / b as f32).min(1.)).desired_width(220.).fill(EMBER)); ui.label(RichText::new(format!("{:.0}%", (a * 100) as f32 / b as f32)).font(mono(12.)));
                    if ui.add_enabled(!cancel.load(Relaxed), egui::Button::new("Stop")).clicked() { cancel.store(true, Relaxed) }
                });
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }
        if self.comp.is_none() { return }
        match self.tool {
            Tool::Roto => {
                let left = self.roto_left();
                let mut go = false;
                let (mut subject, mut more) = (false, false);
                let view = left.and_then(|(l, g, _)| self.layer(l)?.root.find_group(g)?.prop("view").map(|p| (l, p.uid, p.value.num() as usize)));
                let busy = self.task.is_some();
                let mut v = view.map_or(0, |v| v.2);
                bar(ctx, "fxroto", area, Align2::CENTER_TOP, |ui| {
                    if ui.selectable_label(!self.fxui.minus && !self.fxui.hair, format!("{} Foreground", ic::PLUS)).clicked() { self.fxui.minus = false; self.fxui.hair = false }
                    if ui.selectable_label(self.fxui.minus && !self.fxui.hair, format!("{} Background", ic::MINUS)).on_hover_text("Atau tahan Alt sambil mencoret").clicked() { self.fxui.minus = true; self.fxui.hair = false }
                    if ui.selectable_label(self.fxui.hair, format!("{} Refine Edge", ic::FEATHER)).on_hover_text("Sapukan di sepanjang tepi yang berambut, berbulu, atau tembus pandang. Tahan Alt untuk menghapus sapuan").clicked() { self.fxui.hair = true; self.fxui.minus = false; self.fxui.object = false }
                    ui.separator();
                    ui.toggle_value(&mut self.fxui.object, format!("{} Object Box", ic::BOUNDING_BOX)).on_hover_text("Seret kotak mengelilingi sebuah benda untuk memilihnya. Ulangi untuk benda lain");
                    if ui.add_enabled(!busy, egui::Button::new(format!("{} Select Subject", ic::USER_FOCUS))).on_hover_text("Kenali objek utama di frame ini tanpa mencoret. Dihitung di komputer Anda").clicked() { subject = true }
                    if !bm_vision::ai::fine_ready() && ui.add_enabled(!busy, egui::Button::new(ic::DOWNLOAD_SIMPLE)).on_hover_text("Unduh model AI teliti (170 MB) supaya tepi dan celah halus lebih rapi").clicked() { more = true }
                    ui.label("Brush");
                    ui.add(egui::Slider::new(&mut self.fxui.brush, 2. ..=200.).logarithmic(true).max_decimals(0));
                    if let Some((_, _, n)) = left {
                        ui.separator();
                        egui::ComboBox::from_id_salt("rotoview").selected_text(["Final Result", "Alpha Matte", "Overlay"][v.min(2)]).width(96.).show_ui(ui, |ui| for (i, n) in ["Final Result", "Alpha Matte", "Overlay"].iter().enumerate() { ui.selectable_value(&mut v, i, *n); });
                        if n > 0 { go = ui.add_enabled(!busy, egui::Button::new(RichText::new(format!("Propagate ({n} frames)")).color(BG)).fill(EMBER)).clicked() } else { ui.label(RichText::new(format!("{} Propagated", ic::CHECK)).color(MINT)); }
                    }
                });
                if let Some((l, u, old)) = view { if v != old { self.set_prop(l, u, Value::Num(v as f64)) } }
                if go { self.roto_spread() }
                if subject { self.roto_subject() }
                if more { self.get_model() }
            }
            Tool::Puppet => bar(ctx, "fxpup", area, Align2::CENTER_TOP, |ui| {
                ui.selectable_value(&mut self.fxui.pin, 0, "Position Pin");
                ui.selectable_value(&mut self.fxui.pin, 3, "Advanced Pin").on_hover_text("Mengatur letak, putaran, dan skala. Tarik lingkarannya untuk memutar, kotaknya untuk mengubah skala");
                ui.selectable_value(&mut self.fxui.pin, 2, "Bend Pin").on_hover_text("Letaknya mengikuti pin lain; yang diatur hanya putaran dan skala. Cocok untuk dada atau ekor");
                ui.selectable_value(&mut self.fxui.pin, 1, "Starch Pin").on_hover_text("Menahan daerah di sekitarnya supaya tidak ikut melentur");
                ui.separator();
                ui.checkbox(&mut self.fxui.mesh_on, "Show Mesh");
                ui.label(RichText::new("Ctrl + seret merekam gerak. Delete menghapus pin.").color(MUTED));
            }),
            Tool::Points => {
                let mut act: Option<(Option<LayerKind>, u64)> = None;
                let n = self.fxui.pts.len();
                let others: Vec<(u64, String)> = self.cur().map_or(vec![], |c| c.layers.iter().filter(|l| l.is_visual() && !l.adjustment && l.effects().all(|g| g.kind != "fx.camtrack")).map(|l| (l.id, l.name.clone())).collect());
                bar(ctx, "fxcam", area, Align2::CENTER_TOP, |ui| {
                    if n == 0 { ui.label("Klik titik di permukaan yang diinginkan. Shift untuk menambah titik."); return }
                    ui.label(format!("{n} Track Points"));
                    ui.separator();
                    for (i, t, k) in [(ic::TEXT_T, "Text", LayerKind::Text), (ic::SQUARE, "Solid", LayerKind::Solid), (ic::CROSSHAIR, "Null", LayerKind::Null)] { if ui.button(format!("{i} {t}")).clicked() { act = Some((Some(k), 0)) } }
                    if !others.is_empty() { ui.menu_button("Attach Layer...", |ui| for (i, n) in &others { if ui.button(n).clicked() { act = Some((None, *i)); ui.close_menu() } }); }
                });
                if let Some((k, i)) = act { self.add_at_points(k, i) }
            }
            _ => {}
        }
    }
    pub fn vfx_dialog(&mut self, d: &mut Dialog, ctx: &egui::Context, enter: bool) -> bool {
        let mut keep = true;
        match d {
            Dialog::Planar { motion } => {
                let (mut ok, mut more) = (false, false);
                keep &= crate::dialogs::window(ctx, "Track Mask", 460., |ui| {
                    ui.label("Permukaan di dalam mask dilacak maju dan mundur dari frame ini.");
                    ui.add_space(8.);
                    ui.label("Method");
                    for (i, (_, n)) in MOTIONS.iter().enumerate() { ui.radio_value(motion, i, *n); }
                    ui.label(RichText::new("Perspektif cocok untuk layar, papan, dan dinding. Pilih yang lebih sederhana bila daerahnya kecil atau minim detail.").small().color(MUTED));
                    ui.add_space(8.);
                    ui.horizontal(|ui| {
                        ok = ui.add(crate::dialogs::primary("Track Mask")).on_hover_text("Mask mendapat keyframe di setiap frame dan mengikuti objeknya").clicked() || enter;
                        more = ui.button("Analyze for Insert, Corner Pin, Stabilize...").clicked();
                    });
                });
                if ok || more { self.track_plane(*motion, !more); keep = false }
            }
            Dialog::PlanarUse { layer, fx, mask, info } => {
                let (l, f, m) = (*layer, *fx, *mask);
                let list: Vec<(u64, String)> = self.cur().map_or(vec![], |c| c.layers.iter().filter(|x| x.id != l && x.is_visual() && !x.adjustment).map(|x| (x.id, x.name.clone())).collect());
                if !list.iter().any(|x| x.0 == self.fxui.insert) { self.fxui.insert = list.first().map_or(0, |x| x.0) }
                let mut act = 0;
                keep &= crate::dialogs::window(ctx, "Apply Track", 420., |ui| {
                    ui.label(info.as_str());
                    ui.add_space(8.);
                    if list.is_empty() { ui.label(RichText::new("Untuk menempelkan gambar, tambahkan layernya ke komposisi ini, lalu pilih di Effect Controls > Planar Track > Insert Layer.").color(MUTED)); } else {
                        ui.horizontal(|ui| {
                            ui.label("Layer");
                            egui::ComboBox::from_id_salt("pins").selected_text(list.iter().find(|x| x.0 == self.fxui.insert).map_or("", |x| &x.1)).width(220.).show_ui(ui, |ui| for (i, n) in &list { ui.selectable_value(&mut self.fxui.insert, *i, n); });
                        });
                        ui.horizontal(|ui| {
                            if ui.add(crate::dialogs::primary("Insert Layer")).clicked() || enter { act = 1 }
                            if ui.button("Create Corner Pin").on_hover_text("Untuk penyesuaian manual per frame").clicked() { act = 2 }
                        });
                    }
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        if ui.button("Apply to Mask").clicked() { act = 3 }
                        if ui.button("Stabilize").clicked() { act = 4 }
                    });
                    ui.add_space(6.);
                    if ui.button("Keep Track Data Only").clicked() { act = 5 }
                });
                match act { 1 => self.plane_insert(l, f, self.fxui.insert), 2 => self.plane_corner_pin(l, f, self.fxui.insert), 3 => self.plane_mask_keys(l, f, m), 4 => self.plane_stabilize(l, f), _ => {} }
                if act > 0 { keep = false }
            }
            Dialog::CamTrack { auto, fov } => {
                let mut ok = false;
                keep &= crate::dialogs::window(ctx, "3D Camera Tracker", 420., |ui| {
                    ui.label("Gerak kamera asli dihitung dari videonya, lalu dibuat menjadi layer kamera. Teks dan gambar 3D akan tampak menempel di adegan.");
                    ui.add_space(8.);
                    ui.radio_value(auto, true, "Detect Angle of View Automatically");
                    ui.horizontal(|ui| {
                        ui.radio_value(auto, false, "Horizontal Angle of View");
                        ui.add_enabled(!*auto, egui::DragValue::new(fov).range(10. ..=150.).suffix("°"));
                    });
                    ui.add_space(6.);
                    ui.label(RichText::new("Paling baik untuk video yang kameranya berpindah, tajam, dan tanpa zoom. Tutupi orang atau kendaraan yang bergerak besar dengan mask Subtract sebelum melacak. Hanya work area yang diproses.").small().color(MUTED));
                    ui.add_space(8.);
                    ok = ui.add(crate::dialogs::primary("Track Camera")).clicked() || enter;
                });
                if ok { self.track_camera((!*auto).then_some(*fov)); keep = false }
            }
            _ => {}
        }
        keep
    }
    /// Efek yang butuh langkah lanjutan setelah dipasang dari Pustaka.
    pub fn after_add(&mut self, kind: &str, ctx: &egui::Context) -> bool {
        match kind {
            "fx.roto" => self.run(Cmd::ToolRoto, ctx),
            "fx.puppet" => self.run(Cmd::ToolPuppet, ctx),
            "fx.liquify" => self.start_paint(Tool::Liquify),
            "fx.paint" => self.start_paint(Tool::Brush),
            "fx.planar" => self.run(Cmd::TrackPlane, ctx),
            "fx.camtrack" => self.run(Cmd::TrackCamera, ctx),
            _ => return false,
        }
        true
    }
    /// Layer pada komposisi (dan isinya) yang seleksinya belum diteruskan.
    pub fn unfinished(&self, cid: u64) -> Option<String> {
        let r = bm_render::Renderer::new(&self.proj, &bm_render::NoMedia, &self.engine.content);
        bm_render::dependencies(&self.proj, cid).iter().filter_map(|i| self.proj.comp(*i)).flat_map(|c| c.layers.iter().map(move |l| (c, l))).find(|(c, l)| l.visible && l.effects().filter(|g| g.enabled && g.kind == "fx.roto").filter_map(data_of).filter_map(|b| b.roto()).any(|d| vfx::roto_missing(d, r.source_span(c, l)) > 0)).map(|x| x.1.name.clone())
    }
}
pub fn bar(ctx: &egui::Context, id: &'static str, area: Rect, at: Align2, f: impl FnOnce(&mut Ui)) {
    let top = at == Align2::CENTER_TOP;
    let p = pos2(area.center().x, if top { area.top() + 10. } else { area.bottom() - 12. });
    egui::Area::new(id.into()).pivot(at).fixed_pos(p).order(egui::Order::Middle).constrain_to(area).show(ctx, |ui| {
        egui::Frame::none().fill(PANEL).rounding(8.).inner_margin(egui::Margin::symmetric(10., 6.)).stroke(Stroke::new(1f32, LINE)).show(ui, |ui| ui.horizontal(f));
    });
}
/// Jari-jari lingkaran putar pin di layar.
const RING: f32 = 30.;
fn pins(p: &Params) -> Vec<puppet::Pin> {
    p.group.groups().filter(|g| g.kind == "pin" && g.enabled).map(|g| {
        let q = Params { group: g, ..*p };
        let f = |k: &str| q.v2(k).map(|v| v as f32);
        puppet::Pin { rest: f("rest"), pos: f("position"), kind: q.i("type") as u8, depth: q.f("depth"), radius: q.f("radius"), turn: q.f("rotation"), scale: q.f("scale") / 100. }
    }).collect()
}
/// Titik pada gambar yang sudah melentur → posisi semula. Segitiga terdepan menang.
fn unbend(m: &puppet::Mesh, x: [f64; 2]) -> Option<[f64; 2]> {
    let q = DVec2::from_array(x);
    m.tris.iter().rev().find_map(|t| {
        let p = t.map(|i| m.pos[i as usize].map(|v| v as f64));
        if !inside(&p, q) { return None }
        let r = t.map(|i| m.rest[i as usize].map(|v| v as f64));
        let d = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
        if d.abs() < 1e-9 { return None }
        let u = ((x[0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (x[1] - p[0][1])) / d;
        let v = ((p[1][0] - p[0][0]) * (x[1] - p[0][1]) - (x[0] - p[0][0]) * (p[1][1] - p[0][1])) / d;
        Some(std::array::from_fn(|k| r[0][k] * (1. - u - v) + r[1][k] * u + r[2][k] * v))
    })
}
/// Sudut permukaan dari mask: empat titiknya sendiri, atau kotak pembatasnya. Urut kiri atas, kanan atas, kanan bawah, kiri bawah.
pub fn corners_of(b: &BPath) -> [[f64; 2]; 4] {
    let v: Vec<[f64; 2]> = b.flatten(8);
    if b.pts.len() == 4 && b.pts.iter().all(|p| p.i == [0.; 2] && p.o == [0.; 2]) {
        let q: Vec<[f64; 2]> = b.pts.iter().map(|p| p.p).collect();
        let area: f64 = (0..4).map(|i| { let (a, b) = (q[i], q[(i + 1) % 4]); a[0] * b[1] - b[0] * a[1] }).sum();
        let mut q = q;
        if area < 0. { q.reverse() }
        // Mulai dari titik yang paling dekat ke kiri atas.
        let k = (0..4).min_by(|a, b| (q[*a][0] + q[*a][1]).total_cmp(&(q[*b][0] + q[*b][1]))).unwrap_or(0);
        return std::array::from_fn(|i| q[(i + k) % 4]);
    }
    let f = |i: usize, g: fn(f64, f64) -> f64, z: f64| v.iter().map(|p| p[i]).fold(z, g);
    let (x0, y0, x1, y1) = (f(0, f64::min, f64::MAX), f(1, f64::min, f64::MAX), f(0, f64::max, f64::MIN), f(1, f64::max, f64::MIN));
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}
/// Sambung potongan tepi menjadi garis panjang yang dihaluskan sedikit.
fn chain(s: &[[[f32; 2]; 2]]) -> Vec<Vec<[f32; 2]>> {
    use std::collections::HashMap;
    let k = |p: [f32; 2]| (p[0] as i32, p[1] as i32);
    let mut at: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, e) in s.iter().enumerate() { at.entry(k(e[0])).or_default().push(i); at.entry(k(e[1])).or_default().push(i) }
    let mut used = vec![false; s.len()];
    let mut out = vec![];
    for i in 0..s.len() {
        if used[i] { continue }
        used[i] = true;
        let mut v = vec![s[i][0], s[i][1]];
        while let Some(j) = at.get(&k(v[v.len() - 1])).and_then(|l| l.iter().copied().find(|j| !used[*j])) {
            used[j] = true;
            let e = v[v.len() - 1];
            v.push(if k(s[j][0]) == k(e) { s[j][1] } else { s[j][0] });
        }
        // Titik tengah tiap potongan membuang bentuk tangga.
        let closed = k(v[0]) == k(v[v.len() - 1]);
        let mut m: Vec<[f32; 2]> = v.windows(2).map(|w| [(w[0][0] + w[1][0]) / 2., (w[0][1] + w[1][1]) / 2.]).collect();
        if closed && !m.is_empty() { m.push(m[0]) }
        out.push(m);
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn corners_follow_reading_order() {
        let q = |v: [[f64; 2]; 4]| corners_of(&BPath { pts: v.iter().map(|p| BPt::corner(p[0], p[1])).collect(), closed: true });
        let want = [[10., 12.], [90., 5.], [95., 70.], [8., 60.]];
        assert_eq!(q(want), want);
        assert_eq!(q([want[2], want[1], want[0], want[3]]), want);
    }
    #[test]
    fn outline_becomes_one_loop() {
        let mut m = bm_vision::roto::Mask::new(20, 20);
        for y in 5..12 { for x in 4..15 { m.d[y * 20 + x] = true } }
        let c = chain(&m.outline());
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].len(), 2 * (7 + 11) + 1);
    }
}
