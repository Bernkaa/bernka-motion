use crate::state::*;
use crate::theme::*;
use crate::widgets::icon_button;
use bm_core::eval::{camera_view, layer_matrix, Params};
use bm_core::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use egui_phosphor::regular as ic;
use glam::{DMat3, DMat4, DVec3, DVec4};

pub struct View {
    pub draw: crate::more::DrawOpt,
    pub zoom: f32,
    pub pan: Vec2,
    pub fit: bool,
    /// 0 = otomatis mengikuti zoom, selain itu pembagi.
    pub res: u32,
    pub guides: bool,
    pub grid: bool,
    pub overlay: bool,
    pub channel: usize,
    pub checker: bool,
    /// Show Rulers, Show Guides, Snap to Guides, Lock Guides, Snap to Grid, dan panel Info.
    pub rulers: bool,
    pub lines: bool,
    pub snap_lines: bool,
    pub lock_lines: bool,
    pub snap_grid: bool,
    /// Tampilan 3D petak aktif (lihat `views::VIEWS`), susunan petak, dan sumbu gizmo.
    pub eye: usize,
    pub eyes: [crate::views::Eye; 10],
    pub layout: usize,
    pub panes: Vec<crate::views::Pane>,
    pub on: usize,
    pub axis: usize,
    /// Panel Layer: layer yang dibuka sendirian, dan apakah mask serta efeknya disembunyikan.
    pub layer: Option<u64>,
    /// Fast Previews: 0 Off, 1 Adaptive Resolution, 2 Draft, 3 Wireframe.
    pub fast: usize,
    pub raw: bool,
    /// Region of Interest: kiri, atas, kanan, bawah dalam piksel komposisi.
    pub roi: Option<[f64; 4]>,
    /// Tempat gambar komposisi di layar.
    pub img: Rect,
    /// Garis bantu yang sedang ditarik: (indeks lama, tegak, letak).
    line: Option<(Option<usize>, bool, f64)>,
    tex: Option<egui::TextureHandle>,
    snap: Option<egui::TextureHandle>,
    shown: Option<(crate::engine::FrameKey, usize, Option<[u8; 3]>)>,
    drag: Option<Drag>,
    /// Path yang sedang digambar: (layer, prop).
    pub pen: Option<(u64, u64)>,
    pub verts: crate::pathed::Verts,
    pub text: Option<crate::textedit::TextEd>,
    pub area: Rect,
}
impl Default for View {
    fn default() -> Self {
        View { draw: Default::default(), zoom: 0.5, pan: Vec2::ZERO, fit: true, res: 0, guides: false, grid: false, overlay: true, channel: 0, checker: false, rulers: false, lines: true, snap_lines: true, lock_lines: false, snap_grid: false, eye: 0, eyes: crate::views::eyes(), layout: 0, panes: vec![], on: 0, axis: 0, layer: None, fast: 1, raw: false, roi: None, img: Rect::ZERO, line: None, tex: None, snap: None, shown: None, drag: None, pen: None, text: None, verts: Default::default(), area: Rect::ZERO }
    }
}
impl View {
    /// Pengguna sedang menyeret sesuatu di viewer.
    pub fn busy(&self) -> bool { self.drag.is_some() }
    /// Skala render x1000 untuk komposisi ini.
    pub fn res_for(&self, c: &Comp) -> u32 {
        // Kartu grafis dasar menerima tekstur paling besar 8192 piksel.
        self.res_at(c, self.zoom)
    }
    pub fn res_at(&self, c: &Comp, zoom: f32) -> u32 {
        self.want_res(zoom).min(8_000_000 / c.w.max(c.h).max(1))
    }
    fn want_res(&self, zoom: f32) -> u32 {
        match self.res {
            0 => [1., 0.5, 1. / 3., 0.25].into_iter().rev().find(|r| *r >= zoom * 0.95).map_or(1000, |r| (r * 1000f32) as u32),
            d => 1000 / d,
        }
    }
}
#[derive(Clone)]
enum Drag {
    Pan,
    Move { start: [f64; 2], pos: Vec<(u64, [f64; 3])>, moved: bool },
    Scale { id: u64, anchor: [f64; 2], start: [f64; 2], scale: [f64; 3], axes: [bool; 2] },
    Rotate { id: u64, center: Pos2, from: f64, rot: f64 },
    Anchor { id: u64, a0: [f64; 3], p0: [f64; 3] },
    Draw { start: [f64; 2] },
    Vertex { layer: u64, prop: u64, i: usize, part: u8 },
    PointParam { layer: u64, prop: u64 },
    Brush { add: bool, pts: Vec<[f64; 2]> },
    Pin { layer: u64, pin: u64, prop: u64 },
    /// Putar atau ubah skala pin: pusat, nilai awal, sudut atau jarak awal.
    PinTurn { layer: u64, pin: u64, o: [f64; 2], size: bool, v0: f64, a0: f64, last: f64 },
    /// Keyframe (0) atau gagang masuk (1) dan keluar (2) pada lintasan gerak.
    Path { id: u64, i: usize, part: u8, start: [f64; 2], v: [f64; 3], ti: [f64; 3], to: [f64; 3] },
    Surface { layer: u64, fx: u64, i: usize },
    Box3 { start: [f64; 2] },
    Object { start: [f64; 2], add: bool },
    Verts(crate::pathed::PDrag),
    Text,
    TextBox(crate::textedit::BoxDrag),
    Paint,
    Sketch,
    Axis { id: u64, dir: DVec3, o: DVec3, p0: [f64; 3], start: [f64; 2] },
    Ring { id: u64, ax: usize, center: Pos2, last: f64, sum: f64, v0: f64, sign: f64 },
    Eye(crate::views::Eye),
    Feather { layer: u64, mask: u64, i: usize },
    Roi { start: [f64; 2] },
    Cam { id: u64, pos: DVec3, tgt: DVec3, m: Pos2 },
}
/// Pemetaan bidang layer ↔ piksel komposisi.
#[derive(Clone, Copy)]
pub struct Plane(DMat3, DMat3);
impl Plane {
    pub fn new(p: &Project, c: &Comp, l: &Layer, t: f64) -> Plane {
        let m = layer_matrix(p, c, l, t);
        let h = if l.is_3d() {
            let k = camera_view(p, c, t);
            let v = k.view * m;
            let f = |q: DVec4| DVec3::new(k.zoom * q.x + k.center[0] * q.z, k.zoom * q.y + k.center[1] * q.z, q.z);
            DMat3::from_cols(f(v.x_axis), f(v.y_axis), f(v.w_axis))
        } else {
            let f = |q: DVec4, w| DVec3::new(q.x, q.y, w);
            DMat3::from_cols(f(m.x_axis, 0.), f(m.y_axis, 0.), f(m.w_axis, 1.))
        };
        Plane(h, h.inverse())
    }
    fn ap(m: DMat3, p: [f64; 2]) -> Option<[f64; 2]> {
        let v = m * DVec3::new(p[0], p[1], 1.);
        (v.z.abs() > 1e-9 && v.is_finite()).then(|| [v.x / v.z, v.y / v.z])
    }
    pub fn fwd(&self, p: [f64; 2]) -> Option<[f64; 2]> {
        let v = self.0 * DVec3::new(p[0], p[1], 1.);
        (v.z > 1e-6).then(|| [v.x / v.z, v.y / v.z])
    }
    pub fn inv(&self, p: [f64; 2]) -> Option<[f64; 2]> {
        Self::ap(self.1, p)
    }
}

/// Ruang tempat properti Position hidup: ruang induk, dilihat lewat kamera bila 3D.
pub struct PathSpace {
    par: DMat4,
    cam: Option<bm_core::eval::CameraView>,
}
impl PathSpace {
    pub fn new(p: &Project, c: &Comp, l: &Layer, t: f64) -> PathSpace {
        PathSpace { par: l.parent.and_then(|x| c.layer(x)).map_or(DMat4::IDENTITY, |x| layer_matrix(p, c, x, t)), cam: l.is_3d().then(|| camera_view(p, c, t)) }
    }
    fn fwd(&self, v: [f64; 3]) -> Option<[f64; 2]> {
        let w = self.par.transform_point3(DVec3::new(v[0], v[1], if self.cam.is_some() { v[2] } else { 0. }));
        match &self.cam { Some(k) => k.project(w), None => Some([w.x, w.y]) }
    }
    /// Geser titik `v` sejauh `d` piksel komposisi; pada 3D di bidang sejajar kamera.
    pub fn shift(&self, v: [f64; 3], d: [f64; 2]) -> DVec3 {
        let mut w = DVec3::new(d[0], d[1], 0.);
        if let Some(k) = &self.cam {
            let z = k.view.transform_point3(self.par.transform_point3(DVec3::from_array(v))).z.max(1.);
            w = k.view.inverse().transform_vector3(w * z / k.zoom);
        }
        DVec3::from_array(v) + self.par.inverse().transform_vector3(w)
    }
}

impl App {
    /// Kotak isi layer dalam ruang layer.
    pub fn layer_bounds(&mut self, id: u64) -> Option<[f64; 4]> {
        let p = self.proj.clone();
        let c = p.comp(self.comp?)?;
        let l = c.layer(id)?;
        if !matches!(l.kind, LayerKind::Shape | LayerKind::Text) {
            let s = p.layer_size(c, l);
            return Some([0., 0., s[0], s[1]]);
        }
        let f = c.frame_of(self.time);
        if let Some((r, g, b)) = self.bounds.get(&id) {
            if *r == self.rev && *g == f {
                return *b;
            }
        }
        let rn = bm_render::Renderer::new(&p, &bm_render::NoMedia, &self.engine.content);
        let b = rn.layer_content(c, l, self.time, 0.5, 0, Some(0)).map(|b| {
            let s = b.scale as f64;
            [(b.ox as f64 + 1.) / s, (b.oy as f64 + 1.) / s, (b.ox as f64 + b.w as f64 - 1.) / s, (b.oy as f64 + b.h as f64 - 1.) / s]
        });
        self.bounds.insert(id, (self.rev, f, b));
        b
    }
    fn hit(&mut self, q: [f64; 2]) -> Option<u64> {
        let p = self.vproj();
        let c = p.comp(self.comp?)?;
        let solo = c.layers.iter().any(|l| l.solo);
        let t = self.time;
        for l in c.layers.iter().filter(|l| l.active(t) && !l.lock && !l.adjustment && if solo { l.solo } else { l.visible } && !matches!(l.kind, LayerKind::Camera | LayerKind::Light)) {
            let (Some(b), Some(x)) = (self.layer_bounds(l.id), Plane::new(&p, c, l, self.time).inv(q)) else { continue };
            if x[0] >= b[0] && x[0] <= b[2] && x[1] >= b[1] && x[1] <= b[3] {
                return Some(l.id);
            }
        }
        None
    }

    pub fn viewer(&mut self, ui: &mut Ui) {
        let full = ui.available_rect_before_wrap();
        let foot = Rect::from_min_max(pos2(full.left(), full.bottom() - 32.), full.max);
        let area = Rect::from_min_max(full.min, pos2(full.right(), foot.top()));
        if self.foot.is_some() { return self.footage_view(ui, full) }
        self.viewer_footer(ui, foot);
        let area = if self.cur().is_some() { self.panes(ui, area) } else { area };
        self.view.area = area;
        ui.painter().rect_filled(area, 0., BG);
        let p = self.vproj();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return self.welcome(ui, area) };
        let cs = vec2(c.w as f32, c.h as f32);
        // Beri ruang untuk bilah alat supaya tidak menutupi gambar.
        let stage = if matches!(self.tool, Tool::Roto | Tool::Puppet | Tool::Points | Tool::Brush | Tool::Clone | Tool::Eraser | Tool::Liquify) { Rect::from_min_max(area.min + vec2(0., 36.), area.max) } else { area };
        if self.view.fit {
            let k = ((stage.width() - 40.) / cs.x).min((stage.height() - 40.) / cs.y).max(0.02);
            self.view.zoom = k;
            self.view.pan = Vec2::ZERO;
        }
        let resp = ui.interact(area, ui.id().with(("viewer", self.view.on)), Sense::click_and_drag());
        // Zoom di posisi kursor.
        if resp.hovered() {
            let (sc, zd, m) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.pointer.hover_pos()));
            let f = zd * (sc.y * 0.003).exp();
            if (f - 1.).abs() > 1e-4 {
                if let Some(m) = m {
                    let ctr = stage.center() + self.view.pan;
                    let z = (self.view.zoom * f).clamp(0.02, 32.);
                    self.view.pan += (m - ctr) * (1. - z / self.view.zoom);
                    self.view.zoom = z;
                    self.view.fit = false;
                }
            }
        }
        let img = Rect::from_center_size(stage.center() + self.view.pan, cs * self.view.zoom);
        self.view.img = img;
        let pt = ui.painter_at(area);
        let bg = c.bg.map(|v| (v * 255.) as u8);
        pt.rect_filled(img, 0., Color32::from_rgb(bg[0], bg[1], bg[2]));
        if self.view.checker {
            let v = img.intersect(area);
            let n = 10.;
            let (mut y, mut j) = (v.top(), 0);
            while y < v.bottom() {
                let (mut x, mut i) = (v.left(), 0);
                while x < v.right() {
                    if (i + j) % 2 == 0 {
                        pt.rect_filled(Rect::from_min_size(pos2(x, y), vec2(n, n)).intersect(v), 0., Color32::from_gray(70));
                    }
                    x += n;
                    i += 1;
                }
                y += n;
                j += 1;
            }
        }
        // Ambil frame yang siap; sambil menunggu, frame lama tetap tampil.
        if let Some(k) = self.frame_key() {
            // Saat memutar, tampilkan frame terbaru yang sudah siap walau sedikit tertinggal.
            let back = if self.playing && !self.every_frame { (c.fps * 2.) as i64 } else { 0 };
            let k = self.engine.near(&k, back).map_or(k, |x| x.0);
            // Kecuali di atas papan catur, latar disatukan sebelum gambar dikecilkan: menyaring gambar
            // tembus pandang memberi garis terang di tepi objek.
            let want = (k, self.view.channel, (!self.view.checker).then_some(bg));
            if self.view.shown != Some(want) {
                if let Some(i) = self.engine.get(&k) {
                    let i = channel(&i, self.view.channel, want.2);
                    let o = egui::TextureOptions { magnification: egui::TextureFilter::Nearest, minification: egui::TextureFilter::Linear, ..Default::default() };
                    match &mut self.view.tex { Some(t) => t.set(i, o), None => self.view.tex = Some(ui.ctx().load_texture("frame", i, o)) }
                    self.view.shown = Some(want);
                    if self.playing { self.shown.push_back(std::time::Instant::now()) }
                }
            }
        }
        let snap = self.snapshot_keys(ui.ctx());
        if snap.is_none() { self.view.snap = None }
        if let Some(i) = snap {
            // Snapshot menggantikan gambar selama tombolnya ditahan.
            let t = self.view.snap.get_or_insert_with(|| ui.ctx().load_texture("snapshot", i, egui::TextureOptions::LINEAR));
            pt.image(t.id(), img, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
        } else if let (Some(t), Some(s)) = (&self.view.tex, &self.view.shown) {
            if Some(s.0.comp) == self.comp {
                pt.image(t.id(), img, Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)), Color32::WHITE);
            }
        }
        pt.rect_stroke(img, 0., Stroke::new(1f32, LINE));
        if let Some(r) = self.view.roi { let f = |x: f64, y: f64| img.min + vec2(x as f32, y as f32) * self.view.zoom; crate::paint::dim(&pt, img, Rect::from_min_max(f(r[0], r[1]), f(r[2], r[3]))) }
        let z = self.view.zoom as f64;
        let to = |q: [f64; 2]| pos2(img.left() + (q[0] * z) as f32, img.top() + (q[1] * z) as f32);
        let from = |m: Pos2| [((m.x - img.left()) as f64) / z, ((m.y - img.top()) as f64) / z];
        if self.view.grid {
            let m = &self.prefs.more;
            let (step, sub, k) = (m.grid_px.max(4.), m.grid_sub.max(1), Color32::from_rgb(m.grid_color[0], m.grid_color[1], m.grid_color[2]));
            let d = step / sub as f64;
            // Anak garis disembunyikan saat terlalu rapat di layar.
            let fine = d * z > 5.;
            for ax in 0..2 {
                let end = [c.w as f64, c.h as f64][ax];
                let other = [c.h as f64, c.w as f64][ax];
                let mut i = 1;
                while i as f64 * d < end && i < 4000 {
                    let (v, big) = (i as f64 * d, i % sub == 0);
                    if big || fine { let q = |o: f64| if ax == 0 { to([v, o]) } else { to([o, v]) }; pt.line_segment([q(0.), q(other)], Stroke::new(1f32, k.gamma_multiply(if big { 0.45 } else { 0.18 }))); }
                    i += 1;
                }
            }
        }
        if self.view.guides {
            for k in [0.05, 0.1] {
                let (w, h) = (c.w as f64, c.h as f64);
                pt.rect_stroke(Rect::from_two_pos(to([w * k, h * k]), to([w * (1. - k), h * (1. - k)])), 0., Stroke::new(1f32, Color32::from_white_alpha(90)));
            }
            let m = to([c.w as f64 / 2., c.h as f64 / 2.]);
            pt.line_segment([m - vec2(8., 0.), m + vec2(8., 0.)], Stroke::new(1f32, Color32::from_white_alpha(120)));
            pt.line_segment([m - vec2(0., 8.), m + vec2(0., 8.)], Stroke::new(1f32, Color32::from_white_alpha(120)));
        }
        if self.view.overlay && !self.playing {
            self.overlay(&pt, &p, c, &to);
            self.wires(&pt, &p, c, self.view.eye, &to);
            self.verts_overlay(&pt, &p, c, &to);
            self.feather_draw(&pt, &p, c, &to);
            self.gizmo_draw(&pt, &p, c, resp.hover_pos(), &to);
        }
        if !self.playing { self.vfx_overlay(&pt, &p, c, &to) }
        if !self.playing { self.text_overlay(ui.ctx(), &pt, &p, c, &to) }
        self.tools(ui, &resp, &p, c, &to, &from);
        self.guide_lines(ui, &pt, c, area, &to, &from);
        self.pane_label(&pt, area);
        self.layer_bar(ui.ctx(), area);
        self.vfx_bar(ui.ctx(), area);
        self.paint_bar(ui.ctx(), area);
        if let Some(e) = self.engine.error.lock().unwrap().clone() {
            pt.text(area.left_top() + vec2(12., 10.), Align2::LEFT_TOP, e, sans(12.), ROSE);
        }
    }

    fn welcome(&mut self, ui: &mut Ui, area: Rect) {
        let recent: Vec<_> = self.prefs.recent.iter().filter(|p| p.is_file()).take(4).cloned().collect();
        let w = (area.width() - 32.).min(560.);
        let h = (330. + if recent.is_empty() { 0. } else { 40. + recent.len() as f32 * 30. }).min(area.height() - 16.);
        let mut b = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(area.center(), vec2(w, h))));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(&mut b, |ui| {
            ui.label(egui::RichText::new("Mau buat apa hari ini?").font(sans(24.)));
            ui.label(egui::RichText::new("Pilih ukuran kanvas. Semuanya bisa diubah nanti.").color(MUTED));
            ui.add_space(10.);
            let gap = 10.;
            let cw = (w - 3. * gap - 12.) / 4.;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (n, d, cwid, chei) in [("Landscape", "1920 x 1080", 1920u32, 1080u32), ("TikTok, Reels", "1080 x 1920", 1080, 1920), ("Instagram Feed", "1080 x 1350", 1080, 1350), ("Custom", "Composition Settings", 0, 0)] {
                    let (r, resp) = ui.allocate_exact_size(vec2(cw, 132.), Sense::click());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{n}, {d}")));
                    let hot = resp.hovered() || resp.has_focus();
                    let pt = ui.painter();
                    pt.rect(r, 8., if hot { HOVER } else { RAISED }, Stroke::new(1f32, if hot { EMBER } else { LINE }));
                    let c = pos2(r.center().x, r.top() + 46.);
                    if cwid > 0 {
                        let k = 56. / cwid.max(chei) as f32;
                        pt.rect(Rect::from_center_size(c, vec2(cwid as f32, chei as f32) * k), 3., BG, Stroke::new(1.5f32, if hot { EMBER } else { MUTED }));
                    } else {
                        pt.text(c, Align2::CENTER_CENTER, ic::SLIDERS_HORIZONTAL, sans(30.), if hot { EMBER } else { MUTED });
                    }
                    pt.text(pos2(c.x, r.bottom() - 34.), Align2::CENTER_CENTER, n, sans(13.), TEXT);
                    pt.text(pos2(c.x, r.bottom() - 16.), Align2::CENTER_CENTER, d, sans(11.), MUTED);
                    if resp.clicked() {
                        let mut f = self.comp_form(None);
                        if cwid == 0 { self.dialog = Some(Dialog::Comp(f)); continue }
                        (f.c.w, f.c.h) = (cwid, chei);
                        let mut id = 0;
                        self.edit("New Composition", false, |p| id = p.add(&f.name, ItemKind::Comp(f.c), None));
                        self.open_comp(id);
                    }
                }
            });
            ui.add_space(12.);
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(egui::RichText::new(format!("{}  Browse Templates", ic::SQUARES_FOUR)).color(BG)).fill(EMBER)).clicked() { self.open_pane(crate::dock::Pane::Library); self.search.clear() }
                if ui.button(format!("{}  Open Project...", ic::FOLDER_OPEN)).clicked() { self.run(crate::cmds::Cmd::Open, ui.ctx()) }
                if ui.button(format!("{}  Import File...", ic::DOWNLOAD_SIMPLE)).clicked() { self.run(crate::cmds::Cmd::Import, ui.ctx()) }
                if ui.button(format!("{}  Open Sample", ic::SPARKLE)).clicked() { self.open_sample() }
            });
            if !recent.is_empty() {
                ui.add_space(14.);
                ui.label(egui::RichText::new("Terakhir dibuka").color(MUTED));
                for p in recent {
                    let n = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    if ui.add(egui::Button::new(format!("{}  {n}", ic::FILM_STRIP)).frame(false)).on_hover_text(p.display().to_string()).clicked() { self.guard(After::Open(Some(p)), ui.ctx()) }
                }
            }
            ui.add_space(14.);
            ui.label(egui::RichText::new("Anda juga bisa menyeret video, gambar, atau musik ke jendela ini.").color(MUTED));
        });
    }
    pub fn open_sample(&mut self) {
        match Project::from_json(include_str!("../../../examples/pembuka.bmotion")) {
            Ok(p) => self.reset(p),
            Err(e) => self.err(e),
        }
    }

    fn viewer_footer(&mut self, ui: &mut Ui, r: Rect) {
        ui.painter().rect_filled(r, 0., PANEL);
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink2(vec2(8., 3.))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let Some(c) = self.cur().cloned() else { return };
        let z = (self.view.zoom * 100.).round();
        egui::ComboBox::from_id_salt("zoom").selected_text(if self.view.fit { format!("Fit {z}%") } else { format!("{z}%") }).width(80.).show_ui(&mut u, |ui| {
            if ui.selectable_label(self.view.fit, "Fit").clicked() {
                self.view.fit = true;
            }
            for k in [25, 50, 100, 200, 400, 800] {
                if ui.selectable_label(false, format!("{k}%")).clicked() {
                    self.view.zoom = k as f32 / 100.;
                    self.view.fit = false;
                    self.view.pan = Vec2::ZERO;
                }
            }
        });
        let names = ["Auto", "Full", "1/2", "1/3", "1/4"];
        egui::ComboBox::from_id_salt("res").selected_text(names[self.view.res as usize]).width(80.).show_ui(&mut u, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.selectable_value(&mut self.view.res, i as u32, *n);
            }
        }).response.on_hover_text("Resolution/Down Sample Factor");
        egui::ComboBox::from_id_salt("ch").selected_text(["RGB", "R", "G", "B", "Alpha"][self.view.channel]).width(56.).show_ui(&mut u, |ui| {
            for (i, n) in ["RGB", "R", "G", "B", "Alpha"].iter().enumerate() {
                ui.selectable_value(&mut self.view.channel, i, *n);
            }
        });
        for (i, v, t) in [(ic::CHECKERBOARD, &mut self.view.checker, "Toggle Transparency Grid"), (ic::GRID_FOUR, &mut self.view.grid, "Grid"), (ic::FRAME_CORNERS, &mut self.view.guides, "Title/Action Safe"), (ic::BOUNDING_BOX, &mut self.view.overlay, "Show Layer Controls")] {
            if icon_button(&mut u, i, *v, t).clicked() {
                *v = !*v;
            }
        }
        if icon_button(&mut u, ic::SELECTION, self.view.roi.is_some() || self.tool == Tool::Roi, "Region of Interest").clicked() { self.run(crate::cmds::Cmd::Roi, ui.ctx()) }
        let mut eye = self.view.eye;
        egui::ComboBox::from_id_salt("eye").selected_text(crate::views::VIEWS[eye]).width(112.).height(330.).show_ui(&mut u, |ui| for (i, n) in crate::views::VIEWS.iter().enumerate() { if i == 1 || i == 7 { ui.separator(); } ui.selectable_value(&mut eye, i, *n); }).response.on_hover_text("3D View");
        if eye != self.view.eye { self.set_eye(eye) }
        let mut lay = self.view.layout;
        egui::ComboBox::from_id_salt("layout").selected_text(crate::views::LAYOUTS[lay]).width(84.).show_ui(&mut u, |ui| for (i, n) in crate::views::LAYOUTS.iter().enumerate() { ui.selectable_value(&mut lay, i, *n); }).response.on_hover_text("Select View Layout");
        if lay != self.view.layout { self.set_layout(lay) }
        u.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ms = self.engine.ms.load(std::sync::atomic::Ordering::Relaxed);
            let fps = (c.fps * 1000.).round() / 1000.;
            if self.playing {
                let now = std::time::Instant::now();
                while self.shown.front().is_some_and(|t| now.duration_since(*t).as_secs_f32() > 1.) { self.shown.pop_front(); }
                let n = self.shown.len() as f64;
                ui.label(egui::RichText::new(format!("{n:.0} / {fps} fps")).font(mono(11.)).color(if n > fps * 0.9 { MINT } else { EMBER })).on_hover_text("Gambar yang tampil per detik. Bila di bawah target, sebagian frame dilewati supaya waktunya tetap tepat. Turunkan Resolution di bawah pratinjau supaya lebih mulus");
            } else { self.shown.clear(); }
            // Di jendela sempit keterangan ini mengalah supaya tidak menimpa tombol.
            if ui.available_width() > 250. { ui.label(egui::RichText::new(format!("{ms} ms/frame   {}x{}   {fps} fps", c.w, c.h)).font(mono(11.)).color(MUTED)); }
        });
    }

    /// Geseran `dx` direkatkan supaya tepi atau tengah layer jatuh di garis bantu atau grid. Ctrl mematikannya.
    fn snap_move(&mut self, p: &Project, c: &Comp, pos: &[(u64, [f64; 3])], mut dx: [f64; 2]) -> [f64; 2] {
        let (lines, grid) = (self.view.lines && self.view.snap_lines && !c.guides.is_empty(), self.view.snap_grid && self.view.grid);
        let Some((id, v)) = pos.first().filter(|_| lines || grid) else { return dx };
        let Some(l) = c.layer(*id).filter(|l| l.parent.is_none() && !l.is_3d()) else { return dx };
        let Some(b) = self.layer_bounds(*id) else { return dx };
        let (pl, now) = (Plane::new(p, c, l, self.time), l.tr("position").at(l.local(self.time)).v3());
        let q: Vec<[f64; 2]> = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].iter().filter_map(|k| pl.fwd(*k)).collect();
        let lim = 8. / self.view.zoom as f64;
        for ax in 0..2 {
            let (lo, hi) = q.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[ax]), a.1.max(q[ax])));
            let base = v[ax] - now[ax];
            let size = [c.w as f64, c.h as f64][ax];
            let mut at: Vec<f64> = if lines { c.guides.iter().filter(|g| g.vertical == (ax == 0)).map(|g| g.at).collect() } else { vec![] };
            if grid { let d = (self.prefs.more.grid_px.max(4.) / self.prefs.more.grid_sub.max(1) as f64).max(1.); at.extend((0..=(size / d) as usize).map(|i| i as f64 * d)) }
            let best = at.iter().flat_map(|g| [lo, (lo + hi) / 2., hi].map(|e| g - (e + base + dx[ax]))).filter(|d| d.abs() < lim).min_by(|a, b| a.abs().total_cmp(&b.abs()));
            if let Some(d) = best { dx[ax] += d }
        }
        dx
    }
    /// Penggaris di tepi viewer dan garis bantu yang bisa ditarik keluar darinya.
    fn guide_lines(&mut self, ui: &mut Ui, pt: &egui::Painter, c: &Comp, area: Rect, to: &dyn Fn([f64; 2]) -> Pos2, from: &dyn Fn(Pos2) -> [f64; 2]) {
        const W: f32 = 18.;
        let (top, left) = (Rect::from_min_max(area.min, pos2(area.right(), area.top() + W)), Rect::from_min_max(pos2(area.left(), area.top() + W), pos2(area.left() + W, area.bottom())));
        let pos = ui.input(|i| i.pointer.hover_pos());
        let mut drop = false;
        if self.view.lines {
            for (i, g) in c.guides.iter().enumerate() {
                let moving = self.view.line.is_some_and(|l| l.0 == Some(i));
                let p = to([g.at, g.at]);
                if !moving { if g.vertical { pt.vline(p.x, area.y_range(), Stroke::new(1f32, SKY)) } else { pt.hline(area.x_range(), p.y, Stroke::new(1f32, SKY)) }; }
                if self.view.lock_lines || self.tool != Tool::Select { continue }
                let r = if g.vertical { Rect::from_center_size(pos2(p.x, area.center().y), vec2(6., area.height())) } else { Rect::from_center_size(pos2(area.center().x, p.y), vec2(area.width(), 6.)) };
                let r = ui.interact(r.intersect(area), ui.id().with(("guide", i)), Sense::drag());
                if r.hovered() || r.dragged() { ui.ctx().set_cursor_icon(if g.vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical }) }
                if r.drag_started() { self.view.line = Some((Some(i), g.vertical, g.at)) }
                drop |= r.drag_stopped();
            }
        }
        if self.view.rulers {
            for (r, v) in [(top, false), (left, true)] {
                pt.rect_filled(r, 0., PANEL);
                let z = self.view.zoom;
                let step = [1., 2., 5., 10., 20., 50., 100., 200., 500., 1000., 2000., 5000.].into_iter().find(|s| s * z > 50.).unwrap_or(10000.);
                let (a, b) = if v { (from(r.left_top())[1], from(r.left_bottom())[1]) } else { (from(r.left_top())[0], from(r.right_top())[0]) };
                let mut k = (a / step as f64).floor() as i64;
                while (k as f64) * step as f64 <= b {
                    let n = k as f64 * step as f64;
                    for j in 0..5 {
                        let q = to([n + j as f64 * step as f64 / 5.; 2]);
                        let h = if j == 0 { W } else { 5. };
                        if v { pt.hline(r.right() - h..=r.right(), q.y, Stroke::new(1f32, LINE)) } else { pt.vline(q.x, r.bottom() - h..=r.bottom(), Stroke::new(1f32, LINE)) };
                    }
                    let q = to([n; 2]);
                    if v { let t = pt.layout_no_wrap(format!("{n:.0}"), mono(9.), MUTED); pt.add(egui::epaint::TextShape::new(pos2(r.left() + 2., q.y - 2.), t, MUTED).with_angle(-std::f32::consts::FRAC_PI_2)); } else { pt.text(pos2(q.x + 3., r.top() + 1.), Align2::LEFT_TOP, format!("{n:.0}"), mono(9.), MUTED); }
                    k += 1;
                }
                if let Some(m) = pos.filter(|m| area.contains(*m)) { if v { pt.hline(r.x_range(), m.y, Stroke::new(1f32, EMBER)) } else { pt.vline(m.x, r.y_range(), Stroke::new(1f32, EMBER)) }; }
                // Penggaris atas menghasilkan garis mendatar, penggaris kiri garis tegak.
                let d = ui.interact(r, ui.id().with(("rul", v)), Sense::drag());
                if d.drag_started() { self.view.line = Some((None, v, 0.)); self.view.lines = true }
                drop |= d.drag_stopped();
            }
        }
        let Some((i, v, mut at)) = self.view.line else { return };
        if let Some(m) = pos { at = from(m)[if v { 0 } else { 1 }].round() }
        self.view.line = Some((i, v, at));
        let q = to([at; 2]);
        if v { pt.vline(q.x, area.y_range(), Stroke::new(1f32, EMBER)) } else { pt.hline(area.x_range(), q.y, Stroke::new(1f32, EMBER)) };
        if let Some(m) = pos { pt.text(m + vec2(10., -8.), Align2::LEFT_BOTTOM, format!("{at:.0} px"), mono(11.), TEXT); }
        if drop || !ui.input(|i| i.pointer.any_down()) {
            self.view.line = None;
            // Dilepas di atas penggaris atau di luar viewer: garisnya dibuang.
            let gone = pos.is_none_or(|m| !area.contains(m) || self.view.rulers && (if v { left.contains(m) } else { top.contains(m) }));
            if i.is_none() && gone { return }
            self.edit_comp(if gone { "Delete Guide" } else { "Guide" }, false, |c| match i { Some(i) if i < c.guides.len() => if gone { c.guides.remove(i); } else { c.guides[i].at = at }, _ => if !gone { c.guides.push(bm_core::Guide { vertical: v, at }) } });
        }
    }
    fn overlay(&mut self, pt: &egui::Painter, p: &Project, c: &Comp, to: &dyn Fn([f64; 2]) -> Pos2) {
        let t = self.time;
        for id in self.sel.clone() {
            let Some(l) = c.layer(id) else { continue };
            let col = LABELS[l.color as usize % 16].gamma_multiply(1.4);
            let pl = Plane::new(p, c, l, t);
            if matches!(l.kind, LayerKind::Camera | LayerKind::Light) {
                if l.kind == LayerKind::Light {
                    if let Some(q) = camera_view(p, c, t).project(layer_matrix(p, c, l, t).transform_point3(DVec3::ZERO)) {
                        pt.text(to(q), Align2::CENTER_CENTER, ic::LIGHTBULB, sans(22.), col);
                    }
                }
                continue;
            }
            if let Some(b) = self.layer_bounds(id) {
                let q: Vec<Pos2> = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].iter().filter_map(|k| pl.fwd(*k)).map(to).collect();
                if q.len() == 4 {
                    pt.add(crate::widgets::polyline(q.clone(), true, Stroke::new(1f32, col)));
                    if self.tool == Tool::Select && !l.lock && self.view.layer.is_none() {
                        for i in 0..4 {
                            for h in [q[i], q[i].lerp(q[(i + 1) % 4], 0.5)] {
                                pt.rect(Rect::from_center_size(h, vec2(7., 7.)), 1., TEXT, Stroke::new(1f32, BG));
                            }
                        }
                    }
                }
            }
            // Lintasan gerak.
            let pos = l.tr("position");
            let (a, z) = pos.parts().iter().flat_map(|p| &p.keys).fold((f64::MAX, f64::MIN), |r, k| (r.0.min(k.t), r.1.max(k.t)));
            if z > a {
                let sp = PathSpace::new(p, c, l, t);
                let f = |v: [f64; 3]| sp.fwd(v).map_or(Pos2::new(-1e4, -1e4), to);
                let n = (((z - a) * c.fps) as usize).clamp(2, 400);
                let line: Vec<Pos2> = (0..=n).map(|i| f(pos.at(a + (z - a) * i as f64 / n as f64).v3())).collect();
                pt.add(crate::widgets::polyline(line.clone(), false, Stroke::new(1f32, col)));
                if n < 200 {
                    line.iter().for_each(|q| { pt.circle_filled(*q, 1.6, col); });
                }
                for (i, k) in pos.keys.iter().enumerate() {
                    let v = k.v.v3();
                    let on = self.keys.iter().any(|s| s.prop == pos.uid && s.t == us(k.t));
                    if on && pos.spatial() {
                        for out in [false, true] {
                            let h = pos.tangent(i, out);
                            if h != [0.; 3] {
                                let e = f([v[0] + h[0], v[1] + h[1], v[2] + h[2]]);
                                pt.line_segment([f(v), e], Stroke::new(1f32, EMBER));
                                pt.circle_filled(e, 4., EMBER);
                            }
                        }
                    }
                    // Keyframe roving digambar bulat: waktunya mengikuti lintasan.
                    if k.rove { pt.circle_filled(f(v), 4., if on { TEXT } else { EMBER }); } else { pt.rect_filled(Rect::from_center_size(f(v), if on { vec2(8., 8.) } else { vec2(6., 6.) }), 0., if on { TEXT } else { EMBER }); }
                }
            }
            let a = Params { proj: p, comp: c, layer: l, group: l.transform(), t }.get("anchor").v3();
            if let Some(q) = pl.fwd([a[0], a[1]]).map(to) {
                pt.circle_stroke(q, 5., Stroke::new(1.5f32, TEXT));
                pt.line_segment([q - vec2(9., 0.), q + vec2(9., 0.)], Stroke::new(1f32, TEXT));
                pt.line_segment([q - vec2(0., 9.), q + vec2(0., 9.)], Stroke::new(1f32, TEXT));
            }
            // Mask dan path terpilih.
            for (prop, path, active, xf) in self.paths_of(l) {
                let f = |q: [f64; 2]| pl.fwd(xf(q)).map(to);
                let line: Vec<Pos2> = path.flatten(16).into_iter().filter_map(f).collect();
                if line.len() > 1 {
                    pt.add(crate::widgets::polyline(line, path.closed, Stroke::new(1.5f32, crate::pathed::mask_color(l, prop))));
                }
                if active || self.view.pen == Some((id, prop)) {
                    for q in &path.pts {
                        let Some(o) = f(q.p) else { continue };
                        for h in [q.i, q.o] {
                            if h != [0., 0.] {
                                if let Some(e) = f([q.p[0] + h[0], q.p[1] + h[1]]) {
                                    pt.line_segment([o, e], Stroke::new(1f32, MINT));
                                    pt.circle_filled(e, 3., MINT);
                                }
                            }
                        }
                        pt.rect(Rect::from_center_size(o, vec2(7., 7.)), 0., BG, Stroke::new(1.5f32, MINT));
                    }
                }
            }
            for (_, q) in self.points_of(p, c, l) {
                if let Some(o) = pl.fwd(q).map(to) {
                    pt.circle(o, 6., Color32::from_black_alpha(90), Stroke::new(1.5f32, EMBER));
                    pt.line_segment([o - vec2(3., 0.), o + vec2(3., 0.)], Stroke::new(1f32, EMBER));
                    pt.line_segment([o - vec2(0., 3.), o + vec2(0., 3.)], Stroke::new(1f32, EMBER));
                }
            }
        }
    }
    /// Keyframe atau gagang lintasan gerak di bawah kursor; keyframe-nya langsung terpilih.
    fn path_hit(&mut self, p: &Project, c: &Comp, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2) -> Option<(u64, usize, u8)> {
        let (Tool::Select, [id]) = (self.tool, &self.sel[..]) else { return None };
        let id = *id;
        let l = c.layer(id).filter(|l| !l.lock && l.is_visual() || l.kind == LayerKind::Null)?;
        let pos = l.tr("position");
        if pos.keys.len() < 2 || !pos.spatial() || !self.view.overlay {
            return None;
        }
        let sp = PathSpace::new(p, c, l, self.time);
        let near = |v: [f64; 3], r: f32| sp.fwd(v).is_some_and(|q| to(q).distance(m) < r);
        let hit = pos.keys.iter().enumerate().filter(|(_, k)| self.keys.iter().any(|s| s.prop == pos.uid && s.t == us(k.t))).find_map(|(i, k)| {
            let v = k.v.v3();
            [2u8, 1].into_iter().find(|part| { let h = pos.tangent(i, *part == 2); h != [0.; 3] && near([v[0] + h[0], v[1] + h[1], v[2] + h[2]], 8.) }).map(|part| (i, part))
        }).or_else(|| pos.keys.iter().position(|k| near(k.v.v3(), 7.)).map(|i| (i, 0)))?;
        let k = KeySel { layer: id, prop: pos.uid, t: us(pos.keys[hit.0].t) };
        let r = (id, hit.0, hit.1);
        self.prop = Some((id, pos.uid));
        if !self.keys.contains(&k) { self.keys = vec![k] }
        Some(r)
    }
    /// Path mask dan shape yang bisa disunting di viewer.
    #[allow(clippy::type_complexity)]
    pub fn paths_of<'a>(&self, l: &'a Layer) -> Vec<(u64, BPath, bool, Box<dyn Fn([f64; 2]) -> [f64; 2] + 'a>)> {
        let lt = l.local(self.time);
        let mut v: Vec<(u64, BPath, bool, Box<dyn Fn([f64; 2]) -> [f64; 2] + 'a>)> = vec![];
        for g in l.masks().filter(|g| g.enabled) {
            if let Some(p) = g.prop("path") {
                if let Value::Path(b) = p.at(lt) {
                    v.push((p.uid, b, !crate::pathed::locked(g) && (self.group == Some(g.uid) || self.prop == Some((l.id, p.uid))), Box::new(|q| q)));
                }
            }
        }
        // Coretan terpilih bisa dibentuk ulang titik demi titik.
        for g in l.effects().filter(|g| matches!(g.kind.as_str(), "fx.paint" | "fx.liquify")).flat_map(|g| g.groups()).filter(|g| self.group == Some(g.uid) || g.prop("path").is_some_and(|p| self.prop == Some((l.id, p.uid)))) {
            if let Some(p) = g.prop("path") { if let Value::Path(b) = p.at(lt) { let o = g.prop("position").map_or([0.; 2], |p| p.at(lt).v2()); v.push((p.uid, b, true, Box::new(move |q| [q[0] + o[0], q[1] + o[1]]))) } }
        }
        fn rec<'a>(g: &'a Group, off: [f64; 2], lt: f64, s: &App, l: &Layer, v: &mut Vec<(u64, BPath, bool, Box<dyn Fn([f64; 2]) -> [f64; 2] + 'a>)>) {
            // Hanya translasi grup yang diikuti; rotasi dan skala grup memakai panel properti.
            let o = g.child("shape.transform").map_or([0.; 2], |t| { let (p, a) = (t.prop("position").map_or([0.; 2], |p| p.at(lt).v2()), t.prop("anchor").map_or([0.; 2], |p| p.at(lt).v2())); [p[0] - a[0], p[1] - a[1]] });
            let off = [off[0] + o[0], off[1] + o[1]];
            for c in g.groups() {
                if c.kind == "shape.group" {
                    rec(c, off, lt, s, l, v);
                } else if c.kind == "shape.path" {
                    if let Some(p) = c.prop("path") {
                        if let Value::Path(b) = p.at(lt) {
                            v.push((p.uid, b, s.group == Some(c.uid) || s.group == Some(g.uid) || s.prop == Some((l.id, p.uid)), Box::new(move |q| [q[0] + off[0], q[1] + off[1]])));
                        }
                    }
                }
            }
        }
        if let Some(g) = l.root.child("contents") {
            rec(g, [0.; 2], lt, self, l, &mut v);
        }
        v
    }
    /// Parameter titik dari efek terpilih.
    fn points_of(&self, p: &Project, c: &Comp, l: &Layer) -> Vec<(u64, [f64; 2])> {
        let Some(g) = self.group.and_then(|g| l.effects().find(|e| e.uid == g && e.enabled)) else { return vec![] };
        let o = fx_origin(p, c, l);
        g.items.iter().filter_map(|n| match n {
            Node::Prop(q) if matches!(prop_spec(&g.kind, &q.key).map(|s| (s.kind, s.def)), Some((PKind::Point, bm_core::registry::Def::Rel(..)))) => Some((q.uid, { let v = eval_prop(p, c, l, q, self.time).v2(); [v[0] - o[0], v[1] - o[1]] })),
            _ => None,
        }).collect()
    }

    fn tools(&mut self, ui: &mut Ui, r: &egui::Response, p: &Project, c: &Comp, to: &dyn Fn([f64; 2]) -> Pos2, from: &dyn Fn(Pos2) -> [f64; 2]) {
        let (mid, space, shift, alt) = ui.input(|i| (i.pointer.middle_down(), i.key_down(egui::Key::Space), i.modifiers.shift, i.modifiers.alt));
        (self.alt, self.ctrl) = (alt, ui.input(|i| i.modifiers.command));
        let t = self.time;
        let press = ui.input(|i| i.pointer.press_origin());
        let now = r.interact_pointer_pos().or(ui.input(|i| i.pointer.latest_pos()));
        if r.hovered() {
            let cur = match self.tool { Tool::Hand => egui::CursorIcon::Grab, Tool::Rect | Tool::Round | Tool::Poly | Tool::Ellipse | Tool::Star | Tool::Pen | Tool::Track | Tool::Points | Tool::Roi | Tool::Feather => egui::CursorIcon::Crosshair, Tool::Roto | Tool::Brush | Tool::Clone | Tool::Eraser | Tool::Liquify => egui::CursorIcon::None, Tool::Text => egui::CursorIcon::Text, _ => egui::CursorIcon::Default };
            ui.ctx().set_cursor_icon(cur);
        }
        if self.tool == Tool::Roto {
            // Lingkaran kuas menggantikan kursor.
            if let Some(m) = now.filter(|_| r.hovered() || r.dragged()) {
                let minus = self.fxui.minus != alt;
                let pt = ui.painter_at(self.view.area);
                let rad = (self.fxui.brush * self.view.zoom).max(2.);
                pt.circle_stroke(m, rad, Stroke::new(3f32, Color32::from_black_alpha(120)));
                pt.circle_stroke(m, rad, Stroke::new(1.5f32, if minus { ROSE } else { MINT }));
                pt.text(m, Align2::CENTER_CENTER, if minus { "-" } else { "+" }, sans(14.), TEXT);
            }
        }
        self.paint_overlay(&ui.painter_at(self.view.area), now.filter(|_| r.hovered() || r.dragged()), to);
        if r.drag_started() {
            self.playing = false;
            if let Some(m) = press {
                self.view.drag = if mid || self.tool == Tool::Hand { Some(Drag::Pan) } else { self.begin(p, c, m, to, from, shift) };
            }
        }
        if r.dragged() {
            if let (Some(d), Some(m), Some(o)) = (self.view.drag.clone(), now, press) {
                self.drag(ui, d, p, c, m, o, to, from, shift, alt, r.drag_delta());
            }
        }
        if let (Some(Drag::Verts(crate::pathed::PDrag::Box { start, .. })), Some(m)) = (&self.view.drag, now) { ui.painter_at(self.view.area).rect(Rect::from_two_pos(*start, m), 0., MINT.gamma_multiply(0.1), Stroke::new(1f32, MINT)); }
        if let (Some(Drag::Draw { start }), Some(m)) = (&mut self.view.drag, now) {
            // Spasi memindahkan, panah mengubah bentuk; semuanya selama tombol mouse ditahan.
            let (d, keys) = ui.input(|i| (i.pointer.delta(), [egui::Key::ArrowUp, egui::Key::ArrowDown, egui::Key::ArrowLeft, egui::Key::ArrowRight].into_iter().flat_map(|k| vec![k; i.num_presses(k)]).collect::<Vec<_>>()));
            if space { let z = self.view.zoom as f64; *start = [start[0] + d.x as f64 / z, start[1] + d.y as f64 / z] }
            let q = from(m);
            let s = (q[0] - start[0]).abs().min((q[1] - start[1]).abs());
            for k in keys { self.view.draw.key(self.tool, k, s) }
        }
        if let (Some(Drag::Draw { start }), Some(m)) = (&self.view.drag, now) {
            let (a, b) = (to(*start), m);
            let b = if shift { let d = (b - a).abs().max_elem(); a + vec2(d * (b.x - a.x).signum(), d * (b.y - a.y).signum()) } else { b };
            let rc = Rect::from_two_pos(a, b);
            let pt = ui.painter_at(self.view.area);
            if matches!(self.tool, Tool::Rect | Tool::Text) { pt.rect_stroke(rc, 0., Stroke::new(1.5f32, EMBER)); } else {
                let z = self.view.zoom as f64;
                let mut o = self.view.draw;
                o.round *= z;
                let (mut r, k) = ([rc.width() as f64 / 2., rc.height() as f64 / 2.], [rc.center().x as f64, rc.center().y as f64]);
                // Poligon dan bintang selalu sama sisi, mengikuti sisi terpendek.
                if matches!(self.tool, Tool::Poly | Tool::Star) && self.mask_target().is_none() { r = [r[0].min(r[1]); 2] }
                crate::more::outline(ui, self.view.area, &o.path(self.tool, k, r), &|q| pos2(q[0] as f32, q[1] as f32));
            }
        }
        if let (Some(Drag::Box3 { start } | Drag::Roi { start }), Some(m)) = (&self.view.drag, now) { ui.painter_at(self.view.area).rect_stroke(Rect::from_two_pos(to(*start), m), 0., Stroke::new(1.5f32, EMBER)); }
        if let (Some(Drag::Object { start, add }), Some(m)) = (&self.view.drag, now) { ui.painter_at(self.view.area).rect_stroke(Rect::from_two_pos(to(*start), m), 0., Stroke::new(1.5f32, if *add { MINT } else { ROSE })); }
        if let (Some(Drag::Brush { add, pts }), Some(m)) = (&mut self.view.drag, now) {
            let q = from(m);
            if pts.last().is_none_or(|l| (l[0] - q[0]).hypot(l[1] - q[1]) > self.fxui.brush as f64 * 0.25) { pts.push(q) }
            let line: Vec<Pos2> = pts.iter().map(|q| to(*q)).collect();
            let col = if *add { MINT } else { ROSE }.gamma_multiply(0.45);
            let w = (self.fxui.brush * self.view.zoom * 2.).max(2.);
            let pt = ui.painter_at(self.view.area);
            pt.add(crate::widgets::polyline(line, false, Stroke::new(w, col)));
        }
        if self.fxui.rec.is_some() { ui.ctx().request_repaint() }
        if r.drag_stopped() {
            if self.fxui.rec.take().is_some() { self.say("Gerak pin terekam. Putar untuk melihatnya.") }
            match self.view.drag.clone() {
                Some(Drag::Brush { add, pts }) => self.roto_paint(add, &pts),
                Some(Drag::Object { start, add }) => if let Some(m) = now { self.roto_object(add, start, from(m)) },
                Some(Drag::Box3 { start }) => if let Some(m) = now { self.pick_points(start, Some(from(m)), shift) },
                Some(Drag::Paint) => self.paint_end(),
                Some(Drag::Sketch) => self.sketch_end(),
                Some(Drag::Roi { start }) => if let Some(m) = now { let q = from(m); let (w, h) = (c.w as f64, c.h as f64); let r = [start[0].min(q[0]).clamp(0., w), start[1].min(q[1]).clamp(0., h), start[0].max(q[0]).clamp(0., w), start[1].max(q[1]).clamp(0., h)].map(f64::round); if r[2] - r[0] >= 4. && r[3] - r[1] >= 4. { self.view.roi = Some(r); self.tool = Tool::Select } },
                _ => {}
            }
            if let (Some(Drag::Draw { start }), Some(m)) = (self.view.drag.take(), now) {
                self.finish_shape(start, from(m), shift);
            }
            self.view.drag = None;
        }
        if r.clicked() && !space {
            if let Some(m) = now {
                self.click(p, c, m, to, from, shift);
            }
        }
        let twice = r.double_clicked() && self.tool == Tool::Select && now.is_some_and(|m| self.verts_double(p, c, m, from(m), to));
        if self.view.text.is_some() && r.hovered() { if r.triple_clicked() { self.text_word(true) } else if r.double_clicked() { self.text_word(false); return } }
        if r.double_clicked() && !twice && self.view.text.is_none() && self.tool == Tool::Select {
            if let Some(l) = self.sel.first().and_then(|i| c.layer(*i)) {
                match l.kind {
                    LayerKind::Text => { let (id, n) = (l.id, l.root.child("text").and_then(|g| g.prop("text")).map_or(0, |p| p.at(l.local(t)).text().chars().count())); self.text_start(id, 0, n) }
                    LayerKind::Item(i) if p.comp(i).is_some() => { let st = l.local(t); self.open_comp(i); self.set_time(st) }
                    _ => {}
                }
            }
        }
        r.context_menu(|ui| self.layer_menu(ui));
    }
    fn begin(&mut self, p: &Project, c: &Comp, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2, from: &dyn Fn(Pos2) -> [f64; 2], shift: bool) -> Option<Drag> {
        let (t, q) = (self.time, from(m));
        if self.paint.sketch.is_some() { self.sketch_begin(); return Some(Drag::Sketch) }
        if let Some(d) = self.text_box_hit(p, c, m, to) { return Some(Drag::TextBox(d)) }
        if self.text_press(p, c, q, shift) { return Some(Drag::Text) }
        if self.tool == Tool::Text { return Some(Drag::Draw { start: q }) }
        match self.tool {
            Tool::Brush | Tool::Clone | Tool::Eraser | Tool::Liquify => { self.paint_begin(m, q); return Some(Drag::Paint) }
            Tool::Feather => return self.feather_begin(p, c, m, q, to).map(|(layer, mask, i)| Drag::Feather { layer, mask, i }),
            Tool::Roi => return Some(Drag::Roi { start: q }),
            Tool::Roto if self.fxui.object => return Some(Drag::Object { start: q, add: self.fxui.minus == self.alt }),
            Tool::Roto => return Some(Drag::Brush { add: self.fxui.minus == self.alt, pts: vec![q] }),
            Tool::Points => return Some(Drag::Box3 { start: q }),
            Tool::Puppet => {
                let hit = self.pin_at(p, c, m, to);
                if let (None, Some((layer, pin, o, size))) = (&hit, self.pin_ring(p, c, m, to)) {
                    self.group = Some(pin);
                    let v0 = c.layer(layer).and_then(|l| Some(eval_prop(p, c, l, l.root.find_group(pin)?.prop(if size { "scale" } else { "rotation" })?, self.time).num())).unwrap_or(0.);
                    let (dx, dy) = (q[0] - o[0], q[1] - o[1]);
                    let a0 = if size { dx.hypot(dy).max(1e-3) } else { dy.atan2(dx).to_degrees() };
                    return Some(Drag::PinTurn { layer, pin, o, size, v0, a0, last: a0 });
                }
                if hit.is_none() { self.add_pin(q) }
                let np = self.vproj();
                let nc = np.comp(self.comp?)?;
                let (layer, pin, prop) = hit.or_else(|| self.pin_at(&np, nc, m, to))?;
                self.group = Some(pin);
                if self.ctrl { self.fxui.rec = Some((std::time::Instant::now(), self.time)) }
                return Some(Drag::Pin { layer, pin, prop });
            }
            Tool::Rect | Tool::Round | Tool::Ellipse | Tool::Poly | Tool::Star => return Some(Drag::Draw { start: q }),
            Tool::Orbit | Tool::PanCam | Tool::Dolly if self.view.eye > 0 => {
                if self.tool == Tool::Orbit && self.view.eye < 7 { self.say("Tampilan ini selalu lurus. Pilih Custom View untuk mengitari adegan.") }
                return Some(Drag::Eye(self.view.eyes[self.view.eye]));
            }
            Tool::Orbit | Tool::PanCam | Tool::Dolly => {
                let Some(l) = c.layers.iter().find(|l| l.kind == LayerKind::Camera && l.active(t) && l.visible) else {
                    self.err("Tambahkan layer Camera dulu (Layer > New > Camera)");
                    return None;
                };
                let g = l.root.child("camera")?;
                return Some(Drag::Cam { id: l.id, pos: DVec3::from_array(l.tr("position").at(l.local(t)).v3()), tgt: DVec3::from_array(g.prop("target")?.at(l.local(t)).v3()), m });
            }
            Tool::Pen => {
                // Menyeret setelah klik pertama membentuk tangen.
                self.click(p, c, m, to, from, shift);
                let (layer, prop) = self.view.pen?;
                let n = self.layer(layer)?.root.find_prop(prop)?.1.at(self.layer(layer)?.local(t)).path()?.pts.len();
                return Some(Drag::Vertex { layer, prop, i: n.checked_sub(1)?, part: 3 });
            }
            _ => {}
        }
        if let Some((id, ax, dir, o)) = self.gizmo_hit(p, c, m, to) {
            let l = c.layer(id)?;
            let lt = l.local(t);
            if self.tool == Tool::Rotate {
                let k = camera_view(p, c, t);
                let center = to(k.project(o)?);
                let away = k.view.transform_vector3(dir).z;
                return Some(Drag::Ring { id, ax, center, last: (m - center).angle() as f64, sum: 0., v0: l.tr(["rotation_x", "rotation_y", "rotation"][ax]).at(lt).num(), sign: if away >= 0. { 1. } else { -1. } });
            }
            return Some(Drag::Axis { id, dir, o, p0: l.tr("position").at(lt).v3(), start: q });
        }
        if let Some(d) = self.verts_begin(p, c, m, q, to, shift) { return Some(Drag::Verts(d)) }
        if self.tool == Tool::Select { if let Some(id) = self.icon_at(p, c, m, to) {
            if !self.sel.contains(&id) { self.select(id, shift) }
            return Some(Drag::Move { start: q, pos: vec![(id, c.layer(id)?.tr("position").at(c.layer(id)?.local(t)).v3())], moved: false });
        } }
        if let Some((layer, fx, i)) = self.surface_at(p, c, m, to) { return Some(Drag::Surface { layer, fx, i }) }
        // Titik path, lalu parameter titik efek, lalu gagang skala.
        for id in self.sel.clone() {
            let l = c.layer(id).filter(|l| !l.lock)?;
            let pl = Plane::new(p, c, l, t);
            for (prop, path, active, xf) in self.paths_of(l) {
                if !active { continue }
                for (i, k) in path.pts.iter().enumerate() {
                    let near = |o: [f64; 2]| pl.fwd(xf([k.p[0] + o[0], k.p[1] + o[1]])).is_some_and(|z| to(z).distance(m) < 8.);
                    if k.o != [0.; 2] && near(k.o) { return Some(Drag::Vertex { layer: id, prop, i, part: 2 }) }
                    if k.i != [0.; 2] && near(k.i) { return Some(Drag::Vertex { layer: id, prop, i, part: 1 }) }
                    if near([0.; 2]) { return Some(Drag::Vertex { layer: id, prop, i, part: 0 }) }
                }
            }
            if let Some((prop, _)) = self.points_of(p, c, l).into_iter().find(|k| pl.fwd(k.1).is_some_and(|z| to(z).distance(m) < 10.)) {
                return Some(Drag::PointParam { layer: id, prop });
            }
        }
        if self.view.layer.is_some() { return None }
        if let Some((id, i, part)) = self.path_hit(p, c, m, to) {
            let pos = c.layer(id)?.tr("position");
            return Some(Drag::Path { id, i, part, start: q, v: pos.keys[i].v.v3(), ti: pos.tangent(i, false), to: pos.tangent(i, true) });
        }
        if let [id] = self.sel[..] {
            let l = c.layer(id).filter(|l| !l.lock)?;
            let g = Params { proj: p, comp: c, layer: l, group: l.transform(), t };
            let a = g.get("anchor").v3();
            let pl = Plane::new(p, c, l, t);
            match self.tool {
                Tool::Rotate => {
                    let ctr = to(pl.fwd([a[0], a[1]])?);
                    return Some(Drag::Rotate { id, center: ctr, from: (m - ctr).angle() as f64, rot: l.tr("rotation").at(l.local(t)).num() });
                }
                Tool::Anchor => return Some(Drag::Anchor { id, a0: a, p0: l.tr("position").at(l.local(t)).v3() }),
                Tool::Select if !matches!(l.kind, LayerKind::Camera | LayerKind::Light) => {
                    if let Some(b) = self.layer_bounds(id) {
                        let (mx, my) = ((b[0] + b[2]) / 2., (b[1] + b[3]) / 2.);
                        for (h, ax) in [([b[0], b[1]], [true, true]), ([b[2], b[1]], [true, true]), ([b[2], b[3]], [true, true]), ([b[0], b[3]], [true, true]), ([mx, b[1]], [false, true]), ([mx, b[3]], [false, true]), ([b[0], my], [true, false]), ([b[2], my], [true, false])] {
                            if pl.fwd(h).is_some_and(|z| to(z).distance(m) < 8.) {
                                return Some(Drag::Scale { id, anchor: [a[0], a[1]], start: h, scale: l.tr("scale").at(l.local(t)).v3(), axes: ax });
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if self.tool == Tool::Select || self.tool == Tool::Rotate || self.tool == Tool::Anchor {
            match self.hit(q) {
                Some(h) if !self.sel.contains(&h) => self.select(h, shift),
                None => {
                    if !shift { self.sel.clear(); self.keys.clear() }
                    return None;
                }
                _ => {}
            }
            let pos = self.sel.iter().filter_map(|i| self.layer(*i)).filter(|l| !l.lock).map(|l| (l.id, l.tr("position").at(l.local(t)).v3())).collect();
            return (self.tool == Tool::Select).then_some(Drag::Move { start: q, pos, moved: false });
        }
        None
    }
    #[allow(clippy::too_many_arguments)]
    fn drag(&mut self, ui: &Ui, d: Drag, p: &Project, c: &Comp, m: Pos2, o: Pos2, to: &dyn Fn([f64; 2]) -> Pos2, from: &dyn Fn(Pos2) -> [f64; 2], shift: bool, alt: bool, delta: Vec2) {
        let (t, q) = (self.time, from(m));
        match d {
            Drag::Pan => {
                self.view.pan += delta;
                self.view.fit = false;
            }
            Drag::Move { start, pos, moved } => {
                let mut dx = [q[0] - start[0], q[1] - start[1]];
                if !moved && (m - o).length() < 3. { return }
                self.view.drag = Some(Drag::Move { start, pos: pos.clone(), moved: true });
                if shift { if dx[0].abs() > dx[1].abs() { dx[1] = 0. } else { dx[0] = 0. } }
                if !self.ctrl { dx = self.snap_move(p, c, &pos, dx) }
                let new: Vec<(u64, [f64; 3])> = pos.iter().filter_map(|(id, v)| {
                    let l = c.layer(*id)?;
                    let k = PathSpace::new(p, c, l, t).shift(*v, dx);
                    let r = |x: f64| (x * 10.).round() / 10.;
                    Some((*id, [r(k.x), r(k.y), if l.is_3d() { r(k.z) } else { v[2] }]))
                }).collect();
                let ids: Vec<u64> = new.iter().map(|n| n.0).collect();
                self.edit_layers("Move Layer", true, &ids, |l| {
                    if let Some(n) = new.iter().find(|n| n.0 == l.id) {
                        let lt = l.local(t);
                        l.tr_mut("position").set(lt, Value::V3(n.1));
                    }
                });
            }
            Drag::Scale { id, anchor, start, scale, axes } => {
                let Some(l) = c.layer(id) else { return };
                // Ukur di ruang induk supaya skala lama tidak ikut terhitung ulang.
                let mut l0 = l.clone();
                l0.tr_mut("scale").keys.clear();
                l0.tr_mut("scale").expr = None;
                l0.tr_mut("scale").value = Value::V3([100., 100., 100.]);
                let Some(x) = Plane::new(p, c, &l0, t).inv(q) else { return };
                let f = |i: usize| { let d = start[i] - anchor[i]; if d.abs() < 1e-3 { scale[i] } else { (x[i] - anchor[i]) / d * 100. } };
                let mut s = [if axes[0] { f(0) } else { scale[0] }, if axes[1] { f(1) } else { scale[1] }, scale[2]];
                if axes == [true, true] && !alt {
                    let (dx, dy) = (start[0] - anchor[0], start[1] - anchor[1]);
                    let k = ((x[0] - anchor[0]) * dx * scale[0] + (x[1] - anchor[1]) * dy * scale[1]) / (dx * dx * scale[0] * scale[0] + dy * dy * scale[1] * scale[1]).max(1e-9) * 100.;
                    s = [scale[0] * k, scale[1] * k, scale[2]];
                }
                let s = s.map(|v| (v * 10.).round() / 10.);
                self.edit_layers("Scale", true, &[id], |l| { let lt = l.local(t); l.tr_mut("scale").set(lt, Value::V3(s)) });
            }
            Drag::Rotate { id, center, from: a0, rot } => {
                let mut d = ((m - center).angle() as f64 - a0).to_degrees();
                d = (d + 540.).rem_euclid(360.) - 180.;
                let mut v = rot + d;
                if shift { v = (v / 15.).round() * 15. }
                let v = (v * 10.).round() / 10.;
                self.edit_layers("Rotate", true, &[id], |l| { let lt = l.local(t); l.tr_mut("rotation").set(lt, Value::Num(v)) });
            }
            Drag::Anchor { id, a0, p0 } => {
                // Anchor pindah tanpa menggeser gambar: posisi dikompensasi.
                let Some(l) = c.layer(id) else { return };
                let mut l0 = l.clone();
                let lt = l.local(t);
                l0.tr_mut("anchor").set(lt, Value::V3(a0));
                l0.tr_mut("position").set(lt, Value::V3(p0));
                let Some(a) = Plane::new(p, c, &l0, t).inv(q) else { return };
                let a = [a[0], a[1], a0[2]];
                let lm = bm_core::eval::local_matrix(p, c, &l0, t);
                let w = lm.transform_point3(DVec3::from_array(a));
                self.edit_layers("Pan Behind (Anchor Point) Tool", true, &[id], |l| { let z = if l.is_3d() { w.z } else { p0[2] }; l.tr_mut("anchor").set(lt, Value::V3(a)); l.tr_mut("position").set(lt, Value::V3([w.x, w.y, z])) });
            }
            Drag::PointParam { layer, prop } => {
                let Some((x, o)) = c.layer(layer).and_then(|l| Some((Plane::new(p, c, l, t).inv(q)?, fx_origin(p, c, l)))) else { return };
                self.set_prop(layer, prop, Value::V2([x[0] + o[0], x[1] + o[1]]));
            }
            Drag::Text => self.text_drag(p, c, q),
            Drag::TextBox(d) => self.text_box_drag(d, p, c, q),
            Drag::Verts(d) => self.verts_drag(d, p, c, m, q, to, shift),
            Drag::Vertex { layer, prop, i, part } => {
                let Some(l) = c.layer(layer) else { return };
                let Some(x) = Plane::new(p, c, l, t).inv(q) else { return };
                let Some(off) = self.paths_of(l).into_iter().find(|k| k.0 == prop).map(|k| (k.3)([0., 0.])) else { return };
                let x = [x[0] - off[0], x[1] - off[1]];
                if part == 3 && (m - o).length() < 4. { return }
                self.edit_prop("Edit Path", true, layer, prop, |pr, lt| {
                    let Value::Path(mut b) = pr.at(lt) else { return };
                    if let Some(k) = b.pts.get_mut(i) {
                        let rel = [x[0] - k.p[0], x[1] - k.p[1]];
                        match part { 0 => if alt { k.o = rel; k.i = [-rel[0], -rel[1]] } else { k.p = x }, 1 => { k.i = rel; if !alt { k.o = [-rel[0], -rel[1]] } } _ => { k.o = rel; if !alt { k.i = [-rel[0], -rel[1]] } } }
                    }
                    pr.set(lt, Value::Path(b));
                });
            }
            Drag::Cam { id, pos, tgt, m: m0 } => {
                let d = m - m0;
                let (mut np, mut nt) = (pos, tgt);
                let rel = pos - tgt;
                match self.tool {
                    Tool::Orbit => {
                        let r = rel.length().max(1.);
                        let yaw = rel.x.atan2(rel.z) - d.x as f64 * 0.006;
                        let pitch = ((rel.y / r).clamp(-1., 1.).asin() - d.y as f64 * 0.006).clamp(-1.5, 1.5);
                        np = tgt + DVec3::new(yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()) * r;
                    }
                    Tool::Dolly => np = tgt + rel * (d.y as f64 * 0.005).exp(),
                    _ => {
                        let k = rel.length() / camera_view(p, c, t).zoom / self.view.zoom as f64;
                        let w = camera_view(p, c, t).view.inverse().transform_vector3(DVec3::new(-d.x as f64 * k, -d.y as f64 * k, 0.));
                        np += w;
                        nt += w;
                    }
                }
                self.edit_layers("Move Camera", true, &[id], |l| {
                    let lt = l.local(t);
                    l.tr_mut("position").set(lt, Value::V3(np.to_array()));
                    if let Some(q) = l.root.child_mut("camera").and_then(|g| g.prop_mut("target")) { if nt != tgt { q.set(lt, Value::V3(nt.to_array())) } }
                });
            }
            Drag::Path { id, i, part, start, v, ti, to } => {
                if (m - o).length() < 3. { return }
                let Some(l) = c.layer(id) else { return };
                let uid = l.tr("position").uid;
                let base = match part { 0 => v, 1 => std::array::from_fn(|k| v[k] + ti[k]), _ => std::array::from_fn(|k| v[k] + to[k]) };
                let e = PathSpace::new(p, c, l, t).shift(base, [q[0] - start[0], q[1] - start[1]]);
                let r = |x: f64| (x * 10.).round() / 10.;
                let e = [r(e.x), r(e.y), if l.is_3d() { r(e.z) } else { base[2] }];
                self.edit_prop(if part == 0 { "Move Path Keyframe" } else { "Bend Motion Path" }, true, id, uid, |pr, _| {
                    let Some(k) = pr.keys.get_mut(i) else { return };
                    if part == 0 {
                        k.v = Value::V3(e);
                        return;
                    }
                    let h: [f64; 3] = std::array::from_fn(|k| e[k] - v[k]);
                    let other = if part == 1 { to } else { ti };
                    // Tanpa Alt kedua sisi tetap segaris; panjang sisi seberang tidak berubah.
                    let len = |a: [f64; 3]| a.iter().map(|x| x * x).sum::<f64>().sqrt();
                    let opp = if alt || len(h) < 1e-6 { other } else { let s = -len(other) / len(h); h.map(|x| x * s) };
                    (k.ti, k.to) = if part == 1 { (Some(h), Some(opp)) } else { (Some(opp), Some(h)) };
                });
                // Roving menggeser waktu keyframe, jadi pilihannya diperbarui.
                if let Some(k) = self.layer(id).and_then(|l| l.tr("position").keys.get(i).map(|k| k.t)) { self.keys = vec![KeySel { layer: id, prop: uid, t: us(k) }] }
            }
            Drag::Pin { layer, pin, prop } => self.drag_pin(layer, pin, prop, q),
            Drag::PinTurn { layer, pin, o, size, v0, a0, last } => {
                let (dx, dy) = (q[0] - o[0], q[1] - o[1]);
                if size { return self.turn_pin(layer, pin, "scale", (v0 * dx.hypot(dy) / a0).clamp(0., 1000.)) }
                let a = dy.atan2(dx).to_degrees();
                let (v0, last) = (v0 + (a - last + 180.).rem_euclid(360.) - 180., a);
                self.view.drag = Some(Drag::PinTurn { layer, pin, o, size, v0, a0, last });
                self.turn_pin(layer, pin, "rotation", if shift { (v0 / 15.).round() * 15. } else { (v0 * 10.).round() / 10. });
            }
            Drag::Surface { layer, fx, i } => self.drag_surface(layer, fx, i, q),
            Drag::Axis { id, dir, o, p0, start } => self.gizmo_move(p, c, id, dir, o, p0, [q[0] - start[0], q[1] - start[1]], shift),
            Drag::Ring { id, ax, center, last, sum, v0, sign } => {
                let a = (m - center).angle() as f64;
                let sum = sum + (a - last + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
                self.view.drag = Some(Drag::Ring { id, ax, center, last: a, sum, v0, sign });
                let mut v = v0 + sum.to_degrees() * sign;
                if shift { v = (v / 15.).round() * 15. }
                let v = (v * 10.).round() / 10.;
                self.edit_layers("Rotate", true, &[id], |l| { let lt = l.local(t); l.tr_mut(["rotation_x", "rotation_y", "rotation"][ax]).set(lt, Value::Num(v)) });
            }
            Drag::Feather { layer, mask, i } => self.feather_drag(p, c, layer, mask, i, q),
            Drag::Eye(e) => { self.eye_drag(e, m - o); ui.ctx().request_repaint() }
            Drag::Paint => { self.paint_drag(m, q); ui.ctx().request_repaint() }
            Drag::Sketch => { let s = from(o); self.sketch_drag([q[0] - s[0], q[1] - s[1]], q); ui.ctx().request_repaint() }
            Drag::Roi { .. } | Drag::Draw { .. } | Drag::Brush { .. } | Drag::Box3 { .. } | Drag::Object { .. } => ui.ctx().request_repaint(),
        }
    }
    /// Layer yang menerima mask bila alat gambar dipakai.
    fn mask_target(&self) -> Option<u64> {
        match self.sel[..] { [id] => self.layer(id).filter(|l| !l.lock && matches!(l.kind, LayerKind::Item(_) | LayerKind::Solid | LayerKind::Text)).map(|l| l.id), _ => None }
    }
    pub fn drawing(&self) -> bool { matches!(self.view.drag, Some(Drag::Draw { .. })) }
    fn finish_shape(&mut self, a: [f64; 2], b: [f64; 2], shift: bool) {
        let (mut w, mut h) = (b[0] - a[0], b[1] - a[1]);
        if shift { let d = w.abs().max(h.abs()); w = d * w.signum(); h = d * h.signum() }
        if w.abs() < 3. || h.abs() < 3. { return }
        let (x, y, w, h) = (a[0].min(a[0] + w), a[1].min(a[1] + h), w.abs(), h.abs());
        if self.tool == Tool::Text { return self.text_new([x, y], Some([w, h])) }
        let p = self.proj.clone();
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        if let Some(l) = self.mask_target().and_then(|i| c.layer(i)) {
            let pl = Plane::new(&p, c, l, self.time);
            let (Some(q0), Some(q1)) = (pl.inv([x, y]), pl.inv([x + w, y + h])) else { return };
            let (cx, cy, rx, ry) = ((q0[0] + q1[0]) / 2., (q0[1] + q1[1]) / 2., (q1[0] - q0[0]).abs() / 2., (q1[1] - q0[1]).abs() / 2.);
            let path = self.view.draw.path(self.tool, [cx, cy], [rx, ry]);
            return self.add_mask(l.id, path);
        }
        let g = match self.tool {
            Tool::Ellipse => new_group("shape.ellipse", [w, h]).with("size", Value::V2([w, h])),
            Tool::Star => new_group("shape.star", [w, h]).with("points", Value::Num(self.view.draw.tips)).with("outer", Value::Num(w.min(h) / 2.)).with("inner", Value::Num(w.min(h) / 2. * self.view.draw.inner)),
            Tool::Poly => new_group("shape.star", [w, h]).with("type", Value::Num(1.)).with("points", Value::Num(self.view.draw.sides)).with("outer", Value::Num(w.min(h) / 2.)),
            Tool::Round => new_group("shape.rect", [w, h]).with("size", Value::V2([w, h])).with("round", Value::Num(self.view.draw.round.min(w.min(h) / 2.))),
            _ => new_group("shape.rect", [w, h]).with("size", Value::V2([w, h])),
        };
        self.add_shape(g, [x + w / 2., y + h / 2.]);
    }
    fn feather_of(&self, p: &Project, c: &Comp) -> Vec<(u64, u64, Plane, bm_core::edge::Edge, usize)> {
        let Some(l) = self.sel.first().and_then(|i| c.layer(*i)).filter(|l| !l.lock) else { return vec![] };
        let lt = l.local(self.time);
        l.masks().filter(|g| g.enabled).filter_map(|g| {
            let (Value::Path(a), Value::Path(f)) = (g.prop("path")?.at(lt), g.prop("edge")?.at(lt)) else { return None };
            (a.pts.len() > 1).then(|| (l.id, g.uid, Plane::new(p, c, l, self.time), bm_core::edge::Edge::new(&a, &f), f.pts.len()))
        }).collect()
    }
    /// Titik feather di bawah kursor, atau titik baru di tepi mask terdekat. Alt menghapus.
    fn feather_begin(&mut self, p: &Project, c: &Comp, m: Pos2, q: [f64; 2], to: &dyn Fn([f64; 2]) -> Pos2) -> Option<(u64, u64, usize)> {
        let v = self.feather_of(p, c);
        if v.is_empty() { self.err("Pilih layer yang punya mask dulu"); return None }
        for (l, g, pl, e, _) in &v {
            for (i, k) in e.pts.iter().enumerate() {
                let Some((o, n)) = e.at(k[0]) else { continue };
                if pl.fwd([o[0] + n[0] * k[1], o[1] + n[1] * k[1]]).is_some_and(|z| to(z).distance(m) < 9.) {
                    if self.alt { let (l, g, k) = (*l, *g, *k); self.feather_edit("Delete Feather Point", false, l, g, |b| b.retain(|x| (x[0] - k[0]).abs() > 1e-9)); return None }
                    return Some((*l, *g, i));
                }
            }
        }
        if self.alt { return None }
        let (l, g, u, old) = v.iter().filter_map(|(l, g, pl, e, _)| {
            let u = e.near(pl.inv(q)?).1;
            let d = to(pl.fwd(e.at(u)?.0)?).distance(m);
            (d < 14.).then_some((d, (*l, *g, u, e.radius(u))))
        }).min_by(|a, b| a.0.total_cmp(&b.0))?.1;
        self.feather_edit("Add Feather Point", false, l, g, |b| b.push([u, old]));
        self.group = Some(g);
        self.feather_of(&self.vproj(), self.vproj().comp(self.comp?)?).iter().find(|x| x.1 == g)?.3.pts.iter().position(|k| (k[0] - u).abs() < 1e-9).map(|i| (l, g, i))
    }
    fn feather_edit(&mut self, label: &str, merge: bool, l: u64, g: u64, f: impl FnOnce(&mut Vec<[f64; 2]>)) {
        let Some(u) = self.layer(l).and_then(|l| l.root.find_group(g)?.prop("edge").map(|p| p.uid)) else { return };
        self.edit_prop(label, merge, l, u, |p, lt| {
            let Value::Path(b) = p.at(lt) else { return };
            let mut v: Vec<[f64; 2]> = b.pts.iter().map(|q| q.p).collect();
            f(&mut v);
            v.sort_by(|a, b| a[0].total_cmp(&b[0]));
            p.set(lt, Value::Path(BPath { pts: v.into_iter().map(|q| BPt::corner(q[0], q[1])).collect(), closed: false }));
        });
    }
    fn feather_drag(&mut self, p: &Project, c: &Comp, l: u64, g: u64, i: usize, q: [f64; 2]) {
        let Some((_, _, pl, e, _)) = self.feather_of(p, c).into_iter().find(|x| x.1 == g) else { return };
        let (Some(k), Some(x)) = (e.pts.get(i), pl.inv(q)) else { return };
        let Some((o, n)) = e.at(k[0]) else { return };
        let r = ((x[0] - o[0]) * n[0] + (x[1] - o[1]) * n[1]).clamp(-4000., 4000.);
        let r = (r * 10.).round() / 10.;
        self.feather_edit("Mask Feather", true, l, g, |b| if let Some(b) = b.get_mut(i) { b[1] = r });
    }
    fn feather_draw(&mut self, pt: &egui::Painter, p: &Project, c: &Comp, to: &dyn Fn([f64; 2]) -> Pos2) {
        for (_, _, pl, e, n) in self.feather_of(p, c) {
            if n == 0 || (self.tool != Tool::Feather && self.tool != Tool::Pen) { continue }
            let f = |u: f64| { let (o, d) = e.at(u)?; let r = e.radius(u); Some((to(pl.fwd(o)?), to(pl.fwd([o[0] + d[0] * r, o[1] + d[1] * r])?))) };
            let v: Vec<Pos2> = (0..=160).filter_map(|i| f(i as f64 / 160.)).map(|x| x.1).collect();
            pt.extend(egui::Shape::dashed_line(&v, Stroke::new(1f32, EMBER), 5., 4.));
            for k in &e.pts { if let Some((a, b)) = f(k[0]) { pt.line_segment([a, b], Stroke::new(1f32, EMBER)); pt.circle(b, 5., BG, Stroke::new(2f32, EMBER)); } }
        }
    }
    pub fn add_mask(&mut self, layer: u64, path: BPath) {
        let n = self.layer(layer).map_or(0, |l| l.masks().count()) + 1;
        let mut g = new_group("mask", [1., 1.]).with("path", Value::Path(path));
        g.name = format!("Mask {n}");
        let (uid, pid) = (g.uid, g.prop("path").map_or(0, |p| p.uid));
        self.edit_layers("New Mask", false, &[layer], |l| if let Some(m) = l.root.child_mut("masks") { m.items.push(Node::Group(g.clone())) });
        self.group = Some(uid);
        self.prop = Some((layer, pid));
        self.tl.open.insert(layer);
    }
    /// Shape baru: masuk ke shape layer terpilih atau layer baru.
    pub fn add_shape(&mut self, g: Group, at: [f64; 2]) {
        let name = g.name.replace(" Path", "");
        let (tr, fill, stroke) = (new_group("shape.transform", [1., 1.]), { let mut f = new_group("shape.fill", [1., 1.]); match self.prefs.shape_fill { Some(c) => f = f.with("color", Value::Color(c)), None => f.enabled = false } f }, { let mut s = new_group("shape.stroke", [1., 1.]).with("width", Value::Num(if self.prefs.shape_stroke.is_some() { self.prefs.shape_width } else { 0. })); if let Some(c) = self.prefs.shape_stroke { s = s.with("color", Value::Color(c)) } s });
        let mut gr = new_group("shape.group", [1., 1.]).push(g).push(stroke).push(fill).push(tr);
        gr.name = name.clone();
        let uid = gr.uid;
        let target = match self.sel[..] { [i] => self.layer(i).filter(|l| l.kind == LayerKind::Shape && !l.lock).map(|l| l.id), _ => None };
        if let Some(id) = target {
            let p = self.proj.clone();
            if let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(id)?))) {
                let q = Plane::new(&p, c, l, self.time).inv(at).unwrap_or([0.; 2]);
                if let Some(x) = gr.child_mut("shape.transform").and_then(|t| t.prop_mut("position")) { x.value = Value::V2(q) }
            }
            self.edit_layers("New Shape", false, &[id], |l| if let Some(k) = l.root.child_mut("contents") { k.items.insert(0, Node::Group(gr.clone())) });
        } else {
            let (d, s) = (self.cur().map_or(10., |c| c.dur), self.size());
            let mut l = Layer::new(&format!("Shape {name}"), LayerKind::Shape, d, s);
            l.tr_mut("position").value = Value::V3([at[0], at[1], 0.]);
            if let Some(k) = l.root.child_mut("contents") { k.items.push(Node::Group(gr)) }
            self.add_layer(l);
        }
        self.group = Some(uid);
    }
    fn click(&mut self, p: &Project, c: &Comp, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2, from: &dyn Fn(Pos2) -> [f64; 2], shift: bool) {
        let (t, q) = (self.time, from(m));
        if self.view.text.is_some() || self.tool == Tool::Text { if self.text_press(p, c, q, shift) { return } if self.view.text.is_some() { self.text_end(); if self.tool != Tool::Text { return } } }
        if self.path_hit(p, c, m, to).is_some() { return }
        if self.tool == Tool::Select && self.verts_click(p, c, m, q, to, shift) { return }
        if self.tool == Tool::Pen && self.view.pen.is_none() && self.pen_click(p, c, m, q, to) { return }
        match self.tool {
            Tool::Select if self.icon_at(p, c, m, to).is_some() => if let Some(h) = self.icon_at(p, c, m, to) { self.select(h, shift) },
            Tool::Select | Tool::Rotate | Tool::Anchor if self.gizmo_hit(p, c, m, to).is_some() => {}
            Tool::Select | Tool::Rotate | Tool::Anchor => match self.hit(q) {
                Some(h) => self.select(h, shift),
                None if !shift => { self.sel.clear(); self.keys.clear(); self.group = None; self.prop = None }
                _ => {}
            },
            Tool::Text => self.text_new(q, None),
            Tool::Brush | Tool::Clone | Tool::Eraser | Tool::Liquify => { self.paint_begin(m, q); self.paint_end() }
            Tool::Feather => { self.feather_begin(p, c, m, q, to); }
            Tool::Track => self.track(q),
            Tool::Roto if self.fxui.object => self.say("Seret kotak mengelilingi bendanya"),
            Tool::Roto => { let add = self.fxui.minus == self.alt; self.roto_paint(add, &[q]) }
            Tool::Points => self.pick_points(q, None, shift),
            Tool::Puppet => match self.pin_at(p, c, m, to) { Some(h) => self.group = Some(h.1), None => self.add_pin(q) },
            Tool::Pen => {
                if let Some((layer, prop)) = self.view.pen {
                    let Some(l) = c.layer(layer) else { self.view.pen = None; return };
                    let pl = Plane::new(p, c, l, t);
                    let Some((_, path, _, xf)) = self.paths_of(l).into_iter().find(|k| k.0 == prop) else { self.view.pen = None; return };
                    let close = path.pts.len() > 2 && path.pts.first().and_then(|f| pl.fwd(xf(f.p))).is_some_and(|z| to(z).distance(m) < 10.);
                    let off = xf([0., 0.]);
                    let Some(x) = pl.inv(q) else { return };
                    self.edit_prop("Draw Path", false, layer, prop, |pr, lt| {
                        let Value::Path(mut b) = pr.at(lt) else { return };
                        if close { b.closed = true } else { b.pts.push(BPt::corner(x[0] - off[0], x[1] - off[1])) }
                        pr.set(lt, Value::Path(b));
                    });
                    if close { self.view.pen = None }
                    return;
                }
                if let Some(id) = self.mask_target() {
                    let Some(x) = c.layer(id).and_then(|l| Plane::new(p, c, l, t).inv(q)) else { return };
                    self.add_mask(id, BPath { pts: vec![BPt::corner(x[0], x[1])], closed: false });
                    self.view.pen = self.prop;
                } else {
                    let g = new_group("shape.path", [1., 1.]).with("path", Value::Path(BPath { pts: vec![BPt::corner(0., 0.)], closed: false }));
                    let pid = g.prop("path").map_or(0, |p| p.uid);
                    self.sel.clear();
                    self.add_shape(g, q);
                    // Garis terlihat selagi digambar.
                    let id = self.sel.first().copied().unwrap_or(0);
                    self.edit_layers("New Shape", false, &[id], |l| l.root.visit_mut(&mut |p| if p.key == "width" { p.value = Value::Num(4.) }));
                    self.view.pen = Some((id, pid));
                }
            }
            _ => {}
        }
    }
    /// Lacak tujuan tambal klon; kedua titiknya mendapat keyframe.
    pub fn track_clone(&mut self, layer: u64, group: u64) {
        let p = self.proj.clone();
        let Some(cid) = self.comp else { return };
        let Some((c, l)) = p.comp(cid).and_then(|c| Some((c, c.layer(layer)?))) else { return };
        let Some((ix, g)) = l.effects().enumerate().find(|(_, g)| g.uid == group) else { return };
        let lt = l.local(self.time);
        let at = |k: &str| g.prop(k).map_or([0.; 2], |p| p.at(lt).v2());
        let (from, to) = (at("from"), at("to"));
        let (f0, f1) = (c.frame_of(self.time), c.frame_of(c.work.1).min(c.frames()) - 1);
        let r = g.prop("size").map_or(40., |p| p.at(lt).num()).clamp(8., 60.) as i32;
        let (tx, e, t0) = (self.tx.clone(), self.engine.clone(), self.time);
        self.pending += 1;
        self.say("Melacak gerak...");
        let q = p.clone();
        let _ = std::thread::Builder::new().stack_size(32 << 20).spawn(move || {
            let r2 = bm_render::Renderer::new(&q, &e.media, &e.content);
            let done = (|| {
                let c = q.comp(cid)?;
                let l = c.layer(layer)?;
                let see = |t: f64| r2.layer_content(c, l, t, 1., 0, Some(ix));
                let mut pos = [to[0] as f32, to[1] as f32];
                let mut tr = bm_render::track::Tracker::new(&*see(t0)?, pos, r.clamp(12, 24), 40);
                let (mut keys, mut lost) = (vec![(l.local(t0), to)], false);
                for f in f0 + 1..=f1 {
                    let t = c.time_of(f);
                    if !l.active(t) { break }
                    let (n, s) = tr.step(&*see(t)?, pos);
                    if s < 0.5 { lost = true; break }
                    pos = n;
                    keys.push((l.local(t), [n[0] as f64, n[1] as f64]));
                }
                Some((keys, lost))
            })();
            let _ = tx.send(Msg::Do(Box::new(move |a: &mut App| {
                let Some((keys, lost)) = done else { return a.err("Frame ini tidak bisa dibaca") };
                let n = keys.len();
                a.edit("Track Clone Patch", false, |p| if let Some(g) = p.comp_mut(cid).and_then(|c| c.layer_mut(layer)).and_then(|l| l.root.find_group_mut(group)) {
                    for (k, d) in [("to", [0.; 2]), ("from", [from[0] - to[0], from[1] - to[1]])] {
                        if let Some(q) = g.prop_mut(k) { q.keys.clear(); q.expr = None; for (t, v) in &keys { q.set_key(*t, Value::V2([v[0] + d[0], v[1] + d[1]])); } }
                    }
                });
                if lost { a.err(format!("Pola hilang setelah {n} frame. Keyframe sampai titik itu disimpan.")) } else { a.say(format!("{n} frame dilacak")) }
            })));
        });
    }
    /// Lacak satu titik dari waktu sekarang sampai akhir work area.
    fn track(&mut self, q: [f64; 2]) {
        let Some(cid) = self.comp else { return };
        let id = match self.sel[..] { [i] => i, _ => match self.hit(q) { Some(i) => i, None => return self.err("Klik detail yang kontras di atas footage") } };
        let Some(c) = self.cur() else { return };
        let (f0, f1) = (c.frame_of(self.time), c.frame_of(c.work.1).min(c.frames()) - 1);
        let (p, tx, t0) = (self.proj.clone(), self.tx.clone(), self.time);
        self.pending += 1;
        self.say("Melacak gerak...");
        self.tool = Tool::Select;
        let e = self.engine.clone();
        let _ = std::thread::Builder::new().stack_size(32 << 20).spawn(move || {
            let mut pp = (*p).clone();
            // Hanya layer sasaran yang dirender.
            if let Some(c) = pp.comp_mut(cid) { c.layers.iter_mut().for_each(|l| l.solo = l.id == id); c.motion_blur = false }
            let r = bm_render::Renderer::new(&pp, &e.media, &e.content);
            let Some(c) = pp.comp(cid) else { return };
            let mut tr = bm_render::track::Tracker::new(&r.frame(cid, t0, 1., false), [q[0] as f32, q[1] as f32], 12, 36);
            let (mut pos, mut pts, mut lost) = ([q[0] as f32, q[1] as f32], vec![(t0, q)], false);
            for f in f0 + 1..=f1 {
                let t = c.time_of(f);
                let (n, s) = tr.step(&r.frame(cid, t, 1., false), pos);
                if s < 0.55 { lost = true; break }
                pos = n;
                pts.push((t, [n[0] as f64, n[1] as f64]));
            }
            let _ = tx.send(Msg::Tracked { comp: cid, layer: id, pts, lost });
        });
    }
}
/// Teks dan shape berpusat di nol, sedangkan titik efek dihitung dari sudut bidang seukuran komposisi.
fn fx_origin(p: &Project, c: &Comp, l: &Layer) -> [f64; 2] {
    if matches!(l.kind, LayerKind::Shape | LayerKind::Text) { p.layer_size(c, l).map(|v| v / 2.) } else { [0.; 2] }
}
pub fn channel(i: &egui::ColorImage, c: usize, bg: Option<[u8; 3]>) -> egui::ColorImage {
    let mut o = i.clone();
    if let (Some(b), 0) = (bg, c) {
        o.pixels.iter_mut().filter(|p| p.a() < 255).for_each(|p| {
            let k = 255 - p.a() as u32;
            let m = |v: u8, b: u8| (v as u32 + (b as u32 * k + 127) / 255).min(255) as u8;
            *p = Color32::from_rgb(m(p.r(), b[0]), m(p.g(), b[1]), m(p.b(), b[2]));
        });
    }
    if c > 0 {
        o.pixels.iter_mut().for_each(|p| { let v = p.to_array()[c - 1]; *p = Color32::from_gray(v) });
    }
    o
}
