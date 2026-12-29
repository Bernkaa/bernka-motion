//! Graph editor: kurva nilai dan kecepatan dengan gagang easing.
use crate::state::*;
use crate::theme::*;
use bm_core::anim::Handle;
use bm_core::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui};

#[derive(Clone)]
pub enum GDrag {
    Key { i: usize, comp: usize, orig: Prop },
    Handle { i: usize, out: bool },
}
const COLS: [Color32; 4] = [Color32::from_rgb(0xf0, 0x7a, 0x6a), Color32::from_rgb(0x6f, 0xcf, 0x8f), Color32::from_rgb(0x7a, 0xa6, 0xf0), MUTED];

impl App {
    pub fn graph(&mut self, ui: &mut Ui, p: &Project, c: &Comp, r: Rect, x_of: &dyn Fn(f64) -> f32, t_of: &dyn Fn(f32) -> f64) {
        let pt = ui.painter_at(r);
        pt.rect_filled(r, 0., BG);
        let bg = ui.interact(r, ui.id().with("graph"), Sense::click_and_drag());
        let Some((l, q)) = self.prop.and_then(|(l, u)| { let l = c.layer(l)?; Some((l, l.root.find_prop(u)?.1)) }) else {
            pt.text(r.center(), Align2::CENTER_CENTER, "Pilih properti yang beranimasi untuk melihat kurvanya.", sans(13.), MUTED);
            return;
        };
        let nc = q.value.comps().len();
        if nc == 0 || !(q.animated() || q.expr.is_some()) {
            pt.text(r.center(), Align2::CENTER_CENTER, "Properti ini belum punya keyframe angka.", sans(13.), MUTED);
            return;
        }
        let nc = if !l.is_3d() && matches!(q.key.as_str(), "position" | "scale" | "anchor") { 2 } else { nc.min(3) };
        let n = (r.width() as usize / 3).clamp(20, 600);
        let ts: Vec<f64> = (0..=n).map(|i| t_of(r.left() + r.width() * i as f32 / n as f32)).collect();
        let speed = self.tl.speed;
        let raw: Vec<Vec<f64>> = ts.iter().map(|t| if speed { vec![q.speed(l.local(*t))] } else { q.at(l.local(*t)).comps() }).collect();
        let post: Option<Vec<Vec<f64>>> = (q.expr.is_some() && q.expr_on && !speed).then(|| ts.iter().map(|t| eval_prop(p, c, l, q, *t).comps()).collect());
        let nc = if speed { 1 } else { nc };
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for v in raw.iter().chain(post.iter().flatten()).chain(q.keys.iter().filter(|_| !speed).map(|k| k.v.comps()).collect::<Vec<_>>().iter()) {
            for x in v.iter().take(nc) { lo = lo.min(*x); hi = hi.max(*x) }
        }
        if hi - lo < 1e-6 { lo -= 1.; hi += 1. }
        let m = (hi - lo) * 0.18;
        (lo, hi) = (lo - m, hi + m);
        // Rentang dibekukan selama menyeret supaya grafik tidak melompat.
        let rid = ui.id().with("range");
        if self.tl.gdrag.is_some() { if let Some(v) = ui.data(|d| d.get_temp::<(f64, f64)>(rid)) { (lo, hi) = v } } else { ui.data_mut(|d| d.insert_temp(rid, (lo, hi))) }
        let y_of = |v: f64| r.bottom() - ((v - lo) / (hi - lo)) as f32 * r.height();
        let v_of = |y: f32| lo + ((r.bottom() - y) / r.height()) as f64 * (hi - lo);
        let raws = 10f64.powf(((hi - lo) / 6.).log10().floor());
        let step = [1., 2., 5., 10.].iter().map(|k| k * raws).find(|s| (hi - lo) / s < 8.).unwrap_or(raws * 10.);
        let mut g = (lo / step).ceil() * step;
        while g < hi {
            pt.hline(r.x_range(), y_of(g), Stroke::new(1f32, LINE.gamma_multiply(0.7)));
            pt.text(pos2(r.left() + 4., y_of(g) - 6.), Align2::LEFT_CENTER, format!("{}", (g * 1000.).round() / 1000.), mono(10.), MUTED);
            g += step;
        }
        for k in 0..nc {
            let line = |v: &[Vec<f64>]| -> Vec<Pos2> { ts.iter().zip(v).filter_map(|(t, v)| Some(pos2(x_of(*t), y_of(*v.get(k)?)))).collect() };
            let col = if nc == 1 { MINT } else { COLS[k] };
            if let Some(e) = &post {
                pt.extend(egui::Shape::dashed_line(&line(&raw), Stroke::new(1f32, col.gamma_multiply(0.5)), 4., 4.));
                pt.add(egui::Shape::line(line(e), Stroke::new(1.8f32, col)));
            } else {
                pt.add(egui::Shape::line(line(&raw), Stroke::new(1.8f32, col)));
            }
        }
        if speed { return }
        // Keyframe dan gagang.
        let mut hit: Vec<(Pos2, GDrag)> = vec![];
        for (i, k) in q.keys.iter().enumerate() {
            let vs = k.v.comps();
            let x = x_of(l.to_comp(k.t));
            let sel = self.keys.iter().any(|s| s.prop == q.uid && s.t == us(k.t));
            for (ci, v) in vs.iter().take(nc).enumerate() {
                let o = pos2(x, y_of(*v));
                if sel {
                    for out in [false, true] {
                        let (a, b, h) = if out { let Some(b) = q.keys.get(i + 1) else { continue }; if k.interp != Interp::Bezier { continue } (k, b, k.hout) } else { let Some(a) = i.checked_sub(1).map(|j| &q.keys[j]) else { continue }; if a.interp != Interp::Bezier { continue } (a, k, k.hin) };
                        let (dt, dv) = (b.t - a.t, b.v.comps()[ci] - a.v.comps()[ci]);
                        let s = if out { 1. } else { -1. };
                        let e = pos2(x_of(l.to_comp(k.t + s * h.x * dt)), y_of(v + s * h.y * dv));
                        pt.line_segment([o, e], Stroke::new(1f32, EMBER));
                        pt.circle_filled(e, 4., EMBER);
                        hit.push((e, GDrag::Handle { i, out }));
                    }
                }
                pt.rect(Rect::from_center_size(o, vec2(8., 8.)), 1., if sel { EMBER } else { BG }, Stroke::new(1.5f32, if nc == 1 { MINT } else { COLS[ci] }));
                hit.push((o, GDrag::Key { i, comp: ci, orig: q.clone() }));
            }
        }
        let press = ui.input(|i| i.pointer.press_origin());
        let near = |m: Pos2| hit.iter().filter(|h| h.0.distance(m) < 10.).min_by(|a, b| a.0.distance(m).total_cmp(&b.0.distance(m))).map(|h| h.1.clone());
        let pick = |s: &mut App, i: usize, add: bool| { if !add { s.keys.clear() } s.keys.push(KeySel { layer: l.id, prop: q.uid, t: us(q.keys[i].t) }) };
        let shift = ui.input(|i| i.modifiers.shift);
        if bg.clicked() {
            match bg.interact_pointer_pos().and_then(near) { Some(GDrag::Key { i, .. }) => pick(self, i, shift), None => self.keys.clear(), _ => {} }
        }
        bg.context_menu(|ui| self.key_menu(ui));
        if bg.drag_started() {
            self.tl.gdrag = press.and_then(near);
            if let Some(GDrag::Key { i, .. }) = &self.tl.gdrag { pick(self, *i, false) }
        }
        if let (true, Some(d), Some(m)) = (bg.dragged(), self.tl.gdrag.clone(), bg.interact_pointer_pos()) {
            match d {
                GDrag::Key { i, comp, orig } => {
                    let (lt, v) = (l.local(c.snap(t_of(m.x))), v_of(m.y));
                    // Keyframe tidak boleh melewati tetangganya.
                    let fd = 1. / c.fps * (100. / l.stretch).abs();
                    let a = i.checked_sub(1).map_or(f64::MIN, |j| orig.keys[j].t + fd);
                    let z = orig.keys.get(i + 1).map_or(f64::MAX, |k| k.t - fd);
                    let dx = (m - press.unwrap_or(m)).abs();
                    let nt = if shift && dx.y > dx.x { orig.keys[i].t } else { lt.clamp(a, z.max(a)) };
                    let mut cs = orig.keys[i].v.comps();
                    if !(shift && dx.x >= dx.y) { cs[comp] = (v * 100.).round() / 100. }
                    let nv = orig.keys[i].v.with_comps(&cs);
                    self.edit_prop("Edit Value Graph", true, l.id, q.uid, |p, _| if let Some(k) = p.keys.get_mut(i) { k.t = nt; k.v = nv });
                    self.keys = vec![KeySel { layer: l.id, prop: q.uid, t: us(nt) }];
                }
                GDrag::Handle { i, out } => {
                    let k = &q.keys[i];
                    let (a, b) = if out { (k, &q.keys[i + 1]) } else { (&q.keys[i - 1], k) };
                    let s = if out { 1. } else { -1. };
                    let x = (s * (l.local(t_of(m.x)) - k.t) / (b.t - a.t)).clamp(0.01, 1.);
                    // Komponen dengan perubahan terbesar menentukan skala gagang.
                    let ci = (0..nc).max_by(|x, y| { let f = |i: usize| (b.v.comps()[i] - a.v.comps()[i]).abs(); f(*x).total_cmp(&f(*y)) }).unwrap_or(0);
                    let dv = b.v.comps()[ci] - a.v.comps()[ci];
                    let y = if dv.abs() < 1e-9 || shift { 0. } else { (s * (v_of(m.y) - k.v.comps()[ci]) / dv).clamp(-3., 3.) };
                    self.edit_prop("Keyframe Interpolation", true, l.id, q.uid, |p, _| if let Some(k) = p.keys.get_mut(i) { if out { k.hout = Handle { x, y } } else { k.hin = Handle { x, y } } });
                }
            }
        }
        if bg.drag_stopped() { self.tl.gdrag = None }
    }
}
