//! Mengetik langsung di viewer: kursor, sorotan, pintasan teks, dan kotak teks yang bisa ditarik.
use crate::cmds::Cmd;
use crate::state::*;
use crate::theme::*;
use crate::viewer::Plane;
use bm_core::eval::Params;
use bm_core::rich::Style;
use bm_core::*;
use bm_render::text::{carets, Caret};
use eframe::egui::{self, vec2, Color32, Event, Key, Pos2, Rect, Stroke};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextEd {
    pub layer: u64,
    /// Kursor dan ujung sorotan, dalam nomor huruf.
    pub cur: usize,
    pub from: usize,
    /// Letak mendatar yang dipertahankan saat naik turun baris.
    col: Option<f32>,
    seen: f64,
}
/// Gagang kotak teks: sisi mendatar dan tegak (-1, 0, 1).
#[derive(Clone, Copy, Debug)]
pub struct BoxDrag { layer: u64, side: [i8; 2], start: [f64; 4], pos: [f64; 3], al: usize, top: f64 }

fn chars(s: &str) -> Vec<char> { s.chars().collect() }
/// Batas kata di sebelah `i`.
fn word(v: &[char], i: usize, fwd: bool) -> usize {
    let w = |c: char| c.is_alphanumeric() || c == '_';
    let mut i = i.min(v.len());
    if fwd { while i < v.len() && w(v[i]) { i += 1 } while i < v.len() && !w(v[i]) { i += 1 } } else { while i > 0 && !w(v[i - 1]) { i -= 1 } while i > 0 && w(v[i - 1]) { i -= 1 } }
    i
}
impl App {
    fn text_of(&self, id: u64) -> Option<String> { let l = self.layer(id)?; Some(l.root.child("text")?.prop("text")?.at(l.local(self.time)).text().replace('\r', "\n")) }
    fn caret_list(&self, p: &Project, c: &Comp, l: &Layer) -> Vec<Caret> {
        l.root.child("text").map_or(vec![], |g| carets(&Params { proj: p, comp: c, layer: l, group: g, t: self.time }))
    }
    pub fn text_start(&mut self, id: u64, from: usize, cur: usize) {
        if self.sel != [id] { self.select(id, false) }
        self.stop();
        self.gesture += 1;
        self.view.text = Some(TextEd { layer: id, cur, from, col: None, seen: -1. });
        self.text_sync();
    }
    pub fn text_new(&mut self, at: [f64; 2], size: Option<[f64; 2]>) {
        let dur = self.cur().map_or(10., |c| c.dur);
        let mut l = Layer::new("Text", LayerKind::Text, dur, self.size());
        if let Some(g) = l.root.child_mut("text") {
            let mut set = |k: &str, v: Value| if let Some(p) = g.prop_mut(k) { p.value = v };
            set("text", Value::Text(String::new()));
            // Huruf baru memakai gaya teks yang terakhir diatur.
            if let Some(s) = &self.prefs.last_text { for (k, v) in crate::typo::pairs(s) { set(k, v) } }
            if let Some([w, h]) = size { set("wrap", Value::Num(w.round())); set("box_h", Value::Num(h.round())); set("align", Value::Num(0.)) }
        }
        let sz = l.root.child("text").and_then(|g| g.prop("size")).map_or(96., |p| p.value.num());
        l.tr_mut("position").value = Value::V3([at[0], at[1] + if size.is_some() { sz * 0.9 } else { 0. }, 0.]);
        if let Some(id) = self.add_layer(l) { self.tool = Tool::Select; self.text_start(id, 0, 0) }
    }
    pub fn text_end(&mut self) {
        let Some(e) = self.view.text.take() else { return };
        self.text_sel = None;
        self.gesture += 1;
        match self.text_of(e.layer) {
            // Layer yang tidak jadi diisi tidak ditinggalkan di timeline.
            Some(s) if s.is_empty() => self.edit_comp("Delete Layers", false, |c| ops::delete_layers(c, &[e.layer])),
            Some(s) => {
                let n: String = s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(40).collect();
                let auto = self.layer(e.layer).is_some_and(|l| l.name == "Text" || l.name.strip_prefix("Text ").is_some_and(|r| r.parse::<u32>().is_ok()));
                if auto && !n.is_empty() { self.edit_layers("Source Text", true, &[e.layer], |l| l.name = n.clone()) }
                let st = self.layer(e.layer).and_then(|l| Some(crate::typo::now(l.root.child("text")?, l.local(self.time), &Style::default())));
                if st.is_some() { self.prefs.last_text = st.map(|s| Style { tracking: None, baseline: None, script: None, ..s }); self.prefs.save() }
            }
            None => {}
        }
        self.fix_selection();
        self.gesture += 1;
    }
    fn text_sync(&mut self) { if let Some(e) = self.view.text { self.text_sel = (e.cur != e.from).then_some((e.layer, e.cur.min(e.from), e.cur.max(e.from))) } }
    fn nearest_caret(&self, p: &Project, c: &Comp, l: &Layer, q: [f64; 2]) -> Option<(usize, f64)> {
        let x = Plane::new(p, c, l, self.time).inv(q)?;
        let v = self.caret_list(p, c, l);
        let d = |k: &Caret| { let (ux, uy) = (k.up[0] as f64, k.up[1] as f64); let h = ux.hypot(uy).max(1.); let r = [x[0] - k.p[0] as f64, x[1] - k.p[1] as f64]; let (u, s) = ((r[0] * ux + r[1] * uy) / h, (r[0] * uy - r[1] * ux).abs() / h); let off = if u < -h * 0.35 { -h * 0.35 - u } else if u > h * 1.25 { u - h * 1.25 } else { 0. }; (off, s, h) };
        let i = (0..v.len()).min_by(|a, b| { let (a, b) = (d(&v[*a]), d(&v[*b])); (a.0 * 1e4 + a.1).total_cmp(&(b.0 * 1e4 + b.1)) })?;
        let k = d(&v[i]);
        Some((i, k.0.max(k.1 - k.2 * 0.5) / k.2))
    }
    /// Tekan di atas teks: taruh kursor. `true` bila kena.
    pub fn text_press(&mut self, p: &Project, c: &Comp, q: [f64; 2], shift: bool) -> bool {
        if let Some(e) = self.view.text {
            let Some(l) = c.layer(e.layer) else { self.view.text = None; return false };
            let Some((i, far)) = self.nearest_caret(p, c, l, q) else { return false };
            if far > 0.9 { return false }
            self.gesture += 1;
            self.view.text = Some(TextEd { cur: i, from: if shift { e.from } else { i }, col: None, seen: -1., ..e });
            self.text_sync();
            return true;
        }
        if self.tool != Tool::Text { return false }
        let hit = c.layers.iter().filter(|l| l.kind == LayerKind::Text && l.visible && !l.lock && l.active(self.time)).find_map(|l| self.nearest_caret(p, c, l, q).filter(|k| k.1 < 0.35).map(|k| (l.id, k.0)));
        let Some((id, i)) = hit else { return false };
        self.tool = Tool::Select;
        self.text_start(id, i, i);
        true
    }
    pub fn text_drag(&mut self, p: &Project, c: &Comp, q: [f64; 2]) {
        let Some(e) = self.view.text else { return };
        if let Some((i, _)) = c.layer(e.layer).and_then(|l| self.nearest_caret(p, c, l, q)) { self.view.text = Some(TextEd { cur: i, seen: -1., ..e }); self.text_sync() }
    }
    /// Klik dua kali memilih kata, tiga kali memilih baris.
    pub fn text_word(&mut self, line: bool) {
        let Some(e) = self.view.text else { return };
        let v = chars(&self.text_of(e.layer).unwrap_or_default());
        let i = e.cur.min(v.len());
        let same = |c: char| if line { c != '\n' } else { c.is_alphanumeric() || c == '_' };
        let a = v[..i].iter().rposition(|c| !same(*c)).map_or(0, |k| k + 1);
        let z = v[i..].iter().position(|c| !same(*c)).map_or(v.len(), |k| i + k);
        self.view.text = Some(TextEd { from: a, cur: z, ..e });
        self.text_sync();
    }
    fn insert_text(&mut self, s: &str) {
        let Some(e) = self.view.text else { return };
        let mut v = chars(&self.text_of(e.layer).unwrap_or_default());
        let (a, z) = (e.cur.min(e.from).min(v.len()), e.cur.max(e.from).min(v.len()));
        let add = chars(&s.replace("\r\n", "\n").replace('\r', "\n"));
        let n = add.len();
        v.splice(a..z, add);
        self.type_text(e.layer, &v.iter().collect::<String>());
        self.view.text = Some(TextEd { cur: a + n, from: a + n, col: None, seen: -1., ..e });
        self.text_sync();
    }
    /// Ubah ukuran, jarak, dan sebagainya secara bertahap pada sorotan atau seluruh teks.
    fn text_step(&mut self, k: &str, d: f64) {
        let Some(e) = self.view.text else { return };
        let Some((g, lt)) = self.layer(e.layer).and_then(|l| Some((l.root.child("text")?.clone(), l.local(self.time)))) else { return };
        if k == "leading" { let v = g.prop(k).map_or(120., |p| p.at(lt).num()); return self.prop_set("leading", Value::Num((v + d).clamp(0., 500.))) }
        let own = self.text_sel.map_or(Style::default(), |s| rich::at(&rich::parse(g.prop("runs").map_or("", |p| p.value.text())), s.1));
        let s = crate::typo::now(&g, lt, &own);
        self.style_set(match k { "size" => Style { size: Some((s.size.unwrap_or(96.) + d).max(1.)), ..Default::default() }, "tracking" => Style { tracking: Some(s.tracking.unwrap_or(0.) + d), ..Default::default() }, _ => Style { baseline: Some(s.baseline.unwrap_or(0.) + d), ..Default::default() } });
    }
    pub fn text_keys(&mut self, ctx: &egui::Context) {
        let Some(e) = self.view.text else { return };
        if self.layer(e.layer).is_none() || self.sel != [e.layer] { self.text_end(); return }
        let ev: Vec<Event> = ctx.input_mut(|i| { let v = i.events.iter().filter(|e| matches!(e, Event::Text(_) | Event::Key { .. } | Event::Copy | Event::Cut | Event::Paste(_) | Event::Ime(_))).cloned().collect(); i.events.retain(|e| !matches!(e, Event::Text(_) | Event::Key { .. } | Event::Copy | Event::Cut | Event::Paste(_) | Event::Ime(_))); v });
        for x in ev {
            let Some(e) = self.view.text else { return };
            let v = chars(&self.text_of(e.layer).unwrap_or_default());
            let n = v.len();
            let (cur, a, z) = (e.cur.min(n), e.cur.min(e.from).min(n), e.cur.max(e.from).min(n));
            let picked: String = v[a..z].iter().collect();
            match x {
                Event::Text(s) => if !s.chars().any(char::is_control) { self.insert_text(&s) },
                Event::Paste(s) => self.insert_text(&s),
                Event::Ime(egui::ImeEvent::Commit(s)) => if s != "\n" && s != "\r" { self.insert_text(&s) },
                Event::Copy => if a < z { ctx.copy_text(picked) },
                Event::Cut => if a < z { ctx.copy_text(picked); self.insert_text("") },
                Event::Key { key, pressed: true, modifiers: m, .. } => {
                    let (c, s, al) = (m.command, m.shift, m.alt);
                    let go = |to: usize, me: &mut Self| { me.gesture += 1; me.view.text = Some(TextEd { cur: to, from: if s { e.from.min(n) } else { to }, col: None, seen: -1., ..e }); me.text_sync() };
                    let line = |fwd: bool| if fwd { v[cur..].iter().position(|c| *c == '\n').map_or(n, |k| cur + k) } else { v[..cur].iter().rposition(|c| *c == '\n').map_or(0, |k| k + 1) };
                    let big = if c { 5. } else { 1. };
                    match key {
                        Key::ArrowLeft | Key::ArrowRight if al => self.text_step("tracking", if key == Key::ArrowRight { 20. } else { -20. } * big),
                        Key::ArrowUp | Key::ArrowDown if al && s => self.text_step("baseline", if key == Key::ArrowUp { 2. } else { -2. } * big),
                        Key::ArrowUp | Key::ArrowDown if al => self.text_step("leading", if key == Key::ArrowUp { -2. } else { 2. } * big),
                        Key::ArrowLeft => go(if a < z && !s { a } else if c { word(&v, cur, false) } else { cur.saturating_sub(1) }, self),
                        Key::ArrowRight => go(if a < z && !s { z } else if c { word(&v, cur, true) } else { (cur + 1).min(n) }, self),
                        Key::ArrowUp | Key::ArrowDown => {
                            let p = self.proj.clone();
                            let Some((cm, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| Some((c, c.layer(e.layer)?))) else { continue };
                            let k = self.caret_list(&p, cm, l);
                            let Some(now) = k.get(cur) else { continue };
                            let ax = if now.up[0] == 0. { 0 } else { 1 };
                            let col = e.col.unwrap_or(now.p[ax]);
                            let want = if key == Key::ArrowUp { now.line.checked_sub(1) } else { Some(now.line + 1) };
                            let to = want.and_then(|w| (0..k.len()).filter(|i| k[*i].line == w).min_by(|a, b| (k[*a].p[ax] - col).abs().total_cmp(&(k[*b].p[ax] - col).abs()))).unwrap_or(if key == Key::ArrowUp { 0 } else { n });
                            go(to, self);
                            if let Some(t) = &mut self.view.text { t.col = Some(col) }
                        }
                        Key::Home => go(if c { 0 } else { line(false) }, self),
                        Key::End => go(if c { n } else { line(true) }, self),
                        Key::A if c && !s => { self.view.text = Some(TextEd { from: 0, cur: n, ..e }); self.text_sync() }
                        Key::Backspace | Key::Delete => {
                            if a == z { let to = match (key == Key::Backspace, c) { (true, false) => cur.saturating_sub(1), (true, true) => word(&v, cur, false), (false, false) => (cur + 1).min(n), _ => word(&v, cur, true) }; self.view.text = Some(TextEd { from: to, cur, ..e }) }
                            self.insert_text("");
                        }
                        Key::Enter if !c => self.insert_text("\n"),
                        Key::Enter | Key::Escape => return self.text_end(),
                        Key::Z if c => { self.run(if s { Cmd::Redo } else { Cmd::Undo }, ctx); if self.layer(e.layer).is_none() { self.view.text = None } else if let Some(t) = &mut self.view.text { t.cur = usize::MAX; t.from = usize::MAX } }
                        Key::L | Key::C | Key::R if c && s => self.prop_set("align", Value::Num(match key { Key::L => 0., Key::C => 1., _ => 2. })),
                        Key::J if c && s => self.prop_set("align", Value::Num(if al { 5. } else { 3. })),
                        Key::F if c && s => self.prop_set("align", Value::Num(6.)),
                        Key::K if c && s => { let want = if al { 3. } else { 1. }; let now = self.layer(e.layer).and_then(|l| l.root.child("text")?.prop("case").map(|p| p.value.num())).unwrap_or(0.); self.prop_set("case", Value::Num(if now == want { 0. } else { want })) }
                        Key::Equals | Key::Plus if c && s => self.style_set(Style { script: Some(if al { 2 } else { 1 }), ..Default::default() }),
                        Key::X if c && s => self.style_set(if al { Style { vscale: Some(100.), ..Default::default() } } else { Style { hscale: Some(100.), ..Default::default() } }),
                        Key::Q if c && s => self.style_set(Style { tracking: Some(0.), ..Default::default() }),
                        Key::B if c && s => self.style_set(Style { bold: Some(true), ..Default::default() }),
                        Key::Comma | Key::Period if c && s => self.text_step("size", if key == Key::Period { 2. } else { -2. } * if al { 5. } else { 1. }),
                        Key::S if c => { self.text_end(); self.run(Cmd::Save, ctx); return }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        // Undo bisa memendekkan teksnya.
        let n = self.view.text.and_then(|e| self.text_of(e.layer)).map_or(0, |s| s.chars().count());
        if let Some(t) = &mut self.view.text { t.cur = t.cur.min(n); t.from = t.from.min(n) }
    }
    fn box_of(&self, l: &Layer) -> Option<([f64; 4], usize, f64)> {
        let g = l.root.child("text")?;
        let n = |k: &str| g.prop(k).map_or(0., |p| p.at(l.local(self.time)).num());
        let (w, h, al) = (n("wrap"), n("box_h"), n("align") as usize);
        if w <= 0. || n("orient") > 0. { return None }
        let x = match al { 1 => -w / 2., 2 => -w, _ => 0. };
        let top = -n("size") * 0.9;
        Some(([x, top, x + w, top + if h > 0. { h } else { n("size") * 1.3 }], al, top))
    }
    fn box_handles(&self, p: &Project, c: &Comp) -> Option<(u64, [f64; 4], usize, f64, Plane)> {
        let [id] = self.sel[..] else { return None };
        if self.view.text.is_none() && self.tool != Tool::Text { return None }
        let l = c.layer(id).filter(|l| l.kind == LayerKind::Text && !l.lock)?;
        let (b, al, top) = self.box_of(l)?;
        Some((id, b, al, top, Plane::new(p, c, l, self.time)))
    }
    pub fn text_box_hit(&self, p: &Project, c: &Comp, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2) -> Option<BoxDrag> {
        let (layer, b, al, top, pl) = self.box_handles(p, c)?;
        for (kx, ky) in [(-1i8, -1i8), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let f = |k: i8, a: f64, z: f64| match k { -1 => a, 0 => (a + z) / 2., _ => z };
            if pl.fwd([f(kx, b[0], b[2]), f(ky, b[1], b[3])]).is_some_and(|q| to(q).distance(m) < 9.) {
                return Some(BoxDrag { layer, side: [kx, ky], start: b, pos: c.layer(layer)?.tr("position").at(c.layer(layer)?.local(self.time)).v3(), al, top });
            }
        }
        None
    }
    pub fn text_box_drag(&mut self, d: BoxDrag, p: &Project, c: &Comp, q: [f64; 2]) {
        let Some(l) = c.layer(d.layer) else { return };
        // Diukur di ruang layer sebelum ditarik, supaya tidak bergetar saat posisinya ikut berubah.
        let mut l0 = l.clone();
        let lt = l.local(self.time);
        l0.tr_mut("position").set(lt, Value::V3(d.pos));
        let pl = Plane::new(p, c, &l0, self.time);
        let Some(x) = pl.inv(q) else { return };
        let mut b = d.start;
        match d.side[0] { -1 => b[0] = x[0].min(b[2] - 10.), 1 => b[2] = x[0].max(b[0] + 10.), _ => {} }
        match d.side[1] { -1 => b[1] = x[1].min(b[3] - 10.), 1 => b[3] = x[1].max(b[1] + 10.), _ => {} }
        let w = b[2] - b[0];
        let o = [match d.al { 1 => (b[0] + b[2]) / 2., 2 => b[2], _ => b[0] }, b[1] - d.top];
        let m = layer_matrix(p, c, &l0, self.time);
        let par = l0.parent.and_then(|i| c.layer(i)).map_or(glam::DMat4::IDENTITY, |x| layer_matrix(p, c, x, self.time)).inverse();
        let a = l0.tr("anchor").at(lt).v3();
        let (p0, p1) = (par.transform_point3(m.transform_point3(glam::DVec3::from_array(a))), par.transform_point3(m.transform_point3(glam::dvec3(a[0] + o[0], a[1] + o[1], a[2]))));
        let tall = d.side[1] != 0;
        self.edit_layers("Resize Text Box", true, &[d.layer], |l| {
            l.tr_mut("position").set(lt, Value::V3([d.pos[0] + p1.x - p0.x, d.pos[1] + p1.y - p0.y, d.pos[2] + p1.z - p0.z]));
            if let Some(g) = l.root.child_mut("text") { if let Some(q) = g.prop_mut("wrap") { q.set(lt, Value::Num(w.round())) } if tall { if let Some(q) = g.prop_mut("box_h") { q.set(lt, Value::Num((b[3] - b[1]).round())) } } }
        });
    }
    pub fn text_overlay(&mut self, ctx: &egui::Context, pt: &egui::Painter, p: &Project, c: &Comp, to: &dyn Fn([f64; 2]) -> Pos2) {
        if let Some((_, b, _, _, pl)) = self.box_handles(p, c) {
            let f = |x: f64, y: f64| pl.fwd([x, y]).map(to);
            if let (Some(a), Some(q), Some(r), Some(s)) = (f(b[0], b[1]), f(b[2], b[1]), f(b[2], b[3]), f(b[0], b[3])) {
                let k = [a, q, r, s];
                for i in 0..4 { pt.line_segment([k[i], k[(i + 1) % 4]], Stroke::new(1f32, EMBER)); for o in [k[i], k[i] + (k[(i + 1) % 4] - k[i]) / 2.] { pt.rect(Rect::from_center_size(o, vec2(7., 7.)), 0., BG, Stroke::new(1.5f32, EMBER)); } }
            }
        }
        let Some(e) = self.view.text else { return };
        let Some(l) = c.layer(e.layer) else { return };
        let (v, pl) = (self.caret_list(p, c, l), Plane::new(p, c, l, self.time));
        let f = |x: f32, y: f32| pl.fwd([x as f64, y as f64]).map(to);
        let (a, z) = (e.cur.min(e.from), e.cur.max(e.from));
        for i in a..z {
            let (Some(k), Some(n)) = (v.get(i), v.get(i + 1)) else { break };
            // Huruf terakhir di baris disorot selebar sedikit spasi.
            let n = if n.line == k.line { n.p } else { let h = k.up[0].hypot(k.up[1]) * 0.25; if k.up[0] == 0. { [k.p[0] + h, k.p[1]] } else { [k.p[0], k.p[1] + h] } };
            let (d, u) = (0.25, k.up);
            if let (Some(a), Some(b), Some(c), Some(e)) = (f(k.p[0] - u[0] * d, k.p[1] - u[1] * d), f(n[0] - u[0] * d, n[1] - u[1] * d), f(n[0] + u[0] * 1.15, n[1] + u[1] * 1.15), f(k.p[0] + u[0] * 1.15, k.p[1] + u[1] * 1.15)) { pt.add(egui::Shape::convex_polygon(vec![a, b, c, e], Color32::from_rgba_unmultiplied(90, 150, 255, 90), Stroke::NONE)); }
        }
        let Some(k) = v.get(e.cur.min(v.len().saturating_sub(1))) else { return };
        let now = ctx.input(|i| i.time);
        let seen = if e.seen < 0. { if let Some(t) = &mut self.view.text { t.seen = now } now } else { e.seen };
        if let (Some(a), Some(b)) = (f(k.p[0] - k.up[0] * 0.25, k.p[1] - k.up[1] * 0.25), f(k.p[0] + k.up[0] * 1.15, k.p[1] + k.up[1] * 1.15)) {
            if ((now - seen) * 2.) as i64 % 2 == 0 { pt.line_segment([a, b], Stroke::new(3.5f32, Color32::from_black_alpha(160))); pt.line_segment([a, b], Stroke::new(1.5f32, Color32::WHITE)); }
            ctx.request_repaint_after(std::time::Duration::from_millis(250));
            // Papan ketik aksara lain menaruh pilihannya di dekat kursor.
            let r = Rect::from_two_pos(a, b);
            if !ctx.wants_keyboard_input() { ctx.output_mut(|o| o.ime = Some(egui::output::IMEOutput { rect: r.expand(40.), cursor_rect: r })); }
        }
    }
}
