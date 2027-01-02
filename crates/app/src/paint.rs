//! Brush, Clone Stamp, Eraser, Motion Sketch, dan Region of Interest di viewer.
use crate::state::*;
use crate::theme::*;
use crate::viewer::Plane;
use bm_core::{assist, *};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Stroke};
use egui_phosphor::regular as ic;
use std::time::Instant;

pub struct Stroke2 {
    layer: u64,
    /// (titik pada layer, detik sejak mulai mencoret)
    pts: Vec<([f64; 2], f64)>,
    t0: Instant,
}
pub struct Sketch {
    pub speed: f64,
    pub tol: f64,
    layer: u64,
    from: f64,
    t0: Option<Instant>,
    p0: [f64; 3],
    rec: Vec<(f64, [f64; 3])>,
    line: Vec<[f64; 2]>,
}
pub struct PaintUi {
    pub size: f64,
    pub hard: f64,
    pub opacity: f64,
    pub color: [f64; 4],
    pub back: [f64; 4],
    /// 0 Constant, 1 Write On, 2 Single Frame, 3 Custom
    pub dur: usize,
    /// Alat dan tekanan Liquify.
    pub liq: usize,
    pub press: f64,
    pub frames: u32,
    pub aligned: bool,
    pub lock: bool,
    /// Sumber klon: (layer, titik, waktu komposisi).
    pub src: Option<(u64, [f64; 2], f64)>,
    /// Selisih tetap selama Aligned.
    off: Option<([f64; 2], f64)>,
    pub now: Option<Stroke2>,
    pub sketch: Option<Sketch>,
    resize: Option<(Pos2, f64, f64)>,
}
impl Default for PaintUi {
    fn default() -> Self {
        PaintUi { size: 30., hard: 80., opacity: 100., color: [1., 0.25, 0.2, 1.], back: [1.; 4], dur: 0, liq: 0, press: 50., frames: 10, aligned: true, lock: false, src: None, off: None, now: None, sketch: None, resize: None }
    }
}
const LIQ: [&str; 7] = ["Warp", "Twirl Clockwise", "Twirl Counterclockwise", "Pucker", "Bloat", "Shift Pixels", "Reconstruction"];
pub fn is_paint(t: Tool) -> bool {
    matches!(t, Tool::Brush | Tool::Clone | Tool::Eraser | Tool::Liquify)
}
impl PaintUi { pub fn reset_offset(&mut self) { self.off = None } }
impl App {
    pub fn start_paint(&mut self, t: Tool) {
        self.set_tool(t);
        if self.paint_target().is_none() { return self.say("Pilih satu layer untuk dicoret") }
        match t {
            Tool::Clone if self.paint.src.is_none() => self.say("Alt + klik dulu di bagian gambar yang mau disalin"),
            _ => {}
        }
    }
    /// Ctrl+B berganti Brush, Clone Stamp, Eraser.
    pub fn next_paint(&mut self) {
        let t = match self.tool { Tool::Brush => Tool::Clone, Tool::Clone => Tool::Eraser, _ => Tool::Brush };
        self.start_paint(t);
    }
    fn paint_target(&self) -> Option<u64> {
        self.one().filter(|l| !l.lock && l.root.child("effects").is_some() && !matches!(l.kind, LayerKind::Camera | LayerKind::Light | LayerKind::Null)).map(|l| l.id)
    }
    fn on_layer(&self, id: u64, q: [f64; 2]) -> Option<[f64; 2]> {
        let p = self.vproj();
        let c = p.comp(self.comp?)?;
        Plane::new(&p, c, c.layer(id)?, self.time).inv(q)
    }
    /// Tombol ditekan; `q` piksel komposisi.
    pub fn paint_begin(&mut self, m: Pos2, q: [f64; 2]) {
        if self.ctrl { self.paint.resize = Some((m, self.paint.size, self.paint.hard)); return }
        let Some(id) = self.paint_target() else { return self.err("Pilih satu layer yang mau dicoret dulu") };
        let Some(x) = self.on_layer(id, q) else { return };
        if self.tool == Tool::Clone {
            if self.alt { return self.clone_source(q) }
            let Some((_, s, t)) = self.paint.src.filter(|s| s.0 == id) else { return self.err("Alt + klik dulu di bagian gambar yang mau disalin") };
            if self.paint.off.is_none() || !self.paint.aligned { self.paint.off = Some(([s[0] - x[0], s[1] - x[1]], t - self.time)) }
        }
        self.paint.now = Some(Stroke2 { layer: id, pts: vec![(x, 0.)], t0: Instant::now() });
    }
    pub fn clone_source(&mut self, q: [f64; 2]) {
        let Some(id) = self.paint_target() else { return self.err("Pilih satu layer yang mau dicoret dulu") };
        let Some(x) = self.on_layer(id, q) else { return };
        self.paint.src = Some((id, x, self.time));
        self.paint.off = None;
        self.say("Sumber klon dipasang. Sekarang coret di tempat tujuan.");
    }
    pub fn paint_drag(&mut self, m: Pos2, q: [f64; 2]) {
        if let Some((o, s, h)) = self.paint.resize {
            // Menyamping mengubah ukuran, naik turun mengubah kekerasan tepi.
            let d = m - o;
            if d.x.abs() >= d.y.abs() { self.paint.size = (s + d.x as f64 * 2. / self.view.zoom as f64).clamp(1., 4000.).round() } else { self.paint.hard = (h - d.y as f64 * 0.5).clamp(0., 100.).round() }
            return;
        }
        let Some(id) = self.paint.now.as_ref().map(|s| s.layer) else { return };
        let Some(x) = self.on_layer(id, q) else { return };
        let z = self.view.zoom as f64;
        if let Some(s) = &mut self.paint.now {
            let l = s.pts[s.pts.len() - 1].0;
            if (x[0] - l[0]).hypot(x[1] - l[1]) * z > 1.5 { s.pts.push((x, s.t0.elapsed().as_secs_f64())) }
        }
    }
    pub fn paint_end(&mut self) {
        if self.paint.resize.take().is_some() { return }
        let Some(s) = self.paint.now.take() else { return };
        let Some(c) = self.cur() else { return };
        let Some(l) = c.layer(s.layer) else { return };
        let (lt, fd) = (l.local(self.time), (l.local(self.time + 1. / c.fps) - l.local(self.time)).abs());
        let (size, u) = (self.proj.layer_size(c, l), &self.paint);
        let q: Vec<[f64; 2]> = s.pts.iter().map(|p| p.0).collect();
        let path = if q.len() < 2 { BPath { pts: vec![BPt::corner(q[0][0], q[0][1])], closed: false } } else { assist::trace(&q, 0.6 / self.view.zoom.max(0.05) as f64) };
        if self.tool == Tool::Liquify {
            let (n, u) = (LIQ[u.liq], (u.liq, u.size, u.press));
            let mut g = new_group("liq.stroke", size).with("path", Value::Path(path)).with("mode", Value::Num(u.0 as f64)).with("size", Value::Num(u.1)).with("pressure", Value::Num(u.2));
            g.name = n.into();
            let Some(fx) = self.ensure_fx(s.layer, "fx.liquify") else { return };
            return self.edit_layers("Liquify", false, &[s.layer], |l| if let Some(f) = l.root.find_group_mut(fx) { f.items.push(Node::Group(g.clone())) });
        }
        let mode = match self.tool { Tool::Eraser => 1, Tool::Clone => 2, _ => 0 };
        let mut g = new_group("paint.stroke", size).with("path", Value::Path(path)).with("mode", Value::Num(mode as f64)).with("size", Value::Num(u.size)).with("hard", Value::Num(u.hard)).with("opacity", Value::Num(u.opacity)).with("color", Value::Color(u.color));
        if let (Some((o, d)), 2) = (u.off, mode) {
            let at = u.src.map_or(0., |s| l.local(s.2));
            g = g.with("offset", Value::V2(o)).with("lock", Value::Num(u.lock as u8 as f64)).with("shift", Value::Num(if u.lock { at } else { d }));
        }
        g = g.with("from", Value::Num(match u.dur { 1..=3 => lt, _ => -1e5 })).with("dur", Value::Num(match u.dur { 2 => fd, 3 => fd * u.frames.max(1) as f64, _ => 0. }));
        if u.dur == 1 && s.pts.len() > 1 {
            let mut len = 0.;
            let rec: Vec<(f64, f64)> = s.pts.iter().enumerate().map(|(i, p)| { if i > 0 { let a = s.pts[i - 1].0; len += (p.0[0] - a[0]).hypot(p.0[1] - a[1]) } (lt + p.1, len) }).collect();
            if let Some(p) = g.prop_mut("end") { assist::write_on(p, &rec) }
        }
        let Some(fx) = self.ensure_fx(s.layer, "fx.paint") else { return };
        let n = self.layer(s.layer).and_then(|l| l.root.find_group(fx)).map_or(0, |f| f.groups().filter(|x| x.prop("mode").is_some_and(|m| m.value.num() as i32 == mode)).count()) + 1;
        let name = ["Brush", "Eraser", "Clone"][mode as usize];
        g.name = format!("{name} {n}");
        self.edit_layers(&format!("{name} Stroke"), false, &[s.layer], |l| if let Some(f) = l.root.find_group_mut(fx) { f.items.push(Node::Group(g.clone())) });
    }
    /// Kuas, coretan yang sedang dibuat, sumber klon, dan rekaman gerak.
    pub fn paint_overlay(&mut self, pt: &egui::Painter, m: Option<Pos2>, to: &dyn Fn([f64; 2]) -> Pos2) {
        if let Some(s) = self.paint.sketch.as_ref() {
            let v: Vec<Pos2> = s.line.iter().map(|q| to(*q)).collect();
            if v.len() > 1 { pt.add(crate::widgets::polyline(v, false, Stroke::new(1.5f32, EMBER))); }
        }
        if !is_paint(self.tool) { return }
        let p = self.vproj();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        let u = &self.paint;
        let pl = self.paint_target().and_then(|i| c.layer(i)).map(|l| Plane::new(&p, c, l, self.time));
        let z = self.view.zoom;
        // Kuas diukur di layer, jadi lingkarannya ikut skala layer di bawah kursor.
        let rad = m.and_then(|m| { let pl = pl.as_ref()?; let o = self.view.img.min; let q = pl.inv([((m.x - o.x) / z) as f64, ((m.y - o.y) / z) as f64])?; Some(to(pl.fwd([q[0] + u.size / 2., q[1]])?).distance(to(pl.fwd(q)?))) }).unwrap_or(u.size as f32 / 2. * z).max(1.5);
        if let (Some(s), Some(pl)) = (&u.now, &pl) {
            let v: Vec<Pos2> = s.pts.iter().filter_map(|q| pl.fwd(q.0)).map(to).collect();
            let col = match self.tool { Tool::Brush => crate::widgets::to32(u.color), Tool::Eraser => ROSE.gamma_multiply(0.5), Tool::Liquify => SKY.gamma_multiply(0.25), _ => MINT.gamma_multiply(0.45) }.gamma_multiply(u.opacity as f32 / 100.);
            if v.len() > 1 { pt.add(crate::widgets::polyline(v, false, Stroke::new(rad * 2., col))); } else if let Some(o) = v.first() { pt.circle_filled(*o, rad, col); }
        }
        let cross = |o: Pos2| for (s, c) in [(3f32, Color32::from_black_alpha(160)), (1.5f32, MINT)] { pt.line_segment([o - vec2(8., 0.), o + vec2(8., 0.)], Stroke::new(s, c)); pt.line_segment([o - vec2(0., 8.), o + vec2(0., 8.)], Stroke::new(s, c)); };
        if let (Tool::Clone, Some(pl), Some(s)) = (self.tool, &pl, u.src) {
            let now = m.and_then(|m| pl.inv([((m.x - self.view.img.left()) / z) as f64, ((m.y - self.view.img.top()) / z) as f64]));
            let at = match (u.off, now) { (Some((o, _)), Some(n)) if u.aligned || u.now.is_some() => [n[0] + o[0], n[1] + o[1]], _ => s.1 };
            if let Some(o) = pl.fwd(at) { cross(to(o)) }
        }
        if let Some(m) = m {
            let m = u.resize.map_or(m, |r| r.0);
            pt.circle_stroke(m, rad, Stroke::new(3f32, Color32::from_black_alpha(120)));
            pt.circle_stroke(m, rad, Stroke::new(1.5f32, if pl.is_some() { TEXT } else { ROSE }));
            if u.hard < 99. { pt.circle_stroke(m, rad * u.hard as f32 / 100., Stroke::new(1f32, TEXT.gamma_multiply(0.4))); }
        }
    }
    pub fn paint_bar(&mut self, ctx: &egui::Context, area: Rect) {
        let t = self.tool;
        if !is_paint(t) { return }
        if t == Tool::Liquify {
            let u = &mut self.paint;
            crate::vfx::bar(ctx, "fxliq", area, Align2::CENTER_TOP, |ui| {
                egui::ComboBox::from_id_salt("liqt").selected_text(LIQ[u.liq]).width(170.).height(300.).show_ui(ui, |ui| for (i, n) in LIQ.iter().enumerate() { ui.selectable_value(&mut u.liq, i, *n); });
                ui.label("Brush Size");
                ui.add(egui::DragValue::new(&mut u.size).range(2. ..=4000.).speed(0.5).max_decimals(0).suffix(" px")).on_hover_text("Atau Ctrl + seret menyamping di gambar");
                ui.label("Brush Pressure");
                ui.add(egui::DragValue::new(&mut u.press).range(1. ..=100.).max_decimals(0).suffix("%"));
            });
            return;
        }
        let strokes = self.paint_target().and_then(|i| self.layer(i)).and_then(|l| l.effects().find(|g| g.kind == "fx.paint")).map_or(0, |g| g.groups().count());
        let mut pick = None;
        let u = &mut self.paint;
        crate::vfx::bar(ctx, "fxpaint", area, Align2::CENTER_TOP, |ui| {
            for (x, i, n) in [(Tool::Brush, ic::PAINT_BRUSH_BROAD, "Brush"), (Tool::Clone, ic::STAMP, "Clone Stamp"), (Tool::Eraser, ic::ERASER, "Eraser")] { if ui.selectable_label(t == x, format!("{i} {n}")).clicked() { pick = Some(x) } }
            ui.separator();
            if t == Tool::Brush { if let Some(c) = crate::widgets::color_edit(ui, u.color) { u.color = c } }
            ui.label("Diameter");
            ui.add(egui::DragValue::new(&mut u.size).range(1. ..=4000.).speed(0.5).max_decimals(0).suffix(" px")).on_hover_text("Atau Ctrl + seret menyamping di gambar");
            ui.label("Hardness");
            ui.add(egui::DragValue::new(&mut u.hard).range(0. ..=100.).max_decimals(0).suffix("%")).on_hover_text("Atau Ctrl + seret naik turun di gambar");
            ui.label("Opacity");
            ui.add(egui::DragValue::new(&mut u.opacity).range(1. ..=100.).max_decimals(0).suffix("%"));
            ui.separator();
            ui.label("Duration");
            let n = ["Constant", "Write On", "Single Frame", "Custom"];
            egui::ComboBox::from_id_salt("paintdur").selected_text(n[u.dur]).width(92.).show_ui(ui, |ui| for (i, n) in n.iter().enumerate() { ui.selectable_value(&mut u.dur, i, *n); });
            if u.dur == 3 { ui.add(egui::DragValue::new(&mut u.frames).range(1..=99999).suffix(" f")); }
            if t == Tool::Clone {
                ui.separator();
                if ui.checkbox(&mut u.aligned, "Aligned").on_hover_text("Jarak ke sumber tetap sama pada coretan berikutnya").changed() { u.off = None }
                ui.checkbox(&mut u.lock, "Lock Source Time").on_hover_text("Selalu menyalin dari frame tempat sumbernya dipasang");
            }
            if strokes > 0 { ui.separator(); ui.label(egui::RichText::new(format!("{strokes} coretan")).color(MUTED)); }
        });
        if let Some(t) = pick { self.start_paint(t) }
    }

    // ---------- Motion Sketch ----------
    pub fn arm_sketch(&mut self, speed: f64, tol: f64) {
        let Some(l) = self.one().filter(|l| !l.lock) else { return self.err("Pilih satu layer yang mau digerakkan") };
        let (id, from) = (l.id, self.cur().map_or(0., |c| c.work.0));
        self.set_tool(Tool::Select);
        self.seek(from);
        self.paint.sketch = Some(Sketch { speed, tol, layer: id, from, t0: None, p0: [0.; 3], rec: vec![], line: vec![] });
        self.say("Tekan dan seret di viewer: gerak tangan Anda direkam sampai tombol dilepas. Esc untuk batal.");
    }
    pub fn sketch_begin(&mut self) {
        let Some(l) = self.paint.sketch.as_ref().and_then(|s| self.layer(s.layer)) else { self.paint.sketch = None; return };
        let lt = l.local(self.time);
        let p0 = l.tr("position").at(lt).v3();
        if let Some(s) = &mut self.paint.sketch { s.t0 = Some(Instant::now()); s.p0 = p0; s.rec = vec![(lt, p0)]; self.playing = false }
    }
    /// `d` = geseran sejak tombol ditekan; `q` letak kursor.
    pub fn sketch_drag(&mut self, d: [f64; 2], q: [f64; 2]) {
        let Some((from, el, p0, id)) = self.paint.sketch.as_ref().and_then(|s| Some((s.from, s.t0?.elapsed().as_secs_f64() * s.speed / 100., s.p0, s.layer))) else { return };
        let p = self.vproj();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        let (t, end) = (from + el, c.work.1 - 1. / c.fps);
        let Some(l) = c.layer(id) else { return };
        if t > end { return }
        let v = crate::viewer::PathSpace::new(&p, c, l, t).shift(p0, d).to_array();
        let lt = l.local(t);
        if let Some(s) = &mut self.paint.sketch {
            if s.rec.last().is_none_or(|r| lt > r.0 + 1e-4) { s.rec.push((lt, v)) }
            s.line.push(q);
        }
        self.set_time(t);
    }
    pub fn sketch_end(&mut self) {
        let Some(s) = self.paint.sketch.take() else { return };
        if s.rec.len() < 2 { return self.say("Gerakannya terlalu singkat untuk direkam") }
        let mut n = 0;
        self.edit_layers("Motion Sketch", false, &[s.layer], |l| n = assist::sketch(l.tr_mut("position"), &s.rec, s.tol));
        self.seek(s.from);
        self.say_undo(format!("Gerak terekam dalam {n} keyframe"));
    }

    // ---------- Region of Interest ----------
    pub fn crop_to_roi(&mut self) {
        let Some(r) = self.view.roi.take() else { return };
        self.edit_comp("Crop Comp to Region of Interest", false, |c| crop(c, r));
        self.view.fit = true;
    }
}
/// Potong kanvas ke `r` (kiri, atas, kanan, bawah) tanpa menggeser isinya di layar.
pub fn crop(c: &mut Comp, r: [f64; 4]) {
    let (x0, y0) = (r[0].max(0.).floor(), r[1].max(0.).floor());
    let (w, h) = ((r[2].min(c.w as f64) - x0).max(2.).round(), (r[3].min(c.h as f64) - y0).max(2.).round());
    (c.w, c.h) = (w as u32 / 2 * 2, h as u32 / 2 * 2);
    shift(c, [-x0, -y0]);
}
/// Geser seluruh isi komposisi.
pub fn shift(c: &mut Comp, d: [f64; 2]) {
    let add = |v: &mut Value, d: [f64; 2]| *v = match &*v { Value::V3(p) => Value::V3([p[0] + d[0], p[1] + d[1], p[2]]), Value::V2(p) => Value::V2([p[0] + d[0], p[1] + d[1]]), x => x.clone() };
    for l in c.layers.iter_mut().filter(|l| l.parent.is_none()) {
        let p = l.tr_mut("position");
        add(&mut p.value, d);
        if let Some(s) = &mut p.split { for (q, d) in s.iter_mut().zip(d) { q.value = Value::Num(q.value.num() + d); q.keys.iter_mut().for_each(|k| k.v = Value::Num(k.v.num() + d)) } }
        p.keys.iter_mut().for_each(|k| add(&mut k.v, d));
        if let Some(p) = l.root.child_mut("camera").and_then(|g| g.prop_mut("target")) { add(&mut p.value, d); p.keys.iter_mut().for_each(|k| add(&mut k.v, d)) }
    }
    c.guides.iter_mut().for_each(|g| g.at += if g.vertical { d[0] } else { d[1] });
}
/// Gelapkan semua kecuali `roi`.
pub fn dim(pt: &egui::Painter, img: Rect, r: Rect) {
    // Dilebihkan setengah piksel supaya gambar tidak mengintip di sambungannya.
    let (img, k) = (img.expand(1.), pt.ctx().pixels_per_point());
    let f = |p: Pos2| pos2((p.x * k).round() / k, (p.y * k).round() / k);
    let r = Rect::from_min_max(f(r.min), f(r.max));
    for q in [Rect::from_min_max(img.min, pos2(img.right(), r.top())), Rect::from_min_max(pos2(img.left(), r.bottom()), img.max), Rect::from_min_max(pos2(img.left(), r.top()), pos2(r.left(), r.bottom())), Rect::from_min_max(pos2(r.right(), r.top()), pos2(img.right(), r.bottom()))] { if q.is_positive() { pt.rect_filled(q, 0., BG); } }
    pt.rect_stroke(r, 0., Stroke::new(1f32, MINT));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memotong_kanvas_tidak_menggeser_gambar() {
        let mut c = Comp::new(1920, 1080, 30., 5.);
        let mut l = Layer::new("a", LayerKind::Solid, 5., [1920., 1080.]);
        l.tr_mut("position").set_key(0., Value::V3([500., 400., 0.]));
        c.layers.push(l);
        crop(&mut c, [100., 50., 901., 651.]);
        assert_eq!((c.w, c.h), (800, 600));
        assert_eq!(c.layers[0].tr("position").at(0.).v3(), [400., 350., 0.]);
    }
}
