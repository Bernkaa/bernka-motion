//! Tambahan timeline: pick whip, kolom, peregangan keyframe, editor ekspresi, dan pintasan layer.
use crate::cmds::Cmd;
use crate::state::*;
use crate::theme::*;
use crate::timeline::{label, link, visible_prop, Cols};
use bm_core::*;
use eframe::egui::{self, pos2, vec2, Align2, Color32, Pos2, Rect, Sense, Stroke, Ui};
use egui_phosphor::regular as ic;

pub const COMMENT: u32 = 1;
pub const IN: u32 = 2;
pub const OUT: u32 = 4;
pub const DURATION: u32 = 8;
pub const STRETCH: u32 = 16;
pub const SOURCE: u32 = 32;
pub const NO_SWITCH: u32 = 64;
pub const NO_MODE: u32 = 128;
pub const NO_PARENT: u32 = 256;
pub const RENDER: u32 = 512;
pub const EXTRA: [u32; 6] = [IN, OUT, DURATION, STRETCH, COMMENT, RENDER];
pub fn col_name(b: u32) -> &'static str { match b { COMMENT => "Comment", IN => "In", OUT => "Out", DURATION => "Duration", RENDER => "Render Time", _ => "Stretch" } }

/// Tarikan pick whip dari layer (parent) atau properti (ekspresi).
#[derive(Clone, Copy)]
pub struct Whip { pub layer: u64, pub prop: Option<u64>, pub from: Pos2 }
pub fn is_reveal(c: Cmd) -> bool {
    use Cmd::*;
    matches!(c, ShowA | ShowP | ShowS | ShowR | ShowT | ShowM | ShowE | ShowL | ShowF | ShowU)
}
/// Ekspresi yang membaca `src` dengan jumlah komponen milik tujuannya.
pub fn wire(src: &str, from: usize, to: usize) -> String {
    match (from, to) {
        (a, b) if a == b || a == 0 || b == 0 => src.into(),
        (1, n) => format!("temp = {src};\n[{}]", vec!["temp"; n].join(", ")),
        (_, 1) => format!("{src}[0]"),
        (a, n) => format!("temp = {src};\n[{}]", (0..n).map(|i| if i < a { format!("temp[{i}]") } else { format!("value[{i}]") }).collect::<Vec<_>>().join(", ")),
    }
}
const WORDS: &[(&str, &[&str])] = &[
    ("Global", &["comp(\"name\")", "footage(\"name\")", "thisComp", "thisLayer", "thisProperty", "thisProject", "time", "colorDepth", "posterizeTime(framesPerSecond)", "value"]),
    ("Time Conversion", &["timeToFrames(t = time + thisComp.displayStartTime, fps = 1.0 / thisComp.frameDuration, isDuration = false)", "framesToTime(frames, fps = 1.0 / thisComp.frameDuration)", "timeToTimecode(t = time)", "timeToNTSCTimecode(t = time)", "timeToFeetAndFrames(t = time)", "timeToCurrentFormat(t = time)"]),
    ("Vector Math", &["add(vec1, vec2)", "sub(vec1, vec2)", "mul(vec, amount)", "div(vec, amount)", "clamp(value, limit1, limit2)", "dot(vec1, vec2)", "cross(vec1, vec2)", "normalize(vec)", "length(vec)", "length(point1, point2)", "lookAt(fromPoint, atPoint)"]),
    ("Random Numbers", &["seedRandom(offset, timeless = false)", "random()", "random(maxValOrArray)", "random(minValOrArray, maxValOrArray)", "gaussRandom()", "noise(valOrArray)"]),
    ("Interpolation", &["linear(t, value1, value2)", "linear(t, tMin, tMax, value1, value2)", "ease(t, value1, value2)", "ease(t, tMin, tMax, value1, value2)", "easeIn(t, tMin, tMax, value1, value2)", "easeOut(t, tMin, tMax, value1, value2)"]),
    ("Color Conversion", &["rgbToHsl(rgbaArray)", "hslToRgb(hslaArray)", "hexToRgb(hexString)"]),
    ("Other Math", &["degreesToRadians(degrees)", "radiansToDegrees(radians)"]),
    ("Comp", &["layer(index)", "layer(\"name\")", "layer(otherLayer, relIndex)", "layerByComment(\"comment\")", "marker", "numLayers", "activeCamera", "width", "height", "duration", "frameDuration", "displayStartTime", "shutterAngle", "shutterPhase", "bgColor", "pixelAspect", "name"]),
    ("Footage", &["width", "height", "duration", "frameDuration", "pixelAspect", "name", "sourceText", "sourceData", "dataValue([0, 0])", "dataKeyCount([0])", "dataKeyTimes([0])", "dataKeyValues([0])"]),
    ("Layer Sub-objects", &["source", "sourceTime(t = time)", "sourceRectAtTime(t = time, includeExtents = false)", "effect(\"name\")", "mask(\"name\")"]),
    ("Layer General", &["width", "height", "index", "parent", "hasParent", "inPoint", "outPoint", "startTime", "hasVideo", "hasAudio", "active", "enabled", "audioActive", "sampleImage(point, radius = [.5, .5], postEffect = true, t = time)", "name", "comment"]),
    ("Layer Property", &["anchorPoint", "position", "scale", "rotation", "opacity", "audioLevels", "timeRemap", "marker", "text.sourceText"]),
    ("Layer 3D", &["orientation", "rotationX", "rotationY", "rotationZ", "lightTransmission", "castsShadows", "acceptsShadows", "acceptsLights", "ambient", "diffuse", "specularIntensity", "specularShininess", "metal"]),
    ("Layer Space Transforms", &["toComp(point, t = time)", "fromComp(point, t = time)", "toWorld(point, t = time)", "fromWorld(point, t = time)", "toCompVec(vec, t = time)", "fromCompVec(vec, t = time)", "toWorldVec(vec, t = time)", "fromWorldVec(vec, t = time)", "fromCompToSurface(point, t = time)"]),
    ("Camera", &["pointOfInterest", "zoom", "depthOfField", "focusDistance", "aperture", "blurLevel", "irisShape", "irisRotation", "irisRoundness", "irisAspectRatio", "irisDiffractionFringe", "highlightGain", "highlightThreshold", "highlightSaturation"]),
    ("Light", &["pointOfInterest", "intensity", "color", "coneAngle", "coneFeather", "shadowDarkness", "shadowDiffusion"]),
    ("Mask", &["maskPath", "maskOpacity", "maskFeather", "maskExpansion", "invert"]),
    ("Property", &["value", "valueAtTime(t)", "velocity", "velocityAtTime(t)", "speed", "speedAtTime(t)", "wiggle(freq, amp, octaves = 1, amp_mult = .5, t = time)", "temporalWiggle(freq, amp, octaves = 1, amp_mult = .5, t = time)", "smooth(width = .2, samples = 5, t = time)", "loopIn(type = \"cycle\", numKeyframes = 0)", "loopOut(type = \"cycle\", numKeyframes = 0)", "loopInDuration(type = \"cycle\", duration = 0)", "loopOutDuration(type = \"cycle\", duration = 0)", "key(index)", "nearestKey(t)", "nextKey(t)", "previousKey(t)", "numKeys", "propertyGroup(countUp = 1)", "propertyIndex", "name"]),
    ("Key", &["value", "time", "index"]),
    ("Path Property", &["points(t = time)", "inTangents(t = time)", "outTangents(t = time)", "isClosed()", "pointOnPath(percentage = 0.5, t = time)", "tangentOnPath(percentage = 0.5, t = time)", "normalOnPath(percentage = 0.5, t = time)", "createPath(points, inTangents = [], outTangents = [], is_closed = true)"]),
    ("Text", &["text.sourceText.style", "text.sourceText.getStyleAt(0, 0)", "createStyle()", "setFontSize(size)", "setFont(\"name\")", "setFillColor([r, g, b])", "setText(\"text\")", "textIndex", "textTotal", "selectorValue"]),
    ("Project", &["fullPath", "bitsPerChannel", "linearBlending"]),
];
impl App {
    // ---------- Pick whip ----------
    pub fn whip_icon(&mut self, ui: &mut Ui, r: Rect, id: egui::Id, w: Whip) {
        let resp = ui.interact(r, id, Sense::drag()).on_hover_text(if w.prop.is_some() { "Property Pick Whip: seret ke properti yang ingin diikuti" } else { "Parent Pick Whip: seret ke layer yang menjadi induknya" });
        let on = resp.hovered() || resp.dragged();
        ui.painter().text(r.center(), Align2::CENTER_CENTER, ic::SPIRAL, sans(12.), if on { EMBER } else { MUTED.gamma_multiply(0.7) });
        if resp.drag_started() { self.tl.whip = Some(w) }
    }
    pub fn whip_end(&mut self, ui: &Ui, p: &Project, c: &Comp) {
        let Some(w) = self.tl.whip else { return };
        let Some(m) = ui.input(|i| i.pointer.latest_pos()) else { return };
        let pt = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("whip")));
        pt.line_segment([w.from, m], Stroke::new(1.8f32, EMBER));
        pt.circle_filled(m, 4., EMBER);
        let to = self.tl.drops.iter().find(|d| d.0.contains(m)).copied().filter(|d| (d.1, d.2) != (w.layer, w.prop) && (w.prop.is_none() && d.1 != w.layer || w.prop.is_some() && d.2.is_some()));
        if let Some(d) = to { pt.rect_stroke(d.0, 2., Stroke::new(1.5f32, EMBER)); }
        if !ui.input(|i| i.pointer.any_released() || !i.pointer.any_down()) { ui.ctx().request_repaint(); return }
        self.tl.whip = None;
        let Some((_, l, prop)) = to else {
            // Dilepas di tempat kosong: lepaskan induknya.
            if w.prop.is_none() && self.tl.drops.iter().all(|d| !d.0.contains(m)) && self.layer(w.layer).is_some_and(|l| l.parent.is_some()) { self.set_parent(w.layer, None) }
            return;
        };
        let Some(me) = w.prop else {
            if !c.can_parent(w.layer, l) { return self.err("Layer itu sudah menjadi anak dari layer ini") }
            return self.set_parent(w.layer, Some(l));
        };
        let _ = p;
        let Some((src, n)) = prop.and_then(|q| { let l = c.layer(l)?; let (g, q) = l.root.find_prop(q)?; Some((link(l, g, q), q.value.comps().len())) }) else { return };
        let Some(dst) = self.layer(w.layer).and_then(|l| l.root.find_prop(me)).map(|x| x.1.value.comps().len()) else { return };
        if (n == 0) != (dst == 0) { return self.err("Jenis nilainya berbeda, jadi tidak bisa ditautkan") }
        let e = wire(&src, n, dst);
        self.edit_prop("Property Link", false, w.layer, me, |p, _| { p.expr = Some(e); p.expr_on = true });
        self.say_undo("Properti ditautkan dengan ekspresi");
    }
    fn set_parent(&mut self, id: u64, to: Option<u64>) {
        let (cid, t, ids) = (self.comp.unwrap_or(0), self.time, if self.sel.contains(&id) { self.sel.clone() } else { vec![id] });
        self.edit("Parent Layer", false, |p| for i in ids { if Some(i) != to && to.is_none_or(|x| p.comp(cid).is_some_and(|c| c.can_parent(i, x))) { ops::set_parent(p, cid, i, to, t); } });
    }
    // ---------- Kolom ----------
    pub fn cols_menu(&mut self, ui: &mut Ui) {
        let f = self.prefs.cols;
        let mut put = None;
        for (b, n, inv) in [(NO_SWITCH, "Switches", true), (NO_MODE, "Modes", true), (NO_PARENT, "Parent & Link", true), (IN, "In", false), (OUT, "Out", false), (DURATION, "Duration", false), (STRETCH, "Stretch", false), (RENDER, "Render Time", false), (COMMENT, "Comment", false)] {
            let mut on = (f & b > 0) != inv;
            if ui.checkbox(&mut on, n).changed() { put = Some(f ^ b) }
        }
        ui.separator();
        let mut src = f & SOURCE > 0;
        if ui.checkbox(&mut src, "Show Source Name").changed() { put = Some(f ^ SOURCE) }
        if let Some(v) = put { self.prefs.cols = v; self.prefs.save() }
    }
    pub fn extra_cells(&mut self, ui: &mut Ui, p: &Project, c: &Comp, l: &Layer, r: Rect, col: &Cols) {
        for (b, x, w) in &col.extra {
            let b = *b;
            let cr = Rect::from_min_size(pos2(*x + 2., r.top() + 2.), vec2(*w - 4., r.height() - 4.));
            let id = ui.id().with(("xc", l.id, b));
            if b == RENDER {
                if let Some(ms) = bm_render::timing::of(l.id, None).filter(|_| l.is_visual()) { ui.painter_at(cr).text(pos2(cr.right() - 4., cr.center().y), Align2::RIGHT_CENTER, crate::more::millis(ms), mono(10.), crate::more::heat(ms)); }
                continue;
            }
            if b == COMMENT {
                let mut s = l.note.clone();
                let e = ui.put(cr, egui::TextEdit::singleline(&mut s).id(id).frame(false).font(sans(12.)).hint_text("-"));
                if e.changed() { self.edit_layers("Comment", true, &[l.id], |l| l.note = s.clone()) }
                continue;
            }
            let (txt, mut v, sp) = match b { IN => (c.timecode(l.tin.max(0.)), l.tin, 0.02), OUT => (c.timecode((l.tout - 1. / c.fps).max(0.)), l.tout, 0.02), DURATION => (c.timecode(l.tout - l.tin), l.tout - l.tin, 0.02), _ => (format!("{:.1}%", l.stretch), l.stretch, 0.5) };
            let mut u = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(cr));
            let (cc, old) = (c.clone(), v);
            let fps = c.fps;
            let w = egui::DragValue::new(&mut v).speed(sp).custom_formatter(move |_, _| txt.clone()).custom_parser(move |s| if b == STRETCH { s.trim_end_matches('%').trim().parse().ok() } else { crate::menus::parse_time(s, 0., &cc).map(|t| if b == OUT { t + 1. / fps } else { t }) });
            if u.add_sized(cr.size(), w).changed() && !l.lock {
                let (fd, t) = (1. / c.fps, v - old);
                let _ = p;
                self.edit_layers(["Move Layer", "Trim Out Point", "Trim Out Point", "Time Stretch"][match b { IN => 0, OUT => 1, DURATION => 2, _ => 3 }], true, &[l.id], |l| match b {
                    IN => l.shift(t),
                    OUT => l.tout = v.max(l.tin + fd),
                    DURATION => l.tout = l.tin + v.max(fd),
                    _ => if v.abs() >= 1. { let at = l.tin; crate::menus::stretch(l, v, at) },
                });
            }
        }
    }
    // ---------- Keyframe ----------
    /// Ctrl+klik: Linear dan Auto Bezier bergantian. Ctrl+Alt+klik: Hold.
    pub fn key_cycle(&mut self, hold: bool) {
        self.on_keys("Keyframe Interpolation", |p, i| {
            let Some(k) = i.first().map(|i| &p.keys[*i]) else { return };
            let e = if hold { if k.interp == Interp::Hold { ops::EaseKind::Linear } else { ops::EaseKind::Hold } } else if k.interp == Interp::Linear { ops::EaseKind::Easy } else { ops::EaseKind::Linear };
            ops::apply_ease(p, i, e);
        });
    }
    /// Alt + seret keyframe ujung: rentang semua keyframe terpilih meregang, ujung lainnya diam.
    #[allow(clippy::type_complexity)]
    pub fn stretch_keys(&mut self, orig: &[(u64, u64, Vec<Key>, Vec<i64>)], c: &Comp, t0: f64, t: f64) {
        let all: Vec<f64> = orig.iter().filter_map(|o| Some((c.layer(o.0)?, o))).flat_map(|(l, o)| o.3.iter().map(|k| l.to_comp(*k as f64 / 1e6)).collect::<Vec<_>>()).collect();
        let (a, z) = all.iter().fold((f64::MAX, f64::MIN), |r, t| (r.0.min(*t), r.1.max(*t)));
        if z - a < 1e-6 { return self.move_keys(orig, t - t0) }
        let (edge, pin) = if (t0 - a).abs() < (t0 - z).abs() { (a, z) } else { (z, a) };
        let k = (edge + t - t0 - pin) / (edge - pin);
        if k.abs() < 1e-3 { return }
        let mut sel = vec![];
        self.edit_comp("Stretch Keyframes", true, |c| for (lid, pid, keys, ts) in orig {
            let Some(l) = c.layer(*lid).cloned() else { continue };
            let (mut mv, rest): (Vec<Key>, Vec<Key>) = keys.iter().cloned().partition(|k| ts.contains(&us(k.t)));
            for x in &mut mv { x.t = l.local(c.snap(pin + (l.to_comp(x.t) - pin) * k)); if k < 0. { std::mem::swap(&mut x.hin, &mut x.hout) } }
            mv.sort_by(|a, b| a.t.total_cmp(&b.t));
            mv.dedup_by(|a, b| (a.t - b.t).abs() < 1e-4);
            sel.extend(mv.iter().map(|x| KeySel { layer: *lid, prop: *pid, t: us(x.t) }));
            let mut all: Vec<Key> = rest.into_iter().filter(|r| !mv.iter().any(|m| (m.t - r.t).abs() < 1e-4)).collect();
            all.extend(mv);
            all.sort_by(|a, b| a.t.total_cmp(&b.t));
            if let Some(p) = c.layer_mut(*lid).and_then(|l| l.root.find_prop_mut(*pid)) { p.keys = all; p.retime() }
        });
        if !sel.is_empty() { self.keys = sel }
    }
    pub fn replace_src(&mut self, ids: &[u64], item: u64) {
        let Some(cid) = self.comp else { return };
        let mut n = 0;
        self.edit("Replace Layer Source", false, |p| for i in ids { if ops::replace_source(p, cid, *i, item) { n += 1 } });
        if n == 0 { self.err("Isi layer ini tidak bisa diganti dengan item itu") } else { self.say_undo("Isi layer diganti. Animasi dan efeknya tetap.") }
    }
    pub fn tl_cmd(&mut self, c: Cmd, _: &egui::Context) {
        let (ids, t) = (self.sel.clone(), self.time);
        match c {
            Cmd::ReplaceSrc => if let Some(i) = self.items.iter().copied().find(|i| self.proj.item_size(*i).is_some()) { self.replace_src(&ids, i) },
            Cmd::EditOrig => if let Some(f) = self.target_footage().first().and_then(|i| self.proj.footage(*i)).map(|f| f.path.clone()) {
                let r = if cfg!(windows) { std::process::Command::new("cmd").args(["/C", "start", ""]).arg(&f).spawn() } else { std::process::Command::new("xdg-open").arg(&f).spawn() };
                if r.is_err() { self.err("Berkas ini tidak punya aplikasi pembukanya") } else { self.say("Setelah disimpan di aplikasi lain, pilih File > Reload Footage") }
            },
            Cmd::ColSwitch => {
                // Seperti AE: Switches dan Modes bergantian bila salah satunya tersembunyi.
                let f = self.prefs.cols;
                self.prefs.cols = match (f & NO_SWITCH > 0, f & NO_MODE > 0) { (false, false) => f | NO_MODE, (false, true) => (f & !NO_MODE) | NO_SWITCH, _ => f & !(NO_SWITCH | NO_MODE) };
                self.prefs.save();
            }
            Cmd::ColParent => { self.prefs.cols ^= NO_PARENT; self.prefs.save() }
            Cmd::SelNext | Cmd::SelPrev => if let Some(c0) = self.cur() {
                let at: Vec<usize> = ids.iter().filter_map(|i| c0.index_of(*i)).collect();
                let n = if c == Cmd::SelNext { at.iter().max().map(|i| i + 1) } else { at.iter().min().and_then(|i| i.checked_sub(1)) };
                if let Some(id) = n.and_then(|n| c0.layers.get(n)).map(|l| l.id) { self.sel.push(id) }
            },
            Cmd::KeysPrev | Cmd::KeysNext | Cmd::KeysEqual => {
                let base = self.keys.clone();
                let mut out = base.clone();
                for k in &base { if let Some((_, p)) = self.layer(k.layer).and_then(|l| l.root.find_prop(k.prop)) {
                    let me = p.keys.iter().find(|x| us(x.t) == k.t).map(|x| x.v.clone());
                    for x in &p.keys { let s = KeySel { t: us(x.t), ..*k }; let hit = match c { Cmd::KeysPrev => s.t < k.t, Cmd::KeysNext => s.t > k.t, _ => Some(&x.v) == me.as_ref() }; if hit && !out.contains(&s) { out.push(s) } }
                } }
                self.keys = out;
            }
            Cmd::TlOpen => { let on = ids.iter().all(|i| self.tl.open.contains(i)); self.tl.reveal = None; for i in ids { if on { self.tl.open.remove(&i); } else { self.tl.open.insert(i); } } }
            Cmd::TlTop => if let Some(i) = ids.first() { self.tl.top = Some(*i) },
            Cmd::PrevEdge | Cmd::NextEdge => if let Some(k) = self.cur() {
                let v = k.layers.iter().filter(|l| ids.is_empty() || ids.contains(&l.id)).flat_map(|l| [l.tin, l.tout - 1. / k.fps]);
                let e = 0.4 / k.fps;
                let to = if c == Cmd::PrevEdge { v.filter(|x| *x < t - e).reduce(f64::max) } else { v.filter(|x| *x > t + e).reduce(f64::min) };
                if let Some(x) = to { self.seek(x) }
            },
            Cmd::StretchIn | Cmd::StretchOut => self.edit_layers("Time Stretch", false, &ids, |l| {
                let (a, z) = (l.tin, l.tout);
                let (pin, k) = if c == Cmd::StretchIn { (z, (z - t) / (z - a)) } else { (a, (t - a) / (z - a)) };
                if k > 0.01 { crate::menus::stretch(l, l.stretch * k, pin) }
            }),
            Cmd::CastShadow => {
                let on = ids.first().and_then(|i| self.layer(*i)).and_then(|l| l.root.child("material")?.prop("cast")).is_some_and(|p| p.value.num() > 0.5);
                self.edit_layers("Casts Shadows", false, &ids, |l| if let Some(g) = l.root.child_mut("material") { if let Some(p) = g.prop_mut("cast") { p.value = Value::Num(!on as u8 as f64) } });
            }
            Cmd::Space1 | Cmd::Space2 | Cmd::Space3 => { let v = self.spaces(); if let Some(s) = v.get(match c { Cmd::Space1 => 0, Cmd::Space2 => 1, _ => 2 }) { self.space_use(s); self.say(format!("Workspace: {}", s.name)) } }
            Cmd::CloseTab => if let Some(i) = self.comp { self.close_tab(i) },
            Cmd::LastComp => if let Some(i) = self.was.filter(|i| self.proj.comp(*i).is_some()) { self.open_comp(i) },
            _ => self.dialog = Some(Dialog::Mini),
        }
    }
    /// Komposisi yang memuat komposisi ini, dirinya, dan isinya.
    pub fn mini_flow(&mut self, ui: &mut Ui) -> bool {
        let p = self.proj.clone();
        let Some(id) = self.comp else { return true };
        let Some(c) = p.comp(id) else { return true };
        let up: Vec<u64> = p.comps().filter(|(_, _, c)| c.layers.iter().any(|l| l.kind == LayerKind::Item(id))).map(|c| c.0).collect();
        let mut down: Vec<u64> = vec![];
        for l in &c.layers { if let LayerKind::Item(i) = l.kind { if p.comp(i).is_some() && !down.contains(&i) { down.push(i) } } }
        let mut go = None;
        ui.horizontal(|ui| {
            for (t, v) in [("Dipakai di", up), ("Sekarang", vec![id]), ("Berisi", down)] {
                ui.vertical(|ui| {
                    ui.set_min_width(150.);
                    ui.label(egui::RichText::new(t).small().color(MUTED));
                    if v.is_empty() { ui.label(egui::RichText::new("-").color(MUTED)); }
                    for i in v { if let Some(n) = p.item(i).map(|i| i.name.clone()) { if ui.selectable_label(i == id, format!("{}  {n}", ic::FILM_STRIP)).clicked() { go = Some(i) } } }
                });
            }
        });
        if let Some(i) = go { self.open_comp(i); return true }
        false
    }
    // ---------- Fill dan Stroke di bilah alat ----------
    pub fn shape_bar(&mut self, ui: &mut Ui) {
        let ids: Vec<u64> = self.sel.iter().copied().filter(|i| self.layer(*i).is_some_and(|l| l.kind == LayerKind::Shape)).collect();
        if ids.is_empty() && !matches!(self.tool, Tool::Rect | Tool::Round | Tool::Ellipse | Tool::Poly | Tool::Star | Tool::Pen) { return }
        ui.add_space(12.);
        let (mut f, mut s, mut w) = (self.prefs.shape_fill, self.prefs.shape_stroke, self.prefs.shape_width);
        let first = |k: &str| -> Option<Group> { fn find<'a>(g: &'a Group, k: &str) -> Option<&'a Group> { g.groups().find_map(|x| if x.kind == k { Some(x) } else { find(x, k) }) } ids.first().and_then(|i| find(self.layer(*i)?.root.child("contents")?, k).cloned()) };
        if !ids.is_empty() {
            if let Some(g) = first("shape.fill") { f = g.enabled.then(|| g.prop("color").map_or([1.; 4], |p| p.value.color())) }
            if let Some(g) = first("shape.stroke") { w = g.prop("width").map_or(w, |p| p.value.num()); s = (g.enabled && w > 0.).then(|| g.prop("color").map_or([0., 0., 0., 1.], |p| p.value.color())) }
        }
        let was = (f, s, w);
        let sw = |ui: &mut Ui, n: &str, v: &mut Option<[f64; 4]>| {
            let mut on = v.is_some();
            if ui.checkbox(&mut on, n).changed() { *v = on.then_some([1., 1., 1., 1.]) }
            if let Some(c) = v { if let Some(k) = crate::widgets::color_edit(ui, *c) { *c = k } }
        };
        sw(ui, "Fill", &mut f);
        sw(ui, "Stroke", &mut s);
        if s.is_some() { if w <= 0. { w = 6. } ui.add(egui::DragValue::new(&mut w).range(0.5..=2000.).speed(0.5).max_decimals(1).suffix(" px")); }
        if (f, s, w) == was { return }
        (self.prefs.shape_fill, self.prefs.shape_stroke, self.prefs.shape_width) = (f, s, w);
        self.edit_layers("Shape Fill and Stroke", true, &ids, |l| {
            fn rec(g: &mut Group, f: Option<[f64; 4]>, s: Option<[f64; 4]>, w: f64) { for n in &mut g.items { if let Node::Group(x) = n {
                let (c, k) = match x.kind.as_str() { "shape.fill" => (f, None), "shape.stroke" => (s, Some(w)), _ => { rec(x, f, s, w); continue } };
                x.enabled = c.is_some();
                if let (Some(c), Some(p)) = (c, x.prop_mut("color")) { p.value = Value::Color(c) }
                if let (true, Some(w), Some(p)) = (c.is_some(), k, x.prop_mut("width")) { p.value = Value::Num(w) }
            } } }
            if let Some(g) = l.root.child_mut("contents") { rec(g, f, s, w) }
        });
    }
    // ---------- Editor ekspresi ----------
    /// Kotak kode dengan nomor baris, warna sintaks, dan saran kata.
    pub fn expr_editor(&mut self, ui: &mut Ui, src: &mut String) -> egui::Response {
        let id = egui::Id::new("exprsrc");
        let tip = id.with("tip");
        // Tab menerima saran yang sedang tampil.
        let take = ui.data(|d| d.get_temp::<Option<(usize, String)>>(tip)).flatten().filter(|_| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab)));
        if let Some((a, w)) = take { self.expr_put(ui, id, src, &w, Some(a)) }
        let mut lay = |ui: &Ui, s: &str, w: f32| { let mut j = paint_code(s); j.wrap.max_width = w; ui.fonts(|f| f.layout_job(j)) };
        // Saat baru dibuka seluruh isinya tersorot, jadi mengetik langsung menggantinya.
        if ui.memory(|m| m.focused().is_none()) { let n = src.chars().count(); let mut st = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default(); st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n)))); st.store(ui.ctx(), id) }
        let out = ui.horizontal_top(|ui| {
            let n = src.lines().count().max(1) + src.ends_with('\n') as usize;
            ui.add(egui::Label::new(egui::RichText::new((1..=n.max(9)).map(|i| if i <= n { format!("{i:>3}") } else { String::new() }).collect::<Vec<_>>().join("\n")).font(mono(13.)).color(MUTED)).selectable(false));
            egui::TextEdit::multiline(src).id(id).code_editor().font(mono(13.)).desired_rows(9).desired_width(f32::INFINITY).layouter(&mut lay).show(ui)
        }).inner;
        let at = out.cursor_range.map(|c| c.primary.ccursor.index);
        let mut sug = None;
        if let (Some(at), true) = (at, out.response.has_focus()) {
            let v: Vec<char> = src.chars().collect();
            let a = v[..at.min(v.len())].iter().rposition(|c| !(c.is_alphanumeric() || *c == '_')).map_or(0, |i| i + 1);
            let w: String = v[a..at.min(v.len())].iter().collect();
            if w.len() >= 2 {
                let mut hit: Vec<&str> = vec![];
                for x in WORDS.iter().flat_map(|g| g.1) { let n = x.split(['(', '=', ' ']).next().unwrap_or(x); if n.to_lowercase().starts_with(&w.to_lowercase()) && n != w && !hit.contains(&n) { hit.push(n) } }
                if let Some(h) = hit.first() { sug = Some((a, h.to_string())); ui.label(egui::RichText::new(format!("Tab: {}", hit.iter().take(6).copied().collect::<Vec<_>>().join("   "))).small().color(SKY)); }
            }
        }
        ui.data_mut(|d| { d.insert_temp(tip, sug); if let Some(a) = at { d.insert_temp(id.with("at"), a) } });
        out.response
    }
    /// Sisipkan teks di kursor; `a` = awal kata yang digantikan.
    fn expr_put(&mut self, ui: &Ui, id: egui::Id, src: &mut String, s: &str, a: Option<usize>) {
        let mut v: Vec<char> = src.chars().collect();
        let at = ui.data(|d| d.get_temp::<usize>(id.with("at"))).unwrap_or(v.len()).min(v.len());
        let a = a.unwrap_or(at).min(at);
        v.splice(a..at, s.chars());
        *src = v.into_iter().collect();
        let end = a + s.chars().count();
        let mut st = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(end))));
        st.store(ui.ctx(), id);
        ui.data_mut(|d| d.insert_temp(id.with("at"), end));
        ui.memory_mut(|m| m.request_focus(id));
    }
    pub fn expr_menus(&mut self, ui: &mut Ui, p: &Project, c: &Comp, me: &Layer, id: egui::Id, src: &mut String) {
        let mut put: Option<String> = None;
        let tree = |ui: &mut Ui, l: &Layer, pre: &str, put: &mut Option<String>| {
            fn rec(ui: &mut Ui, l: &Layer, g: &Group, pre: &str, put: &mut Option<String>) {
                for n in &g.items { match n {
                    Node::Prop(q) if visible_prop(l, g, q) && !matches!(q.value, Value::Curve(_)) => if ui.button(label(g, q)).clicked() { let s = link(l, g, q); *put = Some(if pre.is_empty() { s.splitn(2, ").").nth(1).unwrap_or(&s).to_string() } else { s }); ui.close_menu() },
                    Node::Group(x) if !x.items.is_empty() => { ui.menu_button(&x.name, |ui| egui::ScrollArea::vertical().max_height(360.).show(ui, |ui| rec(ui, l, x, pre, put))); }
                    _ => {}
                } }
            }
            rec(ui, l, &l.root, pre, put)
        };
        ui.menu_button(format!("{} Pick Property", ic::SPIRAL), |ui| egui::ScrollArea::vertical().max_height(360.).show(ui, |ui| {
            ui.menu_button("This Layer", |ui| tree(ui, me, "", &mut put));
            ui.separator();
            for l in &c.layers { ui.menu_button(&l.name, |ui| tree(ui, l, "x", &mut put)); }
        }));
        let _ = p;
        ui.menu_button("Expression Language Menu", |ui| for (g, v) in WORDS { ui.menu_button(*g, |ui| egui::ScrollArea::vertical().max_height(360.).show(ui, |ui| for x in *v { if ui.button(*x).clicked() { put = Some(x.to_string()); ui.close_menu() } })); });
        if let Some(s) = put { self.expr_put(ui, id, src, &s, None) }
    }
}
pub fn paint_code(s: &str) -> egui::text::LayoutJob {
    const KEYS: &[&str] = &["var", "let", "const", "if", "else", "for", "while", "do", "return", "function", "true", "false", "null", "undefined", "try", "catch", "throw", "switch", "case", "break", "continue", "new", "typeof", "in", "of", "class", "this", "default"];
    let mut j = egui::text::LayoutJob::default();
    let v: Vec<char> = s.chars().collect();
    let (str_c, num_c, key_c, rem_c) = (Color32::from_rgb(0xa5, 0xd6, 0x8a), Color32::from_rgb(0xf0, 0xb8, 0x72), Color32::from_rgb(0xc7, 0x9b, 0xf0), MUTED);
    let mut i = 0;
    while i < v.len() {
        let a = i;
        let c = v[i];
        let col = if c == '/' && v.get(i + 1) == Some(&'/') { while i < v.len() && v[i] != '\n' { i += 1 } rem_c }
            else if c == '/' && v.get(i + 1) == Some(&'*') { i += 2; while i < v.len() && !(v[i] == '*' && v.get(i + 1) == Some(&'/')) { i += 1 } i = (i + 2).min(v.len()); rem_c }
            else if matches!(c, '"' | '\'' | '`') { i += 1; while i < v.len() && v[i] != c { if v[i] == '\\' { i += 1 } i += 1 } i = (i + 1).min(v.len()); str_c }
            else if c.is_ascii_digit() { while i < v.len() && (v[i].is_alphanumeric() || v[i] == '.') { i += 1 } num_c }
            else if c.is_alphabetic() || c == '_' || c == '$' { while i < v.len() && (v[i].is_alphanumeric() || v[i] == '_' || v[i] == '$') { i += 1 } let w: String = v[a..i].iter().collect(); if KEYS.contains(&w.as_str()) { key_c } else if v.get(i) == Some(&'(') { SKY } else { TEXT } }
            else { i += 1; TEXT };
        j.append(&v[a..i].iter().collect::<String>(), 0., egui::TextFormat::simple(mono(13.), col));
    }
    j
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tautan_menyesuaikan_jumlah_angka() {
        assert_eq!(wire("a", 2, 2), "a");
        assert_eq!(wire("a", 3, 1), "a[0]");
        assert_eq!(wire("a", 1, 2), "temp = a;\n[temp, temp]");
        assert_eq!(wire("a", 2, 3), "temp = a;\n[temp[0], temp[1], value[2]]");
    }
    #[test]
    fn warna_kode_menjaga_isinya() {
        for s in ["wiggle(2, 30) // a\n\"x\\\"y\" + `t", "/* belum selesai", "'", ""] { assert_eq!(paint_code(s).text, s) }
    }
}
