//! Efek unggulan: partikel 3D, flare berlapis, pengubah kecepatan, dan keluarga cahaya.
use crate::buf::*;
use crate::fx::{at_time, draw_sprites, other, pad_for, Ctx, Sprite};
use crate::fx3::{add, canvas, fbm, light, lines};
use crate::Buf;
use bm_core::eval::{camera_view, CameraView, Params};
use bm_core::noise::{hash, noise3, rnd};
use bm_core::LayerKind;
use glam::Vec3;
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

pub fn time_dependent(k: &str) -> bool {
    matches!(k, "fx.formula" | "fx.emitter" | "fx.flares" | "fx.retimer" | "fx.leak" | "fx.edgerays" | "fx.lighttrans") || crate::fx5::time_dependent(k)
}
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let lt = cx.layer.local(cx.t);
    match p.group.kind.as_str() {
        "fx.emitter" => emitter(b, p, cx),
        "fx.flares" => crate::flare::draw(b, p, cx, lt),
        "fx.retimer" => retimer(b, p, cx),
        "fx.stack" => stack(b, p, cx),
        "fx.formula" => crate::formula::apply(b, p, cx),
        "fx.starglow" => starglow(b, p),
        "fx.spectral" => spectral(b, p),
        "fx.edgerays" => edgerays(b, p, lt),
        "fx.leak" => leak(b, p, cx, lt),
        "fx.skin" => skin(b, p),
        "fx.lighttrans" => lighttrans(b, p, lt),
        _ => crate::fx5::apply(b, p, cx),
    }
}

// ---------- Partikel 3D ----------
/// Titik dunia ke piksel buffer, beserta skala perspektif dan kedalamannya.
pub(crate) struct Eye {
    pub cam: Option<CameraView>,
    pub mid: [f32; 2],
    /// Letak kiri atas buffer dan skalanya.
    o: [f32; 2],
    s: f32,
    pub f: f32,
}
impl Eye {
    pub fn new(cx: &Ctx, camera: bool, s: f32, org: [i32; 2]) -> Eye {
        let z = cx.size.map(|v| v as f32);
        Eye { cam: camera.then(|| camera_view(cx.r.proj, cx.comp, cx.t)), mid: [z[0] / 2., z[1] / 2.], o: [-org[0] as f32, -org[1] as f32], s, f: z[0] * 50. / 36. }
    }
    pub fn see(&self, q: Vec3) -> Option<([f32; 2], f32, f32)> {
        match &self.cam {
            Some(c) => {
                let v = c.view.transform_point3(q.as_dvec3());
                if v.z < 1. { return None }
                let k = (c.zoom / v.z) as f32;
                Some(([(c.center[0] as f32 + v.x as f32 * k) * self.s + self.o[0], (c.center[1] as f32 + v.y as f32 * k) * self.s + self.o[1]], k, v.z as f32))
            }
            None => {
                let z = self.f + q.z;
                if z < 1. { return None }
                let k = self.f / z;
                Some(([(self.mid[0] + (q.x - self.mid[0]) * k) * self.s + self.o[0], (self.mid[1] + (q.y - self.mid[1]) * k) * self.s + self.o[1]], k, z))
            }
        }
    }
    /// Garis tengah kabur di luar fokus, dalam piksel buffer.
    fn blur(&self, z: f32) -> f32 {
        self.cam.and_then(|c| c.dof).map_or(0., |(f, a)| (a as f32 * (z - f as f32).abs() / z.max(1.) * self.s).min(200.))
    }
}
fn curve(ty: usize, u: f32) -> f32 {
    match ty {
        1 => 1. - u,
        2 => u,
        3 => (u * PI).sin().max(0.),
        4 => smooth(0., 0.12, u) * (1. - smooth(0.7, 1., u)),
        5 => (1. - u).powi(3),
        _ => 1.,
    }
}
#[derive(Clone, Copy)]
struct Part {
    q: Vec3,
    v: Vec3,
    age: f32,
    u: f32,
    id: u64,
    col: [f32; 3],
}
type Line = ([f32; 2], [f32; 2], f32, Px);
/// Daftar gambar partikel, berurutan dari belakang; digambar CPU atau GPU.
#[derive(Default)]
pub(crate) struct Draws {
    pub lines: Vec<Line>,
    pub dots: Vec<Sprite>,
    pub tex: Vec<(Arc<Buf>, Vec<Quad>)>,
    pub add: bool,
}
fn emitter(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    draw(b, p, cx, emit)
}
/// Gambar daftar partikel di atas (atau tanpa) isi layer.
pub(crate) fn draw(b: Buf, p: &Params, cx: &Ctx, emit: impl Fn(&Params, &Ctx, f32, [i32; 2]) -> Draws) -> Buf {
    let mut b = { let q = canvas(b, cx); if p.b("over") { q } else { q.like() } };
    let d = emit(p, cx, b.scale, [b.ox, b.oy]);
    lines(&mut b, &d.lines, d.add);
    draw_sprites(&mut b, &d.dots);
    for (t, q) in &d.tex { sprites(&mut b, t, q, d.add) }
    b
}
/// Kelahiran satu partikel anak.
#[derive(Clone, Copy)]
struct Birth {
    id: u64,
    t: f64,
    q: Vec3,
    v: Vec3,
    col: [f32; 3],
}
/// Keadaan partikel di suatu umur.
type State = (f32, Vec3, Vec3);
const DT: f32 = 1. / 30.;
/// Satu sistem partikel dengan semua parameternya sudah dibaca.
struct System {
    lt: f64,
    rate: f64,
    life: f64,
    lr: f32,
    kind: usize,
    size3: Vec3,
    sd: u64,
    sp: f32,
    spr: f32,
    dirm: usize,
    yaw: f32,
    pitch: f32,
    cone: f32,
    force: Vec3,
    drag: f32,
    turb: [f32; 3],
    floor: Option<(f32, f32)>,
    field: Option<(Vec3, f32, f32, f32, bool)>,
    grain: Vec<([f32; 2], [f32; 3])>,
    /// Titik acak di permukaan model 3D: letak, arah luar, warna bahan.
    skin: Vec<(Vec3, Vec3, [f32; 3])>,
    fluid: bool,
    /// Semua partikel lahir bersamaan di awal layer.
    burst: bool,
    shift: [f32; 2],
    warm: f64,
    /// Letak pemancar tiap 1/60 detik sejak `t0`; beberapa pemancar bila sumbernya cahaya.
    track: Vec<(Vec<Vec3>, [f32; 3])>,
    t0: f64,
    inherit: f32,
    c: [Px; 3],
    cm: usize,
    grad: Vec<(f32, [f32; 3])>,
    first: i64,
    last: i64,
    births: Option<Vec<Birth>>,
    /// Bagian warna anak yang diambil dari induknya.
    c_mix: f32,
}
/// Menyebar rata pada bidang tegak lurus arah pemancar.
fn around(u: Vec3, w: Vec3, a: f32) -> Vec3 {
    u * a.cos() + w * a.sin()
}
impl System {
    fn new(p: &Params, cx: &Ctx, s: f32) -> Option<System> {
        let src = other(cx, p, "layer", s);
        let lt = cx.layer.local(cx.t);
        let (rate, life, lr) = (p.n("rate").max(0.), p.n("life").max(0.03), p.f("life_r") / 100.);
        let kind = p.i("emitter");
        let warm = p.n("warm").max(0.);
        // Titik layer dipakai sebagai sumber: partikel lahir dari isinya dan mewarisi warnanya.
        let mut grain: Vec<([f32; 2], [f32; 3])> = src.as_ref().map_or_else(Vec::new, |q| {
            let st = ((q.w * q.h / if kind == 7 { 6_000 } else { 60_000 }) as f32).sqrt().ceil().max(1.) as usize;
            (0..q.h).step_by(st).flat_map(|y| (0..q.w).step_by(st).map(move |x| (x, y))).filter_map(|(x, y)| { let c = q.px[y * q.w + x]; (c[3] > 0.4).then(|| { let u = unmul(c); ([(x as f32 + q.ox as f32) / q.scale, (y as f32 + q.oy as f32) / q.scale], [u[0], u[1], u[2]]) }) }).collect()
        });
        // Teks dan shape berpusat di nol; samakan dengan bidang efek.
        let mut shift = { let l = cx.comp.layer(p.n("layer") as u64); if l.is_some_and(|l| matches!(l.kind, LayerKind::Shape | LayerKind::Text)) { let q = cx.r.proj.layer_size(cx.comp, l.unwrap()); [q[0] as f32 / 2., q[1] as f32 / 2.] } else { [0.; 2] } };
        let c = [p.c("c1"), p.c("c2"), p.c("c3")];
        if kind == 6 { shift = [0.; 2]; grain = crate::fx7::mask_points(p, cx, 4.).into_iter().flat_map(|m| m.0).map(|q| (q, [c[0][0], c[0][1], c[0][2]])).collect() }
        if matches!(kind, 4 | 6 | 7) && grain.is_empty() { return None }
        let skin = if kind == 8 { cx.comp.layer(p.n("layer") as u64).and_then(|l| cx.r.skin(cx.comp, l, cx.t, s, cx.depth, p.n("seed") as u64)).unwrap_or_default() } else { vec![] };
        if kind == 8 && skin.is_empty() { return None }
        let (first, last) = (((lt - life * (1. + lr as f64)) * rate).floor().max((-warm * rate).floor()) as i64, (lt * rate).floor() as i64);
        let first = first.max(last - 60_000);
        let burst = p.i("behave") == 1;
        let (first, last) = if burst { if lt > life * (1. + lr as f64) + 1e-6 { return None } (0, rate.min(60_000.) as i64 - 1) } else { (first, last) };
        let t0 = if burst { 0. } else { first as f64 / rate.max(1e-6) };
        let steps = ((lt - t0).max(0.) * 60.).ceil() as usize + 1;
        // Posisi pemancar berubah saat dianimasikan; dihitung per 1/60 detik lalu dipakai bersama.
        let track = if kind == 5 {
            cx.comp.layers.iter().filter(|l| l.kind == LayerKind::Light && l.visible).filter_map(|l| {
                let g = l.root.child("light")?;
                let q = cx.r.params(cx.comp, l, g, cx.t);
                if q.i("type") == 0 { return None }
                let c = q.c("color");
                let still = !l.root.child("transform").is_some_and(|g| { let mut a = false; g.visit(&mut |_, p| a |= p.animated() || p.expr.is_some()); a }) && l.parent.is_none();
                let at = |t: f64| bm_core::eval::layer_matrix(cx.r.proj, cx.comp, l, t).transform_point3(glam::DVec3::ZERO).as_vec3();
                Some((if still { vec![at(cx.t)] } else { (0..=steps).map(|i| at(cx.t - lt + (t0 + i as f64 / 60.).max(0.))).collect() }, [c[0], c[1], c[2]]))
            }).collect()
        } else {
            let moving = p.group.prop("pos").is_some_and(|q| q.animated() || q.expr.is_some());
            let at = |t: f64| { let q = Params { t: cx.t - lt + t, ..*p }; let a = q.v2("pos"); Vec3::new(a[0] as f32, a[1] as f32, q.f("z")) };
            vec![(if moving { (0..=steps).map(|i| at((t0 + i as f64 / 60.).max(0.))).collect() } else { vec![at(lt)] }, [c[0][0], c[0][1], c[0][2]])]
        };
        if track.is_empty() { return None }
        let w = p.get("wind").v3();
        let v3 = |k: &str| Vec3::from(p.get(k).v3().map(|v| v as f32));
        Some(System {
            lt, rate, life, lr, kind, size3: v3("area"), sd: p.n("seed") as u64, sp: p.f("speed"), spr: p.f("speed_r") / 100., dirm: p.i("dir"),
            yaw: p.f("yaw").to_radians(), pitch: p.f("pitch").to_radians(), cone: p.f("spread").to_radians() * 0.5,
            force: Vec3::new(w[0] as f32, w[1] as f32 + p.f("gravity"), w[2] as f32), drag: p.f("drag").max(0.), turb: [p.f("turb"), p.f("turb_size").max(1.), p.f("turb_speed")],
            floor: p.b("floor").then(|| (p.f("floor_y"), p.f("bounce") / 100.)),
            field: p.b("field").then(|| (v3("f_pos"), p.f("f_radius").max(1.), p.f("f_force"), p.f("f_swirl"), p.b("f_hard"))),
            grain, skin, fluid: p.i("turb_type") == 1, burst, shift, warm, track, t0, inherit: p.f("inherit") / 100., c, cm: p.i("color_mode"), grad: bm_core::value::gradient(p.get("grad").text()), first, last, births: None, c_mix: 0.,
        })
    }
    fn place(&self, k: usize, t: f64) -> Vec3 {
        let v = &self.track[k].0;
        if v.len() < 2 { return v[0] }
        let f = ((t - self.t0) * 60.).max(0.) as f32;
        let i = (f as usize).min(v.len() - 2);
        v[i].lerp(v[i + 1], f - i as f32)
    }
    fn count(&self) -> (i64, i64) {
        self.births.as_ref().map_or((self.first, self.last), |b| (0, b.len() as i64 - 1))
    }
    fn id(&self, i: i64) -> u64 {
        self.births.as_ref().map_or_else(|| hash(self.sd ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)), |b| b[i as usize].id)
    }
    fn span(&self, id: u64) -> f32 {
        (self.life as f32 * (1. - self.lr * rnd(id, 0) as f32)).max(0.03)
    }
    fn born(&self, i: i64) -> f64 {
        self.births.as_ref().map_or_else(|| if self.burst { 0. } else { i as f64 / self.rate }, |b| b[i as usize].t)
    }
    /// Letak, laju, dan warna saat lahir.
    fn start(&self, i: i64, id: u64) -> (Vec3, Vec3, [f32; 3]) {
        let r = |k: u64| rnd(id, k) as f32;
        let r2 = |k: u64| r(k) * 2. - 1.;
        let born = self.born(i);
        let kid = self.births.as_ref().map(|b| b[i as usize]);
        let tr = if self.track.len() > 1 { (id >> 9) as usize % self.track.len() } else { 0 };
        let o = kid.map_or_else(|| self.place(tr, born), |k| k.q);
        let ball = || { let (z, a, m) = (r2(1), r(2) * TAU, r(3).cbrt()); let k = (1. - z * z).max(0.).sqrt(); Vec3::new(k * a.cos(), k * a.sin(), z) * m };
        let (size3, shift, grain) = (self.size3, self.shift, &self.grain);
        let mut col = [1.; 3];
        let (q, out) = if let Some(k) = kid { col = k.col; (o, Vec3::ZERO) } else { match self.kind {
            1 => { let d = Vec3::new(r2(1) * size3[0], r2(2) * size3[1], r2(3) * size3[2]) * 0.5; (o + d, d) }
            2 => { let d = ball(); (o + d * size3 * 0.5, d) }
            3 => { let a = r(1) * TAU; let d = Vec3::new(a.cos(), a.sin(), 0.); (o + d * size3 * 0.5, d) }
            4 | 6 => { let g = grain[(id >> 7) as usize % grain.len()]; col = g.1; let j = if self.kind == 6 { 0.4 } else { 1. }; (Vec3::new(g.0[0] + shift[0] + r2(1) * j, g.0[1] + shift[1] + r2(2) * j, o.z + r2(3) * size3[2] * 0.5), Vec3::new(r2(4), r2(5), r2(6))) }
            7 => { let g = grain[(i.unsigned_abs() as usize).wrapping_mul(7919) % grain.len()]; col = g.1; (Vec3::new(g.0[0] + shift[0], g.0[1] + shift[1], o.z), Vec3::new(r2(4), r2(5), r2(6))) }
            5 => { col = self.track[tr].1; (o, Vec3::ZERO) }
            8 => { let g = self.skin[(id >> 7) as usize % self.skin.len()]; col = g.2; (g.0, g.1) }
            _ => (o, Vec3::ZERO),
        } };
        let dir = match self.dirm {
            0 => { let (z, a) = (r2(11), r(12) * TAU); let k = (1. - z * z).max(0.).sqrt(); Vec3::new(k * a.cos(), k * a.sin(), z) }
            5 => -out.normalize_or(Vec3::new(r2(11), r2(12), r2(13)).normalize_or(Vec3::Y)),
            2 => out.normalize_or(Vec3::new(r2(11), r2(12), r2(13)).normalize_or(Vec3::Y)),
            _ => {
                // Kerucut di sekitar arah; sebaran merata di permukaan bola.
                let (yaw, pitch) = (self.yaw, self.pitch);
                let f = Vec3::new(yaw.sin() * pitch.cos(), -yaw.cos() * pitch.cos(), pitch.sin());
                let (z, a) = (lerp(self.cone.cos(), 1., r(11)), r(12) * TAU);
                let u = f.any_orthonormal_vector();
                let w = f.cross(u);
                if self.dirm == 4 { around(u, w, a) } else { (if self.dirm == 3 && r(13) < 0.5 { -1. } else { 1. }) * (f * z + (u * a.cos() + w * a.sin()) * (1. - z * z).max(0.).sqrt()) }
            }
        };
        let mut v = dir * self.sp * (1. - self.spr * r(14));
        if let Some(k) = kid { v += k.v }
        else if self.inherit != 0. && self.track[tr].0.len() > 1 { v += (self.place(tr, born) - self.place(tr, born - 1. / 60.)) * 60. * self.inherit }
        (q, v, col)
    }
    /// Gerakkan partikel sampai umur `age`; `log` menerima keadaan tiap langkah, `hit` tiap pantulan.
    fn fly(&self, id: u64, born: f64, mut q: Vec3, mut v: Vec3, age: f32, mut log: Option<&mut Vec<State>>, mut hit: Option<&mut Vec<State>>) -> (Vec3, Vec3) {
        let k = 1. - self.drag * 0.3 * rnd(id, 15) as f32;
        let [turb, tsz, tev] = self.turb;
        let mut t = 0.;
        while t < age {
            if let Some(l) = &mut log { l.push((t, q, v)) }
            let h = DT.min(age - t);
            let mut a = self.force - v * self.drag * k;
            if turb != 0. {
                let g = q / tsz;
                let e = (born as f32 + t) * tev;
                // Tiga medan derau yang saling digeser; partikel berdekatan bergerak bersama seperti asap.
                if self.fluid {
                    // Medan tanpa sumber (curl): partikel terseret arus berpusar seperti cairan atau asap tebal.
                    let f = |q: Vec3| Vec3::new(noise3(q.x, q.y, q.z + e, 11), noise3(q.x + 37.2, q.y, q.z + e, 12), noise3(q.x, q.y + 71.9, q.z + e, 13));
                    let d = 0.08;
                    let (x, y, z) = ((f(g + Vec3::X * d) - f(g - Vec3::X * d)) / (2. * d), (f(g + Vec3::Y * d) - f(g - Vec3::Y * d)) / (2. * d), (f(g + Vec3::Z * d) - f(g - Vec3::Z * d)) / (2. * d));
                    a += (Vec3::new(y.z - z.y, z.x - x.z, x.y - y.x) * turb * 1.2 - v) * 2.2;
                } else { a += Vec3::new(noise3(g.x, g.y, g.z + e, 11), noise3(g.x + 37.2, g.y, g.z + e, 12), noise3(g.x, g.y + 71.9, g.z + e, 13)) * turb * smooth(0., 0.4, t); }
            }
            if let Some((c, r, f, sw, _)) = self.field {
                let d = q - c;
                let n = d.normalize_or_zero();
                let w = 1. - smooth(0., 1., d.length() / r);
                a += n * f * w + Vec3::Z.cross(n) * sw * w;
            }
            // Rata-rata laju awal dan akhir: jatuh bebas tepat pada berapa pun fps.
            q += (v + a * h * 0.5) * h;
            v += a * h;
            if let Some((c, r, _, _, true)) = self.field {
                let d = q - c;
                if d.length() < r { let n = d.normalize_or(Vec3::NEG_Y); q = c + n * r; let i = v.dot(n); if i < 0. { v -= n * i * 1.3 } }
            }
            if let Some((fy, bounce)) = self.floor {
                if q.y > fy && v.y > 0. {
                    q.y = fy - (q.y - fy) * bounce;
                    if v.y > 25. { if let Some(l) = &mut hit { l.push((t + h, Vec3::new(q.x, fy, q.z), v)) } }
                    v.y = -v.y * bounce;
                    v.x *= 0.85;
                    v.z *= 0.85;
                    if v.y.abs() < 12. { v.y = 0.; q.y = q.y.min(fy) }
                }
            }
            t += h;
        }
        if let Some(l) = &mut log { l.push((age, q, v)) }
        (q, v)
    }
    fn color(&self, id: u64, u: f32, v: Vec3, col: [f32; 3]) -> [f32; 3] {
        let c = &self.c;
        match self.cm {
            0 => { let (a, z, f) = if u < 0.5 { (c[0], c[1], u * 2.) } else { (c[1], c[2], u * 2. - 1.) }; std::array::from_fn(|i| lerp(a[i], z[i], f)) }
            1 => { let k = c[(rnd(id, 20) as f32 * 2.999) as usize]; [k[0], k[1], k[2]] }
            2 => if matches!(self.kind, 4 | 5 | 7 | 8) || self.births.is_some() { col } else { [c[0][0], c[0][1], c[0][2]] },
            4 => bm_core::value::gradient_at(&self.grad, u),
            5 => bm_core::value::gradient_at(&self.grad, rnd(id, 20) as f32),
            // Cepat = panas.
            _ => { let f = smooth(0., self.sp.max(1.) * 1.2, v.length()); std::array::from_fn(|i| lerp(c[2][i], c[0][i], f)) }
        }
    }
    /// Partikel ke-`i`, `back` detik sebelum sekarang; dipakai juga untuk jejak.
    fn sim(&self, i: i64, back: f32) -> Option<Part> {
        let id = self.id(i);
        let life = self.span(id);
        let born = self.born(i);
        let age = (self.lt - born) as f32 - back;
        if age < 0. || (self.lt - born) as f32 > life { return None }
        let (q, v, col) = self.start(i, id);
        let (q, v) = self.fly(id, born, q, v, age, None, None);
        let u = age / life;
        let c = self.color(id, u, v, col);
        let c = if self.births.is_some() && self.cm != 2 { let k = self.c_mix; std::array::from_fn(|i| lerp(c[i], col[i], k)) } else { c };
        Some(Part { q, v, age, u, id, col: c })
    }
    /// Kelahiran anak dari sistem ini. `how`: 1 sepanjang lintasan, 2 saat mati, 3 saat memantul.
    fn children(&self, how: usize, per: usize, sd: u64, life: f64, vel: f32) -> Vec<Birth> {
        if self.rate <= 0. { return vec![] }
        let reach = life + self.life * (1. + self.lr as f64);
        let first = if self.burst { 0 } else { (((self.lt - reach) * self.rate).floor().max((-self.warm * self.rate).floor()) as i64).max(self.last - 20_000) };
        let mut v: Vec<Birth> = (first..=self.last).into_par_iter().flat_map_iter(|i| {
            let id = self.id(i);
            let (span, born) = (self.span(id), self.born(i));
            let age = ((self.lt - born) as f32).min(span);
            let mut out = vec![];
            if age <= 0. { return out }
            let (q, v, col) = self.start(i, id);
            let kid = |j: usize, t: f32, q: Vec3, v: Vec3, u: f32| Birth { id: hash(sd ^ id.wrapping_add((j as u64 + 1).wrapping_mul(0xD6E8_FEB8_6659_FD93))), t: born + t as f64, q, v: v * vel, col: self.color(id, u, v, col) };
            let now = self.lt - born;
            match how {
                1 => {
                    let mut log = vec![];
                    self.fly(id, born, q, v, age, Some(&mut log), None);
                    for j in 0..per {
                        let t = (j as f32 + rnd(id, 300 + j as u64) as f32) / per as f32 * span;
                        if t > age || now - t as f64 > life { continue }
                        let k = log.partition_point(|s| s.0 <= t).max(1) - 1;
                        let (a, z) = (log[k], log[(k + 1).min(log.len() - 1)]);
                        let f = ((t - a.0) / (z.0 - a.0).max(1e-6)).clamp(0., 1.);
                        out.push(kid(j, t, a.1.lerp(z.1, f), a.2.lerp(z.2, f), t / span));
                    }
                }
                2 => if now >= span as f64 && now - span as f64 <= life { let (q, v) = self.fly(id, born, q, v, span, None, None); for j in 0..per { out.push(kid(j, span, q, v, 1.)) } },
                _ => { let mut hit = vec![]; self.fly(id, born, q, v, age, None, Some(&mut hit)); for (n, h) in hit.iter().take(4).enumerate() { if now - h.0 as f64 <= life { for j in 0..per { out.push(kid(n * 1000 + j, h.0, h.1, Vec3::new(h.2.x, -h.2.y.abs(), h.2.z), h.0 / span)) } } } }
            }
            out
        }).collect();
        v.truncate(60_000);
        v
    }
}
pub(crate) fn emit(p: &Params, cx: &Ctx, s: f32, org: [i32; 2]) -> Draws {
    let mut out = Draws { add: p.i("blend") == 0, ..Default::default() };
    let mut deep = vec![];
    let main = System::new(p, cx, s);
    if let Some(m) = &main { show(m, p, cx, s, org, &mut out, &mut deep) }
    for g in p.group.groups().filter(|g| g.enabled && g.kind == "part.system") {
        let q = Params { group: g, ..*p };
        let Some(mut k) = System::new(&q, cx, s) else { continue };
        let how = q.i("parent");
        if how > 0 {
            let Some(m) = &main else { continue };
            k.births = Some(m.children(how, q.i("per").clamp(1, 500), k.sd ^ g.uid.wrapping_mul(0x9E37) ^ 0xC41D, k.life, q.f("child_vel") / 100.));
            k.c_mix = q.f("child_col") / 100.;
            if k.births.as_ref().is_some_and(|b| b.is_empty()) { continue }
        }
        show(&k, &q, cx, s, org, &mut out, &mut deep);
    }
    // Titik dari semua sistem diurutkan bersama supaya saling menutupi dengan benar.
    if p.group.groups().any(|g| g.kind == "part.system") { deep.par_sort_by(|a: &(f32, Sprite), b| b.0.total_cmp(&a.0)) }
    out.dots = deep.into_iter().map(|d| d.1).collect();
    out
}
/// Bayangan antarpartikel: kepadatan dikumpulkan di petak 3D, lalu tiap partikel meredup menurut yang menghalangi cahayanya.
fn darken(v: &mut [Part], p: &Params, cx: &Ctx, k: f32) {
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for q in v.iter() { lo = lo.min(q.q); hi = hi.max(q.q) }
    const N: usize = 40;
    let size = p.f("size").max(0.1);
    let cell = ((hi - lo).max_element() / (N as f32 - 1.)).max(size * 0.5).max(1e-3);
    let at = |q: Vec3| { let u = ((q - lo) / cell).clamp(Vec3::ZERO, Vec3::splat(N as f32 - 1.)); (u.x as usize, u.y as usize, u.z as usize) };
    let mut g = vec![0f32; N * N * N];
    let op = p.f("opacity") / 100.;
    let w = op * (size * 0.8 / cell).powi(2).min(1.);
    for q in v.iter() { let (x, y, z) = at(q.q); g[(z * N + y) * N + x] += w }
    // Cahaya pertama yang bukan ambient; tanpa cahaya, dari kiri atas depan.
    let lamp = cx.comp.layers.iter().filter(|l| l.kind == LayerKind::Light && l.visible && l.active(cx.t)).find_map(|l| { let q = cx.r.params(cx.comp, l, l.root.child("light")?, cx.t); if q.i("type") == 0 { return None } Some(bm_core::eval::layer_matrix(cx.r.proj, cx.comp, l, cx.t).transform_point3(glam::DVec3::ZERO).as_vec3()) });
    let dir = Vec3::new(-0.45, -0.8, -0.4).normalize();
    v.par_iter_mut().for_each(|q| {
        let d = lamp.map_or(dir, |l| (l - q.q).normalize_or(dir));
        // Titik awal digoyang supaya batas petak tidak terlihat.
        let j = rnd(q.id, 41) as f32;
        let mut s = 0.;
        for i in 0..24 {
            let e = q.q + d * cell * (i as f32 + 0.8 + j);
            if e.cmplt(lo - cell).any() || e.cmpgt(hi + cell).any() { break }
            let (x, y, z) = at(e);
            s += g[(z * N + y) * N + x];
        }
        let t = (1. - k) + k * (-s * 0.55).exp();
        q.col = q.col.map(|c| c * t);
    });
}
fn show(sy: &System, p: &Params, cx: &Ctx, s: f32, org: [i32; 2], out: &mut Draws, deep: &mut Vec<(f32, Sprite)>) {
    let (first, last) = sy.count();
    if last < first || (sy.births.is_none() && sy.rate <= 0.) { return }
    let sprite = other(cx, p, "sprite", s.max(0.25));
    let mut parts: Vec<Part> = (first..=last).into_par_iter().filter_map(|i| sy.sim(i, 0.)).collect();
    let dark = p.f("shade") / 100.;
    if dark > 0. && !parts.is_empty() { darken(&mut parts, p, cx, dark) }
    let eye = Eye::new(cx, p.b("camera"), s, org);
    let lut = |k: &str, on: bool| on.then(|| if let bm_core::Value::Curve(c) = p.get(k) { crate::fx::curve_lut(&c) } else { vec![1.; 2] });
    let (size, szr, sc, oc, op) = (p.f("size"), p.f("size_r") / 100., p.i("size_life"), p.i("op_life"), p.f("opacity") / 100.);
    let (sl, ol) = (lut("size_curve", sc == 6), lut("op_curve", oc == 6));
    let over_life = |ty: usize, l: &Option<Vec<f32>>, u: f32| if let Some(l) = l { let q = u.clamp(0., 1.) * (l.len() - 1) as f32; let i = (q as usize).min(l.len() - 2); lerp(l[i], l[i + 1], q - i as f32).max(0.) } else { curve(ty, u) };
    let (shape, add_, spin) = (p.i("shape"), p.i("blend") == 0, p.f("spin").to_radians());
    let (trail, tw, sh, fog) = (p.f("trail"), p.f("trail_w") / 100., p.f("shutter") / 360. / cx.comp.fps.max(1.) as f32, p.f("fog"));
    struct Drawn { z: f32, xy: [f32; 2], r: f32, a: f32, rot: f32, c: [f32; 3], tail: Option<[f32; 2]> }
    let mut v: Vec<Drawn> = parts.par_iter().filter_map(|q| {
        let (xy, k, z) = eye.see(q.q)?;
        let r0 = size * (1. - szr * rnd(q.id, 30) as f32) * over_life(sc, &sl, q.u) * k * s * 0.5;
        let blur = eye.blur(z) * 0.5;
        let r = r0 + blur;
        // Luas yang membesar karena kabur diimbangi terang yang berkurang.
        let a = op * over_life(oc, &ol, q.u) * (r0 / r.max(1e-3)).powi(2).max(0.002) * if fog > 0. { (-(z - eye.f).max(0.) / fog).exp() } else { 1. };
        if r < 0.03 || a < 0.002 { return None }
        let mut tail = if sh > 0. || shape == 4 { eye.see(q.q - q.v * sh.max(0.02)).map(|e| e.0) } else { None };
        // Goresan searah laju, bukan berputar sendiri.
        let along = if shape == 4 { tail.take().map(|t| (t[0] - xy[0]).atan2(xy[1] - t[1])) } else { None };
        Some(Drawn { z, xy, r, a, rot: along.unwrap_or((rnd(q.id, 31) as f32 * TAU) * if spin != 0. { 1. } else { 0. } + spin * q.age * (rnd(q.id, 32) as f32 * 2. - 1.)), c: q.col, tail })
    }).collect();
    v.par_sort_by(|a, b| b.z.total_cmp(&a.z));
    if trail > 0. {
        // Jejak: lintasan yang benar-benar dilalui, makin tua makin tipis.
        let n = ((trail * 24.).ceil() as i64).clamp(2, 40);
        let ln: Vec<_> = (first..=last).into_par_iter().flat_map_iter(|i| {
            let pts: Vec<Option<(Part, [f32; 2], f32)>> = (0..=n).map(|j| sy.sim(i, trail * j as f32 / n as f32).and_then(|q| eye.see(q.q).map(|e| (q, e.0, e.1)))).collect();
            (0..n as usize).filter_map(|j| { let (a, z) = (pts[j]?, pts[j + 1]?); let f = 1. - j as f32 / n as f32; let w = size * tw * a.2 * s * 0.5 * f * over_life(sc, &sl, a.0.u).max(0.15); (w > 0.02).then_some((a.1, z.1, w, premul([a.0.col[0], a.0.col[1], a.0.col[2], 1.], op * over_life(oc, &ol, a.0.u) * f))) }).collect::<Vec<_>>()
        }).collect();
        out.lines.extend(ln);
    }
    if let (Some(t), 6) = (&sprite, shape) {
        let tint = p.b("tint");
        out.tex.push((t.clone(), v.iter().map(|d| (d.xy, d.r, d.rot, d.a, tint.then_some(d.c))).collect()));
        return;
    }
    let mut dots = vec![];
    for d in &v {
        match d.tail {
            Some(t) if (t[0] - d.xy[0]).hypot(t[1] - d.xy[1]) > d.r * 0.7 => {
                let l = (t[0] - d.xy[0]).hypot(t[1] - d.xy[1]);
                out.lines.push((d.xy, t, d.r * 0.8, premul([d.c[0], d.c[1], d.c[2], 1.], d.a * (2. * d.r / (l + 2. * d.r)).max(0.08))));
            }
            _ => dots.push((d.z, Sprite { x: d.xy[0], y: d.xy[1], r: d.r, c: [d.c[0], d.c[1], d.c[2], 1.], a: d.a, rot: d.rot, shape: match shape { 1..=3 => shape as _, 4 => 5, _ => 0 }, add: add_ })),
        }
    }
    if shape == 5 { out.tex.extend(smoke(&dots.into_iter().map(|d| d.1).collect::<Vec<_>>(), sy.sd)) } else { deep.extend(dots) }
}
/// Gumpalan asap: titik lembut yang tepinya digerogoti derau.
fn smoke(v: &[Sprite], sd: u64) -> Vec<(Arc<Buf>, Vec<Quad>)> {
    let n = 96usize;
    (0..4u32).map(|k| {
        let mut t = Buf::new(n, n, 1.);
        t.map(|x, y, _| {
            let (u, w) = ((x as f32 + 0.5) / n as f32 * 2. - 1., (y as f32 + 0.5) / n as f32 * 2. - 1.);
            let f = fbm(u * 1.7 + k as f32 * 9., w * 1.7, sd as f32 * 0.37, 5, 40 + k) * 0.5 + 0.5;
            let a = (smooth(1., 0.15, u.hypot(w) + (1. - f) * 0.55) * (0.35 + 0.65 * f)).clamp(0., 1.);
            [a; 4]
        });
        (Arc::new(t), v.iter().enumerate().filter(|(i, _)| i % 4 == k as usize).map(|(_, s)| ([s.x, s.y], s.r * 1.6, s.rot + s.x * 0.001, s.a * 0.6, Some([s.c[0], s.c[1], s.c[2]]))).collect())
    }).collect()
}
pub(crate) type Quad = ([f32; 2], f32, f32, f32, Option<[f32; 3]>);
/// Gambar tekstur yang diputar dan diskalakan, berurutan dari belakang.
/// Rantai pengecilan tekstur sampai sisi terpendek 8 piksel.
pub(crate) fn chain(t: &Arc<Buf>) -> Vec<Arc<Buf>> {
    let mut mips = vec![t.clone()];
    while mips[mips.len() - 1].w.min(mips[mips.len() - 1].h) > 8 { mips.push(Arc::new(mips[mips.len() - 1].half())) }
    mips
}
fn sprites(b: &mut Buf, t: &Arc<Buf>, v: &[Quad], add_: bool) {
    let (w, h) = (b.w.max(1), b.h);
    if t.w == 0 || t.h == 0 { return }
    let mips = chain(t);
    const BAND: usize = 32;
    let mut bands: Vec<Vec<u32>> = vec![vec![]; h.div_ceil(BAND)];
    for (i, q) in v.iter().enumerate() { let e = q.1 * 1.5 + 1.; if q.0[1] + e < 0. || q.0[1] - e > h as f32 || q.0[0] + e < 0. || q.0[0] - e > w as f32 { continue } let (a, z) = (((q.0[1] - e).max(0.) as usize) / BAND, ((q.0[1] + e).min(h as f32 - 1.).max(0.) as usize) / BAND); bands[a..=z].iter_mut().for_each(|b| b.push(i as u32)) }
    let m = t.w.max(t.h) as f32;
    b.px.par_chunks_mut(w * BAND).zip(&bands).enumerate().for_each(|(k, (rows, list))| for &i in list {
        let (c, r, rot, al, tint) = v[i as usize];
        let e = r * 1.45 + 1.;
        let (sn, cs) = rot.sin_cos();
        let lv = ((m / (2. * r).max(1.)).log2().floor().max(0.) as usize).min(mips.len() - 1);
        let q = &mips[lv];
        let kx = q.w.max(q.h) as f32 / (2. * r).max(1e-3);
        for (j, row) in rows.chunks_mut(w).enumerate() {
            let dy = (k * BAND + j) as f32 + 0.5 - c[1];
            if dy.abs() > e { continue }
            let (x0, x1) = ((c[0] - e).max(0.) as usize, ((c[0] + e).ceil().max(0.) as usize).min(w));
            for (x, d) in row.iter_mut().enumerate().take(x1).skip(x0) {
                let dx = x as f32 + 0.5 - c[0];
                let s = q.sample((dx * cs + dy * sn) * kx + q.w as f32 / 2., (-dx * sn + dy * cs) * kx + q.h as f32 / 2.);
                if s[3] <= 0.001 { continue }
                let s = mul(s, al);
                let s = if let Some(c) = tint { [s[0] * c[0], s[1] * c[1], s[2] * c[2], s[3]] } else { s };
                *d = if add_ { light(*d, [s[0], s[1], s[2]]) } else { over(s, *d) };
            }
        }
    });
}

// ---------- Effect Stack ----------
fn stack(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    through(b, p, cx, p.group.groups())
}
/// Efek buatan pengguna: rangkaiannya dibangun dengan nilai kendali saat ini.
pub fn mine(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let Some(e) = bm_core::plugin::find(&p.group.kind) else { return b };
    let v = e.build(cx.size, &|k| p.group.prop(k).map(|_| p.get(k)));
    through(b, p, cx, v.iter())
}
fn through<'g>(b: Buf, p: &Params, cx: &Ctx, v: impl Iterator<Item = &'g bm_core::Group>) -> Buf {
    let mix_ = p.f("mix") / 100.;
    let src = (mix_ < 1.).then(|| b.clone());
    if mix_ <= 0. { return b }
    let mut o = b;
    for g in v.filter(|g| g.enabled && g.kind.starts_with("fx.") && !crate::fx::inert(&g.kind)) {
        o = crate::fx::apply(o, &Params { group: g, ..*p }, cx);
    }
    if let Some(s) = src {
        let (dx, dy) = (o.ox - s.ox, o.oy - s.oy);
        o.map(|x, y, q| mix(s.get(x as i32 + dx, y as i32 + dy), q, mix_));
    }
    o
}

// ---------- Kecepatan ----------
fn retimer(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let cf = cx.comp.fps.max(1.);
    let fps = if p.n("source") >= 1. { p.n("source") } else { cf };
    let tin = cx.layer.tin;
    let u = if p.i("mode") == 1 { p.n("frame") / fps } else {
        // Kecepatan yang dianimasikan dijumlahkan per frame, jadi perubahan laju tidak membuat lompatan.
        let sp = |t: f64| Params { t, ..*p }.n("speed") / 100.;
        let moving = p.group.prop("speed").is_some_and(|q| q.animated() || q.expr.is_some());
        let d = cx.t - tin;
        if !moving { d * sp(cx.t) } else { let n = (d * cf).round().max(0.) as usize; let h = if n > 0 { d / n as f64 } else { 0. }; (0..n.min(200_000)).map(|i| sp(tin + (i as f64 + 0.5) * h) * h).sum() }
    };
    let at = |k: f64| tin + (k / fps).clamp(0., (cx.layer.tout - tin - 0.5 / cf).max(0.)) + 1e-6;
    let get = |k: f64| {
        let t = at(k);
        if matches!(cx.layer.kind, LayerKind::Shape | LayerKind::Text) { at_time(cx, t, b.scale).map(Arc::new) } else { cx.r.layer_content(cx.comp, cx.layer, t, b.scale, cx.depth + 1, Some(cx.index)) }
    };
    // Matte dan gambar pelacak dibaca pada waktu sumber yang sama dengan gambarnya.
    let (by_luma, inv) = (p.i("matte_from") == 1, p.b("invert"));
    let guide: Vec<_> = ["matte", "matte2", "matte3"].into_iter().filter_map(|k| cx.comp.layer(p.n(k) as u64)).filter(|l| l.id != cx.layer.id).collect();
    let fit = |l: &bm_core::Layer, k: f64, like: &Buf, mask: bool| -> Option<Arc<Buf>> {
        let m = cx.r.layer_content(cx.comp, l, at(k), like.scale, cx.depth + 1, None)?;
        let same = (m.w, m.h, m.ox, m.oy) == (like.w, like.h, like.ox, like.oy);
        if same && (!mask || !by_luma && !inv) { return Some(m) }
        let mut o = like.like();
        let (dx, dy) = (like.ox - m.ox, like.oy - m.oy);
        o.map(|x, y, _| { let q = m.get(x as i32 + dx, y as i32 + dy); if !mask { return q } let v = if by_luma { luma(q) } else { q[3] }; let v = v.clamp(0., 1.); [0., 0., 0., if inv { 1. - v } else { v }] });
        Some(Arc::new(o))
    };
    let track = cx.comp.layer(p.n("track") as u64).filter(|l| l.id != cx.layer.id);
    let sens = p.f("sens") / 100.;
    // Titik pemandu: letaknya dibaca pada kedua frame sumber, jadi keyframe-nya mengikuti gambar asli.
    let splines = p.b("splines");
    let marks = |k: f64, like: &Buf| -> Vec<([f32; 2], [f32; 2])> { let mut v: Vec<_> = (1..=p.i("guides").min(8)).map(|i| { let g = |k: f64| like.to_px(Params { t: at(k), ..*p }.v2(&format!("g{i}"))); (g(k), g(k + 1.)) }).collect();
        if splines {
            // Mask yang dianimasikan menjadi garis pemandu: titik di pecahan panjang yang sama dipasangkan.
            let g = |k: f64| crate::fx7::mask_points(&Params { t: at(k), ..*p }, cx, 4.);
            for (a, z) in g(k).iter().zip(&g(k + 1.)) { for j in 0..14 { let e = |v: &[[f32; 2]]| { let q = v[(j * (v.len() - 1)) / 13]; like.to_px([q[0] as f64, q[1] as f64]) }; if v.len() < 80 { v.push((e(&a.0), e(&z.0))) } } }
        }
        v
    };
    let outer = cx.comp.layer(p.n("vectors") as u64).filter(|l| l.id != cx.layer.id);
    let show = p.i("display");
    let one = |u: f64| -> Option<Buf> {
        let f = u * fps;
        let (a, k) = (f.floor(), (f - f.floor()) as f32);
        let still = !(0.002..=0.998).contains(&k);
        if show == 4 { let x = get(f.round())?; let m = guide.iter().filter_map(|l| fit(l, f.round(), &x, true)).collect::<Vec<_>>(); let w = x.w; let mut o = x.like(); o.map(|x, y, _| { let c: [f32; 3] = std::array::from_fn(|i| m.get(i).map_or(0., |m| m.px[y * w + x][3])); if m.len() < 2 { [c[0], c[0], c[0], 1.] } else { [c[0], c[1], c[2], 1.] } }); return Some(o) }
        if show < 2 && p.i("interp") != 1 && p.i("interp") != 0 && still { return get(f.round()).map(|a| (*a).clone()) }
        match p.i("interp") {
            0 if show < 2 => get((f + 1e-4).floor()).map(|a| (*a).clone()),
            1 if show < 2 => { if still { return get(f.round()).map(|a| (*a).clone()) } let (a, z) = (get(a)?, get(a + 1.)?); crate::retime::blend(&[(a, 1. - k), (z, k)]) }
            _ => {
                let (x, z) = (get(a)?, get(a + 1.)?);
                let tr = track.and_then(|l| Some([fit(l, a, &x, false)?, fit(l, a + 1., &z, false)?]));
                let vf = outer.and_then(|l| Some([fit(l, a, &x, false)?, fit(l, a + 1., &z, false)?]));
                let op = crate::retime::Opt {
                    field: vf.as_ref().map(|v| ([&v[0], &v[1]], p.f("vec_scale") * b.scale, if p.b("vec_flip") { -1. } else { 1. })),
                    mode: (p.i("quality") == 0) as u8 | ((p.i("prep") == 1) as u8) << 1, track: tr.as_ref().map(|t| [&t[0], &t[1]]), guides: marks(a, &x), reach: p.f("reach") * b.scale,
                    limit: if sens >= 1. { 0. } else { sens * sens * 0.5 + 1e-4 }, forward: p.i("warp") == 1, smart: p.b("smart"),
                };
                if show >= 2 { return Some(crate::retime::inspect(&cx.r.cache.flows, &x, &z, &op, show == 3)) }
                let m: Vec<[Arc<Buf>; 2]> = guide.iter().filter_map(|l| Some([fit(l, a, &x, true)?, fit(l, a + 1., &z, true)?])).collect();
                Some(crate::retime::layered(&cx.r.cache.flows, &x, &z, &m, k, &op))
            }
        }
    };
    if show == 1 { return b }
    let mb = p.f("blur") / 100.;
    if mb <= 0. || show > 0 { return one(u).unwrap_or(b) }
    // Blur gerak: rata-rata beberapa saat di dalam bukaan rana yang ikut dipercepat atau diperlambat.
    let sp = Params { t: cx.t, ..*p }.n("speed").abs().max(1.) / 100.;
    let n = 8;
    let v: Vec<_> = (0..n).filter_map(|i| one(u + ((i as f64 + 0.5) / n as f64 - 0.5) * mb as f64 * 0.5 * sp / cf)).map(|q| (Arc::new(q), 1.)).collect();
    crate::retime::blend(&v).unwrap_or(b)
}

// ---------- Cahaya ----------
fn bright(b: &Buf, th: f32) -> Buf {
    let mut o = b.clone();
    o.map(|_, _, q| { let g = smooth(th - 0.08, th + 0.12, luma(q)); let v = |c: usize| (q[c].max(0.)).powf(2.2) * g; [v(0), v(1), v(2), q[3] * g] });
    o
}
fn starglow(b: Buf, p: &Params) -> Buf {
    let (n, len, k, th) = (p.i("points").clamp(2, 16), p.f("length") * b.scale, p.f("intensity"), p.f("threshold") / 100.);
    if len < 1. || k <= 0. { return b }
    let (rot, c1, c2, mixc) = (p.f("angle").to_radians(), p.c("color1"), p.c("color2"), p.f("colorize") / 100.);
    let b = b.pad(pad_for(len));
    // Dihitung di setengah resolusi bila gambarnya besar.
    let mut src = bright(&b, th);
    let mut down = 1.;
    while src.w > 800 { src = src.half(); down *= 2.; }
    let len = len / down;
    let pass = ((len * 1.2).max(4.).log(4.).ceil() as i32).clamp(1, 6);
    let decay = (-4.2f32 / len).exp();
    let dirs: Vec<Buf> = (0..n).into_par_iter().map(|i| {
        let a = rot + i as f32 * TAU / n as f32;
        let (dx, dy) = (a.sin(), -a.cos());
        let mut q = src.clone();
        for m in 0..pass {
            let st = 4f32.powi(m);
            let mut o = q.like();
            if m == 0 {
                o.map(|x, y, _| { let mut s = [0f32; 4]; for j in 0..4 { let d = j as f32; let w = decay.powf(d); s = add(s, mul(q.sample(x as f32 + 0.5 - dx * d, y as f32 + 0.5 - dy * d), w)) } s });
            } else {
                // Geseran jauh cukup dibulatkan ke piksel utuh: jauh lebih cepat dan tidak terlihat.
                for (y, row) in o.px.chunks_mut(q.w).enumerate() {
                    for j in 0..4 {
                        let d = j as f32 * st;
                        let (w, sx, sy) = (decay.powf(d), (dx * d).round() as i32, y as i32 - (dy * d).round() as i32);
                        if w < 1e-3 || sy < 0 || sy >= q.h as i32 { continue }
                        let src = &q.px[sy as usize * q.w..(sy as usize + 1) * q.w];
                        let (x0, x1) = (sx.max(0) as usize, (q.w as i32 + sx.min(0)).max(0) as usize);
                        for x in x0..x1.max(x0) { let v = src[(x as i32 - sx) as usize]; for c in 0..4 { row[x][c] += v[c] * w } }
                    }
                }
            }
            q = o;
        }
        q
    }).collect();
    let mut acc = src.like();
    let w = acc.w;
    // Dinormalkan terhadap panjang, jadi terangnya sama di semua resolusi pratinjau.
    let norm = k * 1.7 * (1. - decay) / (n as f32).sqrt();
    acc.map(|x, y, _| {
        let mut l = [0f32; 4];
        for d in &dirs {
            let q = d.px[y * w + x];
            let m = (q[0] + q[1] + q[2]) / 3. * norm;
            // Pangkal memakai warna pertama, ujung memakai warna kedua.
            let t = (-m * 5.).exp();
            for c in 0..3 { l[c] += lerp(q[c] * norm, m * lerp(c1[c], c2[c], t) * 1.6, mixc) }
        }
        l
    });
    let mut o = b;
    let only = p.b("only");
    o.map(|x, y, q| { let v = acc.sample((x as f32 + 0.5) / down, (y as f32 + 0.5) / down); light(if only { [0.; 4] } else { q }, std::array::from_fn(|c| (1. - (-v[c]).exp()).max(0.).powf(1. / 2.2))) });
    o
}
fn spectral(b: Buf, p: &Params) -> Buf {
    let (am, ty, n, a) = (p.f("amount") / 100., p.i("type"), p.i("samples").clamp(3, 48), p.f("angle").to_radians());
    if am == 0. { return b }
    let c = b.to_px(p.v2("center"));
    let u = b.w.max(b.h) as f32;
    // Bobot tiap warna sepanjang spektrum; jumlahnya dinormalkan agar terang tidak berubah.
    let wt: Vec<[f32; 3]> = (0..n).map(|i| { let t = i as f32 / (n - 1) as f32; let g = |m: f32, w: f32| (-((t - m) / w).powi(2)).exp(); [g(0.08, 0.3), g(0.5, 0.26), g(0.92, 0.3)] }).collect();
    let sum: [f32; 3] = std::array::from_fn(|c| wt.iter().map(|w| w[c]).sum::<f32>());
    b.gen(|x, y| {
        let (dx, dy) = (x - c[0], y - c[1]);
        let (mut o, mut al) = ([0f32; 3], 0f32);
        for (i, w) in wt.iter().enumerate() {
            let t = (i as f32 / (n - 1) as f32 - 0.5) * am * 0.2;
            let q = match ty {
                0 => { let k = 1. + t * (dx.hypot(dy) / u * 2.).powi(2) * 2.; b.sample_clamp(c[0] + dx * k, c[1] + dy * k) }
                1 => b.sample_clamp(c[0] + dx * (1. + t), c[1] + dy * (1. + t)),
                2 => b.sample_clamp(x + a.sin() * t * u * 0.35, y - a.cos() * t * u * 0.35),
                _ => { let (u, v) = crate::fx::rot2(dx, dy, t * 1.5); b.sample_clamp(c[0] + u, c[1] + v) }
            };
            for c in 0..3 { o[c] += q[c] * w[c] / sum[c] }
            al += q[3] * (w[0] / sum[0] + w[1] / sum[1] + w[2] / sum[2]) / 3.;
        }
        [o[0], o[1], o[2], al.max(o[0].max(o[1]).max(o[2]).min(1.)).min(1.)]
    })
}
fn edgerays(b: Buf, p: &Params, lt: f64) -> Buf {
    let (len, k, c, src, shim) = (p.f("length") / 100., p.f("intensity"), p.b("tint").then(|| p.c("color")), p.i("from"), p.f("shimmer") / 100.);
    if len <= 0. || k <= 0. { return b }
    let mut e = b.clone();
    let th = p.f("threshold") / 100.;
    e.map(|x, y, q| {
        let (x, y) = (x as i32, y as i32);
        let d = |dx: i32, dy: i32| { let (a, z) = (b.clamped(x + dx, y + dy), b.clamped(x - dx, y - dy)); (0..4).map(|c| (a[c] - z[c]).abs()).fold(0f32, f32::max) };
        let m = match src { 0 => smooth(th * 0.5, th * 0.5 + 0.25, d(1, 0).hypot(d(0, 1))), 1 => smooth(th, th + 0.2, luma(q)), _ => q[3] };
        let u = if src == 0 { let v = b.clamped(x, y); let z = unmul(v); [z[0].max(0.15), z[1].max(0.15), z[2].max(0.15)] } else { [q[0], q[1], q[2]] };
        [u[0] * m, u[1] * m, u[2] * m, m]
    });
    let ctr = b.to_px(p.v2("center"));
    let mut down = 1.;
    while e.w > 1100 { e = e.half(); down *= 2.; }
    let ctr = ctr.map(|v| v / down);
    // Setiap putaran menggandakan jumlah sampel sepanjang sinar: tujuh putaran setara 128 sampel.
    let mut z = 1. - len * 0.9;
    let mut st = z.max(0.02).powf(1. / 128.);
    for _ in 0..7 {
        let q = e.clone();
        e = q.gen(|x, y| { let v = q.sample(ctr[0] + (x - ctr[0]) * st, ctr[1] + (y - ctr[1]) * st); let u = q.sample(x, y); mul(add(u, mul(v, 0.985)), 0.5) });
        st *= st;
    }
    z = lt as f32 * p.f("speed");
    let mut o = b;
    o.map(|x, y, q| {
        let (u, v) = ((x as f32 + 0.5) / down, (y as f32 + 0.5) / down);
        let mut l = e.sample(u, v);
        if shim > 0. { let t = (v - ctr[1]).atan2(u - ctr[0]); let n = 1. + shim * 1.6 * noise3(t.cos() * 14., t.sin() * 14., z, 71); l = mul(l, n.max(0.)) }
        let l = [l[0], l[1], l[2]].map(|v| v * k * if src == 0 { 3. } else { 1. });
        let l = match c { Some(c) => { let m = (l[0] + l[1] + l[2]) / 3.; [c[0] * m, c[1] * m, c[2] * m] } None => l };
        light(q, l.map(|v| 1. - (-v).exp()))
    });
    o
}
fn leak_at(u: f32, v: f32, e: f32, sd: u32, c: &[Px; 3]) -> [f32; 3] {
    // Beberapa gumpalan cahaya besar yang hanyut, lebih terang di sisi bingkai.
    let mut l = [0f32; 3];
    for i in 0..4u32 {
        let n = |k: u32| noise3(e * 0.35 + i as f32 * 5.1, k as f32 * 3.3, 0.5, sd + 80 + i);
        let (x, y) = (if i % 2 == 0 { -0.05 } else { 1.05 } + n(1) * 0.45, 0.5 + n(2) * 0.8);
        let d = ((u - x) * (1.1 + n(3) * 0.4)).hypot((v - y) * (0.55 + n(4) * 0.25));
        let w = fbm(u * 1.4 + e * 0.1, v * 0.8, e * 0.2 + i as f32, 3, sd + 90) * 0.22;
        let k = (-(d + w).max(0.).powi(2) * 9.).exp() * (0.6 + 0.6 * n(5)).max(0.);
        let q = c[(i % 3) as usize];
        for j in 0..3 { l[j] += q[j] * q[j] * k }
    }
    l
}
/// Bocoran cahaya sangat halus, cukup dihitung di petak kecil lalu diregangkan.
pub(crate) struct LeakMap(pub Buf);
pub(crate) fn leak_map(e: f32, sd: u32, c: &[Px; 3]) -> LeakMap {
    let mut b = Buf::new(163, 93, 1.);
    b.map(|x, y, _| { let l = leak_at((x as f32 - 1.) / 160., (y as f32 - 1.) / 90., e, sd, c); [l[0], l[1], l[2], 1.] });
    LeakMap(b)
}
impl LeakMap {
    pub(crate) fn at(&self, u: f32, v: f32) -> [f32; 3] {
        let q = self.0.sample_clamp(u * 160. + 1.5, v * 90. + 1.5);
        [q[0], q[1], q[2]]
    }
}
fn leak(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let mut o = canvas(b, cx);
    let (k, e, sd, c) = (p.f("intensity") / 100., (lt * p.n("speed")) as f32, p.n("seed") as u32, [p.c("color1"), p.c("color2"), p.c("color3")]);
    let (z0, z1) = (o.to_px([0., 0.]), o.to_px(cx.size));
    if !p.b("over") { o = o.like() }
    let g = leak_map(e, sd, &c);
    o.map(|x, y, q| { let l = g.at((x as f32 + 0.5 - z0[0]) / (z1[0] - z0[0]).max(1.), (y as f32 + 0.5 - z0[1]) / (z1[1] - z0[1]).max(1.)); light(q, l.map(|v| (1. - (-v * k * 1.6).exp()).max(0.).powf(0.7))) });
    o
}
fn lighttrans(b: Buf, p: &Params, lt: f64) -> Buf {
    let (t, k, c, sd) = ((p.f("done") / 100.).clamp(0., 1.), p.f("intensity") / 100., p.c("color"), p.n("seed") as u32);
    if t <= 0. { return b }
    if t >= 1. { return b.like() }
    let bell = (t * PI).sin();
    let (w, h) = (b.w as f32, b.h as f32);
    let ty = p.i("type");
    let g = if ty == 1 { let r = 40. * b.scale * bell; Some(gauss(&bright(&b, 0.8 - t * 0.9), r.max(0.3), r.max(0.3), true)) } else { None };
    let bw = b.w;
    let mut o = b;
    o.map(|x, y, q| {
        let (u, v) = ((x as f32 + 0.5) / w, (y as f32 + 0.5) / h);
        match ty {
            // Kilat: mekar cepat, memudar pelan.
            0 => { let f = (smooth(0., 0.35, t) * (1. - smooth(0.45, 1., t))).powf(0.8) * 1.6 * k; let a = 1. - smooth(0.3, 0.45, t); light(mul(q, a), [c[0] * f, c[1] * f, c[2] * f].map(|v| v.min(1.))) }
            1 => { let m = g.as_ref().unwrap().px[y * bw + x]; let a = 1. - smooth(0.45, 1., t); let l: [f32; 3] = std::array::from_fn(|i| (1. - (-(m[i] * 3. * bell * k)).exp()).max(0.).powf(0.6) * a.sqrt()); light(mul(q, a), l) }
            // Film terbakar: lubang tumbuh dari derau, tepinya menyala.
            2 => { let n = fbm(u * 3.2 * w / h, v * 3.2, lt as f32 * 0.5, 5, sd) * 0.5 + 0.5; let d = n - (t * 1.25 - 0.12); let a = smooth(-0.005, 0.012, d); let e = (-(d - 0.02).max(0.) * 20.).exp() * smooth(-0.1, 0., d) * k; let e = e * smooth(0., 0.08, t); light(mul(q, a), [(c[0] * e * 1.6).min(1.), (c[1] * e * e * 1.5).min(1.), (c[2] * e.powi(3) * 1.4).min(1.)]) }
            _ => { let d = u * 0.85 + v * 0.15 - (t * 1.5 - 0.25); let a = smooth(-0.02, 0.02, d); let e = (-(d / 0.09).powi(2)).exp() * k + (-d.abs() * 7.).exp() * 0.4 * k; light(mul(q, a), [c[0] * e, c[1] * e, c[2] * e].map(|v| v.min(1.))) }
        }
    });
    o
}

// ---------- Kulit ----------
fn skin(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (am, r, tex, shine) = (p.f("amount") / 100., (p.f("radius") * s).max(0.6), p.f("texture") / 100., p.f("shine") / 100.);
    let (tone, range, view) = (p.c("tone"), p.f("range") / 100., p.b("matte"));
    // Kecocokan kulit di bidang warna saja, supaya berlaku untuk gelap dan terang.
    let ab = |u: Px| { let l = luma(u).max(0.02); [(u[0] - luma(u)) / l, (u[2] - luma(u)) / l] };
    let t = ab(tone);
    let mut m = b.clone();
    m.map(|_, _, q| { let u = unmul(q); let v = ab(u); let d = ((v[0] - t[0]).powi(2) + (v[1] - t[1]).powi(2)).sqrt(); let k = (1. - smooth(range * 0.7, range * 1.4 + 0.02, d)) * smooth(0.06, 0.16, luma(u)) * q[3]; [k; 4] });
    let m = gauss(&m, 3. * s + 0.3, 3. * s + 0.3, true);
    if view { let mut o = b; let w = o.w; o.map(|x, y, q| { let k = m.px[y * w + x][0]; [k * q[3], k * q[3], k * q[3], q[3]] }); return o }
    // Filter terpandu: rata di bidang halus, tetap tajam di mata, bibir, dan garis wajah.
    let mut st = b.clone();
    st.map(|_, _, q| { let l = luma(q); [l, l * l, 0., 1.] });
    let st = box_blur(&st, r, r, 2, true);
    let mean = box_blur(&b, r, r, 2, true);
    let eps = 0.0008 + 0.006 * am;
    let mut ka = b.like();
    let w = b.w;
    ka.map(|x, y, _| { let q = st.px[y * w + x]; let v = (q[1] - q[0] * q[0]).max(0.); let a = v / (v + eps); [a, a, a, a] });
    let ka = box_blur(&ka, r * 0.5, r * 0.5, 2, true);
    let fine = gauss(&b, (1.1 * s).max(0.3), (1.1 * s).max(0.3), true);
    let mut o = b;
    o.map(|x, y, q| {
        let i = y * w + x;
        let k = m.px[i][0] * am.min(1.);
        if k < 0.002 { return q }
        let a = ka.px[i][0];
        let mut c: [f32; 3] = std::array::from_fn(|j| mean.px[i][j] + (q[j] - mean.px[i][j]) * a);
        // Pori-pori halus dikembalikan supaya kulit tidak seperti plastik.
        for j in 0..3 { c[j] += (q[j] - fine.px[i][j]) * tex * (1. - a) }
        if shine > 0. { let l = luma([c[0], c[1], c[2], 1.]); let h = smooth(0.7, 1., l) * shine * 0.35; let u = tone; for j in 0..3 { c[j] = lerp(c[j], u[j] * l.min(0.9) / luma(u).max(0.1) * q[3], h) } }
        std::array::from_fn(|j| if j == 3 { q[3] } else { lerp(q[j], c[j].max(0.), k) })
    });
    o
}
/// Nomor hentakan dan umurnya menurut marker komposisi (misalnya hasil Mark Music Beats).
pub fn beat(cx: &Ctx) -> Option<(u64, f64)> {
    cx.comp.markers.iter().enumerate().filter(|(_, m)| m.t <= cx.t + 1e-6).max_by(|a, b| a.1.t.total_cmp(&b.1.t)).map(|(i, m)| (i as u64, cx.t - m.t))
}
