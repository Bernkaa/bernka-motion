//! Tampilan 3D (Front, Top, Custom View, ...), beberapa viewer sekaligus, dan gizmo 3D.
use crate::engine::FrameKey;
use crate::state::*;
use crate::theme::*;
use bm_core::eval::{camera_view, layer_matrix, CameraView};
use bm_core::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use egui_phosphor::regular as ic;
use glam::DVec3;
use std::sync::Arc;

pub const VIEWS: [&str; 10] = ["Active Camera", "Front", "Left", "Top", "Back", "Right", "Bottom", "Custom View 1", "Custom View 2", "Custom View 3"];
pub const LAYOUTS: [&str; 4] = ["1 View", "2 Views - Horizontal", "2 Views - Vertical", "4 Views"];
const AX: [Color32; 3] = [Color32::from_rgb(0xff, 0x5c, 0x5c), Color32::from_rgb(0x62, 0xd9, 0x7c), Color32::from_rgb(0x5c, 0x9d, 0xff)];

/// Letak pengamat satu tampilan.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Eye {
    pub target: DVec3,
    /// Hanya dipakai Custom View, dalam derajat.
    pub yaw: f64,
    pub pitch: f64,
    /// Piksel komposisi per satuan di titik sasaran.
    pub scale: f64,
    /// Belum pernah dibuka: bingkai diatur sendiri.
    pub fresh: bool,
}
pub fn eyes() -> [Eye; 10] {
    std::array::from_fn(|i| { let (yaw, pitch) = [(35., 20.), (-35., 20.), (0., 45.)][i.saturating_sub(7)]; Eye { target: DVec3::ZERO, yaw, pitch, scale: 1., fresh: true } })
}
/// Sumbu (kanan, bawah, depan) tampilan `i`.
pub fn axes(i: usize, e: &Eye) -> [DVec3; 3] {
    let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
    match i {
        2 => [-z, y, x],
        3 => [x, -z, y],
        4 => [-x, y, -z],
        5 => [z, y, -x],
        6 => [x, z, -y],
        7..=9 => {
            let (sy, cy) = e.yaw.to_radians().sin_cos();
            let (sp, cp) = e.pitch.to_radians().sin_cos();
            let f = DVec3::new(sy * cp, sp, cy * cp);
            let d = (y - f * f.y).normalize_or(-z);
            [d.cross(f), d, f]
        }
        _ => [x, y, z],
    }
}
pub fn to_view(i: usize, e: &Eye, c: &Comp) -> EyeView {
    let [r, d, f] = axes(i, e);
    // Tampilan ortografis = pengamat yang sangat jauh dengan lensa yang sama panjangnya.
    let (dist, zoom) = if i >= 7 { let z = bm_core::eval::default_zoom(c); (z / e.scale, z) } else { (2e5, 2e5 * e.scale) };
    EyeView { axes: [r.to_array(), d.to_array(), f.to_array()], pos: (e.target - f * dist).to_array(), zoom }
}
/// Satu petak pada tampilan berganda.
pub struct Pane {
    pub eye: usize,
    zoom: f32,
    pan: Vec2,
    fit: bool,
    tex: Option<egui::TextureHandle>,
    shown: Option<(FrameKey, usize)>,
}
impl Pane {
    fn new(eye: usize) -> Pane { Pane { eye, zoom: 0.5, pan: Vec2::ZERO, fit: true, tex: None, shown: None } }
}
#[allow(clippy::type_complexity)]
pub type SeenCache = std::cell::RefCell<Vec<(Arc<Project>, u64, Arc<Project>)>>;

fn rects(area: Rect, layout: usize) -> Vec<Rect> {
    let (c, g) = (area.center(), 2.);
    match layout {
        1 => vec![Rect::from_min_max(area.min, pos2(c.x - g, area.bottom())), Rect::from_min_max(pos2(c.x + g, area.top()), area.max)],
        2 => vec![Rect::from_min_max(area.min, pos2(area.right(), c.y - g)), Rect::from_min_max(pos2(area.left(), c.y + g), area.max)],
        3 => vec![Rect::from_min_max(area.min, c - vec2(g, g)), Rect::from_min_max(pos2(c.x + g, area.top()), pos2(area.right(), c.y - g)), Rect::from_min_max(pos2(area.left(), c.y + g), pos2(c.x - g, area.bottom())), Rect::from_min_max(c + vec2(g, g), area.max)],
        _ => vec![area],
    }
}
impl App {
    fn eye_hash(&self, i: usize) -> u64 {
        if i == 0 { return if self.view.fast > 1 { 1 << 61 | self.view.fast as u64 } else { 0 } }
        let e = &self.view.eyes[i];
        [e.target.x, e.target.y, e.target.z, e.yaw, e.pitch, e.scale].iter().fold(bm_core::noise::hash(0xe7e ^ i as u64 ^ (self.view.fast.max(1) as u64) << 8), |h, v| bm_core::noise::hash(h ^ v.to_bits())) | 1 << 63
    }
    /// Revisi gambar untuk tampilan `i`.
    pub fn look_of(&self, i: usize) -> u64 { self.look ^ self.eye_hash(i) }
    /// Proyek seperti terlihat dari tampilan `i`.
    pub fn seen_from(&self, i: usize) -> Arc<Project> {
        let (Some(id), true) = (self.comp, i > 0 || self.view.fast > 1) else { return self.proj.clone() };
        let h = self.eye_hash(i);
        let mut g = self.seen.borrow_mut();
        g.retain(|s| Arc::ptr_eq(&s.0, &self.proj));
        if let Some(s) = g.iter().find(|s| s.1 == h && s.2.comp(id).is_some()) { return s.2.clone() }
        let mut p = (*self.proj).clone();
        if let Some(c) = p.comp_mut(id) { if i > 0 { c.eye = Some(to_view(i, &self.view.eyes[i], c)) } if self.view.fast > 1 { crate::space::lighten(c, self.view.fast) } }
        let p = Arc::new(p);
        if g.len() > 7 { g.remove(0); }
        g.push((self.proj.clone(), h, p.clone()));
        p
    }
    pub fn vproj(&self) -> Arc<Project> {
        let (Some(id), Some(l)) = (self.comp, self.layer_open()) else { return self.seen_from(self.view.eye) };
        let h = self.layer_hash(l);
        let mut g = self.seen.borrow_mut();
        g.retain(|s| Arc::ptr_eq(&s.0, &self.proj));
        if let Some(s) = g.iter().find(|s| s.1 == h) { return s.2.clone() }
        let mut p = (*self.proj).clone();
        let size = self.cur().and_then(|c| Some(self.proj.layer_size(c, c.layer(l)?))).unwrap_or([16.; 2]);
        if let Some(c) = p.comp_mut(id) { alone(c, l, size, self.view.raw) }
        let p = Arc::new(p);
        g.push((self.proj.clone(), h, p.clone()));
        p
    }
    /// Layer yang sedang dibuka sendirian (panel Layer).
    pub fn layer_open(&self) -> Option<u64> { self.view.layer.filter(|l| self.layer(*l).is_some()) }
    fn layer_hash(&self, l: u64) -> u64 { bm_core::noise::hash(l ^ if self.view.raw { 0x1a7e } else { 0x1a7f }) | 1 << 62 }
    /// Revisi gambar petak aktif.
    pub fn vlook(&self) -> u64 { self.layer_open().map_or_else(|| self.look_of(self.view.eye), |l| self.look ^ self.layer_hash(l)) }
    pub fn open_layer(&mut self, id: u64) {
        let ok = self.cur().and_then(|c| c.layer(id)).is_some_and(|l| l.is_visual() && !l.adjustment && !matches!(l.kind, LayerKind::Shape | LayerKind::Text));
        if !ok { return self.err("Panel Layer hanya untuk layer video, gambar, solid, dan komposisi") }
        self.set_layout(0);
        self.view.eye = 0;
        (self.view.layer, self.view.raw) = (Some(id), false);
        self.select(id, false);
    }
    pub fn layer_bar(&mut self, ctx: &egui::Context, area: Rect) {
        let Some(n) = self.layer_open().and_then(|l| self.layer(l)).map(|l| l.name.clone()) else { return };
        let mut out = false;
        crate::vfx::bar(ctx, "layerbar", Rect::from_min_max(area.min, area.max - vec2(0., 6.)), Align2::CENTER_BOTTOM, |ui| {
            ui.label(format!("{} Layer: {n}", ic::STACK_SIMPLE));
            ui.separator();
            let mut on = !self.view.raw;
            if ui.checkbox(&mut on, "Render").on_hover_text("Tampilkan mask dan efeknya. Matikan untuk melihat gambar asli").changed() { self.view.raw = !on }
            if ui.button("Back to Composition").clicked() { out = true }
        });
        if out { self.view.layer = None; self.view.fit = true }
    }

    pub fn set_eye(&mut self, i: usize) {
        self.view.eye = i;
        if i > 0 && self.view.eyes[i].fresh { self.look_at(&[], i) }
        self.view.fit = true;
        if i > 0 && !self.cur().is_some_and(|c| c.layers.iter().any(|l| l.is_3d())) { self.say("Tampilan ini hanya memperlihatkan layer 3D. Nyalakan 3D Layer pada sebuah layer dulu.") }
    }
    /// Bingkai `ids` (kosong = semua layer 3D) di tampilan `i`.
    pub fn look_at(&mut self, ids: &[u64], i: usize) {
        if i == 0 { return self.err("Pilih tampilan selain Active Camera dulu") }
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        let t = self.time;
        let mut v: Vec<DVec3> = vec![];
        for l in c.layers.iter().filter(|l| l.is_3d() && l.active(t) && if ids.is_empty() { l.visible } else { ids.contains(&l.id) }) {
            let m = layer_matrix(&p, c, l, t);
            if let (true, Some(b)) = (l.is_visual(), self.layer_bounds(l.id)) { v.extend([[b[0], b[1]], [b[2], b[1]], [b[0], b[3]], [b[2], b[3]]].map(|q| m.transform_point3(DVec3::new(q[0], q[1], 0.)))) } else { v.push(m.transform_point3(DVec3::ZERO)) }
        }
        if v.is_empty() { v = vec![DVec3::ZERO, DVec3::new(c.w as f64, c.h as f64, 0.)] }
        let [r, d, f] = axes(i, &self.view.eyes[i]);
        let span = |a: DVec3| v.iter().fold((f64::MAX, f64::MIN), |s, q| (s.0.min(q.dot(a)), s.1.max(q.dot(a))));
        let (x, y, z) = (span(r), span(d), span(f));
        let e = &mut self.view.eyes[i];
        e.target = r * (x.0 + x.1) / 2. + d * (y.0 + y.1) / 2. + f * (z.0 + z.1) / 2.;
        let depth = if i >= 7 { (z.1 - z.0) / 2. } else { 0. };
        e.scale = (c.w as f64 * 0.85 / (x.1 - x.0 + depth).max(50.)).min(c.h as f64 * 0.85 / (y.1 - y.0 + depth).max(50.)).clamp(0.01, 4.);
        e.fresh = false;
    }
    pub fn set_layout(&mut self, n: usize) {
        self.view.layout = n;
        self.view.on = if n == 0 { 0 } else { [0, 1, 1, 3][n] };
        let kinds: &[usize] = match n { 1 | 2 => &[3, 0], 3 => &[3, 1, 2, 0], _ => &[0] };
        for i in kinds { if *i > 0 && self.view.eyes[*i].fresh { self.look_at(&[], *i) } }
        self.view.panes = kinds.iter().map(|k| Pane::new(*k)).collect();
        self.view.eye = self.view.panes[self.view.on].eye;
        self.view.fit = true;
    }
    fn focus_pane(&mut self, n: usize) {
        let v = &mut self.view;
        if let Some(p) = v.panes.get_mut(v.on) { (p.eye, p.zoom, p.pan, p.fit) = (v.eye, v.zoom, v.pan, v.fit); p.tex = None; p.shown = None }
        v.on = n;
        if let Some(p) = v.panes.get(n) { (v.eye, v.zoom, v.pan, v.fit) = (p.eye, p.zoom, p.pan, p.fit) }
    }
    /// Gambar petak lain dan kembalikan tempat petak yang aktif.
    pub fn panes(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        if self.view.layout == 0 { return area }
        let rs = rects(area, self.view.layout);
        ui.painter().rect_filled(area, 0., LINE);
        for (i, r) in rs.iter().enumerate() {
            if i == self.view.on { continue }
            let resp = ui.interact(*r, ui.id().with(("viewer", i)), Sense::click_and_drag());
            if resp.is_pointer_button_down_on() || resp.clicked() { self.focus_pane(i) }
        }
        for (i, r) in rs.iter().enumerate() { if i != self.view.on { self.pane(ui, *r, i) } }
        rs[self.view.on.min(rs.len() - 1)]
    }
    fn side_key(&self, i: usize) -> Option<FrameKey> {
        let (c, p) = (self.cur()?, self.view.panes.get(i)?);
        let mut k = self.frame_key()?;
        k.rev = self.look_of(p.eye);
        k.res = self.view.res_at(c, p.zoom);
        Some(k)
    }
    /// Gambar petak lain yang perlu disiapkan. Saat memutar hanya petak aktif yang bergerak.
    pub fn sides(&self) -> Vec<(Arc<Project>, FrameKey)> {
        if self.view.layout == 0 || self.playing { return vec![] }
        (0..self.view.panes.len()).filter(|i| *i != self.view.on).filter_map(|i| Some((self.seen_from(self.view.panes[i].eye), self.side_key(i)?))).collect()
    }
    fn pane(&mut self, ui: &mut Ui, r: Rect, i: usize) {
        let Some(c) = self.cur() else { return };
        let (cs, bg) = (vec2(c.w as f32, c.h as f32), c.bg.map(|v| (v * 255.) as u8));
        let key = self.side_key(i);
        let img = key.and_then(|k| self.engine.get(&k));
        let ch = self.view.channel;
        let Some(p) = self.view.panes.get_mut(i) else { return };
        if p.fit { p.zoom = ((r.width() - 24.) / cs.x).min((r.height() - 24.) / cs.y).max(0.02); p.pan = Vec2::ZERO }
        let at = Rect::from_center_size(r.center() + p.pan, cs * p.zoom);
        if let (Some(k), Some(im)) = (key, img) {
            if p.shown != Some((k, ch)) {
                let im = crate::viewer::channel(&im, ch, Some(bg));
                match &mut p.tex { Some(t) => t.set(im, egui::TextureOptions::LINEAR), None => p.tex = Some(ui.ctx().load_texture(format!("pane{i}"), im, egui::TextureOptions::LINEAR)) }
                p.shown = Some((k, ch));
            }
        }
        let (eye, z) = (p.eye, p.zoom as f64);
        let pt = ui.painter_at(r);
        pt.rect_filled(r, 0., BG);
        pt.rect_filled(at, 0., Color32::from_rgb(bg[0], bg[1], bg[2]));
        if let Some(t) = &p.tex { pt.image(t.id(), at, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE); }
        pt.rect_stroke(at, 0., Stroke::new(1f32, LINE));
        let to = |q: [f64; 2]| pos2(at.left() + (q[0] * z) as f32, at.top() + (q[1] * z) as f32);
        let p = self.seen_from(eye);
        if let Some(c) = self.comp.and_then(|i| p.comp(i)) { self.wires(&pt, &p, c, eye, &to) }
        label(&pt, r, VIEWS[eye], false);
    }
    /// Nama tampilan di pojok petak aktif.
    pub fn pane_label(&self, pt: &egui::Painter, area: Rect) {
        if self.view.layout > 0 || self.view.eye > 0 { label(pt, area, VIEWS[self.view.eye], self.view.layout > 0) }
    }
    /// Garis tepi layer 3D terpilih, kamera, dan lampu.
    pub fn wires(&self, pt: &egui::Painter, p: &Project, c: &Comp, eye: usize, to: &dyn Fn([f64; 2]) -> Pos2) {
        if !self.view.overlay || self.playing { return }
        let (t, k) = (self.time, camera_view(p, c, self.time));
        let f = |w: DVec3| k.project(w).map(to);
        let line = |a: DVec3, b: DVec3, s: Stroke| if let (Some(a), Some(b)) = (f(a), f(b)) { pt.line_segment([a, b], s); };
        for l in c.layers.iter().filter(|l| l.is_3d() && l.active(t) && l.visible) {
            let on = self.sel.contains(&l.id);
            let col = LABELS[l.color as usize % 10].gamma_multiply(if on { 1.4 } else { 0.8 });
            let m = layer_matrix(p, c, l, t);
            let o = m.transform_point3(DVec3::ZERO);
            match l.kind {
                LayerKind::Camera if eye > 0 => {
                    let mut real = c.clone();
                    real.eye = None;
                    let v = camera_view(p, &real, t);
                    if v.pos.distance(o) > 1. && l.parent.is_none() { continue }
                    let inv = v.view.inverse();
                    let (w, h) = (c.w as f64 / 2., c.h as f64 / 2.);
                    let q = [[-w, -h], [w, -h], [w, h], [-w, h]].map(|q| inv.transform_point3(DVec3::new(q[0], q[1], v.zoom)));
                    for i in 0..4 { line(o, q[i], Stroke::new(1f32, col.gamma_multiply(0.7))); line(q[i], q[(i + 1) % 4], Stroke::new(1f32, col)) }
                    if let Some(o) = f(o) { pt.text(o, Align2::CENTER_CENTER, ic::VIDEO_CAMERA, sans(18.), if on { TEXT } else { col }); }
                }
                LayerKind::Light => if let Some(o) = f(o) { pt.text(o, Align2::CENTER_CENTER, ic::LIGHTBULB, sans(20.), if on { TEXT } else { col }); },
                _ if (on || eye > 0) && l.is_visual() => {
                    let s = p.layer_size(c, l);
                    if s[0] > 0. && !matches!(l.kind, LayerKind::Shape | LayerKind::Text) {
                        let q = [[0., 0.], [s[0], 0.], s, [0., s[1]]].map(|q| m.transform_point3(DVec3::new(q[0], q[1], 0.)));
                        for i in 0..4 { line(q[i], q[(i + 1) % 4], Stroke::new(1f32, col)) }
                    }
                }
                _ => {}
            }
        }
    }
    /// Kamera atau lampu di bawah kursor pada tampilan 3D.
    pub fn icon_at(&self, p: &Project, c: &Comp, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2) -> Option<u64> {
        let k = camera_view(p, c, self.time);
        c.layers.iter().filter(|l| !l.lock && l.visible && l.active(self.time) && (l.kind == LayerKind::Light || l.kind == LayerKind::Camera && self.view.eye > 0)).find(|l| k.project(layer_matrix(p, c, l, self.time).transform_point3(DVec3::ZERO)).is_some_and(|q| to(q).distance(m) < 12.)).map(|l| l.id)
    }

    // ---------- Gizmo ----------
    /// (pusat dunia, tiga sumbu, panjang) gizmo layer 3D terpilih.
    fn gizmo(&self, p: &Project, c: &Comp, k: &CameraView) -> Option<(u64, DVec3, [DVec3; 3], f64)> {
        let [id] = self.sel[..] else { return None };
        if self.view.layer.is_some() || !matches!(self.tool, Tool::Select | Tool::Rotate) || !self.view.overlay { return None }
        let l = c.layer(id).filter(|l| l.is_3d() && !l.lock && l.active(self.time))?;
        if self.view.eye == 0 && l.kind == LayerKind::Camera { return None }
        let m = layer_matrix(p, c, l, self.time);
        let a = if l.is_visual() || l.kind == LayerKind::Null { l.tr("anchor").at(l.local(self.time)).v3() } else { [0.; 3] };
        let o = m.transform_point3(DVec3::from_array(a));
        let ax = match self.view.axis {
            1 => [DVec3::X, DVec3::Y, DVec3::Z],
            2 => { let i = k.view.inverse(); [DVec3::X, DVec3::Y, DVec3::Z].map(|a| i.transform_vector3(a).normalize_or(a)) }
            _ => [m.x_axis, m.y_axis, m.z_axis].map(|a| a.truncate().normalize_or(DVec3::Z)),
        };
        let z = k.view.transform_point3(o).z;
        (z > 1.).then(|| (id, o, ax, 74. * z / k.zoom / self.view.zoom as f64))
    }
    pub fn gizmo_draw(&self, pt: &egui::Painter, p: &Project, c: &Comp, m: Option<Pos2>, to: &dyn Fn([f64; 2]) -> Pos2) {
        let k = camera_view(p, c, self.time);
        let Some((_, o, ax, len)) = self.gizmo(p, c, &k) else { return };
        let f = |w: DVec3| k.project(w).map(to);
        let hot = m.and_then(|m| self.gizmo_hit(p, c, m, to)).map(|h| h.1);
        let Some(q) = f(o) else { return };
        for i in 0..3 {
            let col = if hot == Some(i) { TEXT } else { AX[i] };
            if self.tool == Tool::Rotate {
                let v: Vec<Pos2> = ring(o, ax, i, len).into_iter().filter_map(f).collect();
                pt.add(Shape::closed_line(v, Stroke::new(if hot == Some(i) { 3f32 } else { 2f32 }, col)));
            } else if let Some(e) = f(o + ax[i] * len) {
                // Sumbu yang mengarah ke mata tidak bisa ditarik, jadi cukup titik.
                if e.distance(q) < 9. { pt.circle_filled(q, 4., col); continue }
                let d = (e - q).normalized();
                pt.line_segment([q, e], Stroke::new(2.5f32, col));
                pt.add(Shape::convex_polygon(vec![e + d * 9., e + d.rot90() * 5., e - d.rot90() * 5.], col, Stroke::NONE));
                pt.text(e + d * 18., Align2::CENTER_CENTER, ["X", "Y", "Z"][i], mono(10.), col);
            }
        }
    }
    /// (layer, sumbu, arah dunia, pusat) di bawah kursor.
    pub fn gizmo_hit(&self, p: &Project, c: &Comp, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2) -> Option<(u64, usize, DVec3, DVec3)> {
        let k = camera_view(p, c, self.time);
        let (id, o, ax, len) = self.gizmo(p, c, &k)?;
        let f = |w: DVec3| k.project(w).map(to);
        let near = |a: Pos2, b: Pos2| { let d = b - a; let u = ((m - a).dot(d) / d.length_sq().max(1e-6)).clamp(0., 1.); (a + d * u).distance(m) };
        let q = f(o)?;
        (0..3).filter_map(|i| {
            let d = if self.tool == Tool::Rotate {
                let v: Vec<Pos2> = ring(o, ax, i, len).into_iter().filter_map(f).collect();
                v.windows(2).map(|w| near(w[0], w[1])).fold(f32::MAX, f32::min)
            } else {
                let e = f(o + ax[i] * len)?;
                if e.distance(q) < 9. { return None }
                // Pangkalnya dibiarkan untuk menyeret layer bebas.
                near(q + (e - q).normalized() * 12., e + (e - q).normalized() * 9.)
            };
            (d < 7.).then_some((i, d))
        }).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| (id, i, ax[i], o))
    }
    /// Geser layer sepanjang sumbu dunia `dir` sesuai geseran `d` piksel komposisi.
    pub fn gizmo_move(&mut self, p: &Project, c: &Comp, id: u64, dir: DVec3, o: DVec3, p0: [f64; 3], d: [f64; 2], whole: bool) {
        let k = camera_view(p, c, self.time);
        let h = k.view.transform_point3(o).z.abs().max(1.) / k.zoom;
        let (Some(a), Some(b)) = (k.project(o), k.project(o + dir * h)) else { return };
        let v = [(b[0] - a[0]) / h, (b[1] - a[1]) / h];
        let n = v[0] * v[0] + v[1] * v[1];
        if n < 1e-9 { return }
        let mut s = (d[0] * v[0] + d[1] * v[1]) / n;
        if whole { s = (s / 10.).round() * 10. }
        let Some(l) = c.layer(id) else { return };
        let par = l.parent.and_then(|x| c.layer(x)).map_or(glam::DMat4::IDENTITY, |x| layer_matrix(p, c, x, self.time));
        let q = DVec3::from_array(p0) + par.inverse().transform_vector3(dir * s);
        let (q, t) = (q.to_array().map(|x| (x * 10.).round() / 10.), self.time);
        self.edit_layers("Move Layer", true, &[id], |l| { let lt = l.local(t); l.tr_mut("position").set(lt, Value::V3(q)) });
    }
    /// Alat kamera pada tampilan selain Active Camera.
    pub fn eye_drag(&mut self, e0: Eye, d: Vec2) {
        let i = self.view.eye;
        let z = self.view.zoom as f64;
        let [r, b, _] = axes(i, &e0);
        let mut e = e0;
        match self.tool {
            Tool::Orbit if i >= 7 => { e.yaw = e0.yaw - d.x as f64 * 0.35; e.pitch = (e0.pitch + d.y as f64 * 0.35).clamp(-89., 89.) }
            Tool::Dolly => e.scale = (e0.scale * (-d.y as f64 * 0.006).exp()).clamp(0.002, 50.),
            _ => e.target = e0.target - (r * d.x as f64 + b * d.y as f64) / z / e0.scale,
        }
        self.view.eyes[i] = e;
    }
}
/// Komposisi yang hanya memperlihatkan layer `id` di ruangnya sendiri.
fn alone(c: &mut Comp, id: u64, size: [f64; 2], raw: bool) {
    (c.w, c.h) = (size[0].round().clamp(2., 16384.) as u32, size[1].round().clamp(2., 16384.) as u32);
    c.bg = [0.; 3];
    for l in &mut c.layers {
        (l.visible, l.solo) = (l.id == id, false);
        if l.id != id { continue }
        (l.parent, l.matte, l.three_d, l.motion_blur, l.collapse, l.guide, l.blend, l.orient) = (None, None, false, false, false, false, Blend::Normal, 0);
        for (k, v) in [("anchor", Value::V3([0.; 3])), ("position", Value::V3([0.; 3])), ("scale", Value::V3([100.; 3])), ("rotation", Value::Num(0.)), ("opacity", Value::Num(100.))] {
            let p = l.tr_mut(k);
            p.keys.clear();
            (p.expr, p.split, p.value) = (None, None, v);
        }
        if raw { l.fx_on = false; if let Some(m) = l.root.child_mut("masks") { for n in &mut m.items { if let Node::Group(g) = n { g.enabled = false } } } }
    }
}
fn ring(o: DVec3, ax: [DVec3; 3], i: usize, len: f64) -> Vec<DVec3> {
    let (a, b) = (ax[(i + 1) % 3], ax[(i + 2) % 3]);
    (0..=48).map(|k| { let (s, c) = (k as f64 / 48. * std::f64::consts::TAU).sin_cos(); o + (a * c + b * s) * len }).collect()
}
fn label(pt: &egui::Painter, r: Rect, n: &str, on: bool) {
    let g = pt.layout_no_wrap(n.into(), sans(11.), TEXT);
    let b = Rect::from_min_size(r.left_top() + vec2(8., 8.), g.size() + vec2(12., 6.));
    pt.rect_filled(b, 3., Color32::from_black_alpha(150));
    pt.galley(b.min + vec2(6., 3.), g, TEXT);
    if on { pt.rect_stroke(r.shrink(1.), 0., Stroke::new(2f32, EMBER)); }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tampilan_ortografis_sesuai_arahnya() {
        let mut c = Comp::new(1000, 1000, 30., 1.);
        let p = Project::default();
        let mut e = eyes();
        let mut see = |i: usize, w: [f64; 3]| { c.eye = Some(to_view(i, &e[i], &c)); camera_view(&p, &c, 0.).project(DVec3::from_array(w)).unwrap().map(|v| (v - 500.).round()) };
        assert_eq!(see(1, [100., 50., 900.]), [100., 50.]);
        // Top: ke kanan tetap X, yang jauh (Z besar) di atas.
        assert_eq!(see(3, [100., 0., 200.]), [100., -200.]);
        // Left: yang dekat kamera (Z negatif) di kanan.
        assert_eq!(see(2, [0., 50., -200.]), [200., 50.]);
        assert_eq!(see(5, [0., 50., -200.]), [-200., 50.]);
        assert_eq!(see(4, [100., 50., 0.]), [-100., 50.]);
        for a in 1..10 { let [r, d, f] = axes(a, &e[a]); assert!((r.cross(d) - f).length() < 1e-9 && r.is_normalized(), "{a}") }
        // Custom View dari atas: lantai di belakang tampak lebih tinggi.
        e[9].yaw = 0.;
        c.eye = Some(to_view(9, &e[9], &c));
        assert!(camera_view(&p, &c, 0.).project(DVec3::new(0., 0., 300.)).unwrap()[1] < 500.);
    }
}
