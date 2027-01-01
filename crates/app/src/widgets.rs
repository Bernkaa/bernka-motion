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
    // Shift mempercepat sepuluh kali seperti di After Effects; egui sendiri memperlambatnya sepuluh kali.
    move |ui: &mut Ui| { let sp = if ui.input(|i| i.modifiers.shift_only()) { sp * 100. } else { sp }; ui.add(DragValue::new(v).range(lo..=hi).speed(sp).suffix(suf).max_decimals(dec).min_decimals(0)) }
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
        (PKind::Wheel, Value::Color(c)) => wheel(ui, *c).map(Value::Color),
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
        (PKind::Gradient, Value::Text(t)) => gradient(ui, id, t).map(Value::Text),
        (_, Value::Text(t)) => {
            let mut n = t.clone();
            ui.add(egui::TextEdit::multiline(&mut n).id(id.with("t")).desired_rows(1).desired_width(f32::INFINITY)).changed().then_some(Value::Text(n))
        }
        (_, Value::Path(p)) => {
            ui.weak(format!("{} titik", p.pts.len()));
            None
        }
        (_, Value::Curve(c)) if s.key.ends_with("_curve") => {
            // Kurva sepanjang umur: bentuk siap pakai di bawah editornya.
            let mut o = curve(ui, id, c).map(Value::Curve);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.;
                for (n, v) in CURVES { if shape_button(ui, n, v) { o = Some(Value::Curve(v.to_vec())) } }
            });
            o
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

const CURVES: &[(&str, &[[f64; 2]])] = &[
    ("Constant", &[[0., 1.], [1., 1.]]),
    ("Fade Out", &[[0., 1.], [1., 0.]]),
    ("Fade In", &[[0., 0.], [1., 1.]]),
    ("Bell", &[[0., 0.], [0.5, 1.], [1., 0.]]),
    ("In and Out", &[[0., 0.], [0.15, 1.], [0.75, 1.], [1., 0.]]),
    ("Pulse", &[[0., 0.], [0.15, 1.], [0.3, 0.2], [0.5, 1.], [0.65, 0.2], [0.85, 1.], [1., 0.]]),
];
fn shape_button(ui: &mut Ui, name: &str, v: &[[f64; 2]]) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(25., 18.), Sense::click());
    ui.painter().rect_filled(r, 2., if resp.hovered() { HOVER } else { RAISED });
    let q = r.shrink(3.);
    ui.painter().add(egui::Shape::line(v.iter().map(|p| egui::pos2(q.left() + p[0] as f32 * q.width(), q.bottom() - p[1] as f32 * q.height())).collect(), Stroke::new(1.2f32, TEXT)));
    resp.on_hover_text(name).clicked()
}
/// Roda warna: jarak dari tengah = kekuatan, arah = rona. Klik dua kali mengembalikan ke netral.
fn wheel(ui: &mut Ui, c: [f64; 4]) -> Option<[f64; 4]> {
    let z = 78.;
    let (r, resp) = ui.allocate_exact_size(vec2(z, z), Sense::click_and_drag());
    let (m, rad) = (r.center(), z / 2. - 3.);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(m, Color32::from_gray(92));
    for i in 0..=48 {
        let a = i as f32 / 48. * std::f32::consts::TAU;
        mesh.colored_vertex(m + vec2(a.cos(), a.sin()) * rad, egui::ecolor::Hsva::new((i as f32 / 48.).fract(), 0.75, 0.75, 1.).into());
        if i > 0 { mesh.add_triangle(0, i, i + 1) }
    }
    ui.painter().add(mesh);
    ui.painter().circle_stroke(m, rad, Stroke::new(1f32, LINE));
    let g = (c[0] + c[1] + c[2]) / 3.;
    // Rona ditulis sebagai simpangan dari abu-abu; dua sumbu saling tegak lurus.
    let (dx, dy) = ((c[0] - g) - 0.5 * ((c[1] - g) + (c[2] - g)), 0.75f64.sqrt() * ((c[1] - g) - (c[2] - g)));
    let at = m + vec2(dx as f32, dy as f32) * (rad / 0.45);
    ui.painter().circle(at, 4., to32(c), Stroke::new(1.5f32, TEXT));
    let resp = resp.on_hover_text("Seret untuk memberi warna, klik dua kali untuk kembali netral");
    if resp.double_clicked() { return Some([0.5, 0.5, 0.5, c[3]]) }
    if let Some(q) = resp.interact_pointer_pos().filter(|_| resp.dragged()) {
        let v = (q - m) / rad;
        let v = if v.length() > 1. { v.normalized() } else { v } * 0.45;
        let (x, y) = (v.x as f64, v.y as f64);
        let (r_, u) = (x * 2. / 3., -x / 3.);
        let w = y / 3f64.sqrt();
        return Some([(g + r_).clamp(0., 1.), (g + u + w).clamp(0., 1.), (g + u - w).clamp(0., 1.), c[3]]);
    }
    // Penggeser terang di samping roda.
    let (b, br) = ui.allocate_exact_size(vec2(12., z), Sense::click_and_drag());
    let mut mesh = egui::Mesh::default();
    for (p, k) in [(b.left_top(), 210), (b.right_top(), 210), (b.left_bottom(), 20), (b.right_bottom(), 20)] { mesh.colored_vertex(p, Color32::from_gray(k)) }
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 2, 3);
    ui.painter().add(mesh);
    let y = b.bottom() - g as f32 * b.height();
    ui.painter().hline(b.x_range(), y, Stroke::new(2f32, EMBER));
    if let Some(q) = br.on_hover_text("Terang").interact_pointer_pos() {
        let n = ((b.bottom() - q.y) / b.height()).clamp(0.02, 0.98) as f64;
        if (n - g).abs() > 1e-4 { return Some([(c[0] + n - g).clamp(0., 1.), (c[1] + n - g).clamp(0., 1.), (c[2] + n - g).clamp(0., 1.), c[3]]) }
    }
    None
}
const GRADIENTS: &[(&str, &str)] = &[
    ("Fire", "0:fff4c8 0.35:ff9a3c 0.7:e0304a 1:3a1a6a"), ("Ice", "0:ffffff 0.4:9fe4ff 1:2050c0"), ("Neon", "0:ff40a0 0.5:8040ff 1:20d0ff"), ("Gold", "0:fff8d8 0.5:ffc040 1:8a4a10"),
    ("Rainbow", "0:ff4040 0.2:ffc030 0.4:50e060 0.6:30c0ff 0.8:7050ff 1:ff50c0"), ("Forest", "0:f0ffb0 0.5:50b050 1:104030"), ("Gray", "0:ffffff 1:202020"), ("Sunset", "0:ffe0a0 0.4:ff7050 0.75:a03080 1:201850"),
];
/// Editor gradasi: seret pegangan, klik batang untuk menambah warna, klik kanan pegangan untuk menghapus.
fn gradient(ui: &mut Ui, id: egui::Id, t: &str) -> Option<String> {
    use bm_core::value::{gradient as read, gradient_at, gradient_text};
    let mut v = read(t);
    let mut out = false;
    ui.vertical(|ui| {
        let (r, resp) = ui.allocate_exact_size(vec2((ui.available_width() - 6.).clamp(90., 220.), 34.), Sense::click_and_drag());
        let b = Rect::from_min_max(r.min + vec2(5., 0.), egui::pos2(r.right() - 5., r.top() + 18.));
        let col = |c: [f32; 3]| Color32::from_rgb((c[0] * 255.) as u8, (c[1] * 255.) as u8, (c[2] * 255.) as u8);
        let mut mesh = egui::Mesh::default();
        for i in 0..=40 { let f = i as f32 / 40.; let c = col(gradient_at(&v, f)); let x = b.left() + f * b.width(); mesh.colored_vertex(egui::pos2(x, b.top()), c); mesh.colored_vertex(egui::pos2(x, b.bottom()), c); if i > 0 { let k = i * 2; mesh.add_triangle(k - 2, k - 1, k); mesh.add_triangle(k - 1, k, k + 1) } }
        ui.painter().add(mesh);
        let k = id.with("stop");
        let mut sel: usize = ui.data(|d| d.get_temp(k)).unwrap_or(0).min(v.len() - 1);
        let hx = |p: f32| b.left() + p * b.width();
        for (i, s) in v.iter().enumerate() {
            let p = egui::pos2(hx(s.0), b.bottom() + 8.);
            ui.painter().add(egui::Shape::convex_polygon(vec![p + vec2(0., -7.), p + vec2(5., 0.), p + vec2(5., 7.), p + vec2(-5., 7.), p + vec2(-5., 0.)], col(s.1), Stroke::new(if i == sel { 2f32 } else { 1f32 }, if i == sel { EMBER } else { TEXT })));
        }
        let near = |v: &[(f32, [f32; 3])], x: f32| v.iter().enumerate().map(|(i, s)| (i, (hx(s.0) - x).abs())).min_by(|a, b| a.1.total_cmp(&b.1)).filter(|q| q.1 < 9.).map(|q| q.0);
        if resp.drag_started() || resp.clicked() {
            if let Some(m) = resp.interact_pointer_pos() {
                let m0 = ui.input(|i| i.pointer.press_origin()).unwrap_or(m);
                if let Some(i) = near(&v, m0.x) { sel = i } else if v.len() < 12 { let f = ((m0.x - b.left()) / b.width()).clamp(0., 1.); let c = gradient_at(&v, f); sel = v.partition_point(|s| s.0 < f); v.insert(sel, (f, c)); out = true }
            }
        }
        if resp.dragged() { if let Some(m) = resp.interact_pointer_pos() { let lo = if sel > 0 { v[sel - 1].0 } else { 0. }; let hi = v.get(sel + 1).map_or(1., |s| s.0); let f = ((m.x - b.left()) / b.width()).clamp(lo, hi); if (f - v[sel].0).abs() > 1e-4 { v[sel].0 = f; out = true } } }
        if resp.secondary_clicked() && v.len() > 1 { if let Some(i) = resp.interact_pointer_pos().and_then(|m| near(&v, m.x)) { v.remove(i); sel = sel.min(v.len() - 1); out = true } }
        resp.on_hover_text("Klik batang untuk menambah warna, seret untuk menggeser, klik kanan untuk menghapus");
        ui.data_mut(|d| d.insert_temp(k, sel));
        ui.horizontal(|ui| {
            let c = v[sel].1;
            if let Some(n) = color_edit(ui, [c[0] as f64, c[1] as f64, c[2] as f64, 1.]) { v[sel].1 = [n[0] as f32, n[1] as f32, n[2] as f32]; out = true }
            if ui.small_button(ic::SWAP).on_hover_text("Flip").clicked() { v.iter_mut().for_each(|s| s.0 = 1. - s.0); v.reverse(); out = true }
            ui.menu_button("Presets", |ui| for (n, t) in GRADIENTS { if ui.button(*n).clicked() { v = read(t); out = true; ui.close_menu() } });
        });
    });
    out.then(|| gradient_text(&v))
}
/// Garis patah tanpa duri: titik yang nyaris berimpit dibuang dan garis diputus di sudut lancip,
/// karena egui memanjangkan sambungan sudut lancip sampai jauh keluar.
pub fn polyline(v: Vec<egui::Pos2>, closed: bool, st: Stroke) -> egui::Shape {
    let mut q: Vec<egui::Pos2> = Vec::with_capacity(v.len() + 1);
    for p in v { if q.last().map_or(true, |l| l.distance(p) > 0.35) { q.push(p) } }
    if closed && q.len() > 2 {
        while q.len() > 2 && q[0].distance(q[q.len() - 1]) < 0.35 { q.pop(); }
        q.push(q[0]);
    }
    let (mut out, mut a) = (vec![], 0);
    for i in 1..q.len().saturating_sub(1) {
        if (q[i] - q[i - 1]).normalized().dot((q[i + 1] - q[i]).normalized()) < -0.2 { out.push(egui::Shape::line(q[a..=i].to_vec(), st)); a = i }
    }
    if q.len() > a + 1 { out.push(egui::Shape::line(q[a..].to_vec(), st)) }
    egui::Shape::Vec(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn garis_diputus_di_sudut_lancip() {
        let p = |x: f32, y: f32| egui::pos2(x, y);
        let n = |s| if let egui::Shape::Vec(v) = s { v.len() } else { 0 };
        let st = Stroke::new(1f32, EMBER);
        assert_eq!(n(polyline(vec![p(0., 0.), p(10., 0.), p(10., 10.)], false, st)), 1);
        assert_eq!(n(polyline(vec![p(0., 0.), p(10., 0.), p(0., 0.5)], false, st)), 2);
        assert_eq!(n(polyline(vec![p(0., 0.), p(0., 0.)], false, st)), 0);
    }
}
