//! Menyunting titik path dan mask di viewer: pilih banyak, tambah, hapus, ubah, dan Free Transform.
use crate::cmds::Cmd;
use crate::state::*;
use crate::theme::*;
use crate::viewer::Plane;
use bm_core::pathop as po;
use bm_core::*;
use eframe::egui::{self, pos2, vec2, Color32, Pos2, Rect, Stroke};

#[derive(Clone, Default)]
pub struct Verts {
    /// Properti path dan titiknya yang terpilih.
    pub prop: u64,
    pub idx: Vec<usize>,
    /// Kotak Free Transform sedang terbuka.
    pub free: bool,
}
#[derive(Clone)]
pub enum PDrag {
    Move { layer: u64, prop: u64, idx: Vec<usize>, path: BPath, start: [f64; 2] },
    Box { prop: u64, start: Pos2, old: Vec<usize> },
    Scale { layer: u64, prop: u64, idx: Vec<usize>, path: BPath, c: [f64; 2], h: [f64; 2], ax: [bool; 2], mid: [f64; 2] },
    Turn { layer: u64, prop: u64, idx: Vec<usize>, path: BPath, c: [f64; 2], from: f64 },
}
/// Path aktif: layer, properti, isi, dan geserannya di ruang layer.
pub struct Act { pub layer: u64, pub prop: u64, pub path: BPath, pub off: [f64; 2], pl: Plane }
impl Act {
    fn at(&self, q: [f64; 2], to: &dyn Fn([f64; 2]) -> Pos2) -> Option<Pos2> { self.pl.fwd([q[0] + self.off[0], q[1] + self.off[1]]).map(to) }
    fn inv(&self, q: [f64; 2]) -> Option<[f64; 2]> { self.pl.inv(q).map(|x| [x[0] - self.off[0], x[1] - self.off[1]]) }
}
const MASKC: [Color32; 9] = [MINT, Color32::from_rgb(0xff, 0x5a, 0x5a), Color32::from_rgb(0xff, 0xd8, 0x3d), Color32::from_rgb(0x3d, 0xd9, 0xe8), Color32::from_rgb(0xff, 0x8f, 0xc4), Color32::from_rgb(0xb7, 0x9c, 0xff), Color32::from_rgb(0xff, 0x9a, 0x3d), Color32::from_rgb(0x5a, 0x8c, 0xff), Color32::WHITE];
pub fn mask_color(l: &Layer, prop: u64) -> Color32 {
    l.masks().find(|g| g.prop("path").is_some_and(|p| p.uid == prop)).and_then(|g| g.prop("color")).map_or(MINT, |p| MASKC[(p.value.num().max(0.) as usize).min(8)])
}
pub fn locked(g: &Group) -> bool { g.prop("lock").is_some_and(|p| p.value.num() > 0.5) }

impl App {
    pub fn act(&self, p: &Project, c: &Comp) -> Option<Act> {
        self.sel.iter().filter_map(|i| c.layer(*i)).filter(|l| !l.lock).find_map(|l| {
            let (prop, path, _, xf) = self.paths_of(l).into_iter().find(|x| x.2)?;
            Some(Act { layer: l.id, prop, path, off: xf([0.; 2]), pl: Plane::new(p, c, l, self.time) })
        })
    }
    pub fn has_act(&self) -> bool { self.comp.is_some_and(|i| self.proj.comp(i).is_some_and(|c| self.act(&self.proj, c).is_some())) }
    /// Titik terpilih pada path `prop`; kosong bila pilihannya milik path lain.
    pub fn picked_verts(&self, prop: u64) -> Vec<usize> { if self.view.verts.prop == prop { self.view.verts.idx.clone() } else { vec![] } }
    /// Ubah susunan titik di nilai dasar dan semua keyframe; letak feather per titik ikut dipetakan.
    fn path_all(&mut self, label: &str, a: (u64, u64), keep: Option<Vec<f64>>, f: impl Fn(&mut BPath)) {
        self.edit_layers(label, false, &[a.0], |l| {
            let Some(p) = l.root.find_prop_mut(a.1) else { return };
            for v in std::iter::once(&mut p.value).chain(p.keys.iter_mut().map(|k| &mut k.v)) { if let Value::Path(b) = v { f(b) } }
            // `keep`: letak lama (dalam nomor titik) dari tiap titik yang baru.
            let Some(keep) = &keep else { return };
            let n = keep.len();
            let Some(m) = l.root.child_mut("masks").and_then(|m| m.items.iter_mut().find_map(|n| match n { Node::Group(g) if g.prop("path").is_some_and(|p| p.uid == a.1) => Some(g), _ => None })) else { return };
            let Some(Value::Path(e)) = m.prop_mut("edge").map(|p| &mut p.value) else { return };
            let old = keep.iter().cloned().fold(0., f64::max).floor() as usize + 1;
            let old = old.max(n) as f64;
            for q in &mut e.pts {
                let x = q.p[0].rem_euclid(1.) * old;
                let i = (0..n).rev().find(|i| keep[*i] <= x + 1e-9).unwrap_or(n - 1);
                let (s, z) = (keep[i], if i + 1 < n { keep[i + 1] } else { keep[0] + old });
                let x = if x < s { x + old } else { x };
                q.p[0] = ((i as f64 + (x - s) / (z - s).max(1e-9)) / n as f64).rem_euclid(1.);
            }
        });
        self.gesture += 1;
    }
    fn vert_at(&self, a: &Act, m: Pos2, to: &dyn Fn([f64; 2]) -> Pos2) -> Option<usize> {
        a.path.pts.iter().position(|k| a.at(k.p, to).is_some_and(|z| z.distance(m) < 8.))
    }
    /// Titik garis path di bawah kursor: (segmen, t).
    fn line_at(&self, a: &Act, m: Pos2, q: [f64; 2], to: &dyn Fn([f64; 2]) -> Pos2) -> Option<(usize, f64)> {
        let (i, t, _) = po::nearest(&a.path, a.inv(q)?)?;
        let s = a.path.segments()[i];
        (a.at(bm_core::value::cubic(&s, t), to)?.distance(m) < 6.).then_some((i, t))
    }
    /// Pen pada path yang sudah jadi. `true` berarti kliknya sudah dilayani.
    pub fn pen_click(&mut self, p: &Project, c: &Comp, m: Pos2, q: [f64; 2], to: &dyn Fn([f64; 2]) -> Pos2) -> bool {
        let Some(a) = self.act(p, c) else { return false };
        let n = a.path.pts.len();
        if let Some(i) = self.vert_at(&a, m, to) {
            if self.alt { self.path_all("Convert Vertex", (a.layer, a.prop), None, |b| po::convert(b, &[i])); return true }
            if !a.path.closed && (i == 0 || i + 1 == n) && !self.ctrl {
                if i == 0 { self.path_all("Reverse Path Direction", (a.layer, a.prop), None, po::reverse) }
                self.view.pen = Some((a.layer, a.prop));
                self.say("Gambar dilanjutkan dari ujung path ini");
                return true;
            }
            if n <= 2 { self.err("Path butuh paling sedikit dua titik"); return true }
            self.path_all("Delete Vertex", (a.layer, a.prop), Some((0..n).filter(|k| *k != i).map(|k| k as f64).collect()), |b| { po::remove(b, &[i]); });
            self.view.verts = Verts { prop: a.prop, ..Default::default() };
            return true;
        }
        let Some((i, t)) = self.line_at(&a, m, q, to) else { return false };
        let mut keep: Vec<f64> = (0..n).map(|k| k as f64).collect();
        keep.insert(i + 1, i as f64 + t);
        self.path_all("Add Vertex", (a.layer, a.prop), Some(keep), |b| { po::insert(b, i, t); });
        self.view.verts = Verts { prop: a.prop, idx: vec![i + 1], free: false };
        true
    }
    fn free_box(&self, a: &Act) -> Option<([f64; 4], Vec<usize>)> {
        if !(self.view.verts.free && self.view.verts.prop == a.prop) { return None }
        let idx = self.picked_verts(a.prop);
        Some((po::bounds(&a.path, &idx)?, idx))
    }
    pub fn verts_begin(&mut self, p: &Project, c: &Comp, m: Pos2, q: [f64; 2], to: &dyn Fn([f64; 2]) -> Pos2, shift: bool) -> Option<PDrag> {
        if self.tool != Tool::Select { return None }
        let a = self.act(p, c)?;
        let x = a.inv(q)?;
        if let Some((b, idx)) = self.free_box(&a) {
            let mid = [(b[0] + b[2]) / 2., (b[1] + b[3]) / 2.];
            for (kx, ky) in [(0, 0), (1, 0), (2, 0), (0, 1), (2, 1), (0, 2), (1, 2), (2, 2)] {
                let at = |k: usize, a: f64, z: f64| [a, (a + z) / 2., z][k];
                let h = [at(kx, b[0], b[2]), at(ky, b[1], b[3])];
                if a.at(h, to).is_some_and(|z| z.distance(m) < 9.) {
                    return Some(PDrag::Scale { layer: a.layer, prop: a.prop, idx, path: a.path, c: [at(2 - kx, b[0], b[2]), at(2 - ky, b[1], b[3])], h, ax: [kx != 1, ky != 1], mid });
                }
            }
            let near = { let r = Rect::from_points(&[a.at([b[0], b[1]], to)?, a.at([b[2], b[3]], to)?, a.at([b[0], b[3]], to)?, a.at([b[2], b[1]], to)?]); if r.contains(m) { 0 } else if r.expand(36.).contains(m) { 1 } else { 2 } };
            match near {
                0 => return Some(PDrag::Move { layer: a.layer, prop: a.prop, idx, path: a.path, start: x }),
                1 => { let z = a.at(mid, to)?; return Some(PDrag::Turn { layer: a.layer, prop: a.prop, idx, path: a.path, c: mid, from: (m - z).angle() as f64 }) }
                _ => { self.view.verts.free = false; return None }
            }
        }
        let was = self.picked_verts(a.prop);
        let hit = if let Some(i) = self.vert_at(&a, m, to) { if self.alt { return None } vec![i] } else if a.path.pts.iter().any(|k| [k.i, k.o].iter().any(|h| *h != [0.; 2] && a.at([k.p[0] + h[0], k.p[1] + h[1]], to).is_some_and(|z| z.distance(m) < 8.))) { return None } else if let Some((i, _)) = self.line_at(&a, m, q, to) { if self.alt { (0..a.path.pts.len()).collect() } else { vec![i, (i + 1) % a.path.pts.len()] } } else { vec![] };
        if hit.is_empty() {
            if self.ctrl || c.layer(a.layer).is_none_or(|l| l.masks().next().is_none() && l.kind != LayerKind::Shape) { return None }
            return Some(PDrag::Box { prop: a.prop, start: m, old: if shift { was } else { vec![] } });
        }
        let idx = if hit.iter().all(|i| was.contains(i)) { was } else if shift { let mut v = was; v.extend(hit); v.sort(); v.dedup(); v } else { hit };
        self.view.verts = Verts { prop: a.prop, idx: idx.clone(), free: false };
        Some(PDrag::Move { layer: a.layer, prop: a.prop, idx, path: a.path, start: x })
    }
    /// Klik tanpa menyeret: memilih titik. `true` bila path aktif yang kena.
    pub fn verts_click(&mut self, p: &Project, c: &Comp, m: Pos2, q: [f64; 2], to: &dyn Fn([f64; 2]) -> Pos2, shift: bool) -> bool {
        let Some(a) = self.act(p, c) else { return false };
        if self.free_box(&a).is_some() { return true }
        let was = self.picked_verts(a.prop);
        if let Some(i) = self.vert_at(&a, m, to) {
            let idx = if shift { let mut v = was; if let Some(k) = v.iter().position(|x| *x == i) { v.remove(k); } else { v.push(i) } v } else { vec![i] };
            self.view.verts = Verts { prop: a.prop, idx, free: false };
            return true;
        }
        if self.line_at(&a, m, q, to).is_some() { self.view.verts = Verts { prop: a.prop, idx: (0..a.path.pts.len()).collect(), free: false }; return true }
        if !was.is_empty() { self.view.verts = Verts::default(); return true }
        false
    }
    /// Klik dua kali pada garis path membuka Free Transform.
    pub fn verts_double(&mut self, p: &Project, c: &Comp, m: Pos2, q: [f64; 2], to: &dyn Fn([f64; 2]) -> Pos2) -> bool {
        let Some(a) = self.act(p, c) else { return false };
        if self.free_box(&a).is_some() { self.view.verts.free = false; return true }
        if self.vert_at(&a, m, to).is_none() && self.line_at(&a, m, q, to).is_none() { return false }
        self.view.verts = Verts { prop: a.prop, idx: vec![], free: true };
        self.say("Free Transform: seret gagang untuk skala, di luar kotak untuk memutar. Enter atau Esc menutup.");
        true
    }
    pub fn verts_drag(&mut self, d: PDrag, p: &Project, c: &Comp, m: Pos2, q: [f64; 2], to: &dyn Fn([f64; 2]) -> Pos2, shift: bool) {
        let Some(a) = self.act(p, c) else { return };
        let Some(x) = a.inv(q) else { return };
        let ctrl = self.ctrl;
        let mut put = |label: &str, layer, prop, b: BPath| self.edit_prop(label, true, layer, prop, |pr, lt| pr.set(lt, Value::Path(b)));
        match d {
            PDrag::Move { layer, prop, idx, mut path, start } => {
                let mut v = [x[0] - start[0], x[1] - start[1]];
                if shift { if v[0].abs() > v[1].abs() { v[1] = 0. } else { v[0] = 0. } }
                po::transform(&mut path, &idx, [0.; 2], [1.; 2], 0., v);
                put("Move Vertices", layer, prop, path);
            }
            PDrag::Scale { layer, prop, idx, mut path, c, h, ax, mid } => {
                let c = if ctrl { mid } else { c };
                let mut s: [f64; 2] = std::array::from_fn(|k| if ax[k] && (h[k] - c[k]).abs() > 1e-6 { (x[k] - c[k]) / (h[k] - c[k]) } else { 1. });
                if shift && ax == [true, true] { let k = s[0].abs().max(s[1].abs()); s = [k * s[0].signum(), k * s[1].signum()] }
                po::transform(&mut path, &idx, c, s, 0., [0.; 2]);
                put("Free Transform", layer, prop, path);
            }
            PDrag::Turn { layer, prop, idx, mut path, c, from } => {
                let Some(z) = a.at(c, to) else { return };
                let mut r = (m - z).angle() as f64 - from;
                if shift { let k = 15f64.to_radians(); r = (r / k).round() * k }
                po::transform(&mut path, &idx, c, [1.; 2], r, [0.; 2]);
                put("Free Transform", layer, prop, path);
            }
            PDrag::Box { prop, start, old } => {
                let r = Rect::from_two_pos(start, m);
                let mut idx: Vec<usize> = a.path.pts.iter().enumerate().filter(|(_, k)| a.at(k.p, to).is_some_and(|z| r.contains(z))).map(|x| x.0).collect();
                idx.extend(old); idx.sort(); idx.dedup();
                self.view.verts = Verts { prop, idx, free: false };
            }
        }
    }
    pub fn verts_overlay(&self, pt: &egui::Painter, p: &Project, c: &Comp, to: &dyn Fn([f64; 2]) -> Pos2) {
        let Some(a) = self.act(p, c) else { return };
        let col = c.layer(a.layer).map_or(MINT, |l| mask_color(l, a.prop));
        for i in self.picked_verts(a.prop) { if let Some(o) = a.path.pts.get(i).and_then(|k| a.at(k.p, to)) { pt.rect_filled(Rect::from_center_size(o, vec2(8., 8.)), 0., col); } }
        // Titik awal diberi lingkaran supaya morf antar-path bisa diatur.
        if let Some(o) = a.path.pts.first().and_then(|k| a.at(k.p, to)) { pt.circle_stroke(o, 8., Stroke::new(1f32, col)); }
        if let Some((b, _)) = self.free_box(&a) {
            let k = [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].map(|q| a.at(q, to).unwrap_or(pos2(0., 0.)));
            for i in 0..4 { pt.line_segment([k[i], k[(i + 1) % 4]], Stroke::new(1f32, TEXT)); for o in [k[i], k[i] + (k[(i + 1) % 4] - k[i]) / 2.] { pt.rect(Rect::from_center_size(o, vec2(8., 8.)), 0., BG, Stroke::new(1.5f32, TEXT)); } }
        }
    }
    /// Hapus titik terpilih. `false` bila tidak ada titik terpilih.
    pub fn verts_delete(&mut self) -> bool {
        let p = self.proj.clone();
        let Some(a) = self.comp.and_then(|i| p.comp(i)).and_then(|c| self.act(&p, c)) else { return false };
        let idx = self.picked_verts(a.prop);
        let n = a.path.pts.len();
        if idx.is_empty() || n < idx.len() + 2 { return false }
        self.path_all("Delete Vertices", (a.layer, a.prop), Some((0..n).filter(|k| !idx.contains(k)).map(|k| k as f64).collect()), |b| { po::remove(b, &idx); });
        self.view.verts = Verts { prop: a.prop, ..Default::default() };
        true
    }
    pub fn verts_nudge(&mut self, mv: [f64; 2]) -> bool {
        let p = self.proj.clone();
        let Some(a) = self.comp.and_then(|i| p.comp(i)).and_then(|c| self.act(&p, c)) else { return false };
        let idx = self.picked_verts(a.prop);
        if idx.is_empty() { return false }
        self.edit_prop("Move Vertices", true, a.layer, a.prop, |pr, lt| if let Value::Path(mut b) = pr.at(lt) { po::transform(&mut b, &idx, [0.; 2], [1.; 2], 0., mv); pr.set(lt, Value::Path(b)) });
        true
    }
    pub fn path_cmd(&mut self, c: Cmd) {
        let p = self.proj.clone();
        if c == Cmd::LockMasks || c == Cmd::UnlockMasks || c == Cmd::MaskLock {
            let (ids, g) = (self.sel.clone(), self.group);
            self.edit_layers("Lock Mask", false, &ids, |l| if let Some(m) = l.root.child_mut("masks") { for n in &mut m.items { if let Node::Group(x) = n {
                let on = match c { Cmd::UnlockMasks => Some(false), Cmd::LockMasks => (Some(x.uid) != g).then_some(true), _ => (Some(x.uid) == g).then(|| !locked(x)) };
                if let (Some(on), Some(q)) = (on, x.prop_mut("lock")) { q.value = Value::Num(on as u8 as f64) }
            } } });
            return;
        }
        if c == Cmd::ToBezier { return self.to_bezier() }
        let Some(a) = self.comp.and_then(|i| p.comp(i)).and_then(|c| self.act(&p, c)) else { return self.err("Pilih mask atau path dulu") };
        let (k, idx) = ((a.layer, a.prop), self.picked_verts(a.prop));
        let n = a.path.pts.len();
        match c {
            Cmd::RotoBez => self.path_all("RotoBezier", k, None, po::rotobezier),
            Cmd::PathClosed => { let on = !a.path.closed; self.path_all("Closed", k, None, |b| b.closed = on) }
            Cmd::ReversePath => self.path_all("Reverse Path Direction", k, Some(std::iter::once(0.).chain((1..n).rev().map(|k| k as f64)).collect()), po::reverse),
            Cmd::ConvertVert => { let idx = if idx.is_empty() { (0..n).collect() } else { idx }; self.path_all("Convert Vertex", k, None, |b| po::convert(b, &idx)) }
            Cmd::FirstVertex => if let [i] = idx[..] { if a.path.closed { self.path_all("Set First Vertex", k, None, |b| po::set_first(b, i)); self.view.verts.idx = vec![0] } else { self.err("Hanya berlaku pada path tertutup") } } else { self.err("Pilih satu titik dulu") },
            _ => self.view.verts = Verts { prop: a.prop, idx, free: !(self.view.verts.free && self.view.verts.prop == a.prop) },
        }
    }
    /// Rectangle, Ellipse, dan Polystar terpilih menjadi Path yang titiknya bisa diubah.
    fn to_bezier(&mut self) {
        let (ids, pick, t) = (self.sel.clone(), self.group, self.time);
        let mut n = 0;
        self.edit_layers("Convert To Bezier Path", false, &ids, |l| {
            let lt = l.local(t);
            fn rec(g: &mut Group, all: bool, pick: Option<u64>, lt: f64, n: &mut usize) {
                let hit = all || pick == Some(g.uid);
                for x in &mut g.items { if let Node::Group(x) = x {
                    if x.kind == "shape.group" { rec(x, hit, pick, lt, n) }
                    else if hit || pick == Some(x.uid) {
                        let at = |k: &str| x.prop(k).map(|p| p.at(lt));
                        if let Some(b) = po::from_shape(&x.kind, &|k| at(k).map_or(0., |v| v.num()), &|k| at(k).map_or([0.; 2], |v| v.v2())) { let mut g = new_group("shape.path", [1., 1.]).with("path", Value::Path(b)); g.name = x.name.clone(); *x = g; *n += 1 }
                    }
                } }
            }
            let own = pick.is_some_and(|g| l.root.find_group(g).is_some_and(|g| g.kind.starts_with("shape.")));
            if let Some(g) = l.root.child_mut("contents") { rec(g, !own, pick, lt, &mut n) }
        });
        if n == 0 { self.err("Tidak ada Rectangle, Ellipse, atau Polystar di pilihan ini") } else { self.say(format!("{n} bentuk menjadi path")) }
    }
}
