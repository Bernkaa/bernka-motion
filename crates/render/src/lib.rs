//! Renderer Bernka Motion. Murni fungsi dari (proyek, komposisi, waktu) → piksel,
//! sehingga pratinjau, ekspor, dan CLI selalu menghasilkan gambar yang sama.
pub mod beat;
pub mod blend;
pub mod buf;
pub mod fx;
pub mod key;
pub mod puppet;
pub mod text;
pub mod track;
pub mod vector;
pub mod vfx;

pub use buf::Buf;
use bm_core::eval::{camera_view, layer_matrix, CameraView, Params};
use bm_core::{Comp, Footage, Group, ItemKind, Layer, LayerKind, MatteMode, Project, Value};
use buf::{luma, mix, mul, over, Px};
use glam::{DMat3, DMat4, DVec3, DVec4};
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tiny_skia::{FillRule, LineJoin, Stroke, Transform};

pub struct Audio {
    pub rate: u32,
    pub data: Vec<[f32; 2]>,
}
/// Sumber piksel dan suara dari luar proyek (berkas).
pub trait Media: Sync {
    fn frame(&self, f: &Footage, t: f64) -> Option<Arc<Buf>>;
    fn audio(&self, f: &Footage) -> Option<Arc<Audio>>;
}
/// Tanpa media sama sekali; dipakai test dan sebagai cadangan.
pub struct NoMedia;
impl Media for NoMedia {
    fn frame(&self, _: &Footage, _: f64) -> Option<Arc<Buf>> {
        None
    }
    fn audio(&self, _: &Footage) -> Option<Arc<Audio>> {
        None
    }
}

/// Cache hasil layer (sebelum transform) yang isinya tidak berubah antar frame.
pub struct ContentCache {
    m: Mutex<(HashMap<u64, (Arc<Buf>, u64)>, u64, usize)>,
    pub limit: usize,
}
impl Default for ContentCache {
    fn default() -> Self {
        ContentCache { m: Mutex::default(), limit: 768 << 20 }
    }
}
impl ContentCache {
    fn get(&self, k: u64) -> Option<Arc<Buf>> {
        let mut g = self.m.lock().unwrap();
        g.1 += 1;
        let n = g.1;
        g.0.get_mut(&k).map(|e| {
            e.1 = n;
            e.0.clone()
        })
    }
    fn put(&self, k: u64, b: Arc<Buf>) {
        let mut g = self.m.lock().unwrap();
        let sz = b.px.len() * 16;
        if sz > self.limit / 2 {
            return;
        }
        g.1 += 1;
        let n = g.1;
        if let Some(o) = g.0.insert(k, (b, n)) {
            g.2 -= o.0.px.len() * 16;
        }
        g.2 += sz;
        while g.2 > self.limit {
            let Some(old) = g.0.iter().min_by_key(|e| e.1 .1).map(|e| *e.0) else { break };
            if let Some(o) = g.0.remove(&old) {
                g.2 -= o.0.px.len() * 16;
            }
        }
    }
    pub fn clear(&self) {
        *self.m.lock().unwrap() = Default::default();
    }
}

#[derive(Default)]
struct Hasher(u64);
impl Hasher {
    fn u(&mut self, v: u64) {
        self.0 = bm_core::noise::hash(self.0 ^ v);
    }
    fn s(&mut self, s: &str) {
        for c in s.as_bytes().chunks(8) {
            let mut b = [0u8; 8];
            b[..c.len()].copy_from_slice(c);
            self.u(u64::from_le_bytes(b));
        }
        self.u(s.len() as u64);
    }
    fn v(&mut self, v: &Value) {
        match v {
            Value::Text(s) => self.s(s),
            Value::Path(p) => p.pts.iter().for_each(|q| [q.p, q.i, q.o].iter().flatten().for_each(|x| self.u(x.to_bits()))),
            Value::Curve(c) => c.iter().flatten().for_each(|x| self.u(x.to_bits())),
            Value::Data(d) => self.u(d.stamp),
            v => v.comps().iter().for_each(|x| self.u(x.to_bits())),
        }
    }
}

pub struct Renderer<'r> {
    pub proj: &'r Project,
    pub media: &'r dyn Media,
    pub cache: &'r ContentCache,
    pub motion_blur: bool,
}
const MAX_DEPTH: u32 = 12;

/// Cahaya yang sudah dievaluasi untuk satu frame.
struct Light {
    kind: usize,
    col: [f32; 3],
    pos: DVec3,
    dir: DVec3,
    cone: (f64, f64),
    radius: f64,
}

struct Scene {
    cam: CameraView,
    lights: Vec<Light>,
}

impl<'r> Renderer<'r> {
    pub fn new(proj: &'r Project, media: &'r dyn Media, cache: &'r ContentCache) -> Self {
        Renderer { proj, media, cache, motion_blur: true }
    }
    /// Frame komposisi pada resolusi `scale`; latar transparan bila `bg` salah.
    pub fn frame(&self, cid: u64, t: f64, scale: f32, bg: bool) -> Buf {
        let Some(c) = self.proj.comp(cid) else { return Buf::new(1, 1, 1.) };
        let mut b = self.comp(c, t, scale, 0);
        if bg {
            let k = [c.bg[0] as f32, c.bg[1] as f32, c.bg[2] as f32, 1.];
            b.map(|_, _, p| over(p, k));
        }
        b
    }
    fn params<'a>(&self, c: &'a Comp, l: &'a Layer, g: &'a Group, t: f64) -> Params<'a>
    where
        'r: 'a,
    {
        Params { proj: self.proj, comp: c, layer: l, group: g, t }
    }

    fn comp(&self, c: &Comp, t: f64, s: f32, depth: u32) -> Buf {
        let (w, h) = (((c.w as f32 * s).round() as usize).max(1), ((c.h as f32 * s).round() as usize).max(1));
        let mut canvas = Buf::new(w, h, s);
        if depth > MAX_DEPTH {
            return canvas;
        }
        let solo = c.layers.iter().any(|l| l.solo);
        let list: Vec<&Layer> = c.layers.iter().rev().filter(|l| l.is_visual() && l.active(t) && if solo { l.solo } else { l.visible }).collect();
        let scene = Scene { cam: camera_view(self.proj, c, t), lights: self.lights(c, t) };
        // Deretan layer 3D yang bersebelahan diurutkan dari yang terjauh.
        let mut i = 0;
        while i < list.len() {
            if list[i].three_d && !list[i].adjustment {
                let mut j = i;
                while j < list.len() && list[j].three_d && !list[j].adjustment {
                    j += 1;
                }
                let mut run: Vec<(f64, &Layer)> = list[i..j].iter().map(|l| (self.depth(c, l, t, &scene), *l)).collect();
                run.sort_by(|a, b| b.0.total_cmp(&a.0));
                for (_, l) in run {
                    self.draw(&mut canvas, c, l, t, &scene, depth);
                }
                i = j;
            } else {
                self.draw(&mut canvas, c, list[i], t, &scene, depth);
                i += 1;
            }
        }
        canvas
    }
    fn lights(&self, c: &Comp, t: f64) -> Vec<Light> {
        c.layers.iter().filter(|l| l.kind == LayerKind::Light && l.visible && l.active(t)).filter_map(|l| {
            let p = self.params(c, l, l.root.child("light")?, t);
            let m = layer_matrix(self.proj, c, l, t);
            let (k, col) = (p.f("intensity") / 100., p.c("color"));
            let cone = (p.n("cone") / 2.).to_radians();
            Some(Light {
                kind: p.i("type"),
                col: [col[0] * k, col[1] * k, col[2] * k],
                pos: m.transform_point3(DVec3::ZERO),
                dir: m.transform_vector3(DVec3::Z).normalize_or_zero(),
                cone: ((cone * (1. - p.n("feather") / 100.)).cos(), cone.cos()),
                radius: p.n("radius"),
            })
        }).collect()
    }
    fn depth(&self, c: &Comp, l: &Layer, t: f64, sc: &Scene) -> f64 {
        let a = self.params(c, l, l.transform(), t).get("anchor").v3();
        let w = layer_matrix(self.proj, c, l, t).transform_point3(DVec3::from_array(a));
        sc.cam.view.transform_point3(w).z
    }
    /// Homografi bidang layer (piksel layer) → piksel kanvas.
    fn homography(&self, m: DMat4, l: &Layer, cam: &CameraView, s: f64) -> DMat3 {
        let k = if l.three_d {
            let v = cam.view * m;
            let (z, cx, cy) = (cam.zoom, cam.center[0], cam.center[1]);
            let f = |q: DVec4| DVec3::new(z * q.x + cx * q.z, z * q.y + cy * q.z, q.z);
            DMat3::from_cols(f(v.x_axis), f(v.y_axis), f(v.w_axis))
        } else {
            let f = |q: DVec4, w: f64| DVec3::new(q.x, q.y, w);
            DMat3::from_cols(f(m.x_axis, 0.), f(m.y_axis, 0.), f(m.w_axis, 1.))
        };
        DMat3::from_diagonal(DVec3::new(s, s, 1.)) * k
    }

    fn draw(&self, canvas: &mut Buf, c: &Comp, l: &Layer, t: f64, sc: &Scene, depth: u32) {
        let op = self.params(c, l, l.transform(), t).f("opacity") / 100.;
        let s = canvas.scale;
        if op <= 0. && l.blend != bm_core::Blend::StencilAlpha && l.blend != bm_core::Blend::StencilLuma {
            return;
        }
        if l.adjustment {
            return self.adjust(canvas, c, l, t, sc, depth, op);
        }
        let Some(mut img) = self.placed(c, l, t, s, sc, depth, (canvas.w, canvas.h)) else { return };
        if let Some(m) = l.matte {
            self.matte(&mut img, c, m, t, s, sc, depth, (canvas.w, canvas.h));
        }
        use bm_core::Blend::*;
        let full = matches!(l.blend, StencilAlpha | StencilLuma);
        if full {
            // Stencil memengaruhi seluruh kanvas, termasuk di luar layer.
            let (ox, oy) = (img.ox, img.oy);
            let m = l.blend;
            canvas.map(|x, y, d| blend::blend(m, d, mul(img.get(x as i32 - ox, y as i32 - oy), op), 0.));
            return;
        }
        let (m, iw, ox, oy, w) = (l.blend, img.w, img.ox as usize, img.oy as usize, canvas.w);
        let seed = l.id;
        canvas.px.par_chunks_mut(w).skip(oy).zip(img.px.par_chunks(iw)).enumerate().for_each(|(y, (row, src))| {
            for (x, (d, q)) in row[ox..ox + iw].iter_mut().zip(src).enumerate() {
                if q[3] > 0. || q[0] > 0. {
                    let r = if m == Dissolve { bm_core::noise::rnd(seed, (y * 65_537 + x) as u64) as f32 } else { 0. };
                    *d = blend::blend(m, *d, mul(*q, op), r);
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn matte(&self, img: &mut Buf, c: &Comp, m: bm_core::Matte, t: f64, s: f32, sc: &Scene, depth: u32, size: (usize, usize)) {
        let src = c.layer(m.layer).filter(|x| x.active(t)).and_then(|x| {
            let mut b = self.placed(c, x, t, s, sc, depth, size)?;
            let o = self.params(c, x, x.transform(), t).f("opacity") / 100.;
            b.px.par_iter_mut().for_each(|p| *p = mul(*p, o));
            Some(b)
        });
        let (ox, oy) = (img.ox, img.oy);
        img.map(|x, y, p| {
            let q = src.as_ref().map_or([0.; 4], |b| b.get(x as i32 + ox - b.ox, y as i32 + oy - b.oy));
            mul(p, match m.mode { MatteMode::Alpha => q[3], MatteMode::AlphaInv => 1. - q[3], MatteMode::Luma => luma(q).min(1.), MatteMode::LumaInv => 1. - luma(q).min(1.) })
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn adjust(&self, canvas: &mut Buf, c: &Comp, l: &Layer, t: f64, sc: &Scene, depth: u32, op: f32) {
        if !l.fx_on || !l.effects().any(|e| e.enabled) {
            return;
        }
        let Some(mut cov) = self.placed(c, l, t, canvas.scale, sc, depth, (canvas.w, canvas.h)) else { return };
        if let Some(m) = l.matte {
            self.matte(&mut cov, c, m, t, canvas.scale, sc, depth, (canvas.w, canvas.h));
        }
        let fx = self.effects(canvas.clone(), c, l, t, depth, None);
        let bm = l.blend;
        canvas.map(|x, y, d| {
            let k = cov.get(x as i32 - cov.ox, y as i32 - cov.oy)[3] * op;
            if k <= 0. {
                return d;
            }
            let q = fx.get(x as i32 - fx.ox, y as i32 - fx.oy);
            mix(d, if bm == bm_core::Blend::Normal { q } else { blend::blend(bm, d, q, 0.) }, k)
        });
    }

    /// Layer yang sudah ditransformasi ke ruang kanvas, terpotong ke batas kanvas.
    #[allow(clippy::too_many_arguments)]
    fn placed(&self, c: &Comp, l: &Layer, t: f64, s: f32, sc: &Scene, depth: u32, (cw, ch): (usize, usize)) -> Option<Buf> {
        let m = layer_matrix(self.proj, c, l, t);
        let h = self.homography(m, l, &sc.cam, s as f64);
        // Skala raster konten vektor mengikuti ukuran tampil di layar.
        let size = self.proj.layer_size(c, l);
        let vector = matches!(l.kind, LayerKind::Shape | LayerKind::Text);
        let a = if vector { [0., 0.] } else { [size[0] / 2., size[1] / 2.] };
        let want = if vector {
            let d = density(h, a).max(1e-3);
            // Dibulatkan ke 1/8 oktaf supaya cache terpakai selama animasi skala halus.
            (2f64.powf((d.log2() * 8.).ceil() / 8.) as f32).clamp(0.05, 8.)
        } else {
            s
        };
        let mut src = self.layer_content(c, l, t, want, depth, None)?;
        if src.w == 0 || src.h == 0 {
            return None;
        }
        if let (Some((focus, ap)), true) = (sc.cam.dof, l.three_d) {
            let z = self.depth(c, l, t, sc);
            if z > 1. {
                // Lingkaran kabur dalam piksel layar, lalu dikembalikan ke piksel buffer.
                let r = (ap * (z - focus).abs() / z * 0.5) as f32 * s;
                let k = r * src.scale / density(h, a).max(1e-3) as f32;
                if k > 0.3 {
                    let k = k.min(200.);
                    src = Arc::new(buf::gauss(&src.pad((k * 1.5) as usize + 1), k / 2., k / 2., false));
                }
            }
        }
        let mut hs = vec![h];
        let mut ms = vec![m];
        if self.motion_blur && c.motion_blur && l.motion_blur {
            let sh = c.shutter / 360. / c.fps;
            let at = |f: f64| {
                let tt = t + (f - 0.5) * sh;
                let m = layer_matrix(self.proj, c, l, tt);
                let cam = if l.three_d { camera_view(self.proj, c, tt) } else { sc.cam };
                (self.homography(m, l, &cam, s as f64), m)
            };
            let corners = corners(&src);
            let mv = [0., 0.5].iter().map(|f| {
                let (p, q) = (at(*f).0, at(f + 0.5).0);
                corners.iter().map(|k| match (apply(p, *k), apply(q, *k)) { (Some(a), Some(b)) => (a[0] - b[0]).hypot(a[1] - b[1]), _ => 0. }).fold(0., f64::max)
            }).sum::<f64>();
            if mv > 0.4 {
                let n = ((mv / 1.5).ceil() as usize).clamp(3, (c.mb_samples.max(2) as usize) * 4);
                (hs, ms) = (0..n).map(|i| at((i as f64 + 0.5) / n as f64)).unzip();
            }
        }
        // Batas gabungan semua sampel.
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for h in &hs {
            for k in corners(&src) {
                match apply(*h, k) {
                    Some(q) => {
                        x0 = x0.min(q[0]);
                        y0 = y0.min(q[1]);
                        x1 = x1.max(q[0]);
                        y1 = y1.max(q[1]);
                    }
                    // Sebagian layer di belakang kamera: pakai seluruh kanvas.
                    None => (x0, y0, x1, y1) = (0., 0., cw as f64, ch as f64),
                }
            }
        }
        let (x0, y0) = ((x0 - 1.).floor().max(0.), (y0 - 1.).floor().max(0.));
        let (x1, y1) = ((x1 + 1.).ceil().min(cw as f64), (y1 + 1.).ceil().min(ch as f64));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let mut out = Buf::at((x1 - x0) as usize, (y1 - y0) as usize, x0 as i32, y0 as i32, s);
        let lit = l.three_d && !sc.lights.is_empty();
        let mat = l.root.child("material").map(|g| self.params(c, l, g, t)).filter(|p| lit && p.b("lights"));
        let shade = mat.map(|p| Material { amb: p.f("ambient") / 100., dif: p.f("diffuse") / 100., spec: p.f("specular") / 100., shin: p.f("shininess") });
        let k = 1. / hs.len() as f32;
        for (h, m) in hs.iter().zip(&ms) {
            let inv = h.inverse();
            if !inv.is_finite() {
                continue;
            }
            // Turunkan resolusi sumber bila tampil jauh lebih kecil (hindari alias).
            let mut lv = src.clone();
            let mut d = density(*h, a) / lv.scale as f64;
            while d < 0.6 && lv.w.min(lv.h) > 2 {
                let (ox, oy, os) = (lv.ox, lv.oy, lv.scale);
                let mut n = lv.half();
                // Simpan offset pecahan dengan menggeser ke kelipatan genap.
                if ox % 2 != 0 || oy % 2 != 0 {
                    let (nx, ny) = (ox - ox.rem_euclid(2), oy - oy.rem_euclid(2));
                    n = lv.window(nx, ny, lv.w + (ox - nx) as usize, lv.h + (oy - ny) as usize).half();
                    n.ox = nx / 2;
                    n.oy = ny / 2;
                } else {
                    n.ox = ox / 2;
                    n.oy = oy / 2;
                }
                n.scale = os / 2.;
                lv = Arc::new(n);
                d *= 2.;
            }
            let (sc_, ox, oy) = (lv.scale as f64, lv.ox as f64, lv.oy as f64);
            let nrm = m.transform_vector3(DVec3::X).cross(m.transform_vector3(DVec3::Y)).normalize_or_zero();
            let (bx, by) = (out.ox as f64, out.oy as f64);
            let single = hs.len() == 1;
            out.map(|x, y, p| {
                let v = inv * DVec3::new(x as f64 + 0.5 + bx, y as f64 + 0.5 + by, 1.);
                if v.z.abs() < 1e-12 {
                    return p;
                }
                let (u, w) = (v.x / v.z, v.y / v.z);
                // Titik yang diproyeksikan dari belakang kamera dibuang.
                if h.row(2).dot(DVec3::new(u, w, 1.)) <= 1e-6 {
                    return p;
                }
                let mut q = lv.sample((u * sc_ - ox) as f32, (w * sc_ - oy) as f32);
                if q[3] <= 0. {
                    return p;
                }
                if let Some(mt) = &shade {
                    q = light(q, &sc.lights, mt, m.transform_point3(DVec3::new(u, w, 0.)), nrm, sc.cam.pos);
                }
                if single { q } else { std::array::from_fn(|i| p[i] + q[i] * k) }
            });
        }
        Some(out)
    }

    /// Nilai yang menentukan isi layer pada `t`; `None` bila tidak aman di-cache.
    fn fingerprint(&self, c: &Comp, l: &Layer, t: f64, s: f32) -> Option<u64> {
        let mut h = Hasher(l.id);
        h.u(s.to_bits() as u64);
        h.u(l.fx_on as u64);
        match &l.kind {
            LayerKind::Item(i) => match &self.proj.item(*i)?.kind {
                ItemKind::Footage(f) => {
                    h.s(&f.path);
                    if f.dur > 0. {
                        h.u((self.source_time(c, l, t) * f.fps.max(1.) + 1e-3).floor() as i64 as u64);
                    }
                }
                _ => return None,
            },
            _ => h.u(1),
        }
        if l.adjustment {
            return None;
        }
        for g in l.root.groups().filter(|g| matches!(g.kind.as_str(), "source" | "contents" | "text" | "animators" | "masks" | "effects")) {
            self.hash_group(c, l, g, t, &mut h)?;
        }
        Some(h.0)
    }
    fn hash_group(&self, c: &Comp, l: &Layer, g: &Group, t: f64, h: &mut Hasher) -> Option<()> {
        h.s(&g.kind);
        h.u(g.enabled as u64);
        if !g.enabled {
            return Some(());
        }
        if fx::time_dependent(&g.kind) && l.fx_on {
            return None;
        }
        if g.kind == "shape.wiggle" || (g.kind == "animator" && g.prop("wiggle").is_some_and(|p| p.animated() || p.expr.is_some() || p.value.num() > 0.)) {
            h.u(l.local(t).to_bits());
        }
        for n in &g.items {
            match n {
                bm_core::Node::Prop(p) => h.v(&bm_core::eval_prop(self.proj, c, l, p, t)),
                bm_core::Node::Group(x) => self.hash_group(c, l, x, t, h)?,
            }
        }
        Some(())
    }
    /// Waktu sumber footage/komposisi, termasuk time remap.
    pub fn source_time(&self, c: &Comp, l: &Layer, t: f64) -> f64 {
        if l.remap {
            if let Some(g) = l.root.child("remap") {
                return self.params(c, l, g, t).n("time");
            }
        }
        let lt = l.local(t);
        if l.stretch < 0. {
            // Mundur: waktu lokal negatif dihitung dari ujung sumber.
            if let LayerKind::Item(i) = l.kind {
                return self.proj.item_size(i).map_or(lt, |s| s.1 + lt);
            }
        }
        lt
    }

    /// Isi layer dalam ruang layer: sumber → mask → efek. `until` membatasi jumlah efek.
    pub fn layer_content(&self, c: &Comp, l: &Layer, mut t: f64, s: f32, depth: u32, until: Option<usize>) -> Option<Arc<Buf>> {
        if depth > MAX_DEPTH {
            return None;
        }
        if l.fx_on {
            if let Some(f) = fx::posterize_fps(l, |g| self.params(c, l, g, t).n("fps")) {
                let f = f.max(0.1);
                t = l.to_comp((l.local(t) * f + 1e-6).floor() / f);
            }
        }
        let key = if until.is_none() { self.fingerprint(c, l, t, s) } else { None };
        if let Some(b) = key.and_then(|k| self.cache.get(k)) {
            return Some(b);
        }
        let grp = |k: &str| l.root.child(k).map(|g| self.params(c, l, g, t));
        let mut b: Arc<Buf> = match &l.kind {
            LayerKind::Item(i) => match &self.proj.item(*i)?.kind {
                ItemKind::Footage(f) => {
                    let st = self.source_time(c, l, t);
                    if f.dur > 0. && !(-1e-6..f.dur + 1e-6).contains(&st) {
                        return None;
                    }
                    self.media.frame(f, st.max(0.))?
                }
                ItemKind::Comp(x) => {
                    let st = self.source_time(c, l, t);
                    if !(-1e-6..x.dur + 1e-6).contains(&st) {
                        return None;
                    }
                    // Tepat di ujung durasi tetap menampilkan frame terakhir.
                    Arc::new(self.comp(x, st.min(x.dur - 0.5 / x.fps).max(0.), s, depth + 1))
                }
                ItemKind::Folder => return None,
            },
            LayerKind::Solid => {
                let g = grp("source")?;
                let (z, k) = (g.v2("size"), if l.adjustment { [1.; 4] } else { g.c("color") });
                let (w, h) = ((z[0] as f32 * s).round().clamp(1., 16_000.) as usize, (z[1] as f32 * s).round().clamp(1., 16_000.) as usize);
                let mut b = Buf::new(w, h, s);
                b.px.fill(buf::premul(k, 1.));
                Arc::new(b)
            }
            LayerKind::Shape => Arc::new(vector::raster(&vector::shape_draws(&grp("contents")?), s)?),
            LayerKind::Text => Arc::new(text::render(&grp("text")?, l.root.child("animators"), s)?),
            _ => return None,
        };
        if l.masks().any(|m| m.enabled) {
            b = Arc::new(self.masks((*b).clone(), c, l, t));
        }
        if l.fx_on && !l.adjustment && l.effects().any(|e| e.enabled && !e.kind.ends_with("ctl")) {
            let src = Arc::try_unwrap(b).unwrap_or_else(|b| (*b).clone());
            b = Arc::new(self.effects(src, c, l, t, depth, until));
        }
        if let Some(k) = key {
            // Footage tanpa olahan sudah di-cache oleh modul media.
            if !matches!(l.kind, LayerKind::Item(_)) || l.masks().next().is_some() || l.effects().next().is_some() {
                self.cache.put(k, b.clone());
            }
        }
        Some(b)
    }
    fn effects(&self, mut b: Buf, c: &Comp, l: &Layer, t: f64, depth: u32, until: Option<usize>) -> Buf {
        let size = self.proj.layer_size(c, l);
        // Teks dan shape berpusat di titik nol; efek melihatnya di tengah bidang seukuran komposisi.
        let off = if matches!(l.kind, LayerKind::Shape | LayerKind::Text) { [size[0] / 2., size[1] / 2.].map(|v| (v as f32 * b.scale).round() as i32) } else { [0; 2] };
        b.ox += off[0];
        b.oy += off[1];
        for (i, g) in l.effects().enumerate() {
            if until.is_some_and(|u| i >= u) {
                break;
            }
            if g.enabled && b.w > 0 && b.h > 0 {
                b = fx::apply(b, &self.params(c, l, g, t), &fx::Ctx { r: self, comp: c, layer: l, t, size, depth, index: i });
            }
        }
        b.ox -= off[0];
        b.oy -= off[1];
        b
    }
    fn masks(&self, mut b: Buf, c: &Comp, l: &Layer, t: f64) -> Buf {
        let mut acc: Option<Vec<f32>> = None;
        for g in l.masks().filter(|g| g.enabled) {
            let p = self.params(c, l, g, t);
            let mode = p.i("mode");
            let Value::Path(path) = p.get("path") else { continue };
            if mode == 4 || path.pts.len() < 2 {
                continue;
            }
            let path = bm_core::BPath { closed: true, ..path };
            let s = b.scale;
            let (fe, ex, op, inv) = (p.f("feather") * s, p.f("expansion"), p.f("opacity") / 100., p.b("invert"));
            let mut m = b.like();
            if let Some(sk) = vector::to_skia(&[path]) {
                let clip = [b.ox, b.oy, b.ox + b.w as i32, b.oy + b.h as i32];
                let tf = Transform::from_scale(s, s);
                let mut put = |cov: Option<(i32, i32, tiny_skia::Mask)>, add: bool| {
                    let Some((x, y, k)) = cov else { return };
                    let (w, d) = (k.width() as usize, k.data());
                    for j in 0..k.height() as usize {
                        let r = (j + (y - b.oy) as usize) * b.w + (x - b.ox) as usize;
                        for i in 0..w {
                            let v = d[j * w + i] as f32 / 255.;
                            let q = &mut m.px[r + i][3];
                            *q = if add { q.max(v) } else { q.min(1. - v) };
                        }
                    }
                };
                put(vector::coverage(&sk, FillRule::Winding, tf, Some(clip)), true);
                if ex.abs() > 0.01 {
                    let st = Stroke { width: ex.abs() * 2., line_join: LineJoin::Round, ..Default::default() };
                    if let Some(o) = vector::stroke(&sk, &st) {
                        put(vector::coverage(&o, FillRule::Winding, tf, Some(clip)), ex > 0.);
                    }
                }
            }
            if fe > 0.1 {
                m = buf::gauss(&m, fe / 2., fe / 2., true);
            }
            let val = |i: usize| (if inv { 1. - m.px[i][3] } else { m.px[i][3] }) * op;
            // Mask pertama bertipe Subtract mulai dari layer penuh.
            let a = acc.get_or_insert_with(|| vec![if mode == 0 { 0. } else { 1. }; b.px.len()]);
            a.par_iter_mut().enumerate().for_each(|(i, a)| {
                let v = val(i);
                *a = match mode { 0 => *a + v - *a * v, 1 => *a * (1. - v), 2 => *a * v, _ => (*a - v).abs() };
            });
        }
        if let Some(a) = acc {
            b.px.par_iter_mut().zip(a).for_each(|(p, a)| *p = mul(*p, a));
        }
        b
    }

    // ---------- Audio ----------
    /// Campuran audio komposisi mulai `t0`, stereo.
    pub fn audio(&self, cid: u64, t0: f64, n: usize, rate: u32) -> Vec<[f32; 2]> {
        self.proj.comp(cid).map_or(vec![[0.; 2]; n], |c| self.comp_audio(c, t0, n, rate, 0))
    }
    fn comp_audio(&self, c: &Comp, t0: f64, n: usize, rate: u32, depth: u32) -> Vec<[f32; 2]> {
        let mut out = vec![[0f32; 2]; n];
        if depth > MAX_DEPTH {
            return out;
        }
        let solo = c.layers.iter().any(|l| l.solo);
        for l in c.layers.iter().filter(|l| l.audio && (!solo || l.solo)) {
            for (o, v) in out.iter_mut().zip(self.layer_audio(c, l, t0, n, rate, depth)) {
                o[0] += v[0];
                o[1] += v[1];
            }
        }
        out
    }
    pub fn layer_audio(&self, c: &Comp, l: &Layer, t0: f64, n: usize, rate: u32, depth: u32) -> Vec<[f32; 2]> {
        let mut out = vec![[0f32; 2]; n];
        let LayerKind::Item(i) = l.kind else { return out };
        let r = rate as f64;
        let (a, z) = ((((l.tin - t0) * r).ceil().max(0.) as usize).min(n), (((l.tout - t0) * r).ceil().max(0.) as usize).min(n));
        if a >= z {
            return out;
        }
        let at = |k: usize| self.source_time(c, l, t0 + k as f64 / r);
        // Waktu sumber dianggap linear dalam blok kecil supaya time remap tetap akurat.
        const B: usize = 512;
        match self.proj.item(i).map(|x| &x.kind) {
            Some(ItemKind::Footage(f)) if f.has_audio => {
                let Some(au) = self.media.audio(f) else { return out };
                for s in (a..z).step_by(B) {
                    let e = (s + B).min(z);
                    let (u, v) = (at(s), at(e));
                    for k in s..e {
                        let x = (u + (v - u) * (k - s) as f64 / (e - s) as f64) * au.rate as f64;
                        if x < 0. {
                            continue;
                        }
                        let (j, fr) = (x as usize, x.fract() as f32);
                        if let (Some(p), Some(q)) = (au.data.get(j), au.data.get(j + 1)) {
                            out[k] = [p[0] + (q[0] - p[0]) * fr, p[1] + (q[1] - p[1]) * fr];
                        }
                    }
                }
            }
            Some(ItemKind::Comp(x)) if !l.remap && (l.stretch - 100.).abs() < 1e-6 => {
                let v = self.comp_audio(x, at(a), z - a, rate, depth + 1);
                out[a..z].copy_from_slice(&v);
            }
            _ => return out,
        }
        if let Some(g) = l.root.child("audio") {
            for s in (a..z).step_by(B) {
                let e = (s + B).min(z);
                let g = |k: usize| {
                    let p = self.params(c, l, g, t0 + k as f64 / r);
                    let (v, pan) = (p.f("level"), p.f("pan") / 100.);
                    let v = if v <= -95.9 { 0. } else { 10f32.powf(v / 20.) };
                    [v * (1. - pan).min(1.), v * (1. + pan).min(1.)]
                };
                let (p, q) = (g(s), g(e));
                for (k, o) in out[s..e].iter_mut().enumerate() {
                    let f = k as f32 / (e - s) as f32;
                    o[0] *= p[0] + (q[0] - p[0]) * f;
                    o[1] *= p[1] + (q[1] - p[1]) * f;
                }
            }
        }
        out
    }
}

struct Material {
    amb: f32,
    dif: f32,
    spec: f32,
    shin: f32,
}
fn light(q: Px, ls: &[Light], m: &Material, w: DVec3, n: DVec3, eye: DVec3) -> Px {
    let (mut d, mut sp) = ([0f32; 3], [0f32; 3]);
    let v = (eye - w).normalize_or_zero();
    // Layer dua sisi: normal selalu menghadap kamera.
    let n = if n.dot(v) < 0. { -n } else { n };
    for l in ls {
        if l.kind == 0 {
            (0..3).for_each(|i| d[i] += l.col[i] * m.amb);
            continue;
        }
        let to = if l.kind == 3 { -l.dir } else { l.pos - w };
        let dist = to.length();
        let u = to.normalize_or_zero();
        let mut k = 1.;
        if l.kind == 2 {
            let c = (-u).dot(l.dir);
            k = buf::smooth(l.cone.1 as f32, l.cone.0.max(l.cone.1 + 1e-4) as f32, c as f32);
        }
        if l.radius > 0. && l.kind != 3 {
            k *= (1. - (dist / l.radius) as f32).max(0.).powi(2);
        }
        let df = u.dot(n).max(0.) as f32 * m.dif * k;
        let hf = (u + v).normalize_or_zero().dot(n).max(0.) as f32;
        let s = if m.spec > 0. { hf.powf(m.shin * 2.) * m.spec * k } else { 0. };
        for i in 0..3 {
            d[i] += l.col[i] * df;
            sp[i] += l.col[i] * s;
        }
    }
    [(q[0] * d[0] + sp[0] * q[3]).clamp(0., q[3].max(1.)), (q[1] * d[1] + sp[1] * q[3]).clamp(0., q[3].max(1.)), (q[2] * d[2] + sp[2] * q[3]).clamp(0., q[3].max(1.)), q[3]]
}
fn corners(b: &Buf) -> [[f64; 2]; 4] {
    let s = b.scale as f64;
    let (x0, y0, x1, y1) = (b.ox as f64 / s, b.oy as f64 / s, (b.ox + b.w as i32) as f64 / s, (b.oy + b.h as i32) as f64 / s);
    [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}
fn apply(h: DMat3, p: [f64; 2]) -> Option<[f64; 2]> {
    let v = h * DVec3::new(p[0], p[1], 1.);
    (v.z > 1e-3).then(|| (v.xy() / v.z).to_array())
}
use glam::Vec3Swizzles;
/// Piksel kanvas per piksel layer di sekitar titik `p`.
fn density(h: DMat3, p: [f64; 2]) -> f64 {
    let (Some(o), Some(a), Some(b)) = (apply(h, p), apply(h, [p[0] + 1., p[1]]), apply(h, [p[0], p[1] + 1.])) else { return 1. };
    (a[0] - o[0]).hypot(a[1] - o[1]).max((b[0] - o[0]).hypot(b[1] - o[1]))
}

/// Semua id item yang dibutuhkan sebuah komposisi.
pub fn dependencies(p: &Project, cid: u64) -> Vec<u64> {
    let mut out = vec![cid];
    let mut i = 0;
    while i < out.len() {
        if let Some(c) = p.comp(out[i]) {
            for l in &c.layers {
                if let LayerKind::Item(x) = l.kind {
                    if !out.contains(&x) {
                        out.push(x);
                    }
                }
            }
        }
        i += 1;
    }
    out
}
