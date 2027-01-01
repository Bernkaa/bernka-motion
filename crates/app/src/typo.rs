//! Panel Character, Paragraph, Tracker, dan Align.
use crate::cmds::Cmd;
use crate::state::*;
use crate::theme::*;
use bm_core::rich::{self, Run, Style};
use bm_core::*;
use eframe::egui::{self, vec2, RichText, Ui};
use egui_phosphor::regular as ic;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wins {
    pub character: bool,
    pub paragraph: bool,
    pub tracker: bool,
    pub align: bool,
}
/// Nilai gaya yang berlaku: milik layer, ditimpa gaya rentang.
pub fn now(g: &Group, lt: f64, s: &Style) -> Style {
    let p = |k: &str| g.prop(k).map(|p| p.at(lt));
    let n = |k: &str| p(k).map(|v| v.num());
    let c = |k: &str| p(k).map(|v| v.color());
    let b = |k: &str| n(k).map(|v| v > 0.5);
    let mut o = Style { font: p("font").map(|v| v.text().to_string()), size: n("size"), fill: c("fill"), fill_on: b("fill_on"), stroke: c("stroke"), stroke_width: n("stroke_width"), tracking: n("tracking"), baseline: n("baseline"), hscale: n("hscale"), vscale: n("vscale"), bold: b("bold"), italic: b("italic"), script: n("script").map(|v| v as u8), wght: n("wght") };
    o.over(s);
    o
}
/// Isi gaya sebagai pasangan (properti layer, nilai).
pub fn pairs(s: &Style) -> Vec<(&'static str, Value)> {
    let n = |v: Option<f64>| v.map(Value::Num);
    let b = |v: Option<bool>| v.map(|v| Value::Num(v as u8 as f64));
    [("font", s.font.clone().map(Value::Text)), ("size", n(s.size)), ("fill", s.fill.map(Value::Color)), ("fill_on", b(s.fill_on)), ("stroke", s.stroke.map(Value::Color)), ("stroke_width", n(s.stroke_width)), ("tracking", n(s.tracking)), ("baseline", n(s.baseline)), ("hscale", n(s.hscale)), ("vscale", n(s.vscale)), ("bold", b(s.bold)), ("italic", b(s.italic)), ("script", s.script.map(|v| Value::Num(v as f64))), ("wght", n(s.wght))].into_iter().filter_map(|(k, v)| Some((k, v?))).collect()
}
/// Buang dari semua rentang hal yang baru saja diatur untuk seluruh teks.
fn strip(v: &mut Vec<Run>, s: &Style) {
    for r in v.iter_mut() {
        macro_rules! f { ($($k:ident)*) => { $(if s.$k.is_some() { r.s.$k = None })* } }
        f!(font size fill fill_on stroke stroke_width tracking baseline hscale vscale bold italic script wght);
    }
    v.retain(|r| r.s != Style::default());
}
impl App {
    fn text_layer(&self) -> Option<&Layer> {
        self.sel.last().and_then(|i| self.layer(*i)).filter(|l| l.kind == LayerKind::Text)
    }
    /// Rentang huruf yang disorot di Source Text.
    pub fn text_range(&self, l: &Layer) -> Option<(usize, usize)> {
        let n = l.root.child("text")?.prop("text")?.at(l.local(self.time)).text().chars().count();
        self.text_sel.filter(|s| s.0 == l.id).map(|s| (s.1.min(n), s.2.min(n))).filter(|s| s.1 > s.0)
    }
    pub fn style_set(&mut self, s: Style) {
        let Some(l) = self.text_layer() else { return };
        // Seluruh teks tersorot sama dengan mengatur layernya.
        let all = l.root.child("text").and_then(|g| g.prop("text")).map_or(0, |p| p.at(l.local(self.time)).text().chars().count());
        let (at, ids) = (self.text_range(l).filter(|r| *r != (0, all)).map(|r| (l.id, r)), self.sel.clone());
        self.edit_layers("Character", true, &ids, |l| {
            let lt = l.local(0.);
            let _ = lt;
            let Some(g) = l.root.child_mut("text") else { return };
            let mut runs = g.prop("runs").map_or(vec![], |p| rich::parse(p.value.text()));
            match at { Some((id, (a, z))) => if id == l.id { rich::apply(&mut runs, a, z, &s) }, None => strip(&mut runs, &s) }
            if let Some(p) = g.prop_mut("runs") { p.value = Value::Text(rich::write(&runs)) }
        });
        if at.is_none() {
            let t = self.time;
            self.edit_layers("Character", true, &ids, |l| { let lt = l.local(t); if let Some(g) = l.root.child_mut("text") { for (k, v) in pairs(&s) { if let Some(p) = g.prop_mut(k) { p.set(lt, v) } } } });
        }
    }
    pub fn prop_set(&mut self, k: &'static str, v: Value) {
        let (ids, t) = (self.sel.clone(), self.time);
        self.edit_layers("Paragraph", true, &ids, |l| { let lt = l.local(t); if let Some(p) = l.root.child_mut("text").and_then(|g| g.prop_mut(k)) { p.set(lt, v.clone()) } });
    }
    pub fn typo_windows(&mut self, ctx: &egui::Context) {
        let at = |x: f32, y: f32| egui::pos2(ctx.screen_rect().right() - 560. + x, 70. + y);
        let mut w = self.view.wins;
        if w.character { egui::Window::new("Character").open(&mut w.character).resizable(false).default_width(270.).default_pos(at(0., 0.)).show(ctx, |ui| self.character(ui)); }
        if w.paragraph { egui::Window::new("Paragraph").open(&mut w.paragraph).resizable(false).default_width(270.).default_pos(at(0., 330.)).show(ctx, |ui| self.paragraph(ui)); }
        if w.tracker { egui::Window::new("Tracker").open(&mut w.tracker).resizable(false).default_width(230.).default_pos(at(-260., 0.)).show(ctx, |ui| self.tracker(ui)); }
        if w.align { egui::Window::new("Align").open(&mut w.align).resizable(false).default_pos(at(-260., 200.)).show(ctx, |ui| if self.sel.is_empty() { ui.label(RichText::new("Pilih layer dulu.").color(MUTED)); } else { self.align(ui) }); }
        // Perintah di dalam jendela bisa ikut membuka atau menutup jendela lain.
        for (a, b) in [(&mut self.view.wins.character, w.character), (&mut self.view.wins.paragraph, w.paragraph), (&mut self.view.wins.tracker, w.tracker), (&mut self.view.wins.align, w.align)] { if !b { *a = false } }
    }
    fn character(&mut self, ui: &mut Ui) {
        let Some((id, g, lt, r)) = self.text_layer().and_then(|l| Some((l.id, l.root.child("text")?.clone(), l.local(self.time), self.text_range(l)))) else { ui.label(RichText::new("Pilih layer teks dulu.").color(MUTED)); return };
        let runs = g.prop("runs").map_or(vec![], |p| rich::parse(p.value.text()));
        let own = r.map_or(Style::default(), |r| rich::at(&runs, r.0));
        let s = now(&g, lt, &own);
        let txt = g.prop("text").map_or(String::new(), |p| p.at(lt).text().to_string());
        ui.horizontal(|ui| {
            match r {
                Some((a, z)) => {
                    let t: String = txt.chars().skip(a).take((z - a).min(16)).collect();
                    ui.label(RichText::new(format!("Untuk \"{}\" ({} huruf)", t.replace('\n', " "), z - a)).color(EMBER));
                    if ui.small_button(ic::X).on_hover_text("Atur seluruh teks").clicked() { self.text_sel = None }
                }
                None => { ui.label(RichText::new("Untuk seluruh teks").color(MUTED)).on_hover_text("Sorot sebagian huruf di Source Text untuk mengatur huruf itu saja"); }
            }
        });
        let mut n = Style::default();
        let idb = egui::Id::new(("char", id));
        if let Some(Value::Text(f)) = prop_spec("text", "font").zip(self.cur()).and_then(|(sp, c)| crate::widgets::value(ui, idb.with("font"), sp, &Value::Text(s.font.clone().unwrap_or_default()), false, c, id)) { n.font = Some(f) }
        ui.horizontal(|ui| {
            let mut on = s.fill_on.unwrap_or(true);
            if ui.checkbox(&mut on, "Fill").changed() { n.fill_on = Some(on) }
            if let Some(c) = crate::widgets::color_edit(ui, s.fill.unwrap_or([1.; 4])) { n.fill = Some(c) }
            ui.add_space(8.);
            ui.label("Stroke");
            if let Some(c) = crate::widgets::color_edit(ui, s.stroke.unwrap_or([0., 0., 0., 1.])) { n.stroke = Some(c) }
            if let Some(v) = num(ui, s.stroke_width, 0., 200., 0.1, " px") { n.stroke_width = Some(v) }
        });
        egui::Grid::new("char").num_columns(4).spacing([8., 6.]).show(ui, |ui| {
            let lab = |ui: &mut Ui, i: &str, t: &str| { ui.label(RichText::new(i).size(16.)).on_hover_text(t); };
            lab(ui, ic::TEXT_AA, "Font Size");
            if let Some(v) = num(ui, s.size, 1., 2000., 0.5, " px") { n.size = Some(v) }
            lab(ui, ic::ARROWS_OUT_LINE_HORIZONTAL, "Tracking");
            if let Some(v) = num(ui, s.tracking, -500., 2000., 1., "") { n.tracking = Some(v) }
            ui.end_row();
            lab(ui, ic::ARROWS_VERTICAL, "Vertical Scale");
            if let Some(v) = num(ui, s.vscale, 1., 1000., 0.5, "%") { n.vscale = Some(v) }
            lab(ui, ic::ARROWS_HORIZONTAL, "Horizontal Scale");
            if let Some(v) = num(ui, s.hscale, 1., 1000., 0.5, "%") { n.hscale = Some(v) }
            ui.end_row();
            lab(ui, ic::TEXT_UNDERLINE, "Baseline Shift");
            if let Some(v) = num(ui, s.baseline, -500., 500., 0.5, " px") { n.baseline = Some(v) }
            let ax = bm_render::text::axes(s.font.as_deref().unwrap_or(""));
            if let Some(a) = ax.iter().find(|a| a.0 == "wght") {
                lab(ui, ic::TEXT_B, "Font Weight (variable font)");
                let cur = s.wght.filter(|v| *v > 0.).unwrap_or(a.2 as f64);
                if let Some(v) = num(ui, Some(cur), a.1 as f64, a.3 as f64, 2., "") { n.wght = Some(v) }
            }
            ui.end_row();
        });
        ui.horizontal(|ui| {
            for (i, t, on, f) in [(ic::TEXT_B, "Faux Bold", s.bold == Some(true), 0), (ic::TEXT_ITALIC, "Faux Italic", s.italic == Some(true), 1), (ic::TEXT_SUPERSCRIPT, "Superscript", s.script == Some(1), 2), (ic::TEXT_SUBSCRIPT, "Subscript", s.script == Some(2), 3)] {
                if crate::widgets::icon_button(ui, i, on, t).clicked() { match f { 0 => n.bold = Some(!on), 1 => n.italic = Some(!on), 2 => n.script = Some(if on { 0 } else { 1 }), _ => n.script = Some(if on { 0 } else { 2 }) } }
            }
            let case = g.prop("case").map_or(0, |p| p.at(lt).num() as usize);
            for (i, t, k) in [(ic::TEXT_AA, "All Caps", 1), (ic::TEXT_A_UNDERLINE, "Small Caps", 3)] { if crate::widgets::icon_button(ui, i, case == k, t).clicked() { self.prop_set("case", Value::Num(if case == k { 0. } else { k as f64 })) } }
            if r.is_some() && own != Style::default() && ui.button("Reset").on_hover_text("Buang gaya khusus huruf ini").clicked() {
                if let Some((a, z)) = r { self.edit_layers("Reset Character", false, &[id], |l| if let Some(p) = l.root.child_mut("text").and_then(|g| g.prop_mut("runs")) { let mut v = rich::parse(p.value.text()); rich::clear(&mut v, a, z); p.value = Value::Text(rich::write(&v)) }) }
            }
        });
        if n != Style::default() { self.style_set(n) }
    }
    fn paragraph(&mut self, ui: &mut Ui) {
        let Some((g, lt)) = self.text_layer().and_then(|l| Some((l.root.child("text")?.clone(), l.local(self.time)))) else { ui.label(RichText::new("Pilih layer teks dulu.").color(MUTED)); return };
        let v = |k: &str| g.prop(k).map_or(0., |p| p.at(lt).num());
        let al = v("align") as usize;
        ui.horizontal(|ui| for (k, i, t) in [(0, ic::TEXT_ALIGN_LEFT, "Left"), (1, ic::TEXT_ALIGN_CENTER, "Center"), (2, ic::TEXT_ALIGN_RIGHT, "Right"), (3, ic::TEXT_ALIGN_JUSTIFY, "Justify Last Left"), (4, ic::TEXT_ALIGN_JUSTIFY, "Justify Last Centered"), (5, ic::TEXT_ALIGN_JUSTIFY, "Justify Last Right"), (6, ic::ARROWS_OUT_LINE_HORIZONTAL, "Justify All")] { if crate::widgets::icon_button(ui, i, al == k, t).clicked() { self.prop_set("align", Value::Num(k as f64)) } });
        if al >= 3 && v("wrap") <= 0. { ui.label(RichText::new("Justify berlaku setelah Wrap diisi lebar kotak teksnya.").small().color(EMBER)); }
        egui::Grid::new("para").num_columns(2).spacing([12., 6.]).show(ui, |ui| for (k, t, lo, hi, u) in [("wrap", "Wrap Width (0 = off)", 0., 30000., " px"), ("leading", "Line Spacing", 0., 500., "%"), ("ind_l", "Indent Left Margin", 0., 10000., " px"), ("ind_r", "Indent Right Margin", 0., 10000., " px"), ("ind_f", "Indent First Line", -10000., 10000., " px"), ("sp_b", "Space Before Paragraph", -2000., 2000., " px"), ("sp_a", "Space After Paragraph", -2000., 2000., " px")] {
            ui.label(t);
            if let Some(x) = num(ui, Some(v(k)), lo, hi, 0.5, u) { self.prop_set(k, Value::Num(x)) }
            ui.end_row();
        });
        ui.horizontal(|ui| {
            ui.label("Orientation");
            let (mut o, n) = (v("orient") as usize, ["Horizontal", "Vertical", "Vertical, Upright Roman"]);
            let old = o;
            egui::ComboBox::from_id_salt("orient").selected_text(n[o.min(2)]).show_ui(ui, |ui| for (i, n) in n.iter().enumerate() { ui.selectable_value(&mut o, i, *n); });
            if o != old { self.prop_set("orient", Value::Num(o as f64)) }
        });
    }
    fn tracker(&mut self, ui: &mut Ui) {
        let name = self.sel.first().and_then(|i| self.layer(*i)).map_or("Pilih satu layer video".to_string(), |l| l.name.clone());
        ui.label(RichText::new(format!("Motion Source: {name}")).color(MUTED));
        let (c, mut stab) = (ui.ctx().clone(), false);
        egui::Grid::new("trk").num_columns(2).spacing([6., 6.]).show(ui, |ui| for (i, (k, t)) in [(Some(Cmd::TrackCamera), "Track Camera"), (None, "Warp Stabilizer"), (Some(Cmd::TrackMotion), "Track Motion"), (Some(Cmd::TrackPlane), "Track Mask")].into_iter().enumerate() {
            if ui.add_enabled(k.map_or(self.sel.len() == 1, |k| self.enabled(k)), egui::Button::new(t).min_size(vec2(108., 26.))).clicked() { match k { Some(k) => self.run(k, &c), None => stab = true } }
            if i % 2 == 1 { ui.end_row() }
        });
        if stab { self.add_effect("fx.warpstab", &c); self.say("Gerak kamera dianalisis selagi diputar. Putaran pertama lebih lambat.") }
    }
}
fn num(ui: &mut Ui, v: Option<f64>, lo: f64, hi: f64, sp: f64, u: &str) -> Option<f64> {
    let mut x = v.unwrap_or(0.);
    ui.add(egui::DragValue::new(&mut x).range(lo..=hi).speed(sp).max_decimals(1).suffix(u)).changed().then_some(x)
}
