//! Editor nilai yang dipakai timeline, kontrol efek, dan panel properti.
use crate::theme::*;
use bm_core::registry::PSpec;
use bm_core::*;
use eframe::egui::{self, vec2, Color32, DragValue, Rect, Response, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;

pub fn icon_button(ui: &mut Ui, icon: &str, on: bool, tip: &str) -> Response {
    let (r, resp) = ui.allocate_exact_size(vec2(26., 24.), Sense::click());
    let bg = if on { EMBER_DIM } else if resp.hovered() { HOVER } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(r, 4., bg);
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icon, sans(16.), if on { EMBER } else { TEXT });
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, tip));
    resp.on_hover_text(tip)
}
/// Sakelar ikon kecil untuk baris timeline.
pub fn mini(ui: &mut Ui, r: Rect, id: egui::Id, icon: &str, on: bool, tip: &str) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    let c = if on { TEXT } else if resp.hovered() { MUTED } else { OFF };
    ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, icon, sans(13.), c);
    resp.on_hover_text(tip).clicked()
}
fn drag<'a>(v: &'a mut f64, k: PKind, animated: bool) -> impl egui::Widget + 'a {
    let _ = animated;
    let (lo, hi, sp, suf, dec) = match k {
        PKind::Num(a, b, s) | PKind::Pair(a, b, s) => (a, b, s, "", if s < 0.05 { 3 } else { 1 }),
        PKind::Percent(a, b) => (a, b, 0.5, "%", 1),
        PKind::Angle => (-1e6, 1e6, 0.5, "°", 1),
        PKind::Scale => (-1e5, 1e5, 0.5, "%", 1),
        PKind::Size => (0., 3e4, 1., "", 1),
        _ => (-1e6, 1e6, 1., "", 1),
    };
    DragValue::new(v).range(lo..=hi).speed(sp).suffix(suf).max_decimals(dec).min_decimals(0)
}
pub fn to32(c: [f64; 4]) -> Color32 {
    let f = |v: f64| (v.clamp(0., 1.) * 255.).round() as u8;
    Color32::from_rgb(f(c[0]), f(c[1]), f(c[2]))
}
pub fn color_edit(ui: &mut Ui, c: [f64; 4]) -> Option<[f64; 4]> {
    let k = to32(c);
    let mut a = [k.r(), k.g(), k.b()];
    if ui.color_edit_button_srgb(&mut a).changed() { Some([a[0] as f64 / 255., a[1] as f64 / 255., a[2] as f64 / 255., c[3]]) } else { None }
}

/// Editor nilai sesuai spesifikasi; mengembalikan nilai baru bila berubah.
pub fn value(ui: &mut Ui, id: egui::Id, s: &PSpec, v: &Value, three_d: bool, comp: &Comp, me: u64) -> Option<Value> {
    ui.spacing_mut().item_spacing.x = 4.;
    match (s.kind, v) {
        (PKind::Check, v) => {
            let mut b = v.num() > 0.5;
            ui.checkbox(&mut b, "").changed().then(|| Value::Num(b as u8 as f64))
        }
        (PKind::Choice(o), v) => {
            let mut i = (v.num().max(0.) as usize).min(o.len() - 1);
            let old = i;
            egui::ComboBox::from_id_salt(id).selected_text(o[i]).width(110.).show_ui(ui, |ui| {
                for (k, n) in o.iter().enumerate() {
                    ui.selectable_value(&mut i, k, *n);
                }
            });
            (i != old).then_some(Value::Num(i as f64))
        }
        (PKind::Layer, v) => {
            let cur = v.num() as u64;
            let mut n = cur;
            egui::ComboBox::from_id_salt(id).selected_text(comp.layer(cur).map_or("None", |l| &l.name)).width(110.).show_ui(ui, |ui| {
                ui.selectable_value(&mut n, 0, "None");
                for l in comp.layers.iter().filter(|l| l.id != me) {
                    ui.selectable_value(&mut n, l.id, &l.name);
                }
            });
            (n != cur).then_some(Value::Num(n as f64))
        }
        (_, Value::Color(c)) => color_edit(ui, *c).map(Value::Color),
        (PKind::Font, Value::Text(t)) => {
            let mut n = t.clone();
            let q = id.with("q");
            egui::ComboBox::from_id_salt(id).selected_text(t).truncate().width((ui.available_width() - 4.).clamp(60., 150.)).height(320.).show_ui(ui, |ui| {
                let mut f: String = ui.data(|d| d.get_temp(q)).unwrap_or_default();
                ui.add(egui::TextEdit::singleline(&mut f).hint_text("Search Fonts"));
                let lf = f.to_lowercase();
                for x in font_list().iter().filter(|x| x.to_lowercase().contains(&lf)).take(200) {
                    ui.selectable_value(&mut n, x.clone(), x);
                }
                ui.data_mut(|d| d.insert_temp(q, f));
            });
            (n != *t).then_some(Value::Text(n))
        }
        (PKind::File(ext), Value::Text(t)) => {
            let n = std::path::Path::new(t).file_name().map_or("Choose File...".into(), |n| n.to_string_lossy().to_string());
            if !ui.add(egui::Button::new(n).truncate()).on_hover_text(t).clicked() { return None }
            rfd::FileDialog::new().add_filter(ext.join(", "), ext).pick_file().map(|f| Value::Text(f.to_string_lossy().to_string()))
        }
        (_, Value::Text(t)) => {
            let mut n = t.clone();
            ui.add(egui::TextEdit::multiline(&mut n).id(id.with("t")).desired_rows(1).desired_width(f32::INFINITY)).changed().then_some(Value::Text(n))
        }
        (_, Value::Path(p)) => {
            ui.weak(format!("{} titik", p.pts.len()));
            None
        }
        (_, Value::Curve(c)) => curve(ui, id, c).map(Value::Curve),
        (k, v) => {
            let mut c = v.comps();
            let flat = matches!(v, Value::V3(_)) && !three_d && matches!(s.key, "position" | "anchor" | "scale");
            let n = if flat { 2 } else { c.len() };
            // Skala bertaut: komponen lain mengikuti perbandingan semula.
            let link = k == PKind::Scale;
            let lid = id.with("link");
            let mut on = ui.data_mut(|d| *d.get_persisted_mut_or(lid, true));
            if link && ui.add(egui::Label::new(egui::RichText::new(if on { ic::LINK } else { ic::LINK_BREAK }).color(MUTED)).sense(Sense::click())).on_hover_text("Constrain Proportions").clicked() {
                on = !on;
                ui.data_mut(|d| d.insert_persisted(lid, on));
            }
            let old = c.clone();
            let mut ch = None;
            for i in 0..n {
                if ui.add(drag(&mut c[i], k, false)).changed() {
                    ch = Some(i);
                }
            }
            let i = ch?;
            if link && on {
                let f = if old[i].abs() > 1e-6 { c[i] / old[i] } else { 1. };
                for j in 0..c.len() {
                    if j != i {
                        c[j] = if old[i].abs() > 1e-6 { old[j] * f } else { c[i] };
                    }
                }
            }
            Some(v.with_comps(&c))
        }
    }
}
pub fn font_list() -> &'static [String] {
    static F: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    F.get_or_init(bm_render::text::font_names)
}

/// Editor kurva: klik menambah titik, klik kanan menghapus.
fn curve(ui: &mut Ui, id: egui::Id, pts: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
    let (r, resp) = ui.allocate_exact_size(vec2(170., 110.), Sense::click_and_drag());
    let p = ui.painter_at(r.expand(4.));
    p.rect(r, 3., BG, Stroke::new(1f32, LINE));
    let to = |q: [f64; 2]| egui::pos2(r.left() + q[0] as f32 * r.width(), r.bottom() - q[1] as f32 * r.height());
    let from = |q: egui::Pos2| [((q.x - r.left()) / r.width()).clamp(0., 1.) as f64, ((r.bottom() - q.y) / r.height()).clamp(0., 1.) as f64];
    p.line_segment([to([0., 0.]), to([1., 1.])], Stroke::new(1f32, LINE));
    let l = bm_render::fx::curve_lut(pts);
    p.add(egui::Shape::line((0..=64).map(|i| to([i as f64 / 64., l[i * 1023 / 64].clamp(0., 1.) as f64])).collect(), Stroke::new(1.5f32, EMBER)));
    for q in pts {
        p.circle_filled(to(*q), 3.5, TEXT);
    }
    let hit = |m: egui::Pos2| pts.iter().position(|q| to(*q).distance(m) < 9.);
    let k = id.with("drag");
    let mut v = pts.to_vec();
    if resp.drag_started() {
        if let Some(m) = ui.input(|i| i.pointer.press_origin()) {
            let i = hit(m);
            ui.data_mut(|d| d.insert_temp(k, i.map_or(usize::MAX, |i| i)));
            if i.is_none() {
                let q = from(m);
                let at = v.partition_point(|p| p[0] < q[0]);
                v.insert(at, q);
                ui.data_mut(|d| d.insert_temp(k, at));
                return Some(v);
            }
        }
    }
    if resp.dragged() {
        if let (Some(m), Some(i)) = (resp.interact_pointer_pos(), ui.data(|d| d.get_temp::<usize>(k))) {
            if i < v.len() {
                let mut q = from(m);
                let lo = if i == 0 { 0. } else { v[i - 1][0] + 0.01 };
                let hi = if i + 1 == v.len() { 1. } else { v[i + 1][0] - 0.01 };
                q[0] = q[0].max(lo).min(hi.max(lo));
                if q != v[i] {
                    v[i] = q;
                    return Some(v);
                }
            }
        }
    }
    if resp.secondary_clicked() {
        if let Some(i) = resp.interact_pointer_pos().and_then(hit).filter(|_| v.len() > 2) {
            v.remove(i);
            return Some(v);
        }
    }
    resp.on_hover_text("Klik untuk menambah titik, klik kanan untuk menghapus");
    None
}
