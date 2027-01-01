//! Evaluasi properti pada waktu tertentu, matriks layer, dan kamera.
use crate::anim::Prop;
use crate::expr;
use crate::model::*;
use crate::value::Value;
use glam::{DMat4, DVec3};

/// Nilai akhir properti pada waktu komposisi `t`. Ekspresi yang gagal jatuh ke nilai keyframe.
pub fn eval_prop(p: &Project, c: &Comp, l: &Layer, prop: &Prop, t: f64) -> Value {
    if let Some(s) = &prop.split {
        return Value::V3(std::array::from_fn(|i| eval_prop(p, c, l, &s[i], t).num()));
    }
    match (&prop.expr, prop.expr_on) {
        (Some(_), true) => eval_prop_result(p, c, l, prop, t).unwrap_or_else(|_| prop.at(l.local(t))),
        _ => prop.at(l.local(t)),
    }
}
/// Sama seperti [`eval_prop`] tetapi melaporkan kesalahan ekspresi.
pub fn eval_prop_result(p: &Project, c: &Comp, l: &Layer, prop: &Prop, t: f64) -> Result<Value, String> {
    if let Some(s) = &prop.split {
        let mut v = [0.; 3];
        for i in 0..3 {
            v[i] = eval_prop_result(p, c, l, &s[i], t)?.num();
        }
        return Ok(Value::V3(v));
    }
    let base = prop.at(l.local(t));
    match (&prop.expr, prop.expr_on) {
        (Some(src), true) if !src.trim().is_empty() && !expr::plain(prop.uid) => expr::run(src, &expr::Env { proj: p, comp: c, layer: l, prop, t }, base),
        _ => Ok(base),
    }
}

/// Pembaca parameter satu grup pada waktu tertentu.
#[derive(Clone, Copy)]
pub struct Params<'a> {
    pub proj: &'a Project,
    pub comp: &'a Comp,
    pub layer: &'a Layer,
    pub group: &'a Group,
    pub t: f64,
}
impl<'a> Params<'a> {
    pub fn get(&self, k: &str) -> Value {
        // Ekspresi Source Text boleh ikut menentukan gaya hurufnya.
        if self.group.kind == "text" && k != "text" {
            if let Some(Prop { expr: Some(s), expr_on: true, .. }) = self.group.prop("text") {
                if let Some(v) = self.group.prop("text").and_then(|p| expr::text_style(s, &expr::Env { proj: self.proj, comp: self.comp, layer: self.layer, prop: p, t: self.t }, p.at(self.layer.local(self.t)))).and_then(|mut m| m.remove(k)) {
                    return crate::registry::bounded("text", k, v);
                }
            }
        }
        match self.group.prop(k) {
            Some(p) => crate::registry::bounded(&self.group.kind, k, eval_prop(self.proj, self.comp, self.layer, p, self.t)),
            None => {
                debug_assert!(false, "{} tidak punya {k}", self.group.kind);
                Value::Num(0.)
            }
        }
    }
    pub fn n(&self, k: &str) -> f64 {
        self.get(k).num()
    }
    pub fn f(&self, k: &str) -> f32 {
        self.n(k) as f32
    }
    pub fn b(&self, k: &str) -> bool {
        self.n(k) > 0.5
    }
    pub fn i(&self, k: &str) -> usize {
        self.n(k).max(0.).round() as usize
    }
    pub fn v2(&self, k: &str) -> [f64; 2] {
        self.get(k).v2()
    }
    pub fn c(&self, k: &str) -> [f32; 4] {
        self.get(k).color().map(|v| v as f32)
    }
}

fn rot(deg: [f64; 3]) -> DMat4 {
    DMat4::from_rotation_x(deg[0].to_radians()) * DMat4::from_rotation_y(deg[1].to_radians()) * DMat4::from_rotation_z(deg[2].to_radians())
}

fn look_at(from: DVec3, to: DVec3) -> DMat4 {
    let f = to - from;
    if f.length_squared() < 1e-12 {
        return DMat4::IDENTITY;
    }
    DMat4::from_rotation_y(f.x.atan2(f.z)) * DMat4::from_rotation_x(-f.y.atan2(f.x.hypot(f.z)))
}

/// Matriks lokal layer (tanpa induk).
pub fn local_matrix(p: &Project, c: &Comp, l: &Layer, t: f64) -> DMat4 {
    let g = Params { proj: p, comp: c, layer: l, group: l.transform(), t };
    let v = |k: &str| DVec3::from_array(g.get(k).v3());
    let (mut pos, mut anchor) = (v("position"), v("anchor"));
    let mut rz = g.n("rotation");
    // Auto-Orient searah lintasan: arah gerak sesaat ditambahkan ke putaran.
    let mut face = DMat4::IDENTITY;
    if l.orient == 1 && l.is_visual() {
        let at = |t: f64| DVec3::from_array(Params { t, ..g }.get("position").v3());
        let h = 0.25 / c.fps.max(1.);
        let d = at(t + h) - at(t - h);
        if d.length() > 1e-6 { if l.is_3d() { face = look_at(DVec3::ZERO, d) * DMat4::from_rotation_y(-std::f64::consts::FRAC_PI_2) } else { rz += d.y.atan2(d.x).to_degrees() } }
    } else if l.orient == 2 && l.is_3d() && l.is_visual() {
        face = look_at(pos, active_camera(p, c, t).pos) * DMat4::from_rotation_y(std::f64::consts::PI);
    }
    if !l.is_3d() {
        pos.z = 0.;
        anchor.z = 0.;
        let s = v("scale") / 100.;
        return DMat4::from_translation(pos) * DMat4::from_rotation_z(rz.to_radians()) * DMat4::from_scale(DVec3::new(s.x, s.y, 1.)) * DMat4::from_translation(-anchor);
    }
    let r = rot(g.get("orientation").v3()) * rot([g.n("rotation_x"), g.n("rotation_y"), rz]);
    match l.kind {
        LayerKind::Camera | LayerKind::Light => {
            let kind = if l.kind == LayerKind::Camera { "camera" } else { "light" };
            let o = l.root.child(kind).map(|g| Params { proj: p, comp: c, layer: l, group: g, t });
            let look = match o {
                Some(o) if kind == "light" || o.b("two_node") => look_at(pos, DVec3::from_array(o.get("target").v3())),
                _ => DMat4::IDENTITY,
            };
            DMat4::from_translation(pos) * look * r
        }
        _ => DMat4::from_translation(pos) * face * r * DMat4::from_scale(v("scale") / 100.) * DMat4::from_translation(-anchor),
    }
}

/// Matriks layer → ruang komposisi, termasuk rantai induk.
pub fn layer_matrix(p: &Project, c: &Comp, l: &Layer, t: f64) -> DMat4 {
    let mut m = local_matrix(p, c, l, t);
    let mut cur = l.parent;
    // Batas kedalaman melindungi dari siklus pada berkas yang rusak.
    for _ in 0..64 {
        let Some(par) = cur.and_then(|i| c.layer(i)) else { break };
        m = local_matrix(p, c, par, t) * m;
        cur = par.parent;
    }
    m
}

#[derive(Clone, Copy, Debug)]
pub struct CameraView {
    pub view: DMat4,
    pub zoom: f64,
    pub center: [f64; 2],
    pub pos: DVec3,
    /// (jarak fokus, bukaan) bila depth of field aktif.
    pub dof: Option<(f64, f64)>,
    /// Bentuk bukaan: (jumlah sisi, putaran, kebulatan, aspek, rumbai, gain, ambang, saturasi). Kosong = kabur halus.
    pub iris: Option<[f32; 8]>,
}
impl CameraView {
    /// Titik dunia → piksel komposisi; `None` bila di belakang kamera.
    pub fn project(&self, w: DVec3) -> Option<[f64; 2]> {
        let v = self.view.transform_point3(w);
        (v.z > 1e-3).then(|| [self.center[0] + self.zoom * v.x / v.z, self.center[1] + self.zoom * v.y / v.z])
    }
}
pub fn default_zoom(c: &Comp) -> f64 {
    c.w as f64 * 50. / 36.
}
/// Kamera aktif: layer kamera teratas yang menyala, atau kamera bawaan 50 mm.
pub fn camera_view(p: &Project, c: &Comp, t: f64) -> CameraView {
    if let Some(e) = &c.eye {
        let pos = DVec3::from_array(e.pos);
        let [r, d, f] = e.axes.map(DVec3::from_array);
        let rot = DMat4::from_cols(r.extend(0.), d.extend(0.), f.extend(0.), glam::DVec4::W);
        return CameraView { view: rot.transpose() * DMat4::from_translation(-pos), zoom: e.zoom, center: [c.w as f64 / 2., c.h as f64 / 2.], pos, dof: None, iris: None };
    }
    active_camera(p, c, t)
}
/// Kamera komposisi, tanpa memedulikan tampilan pratinjau.
pub fn active_camera(p: &Project, c: &Comp, t: f64) -> CameraView {
    let center = [c.w as f64 / 2., c.h as f64 / 2.];
    if let Some(l) = c.layers.iter().find(|l| l.kind == LayerKind::Camera && l.visible && l.active(t)) {
        let m = layer_matrix(p, c, l, t);
        // Buang skala dari induk supaya view tetap kaku.
        let (_, q, pos) = m.to_scale_rotation_translation();
        let view = DMat4::from_rotation_translation(q, pos).inverse();
        if let Some(g) = l.root.child("camera") {
            let g = Params { proj: p, comp: c, layer: l, group: g, t };
            let dof = g.b("dof").then(|| (g.n("focus"), g.n("aperture") * g.n("blur_level") / 100.));
            // Fast Rectangle memakai empat sisi; sisanya mengikuti nama segi banyaknya.
            let iris = (g.i("iris") > 0).then(|| [[0., 4., 3., 4., 5., 6., 7., 8., 9., 10.][g.i("iris").min(9)], g.f("iris_rot"), g.f("iris_round") / 100., g.f("iris_aspect"), g.f("iris_fringe") / 100., g.f("hl_gain") / 100., g.f("hl_th") / 255., g.f("hl_sat") / 100.]);
            return CameraView { view, zoom: g.n("zoom").max(1.), center, pos, dof, iris };
        }
    }
    let z = default_zoom(c);
    let pos = DVec3::new(center[0], center[1], -z);
    CameraView { view: DMat4::from_translation(-pos), zoom: z, center, pos, dof: None, iris: None }
}

/// Titik lokal layer → piksel komposisi.
pub fn layer_to_comp(p: &Project, c: &Comp, l: &Layer, t: f64, pt: [f64; 3]) -> Option<[f64; 2]> {
    let w = layer_matrix(p, c, l, t).transform_point3(DVec3::from_array(pt));
    if l.is_3d() { camera_view(p, c, t).project(w) } else { Some([w.x, w.y]) }
}
