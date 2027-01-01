//! Ruang 3D bersama: urutan kedalaman, layer yang saling memotong, bayangan, dan model.
use crate::buf::{self, mix, mul, over, Buf, Px};
use crate::mesh::{self, Model, Posed, Surf, Texture};
use crate::{Light, Plan, Renderer, Scene, Step};
use bm_core::eval::{camera_view, layer_matrix, CameraView, Params};
use bm_core::{Blend, Comp, Footage, FootageKind, Group, Layer, LayerKind};
use glam::{DMat4, DVec3, Mat3, Vec2, Vec3};
use rayon::prelude::*;
use std::sync::Arc;

/// Layer yang menghalangi cahaya.
pub(crate) struct Caster {
    id: u64,
    pub inv: DMat4,
    /// Piksel layer per satuan dunia.
    pub k: f64,
    pub opacity: f32,
    trans: f32,
    pub kind: Shape,
}
pub(crate) enum Shape {
    Plane(Vec<Arc<Buf>>),
    Mesh(Arc<Posed>),
}
pub(crate) struct Casters(pub Vec<Caster>);
impl Casters {
    /// Bagian cahaya (per warna) yang sampai ke titik `p` milik layer `me`.
    pub fn visible(&self, l: &Light, p: DVec3, n: DVec3, me: u64) -> [f32; 3] {
        let Some((dark, soft)) = l.shadow else { return [1.; 3] };
        let to = if l.kind == 3 { -l.dir * 1e5 } else { l.pos - p };
        let mut v = [1f32; 3];
        for c in &self.0 {
            let (o, d) = (c.inv.transform_point3(p), c.inv.transform_vector3(to));
            let (a, col) = match &c.kind {
                Shape::Plane(m) => {
                    if c.id == me || d.z.abs() < 1e-9 {
                        continue;
                    }
                    let s = -o.z / d.z;
                    if !(1e-4..0.9999).contains(&s) {
                        continue;
                    }
                    let q = o + d * s;
                    // Jejak piringan cahaya pada bidang penghalang.
                    let r = soft as f64 * s * c.k;
                    let b = &m[0];
                    let px = r * b.scale as f64;
                    let get = |x: f64, y: f64| {
                        let lv = (px * 0.7).max(1.).log2();
                        let (i, f) = ((lv as usize).min(m.len() - 1), lv.fract() as f32);
                        let at = |i: usize| { let b = &m[i.min(m.len() - 1)]; let k = b.scale as f64; b.sample((x * k - b.ox as f64) as f32, (y * k - b.oy as f64) as f32) };
                        if px <= 1.5 { at(0) } else { mix(at(i), at(i + 1), f) }
                    };
                    let q = if px <= 1.5 { get(q.x, q.y) } else {
                        let h = r * 0.45;
                        [(h, h), (-h, h), (h, -h), (-h, -h)].iter().fold([0f32; 4], |a, (x, y)| { let g = get(q.x + x, q.y + y); std::array::from_fn(|i| a[i] + g[i] * 0.25) })
                    };
                    (q[3], buf::unmul(q))
                }
                Shape::Mesh(m) => {
                    // Titik awal digeser sepanjang normal supaya permukaan tidak membayangi dirinya.
                    let nl = c.inv.transform_vector3(n).normalize_or_zero();
                    let o = (o + nl * if nl.dot(d) >= 0. { 0.6 } else { -0.6 }).as_vec3();
                    let hits = |d: Vec3| m.bvh.hit(&m.tris, o, d, 1e-5, 1.);
                    let a = if soft <= 0. { hits(d.as_vec3()) as u32 as f32 } else {
                        let (u, w) = d.any_orthonormal_pair_safe();
                        let r = soft as f64 * c.k;
                        let rot = bm_core::noise::rnd(7, (p.x * 13.).to_bits() ^ (p.y * 17.).to_bits().rotate_left(21) ^ (p.z * 11.).to_bits().rotate_left(42)) * std::f64::consts::TAU;
                        const N: usize = 16;
                        let one = |i: usize| {
                            let (q, a) = (((i as f64 + 0.5) / N as f64).sqrt() * r, i as f64 * 2.399_963 + rot);
                            hits((d + u * (q * a.cos()) + w * (q * a.sin())).as_vec3()) as usize
                        };
                        // Empat sinar terluar yang sepakat berarti terang atau gelap penuh.
                        let edge: usize = (N - 4..N).map(one).sum();
                        if edge == 0 || edge == 4 { (edge / 4) as f32 } else { (edge + (0..N - 4).map(one).sum::<usize>()) as f32 / N as f32 }
                    };
                    (a, [0., 0., 0., 1.])
                }
            };
            let a = a * c.opacity * dark;
            if a > 0. {
                for i in 0..3 { v[i] *= 1. - a * (1. - c.trans * col[i]) }
            }
        }
        v
    }
}
trait Ortho {
    fn any_orthonormal_pair_safe(&self) -> (DVec3, DVec3);
}
impl Ortho for DVec3 {
    fn any_orthonormal_pair_safe(&self) -> (DVec3, DVec3) {
        let n = self.normalize_or_zero();
        if n == DVec3::ZERO { (DVec3::X, DVec3::Y) } else { n.any_orthonormal_pair() }
    }
}

/// Deretan layer yang digambar bersama.
pub(crate) struct Run<'c> {
    pub layers: Vec<&'c Layer>,
    /// Butuh urutan per piksel: ada model atau layer yang saling memotong.
    pub deep: bool,
}
enum Depth {
    Plane { inv: glam::DMat3, front: DVec3 },
    Map(Vec<f32>),
}
struct Frag {
    b: Buf,
    z: Depth,
    mode: Blend,
    op: f32,
    seed: u64,
}
impl Frag {
    fn depth(&self, x: usize, y: usize, dx: f64, dy: f64) -> f32 {
        match &self.z {
            Depth::Plane { inv, front } => {
                let v = *inv * DVec3::new(x as f64 + 0.5 + dx, y as f64 + 0.5 + dy, 1.);
                if v.z.abs() < 1e-12 { return f32::MAX }
                front.dot(DVec3::new(v.x / v.z, v.y / v.z, 1.)) as f32
            }
            Depth::Map(m) => {
                let (i, j) = (x as i32 - self.b.ox, y as i32 - self.b.oy);
                m[j as usize * self.b.w + i as usize]
            }
        }
    }
}

pub fn is_model(f: &Footage) -> bool {
    f.kind == FootageKind::Model
}

/// Berkas ke berapa dalam urutan bernomor (`nama_0001.obj`) pada waktu `t`.
fn sequence(p: &Params, t: f64) -> String {
    static LEN: std::sync::Mutex<Vec<(String, u64)>> = std::sync::Mutex::new(vec![]);
    let f = p.get("file").text().to_string();
    let Some((stem, ext)) = f.rsplit_once('.') else { return f };
    let d = stem.len() - stem.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if d == 0 || d > 9 { return f }
    let (head, num) = stem.split_at(stem.len() - d);
    let first: u64 = num.parse().unwrap_or(0);
    let name = |i: u64| format!("{head}{:0d$}.{ext}", first + i);
    // Banyaknya berkas dihitung sekali per urutan.
    let mut m = LEN.lock().unwrap();
    let n = m.iter().find(|x| x.0 == f).map(|x| x.1).unwrap_or_else(|| { let n = (1..100_000).find(|i| !std::path::Path::new(&name(*i)).is_file()).unwrap_or(1); if m.len() > 32 { m.clear() } m.push((f.clone(), n)); n });
    let i = (t.max(0.) * p.n("seq_fps") + 1e-6).floor() as u64;
    name(if p.b("seq_loop") { i % n } else { i.min(n - 1) })
}
impl<'r> Renderer<'r> {
    /// Titik acak merata di permukaan layer 3D, untuk pemancar partikel: letak dunia, normal, warna bahan.
    pub(crate) fn skin(&self, c: &Comp, l: &Layer, t: f64, s: f32, depth: u32, seed: u64) -> Option<Vec<(glam::Vec3, glam::Vec3, [f32; 3])>> {
        if depth > 6 { return None }
        let m = self.model_of(c, l, t, s, depth + 1)?;
        let pose = self.posed(c, l, &m, t);
        let mx = layer_matrix(self.proj, c, l, t);
        let nm = glam::DMat3::from_mat4(mx).inverse().transpose();
        let mut sum = 0f64;
        let acc: Vec<f64> = pose.tris.iter().map(|t| { sum += (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length() as f64; sum }).collect();
        if sum <= 0. { return None }
        use bm_core::noise::rnd;
        Some((0..20_000u64).map(|i| {
            let id = bm_core::noise::hash(seed ^ (i + 1) * 0x9E37_79B9);
            let q = &pose.tris[acc.partition_point(|a| *a < rnd(id, 1) * sum).min(acc.len() - 1)];
            let (a, b) = ((rnd(id, 2) as f32).sqrt(), rnd(id, 3) as f32);
            let w = [1. - a, a * (1. - b), a * b];
            let p = q.p[0] * w[0] + q.p[1] * w[1] + q.p[2] * w[2];
            let n = q.n[0] * w[0] + q.n[1] * w[1] + q.n[2] * w[2];
            let k = m.mats[q.mat as usize].color;
            (mx.transform_point3(p.as_dvec3()).as_vec3(), (nm * n.as_dvec3()).normalize_or_zero().as_vec3(), [k.x, k.y, k.z].map(mesh::srgb))
        }).collect())
    }
    /// Apakah layer ini digambar sebagai benda 3D, bukan bidang datar.
    pub(crate) fn solid3(&self, c: &Comp, l: &Layer, t: f64) -> bool {
        match l.kind {
            LayerKind::Item(i) => self.proj.footage(i).is_some_and(is_model),
            LayerKind::Mesh => true,
            LayerKind::Text | LayerKind::Shape => l.three_d && l.root.child("geometry").is_some_and(|g| self.params(c, l, g, t).f("depth") > 0.05),
            _ => false,
        }
    }
    pub(crate) fn model_of(&self, c: &Comp, l: &Layer, t: f64, s: f32, depth: u32) -> Option<Arc<Model>> {
        if !self.solid3(c, l, t) {
            return None;
        }
        match l.kind {
            LayerKind::Item(i) => self.media.model(self.proj.footage(i)?),
            LayerKind::Mesh => {
                let g = l.root.child("mesh")?;
                if g.groups().any(|g| g.kind == "obj.model") { return self.scene_model(c, l, g, t, s, depth) }
                let p = self.params(c, l, g, t);
                let tex = c.layer(p.n("texture") as u64).filter(|x| x.id != l.id).and_then(|x| self.layer_content(c, x, t, s.clamp(0.25, 1.), depth + 1, None));
                self.made(c, l, &["mesh"], t, tex.clone(), || crate::geo::shape(&p, tex.as_deref()))
            }
            _ => {
                let front = self.layer_content(c, l, t, s.clamp(0.25, 2.), depth, None)?;
                let g = |k: &str| l.root.child(k).map(|g| self.params(c, l, g, t));
                self.made(c, l, &["geometry", "text", "animators", "contents", "masks"], t, Some(front.clone()), || {
                    let d = if l.kind == LayerKind::Text { crate::text::draws(&g("text")?, l.root.child("animators"))? } else { crate::vector::shape_draws(&g("contents")?) };
                    crate::geo::extrude(&d, &g("geometry")?, &front)
                })
            }
        }
    }
    /// Adegan 3D: banyak objek dalam lima grup, tiap grup bisa digandakan dan digerakkan sendiri.
    fn scene_model(&self, c: &Comp, l: &Layer, g: &Group, t: f64, s: f32, depth: u32) -> Option<Arc<Model>> {
        let refer = |p: &Params, k: &str| c.layer(p.n(k) as u64).filter(|x| x.id != l.id);
        let objs: Vec<Params> = g.groups().filter(|o| o.enabled && o.kind == "obj.model").map(|o| self.params(c, l, o, t)).collect();
        // Kunci memuat isi layer yang dirujuk, jadi teks atau tekstur yang berubah ikut membangun ulang.
        let mut h = crate::Hasher(l.id);
        let mut known = self.hash_group(c, l, g, t, &mut h).is_some();
        for p in &objs {
            for k in ["layer", "texture", "bump"] { if let Some(x) = refer(p, k) { match self.fingerprint(c, x, t, 1., x.effects().count()) { Some(v) => h.u(v), None => known = false } } }
        }
        for p in objs.iter().filter(|p| p.i("source") == 1 && p.b("seq")) { h.s(&sequence(p, l.local(t))) }
        if known { if let Some(m) = self.cache.made.lock().unwrap().iter().find(|m| m.0 == h.0 && m.1.is_none()) { return m.2.clone() } }
        let m = self.build_scene(c, l, g, &objs, t, s, depth).map(Arc::new);
        if known {
            let mut v = self.cache.made.lock().unwrap();
            if v.len() >= 16 { v.remove(0); }
            v.push((h.0, None, m.clone()));
        }
        m
    }
    fn build_scene(&self, c: &Comp, l: &Layer, g: &Group, objs: &[Params], t: f64, s: f32, depth: u32) -> Option<Model> {
        use glam::{EulerRot, Mat3, Quat, Vec3};
        let look = |id: f64| c.layer(id as u64).filter(|x| x.id != l.id).and_then(|x| self.layer_content(c, x, t, s.clamp(0.25, 1.), depth + 1, None));
        let v3 = |p: &Params, k: &str| Vec3::from(p.get(k).v3().map(|v| v as f32));
        let turn = |p: &Params| Quat::from_mat3(&Mat3::from_euler(EulerRot::ZYX, p.f("rotation_z").to_radians(), p.f("rotation_y").to_radians(), p.f("rotation_x").to_radians()));
        let mid = { let p = self.params(c, l, g, t); let z = v3(&p, "size"); Vec3::new(z.x / 2., z.y / 2., 0.) };
        // Letak semua salinan tiap grup.
        let mut place: Vec<Vec<glam::Affine3A>> = vec![vec![glam::Affine3A::from_translation(mid)]; 5];
        for q in g.groups().filter(|o| o.enabled && o.kind == "obj.group") {
            let p = self.params(c, l, q, t);
            let k = (p.f("size") / 100.).max(1e-4);
            let w = glam::Affine3A::from_scale_rotation_translation(Vec3::splat(k), turn(&p), mid + v3(&p, "position"));
            let v = if p.b("array") { crate::geo::places(&p, Vec3::ZERO) } else { vec![glam::Affine3A::IDENTITY] };
            place[p.i("group").min(4)] = v.into_iter().map(|a| w * a).collect();
        }
        let mut out = Model { raw: true, ..Default::default() };
        let mut tris = 0;
        for p in objs {
            let tex = look(p.n("texture"));
            let (m, own) = match p.i("source") {
                1 => { let f = p.get("file"); if f.text().is_empty() { continue } let path = if p.b("seq") { sequence(p, l.local(t)) } else { f.text().into() }; let f = Footage { path, kind: FootageKind::Model, w: 1, h: 1, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }; let Some(m) = self.media.model(&f) else { continue }; (m, p.b("own")) }
                2 => {
                    let Some(x) = c.layer(p.n("layer") as u64).filter(|x| x.id != l.id && matches!(x.kind, LayerKind::Text | LayerKind::Shape)) else { continue };
                    let mut q = bm_core::new_group("geometry", [1.; 2]);
                    for k in ["depth", "bevel", "bevel_size", "metal", "rough"] { if let Some(o) = q.prop_mut(k) { o.value = p.get(k) } }
                    let Some(front) = self.layer_content(c, x, t, s.clamp(0.25, 2.), depth + 1, None) else { continue };
                    let gr = |k: &str| x.root.child(k).map(|g| self.params(c, x, g, t));
                    let d = if x.kind == LayerKind::Text { gr("text").and_then(|g| crate::text::draws(&g, x.root.child("animators"))) } else { gr("contents").map(|g| crate::vector::shape_draws(&g)) };
                    let Some(m) = d.and_then(|d| crate::geo::extrude(&d, &Params { group: &q, ..*p }, &front)) else { continue };
                    (Arc::new(m), p.b("own"))
                }
                _ => { let Some(m) = crate::geo::shape(p, None) else { continue }; (Arc::new(m), true) }
            };
            let pose = m.pose(self.source_time(c, l, t));
            if pose.tris.is_empty() { continue }
            let (a, b) = pose.bounds();
            let k = (p.f("scale") / 100.).max(1e-4);
            let at = glam::Affine3A::from_scale_rotation_translation(Vec3::splat(k), turn(p), v3(p, "position")) * glam::Affine3A::from_translation(-(a + b) / 2.);
            let nm = Mat3::from_quat(turn(p));
            // Bahan: milik model itu sendiri, atau satu bahan dari panel.
            let (m0, t0) = (out.mats.len(), out.texs.len());
            let uv = 100. / p.f("uv").max(1.);
            if own {
                let mut q = crate::geo::material(p);
                if let Some(x) = &tex { q.tex[0] = Some(out.texs.len()); q.color = glam::Vec4::new(1., 1., 1., q.color.w); out.texs.push(Arc::new(crate::geo::texture(x, true))); if q.alpha == 0 && x.px.iter().any(|q| q[3] < 0.99) { q.alpha = 1 } }
                if let Some(x) = look(p.n("bump")) { q.tex[2] = Some(out.texs.len()); out.texs.push(Arc::new(crate::geo::bumps(&x, p.f("bump_amt") / 100.))) }
                out.mats.push(q);
            } else {
                out.mats.extend(m.mats.iter().map(|q| { let mut q = q.clone(); q.tex = q.tex.map(|i| i.map(|i| i + t0)); q }));
                out.texs.extend(m.texs.iter().cloned());
            }
            let copies = &place[p.i("group").min(4)];
            tris += pose.tris.len() * copies.len();
            if tris > 4_000_000 { break }
            let mut prims: Vec<(u32, mesh::Prim)> = vec![];
            for q in &pose.tris {
                let i = if own { 0 } else { q.mat };
                let j = prims.iter().position(|x| x.0 == i).unwrap_or_else(|| { prims.push((i, mesh::Prim { verts: vec![], tris: vec![], mat: m0 + i as usize })); prims.len() - 1 });
                let r = &mut prims[j].1;
                let o = r.verts.len() as u32;
                for e in 0..3 { r.verts.push(mesh::Vert { p: at.transform_point3(q.p[e]), n: nm * q.n[e], uv: q.uv[e] * uv, joints: [0; 4], weights: [0.; 4] }) }
                r.tris.push([o, o + 1, o + 2]);
            }
            let first = out.prims.len();
            out.prims.extend(prims.into_iter().map(|p| p.1));
            for w in copies {
                let (sc, r, tr) = w.to_scale_rotation_translation();
                out.nodes.push(mesh::NodeT { parent: None, t: tr, r, s: sc, prims: (first..out.prims.len()).collect(), skin: None });
            }
        }
        out.finish().ok()
    }
    /// Geometri buatan disimpan selama parameter dan gambarnya tidak berubah.
    fn made(&self, c: &Comp, l: &Layer, groups: &[&str], t: f64, tex: Option<Arc<Buf>>, f: impl FnOnce() -> Option<Model>) -> Option<Arc<Model>> {
        let mut h = crate::Hasher(l.id);
        let ok = l.root.groups().filter(|g| groups.contains(&g.kind.as_str())).all(|g| self.hash_group(c, l, g, t, &mut h).is_some());
        if !ok {
            return f().map(Arc::new);
        }
        let same = |a: &Option<Arc<Buf>>| match (a, &tex) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false };
        if let Some(m) = self.cache.made.lock().unwrap().iter().find(|m| m.0 == h.0 && same(&m.1)) {
            return m.2.clone();
        }
        let m = f().map(Arc::new);
        let mut v = self.cache.made.lock().unwrap();
        if v.len() >= 16 {
            v.remove(0);
        }
        v.push((h.0, tex, m.clone()));
        m
    }
    /// Efek 3D aktif pada layer, menurut jenisnya.
    fn fx3d<'a>(&'a self, c: &'a Comp, l: &'a Layer, kind: &'static str, t: f64) -> impl Iterator<Item = bm_core::eval::Params<'a>> + 'a {
        l.effects().filter(move |e| l.fx_on && e.enabled && e.kind == kind).map(move |e| self.params(c, l, e, t))
    }
    fn environ(&self, c: &Comp, l: &Layer, t: f64, s: f32) -> Option<mesh::Env> {
        let p = self.fx3d(c, l, "fx.environ", t).last()?;
        let (rot, k, blur) = (p.f("rotate") / 360., p.f("intensity") / 100., p.f("blur") / 100.);
        let map = p.n("map") as usize;
        let Some(x) = c.layer(p.n("layer") as u64).filter(|x| x.id != l.id && map == 0) else { return Some(mesh::Env::preset(map, rot, k, blur)) };
        let b = self.layer_content(c, x, t, s.clamp(0.25, 1.), 1, None)?;
        Some(mesh::Env::new(&b, rot, k, blur))
    }
    /// Pose model setelah 3D Deform dan 3D Replicator.
    fn posed(&self, c: &Comp, l: &Layer, m: &Arc<Model>, t: f64) -> Arc<Posed> {
        let mut o = self.cache.pose(m, self.source_time(c, l, t));
        for g in l.effects().filter(|e| l.fx_on && e.enabled && matches!(e.kind.as_str(), "fx.deform" | "fx.replicate" | "fx.part")) {
            let mut h = crate::Hasher(l.id);
            let known = self.hash_group(c, l, g, t, &mut h).is_some();
            if known {
                if let Some(q) = self.cache.copies.lock().unwrap().iter().find(|q| q.0 == h.0 && Arc::ptr_eq(&q.1, &o)) {
                    o = q.2.clone();
                    continue;
                }
            }
            let p = self.params(c, l, g, t);
            let r = Arc::new(match g.kind.as_str() { "fx.deform" => crate::geo::deform(&o, &p), "fx.part" => crate::geo::part(&o, &p), _ => crate::geo::replicate(&o, &p) });
            if known {
                let mut v = self.cache.copies.lock().unwrap();
                if v.len() >= 8 { v.remove(0); }
                v.push((h.0, o, r.clone()));
            }
            o = r;
        }
        o
    }
    pub(crate) fn casters(&self, c: &Comp, t: f64, s: f32, lights: &[Light], depth: u32) -> Option<Casters> {
        if !lights.iter().any(|l| l.shadow.is_some()) {
            return None;
        }
        let solo = c.layers.iter().any(|l| l.solo);
        let v: Vec<Caster> = c.layers.iter().filter(|l| l.three_d && !l.adjustment && l.is_visual() && l.active(t) && !(l.guide && (depth > 0 || !self.guides)) && if solo { l.solo } else { l.visible }).filter_map(|l| {
            let p = self.params(c, l, l.root.child("material")?, t);
            if p.i("cast") == 0 {
                return None;
            }
            let m = layer_matrix(self.proj, c, l, t);
            let k = 1. / m.transform_vector3(DVec3::X).length().max(1e-9);
            let kind = if let Some(m) = self.model_of(c, l, t, s, depth) {
                Shape::Mesh(self.posed(c, l, &m, t))
            } else {
                let mut b = self.layer_content(c, l, t, s.min(1.), depth, None)?;
                let soft = lights.iter().filter_map(|l| l.shadow).map(|s| s.1).fold(0f32, f32::max);
                if soft > 0. {
                    // Ruang di sekeliling isi supaya tepi bayangan bisa memudar.
                    b = self.cache.padded(&b, ((soft as f64 * k) as f32 * b.scale).clamp(2., b.w.max(b.h) as f32) as usize);
                }
                let mut mips = vec![b];
                while soft > 0. && mips[mips.len() - 1].w.min(mips[mips.len() - 1].h) > 4 { mips.push(self.cache.half(&mips[mips.len() - 1])) }
                Shape::Plane(mips)
            };
            Some(Caster { id: l.id, inv: m.inverse(), k, opacity: self.params(c, l, l.transform(), t).f("opacity") / 100., trans: p.f("transmit") / 100., kind })
        }).filter(|c| c.inv.is_finite()).collect();
        (!v.is_empty()).then_some(Casters(v))
    }
    /// Kotak isi layer di dunia, searah jarum jam.
    fn quad(&self, c: &Comp, l: &Layer, t: f64, s: f32, depth: u32) -> Option<[DVec3; 4]> {
        let m = layer_matrix(self.proj, c, l, t);
        let b = if matches!(l.kind, LayerKind::Shape | LayerKind::Text) {
            let b = self.layer_content(c, l, t, s, depth, None)?;
            let k = b.scale as f64;
            [b.ox as f64 / k, b.oy as f64 / k, (b.ox + b.w as i32) as f64 / k, (b.oy + b.h as i32) as f64 / k]
        } else {
            let z = self.proj.layer_size(c, l);
            [0., 0., z[0], z[1]]
        };
        Some([[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].map(|q| m.transform_point3(DVec3::new(q[0], q[1], 0.))))
    }
    /// Urutkan layer 3D dari belakang. `None` bila ada yang saling memotong atau berputar melingkar.
    fn painter<'c>(&self, c: &Comp, v: &[&'c Layer], t: f64, s: f32, eye: DVec3, depth: u32) -> Option<Vec<&'c Layer>> {
        let q: Vec<Option<([DVec3; 4], DVec3)>> = v.iter().map(|l| self.quad(c, l, t, s, depth).map(|q| (q, (q[1] - q[0]).cross(q[3] - q[0]).normalize_or_zero()))).collect();
        const E: f64 = 0.02;
        // -1: a di belakang b, 1: a di depan b, 0: sebidang atau tidak terlihat.
        let cmp = |a: usize, b: usize| -> Option<i32> {
            let (Some((qa, na)), Some((qb, nb))) = (&q[a], &q[b]) else { return Some(0) };
            let side = |q: &[DVec3; 4], o: DVec3, n: DVec3| { let e = (eye - o).dot(n); let e = if e < 0. { -1. } else { 1. }; let d = q.map(|p| (p - o).dot(n) * e); (d.iter().all(|d| *d <= E), d.iter().all(|d| *d >= -E)) };
            match side(qa, qb[0], *nb) { (true, true) => return Some(0), (true, _) => return Some(-1), (_, true) => return Some(1), _ => {} }
            match side(qb, qa[0], *na) { (true, true) => Some(0), (true, _) => Some(1), (_, true) => Some(-1), _ => None }
        };
        let mut left: Vec<usize> = (0..v.len()).collect();
        let mut out = vec![];
        while !left.is_empty() {
            let mut pick = None;
            for (k, a) in left.iter().enumerate() {
                let mut ok = true;
                for b in left.iter().filter(|b| *b != a) {
                    if cmp(*a, *b)? > 0 { ok = false; break }
                }
                if ok { pick = Some(k); break }
            }
            out.push(v[left.remove(pick?)]);
        }
        Some(out)
    }
    /// Urutan gambar dari belakang ke depan.
    pub(crate) fn order<'c>(&self, c: &'c Comp, t: f64, s: f32, sc: &Scene, depth: u32) -> Vec<Run<'c>> {
        let solo = c.layers.iter().any(|l| l.solo);
        let v: Vec<&Layer> = c.layers.iter().rev().filter(|l| l.is_visual() && l.active(t) && !(l.guide && (depth > 0 || !self.guides)) && if solo { l.solo } else { l.visible } && (c.eye.is_none() || l.three_d && !l.adjustment || l.collapse)).collect();
        v.chunk_by(|a, b| [a, b].iter().all(|l| l.three_d && !l.adjustment)).map(|r| {
            if !r[0].three_d || r[0].adjustment {
                return Run { layers: r.to_vec(), deep: false };
            }
            // Layer yang hanya menjatuhkan bayangan tidak ikut digambar.
            let r: Vec<&Layer> = r.iter().copied().filter(|l| l.root.child("material").is_none_or(|g| self.params(c, l, g, t).i("cast") != 2)).collect();
            if r.iter().any(|l| self.solid3(c, l, t)) {
                return Run { layers: r, deep: true };
            }
            if r.len() < 2 {
                return Run { layers: r, deep: false };
            }
            match self.painter(c, &r, t, s, sc.cam.pos, depth) {
                Some(layers) => Run { layers, deep: false },
                None => Run { layers: r, deep: true },
            }
        }).collect()
    }

    /// Gambar deretan layer dengan urutan kedalaman per piksel.
    pub(crate) fn space(&self, cv: &mut Buf, c: &Comp, r: &[&Layer], t: f64, sc: &Scene, depth: u32) {
        let size = (cv.w, cv.h);
        let mut v: Vec<Frag> = vec![];
        for l in r {
            let op = self.params(c, l, l.transform(), t).f("opacity") / 100.;
            if op <= 0. {
                continue;
            }
            let (mut b, z) = if let Some(m) = self.model_of(c, l, t, cv.scale, depth) {
                let Some((b, z)) = self.model_layer(c, l, &m, t, cv.scale, sc, size) else { continue };
                (b, Depth::Map(z))
            } else {
                let Some(p): Option<Plan<Arc<Buf>>> = self.plan(c, l, t, cv.scale, sc, size, |k| self.layer_content(c, l, t, k, depth, None)) else { continue };
                let s: &Step = &p.steps[p.steps.len() / 2];
                (p.raster(), Depth::Plane { inv: s.inv, front: s.front })
            };
            if let Some(m) = l.matte {
                self.matte(&mut b, c, m, t, cv.scale, sc, depth, size);
            }
            v.push(Frag { b, z, mode: l.blend, op, seed: l.id });
        }
        if v.is_empty() {
            return;
        }
        cv.map(|x, y, d| {
            let mut hit: [(f32, u16); 24] = [(0., 0); 24];
            let mut n = 0;
            for (i, f) in v.iter().enumerate() {
                let q = f.b.get(x as i32 - f.b.ox, y as i32 - f.b.oy);
                if (q[3] > 0. || q[0] > 0.) && n < hit.len() {
                    hit[n] = (f.depth(x, y, 0., 0.), i as u16);
                    n += 1;
                }
            }
            if n == 0 {
                return d;
            }
            let paint = |h: &mut [(f32, u16)]| {
                // Sebidang: susunan timeline yang menentukan.
                h.sort_by(|a, b| if (a.0 - b.0).abs() <= 1e-3 * a.0.abs().max(1.) * 0.02 { a.1.cmp(&b.1) } else { b.0.total_cmp(&a.0) });
                let mut d = d;
                for (_, i) in h.iter() {
                    let f = &v[*i as usize];
                    let q = mul(f.b.get(x as i32 - f.b.ox, y as i32 - f.b.oy), f.op);
                    d = crate::view::lay(&self.proj.color, f.mode, d, q, if f.mode == Blend::Dissolve { bm_core::noise::rnd(f.seed, (y * 65_537 + x) as u64) as f32 } else { 0. });
                }
                d
            };
            if n == 1 {
                return paint(&mut hit[..1]);
            }
            // Garis potong dihaluskan dengan menguji urutan di empat titik dalam piksel.
            let base: Vec<u16> = { let mut h = hit; paint(&mut h[..n]); h[..n].iter().map(|h| h.1).collect() };
            let mut sum: Option<Px> = None;
            let subs = [(-0.375, -0.125), (0.125, -0.375), (0.375, 0.125), (-0.125, 0.375)];
            let mut hs = [[(0f32, 0u16); 24]; 4];
            let mut same = true;
            for (h, (dx, dy)) in hs.iter_mut().zip(subs) {
                for k in 0..n { h[k] = (v[hit[k].1 as usize].depth(x, y, dx, dy), hit[k].1) }
                h[..n].sort_by(|a, b| b.0.total_cmp(&a.0));
                same &= h[..n].iter().map(|h| h.1).eq(base.iter().copied());
            }
            if same {
                return paint(&mut hit[..n]);
            }
            for h in &mut hs {
                let q = paint(&mut h[..n]);
                sum = Some(sum.map_or(mul(q, 0.25), |s| std::array::from_fn(|i| s[i] + q[i] * 0.25)));
            }
            sum.unwrap_or(d)
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn model_layer(&self, c: &Comp, l: &Layer, m: &Arc<Model>, t: f64, s: f32, sc: &Scene, (cw, ch): (usize, usize)) -> Option<(Buf, Vec<f32>)> {
        let p = l.root.child("material").map(|g| self.params(c, l, g, t));
        let lit = p.as_ref().is_none_or(|p| p.b("lights"));
        let shade = p.as_ref().is_none_or(|p| p.b("accept"));
        let mut ts = vec![t];
        if self.motion_blur && c.motion_blur && l.motion_blur {
            let sh = c.shutter / 360. / c.fps;
            let moved = |a: f64, b: f64| {
                let (a, b) = [a, b].map(|t| camera_view(self.proj, c, t).view * layer_matrix(self.proj, c, l, t)).into();
                (0..4).map(|i| (a.col(i) - b.col(i)).length()).fold(0., f64::max)
            };
            if m.dur > 0. || moved(t - sh / 2., t + sh / 2.) > 1e-3 {
                let n = (c.mb_samples as usize).clamp(4, 12);
                ts = (0..n).map(|i| t + ((i as f64 + 0.5) / n as f64 - 0.5) * sh).collect();
            }
        }
        let env = self.environ(c, l, t, s);
        let ao = self.fx3d(c, l, "fx.ao", t).last().map(|p| Ao { amount: p.f("amount") / 100., radius: p.f("radius").max(1.), n: p.i("samples").clamp(4, 64) }).filter(|a| a.amount > 0.);
        let mir = self.fx3d(c, l, "fx.reflect3d", t).last().map(|p| (p.f("amount") / 100., p.f("rough") / 100., p.i("bounces").clamp(1, 4), p.f("range"))).filter(|m| m.0 > 0.);
        // Sama dengan bobot lingkungan di `shade_px`.
        let ambient = if !lit || sc.lights.is_empty() { 1. } else { sc.lights.iter().filter(|l| l.kind == 0).map(|l| (l.col[0] + l.col[1] + l.col[2]) / 3.).sum::<f32>() + if env.is_some() { 1. } else { 0.12 } };
        let k = 1. / ts.len() as f32;
        let mut out: Option<(Buf, Vec<f32>)> = None;
        for tt in &ts {
            let pose = self.posed(c, l, m, *tt);
            let mx = layer_matrix(self.proj, c, l, *tt);
            let cam = if ts.len() > 1 { camera_view(self.proj, c, *tt) } else { sc.cam };
            #[cfg(feature = "gpu")]
            let on_gpu = |v: &[Vis], r: [i32; 4]| {
                let g = self.gpu.filter(|_| crate::gpu::benda::inside())?;
                let cast = if lit && shade { sc.cast.as_ref().map_or(&[][..], |c| &c.0) } else { &[] };
                g.solid(&crate::gpu::benda::Job { m, pose: &pose, mx, cam: &cam, s, lights: if lit { &sc.lights } else { &[] }, casters: cast, env: env.as_ref(), ao }, v, r)
            };
            #[cfg(feature = "gpu")]
            let job: Option<&GpuShade> = mir.is_none().then_some(&on_gpu);
            #[cfg(not(feature = "gpu"))]
            let job: Option<&GpuShade> = None;
            let Some((b, z)) = raster(m, &pose, mx, &cam, s, (cw, ch), &|p, n, v, q| shade_px(q, p, n, v, if lit { sc } else { &NONE }, shade.then_some(l.id), env.as_ref()), ao, mir.map(|m| Mir { amount: m.0, rough: m.1, bounces: m.2, range: m.3, env: env.as_ref(), ambient }), job) else { continue };
            if ts.len() == 1 {
                out = Some((b, z));
                break;
            }
            let o = out.get_or_insert_with(|| (Buf::new(cw, ch, s), vec![f32::MAX; cw * ch]));
            for y in 0..b.h {
                for x in 0..b.w {
                    let i = (y + b.oy as usize) * cw + x + b.ox as usize;
                    let q = b.px[y * b.w + x];
                    for c in 0..4 { o.0.px[i][c] += q[c] * k }
                    o.1[i] = o.1[i].min(z[y * b.w + x]);
                }
            }
        }
        let (mut b, mut z) = out?;
        if let Some((focus, ap)) = sc.cam.dof {
            let d = sc.cam.view.transform_point3(layer_matrix(self.proj, c, l, t).transform_point3({ let z = m.centre(); DVec3::new(z[0], z[1], 0.) })).z;
            let r = (ap * (d - focus).abs() / d.max(1.) * 0.5) as f32 * s;
            if d > 1. && r > 0.3 {
                let r = r.min(200.);
                let e = (r * 1.5) as usize + 1;
                let g = buf::gauss(&b.pad(e), r / 2., r / 2., false);
                // Kabur melebar melewati tepi model; kedalamannya memakai kedalaman tengah.
                let w = g.window(g.ox.max(0), g.oy.max(0), ((g.ox + g.w as i32).min(cw as i32) - g.ox.max(0)).max(1) as usize, ((g.oy + g.h as i32).min(ch as i32) - g.oy.max(0)).max(1) as usize);
                z = vec![d as f32; w.px.len()];
                b = w;
            }
        }
        Some((b, z))
    }
}
static NONE: Scene = Scene { cam: CameraView { view: DMat4::IDENTITY, zoom: 1., center: [0.; 2], pos: DVec3::ZERO, dof: None, iris: None }, lights: vec![], cast: None };

fn shade_px(q: &Surf, p: DVec3, n: Vec3, v: Vec3, sc: &Scene, me: Option<u64>, env: Option<&mesh::Env>) -> Vec3 {
    if q.unlit {
        return q.base + q.emit;
    }
    if sc.lights.is_empty() {
        return mesh::indirect(q, v, env) + q.emit;
    }
    let mut o = q.emit;
    let mut amb = Vec3::ZERO;
    for l in &sc.lights {
        let col = Vec3::from_array(l.col);
        if l.kind == 0 {
            amb += col;
            continue;
        }
        let (u, k) = l.reach(p);
        if k <= 0. {
            continue;
        }
        let d = mesh::direct(q, v, u.as_vec3());
        if d.max_element() <= 0. {
            continue;
        }
        let vis = match (&sc.cast, me) { (Some(c), Some(id)) => c.visible(l, p, n.as_dvec3(), id), _ => [1.; 3] };
        o += d * col * k * Vec3::from_array(vis);
    }
    // Sedikit pantulan studio selalu ada supaya logam tidak hitam pekat.
    o + mesh::indirect(q, v, env) * (amb + if env.is_some() { 1. } else { 0.12 })
}

pub(crate) const SS: usize = 2;
/// Segitiga terdekat per sampel: (1/jarak, indeks).
pub(crate) type Vis = [(f32, u32); SS * SS];
/// Pewarnaan di GPU: menerima segitiga yang terlihat dan kotaknya di layar; `None` = kerjakan di CPU.
pub(crate) type GpuShade<'a> = dyn Fn(&[Vis], [i32; 4]) -> Option<Vec<Px>> + 'a;
/// Raster model ke piksel layar. Hasil: warna premultiplied dan kedalaman per piksel.
#[allow(clippy::type_complexity)]
fn raster(m: &Model, pose: &Posed, mx: DMat4, cam: &CameraView, s: f32, (cw, ch): (usize, usize), light: &(dyn Fn(DVec3, Vec3, Vec3, &Surf) -> Vec3 + Sync), ao: Option<Ao>, mir: Option<Mir>, gpu: Option<&GpuShade>) -> Option<(Buf, Vec<f32>)> {
    let mv = (cam.view * mx).as_mat4();
    let (zf, cx, cy) = (cam.zoom as f32 * s, cam.center[0] as f32 * s, cam.center[1] as f32 * s);
    const NEAR: f32 = 1.;
    // Segitiga layar: titik (x, y, 1/z) dan indeks asal.
    struct St {
        p: [Vec3; 3],
        id: u32,
    }
    let px = |v: Vec3| Vec3::new(cx + zf * v.x / v.z, cy + zf * v.y / v.z, 1. / v.z);
    let mut st: Vec<St> = Vec::with_capacity(pose.tris.len());
    for (i, t) in pose.tris.iter().enumerate() {
        let v = t.p.map(|p| mv.transform_point3(p));
        let near = v.iter().filter(|v| v.z < NEAR).count();
        if near == 3 {
            continue;
        }
        if near == 0 {
            st.push(St { p: v.map(px), id: i as u32 });
            continue;
        }
        // Potong di bidang dekat kamera.
        let mut q: Vec<Vec3> = vec![];
        for k in 0..3 {
            let (a, b) = (v[k], v[(k + 1) % 3]);
            if a.z >= NEAR { q.push(a) }
            if (a.z < NEAR) != (b.z < NEAR) { q.push(a.lerp(b, (NEAR - a.z) / (b.z - a.z))) }
        }
        for k in 1..q.len().saturating_sub(1) { st.push(St { p: [px(q[0]), px(q[k]), px(q[k + 1])], id: i as u32 }) }
    }
    let (mut lo, mut hi) = (Vec2::MAX, Vec2::MIN);
    for t in &st { for p in t.p { lo = lo.min(p.truncate()); hi = hi.max(p.truncate()) } }
    let (x0, y0) = (lo.x.floor().max(0.) as i32, lo.y.floor().max(0.) as i32);
    let (x1, y1) = (hi.x.ceil().min(cw as f32) as i32, hi.y.ceil().min(ch as f32) as i32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut out = Buf::at(w, h, x0, y0, s);
    let mut zs = vec![f32::MAX; w * h];
    let blendy = |id: u32| m.mats[pose.tris[id as usize].mat as usize].alpha == 2;
    // Yang tembus digambar belakangan, dari yang terjauh.
    let mut soft: Vec<&St> = st.iter().filter(|t| blendy(t.id)).collect();
    soft.sort_by(|a, b| (a.p[0].z + a.p[1].z + a.p[2].z).total_cmp(&(b.p[0].z + b.p[1].z + b.p[2].z)));
    const STRIP: usize = 16;
    let bins = |it: &mut dyn Iterator<Item = &'_ St>| {
        let mut b: Vec<Vec<[Vec3; 4]>> = vec![vec![]; h.div_ceil(STRIP)];
        for t in it {
            let y = t.p.map(|p| p.y - y0 as f32);
            let (a, z) = (y.iter().fold(f32::MAX, |a, b| a.min(*b)), y.iter().fold(f32::MIN, |a, b| a.max(*b)));
            if z < 0. || a >= h as f32 { continue }
            for k in (a.max(0.) as usize / STRIP)..=((z.min(h as f32 - 1.)) as usize / STRIP) { b[k].push([t.p[0], t.p[1], t.p[2], Vec3::new(f32::from_bits(t.id), 0., 0.)]) }
        }
        b
    };
    let solid = bins(&mut st.iter().filter(|t| !blendy(t.id)));
    let clear = bins(&mut soft.iter().copied());
    let inv = mv.inverse();
    let nrm = { let k = Mat3::from_mat4(mx.as_mat4()).inverse().transpose(); if k.is_finite() { k } else { Mat3::IDENTITY } };
    let eye = cam.pos;
    // Titik pada segitiga yang terlihat di (x, y): posisi, koordinat barisentris, jarak dari kamera.
    let point = |id: u32, x: f32, y: f32| -> Option<(Vec3, Vec3, f32)> {
        let t = &pose.tris[id as usize];
        let (o, d) = (inv.transform_point3(Vec3::ZERO), inv.transform_vector3(Vec3::new((x - cx) / zf, (y - cy) / zf, 1.)));
        let (e1, e2) = (t.p[1] - t.p[0], t.p[2] - t.p[0]);
        let n = e1.cross(e2);
        let k = d.dot(n);
        if k.abs() < 1e-12 || n.length_squared() < 1e-12 {
            return None;
        }
        let q = o + d * ((t.p[0] - o).dot(n) / k);
        let r = q - t.p[0];
        let nn = n.length_squared();
        let (b1, b2) = (r.cross(e2).dot(n) / nn, e1.cross(r).dot(n) / nn);
        // Piksel tepi bisa berpusat sedikit di luar segitiga.
        let (b1, b2) = (b1.clamp(0., 1.), b2.clamp(0., 1.));
        let f = (b1 + b2).max(1.);
        let b = Vec3::new(1. - (b1 + b2) / f, b1 / f, b2 / f);
        let pl = t.p[0] * b.x + t.p[1] * b.y + t.p[2] * b.z;
        Some((pl, b, mv.transform_point3(pl).z.max(1e-3)))
    };
    // Sinar pantul: warna benda yang kena menggantikan pantulan lingkungan di arah itu.
    let imx = mx.inverse();
    fn trace(m: &Model, pose: &Posed, mx: &DMat4, imx: &DMat4, nrm: &Mat3, light: &(dyn Fn(DVec3, Vec3, Vec3, &Surf) -> Vec3 + Sync), r: &Mir, left: usize, p: DVec3, v: Vec3, q: &Surf) -> Vec3 {
        let fade = r.amount * (1. - buf::smooth(r.rough * 0.5, r.rough + 0.02, q.rough));
        if left == 0 || fade <= 0. || q.unlit { return Vec3::ZERO }
        let (d, fr, env) = mesh::mirror(q, v, r.env);
        if fr.max_element() * fade < 0.004 { return Vec3::ZERO }
        let (o, dl) = (imx.transform_point3(p), imx.transform_vector3(d.as_dvec3()));
        let nl = imx.transform_vector3(q.n.as_dvec3());
        // Titik awal diangkat sedikit supaya permukaan tidak memantulkan dirinya sendiri.
        let o = (o + nl * 0.4).as_vec3();
        let Some((s, i, a, b)) = pose.bvh.near(&pose.tris, o, dl.as_vec3(), 1e-3, if r.range > 0. { r.range } else { 1e9 }) else { return Vec3::ZERO };
        let t = &pose.tris[i as usize];
        let w = -d;
        let mut h = m.surface(t, Vec3::new(1. - a - b, a, b), nrm, w, |x: &Texture| ((x.mips[0].0 * x.mips[0].1) as f32).sqrt() / 512.);
        if h.alpha <= 0.02 { return Vec3::ZERO }
        h.ao = h.ao.min(1.);
        let hp = mx.transform_point3((o + dl.as_vec3() * s).as_dvec3());
        let c = light(hp, h.n, w, &h) + trace(m, pose, mx, imx, nrm, light, r, left - 1, hp, w, &h);
        let far = if r.range > 0. { 1. - buf::smooth(r.range * 0.6, r.range, s) } else { 1. };
        (c.clamp(Vec3::ZERO, Vec3::splat(8.)) - env * r.ambient) * fr * (fade * far * h.alpha).min(2.)
    }
    let bounce = |r: &Mir, left: usize, p: DVec3, v: Vec3, q: &Surf| trace(m, pose, &mx, &imx, &nrm, light, r, left, p, v, q);
    // Warna satu titik. `ao` = bagian cahaya sekeliling yang sampai.
    let shade = |id: u32, x: f32, y: f32, ao: f32| -> Option<(Vec3, f32, f32)> {
        let (pl, b, vz) = point(id, x, y)?;
        let t = &pose.tris[id as usize];
        let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]);
        let d = inv.transform_vector3(Vec3::new((x - cx) / zf, (y - cy) / zf, 1.));
        let pw = mx.transform_point3(pl.as_dvec3());
        let v = (eye - pw).normalize_or_zero().as_vec3();
        // Texel per piksel menentukan tingkat resolusi tekstur.
        let uva = (t.uv[1] - t.uv[0]).perp_dot(t.uv[2] - t.uv[0]).abs();
        let sa = n.length() * (zf / vz).powi(2) * mv.x_axis.truncate().length_squared() * (n.normalize().dot(d.normalize_or_zero())).abs().max(0.15);
        let mut q = m.surface(t, b, &nrm, v, |x: &Texture| (uva * (x.mips[0].0 * x.mips[0].1) as f32 / sa.max(1e-6)).sqrt());
        if q.alpha <= 0. {
            return None;
        }
        q.ao *= ao;
        let mut c = light(pw, q.n, v, &q);
        if let Some(r) = &mir { c += bounce(r, r.bounces, pw, v, &q) }
        Some((Vec3::from_array(c.to_array().map(|v| mesh::srgb(v.clamp(0., 1.)))), q.alpha, vz))
    };
    let cover = |t: &[Vec3; 4], ya: usize, n: usize, f: &mut dyn FnMut(usize, usize, f32)| {
        let k = SS as f32;
        let p = [t[0], t[1], t[2]].map(|p| Vec3::new((p.x - x0 as f32) * k, (p.y - y0 as f32) * k, p.z));
        let area = (p[1].x - p[0].x) * (p[2].y - p[0].y) - (p[2].x - p[0].x) * (p[1].y - p[0].y);
        if area.abs() < 1e-9 || !area.is_finite() {
            return;
        }
        let (mnx, mxx) = (p[0].x.min(p[1].x).min(p[2].x), p[0].x.max(p[1].x).max(p[2].x));
        let (mny, mxy) = (p[0].y.min(p[1].y).min(p[2].y), p[0].y.max(p[1].y).max(p[2].y));
        let (xa, xb) = ((mnx - 0.5).ceil().max(0.) as usize, ((mxx - 0.5).floor().min((w * SS) as f32 - 1.)).max(-1.) as isize);
        let (y0, y1) = ((mny - 0.5).ceil().max((ya * SS) as f32) as usize, ((mxy - 0.5).floor().min(((ya + n) * SS) as f32 - 1.)).max(-1.) as isize);
        let ia = 1. / area;
        for y in y0 as isize..=y1 {
            let fy = y as f32 + 0.5;
            let e = |a: Vec3, b: Vec3| { let g = -(b.y - a.y) * ia; (((b.x - a.x) * (fy - a.y) + (b.y - a.y) * a.x) * ia, g) };
            let (w0, w1, w2) = (e(p[1], p[2]), e(p[2], p[0]), e(p[0], p[1]));
            for x in xa as isize..=xb {
                let fx = x as f32 + 0.5;
                let (a, b, c) = (w0.0 + w0.1 * fx, w1.0 + w1.1 * fx, w2.0 + w2.1 * fx);
                if a >= 0. && b >= 0. && c >= 0. { f(x as usize, y as usize, a * p[0].z + b * p[1].z + c * p[2].z) }
            }
        }
    };
    // Langkah 1: segitiga mana yang terlihat di tiap sampel.
    let mut vis: Vec<[(f32, u32); SS * SS]> = vec![[(0., u32::MAX); SS * SS]; w * h];
    vis.par_chunks_mut(w * STRIP).enumerate().for_each(|(k, row)| {
        let (ya, n) = (k * STRIP, row.len() / w);
        for t in &solid[k] {
            let id = t[3].x.to_bits();
            let cut = m.mats[pose.tris[id as usize].mat as usize].alpha == 1;
            cover(t, ya, n, &mut |x, y, iz| {
                let v = &mut row[(y / SS - ya) * w + x / SS][y % SS * SS + x % SS];
                if iz > v.0 {
                    // Bahan bercutout diperiksa per sampel supaya tepi daun tetap tajam.
                    if cut && shade(id, x0 as f32 + (x as f32 + 0.5) / SS as f32, y0 as f32 + (y as f32 + 0.5) / SS as f32, 1.).is_none() { return }
                    *v = (iz, id);
                }
            });
        }
    });
    let at = |i: usize| ((x0 as usize + i % w) as f32 + 0.5, (y0 as usize + i / w) as f32 + 0.5);
    let has_cut = m.mats.iter().any(|m| m.alpha == 1 || m.sss != glam::Vec3::ZERO);
    let done = gpu.filter(|_| !has_cut).and_then(|g| g(&vis, [x0, y0, w as i32, h as i32]));
    if let Some(px) = done {
        out.px = px;
    } else {
        #[cfg(feature = "gpu")]
        let t0 = std::time::Instant::now();
        // Langkah 2: celah dan sudut yang sulit dijangkau cahaya sekeliling.
        let ao = ao.map(|a| occlusion(&vis, w, &a, pose, &|id, i| { let (x, y) = at(i); let (p, b, z) = point(id, x, y)?; let t = &pose.tris[id as usize]; Some((p, (t.n[0] * b.x + t.n[1] * b.y + t.n[2] * b.z).normalize_or_zero(), z)) }, zf * mv.x_axis.truncate().length(), inv.transform_point3(Vec3::ZERO)));
        // Langkah 3: warna.
        out.px.par_iter_mut().enumerate().for_each(|(i, o)| {
            let (mut c, mut done): (Px, [(u32, Option<(Vec3, f32, f32)>); SS * SS]) = ([0.; 4], [(u32::MAX, None); SS * SS]);
            let (x, y) = at(i);
            for (j, v) in vis[i].iter().enumerate() {
                if v.1 == u32::MAX { continue }
                let r = done[..j].iter().find(|d| d.0 == v.1).map(|d| d.1).unwrap_or_else(|| shade(v.1, x, y, ao.as_ref().map_or(1., |a| a[i])));
                done[j] = (v.1, r);
                if let Some((q, _, _)) = r { let k = 1. / (SS * SS) as f32; c = [c[0] + q.x * k, c[1] + q.y * k, c[2] + q.z * k, c[3] + k] }
            }
            *o = c;
        });
        #[cfg(feature = "gpu")]
        crate::gpu::benda::judge(t0.elapsed());
    }
    zs.par_iter_mut().zip(&vis).for_each(|(z, v)| { let near = v.iter().fold(0f32, |a, v| a.max(v.0)); if near > 0. { *z = 1. / near } });
    // Langkah 4: yang tembus, dari belakang.
    out.px.par_chunks_mut(w * STRIP).zip(zs.par_chunks_mut(w * STRIP)).enumerate().filter(|(k, _)| !clear[*k].is_empty()).for_each(|(k, (row, zr))| {
        let (ya, n) = (k * STRIP, row.len() / w);
        for t in &clear[k] {
            let id = t[3].x.to_bits();
            let mut hits: std::collections::BTreeMap<usize, (u8, f32)> = Default::default();
            cover(t, ya, n, &mut |x, y, iz| {
                if iz > vis[y / SS * w + x / SS][y % SS * SS + x % SS].0 {
                    let e = hits.entry((y / SS - ya) * w + x / SS).or_default();
                    e.0 += 1;
                    e.1 = e.1.max(iz);
                }
            });
            for (i, (cnt, iz)) in hits {
                let (x, y) = at(ya * w + i);
                let Some((q, a, _)) = shade(id, x, y, 1.) else { continue };
                let a = a * cnt as f32 / (SS * SS) as f32;
                row[i] = over([q.x * a, q.y * a, q.z * a, a], row[i]);
                zr[i] = zr[i].min(1. / iz);
            }
        }
    });
    Some((out, zs))
}
/// Pantulan antarbenda di dalam satu layer 3D.
pub(crate) struct Mir<'a> {
    pub amount: f32,
    /// Bahan lebih kasar dari ini tidak memantulkan bentuk.
    pub rough: f32,
    pub bounces: usize,
    pub range: f32,
    pub env: Option<&'a mesh::Env>,
    /// Porsi pantulan lingkungan yang sudah masuk ke warna.
    pub ambient: f32,
}
/// Pengaturan ambient occlusion: kuat, jangkauan dalam piksel layer, jumlah sinar.
#[derive(Clone, Copy)]
pub(crate) struct Ao {
    pub amount: f32,
    pub radius: f32,
    pub n: usize,
}
/// Sinar pendek ke segala arah di atas permukaan. Polanya berulang tiap 4x4 piksel, lalu diratakan
/// pada jendela seukuran pola, jadi hasilnya halus tanpa bintik. Rumusnya sama dengan kernel GPU.
#[allow(clippy::type_complexity)]
fn occlusion(vis: &[[(f32, u32); SS * SS]], w: usize, a: &Ao, pose: &Posed, at: &(dyn Fn(u32, usize) -> Option<(Vec3, Vec3, f32)> + Sync), px: f32, eye: Vec3) -> Vec<f32> {
    let raw: Vec<(f32, f32, Vec3)> = vis.par_iter().enumerate().map(|(i, v)| {
        let Some((p, mut n, z)) = v.iter().find(|v| v.1 != u32::MAX).and_then(|v| at(v.1, i)) else { return (1., f32::MAX, Vec3::ZERO) };
        if n.dot(eye - p) < 0. { n = -n }
        let k = (i % w % 4 + i / w % 4 * 4) * 7 % 16;
        let (t, b) = n.any_orthonormal_pair();
        let o = p + n * (z / px + 0.05);
        let mut hit = 0;
        for j in 0..a.n {
            let r2 = (j as f32 + (k as f32 + 0.5) / 16.) / a.n as f32;
            let (sn, cs) = (k as f32 * 0.392_699_1 + j as f32 * 2.399_963).sin_cos();
            let l = a.radius * (0.2 + 0.8 * ((j * 5 + k * 3) % 16) as f32 / 15.);
            let d = (t * cs + b * sn) * r2.sqrt() + n * (1. - r2).max(0.0025).sqrt();
            hit += pose.bvh.hit(&pose.tris, o, d * l, 1e-4, 1.) as usize;
        }
        (hit as f32 / a.n as f32, z, n)
    }).collect();
    let h = raw.len() / w.max(1);
    (0..raw.len()).into_par_iter().map(|i| {
        let (x, y) = ((i % w) as i32, (i / w) as i32);
        let (_, z, n) = raw[i];
        if z == f32::MAX { return 1. }
        let (mut s, mut k) = (0., 0.);
        for dy in -2..2 { for dx in -2..2 {
            let (u, v) = (x + dx, y + dy);
            if u < 0 || v < 0 || u >= w as i32 || v >= h as i32 { continue }
            let q = raw[v as usize * w + u as usize];
            if (q.1 - z).abs() < z * 0.02 && q.2.dot(n) > 0.8 { s += q.0; k += 1. }
        } }
        (1. - a.amount * s / f32::max(k, 1.)).max(0.)
    }).collect()
}
