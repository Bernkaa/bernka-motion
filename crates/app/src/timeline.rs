use crate::cmds::Cmd;
use crate::state::*;
use crate::theme::*;
use crate::widgets::{self, icon_button, mini};
use bm_core::ops::{self, EaseKind};
use bm_core::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;
use std::collections::HashSet;

pub const ROW: f32 = 24.;
pub struct Timeline {
    pub pps: f32,
    pub off: f64,
    pub fit: bool,
    pub left: f32,
    /// Layer dan grup yang terbuka.
    pub open: HashSet<u64>,
    /// Filter properti hasil pintasan P/S/R/T/U.
    pub reveal: Option<Reveal>,
    pub graph: bool,
    pub speed: bool,
    pub shy: bool,
    pub search: String,
    pub snap: bool,
    /// Fokuskan kotak pencarian pada frame berikutnya.
    pub find: bool,
    /// Lock Markers.
    pub lock_marks: bool,
    rename: Option<(u64, String, bool)>,
    drag: Option<TDrag>,
    marquee: Option<Pos2>,
    pub(crate) gdrag: Option<crate::graph::GDrag>,
    reorder: Option<(u64, usize)>,
    /// Shift + huruf menambah properti yang tampil.
    pub add: bool,
    /// Gulir supaya layer ini berada di atas.
    pub top: Option<u64>,
    pub whip: Option<crate::tlx::Whip>,
    /// Baris yang bisa menerima pick whip: (tempat, layer, properti).
    pub drops: Vec<(Rect, u64, Option<u64>)>,
}
impl Default for Timeline {
    fn default() -> Self {
        Timeline { pps: 60., off: 0., fit: true, left: 560., open: HashSet::new(), reveal: None, graph: false, speed: false, shy: false, search: String::new(), snap: true, find: false, lock_marks: false, rename: None, drag: None, marquee: None, gdrag: None, add: false, top: None, whip: None, drops: vec![], reorder: None }
    }
}
#[derive(Clone, PartialEq)]
pub enum Reveal {
    Keys(&'static [&'static str]),
    Animated,
    /// UU: nilai yang berbeda dari bawaan, termasuk yang beranimasi.
    Modified,
    /// EE: properti yang punya ekspresi.
    Exprs,
    /// (jenis grup, kunci atau "*").
    In(&'static [(&'static str, &'static str)]),
    Only(Vec<u64>),
    /// LL: gelombang suara.
    Wave,
    Many(Vec<Reveal>),
}
#[derive(Clone)]
enum TDrag {
    Bar { t0: f64, orig: Vec<(u64, f64, f64, f64)>, part: u8 },
    Keys { t0: f64, orig: Vec<(u64, u64, Vec<Key>, Vec<i64>)> },
}
enum Row<'a> {
    Layer(usize, &'a Layer),
    Group(&'a Layer, &'a Group, usize),
    Prop(&'a Layer, &'a Group, &'a Prop, usize),
    /// Gelombang suara setinggi tiga baris: (layer, baris ke berapa, kedalaman).
    Wave(&'a Layer, usize, usize),
}

impl App {
    fn rows<'a>(&self, c: &'a Comp) -> Vec<Row<'a>> {
        let mut v = vec![];
        let (q, comp) = (self.tl.search.to_lowercase(), [c.w as f64, c.h as f64]);
        for (i, l) in c.layers.iter().enumerate() {
            if self.tl.shy && l.shy {
                continue;
            }
            let mut sub = vec![];
            let open = self.tl.open.contains(&l.id);
            if let Some(r) = self.tl.reveal.as_ref().filter(|_| open && q.is_empty()) {
                l.root.visit(&mut |g, p| {
                    let ok = match_reveal(r, g, p, comp);
                    if ok && visible_prop(l, g, p) {
                        sub.push(Row::Prop(l, g, p, 1));
                    }
                });
                if (*r == Reveal::Wave || matches!(r, Reveal::Many(v) if v.contains(&Reveal::Wave))) && has_sound(&self.proj, l) { sub.extend((0..3).map(|i| Row::Wave(l, i, 1))) }
            } else if !q.is_empty() {
                l.root.visit(&mut |g, p| {
                    if visible_prop(l, g, p) && (label(g, p).to_lowercase().contains(&q) || g.name.to_lowercase().contains(&q)) {
                        sub.push(Row::Prop(l, g, p, 1));
                    }
                });
                if sub.is_empty() && !l.name.to_lowercase().contains(&q) {
                    continue;
                }
            } else if open {
                self.tree(l, &l.root, 1, &mut sub);
            }
            v.push(Row::Layer(i, l));
            v.extend(sub);
        }
        v
    }
    fn tree<'a>(&self, l: &'a Layer, g: &'a Group, d: usize, v: &mut Vec<Row<'a>>) {
        for n in &g.items {
            match n {
                Node::Prop(Prop { split: Some(s), .. }) => v.extend(s.iter().filter(|p| visible_prop(l, g, p)).map(|p| Row::Prop(l, g, p, d))),
                Node::Prop(p) if visible_prop(l, g, p) => v.push(Row::Prop(l, g, p, d)),
                Node::Group(x) => {
                    let empty = x.items.is_empty();
                    if (empty && x.kind != "contents") || (x.kind == "material" && !l.three_d) || (x.kind == "remap" && !l.remap) || (x.kind == "audio" && !has_sound(&self.proj, l)) {
                        continue;
                    }
                    v.push(Row::Group(l, x, d));
                    if self.tl.open.contains(&x.uid) {
                        self.tree(l, x, d + 1, v);
                        if x.kind == "audio" { v.extend((0..3).map(|i| Row::Wave(l, i, d + 1))) }
                    }
                }
                _ => {}
            }
        }
    }

    pub fn timeline(&mut self, ui: &mut Ui) {
        let p = self.proj.clone();
        self.comp_tabs(ui, &p);
        if self.show_queue {
            return self.queue_panel(ui);
        }
        let Some(cid) = self.comp else {
            ui.centered_and_justified(|ui| ui.weak("Timeline muncul setelah ada komposisi."));
            return;
        };
        let Some(c) = p.comp(cid) else { return };
        self.tl.drops.clear();
        let full = ui.available_rect_before_wrap();
        self.tl.left = self.tl.left.clamp(Cols::need(self.prefs.cols).max(380.), (full.width() - 200.).max(Cols::need(self.prefs.cols).max(380.)));
        let lx = full.left() + self.tl.left;
        let tw = (full.right() - lx - 14.).max(50.);
        if self.tl.fit {
            self.tl.pps = (tw - 16.) / c.dur.max(0.04) as f32;
            self.tl.off = 0.;
            self.tl.fit = false;
        }
        let head = Rect::from_min_size(full.min, vec2(full.width(), 58.));
        self.tl_header(ui, c, head, lx);
        // Pembatas kolom.
        let sep = ui.interact(Rect::from_min_max(pos2(lx - 3., full.top()), pos2(lx + 3., full.bottom())), ui.id().with("sep"), Sense::drag());
        if sep.hovered() || sep.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        self.tl.left += sep.drag_delta().x;

        let body = Rect::from_min_max(pos2(full.left(), head.bottom()), full.max);
        let track = Rect::from_min_max(pos2(lx, body.top()), body.max);
        let hover = ui.input(|i| i.pointer.hover_pos()).filter(|h| Rect::from_min_max(pos2(lx, full.top()), full.max).contains(*h));
        if let Some(h) = hover {
            // Alt/Ctrl+gulir = zoom waktu, Shift+gulir = geser.
            let (sc, md, zd) = ui.input(|i| (i.smooth_scroll_delta, i.modifiers, i.zoom_delta()));
            let f = if md.alt { (sc.y * 0.005).exp() } else { zd };
            if (f - 1.).abs() > 1e-4 {
                let at = self.tl.off + ((h.x - lx) / self.tl.pps) as f64;
                self.tl.pps = (self.tl.pps * f).clamp(tw / (c.dur as f32 * 1.5).max(0.1), c.fps as f32 * 60.);
                self.tl.off = at - ((h.x - lx) / self.tl.pps) as f64;
            }
            self.tl.off -= (sc.x / self.tl.pps) as f64;
        }
        self.tl.off = self.tl.off.clamp(0., (c.dur - (tw * 0.5 / self.tl.pps) as f64).max(0.));
        let (pps, off) = (self.tl.pps, self.tl.off);
        let x_of = move |t: f64| lx + ((t - off) as f32) * pps;
        let t_of = move |x: f32| off + ((x - lx) / pps) as f64;

        let rows = self.rows(c);
        let graph = self.tl.graph;
        let mut b = ui.new_child(egui::UiBuilder::new().max_rect(body));
        b.set_clip_rect(body.intersect(ui.clip_rect()));
        let mut hits: Vec<(Rect, KeySel)> = vec![];
        let sa = egui::ScrollArea::vertical().id_salt("tl").auto_shrink([false, false]);
        let sa = if ui.input(|i| i.modifiers.alt) { sa.enable_scrolling(false) } else { sa };
        let sa = match self.tl.top.take().and_then(|t| rows.iter().position(|r| matches!(r, Row::Layer(_, l) if l.id == t))) { Some(i) => sa.vertical_scroll_offset(i as f32 * ROW), None => sa };
        sa.show_viewport(&mut b, |ui, vp| {
            ui.set_height(rows.len() as f32 * ROW + 60.);
            let top = ui.max_rect().top();
            let bg = ui.interact(Rect::from_min_max(pos2(lx, body.top()), body.max), ui.id().with("bg"), if graph { Sense::hover() } else { Sense::click_and_drag() });
            for (i, r) in rows.iter().enumerate() {
                let y = top + i as f32 * ROW;
                if (i as f32 + 1.) * ROW < vp.top() || i as f32 * ROW > vp.bottom() {
                    continue;
                }
                let rr = Rect::from_min_size(pos2(full.left(), y), vec2(full.width(), ROW));
                let l = match r { Row::Layer(_, l) | Row::Group(l, ..) | Row::Prop(l, ..) | Row::Wave(l, ..) => *l };
                let sel = self.sel.contains(&l.id);
                let fill = match r { Row::Layer(..) if sel => HOVER, Row::Layer(..) => RAISED, _ => PANEL };
                ui.painter().rect_filled(rr.shrink2(vec2(0., 0.5)), 0., fill);
                match r { Row::Layer(_, l) => self.tl.drops.push((rr.intersect(body), l.id, None)), Row::Prop(l, _, q, _) => self.tl.drops.push((rr.intersect(body), l.id, Some(q.uid))), _ => {} }
                match r {
                    Row::Layer(n, l) => self.layer_row(ui, &p, c, *n, l, rr, lx, &x_of, &t_of, graph),
                    Row::Wave(l, n, d) => {
                        let all = Rect::from_min_size(pos2(x_of(l.tin), y - *n as f32 * ROW + 3.), vec2(x_of(l.tout) - x_of(l.tin), 3. * ROW - 6.));
                        let pt = ui.painter_at(Rect::from_min_max(pos2(lx, rr.top()), rr.max).intersect(ui.clip_rect()));
                        pt.hline(rr.x_range(), all.center().y, Stroke::new(1f32, LINE));
                        match self.wave(l, ui.ctx()) { Some(w) => self.draw_wave(&pt, l, &w, all, MINT, true, &t_of), None if *n == 1 => { pt.text(rr.left_center() + vec2(lx - rr.left() + 8., 0.), Align2::LEFT_CENTER, "Membaca suara...", sans(11.), MUTED); } None => {} }
                        if *n == 0 { ui.painter().text(pos2(rr.left() + 74. + *d as f32 * 14. + 8., rr.center().y), Align2::LEFT_CENTER, "Waveform", sans(12.), TEXT); }
                    }
                    Row::Group(l, g, d) => self.group_row(ui, l, g, *d, rr, lx),
                    Row::Prop(l, g, q, d) => {
                        self.prop_row(ui, &p, c, l, g, q, *d, rr, lx);
                        if !graph {
                            for (ki, k) in q.keys.iter().enumerate() {
                                let x = x_of(l.to_comp(k.t));
                                if x < lx - 6. || x > full.right() {
                                    continue;
                                }
                                let ks = KeySel { layer: l.id, prop: q.uid, t: us(k.t) };
                                let o = pos2(x, rr.center().y);
                                let on = self.keys.contains(&ks);
                                let prev = ki.checked_sub(1).map_or(k.interp, |j| q.keys[j].interp);
                                key_shape(&ui.painter_at(track.intersect(ui.clip_rect())), o, prev, k.interp, if on { EMBER } else { MINT });
                                hits.push((Rect::from_center_size(o, vec2(13., 16.)), ks));
                            }
                        }
                    }
                }
            }
            if !graph {
                self.key_input(ui, &bg, &hits, c, &t_of);
            }
            // Geser urutan layer dengan menyeret namanya.
            if let Some((id, _)) = self.tl.reorder {
                if let Some(m) = ui.input(|i| i.pointer.hover_pos()) {
                    let mut at = c.layers.len();
                    let mut yy = top + rows.len() as f32 * ROW;
                    for (i, r) in rows.iter().enumerate() {
                        if let Row::Layer(n, _) = r {
                            let y = top + i as f32 * ROW;
                            if m.y < y + ROW / 2. {
                                at = *n;
                                yy = y;
                                break;
                            }
                        }
                    }
                    ui.painter().hline(full.left()..=lx, yy, Stroke::new(2f32, EMBER));
                    if ui.input(|i| i.pointer.any_released()) {
                        self.tl.reorder = None;
                        let ids = if self.sel.contains(&id) { self.sel.clone() } else { vec![id] };
                        self.edit_comp("Layer Order", false, |c| {
                            let at = at - c.layers[..at.min(c.layers.len())].iter().filter(|l| ids.contains(&l.id)).count();
                            let (mv, mut rest): (Vec<Layer>, Vec<Layer>) = c.layers.drain(..).partition(|l| ids.contains(&l.id));
                            let at = at.min(rest.len());
                            rest.splice(at..at, mv);
                            c.layers = rest;
                        });
                    }
                }
            }
        });
        if graph {
            self.graph(ui, &p, c, track, &x_of, &t_of);
        }
        // Garis waktu, work area, playhead.
        let pt = ui.painter_at(Rect::from_min_max(pos2(lx, full.top()), full.max));
        for (a, z) in [(0., c.work.0), (c.work.1, c.dur)] {
            pt.rect_filled(Rect::from_min_max(pos2(x_of(a), body.top()), pos2(x_of(z), body.bottom())), 0., Color32::from_black_alpha(60));
        }
        pt.rect_filled(Rect::from_min_max(pos2(x_of(c.dur), body.top()), body.max), 0., Color32::from_black_alpha(110));
        let x = x_of(self.time);
        pt.vline(x, head.top() + 22. ..=body.bottom(), Stroke::new(1.5f32, EMBER));
        ui.painter().vline(lx, full.top()..=full.bottom(), Stroke::new(1f32, LINE));
        self.whip_end(ui, &p, c);
        // Jatuhkan item dari panel Project.
        if let Some(it) = egui::DragAndDrop::payload::<u64>(ui.ctx()) {
            if ui.input(|i| i.pointer.any_released()) && ui.input(|i| i.pointer.hover_pos()).is_some_and(|m| body.contains(m)) {
                let on = ui.input(|i| i.pointer.hover_pos()).and_then(|m| self.tl.drops.iter().find(|d| d.0.contains(m)).map(|d| d.1));
                match on.filter(|_| ui.input(|i| i.modifiers.alt)) { Some(l) => { let v = if self.sel.contains(&l) { self.sel.clone() } else { vec![l] }; self.replace_src(&v, *it) } None => self.insert_item(*it) }
                egui::DragAndDrop::clear_payload(ui.ctx());
            }
        }
    }

    fn comp_tabs(&mut self, ui: &mut Ui, p: &Project) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.;
            for id in self.tabs.clone() {
                let Some(it) = p.item(id) else { continue };
                let on = self.comp == Some(id) && !self.show_queue;
                let r = ui.selectable_label(on, format!("{}  {}", ic::FILM_STRIP, it.name));
                if r.clicked() {
                    self.show_queue = false;
                    self.open_comp(id);
                }
                if r.middle_clicked() {
                    self.close_tab(id);
                }
                r.context_menu(|ui| if ui.button("Close").clicked() { self.close_tab(id); ui.close_menu() });
            }
            let n = self.jobs.len();
            if ui.selectable_label(self.show_queue, if n > 0 { format!("{}  Render Queue ({n})", ic::EXPORT) } else { format!("{}  Render Queue", ic::EXPORT) }).clicked() {
                self.show_queue = !self.show_queue;
            }
        });
    }
    pub fn close_tab(&mut self, id: u64) {
        self.tabs.retain(|t| *t != id);
        if self.comp == Some(id) {
            self.comp = None;
            if let Some(t) = self.tabs.last().copied() { self.open_comp(t) } else { self.fix_selection() }
        }
    }

    fn tl_header(&mut self, ui: &mut Ui, c: &Comp, r: Rect, lx: f32) {
        ui.painter().rect_filled(r, 0., PANEL);
        let l = Rect::from_min_max(r.min + vec2(8., 0.), pos2(lx - 6., r.top() + 26.));
        let mut u = ui.new_child(egui::UiBuilder::new().max_rect(l).layout(egui::Layout::left_to_right(egui::Align::Center)));
        u.label(egui::RichText::new(c.timecode(self.time)).font(mono(16.)).color(EMBER));
        u.label(egui::RichText::new(format!("f{}", c.frame_of(self.time))).font(mono(11.)).color(MUTED)).on_hover_text("Nomor frame");
        let sr = u.add(egui::TextEdit::singleline(&mut self.tl.search).hint_text(format!("{} Search", ic::MAGNIFYING_GLASS)).desired_width(120.));
        if std::mem::take(&mut self.tl.find) { sr.request_focus() }
        for (i, on, tip, k) in [
            (ic::CHART_LINE, self.tl.graph, "Graph Editor (Shift+F3)", 0),
            (ic::EYE_SLASH, self.tl.shy, "Hide Shy Layers", 1),
            (ic::WIND, c.motion_blur, "Enable Motion Blur", 2),
            (ic::MAGNET, self.tl.snap, "Snapping", 3),
        ] {
            if icon_button(&mut u, i, on, tip).clicked() {
                match k { 0 => self.tl.graph = !self.tl.graph, 1 => self.tl.shy = !self.tl.shy, 2 => self.edit_comp("Enable Motion Blur", false, |c| c.motion_blur = !c.motion_blur), _ => self.tl.snap = !self.tl.snap }
            }
        }
        if self.tl.graph && u.selectable_label(self.tl.speed, "Speed Graph").on_hover_text("Edit Speed Graph").clicked() {
            self.tl.speed = !self.tl.speed;
        }
        // Judul kolom.
        let y = r.top() + 44.;
        let pt = ui.painter().clone();
        let col = Cols::new(r.left(), lx, self.prefs.cols);
        let src = self.prefs.cols & crate::tlx::SOURCE > 0;
        for (x, s, on) in [(col.name + 24., if src { "Source Name" } else { "Layer Name" }, true), (col.sw, "Switches", col.has_sw), (col.mode, "Mode", col.has_mode), (col.matte, "Track Matte", col.has_mode), (col.parent, "Parent & Link", col.has_par)] {
            if on { pt.text(pos2(x, y), Align2::LEFT_CENTER, s, sans(11.), MUTED); }
        }
        for (b, x, _) in &col.extra { pt.text(pos2(*x + 4., y), Align2::LEFT_CENTER, crate::tlx::col_name(*b), sans(11.), MUTED); }
        let hr = ui.interact(Rect::from_min_max(pos2(r.left(), y - 11.), pos2(lx - 4., y + 11.)), ui.id().with("cols"), Sense::click());
        hr.context_menu(|ui| self.cols_menu(ui));
        if hr.clicked() && hr.interact_pointer_pos().is_some_and(|m| m.x > col.name + 20. && m.x < col.sw - 4.) { self.prefs.cols ^= crate::tlx::SOURCE; self.prefs.save() }
        // Penggaris waktu.
        let ru = Rect::from_min_max(pos2(lx, r.top()), r.max);
        let resp = ui.interact(ru, ui.id().with("ruler"), Sense::click_and_drag());
        let (pps, off) = (self.tl.pps, self.tl.off);
        let x_of = |t: f64| lx + ((t - off) as f32) * pps;
        let t_of = |x: f32| off + ((x - lx) / pps) as f64;
        let pt = ui.painter_at(ru);
        pt.rect_filled(ru, 0., BG);
        let fd = 1. / c.fps;
        let step = [fd, fd * 2., fd * 5., fd * 10., 0.5, 1., 2., 5., 10., 30., 60., 300., 600.].into_iter().find(|s| *s as f32 * pps > 74.).unwrap_or(1800.);
        let mut k = (off / step).floor() as i64;
        while k as f64 * step <= t_of(ru.right()) {
            let t = k as f64 * step;
            let x = x_of(t);
            pt.vline(x, ru.top() + 12. ..=ru.top() + 22., Stroke::new(1f32, MUTED));
            pt.text(pos2(x + 3., ru.top() + 9.), Align2::LEFT_CENTER, if step >= 1. { let s = t.round() as i64; if s >= 60 { format!("{}:{:02}", s / 60, s % 60) } else { format!("{s}s") } } else { let f = c.frame_of(t); let b = c.fps.round() as i64; format!("{}:{:02}", f / b, f % b) }, mono(10.), MUTED);
            for j in 1..5 {
                pt.vline(x_of(t + step * j as f64 / 5.), ru.top() + 18. ..=ru.top() + 22., Stroke::new(1f32, LINE));
            }
            k += 1;
        }
        // Work area.
        let wy = ru.top() + 47.;
        pt.rect_filled(Rect::from_min_max(pos2(x_of(c.work.0), wy), pos2(x_of(c.work.1), wy + 7.)), 2., HOVER);
        for (i, t) in [c.work.0, c.work.1].into_iter().enumerate() {
            let h = Rect::from_center_size(pos2(x_of(t), wy + 3.5), vec2(8., 11.));
            pt.rect_filled(h, 2., MUTED);
            let d = ui.interact(h.expand(3.), ui.id().with(("work", i)), Sense::drag());
            if d.hovered() || d.dragged() { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal) }
            if let (true, Some(m)) = (d.dragged(), d.interact_pointer_pos()) {
                let nt = c.snap(t_of(m.x)).clamp(0., c.dur);
                self.edit_comp("Work area", true, |c| if i == 0 { c.work.0 = nt.min(c.work.1 - 1. / c.fps) } else { c.work.1 = nt.max(c.work.0 + 1. / c.fps) });
            }
        }
        // Frame siap di cache.
        if let Some(key) = self.frame_key() {
            for f in self.engine.on_disk(key) {
                pt.rect_filled(Rect::from_min_max(pos2(x_of(c.time_of(f)), ru.top() + 41.), pos2(x_of(c.time_of(f + 1)) + 0.5, ru.top() + 44.)), 0., SKY);
            }
            for f in self.engine.cached(key) {
                pt.rect_filled(Rect::from_min_max(pos2(x_of(c.time_of(f)), ru.top() + 41.), pos2(x_of(c.time_of(f + 1)) + 0.5, ru.top() + 44.)), 0., MINT);
            }
        }
        let mut ms: Vec<(usize, &bm_core::Marker)> = c.markers.iter().enumerate().collect();
        ms.sort_by(|a, b| a.1.t.total_cmp(&b.1.t));
        for (k, (i, m)) in ms.iter().enumerate() {
            let next = ms.get(k + 1).map_or(ru.right(), |n| x_of(n.1.t) - 8.);
            self.marker(ui, &pt, pos2(x_of(m.t), ru.top() + 31.5), m, None, *i, next, &t_of, &x_of);
        }
        let x = x_of(self.time);
        pt.add(egui::Shape::convex_polygon(vec![pos2(x - 6., ru.top() + 13.), pos2(x + 6., ru.top() + 13.), pos2(x + 6., ru.top() + 19.), pos2(x, ru.top() + 25.), pos2(x - 6., ru.top() + 19.)], EMBER, Stroke::NONE));
        if (resp.clicked() || resp.dragged()) && ui.input(|i| i.pointer.press_origin()).is_some() || resp.clicked() {
            if let Some(m) = resp.interact_pointer_pos() {
                let mut t = t_of(m.x);
                if ui.input(|i| i.modifiers.shift) { t = self.snap_time(c, t, &[]) }
                self.seek(t);
                if resp.dragged() && ui.input(|i| i.modifiers.command) { self.scrub_audio() }
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn layer_row(&mut self, ui: &mut Ui, p: &Project, c: &Comp, n: usize, l: &Layer, r: Rect, lx: f32, x_of: &dyn Fn(f64) -> f32, t_of: &dyn Fn(f32) -> f64, graph: bool) {
        let id = ui.id().with(("ly", l.id));
        let col = Cols::new(r.left(), lx, self.prefs.cols);
        let cell = |x: f32, w: f32| Rect::from_min_size(pos2(x, r.top()), vec2(w, ROW));
        let mut tog: Option<(&str, fn(&mut Layer))> = None;
        if mini(ui, cell(col.eye, 18.), id.with(1), if l.visible { ic::EYE } else { ic::EYE_CLOSED }, l.visible, "Video") { tog = Some(("Toggle Video", |l| l.visible = !l.visible)) }
        if has_sound(p, l) && mini(ui, cell(col.eye + 18., 18.), id.with(2), if l.audio { ic::SPEAKER_HIGH } else { ic::SPEAKER_SLASH }, l.audio, "Audio") { tog = Some(("Toggle Audio", |l| l.audio = !l.audio)) }
        if mini(ui, cell(col.eye + 36., 18.), id.with(3), ic::CIRCLE, l.solo, "Solo") { tog = Some(("Solo", |l| l.solo = !l.solo)) }
        if mini(ui, cell(col.eye + 54., 18.), id.with(4), if l.lock { ic::LOCK_SIMPLE } else { ic::LOCK_SIMPLE_OPEN }, l.lock, "Lock") { tog = Some(("Lock Layer", |l| l.lock = !l.lock)) }
        let arrow = ui.interact(cell(col.name, 16.), id.with("open"), Sense::click());
        let open = self.tl.open.contains(&l.id);
        ui.painter().text(arrow.rect.center(), Align2::CENTER_CENTER, if open { ic::CARET_DOWN } else { ic::CARET_RIGHT }, sans(12.), MUTED);
        if arrow.clicked() {
            self.tl.reveal = None;
            if open { self.tl.open.remove(&l.id); } else { self.tl.open.insert(l.id); }
        }
        let chip = Rect::from_center_size(pos2(col.name + 23., r.center().y), vec2(9., 9.));
        let cr = ui.interact(chip.expand(3.), id.with("chip"), Sense::click());
        ui.painter().rect_filled(chip, 2., LABELS[l.color as usize % 16]);
        egui::popup::popup_below_widget(ui, id.with("cp"), &cr, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.horizontal(|ui| for (i, k) in LABELS.iter().enumerate() {
                let (b, resp) = ui.allocate_exact_size(vec2(16., 16.), Sense::click());
                ui.painter().rect_filled(b, 3., *k);
                if resp.clicked() { let ids = self.target(l.id); self.edit_layers("Label", false, &ids, |l| l.color = i as u8) }
            });
        });
        if cr.clicked() { ui.memory_mut(|m| m.toggle_popup(id.with("cp"))) }
        let nr = Rect::from_min_max(pos2(col.name + 32., r.top()), pos2(col.sw - 4., r.bottom()));
        if self.tl.rename.as_ref().is_some_and(|x| x.0 == l.id) {
            let (_, mut s, first) = self.tl.rename.take().unwrap_or_default();
            let e = ui.put(nr.shrink(2.), egui::TextEdit::singleline(&mut s));
            if first { e.request_focus() }
            if e.lost_focus() {
                if !s.trim().is_empty() && !ui.input(|i| i.key_pressed(egui::Key::Escape)) { self.edit_layers("Rename Layer", false, &[l.id], |l| l.name = s.trim().into()) }
            } else {
                self.tl.rename = Some((l.id, s, false));
            }
        } else {
            let resp = ui.interact(nr, id.with("name"), Sense::click_and_drag());
            let ico = match l.kind { LayerKind::Item(i) => if p.comp(i).is_some() { ic::FILM_STRIP } else if p.footage(i).is_some_and(|f| f.w == 0) { ic::WAVEFORM } else { ic::IMAGE }, LayerKind::Solid if l.adjustment => ic::CIRCLE_HALF, LayerKind::Solid => ic::SQUARE, LayerKind::Shape => ic::SHAPES, LayerKind::Mesh => ic::CUBE, LayerKind::Text => ic::TEXT_T, LayerKind::Null => ic::CROSSHAIR, LayerKind::Camera => ic::VIDEO_CAMERA, LayerKind::Light => ic::LIGHTBULB };
            let pt = ui.painter_at(nr);
            pt.text(nr.left_center(), Align2::LEFT_CENTER, format!("{}", n + 1), mono(10.), MUTED);
            pt.text(nr.left_center() + vec2(20., 0.), Align2::LEFT_CENTER, ico, sans(13.), MUTED);
            let src = match l.kind { LayerKind::Item(i) if self.prefs.cols & crate::tlx::SOURCE > 0 => p.item(i).map(|i| i.name.as_str()), _ => None };
            pt.text(nr.left_center() + vec2(38., 0.), Align2::LEFT_CENTER, src.unwrap_or(&l.name), sans(13.), if l.visible { TEXT } else { MUTED });
            if resp.drag_started() { self.tl.reorder = Some((l.id, n)) }
            self.pick(ui, &resp, c, l.id);
            if resp.double_clicked() { self.tl.rename = Some((l.id, l.name.clone(), true)) }
            resp.context_menu(|ui| self.layer_menu(ui));
        }
        // Sakelar.
        let vis = l.is_visual();
        let mut x = col.sw;
        for (k, i, on, tip, f) in [
            (10, ic::MASK_HAPPY, l.shy, "Shy", (|l: &mut Layer| l.shy = !l.shy) as fn(&mut Layer)),
            (11, ic::FUNCTION, l.fx_on, "Effects Switch", |l| l.fx_on = !l.fx_on),
            (12, ic::WIND, l.motion_blur, "Motion Blur", |l| l.motion_blur = !l.motion_blur),
            (13, ic::CIRCLE_HALF, l.adjustment, "Adjustment Layer", |l| l.adjustment = !l.adjustment),
            (15, ic::SUN, l.collapse, "Collapse Transformations", |l| l.collapse = !l.collapse),
            (14, ic::CUBE, l.three_d, "3D Layer", |l| l.three_d = !l.three_d),
        ] {
            let show = match k { 10 => true, 15 => matches!(l.kind, LayerKind::Item(i) if p.comp(i).is_some()), 14 => vis || l.kind == LayerKind::Null, 11 => l.effects().next().is_some(), 13 => vis && l.kind != LayerKind::Text, _ => vis };
            if col.has_sw && show && mini(ui, cell(x, 18.), id.with(k), i, on, tip) { tog = Some((tip, f)) }
            x += 18.;
        }
        if let Some((n, f)) = tog {
            let ids = self.target(l.id);
            if n != "3D Layer" || !self.keep_3d(&ids) { self.edit_layers(n, false, &ids, f) }
        }
        if col.has_mode && (vis || l.adjustment) {
            let mut m = l.blend;
            self.combo(ui, cell(col.mode, col.matte - col.mode - 4.), id.with("mode"), l.blend.label(), |ui| for (b, n) in Blend::ALL {
                if ui.selectable_label(m == *b, *n).clicked() { m = *b }
                if matches!(b, Blend::Dissolve | Blend::DarkerColor | Blend::LighterColor | Blend::HardMix | Blend::Divide | Blend::Luminosity) { ui.separator(); }
            });
            if m != l.blend { let ids = self.target(l.id); self.edit_layers("Blending Mode", false, &ids, |l| l.blend = m) }
            let cur = l.matte.and_then(|m| c.layer(m.layer)).map(|x| x.name.clone());
            let mut nm = l.matte;
            self.combo(ui, cell(col.matte, col.parent - col.matte - 4.), id.with("matte"), cur.as_deref().unwrap_or("-"), |ui| {
                if let Some(m) = &mut nm {
                    for (k, n) in [(MatteMode::Alpha, "Alpha Matte"), (MatteMode::AlphaInv, "Alpha Inverted Matte"), (MatteMode::Luma, "Luma Matte"), (MatteMode::LumaInv, "Luma Inverted Matte")] { ui.radio_value(&mut m.mode, k, n); }
                    ui.separator();
                }
                if ui.selectable_label(nm.is_none(), "None").clicked() { nm = None }
                for x in c.layers.iter().filter(|x| x.id != l.id && x.is_visual()) {
                    if ui.selectable_label(nm.is_some_and(|m| m.layer == x.id), &x.name).clicked() { nm = Some(Matte { layer: x.id, mode: nm.map_or(MatteMode::Alpha, |m| m.mode) }) }
                }
            });
            if nm != l.matte {
                let hide = nm.filter(|m| l.matte.map(|o| o.layer) != Some(m.layer)).map(|m| m.layer);
                let me = l.id;
                self.edit_comp("Track Matte", false, |c| { if let Some(l) = c.layer_mut(me) { l.matte = nm } if let Some(h) = hide.and_then(|h| c.layer_mut(h)) { h.visible = false } });
            }
        }
        self.extra_cells(ui, p, c, l, r, &col);
        let mut np = l.parent;
        if col.has_par { self.whip_icon(ui, cell(col.parent, 16.), id.with("whip"), crate::tlx::Whip { layer: l.id, prop: None, from: pos2(col.parent + 8., r.center().y) }) }
        if col.has_par { self.combo(ui, cell(col.parent + 16., col.par_w - 20.), id.with("par"), l.parent.and_then(|x| c.layer(x)).map_or("-", |x| &x.name), |ui| {
            if ui.selectable_label(np.is_none(), "None").clicked() { np = None }
            for x in c.layers.iter().filter(|x| c.can_parent(l.id, x.id)) { if ui.selectable_label(np == Some(x.id), &x.name).clicked() { np = Some(x.id) } }
        }) }
        if np != l.parent {
            let (cid, t, ids) = (self.comp.unwrap_or(0), self.time, self.target(l.id));
            self.edit("Parent Layer", false, |p| for i in ids { ops::set_parent(p, cid, i, np, t); });
        }
        if graph { return }
        // Bilah durasi.
        let tr = Rect::from_min_max(pos2(lx, r.top()), r.max).intersect(ui.clip_rect());
        let pt = ui.painter_at(tr);
        let bar = Rect::from_min_max(pos2(x_of(l.tin), r.top() + 3.), pos2(x_of(l.tout), r.bottom() - 3.));
        let k = LABELS[l.color as usize % 16];
        let sel = self.sel.contains(&l.id);
        pt.rect(bar, 3., k.gamma_multiply(if !l.visible { 0.3 } else if sel { 0.95 } else { 0.62 }), if sel { Stroke::new(1f32, TEXT) } else { Stroke::NONE });
        if self.prefs.play.wave && l.audio && has_sound(p, l) {
            let only = matches!(l.kind, LayerKind::Item(i) if p.footage(i).is_some_and(|f| f.w == 0));
            if let Some(w) = self.wave(l, ui.ctx()) { self.draw_wave(&pt, l, &w, if only { bar.shrink2(vec2(0., 1.)) } else { Rect::from_min_max(pos2(bar.left(), bar.center().y), bar.max) }, Color32::from_black_alpha(if only { 150 } else { 110 }), only, t_of) }
        }
        if let (LayerKind::Item(i), false) = (&l.kind, l.remap) {
            // Batas sumber footage.
            if let Some((_, d)) = p.item_size(*i).filter(|s| s.1 > 0.) {
                let (a, z) = (l.start, l.start + d * l.stretch.abs() / 100.);
                pt.rect_stroke(Rect::from_min_max(pos2(x_of(a), bar.top()), pos2(x_of(z), bar.bottom())), 3., Stroke::new(1f32, k.gamma_multiply(0.45)));
            }
        }
        let marks = |a: &mut App, ui: &mut Ui| {
            let mut ms: Vec<(usize, &bm_core::Marker)> = l.markers.iter().enumerate().collect();
            ms.sort_by(|a, b| l.to_comp(a.1.t).total_cmp(&l.to_comp(b.1.t)));
            for (k, (i, m)) in ms.iter().enumerate() {
                let next = ms.get(k + 1).map_or(tr.right(), |n| x_of(l.to_comp(n.1.t)) - 7.);
                a.marker(ui, &pt, pos2(x_of(l.to_comp(m.t)), bar.center().y), m, Some(l.id), *i, next, t_of, x_of);
            }
        };
        if l.lock { return marks(self, ui) }
        let hb = Rect::from_min_max(pos2(bar.left(), r.top()), pos2(bar.right(), r.bottom())).intersect(tr);
        if hb.width() <= 0. { return }
        let resp = ui.interact(hb, id.with("bar"), Sense::click_and_drag());
        marks(self, ui);
        let part = |x: f32| if bar.width() > 24. && x - bar.left() < 7. { 1 } else if bar.width() > 24. && bar.right() - x < 7. { 2 } else { 0 };
        if let Some(h) = resp.hover_pos() { if part(h.x) > 0 { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal) } }
        self.pick(ui, &resp, c, l.id);
        if resp.double_clicked() { if let LayerKind::Item(i) = l.kind { if p.comp(i).is_some() { self.open_comp(i) } } }
        resp.context_menu(|ui| self.layer_menu(ui));
        if resp.drag_started() {
            if let Some(m) = ui.input(|i| i.pointer.press_origin()) {
                if !self.sel.contains(&l.id) { self.select(l.id, false) }
                let orig = c.layers.iter().filter(|x| self.sel.contains(&x.id) && !x.lock).map(|x| (x.id, x.start, x.tin, x.tout)).collect();
                self.tl.drag = Some(TDrag::Bar { t0: t_of(m.x), orig, part: part(m.x) });
            }
        }
        if let (true, Some(TDrag::Bar { t0, orig, part }), Some(m)) = (resp.dragged(), self.tl.drag.clone(), resp.interact_pointer_pos()) {
            let mut d = t_of(m.x) - t0;
            let ids: Vec<u64> = orig.iter().map(|o| o.0).collect();
            if let Some(o) = orig.iter().find(|o| o.0 == l.id) {
                // Rekatkan tepi ke titik penting terdekat.
                let e: Vec<f64> = match part { 1 => vec![o.2], 2 => vec![o.3], _ => vec![o.2, o.3] };
                let best = e.iter().map(|x| (self.snap_time(c, x + d, &ids), x + d)).min_by(|a, b| (a.0 - a.1).abs().total_cmp(&(b.0 - b.1).abs()));
                if let Some((s, x)) = best { d += s - x }
                d = c.snap(o.2 + d) - c.snap(o.2);
            }
            let fd = 1. / c.fps;
            self.edit_layers(["Move Layer", "Trim In Point", "Trim Out Point"][part as usize], true, &ids, |l| {
                let Some(o) = orig.iter().find(|o| o.0 == l.id) else { return };
                match part { 1 => l.tin = (o.2 + d).min(o.3 - fd), 2 => l.tout = (o.3 + d).max(o.2 + fd), _ => (l.start, l.tin, l.tout) = (o.1 + d, o.2 + d, o.3 + d) }
            });
        }
        if resp.drag_stopped() { self.tl.drag = None }
    }
    fn combo(&self, ui: &mut Ui, r: Rect, id: egui::Id, text: &str, f: impl FnOnce(&mut Ui)) {
        let resp = ui.interact(r.shrink2(vec2(0., 3.)), id, Sense::click());
        if resp.hovered() { ui.painter().rect_filled(resp.rect, 3., HOVER); }
        ui.painter_at(r).text(r.left_center() + vec2(4., 0.), Align2::LEFT_CENTER, text, sans(12.), if text == "-" { MUTED } else { TEXT });
        let pid = id.with("pop");
        if resp.clicked() { ui.memory_mut(|m| m.toggle_popup(pid)) }
        egui::popup::popup_below_widget(ui, pid, &resp, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(150.);
            egui::ScrollArea::vertical().max_height(360.).min_scrolled_height(360.).show(ui, f);
        });
    }
    /// Layer yang terkena sakelar: seluruh pilihan bila baris itu ikut terpilih.
    fn target(&self, id: u64) -> Vec<u64> {
        if self.sel.contains(&id) { self.sel.clone() } else { vec![id] }
    }
    fn pick(&mut self, ui: &Ui, r: &egui::Response, c: &Comp, id: u64) {
        let md = ui.input(|i| i.modifiers);
        if r.clicked() {
            if let (true, Some(a), Some(b)) = (md.shift, self.sel.last().and_then(|s| c.index_of(*s)), c.index_of(id)) {
                for l in &c.layers[a.min(b)..=a.max(b)] { if !self.sel.contains(&l.id) { self.sel.push(l.id) } }
            } else {
                self.select(id, md.command);
            }
        } else if r.secondary_clicked() && !self.sel.contains(&id) {
            self.select(id, false);
        }
    }
    /// Waktu terdekat yang layak direkati: playhead, tepi layer, marker, work area.
    pub fn snap_time(&self, c: &Comp, t: f64, skip: &[u64]) -> f64 {
        if !self.tl.snap { return t }
        let lim = (8. / self.tl.pps) as f64;
        let mut v = vec![0., c.dur, self.time, c.work.0, c.work.1];
        v.extend(c.markers.iter().map(|m| m.t));
        for l in c.layers.iter().filter(|l| !skip.contains(&l.id)) { v.extend([l.tin, l.tout]) }
        v.into_iter().filter(|x| (x - t).abs() < lim).min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs())).unwrap_or(t)
    }

    fn group_row(&mut self, ui: &mut Ui, l: &Layer, g: &Group, d: usize, r: Rect, lx: f32) {
        let id = ui.id().with(("gr", g.uid));
        let x = r.left() + 74. + d as f32 * 14.;
        let open = self.tl.open.contains(&g.uid);
        let nr = Rect::from_min_max(pos2(x, r.top()), pos2(lx - 60., r.bottom()));
        let resp = ui.interact(nr, id, Sense::click());
        let sel = self.group == Some(g.uid);
        if sel { ui.painter().rect_filled(nr, 3., EMBER_DIM); }
        let pt = ui.painter_at(nr);
        pt.text(pos2(x + 8., r.center().y), Align2::CENTER_CENTER, if open { ic::CARET_DOWN } else { ic::CARET_RIGHT }, sans(11.), MUTED);
        pt.text(pos2(x + 20., r.center().y), Align2::LEFT_CENTER, &g.name, sans(12.), if g.enabled { TEXT } else { MUTED });
        if self.prefs.cols & crate::tlx::RENDER > 0 && g.kind.starts_with("fx.") { if let Some(ms) = bm_render::timing::of(l.id, Some(g.uid)) { pt.text(pos2(nr.right() - 4., r.center().y), Align2::RIGHT_CENTER, crate::more::millis(ms), mono(10.), crate::more::heat(ms)); } }
        if resp.clicked() {
            let caret = resp.interact_pointer_pos().is_some_and(|m| m.x < x + 18.);
            if removable(&g.kind) && !caret {
                if !self.sel.contains(&l.id) { self.select(l.id, false) }
                self.group = Some(g.uid);
                if g.kind == "mask" { self.prop = g.prop("path").map(|p| (l.id, p.uid)) }
            } else if open { self.tl.open.remove(&g.uid); } else { self.tl.open.insert(g.uid); }
        }
        if resp.double_clicked() { if open { self.tl.open.remove(&g.uid); } else { self.tl.open.insert(g.uid); } }
        if removable(&g.kind) {
            let e = Rect::from_min_size(pos2(lx - 58., r.top()), vec2(18., ROW));
            if mini(ui, e, id.with("on"), ic::EYE, g.enabled, "Nyalakan") { self.group_edit(l.id, g.uid, "Nyalakan grup", |g| g.enabled = !g.enabled) }
            resp.context_menu(|ui| self.group_menu(ui, l.id, g));
        }
        if matches!(g.kind.as_str(), "contents" | "shape.group" | "animators" | "animator") {
            let b = Rect::from_min_size(pos2(lx - 38., r.top()), vec2(30., ROW));
            let br = ui.interact(b, id.with("add"), Sense::click()).on_hover_text("Add");
            ui.painter().text(b.center(), Align2::CENTER_CENTER, ic::PLUS_CIRCLE, sans(14.), if br.hovered() { EMBER } else { MUTED });
            if br.clicked() { ui.memory_mut(|m| m.toggle_popup(id.with("ap"))) }
            egui::popup::popup_below_widget(ui, id.with("ap"), &br, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                ui.set_min_width(170.);
                self.add_menu(ui, l.id, g);
            });
        }
    }
    pub fn add_menu(&mut self, ui: &mut Ui, layer: u64, g: &Group) {
        if g.kind == "animator" {
            ui.label(egui::RichText::new("Selector").small().color(MUTED));
            self.add_kinds(ui, layer, g);
            ui.separator();
            ui.label(egui::RichText::new("Property").small().color(MUTED));
            egui::ScrollArea::vertical().max_height(170.).show(ui, |ui| for (k, v) in ANIM_MORE {
                let (Some(s), Some(p)) = (prop_spec("animator", k), g.prop(k)) else { continue };
                if p.animated() || changed(g, p, [1.; 2]) { continue }
                if ui.button(s.label).clicked() {
                    self.group_edit(layer, g.uid, "Add Animator Property", |g| if let Some(p) = g.prop_mut(k) { p.value = match p.value { Value::V2(_) => Value::V2([0., *v]), _ => Value::Num(*v) } });
                    self.tl.open.insert(g.uid);
                    ui.close_menu();
                }
            });
            return;
        }
        self.add_kinds(ui, layer, g)
    }
    fn add_kinds(&mut self, ui: &mut Ui, layer: u64, g: &Group) {
        let kinds: Vec<&str> = if g.kind == "animators" { vec!["animator"] } else if g.kind == "animator" { vec!["sel.range", "sel.wiggly", "sel.expr"] } else { bm_core::registry::GROUPS.iter().filter(|s| s.cat == "Shape").map(|s| s.kind).collect() };
        for k in kinds {
            let Some(s) = group_spec(k) else { continue };
            if ui.button(s.label).clicked() {
                let mut n = new_group(k, [300., 200.]);
                if k == "shape.group" { n = n.push(new_group("shape.transform", [1., 1.])) }
                if k == "animator" { n = n.with("opacity", Value::Num(0.)) }
                let (gu, nu) = (g.uid, n.uid);
                // Modifier diletakkan setelah path tetapi sebelum fill/stroke.
                let shape = matches!(k, "shape.rect" | "shape.ellipse" | "shape.star" | "shape.path" | "shape.group");
                self.edit_layers("Add", false, &[layer], |l| if let Some(g) = l.root.find_group_mut(gu) {
                    let at = if shape { 0 } else { g.items.iter().position(|n| matches!(n, Node::Group(g) if matches!(g.kind.as_str(), "shape.fill" | "shape.gfill" | "shape.stroke" | "shape.gstroke" | "shape.transform"))).unwrap_or(g.items.len()) };
                    let at = if k == "animator" || k.starts_with("sel.") { g.items.len() } else if k == "shape.repeater" { g.items.iter().position(|n| matches!(n, Node::Group(g) if g.kind == "shape.transform")).unwrap_or(g.items.len()) } else { at };
                    g.items.insert(at, Node::Group(n.clone()))
                });
                self.tl.open.extend([gu, nu]);
                self.group = Some(nu);
                ui.close_menu();
            }
        }
    }
    pub fn group_edit(&mut self, layer: u64, g: u64, label: &str, mut f: impl FnMut(&mut Group)) {
        self.edit_layers(label, false, &[layer], |l| if let Some(g) = l.root.find_group_mut(g) { f(g) });
    }
    pub fn group_menu(&mut self, ui: &mut Ui, layer: u64, g: &Group) {
        let u = g.uid;
        if ui.button("Duplicate").clicked() {
            self.edit_layers("Duplicate Group", false, &[layer], |l| dup_group(&mut l.root, u));
            ui.close_menu();
        }
        if ui.button("Move Up").clicked() { self.edit_layers("Reorder Group", false, &[layer], |l| { l.root.move_group(u, -1); }); ui.close_menu() }
        if ui.button("Move Down").clicked() { self.edit_layers("Reorder Group", false, &[layer], |l| { l.root.move_group(u, 1); }); ui.close_menu() }
        if ui.button("Reset").clicked() {
            let s = self.size();
            self.group_edit(layer, u, "Reset Group", |g| { let d = new_group(&g.kind, s); for n in d.items { if let Node::Prop(p) = n { if let Some(q) = g.prop_mut(&p.key) { q.value = p.value; q.keys.clear(); q.expr = None } } } });
            ui.close_menu();
        }
        if g.kind.starts_with("fx.") && bm_core::plugin::usable(&g.kind) && !g.groups().any(|x| x.kind == "opt.mask") && ui.button("Compositing Options").on_hover_text("Batasi efek ini dengan mask, matte, atau opasitas").clicked() {
            self.group_edit(layer, u, "Compositing Options", |g| g.items.push(Node::Group(new_group("opt.mask", [1.; 2]))));
            ui.close_menu();
        }
        if g.kind.starts_with("fx.") && ui.button("Create Plugin...").on_hover_text("Simpan efek ini dengan pengaturannya sebagai plugin sendiri").clicked() { self.sel = vec![layer]; self.make_plugin(Some(u)); ui.close_menu() }
        if ui.button("Delete").clicked() { self.edit_layers("Delete Group", false, &[layer], |l| { l.root.remove_group(u); }); ui.close_menu() }
    }

    #[allow(clippy::too_many_arguments)]
    fn prop_row(&mut self, ui: &mut Ui, p: &Project, c: &Comp, l: &Layer, g: &Group, q: &Prop, d: usize, r: Rect, lx: f32) {
        let x = r.left() + 8.;
        let sel = self.prop == Some((l.id, q.uid));
        let nx = r.left() + 74. + d as f32 * 14.;
        let id = ui.id().with(("pr", q.uid));
        let nr = Rect::from_min_max(pos2(nx, r.top()), pos2(nx + 156., r.bottom()));
        let resp = ui.interact(nr, id, Sense::click());
        if sel { ui.painter().rect_filled(Rect::from_min_max(pos2(nx, r.top() + 1.), pos2(lx - 2., r.bottom() - 1.)), 3., EMBER_DIM.gamma_multiply(0.6)); }
        self.key_controls(ui, c, l, q, Rect::from_min_size(pos2(x, r.top()), vec2(70., ROW)));
        let lab = if self.tl.reveal.is_some() || !self.tl.search.is_empty() { if g.kind == "transform" { label(g, q).to_string() } else { format!("{} / {}", g.name, label(g, q)) } } else { label(g, q).into() };
        ui.painter_at(nr).text(pos2(nx + 6., r.center().y), Align2::LEFT_CENTER, lab, sans(12.), if q.expr.is_some() && q.expr_on { EMBER } else { TEXT });
        if resp.clicked() {
            if !self.sel.contains(&l.id) { self.select(l.id, ui.input(|i| i.modifiers.command)) }
            self.prop = Some((l.id, q.uid));
            self.keys = q.keys.iter().map(|k| KeySel { layer: l.id, prop: q.uid, t: us(k.t) }).collect();
        }
        resp.context_menu(|ui| self.prop_menu(ui, l, q));
        self.whip_icon(ui, Rect::from_min_size(pos2(nx + 156., r.top()), vec2(16., ROW)), id.with("whip"), crate::tlx::Whip { layer: l.id, prop: Some(q.uid), from: pos2(nx + 164., r.center().y) });
        let vr = Rect::from_min_max(pos2(nx + 174., r.top() + 2.), pos2(lx - 4., r.bottom() - 2.));
        if vr.width() < 20. { return }
        let mut u = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(vr).layout(egui::Layout::left_to_right(egui::Align::Center)));
        u.set_clip_rect(vr.intersect(ui.clip_rect()));
        self.value_editor(&mut u, p, c, l, g, q);
    }
    /// Editor nilai lengkap dengan ekspresi; dipakai timeline dan panel efek.
    pub fn value_editor(&mut self, u: &mut Ui, p: &Project, c: &Comp, l: &Layer, g: &Group, q: &Prop) {
        let Some(s) = prop_spec(&g.kind, &q.key) else { return };
        let id = egui::Id::new(("val", q.uid));
        if matches!(q.value, Value::Curve(_)) && u.available_height() < 60. {
            u.weak("Open in Effect Controls");
            return;
        }
        let has = q.expr.is_some() && q.expr_on;
        let r = eval_prop_result(p, c, l, q, self.time);
        if let Err(e) = &r {
            u.label(egui::RichText::new(ic::WARNING).color(ROSE)).on_hover_text(e);
        }
        if has {
            // Nilai hasil ekspresi hanya dibaca.
            let v = r.unwrap_or_else(|_| q.at(l.local(self.time)));
            let t = match &v { Value::Text(t) => t.replace('\n', " "), v => v.comps().iter().map(|x| format!("{x:.1}")).collect::<Vec<_>>().join(", ") };
            if u.add(egui::Label::new(egui::RichText::new(format!("{} {t}", ic::FUNCTION)).color(EMBER)).sense(Sense::click()).truncate()).on_hover_text("Klik untuk mengubah ekspresi").clicked() { self.open_expr(l, q) }
            return;
        }
        if s.kind == PKind::Button {
            if u.button("Run").clicked() { self.plugin_changed(l.id, g.uid, &q.key) }
            return;
        }
        let v = q.at(l.local(self.time));
        if let Some(n) = widgets::value(u, id, s, &v, l.is_3d(), c, l.id) {
            self.set_prop(l.id, q.uid, n);
            // Pilihan dan centang di plugin sering ikut mengatur parameter lain, misalnya daftar preset.
            if g.kind.starts_with(bm_core::registry::PLUGIN) && matches!(s.kind, PKind::Choice(_) | PKind::Check | PKind::File(_)) { self.plugin_changed(l.id, g.uid, &q.key) }
        }
    }
    pub fn open_expr(&mut self, l: &Layer, q: &Prop) {
        self.dialog = Some(Dialog::Expr { layer: l.id, prop: q.uid, src: q.expr.clone().unwrap_or_else(|| "value".into()), err: None });
    }
    pub fn key_controls(&mut self, ui: &mut Ui, c: &Comp, l: &Layer, q: &Prop, r: Rect) {
        let id = ui.id().with(("kc", q.uid));
        let lt = l.local(self.time);
        let cell = |i: f32| Rect::from_min_size(pos2(r.left() + i * 17., r.top()), vec2(17., r.height()));
        if mini(ui, cell(0.), id.with(0), ic::TIMER, q.animated(), if q.animated() { "Remove All Keyframes" } else { "Add Keyframe (Stopwatch)" }) {
            // Alt+klik menambah atau membuang ekspresi.
            if ui.input(|i| i.modifiers.alt) { if q.expr.is_some() { self.edit_prop("Remove Expression", false, l.id, q.uid, |p, _| p.expr = None) } else { self.open_expr(l, q) } return }
            self.edit_prop("Toggle Stopwatch", false, l.id, q.uid, |p, t| if p.animated() { p.value = p.at(t); p.keys.clear() } else { let v = p.value.clone(); p.set_key(t, v); });
            self.prop = Some((l.id, q.uid));
        }
        // Panel sempit hanya memuat jam; navigasi keyframe ada di timeline.
        if !q.animated() || r.width() < 60. { return }
        let e = 1e-3;
        let (pv, nx) = (q.keys.iter().rev().find(|k| k.t < lt - e).map(|k| l.to_comp(k.t)), q.keys.iter().find(|k| k.t > lt + e).map(|k| l.to_comp(k.t)));
        if mini(ui, cell(1.), id.with(1), ic::CARET_LEFT, pv.is_some(), "Previous Keyframe") { if let Some(t) = pv { self.seek(t) } }
        let at = q.keys.iter().position(|k| (k.t - lt).abs() < 0.4 / c.fps);
        if mini(ui, cell(2.), id.with(2), ic::DIAMOND, at.is_some(), if at.is_some() { "Delete Keyframes" } else { "Add Keyframe" }) {
            self.edit_prop("Keyframe", false, l.id, q.uid, |p, t| match at { Some(i) => { if p.keys.len() == 1 { p.value = p.keys[0].v.clone() } p.keys.remove(i); } None => { let v = p.at(t); p.set_key(t, v); } });
        }
        if mini(ui, cell(3.), id.with(3), ic::CARET_RIGHT, nx.is_some(), "Next Keyframe") { if let Some(t) = nx { self.seek(t) } }
    }
    pub fn prop_menu(&mut self, ui: &mut Ui, l: &Layer, q: &Prop) {
        if ui.button(if q.expr.is_some() { "Edit Expression..." } else { "Add Expression..." }).clicked() { self.open_expr(l, q); ui.close_menu() }
        if q.expr.is_some() {
            if ui.button(if q.expr_on { "Disable Expression" } else { "Enable Expression" }).clicked() { self.edit_prop("Expression", false, l.id, q.uid, |p, _| p.expr_on = !p.expr_on); ui.close_menu() }
            if ui.button("Remove Expression").clicked() { self.edit_prop("Remove Expression", false, l.id, q.uid, |p, _| p.expr = None); ui.close_menu() }
            if ui.button("Convert Expression to Keyframes").clicked() {
                let (p, t0) = (self.proj.clone(), self.time);
                if let Some(c) = self.comp.and_then(|i| p.comp(i)) {
                    let keys: Vec<Key> = (c.frame_of(l.tin)..c.frame_of(l.tout)).map(|f| { let t = c.time_of(f); Key::new(l.local(t), eval_prop(&p, c, l, q, t)) }).collect();
                    let _ = t0;
                    self.edit_prop("Convert Expression to Keyframes", false, l.id, q.uid, |p, _| { p.keys = keys; p.expr = None });
                }
                ui.close_menu();
            }
        }
        let dims = q.key == "position" && matches!(q.value, Value::V3(_)) || bm_core::anim::SPLIT.contains(&q.key.as_str());
        if dims && l.root.find_prop(q.uid).is_some_and(|(g, _)| g.kind == "transform") {
            if ui.selectable_label(q.key != "position", "Separate Dimensions").clicked() { if !self.sel.contains(&l.id) { self.select(l.id, false) } self.run(Cmd::Separate, ui.ctx()); ui.close_menu() }
        }
        ui.separator();
        self.essential_menu(ui, l, q);
        if ui.button("Copy with Property Links").clicked() {
            if let Some((g, _)) = l.root.find_prop(q.uid) {
                ui.ctx().copy_text(link(l, g, q));
                self.say("Tautan properti disalin. Tempel di ekspresi properti lain.");
            }
            ui.close_menu();
        }
        if ui.button("Reset").clicked() {
            let s = self.size();
            if let Some(v) = l.root.find_prop(q.uid).and_then(|(g, _)| new_group(&g.kind, s).prop(if q.key.starts_with("position_") { "position" } else { &q.key }).map(|p| p.value.clone())) {
                let v = if let Some(i) = bm_core::anim::SPLIT.iter().position(|k| *k == q.key) { Value::Num([s[0] / 2., s[1] / 2., 0.][i]) } else if q.key == "position" && matches!(v, Value::V3(_)) { Value::V3([s[0] / 2., s[1] / 2., 0.]) } else { v };
                self.set_prop(l.id, q.uid, v);
            }
            ui.close_menu();
        }
    }

    fn key_input(&mut self, ui: &mut Ui, bg: &egui::Response, hits: &[(Rect, KeySel)], c: &Comp, t_of: &dyn Fn(f32) -> f64) {
        let md = ui.input(|i| i.modifiers);
        for (r, k) in hits {
            let r = r.intersect(ui.clip_rect());
            if r.width() <= 0. || r.height() <= 0. { continue }
            let resp = ui.interact(r, ui.id().with(("key", k.prop, k.t)), Sense::click_and_drag());
            let pick = |s: &mut Self| if !s.keys.contains(k) { if !md.shift && !md.command { s.keys.clear() } s.keys.push(*k); s.prop = Some((k.layer, k.prop)); if !s.sel.contains(&k.layer) { s.sel = vec![k.layer] } };
            if resp.clicked() && md.command { pick(self); self.key_cycle(md.alt); continue }
            if resp.clicked() { if md.shift && self.keys.contains(k) { self.keys.retain(|x| x != k) } else { if !md.shift { self.keys.clear() } pick(self) } }
            if resp.double_clicked() { self.seek(c.layer(k.layer).map_or(0., |l| l.to_comp(k.t as f64 / 1e6))) }
            if resp.secondary_clicked() { pick(self) }
            resp.context_menu(|ui| self.key_menu(ui));
            if resp.drag_started() {
                pick(self);
                if let Some(m) = ui.input(|i| i.pointer.press_origin()) { self.tl.drag = Some(TDrag::Keys { t0: t_of(m.x), orig: self.key_origins(c) }) }
            }
        }
        // Seretan keyframe ditangani global karena id berubah mengikuti waktu.
        if let Some(TDrag::Keys { t0, orig }) = self.tl.drag.clone() {
            let (m, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
            if let (Some(m), true) = (m, down) {
                let t = t_of(m.x);
                let t = if md.shift { self.snap_time(c, t, &[]) } else { t };
                if md.alt { self.stretch_keys(&orig, c, t0, c.snap(t)) } else { let d = c.snap(t - t0); self.move_keys(&orig, d) }
            } else {
                self.tl.drag = None;
            }
            return;
        }
        // Kotak seleksi.
        if bg.drag_started() { self.tl.marquee = ui.input(|i| i.pointer.press_origin()) }
        if let (Some(a), Some(b)) = (self.tl.marquee, ui.input(|i| i.pointer.latest_pos())) {
            let r = Rect::from_two_pos(a, b);
            ui.painter().rect(r, 0., EMBER.gamma_multiply(0.12), Stroke::new(1f32, EMBER));
            if !md.shift { self.keys.clear() }
            for (h, k) in hits { if r.contains(h.center()) && !self.keys.contains(k) { self.keys.push(*k) } }
            if !ui.input(|i| i.pointer.primary_down()) {
                self.tl.marquee = None;
                if let Some(k) = self.keys.first() { self.prop = Some((k.layer, k.prop)) }
            }
        }
        if bg.clicked() { self.keys.clear(); self.sel.clear(); self.prop = None; self.group = None }
    }
    #[allow(clippy::type_complexity)]
    fn key_origins(&self, c: &Comp) -> Vec<(u64, u64, Vec<Key>, Vec<i64>)> {
        let mut v: Vec<(u64, u64, Vec<Key>, Vec<i64>)> = vec![];
        for k in &self.keys {
            if let Some(e) = v.iter_mut().find(|e| e.1 == k.prop) { e.3.push(k.t); continue }
            if let Some((_, p)) = c.layer(k.layer).and_then(|l| l.root.find_prop(k.prop)) { v.push((k.layer, k.prop, p.keys.clone(), vec![k.t])) }
        }
        v
    }
    /// Geser keyframe terpilih sebanyak `d` detik komposisi dari keadaan asal.
    pub fn move_keys(&mut self, orig: &[(u64, u64, Vec<Key>, Vec<i64>)], d: f64) {
        let mut sel = vec![];
        self.edit_comp("Move Keyframes", true, |c| for (l, p, keys, ts) in orig {
            let Some(ly) = c.layer_mut(*l) else { continue };
            let k = d * 100. / ly.stretch;
            let Some(pr) = ly.root.find_prop_mut(*p) else { continue };
            let (mv, rest): (Vec<Key>, Vec<Key>) = keys.iter().cloned().partition(|k| ts.contains(&us(k.t)));
            let mv: Vec<Key> = mv.into_iter().map(|mut x| { x.t += k; x }).collect();
            sel.extend(mv.iter().map(|x| KeySel { layer: *l, prop: *p, t: us(x.t) }));
            // Keyframe diam yang tertimpa akan tergantikan.
            let mut all: Vec<Key> = rest.into_iter().filter(|r| !mv.iter().any(|m| (m.t - r.t).abs() < 1e-4)).collect();
            all.extend(mv);
            all.sort_by(|a, b| a.t.total_cmp(&b.t));
            pr.keys = all;
            pr.retime();
        });
        if !sel.is_empty() { self.keys = sel }
    }
    pub fn nudge_keys(&mut self, frames: i64) {
        let Some(c) = self.cur().cloned() else { return };
        let o = self.key_origins(&c);
        self.gesture += 1;
        self.move_keys(&o, frames as f64 / c.fps);
    }
    /// Jalankan `f` pada tiap properti yang punya keyframe terpilih, dengan indeksnya.
    pub fn on_keys(&mut self, label: &str, mut f: impl FnMut(&mut Prop, &[usize])) {
        let ks = self.keys.clone();
        self.edit_comp(label, false, |c| {
            let mut done = HashSet::new();
            for k in &ks {
                if !done.insert(k.prop) { continue }
                if let Some(p) = c.layer_mut(k.layer).and_then(|l| l.root.find_prop_mut(k.prop)) {
                    let ix: Vec<usize> = p.keys.iter().enumerate().filter(|(_, x)| ks.iter().any(|s| s.prop == p.uid && s.t == us(x.t))).map(|x| x.0).collect();
                    f(p, &ix);
                    p.retime();
                }
            }
        });
    }
    /// Lepas pilihan keyframe yang sudah tidak ada.
    pub fn live_keys(&mut self) {
        let v: Vec<KeySel> = self.keys.iter().filter(|k| self.layer(k.layer).and_then(|l| l.root.find_prop(k.prop)).is_some_and(|(_, p)| p.keys.iter().any(|x| us(x.t) == k.t))).copied().collect();
        self.keys = v;
    }
    pub fn key_menu(&mut self, ui: &mut Ui) {
        for (n, e) in [("Linear", EaseKind::Linear), ("Easy Ease (F9)", EaseKind::Easy), ("Easy Ease In", EaseKind::In), ("Easy Ease Out", EaseKind::Out), ("Exponential", EaseKind::Expo), ("Overshoot", EaseKind::Overshoot), ("Hold", EaseKind::Hold)] {
            if ui.button(n).clicked() { self.on_keys("Keyframe Interpolation", |p, i| ops::apply_ease(p, i, e)); ui.close_menu() }
        }
        ui.separator();
        let cur = self.keys.first().and_then(|k| Some((*k, self.layer(k.layer)?.root.find_prop(k.prop)?.1))).filter(|(_, p)| p.spatial());
        let now = cur.and_then(|(k, p)| { let k = p.keys.iter().find(|x| us(x.t) == k.t)?; Some((if k.ti.is_some() || k.to.is_some() { 2 } else { k.smooth as usize }, k.rove)) });
        if let Some((mode, rove)) = now {
            ui.menu_button("Spatial Interpolation", |ui| for (m, n) in ["Linear", "Auto Bezier", "Bezier"].into_iter().enumerate() {
                if ui.selectable_label(m == mode, n).clicked() {
                    self.on_keys("Spatial Interpolation", |p, i| for &i in i {
                        // Bezier memulai dari bentuk lintasan yang sedang tampil supaya tidak melompat.
                        let auto = { let was = p.keys[i].smooth; p.keys[i].smooth = true; let t = (p.tangent(i, false), p.tangent(i, true)); p.keys[i].smooth = was; t };
                        let k = &mut p.keys[i];
                        match m { 0 => { k.smooth = false; k.ti = None; k.to = None } 1 => { k.smooth = true; k.ti = None; k.to = None } _ => { k.ti = Some(auto.0); k.to = Some(auto.1) } }
                    });
                    if m == 2 { self.say("Seret gagang di viewer untuk melengkungkan lintasan. Tahan Alt untuk memisahkan kedua sisi.") }
                    ui.close_menu()
                }
            });
            if ui.selectable_label(rove, "Rove Across Time").clicked() {
                let mut picked = vec![];
                self.on_keys("Rove Across Time", |p, i| { i.iter().for_each(|i| p.keys[*i].rove = !rove); p.retime(); picked.push((p.uid, i.iter().map(|i| us(p.keys[*i].t)).collect::<Vec<_>>())) });
                // Waktu keyframe berubah; pilihannya ikut pindah.
                let ly = self.keys[0].layer;
                self.keys = picked.into_iter().flat_map(|(u, t)| t.into_iter().map(move |t| KeySel { layer: ly, prop: u, t })).collect();
                ui.close_menu()
            }
            ui.separator();
        }
        if ui.button("Time-Reverse Keyframes").clicked() { self.on_keys("Time-Reverse Keyframes", |p, i| ops::reverse_keys(p, i)); ui.close_menu() }
        if ui.button("Delete Keyframes").clicked() { self.run(Cmd::Delete, ui.ctx()); ui.close_menu() }
    }
}

/// Apakah properti ini termasuk yang diminta tampil.
fn match_reveal(r: &Reveal, g: &Group, p: &Prop, comp: [f64; 2]) -> bool {
    match r {
        Reveal::Keys(k) => g.kind == "transform" && k.iter().any(|k| p.key == *k || bm_core::anim::SPLIT.contains(&p.key.as_str()) && *k == "position") || (g.kind == "mask" && k.contains(&g.kind.as_str())),
        Reveal::Animated => p.animated() || p.expr.is_some(),
        Reveal::Exprs => p.expr.is_some(),
        Reveal::In(v) => v.iter().any(|x| g.kind == x.0 && (x.1 == "*" || p.key == x.1)),
        Reveal::Only(v) => v.contains(&p.uid),
        Reveal::Wave => false,
        Reveal::Modified => p.animated() || p.expr.is_some() || changed(g, p, comp),
        Reveal::Many(v) => v.iter().any(|r| match_reveal(r, g, p, comp)),
    }
}
pub struct Cols {
    eye: f32,
    name: f32,
    sw: f32,
    mode: f32,
    matte: f32,
    parent: f32,
    par_w: f32,
    has_sw: bool,
    has_mode: bool,
    has_par: bool,
    /// Kolom tambahan: (bit, letak, lebar).
    pub extra: Vec<(u32, f32, f32)>,
}
impl Cols {
    pub fn new(l: f32, lx: f32, f: u32) -> Cols {
        use crate::tlx::*;
        let mut x = lx;
        let mut extra = vec![];
        for b in EXTRA.iter().rev().filter(|b| f & **b > 0) { let w = if *b == COMMENT { 110. } else if *b == RENDER { 76. } else { 62. }; x -= w; extra.push((*b, x, w)) }
        let (has_sw, has_mode, has_par) = (f & NO_SWITCH == 0, f & NO_MODE == 0, f & NO_PARENT == 0);
        let par_w = if has_par { 92. } else { 0. };
        let parent = x - par_w;
        let matte = parent - if has_mode { 66. } else { 0. };
        let mode = matte - if has_mode { 80. } else { 0. };
        Cols { eye: l + 2., name: l + 76., sw: mode - if has_sw { 112. } else { 0. }, mode, matte, parent, par_w, has_sw, has_mode, has_par, extra }
    }
    /// Lebar paling kecil supaya nama layer tetap terbaca.
    pub fn need(f: u32) -> f32 { let c = Cols::new(0., 0., f); 76. + 130. - c.sw }
}
fn key_shape(p: &egui::Painter, o: Pos2, a: Interp, b: Interp, c: Color32) {
    let r = 5.;
    let half = |s: f32, k: Interp| -> Vec<Pos2> {
        match k {
            Interp::Linear => vec![o + vec2(0., -r), o + vec2(s * r, 0.), o + vec2(0., r)],
            Interp::Bezier => vec![o + vec2(0., -r), o + vec2(s * r, -r), o + vec2(s * r * 0.35, 0.), o + vec2(s * r, r), o + vec2(0., r)],
            Interp::Hold => vec![o + vec2(0., -r), o + vec2(s * r * 0.8, -r), o + vec2(s * r * 0.8, r), o + vec2(0., r)],
        }
    };
    for (s, k) in [(-1., a), (1., b)] {
        let v = half(s, k);
        if k == Interp::Bezier {
            // Bentuk jam pasir cekung dipecah menjadi dua bagian cembung.
            p.add(egui::Shape::convex_polygon(vec![v[0], v[1], v[2], o], c, Stroke::NONE));
            p.add(egui::Shape::convex_polygon(vec![o, v[2], v[3], v[4]], c, Stroke::NONE));
        } else {
            p.add(egui::Shape::convex_polygon(v, c, Stroke::NONE));
        }
    }
}
pub fn label(g: &Group, p: &Prop) -> &'static str {
    prop_spec(&g.kind, &p.key).map_or("?", |s| s.label)
}
pub fn removable(k: &str) -> bool {
    k == "mask" || k == "pin" || k == "animator" || k.starts_with("sel.") || k.starts_with("fx.") || k.starts_with("flare.") || k.starts_with("paint.") || k.starts_with("liq.") || k.starts_with("part.") || k.starts_with("obj.") || k.starts_with("opt.") || k.starts_with("style.") || (k.starts_with("shape.") && k != "shape.transform")
}
/// Sembunyikan properti yang tidak berpengaruh pada layer 2D.
/// Ekspresi yang menunjuk ke properti ini.
pub fn link(l: &Layer, g: &Group, q: &Prop) -> String {
    let path = match g.kind.as_str() { k if k.starts_with("fx.") => format!("effect(\"{}\")(\"{}\")", g.name, label(g, q)), "mask" => format!("mask(\"{}\").{}", g.name, q.key), k if k.starts_with("shape.") => format!("content(\"{}\").{}", g.name, q.key), _ => format!("{}.{}", g.kind, q.key) };
    format!("thisComp.layer(\"{}\").{path}", l.name)
}
/// Nilainya sudah bukan bawaan.
fn changed(g: &Group, p: &Prop, size: [f64; 2]) -> bool {
    new_group(&g.kind, size).prop(&p.key).is_some_and(|d| if g.kind == "transform" && p.key == "position" { let (a, b) = (p.value.v3(), size); (a[0] - b[0] / 2.).abs() > 0.05 || (a[1] - b[1] / 2.).abs() > 0.05 || a[2] != 0. } else { d.value != p.value })
}
/// Kendali animator yang selalu tampil; yang lain ditambahkan lewat tombol Add.
const ANIM_BASE: &[&str] = &["based", "shape", "start", "end", "offset", "amount", "random", "seed", "wiggle", "position", "scale", "rotation", "opacity", "mode", "units", "smooth", "ease_hi", "ease_lo"];
/// Isi menu Add > Property pada animator: kunci dan nilai awalnya.
const ANIM_MORE: &[(&str, f64)] = &[("anchor", 10.), ("z", 200.), ("skew", 20.), ("skew_axis", 45.), ("rotation_x", 90.), ("rotation_y", 90.), ("tracking", 100.), ("line", 20.), ("blur", 10.), ("color_on", 1.), ("f_op", 0.), ("f_hue", 90.), ("f_sat", 50.), ("f_bri", 50.), ("st_on", 1.), ("st_width", 4.), ("st_op", 0.), ("chr_off", 1.), ("chr_val", 42.), ("wght", 200.)];
pub fn visible_prop(l: &Layer, g: &Group, p: &Prop) -> bool {
    match g.kind.as_str() {
        "transform" => match p.key.as_str() {
            "orientation" | "rotation_x" | "rotation_y" | "position_z" => l.is_3d(),
            "anchor" | "scale" | "opacity" => !matches!(l.kind, LayerKind::Camera | LayerKind::Light),
            _ => true,
        },
        // Benda padat memakai Metallic dan Roughness miliknya sendiri.
        "material" if l.kind == LayerKind::Mesh => !matches!(p.key.as_str(), "ambient" | "diffuse" | "specular" | "shininess"),
        "material" | "geometry" => l.three_d,
        "mesh" if g.groups().any(|x| x.kind == "obj.model") => false,
        "mesh" => { let s = g.prop("shape").map_or(0., |p| p.value.num()); match p.key.as_str() { "tube" => s == 4., "round" => s == 1. || s == 2., "detail" => s != 6., _ => true } }
        "remap" => l.remap,
        "fx.camtrack" => false,
        // Kendali lanjutan tampil bila induknya menyala atau nilainya sudah diubah.
        "animator" => ANIM_BASE.contains(&p.key.as_str()) || p.animated() || p.expr.is_some() || changed(g, p, [1.; 2]) || match p.key.as_str() { "st_color" => g.prop("st_on").is_some_and(|q| q.value.num() > 0.5), "chr_range" => ["chr_off", "chr_val"].iter().any(|k| g.prop(k).is_some_and(|q| q.animated() || q.value.num() != 0.)), _ => false },
        "text" if p.key.starts_with("path_") => g.prop("on_path").is_some_and(|q| q.value.num() > 0.5),
        "camera" if p.key.starts_with("iris") || p.key.starts_with("hl_") => { let n = |k: &str| g.prop(k).map_or(0., |p| p.value.num()); n("dof") > 0.5 && (p.key == "iris" || n("iris") > 0.) }
        "light" if p.key == "f_radius" || p.key == "f_dist" => { let f = g.prop("falloff").map_or(0., |q| q.value.num()); f > 0. && (p.key == "f_radius" || f < 1.5) }
        "shape.stroke" | "shape.gstroke" => {
            let n = |k: &str| g.prop(k).map_or(0., |p| if p.animated() { 1. } else { p.value.num() });
            match p.key.as_str() { "gap" | "dash_offset" | "dash2" | "gap2" => n("dash") > 0., "dash3" | "gap3" => n("dash2") > 0., "t_sw" | "t_se" => n("t_start") > 0., "t_ew" | "t_ee" => n("t_end") > 0., "w_units" | "w_len" | "w_phase" => n("w_amount") > 0., _ => true }
        }
        // Gaya bawaan tidak berlaku lagi setelah elemennya disusun sendiri.
        "fx.flares" if p.key == "style" => !g.groups().any(|x| x.kind.starts_with("flare.") || x.kind.starts_with("paint.") || x.kind.starts_with("liq.")),
        "fx.flares" => { let s = g.prop("source").map_or(0., |p| p.value.num()); let n = g.prop("extra").map_or(0., |p| p.value.num()); let at = |i: f64| s == 0. && n >= i; match p.key.as_str() { "center" | "extra" => s == 0., "spot_level" | "spots" => s == 2., "p2" | "b2" => at(1.), "p3" | "b3" => at(2.), "p4" | "b4" => at(3.), "p5" | "b5" => at(4.), _ => true } }
        "fx.emitter" | "part.system" => {
            let n = |k: &str| g.prop(k).map_or(0., |p| p.value.num());
            let own = g.kind == "fx.emitter" || n("parent") == 0.;
            let (e, sh, cm) = (n("emitter"), n("shape"), n("color_mode"));
            match p.key.as_str() {
                "parent" => g.kind == "part.system",
                "per" | "child_vel" | "child_col" => !own,
                "emitter" | "rate" | "warm" | "inherit" => own,
                "layer" => own && (e == 4. || e == 7. || e == 8.),
                "pos" => own && !matches!(e as u32, 4..=8),
                "z" => own && e != 5. && e != 8.,
                "area" => own && matches!(e as u32, 1..=4 | 6),
                "yaw" | "pitch" => n("dir") == 1. || n("dir") == 3. || n("dir") == 4.,
                "spread" => n("dir") == 1. || n("dir") == 3.,
                "sprite" | "tint" => sh == 6.,
                "size_curve" => n("size_life") == 6.,
                "op_curve" => n("op_life") == 6.,
                "c1" | "c2" | "c3" => cm < 4.,
                "grad" => cm >= 4.,
                "floor_y" | "bounce" => n("floor") > 0.5,
                "f_pos" | "f_radius" | "f_force" | "f_swirl" | "f_hard" => n("field") > 0.5,
                "camera" | "fog" | "seed" => true,
                "over" => g.kind == "fx.emitter",
                _ => true,
            }
        }
        "obj.model" => {
            let n = |k: &str| g.prop(k).map_or(0., |p| p.value.num());
            let (s, sh, own) = (n("source"), n("shape"), n("own") > 0.5 || n("source") == 0.);
            match p.key.as_str() {
                "shape" | "size" => s == 0.,
                "detail" => s == 0. && sh != 6. && sh != 1.,
                "round" => s == 0. && (sh == 1. || sh == 2.),
                "tube" => s == 0. && sh == 4.,
                "file" | "seq" => s == 1.,
                "seq_fps" | "seq_loop" => s == 1. && n("seq") > 0.5,
                "layer" | "depth" | "bevel" | "bevel_size" => s == 2.,
                "own" => s != 0.,
                "color" | "metal" | "rough" | "opacity" | "emit" | "glow" | "sss" | "sss_color" | "wire" | "texture" | "bump" | "bump_amt" => own,
                _ => true,
            }
        }
        "obj.group" => {
            let n = |k: &str| g.prop(k).map_or(0., |p| p.value.num());
            let (on, m) = (n("array") > 0.5, n("mode"));
            match p.key.as_str() { "group" | "position" | "rotation_x" | "rotation_y" | "rotation_z" | "size" | "array" => p.key != "group", "nx" | "ny" | "nz" => on && m == 0., "spacing" => on && (m == 0. || m == 3.), "count" => on && m != 0., "radius" | "face" => on && m > 0. && m < 4., _ => on }
        }
        "fx.formula" => p.key != "code",
        "fx.hue" => p.key != "ranges",
        "fx.symbols" => p.key != "ink" || g.prop("color").is_some_and(|p| p.value.num() == 1.),
        "fx.swarm" => p.key != "sprite" || g.prop("shape").is_some_and(|p| p.value.num() == 2.),
        "text" if p.key == "runs" => false,
        "text" if matches!(p.key.as_str(), "ind_l" | "ind_r" | "ind_f" | "sp_b" | "sp_a" | "wdth" | "slnt" | "opsz" | "wght" | "bold" | "italic" | "script" | "hscale" | "vscale" | "orient") => p.animated() || p.expr.is_some() || { let d = if p.key.ends_with("scale") { 100. } else { 0. }; p.value.num() != d } || matches!(p.key.as_str(), "wght" | "wdth" | "slnt" | "opsz") && g.prop("font").is_some_and(|f| bm_render::text::axes(f.value.text()).iter().any(|a| a.0 == p.key)),
        "text" if matches!(p.key.as_str(), "scr_set" | "scr_rate") => g.prop("scramble").is_some_and(|p| p.animated() || p.value.num() > 0.),
        "opt.mask" => p.key != "matte_from" || g.prop("matte").is_some_and(|p| p.value.num() > 0.),
        "fx.twitch" => { let m = g.prop("trigger").is_some_and(|p| p.value.num() == 2.); match p.key.as_str() { "pulse" => m, k => !m || !(matches!(k, "speed" | "chance" | "attack" | "decay") || k.starts_with("speed_")) } }
        "fx.environ" => p.key != "layer" || g.prop("map").is_none_or(|p| p.value.num() < 0.5),
        "fx.retimer" => { let n = |k: &str| g.prop(k).map_or(0., |p| p.value.num()); match p.key.as_str() { "speed" => n("mode") == 0., "frame" => n("mode") == 1., "reach" => n("guides") > 0. || n("splines") > 0.5, "vec_scale" | "vec_flip" => n("vectors") > 0.5, k if k.len() == 2 && k.starts_with('g') => k[1..].parse::<f64>().is_ok_and(|i| i <= n("guides")), _ => true } }
        "fx.planar" | "fx.roto" if p.key == "data" => false,
        "fx.planar" => { let m = g.prop("mode").map_or(0., |p| p.value.num()); match p.key.as_str() { "layer" | "opacity" | "blend" | "feather" => m == 1., "zoom" => m == 2., _ => true } }
        "pin" => { let s = g.prop("type").map_or(0, |p| p.value.num() as i32); match p.key.as_str() { "radius" => s == 1, "position" => s == 0 || s == 3, "rotation" | "scale" => s >= 2, _ => true } }
        _ => true,
    }
}
pub fn has_sound(p: &Project, l: &Layer) -> bool {
    matches!(l.kind, LayerKind::Item(i) if p.footage(i).is_some_and(|f| f.has_audio) || p.comp(i).is_some())
}
pub fn dup_group(g: &mut Group, u: u64) {
    if let Some(i) = g.items.iter().position(|n| matches!(n, Node::Group(x) if x.uid == u)) {
        let mut n = g.items[i].clone();
        if let Node::Group(x) = &mut n {
            x.renew();
            x.name = format!("{} 2", x.name.trim_end_matches(" 2"));
        }
        g.items.insert(i + 1, n);
        return;
    }
    for n in &mut g.items {
        if let Node::Group(x) = n { dup_group(x, u) }
    }
}
