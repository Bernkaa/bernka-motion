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
    /// Kotak pilih di layar.
    Mar(Pos2, Vec<KeySel>),
    /// Transform Box: sisi yang ditarik (-1, 0, 1), (0, 0) = memindahkan. Batas waktu dan nilai semula.
    Xf { orig: Prop, idx: Vec<usize>, t: [f64; 2], v: [f64; 2], side: [i8; 2], at: [f64; 2] },
    /// Kecepatan di keyframe: geser naik turun, atau gagangnya untuk pengaruh. `both` = masuk dan keluar bersama.
    Speed { i: usize, out: bool, arm: bool, both: bool, k: f64, sp: f64, x: [f64; 2] },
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
            pt.text(pos2(r.left() + 4., y_of(g) - 6.), Align2::LEFT_CENTER, format!("{}", (g * 1000.).round() / 1000. + 0.), mono(10.), MUTED);
            g += step;
        }
        for k in 0..nc {
            let line = |v: &[Vec<f64>]| -> Vec<Pos2> { ts.iter().zip(v).filter_map(|(t, v)| Some(pos2(x_of(*t), y_of(*v.get(k)?)))).collect() };
            let col = if nc == 1 { MINT } else { COLS[k] };
            if let Some(e) = &post {
                pt.extend(egui::Shape::dashed_line(&line(&raw), Stroke::new(1f32, col.gamma_multiply(0.5)), 4., 4.));
                pt.add(crate::widgets::polyline(line(e), false, Stroke::new(1.8f32, col)));
            } else {
                pt.add(crate::widgets::polyline(line(&raw), false, Stroke::new(1.8f32, col)));
            }
        }
        // Keyframe dan gagang.
        let mut hit: Vec<(Pos2, GDrag)> = vec![];
        if speed {
            for (i, k) in q.keys.iter().enumerate() {
                let x = x_of(l.to_comp(k.t));
                let sel = self.keys.iter().any(|s| s.prop == q.uid && s.t == us(k.t));
                let side = |out: bool| speed_side(q, i, out);
                let (a, b) = (side(false), side(true));
                // Kecepatan yang terlihat bisa berbeda dari gagangnya pada lintasan melengkung.
                let (va, vb) = (a.map(|s| (s.0, seen(q, k.t - 2e-4, s.0))), b.map(|s| (s.0, seen(q, k.t + 2e-4, s.0))));
                let both = matches!((va, vb), (Some(a), Some(b)) if (a.1 - b.1).abs() < (hi - lo) * 0.01);
                let inf = [a.map_or(1. / 6., |s| s.1), b.map_or(1. / 6., |s| s.1)];
                for out in [false, true] {
                    let Some((s, v)) = (if out { vb } else { va }) else { continue };
                    let o = pos2(x, y_of(v));
                    let g = |arm| GDrag::Speed { i, out, arm, both, k: if s > 1e-6 { v / s } else { 1. }, sp: s, x: inf };
                    if sel {
                        let dt = if out { q.keys[i + 1].t - k.t } else { q.keys[i - 1].t - k.t };
                        let e = pos2(x_of(l.to_comp(k.t + dt * inf[out as usize])), o.y);
                        pt.line_segment([o, e], Stroke::new(1f32, EMBER));
                        pt.circle_filled(e, 4., EMBER);
                        hit.push((e, g(true)));
                    }
                    pt.rect(Rect::from_center_size(o, vec2(8., 8.)), 1., if sel { EMBER } else { BG }, Stroke::new(1.5f32, MINT));
                    hit.push((o, g(false)));
                }
            }
        } else { for (i, k) in q.keys.iter().enumerate() {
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
        } }
        // Transform Box mengelilingi keyframe terpilih.
        let idx: Vec<usize> = q.keys.iter().enumerate().filter(|(_, k)| self.keys.iter().any(|s| s.prop == q.uid && s.t == us(k.t))).map(|x| x.0).collect();
        let mut boxed = None;
        if idx.len() > 1 && !speed {
            let vs = idx.iter().flat_map(|i| q.keys[*i].v.comps().into_iter().take(nc)).fold((f64::MAX, f64::MIN), |r, v| (r.0.min(v), r.1.max(v)));
            let (a, z) = (q.keys[idx[0]].t, q.keys[idx[idx.len() - 1]].t);
            let (x0, x1) = { let (a, b) = (x_of(l.to_comp(a)), x_of(l.to_comp(z))); (a.min(b), a.max(b)) };
            let b = Rect::from_min_max(pos2(x0, y_of(vs.1)), pos2(x1, y_of(vs.0))).expand(9.);
            pt.rect(b, 0., Color32::from_white_alpha(8), Stroke::new(1f32, TEXT.gamma_multiply(0.7)));
            for (sx, sy) in [(-1i8, -1i8), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let o = pos2([b.left(), b.center().x, b.right()][(sx + 1) as usize], [b.top(), b.center().y, b.bottom()][(sy + 1) as usize]);
                pt.rect(Rect::from_center_size(o, vec2(7., 7.)), 0., BG, Stroke::new(1.5f32, TEXT));
                hit.push((o, GDrag::Xf { orig: q.clone(), idx: idx.clone(), t: [a, z], v: [vs.0, vs.1], side: [if l.stretch < 0. { -sx } else { sx }, -sy], at: [0.; 2] }));
            }
            boxed = Some((b, GDrag::Xf { orig: q.clone(), idx: idx.clone(), t: [a, z], v: [vs.0, vs.1], side: [0, 0], at: [0.; 2] }));
        }
        let press = ui.input(|i| i.pointer.press_origin());
        let near = |m: Pos2| hit.iter().filter(|h| h.0.distance(m) < 10.).min_by(|a, b| a.0.distance(m).total_cmp(&b.0.distance(m))).map(|h| h.1.clone());
        let pick = |s: &mut App, i: usize, add: bool| { if !add { s.keys.clear() } s.keys.push(KeySel { layer: l.id, prop: q.uid, t: us(q.keys[i].t) }) };
        let shift = ui.input(|i| i.modifiers.shift);
        if bg.clicked() {
            match bg.interact_pointer_pos().and_then(near) { Some(GDrag::Key { i, .. } | GDrag::Speed { i, .. }) => pick(self, i, shift), None => self.keys.clear(), _ => {} }
        }
        bg.context_menu(|ui| self.key_menu(ui));
        if bg.drag_started() {
            self.tl.gdrag = press.and_then(near);
            // Menarik salah satu dari beberapa keyframe terpilih memindahkan semuanya.
            if let (Some(GDrag::Key { i, .. }), Some(b)) = (&self.tl.gdrag, &boxed) { if idx.contains(i) { self.tl.gdrag = Some(b.1.clone()) } }
            if self.tl.gdrag.is_none() { if let Some(m) = press { self.tl.gdrag = Some(match &boxed { Some((b, d)) if b.contains(m) => d.clone(), _ => GDrag::Mar(m, if shift { self.keys.clone() } else { vec![] }) }) } }
            if let (Some(GDrag::Xf { at, .. }), Some(m)) = (&mut self.tl.gdrag, press) { *at = [l.local(t_of(m.x)), v_of(m.y)] }
            if let Some(GDrag::Key { i, .. } | GDrag::Speed { i, .. }) = &self.tl.gdrag { pick(self, *i, false) }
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
                GDrag::Mar(a, old) => {
                    let b = Rect::from_two_pos(a, m);
                    pt.rect(b, 0., EMBER.gamma_multiply(0.12), Stroke::new(1f32, EMBER));
                    self.keys = old;
                    for (o, h) in &hit { if let GDrag::Key { i, .. } | GDrag::Speed { i, .. } = h { let k = KeySel { layer: l.id, prop: q.uid, t: us(q.keys[*i].t) }; if b.contains(*o) && !self.keys.contains(&k) { self.keys.push(k) } } }
                }
                GDrag::Xf { orig, idx, t, v, side, at } => {
                    let (nt, nv) = (l.local(c.snap(t_of(m.x))), v_of(m.y));
                    let ctrl = ui.input(|i| i.modifiers.command);
                    // Ctrl menskalakan dari tengah.
                    let f = |s: i8, r: [f64; 2], x: f64| { let (e, p) = if s > 0 { (r[1], r[0]) } else { (r[0], r[1]) }; let p = if ctrl { (r[0] + r[1]) / 2. } else { p }; if s == 0 || (e - p).abs() < 1e-9 { (0., 1.) } else { (p, (x - p) / (e - p)) } };
                    let ((pt0, kt), (pv, kv)) = (f(side[0], t, nt), f(side[1], v, nv));
                    let mut d = if side == [0, 0] { [c.snap(l.to_comp(nt)) - c.snap(l.to_comp(at[0])), nv - at[1]] } else { [0.; 2] };
                    if shift && side == [0, 0] { let p = (m - press.unwrap_or(m)).abs(); if p.x > p.y { d[1] = 0. } else { d[0] = 0. } }
                    let d = [d[0] * 100. / l.stretch, d[1]];
                    let fd = 1. / c.fps * (100. / l.stretch).abs();
                    if kt.abs() * (t[1] - t[0]) < fd * (idx.len() - 1) as f64 * 0.5 { return }
                    let mut np = orig.clone();
                    let mut moved: Vec<Key> = idx.iter().map(|i| { let mut k = orig.keys[*i].clone(); k.t = l.local(c.snap(l.to_comp(pt0 + (k.t - pt0) * kt + d[0]))); let mut cs = k.v.comps(); for x in cs.iter_mut().take(nc) { *x = pv + (*x - pv) * kv + d[1] } k.v = k.v.with_comps(&cs); if kt < 0. { std::mem::swap(&mut k.hin, &mut k.hout) } k }).collect();
                    moved.sort_by(|a, b| a.t.total_cmp(&b.t));
                    np.keys = orig.keys.iter().enumerate().filter(|(i, k)| !idx.contains(i) && !moved.iter().any(|m| (m.t - k.t).abs() < fd * 0.5)).map(|x| x.1.clone()).chain(moved.iter().cloned()).collect();
                    np.keys.sort_by(|a, b| a.t.total_cmp(&b.t));
                    self.keys = moved.iter().map(|k| KeySel { layer: l.id, prop: q.uid, t: us(k.t) }).collect();
                    self.edit_prop("Transform Keyframes", true, l.id, q.uid, |p, _| p.keys = np.keys);
                }
                GDrag::Speed { i, out, arm, both, k, sp, x } => {
                    let t = q.keys[i].t;
                    let mut inf = x;
                    if arm {
                        let n = if out { q.keys[i + 1].t } else { q.keys[i - 1].t };
                        inf[out as usize] = ((l.local(t_of(m.x)) - t) / (n - t)).clamp(0.01, 1.);
                    }
                    // Shift pada gagang menahan kecepatannya.
                    let v = if arm && shift { sp } else { (v_of(m.y).max(0.) / k.max(1e-3) * 100.).round() / 100. };
                    let join = both && !ui.input(|i| i.modifiers.alt);
                    self.edit_prop("Edit Speed Graph", true, l.id, q.uid, |p, _| for o in [false, true] { if o == out || join { set_speed(p, i, o, v, inf[o as usize]) } });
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
/// (kecepatan per detik tanpa tanda, pengaruh 0..1) di sisi masuk atau keluar keyframe `i`.
fn speed_side(p: &Prop, i: usize, out: bool) -> Option<(f64, f64)> {
    let a = if out { i } else { i.checked_sub(1)? };
    let (x, y) = (p.keys.get(a)?, p.keys.get(a + 1)?);
    let s = crate::menus::step(x, y).abs();
    let h = if out { x.hout } else { y.hin };
    Some(match x.interp { Interp::Hold => return None, Interp::Linear => (s, 1. / 6.), Interp::Bezier => ((s * h.y / h.x.max(1e-4)).abs(), h.x) })
}
fn seen(p: &Prop, t: f64, or: f64) -> f64 {
    let h = 1e-4;
    let v = p.at(t + h).dist(&p.at(t - h)) / (2. * h);
    if v.is_finite() && v > 1e-6 { v } else { or }
}
fn set_speed(p: &mut Prop, i: usize, out: bool, v: f64, x: f64) {
    let Some(a) = (if out { Some(i) } else { i.checked_sub(1) }).filter(|a| a + 1 < p.keys.len()) else { return };
    let s = crate::menus::step(&p.keys[a], &p.keys[a + 1]);
    crate::menus::velocity_side(p, a, out, v * if s < 0. { -1. } else { 1. }, x * 100.);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kecepatan_yang_ditarik_terbaca_kembali() {
        let mut p = Prop::new(1, "x", Value::Num(0.));
        for (t, v) in [(0., 0.), (1., 100.), (2., 0.)] { p.set_key(t, Value::Num(v)); }
        set_speed(&mut p, 1, true, 250., 0.4);
        set_speed(&mut p, 1, false, 50., 0.3);
        assert!((speed_side(&p, 1, true).unwrap().0 - 250.).abs() < 1e-6 && (speed_side(&p, 1, false).unwrap().0 - 50.).abs() < 1e-6);
        assert!((seen(&p, 1.0003, 0.) - 250.).abs() < 5. && (seen(&p, 0.9997, 0.) - 50.).abs() < 5.);
        assert!((p.at(1.).num() - 100.).abs() < 1e-9);
    }
}
