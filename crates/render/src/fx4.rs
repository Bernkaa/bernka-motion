//! Efek unggulan: partikel 3D, flare berlapis, pengubah kecepatan, dan keluarga cahaya.
use crate::buf::*;
use crate::fx::{at_time, draw_sprites, other, pad_for, Ctx, Sprite};
use crate::fx3::{add, canvas, fbm, light, lines};
use crate::Buf;
use bm_core::eval::{camera_view, layer_matrix, CameraView, Params};
use bm_core::noise::{hash, noise1, noise3, rnd};
use bm_core::LayerKind;
use glam::{DVec3, Vec3};
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

pub fn time_dependent(k: &str) -> bool {
    matches!(k, "fx.emitter" | "fx.flares" | "fx.retimer" | "fx.leak" | "fx.edgerays" | "fx.lighttrans")
}
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let lt = cx.layer.local(cx.t);
    match p.group.kind.as_str() {
        "fx.emitter" => emitter(b, p, cx),
        "fx.flares" => flares(b, p, cx, lt),
        "fx.retimer" => retimer(b, p, cx),
        "fx.starglow" => starglow(b, p),
        "fx.spectral" => spectral(b, p),
        "fx.edgerays" => edgerays(b, p, lt),
        "fx.leak" => leak(b, p, cx, lt),
        "fx.skin" => skin(b, p),
        "fx.lighttrans" => lighttrans(b, p, lt),
        _ => b,
    }
}

// ---------- Partikel 3D ----------
/// Titik dunia ke piksel buffer, beserta skala perspektif dan kedalamannya.
struct Eye {
    cam: Option<CameraView>,
    mid: [f32; 2],
    /// Letak kiri atas buffer dan skalanya.
    o: [f32; 2],
    s: f32,
    f: f32,
}
impl Eye {
    fn see(&self, q: Vec3) -> Option<([f32; 2], f32, f32)> {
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
fn emitter(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let src = other(cx, p, "layer", s);
    let sprite = other(cx, p, "sprite", s.max(0.25));
    let mut b = { let q = canvas(b, cx); if p.b("over") { q } else { q.like() } };
    let lt = cx.layer.local(cx.t);
    let (rate, life, lr) = (p.n("rate").max(0.), p.n("life").max(0.03), p.f("life_r") / 100.);
    let (kind, size3, sd) = (p.i("emitter"), p.get("area").v3().map(|v| v as f32), p.n("seed") as u64);
    let (sp, spr, dirm) = (p.f("speed"), p.f("speed_r") / 100., p.i("dir"));
    let (yaw, pitch, cone) = (p.f("yaw").to_radians(), p.f("pitch").to_radians(), p.f("spread").to_radians() * 0.5);
    let force = { let w = p.get("wind").v3(); Vec3::new(w[0] as f32, w[1] as f32 + p.f("gravity"), w[2] as f32) };
    let (drag, turb, tsz, tev) = (p.f("drag").max(0.) , p.f("turb"), p.f("turb_size").max(1.), p.f("turb_speed"));
    let (floor, fy, bounce) = (p.b("floor"), p.f("floor_y"), p.f("bounce") / 100.);
    let warm = p.n("warm").max(0.);
    // Titik layer dipakai sebagai sumber: partikel lahir dari isinya dan mewarisi warnanya.
    let grain: Vec<([f32; 2], [f32; 3])> = src.as_ref().map_or_else(Vec::new, |q| {
        let st = ((q.w * q.h / 60_000) as f32).sqrt().ceil().max(1.) as usize;
        (0..q.h).step_by(st).flat_map(|y| (0..q.w).step_by(st).map(move |x| (x, y))).filter_map(|(x, y)| { let c = q.px[y * q.w + x]; (c[3] > 0.4).then(|| { let u = unmul(c); ([(x as f32 + q.ox as f32) / q.scale, (y as f32 + q.oy as f32) / q.scale], [u[0], u[1], u[2]]) }) }).collect()
    });
    // Teks dan shape berpusat di nol; samakan dengan bidang efek.
    let shift = { let l = cx.comp.layer(p.n("layer") as u64); if l.is_some_and(|l| matches!(l.kind, LayerKind::Shape | LayerKind::Text)) { let q = cx.r.proj.layer_size(cx.comp, l.unwrap()); [q[0] as f32 / 2., q[1] as f32 / 2.] } else { [0.; 2] } };
    if kind == 4 && grain.is_empty() { return b }
    let c = [p.c("c1"), p.c("c2"), p.c("c3")];
    let cm = p.i("color_mode");
    let (first, last) = (((lt - life * (1. + lr as f64)) * rate).floor().max((-warm * rate).floor()) as i64, (lt * rate).floor() as i64);
    if last < first { return b }
    let first = first.max(last - 60_000);
    // Posisi pemancar berubah saat dianimasikan; dihitung per 1/60 detik lalu dipakai bersama.
    let base = p.group.prop("pos").is_some_and(|q| q.animated() || q.expr.is_some());
    let at = |t: f64| { let q = Params { t: cx.t - lt + t, ..*p }; let a = q.v2("pos"); Vec3::new(a[0] as f32, a[1] as f32, q.f("z")) };
    let now = at(lt);
    let t0 = first as f64 / rate.max(1e-6);
    let track: Vec<Vec3> = if base { (0..=((lt - t0) * 60.).ceil() as usize + 1).map(|i| at((t0 + i as f64 / 60.).max(0.))).collect() } else { vec![] };
    let place = |t: f64| if track.is_empty() { now } else { let f = ((t - t0) * 60.).max(0.) as f32; let i = (f as usize).min(track.len() - 2); track[i].lerp(track[i + 1], f - i as f32) };
    let inherit = p.f("inherit") / 100.;
    const DT: f32 = 1. / 30.;
    // `back` = berapa detik sebelum sekarang; dipakai juga untuk jejak.
    let sim = |i: i64, back: f32| -> Option<Part> {
        let id = hash(sd ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let r = |k: u64| rnd(id, k) as f32;
        let r2 = |k: u64| r(k) * 2. - 1.;
        let born = i as f64 / rate;
        let life = (life as f32 * (1. - lr * r(0))).max(0.03);
        let age = (lt - born) as f32 - back;
        if age < 0. || (lt - born) as f32 > life { return None }
        let o = place(born);
        let ball = || { let (z, a, m) = (r2(1), r(2) * TAU, r(3).cbrt()); let k = (1. - z * z).max(0.).sqrt(); Vec3::new(k * a.cos(), k * a.sin(), z) * m };
        let mut col = [1.; 3];
        let (mut q, out) = match kind {
            1 => { let d = Vec3::new(r2(1) * size3[0], r2(2) * size3[1], r2(3) * size3[2]) * 0.5; (o + d, d) }
            2 => { let d = ball(); (o + d * Vec3::from(size3) * 0.5, d) }
            3 => { let a = r(1) * TAU; let d = Vec3::new(a.cos(), a.sin(), 0.); (o + d * Vec3::from(size3) * 0.5, d) }
            4 => { let g = grain[(id >> 7) as usize % grain.len()]; col = g.1; (Vec3::new(g.0[0] + shift[0] + r2(1), g.0[1] + shift[1] + r2(2), o.z + r2(3) * size3[2] * 0.5), Vec3::new(r2(4), r2(5), r2(6))) }
            _ => (o, Vec3::ZERO),
        };
        let dir = match dirm {
            0 => { let (z, a) = (r2(11), r(12) * TAU); let k = (1. - z * z).max(0.).sqrt(); Vec3::new(k * a.cos(), k * a.sin(), z) }
            2 => out.normalize_or(Vec3::new(r2(11), r2(12), r2(13)).normalize_or(Vec3::Y)),
            _ => {
                // Kerucut di sekitar arah; sebaran merata di permukaan bola.
                let f = Vec3::new(yaw.sin() * pitch.cos(), -yaw.cos() * pitch.cos(), pitch.sin());
                let (z, a) = (lerp(cone.cos(), 1., r(11)), r(12) * TAU);
                let u = f.any_orthonormal_vector();
                let w = f.cross(u);
                f * z + (u * a.cos() + w * a.sin()) * (1. - z * z).max(0.).sqrt()
            }
        };
        let mut v = dir * sp * (1. - spr * r(14));
        if inherit != 0. && !track.is_empty() { v += (place(born) - place(born - 1. / 60.)) * 60. * inherit }
        let k = 1. - drag * 0.3 * r(15);
        let mut t = 0.;
        while t < age {
            let h = DT.min(age - t);
            let mut a = force - v * drag * k;
            if turb != 0. {
                let g = q / tsz;
                let e = (born as f32 + t) * tev;
                // Tiga medan derau yang saling digeser; partikel berdekatan bergerak bersama seperti asap.
                a += Vec3::new(noise3(g.x, g.y, g.z + e, 11), noise3(g.x + 37.2, g.y, g.z + e, 12), noise3(g.x, g.y + 71.9, g.z + e, 13)) * turb * smooth(0., 0.4, t);
            }
            // Rata-rata laju awal dan akhir: jatuh bebas tepat pada berapa pun fps.
            q += (v + a * h * 0.5) * h;
            v += a * h;
            if floor && q.y > fy && v.y > 0. {
                q.y = fy - (q.y - fy) * bounce;
                v.y = -v.y * bounce;
                v.x *= 0.85;
                v.z *= 0.85;
                if v.y.abs() < 12. { v.y = 0.; q.y = q.y.min(fy) }
            }
            t += h;
        }
        let u = age / life;
        let col = match cm {
            0 => { let (a, z, f) = if u < 0.5 { (c[0], c[1], u * 2.) } else { (c[1], c[2], u * 2. - 1.) }; std::array::from_fn(|i| lerp(a[i], z[i], f)) }
            1 => { let k = c[(r(20) * 2.999) as usize]; [k[0], k[1], k[2]] }
            2 => if kind == 4 { col } else { [c[0][0], c[0][1], c[0][2]] },
            // Cepat = panas.
            _ => { let f = smooth(0., sp.max(1.) * 1.2, v.length()); std::array::from_fn(|i| lerp(c[2][i], c[0][i], f)) }
        };
        Some(Part { q, v, age, u, id, col })
    };
    let parts: Vec<Part> = (first..=last).into_par_iter().filter_map(|i| sim(i, 0.)).collect();
    let z = cx.size.map(|v| v as f32);
    let eye = Eye { cam: p.b("camera").then(|| camera_view(cx.r.proj, cx.comp, cx.t)), mid: [z[0] / 2., z[1] / 2.], o: [-b.ox as f32, -b.oy as f32], s, f: z[0] * 50. / 36. };
    let (size, szr, sc, oc, op) = (p.f("size"), p.f("size_r") / 100., p.i("size_life"), p.i("op_life"), p.f("opacity") / 100.);
    let (shape, add_, spin) = (p.i("shape"), p.i("blend") == 0, p.f("spin").to_radians());
    let (trail, tw, sh, fog) = (p.f("trail"), p.f("trail_w") / 100., p.f("shutter") / 360. / cx.comp.fps.max(1.) as f32, p.f("fog"));
    struct Drawn { z: f32, xy: [f32; 2], r: f32, a: f32, rot: f32, c: [f32; 3], tail: Option<[f32; 2]> }
    let mut v: Vec<Drawn> = parts.par_iter().filter_map(|q| {
        let (xy, k, z) = eye.see(q.q)?;
        let r0 = size * (1. - szr * rnd(q.id, 30) as f32) * curve(sc, q.u) * k * s * 0.5;
        let blur = eye.blur(z) * 0.5;
        let r = r0 + blur;
        // Luas yang membesar karena kabur diimbangi terang yang berkurang.
        let a = op * curve(oc, q.u) * (r0 / r.max(1e-3)).powi(2).max(0.002) * if fog > 0. { (-(z - eye.f).max(0.) / fog).exp() } else { 1. };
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
            let pts: Vec<Option<(Part, [f32; 2], f32)>> = (0..=n).map(|j| sim(i, trail * j as f32 / n as f32).and_then(|q| eye.see(q.q).map(|e| (q, e.0, e.1)))).collect();
            (0..n as usize).filter_map(move |j| { let (a, z) = (pts[j]?, pts[j + 1]?); let f = 1. - j as f32 / n as f32; let w = size * tw * a.2 * s * 0.5 * f * curve(sc, a.0.u).max(0.15); (w > 0.02).then_some((a.1, z.1, w, premul([a.0.col[0], a.0.col[1], a.0.col[2], 1.], op * curve(oc, a.0.u) * f))) }).collect::<Vec<_>>()
        }).collect();
        lines(&mut b, &ln, add_);
    }
    match (&sprite, shape) {
        (Some(t), 6) => sprites(&mut b, t, &v.iter().map(|d| (d.xy, d.r, d.rot, d.a, if p.b("tint") { Some(d.c) } else { None })).collect::<Vec<_>>(), add_),
        _ => {
            let (mut dots, mut ln) = (vec![], vec![]);
            for d in &v {
                match d.tail { Some(t) if (t[0] - d.xy[0]).hypot(t[1] - d.xy[1]) > d.r * 0.7 => { let l = (t[0] - d.xy[0]).hypot(t[1] - d.xy[1]); ln.push((d.xy, t, d.r * 0.8, premul([d.c[0], d.c[1], d.c[2], 1.], d.a * (2. * d.r / (l + 2. * d.r)).max(0.08)))) } _ => dots.push(Sprite { x: d.xy[0], y: d.xy[1], r: d.r, c: [d.c[0], d.c[1], d.c[2], 1.], a: d.a, rot: d.rot, shape: match shape { 0 => 0, 1 => 1, 2 => 2, 3 => 3, 4 => 5, _ => 0 }, add: add_ }) }
            }
            lines(&mut b, &ln, add_);
            if shape == 5 { smoke(&mut b, &dots, sd) } else { draw_sprites(&mut b, &dots) }
        }
    }
    b
}
/// Gumpalan asap: titik lembut yang tepinya digerogoti derau.
fn smoke(b: &mut Buf, v: &[Sprite], sd: u64) {
    let n = 96usize;
    let tex: Vec<Buf> = (0..4u32).map(|k| {
        let mut t = Buf::new(n, n, 1.);
        t.map(|x, y, _| {
            let (u, w) = ((x as f32 + 0.5) / n as f32 * 2. - 1., (y as f32 + 0.5) / n as f32 * 2. - 1.);
            let f = fbm(u * 1.7 + k as f32 * 9., w * 1.7, sd as f32 * 0.37, 5, 40 + k) * 0.5 + 0.5;
            let a = (smooth(1., 0.15, u.hypot(w) + (1. - f) * 0.55) * (0.35 + 0.65 * f)).clamp(0., 1.);
            [a; 4]
        });
        t
    }).collect();
    for k in 0..4 {
        let q: Vec<_> = v.iter().enumerate().filter(|(i, _)| i % 4 == k).map(|(_, s)| ([s.x, s.y], s.r * 1.6, s.rot + s.x * 0.001, s.a * 0.6, Some([s.c[0], s.c[1], s.c[2]]))).collect();
        sprites(b, &tex[k], &q, v.first().is_some_and(|s| s.add));
    }
}
type Quad = ([f32; 2], f32, f32, f32, Option<[f32; 3]>);
/// Gambar tekstur yang diputar dan diskalakan, berurutan dari belakang.
fn sprites(b: &mut Buf, t: &Buf, v: &[Quad], add_: bool) {
    let (w, h) = (b.w.max(1), b.h);
    if t.w == 0 || t.h == 0 { return }
    let mut mips = vec![Arc::new(t.clone())];
    while mips[mips.len() - 1].w.min(mips[mips.len() - 1].h) > 8 { mips.push(Arc::new(mips[mips.len() - 1].half())) }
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

// ---------- Flare ----------
/// Cahaya, pita (jumlah, panjang, tebal, sudut), sinar, cincin, hantu, sisi iris, pelangi, warna.
struct Rig {
    glow: f32,
    streaks: (u32, f32, f32, f32),
    rays: (u32, f32),
    ring: f32,
    ghosts: (u32, f32),
    blades: f32,
    chroma: f32,
    tint: [[f32; 3]; 3],
}
const RIGS: [Rig; 10] = [
    Rig { glow: 1., streaks: (0, 0., 0., 0.), rays: (90, 0.5), ring: 0.35, ghosts: (12, 1.), blades: 6., chroma: 0.5, tint: [[1., 0.85, 0.6], [1., 0.55, 0.3], [0.4, 0.75, 1.]] },
    Rig { glow: 0.7, streaks: (1, 1.5, 0.0022, 0.), rays: (30, 0.18), ring: 0.05, ghosts: (9, 0.7), blades: 0., chroma: 0.35, tint: [[0.65, 0.82, 1.], [0.2, 0.45, 1.], [0.3, 0.6, 1.]] },
    Rig { glow: 1.1, streaks: (6, 0.35, 0.003, 15.), rays: (160, 0.75), ring: 0.5, ghosts: (16, 1.1), blades: 6., chroma: 0.8, tint: [[1., 0.92, 0.8], [1., 0.75, 0.5], [0.6, 0.9, 0.7]] },
    Rig { glow: 0.8, streaks: (3, 0.6, 0.0016, 0.), rays: (24, 0.3), ring: 0.2, ghosts: (7, 0.8), blades: 8., chroma: 0.6, tint: [[0.8, 0.95, 1.], [0.2, 0.8, 0.9], [0.9, 0.3, 0.8]] },
    Rig { glow: 1.4, streaks: (0, 0., 0., 0.), rays: (50, 0.25), ring: 0.15, ghosts: (5, 0.5), blades: 0., chroma: 0.2, tint: [[1., 0.7, 0.35], [1., 0.4, 0.12], [1., 0.6, 0.3]] },
    Rig { glow: 0.5, streaks: (4, 0.5, 0.0025, 45.), rays: (12, 0.5), ring: 0., ghosts: (0, 0.), blades: 4., chroma: 0.3, tint: [[1., 1., 1.], [0.7, 0.85, 1.], [1., 1., 1.]] },
    Rig { glow: 0.9, streaks: (2, 1.2, 0.0018, 0.), rays: (220, 0.9), ring: 0.8, ghosts: (20, 0.9), blades: 7., chroma: 1., tint: [[1., 0.95, 1.], [0.75, 0.5, 1.], [0.5, 1., 0.9]] },
    Rig { glow: 1.2, streaks: (0, 0., 0., 0.), rays: (0, 0.), ring: 0., ghosts: (0, 0.), blades: 0., chroma: 0., tint: [[1., 0.9, 0.75], [1., 0.6, 0.35], [1., 1., 1.]] },
    Rig { glow: 0.6, streaks: (1, 0.9, 0.006, 90.), rays: (40, 0.3), ring: 0.1, ghosts: (6, 0.9), blades: 5., chroma: 0.4, tint: [[0.7, 1., 0.8], [0.15, 0.9, 0.5], [0.4, 1., 0.6]] },
    Rig { glow: 0.9, streaks: (8, 0.28, 0.0022, 0.), rays: (64, 0.4), ring: 0.25, ghosts: (10, 0.9), blades: 8., chroma: 0.7, tint: [[1., 0.8, 0.85], [1., 0.3, 0.45], [1., 0.6, 0.8]] },
];
fn flares(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let s = b.scale;
    let b = canvas(b, cx);
    let g = &RIGS[p.i("style").min(RIGS.len() - 1)];
    let z = cx.size.map(|v| v as f32);
    let k = |n: &str| p.f(n) / 100.;
    // Sumber: titik di layar, atau setiap cahaya di komposisi.
    let mut src: Vec<([f32; 2], f32, [f32; 3])> = vec![];
    if p.i("source") == 1 {
        let cam = camera_view(cx.r.proj, cx.comp, cx.t);
        for l in cx.comp.layers.iter().filter(|l| l.kind == LayerKind::Light && l.visible && l.active(cx.t)) {
            let w = layer_matrix(cx.r.proj, cx.comp, l, cx.t).transform_point3(DVec3::ZERO);
            let (Some(q), Some(g)) = (cam.project(w), l.root.child("light")) else { continue };
            let q2 = cx.r.params(cx.comp, l, g, cx.t);
            if q2.i("type") == 0 || q2.i("type") == 4 { continue }
            let c = q2.c("color");
            // Cahaya yang jauh tampak lebih kecil.
            let d = (cam.zoom / cam.view.transform_point3(w).z.max(1.)) as f32;
            src.push(([q[0] as f32, q[1] as f32], q2.f("intensity").max(0.) / 100. * d.clamp(0.1, 3.), [c[0], c[1], c[2]]));
        }
    } else { let q = p.v2("center"); src.push(([q[0] as f32, q[1] as f32], 1., [1.; 3])) }
    let fl = 1. - k("flicker") * (0.5 + 0.5 * noise1(lt * p.n("speed") * 6., p.n("seed") as u64 ^ 5) as f32).clamp(0., 1.);
    // Penghalang: alpha layer lain di sekitar titik cahaya meredupkannya bertahap.
    let mask = other(cx, p, "mask", s);
    let seen = |q: [f32; 2]| mask.as_ref().map_or(1., |m| { let r = 14f32; let mut a = 0.; for i in 0..24 { let (d, t) = (((i as f32 + 0.5) / 24.).sqrt() * r, i as f32 * 2.4); a += m.sample((q[0] + t.cos() * d) * m.scale - m.ox as f32, (q[1] + t.sin() * d) * m.scale - m.oy as f32)[3] } 1. - a / 24. });
    // Dihitung pada paling banyak 960 piksel lalu dibesarkan; isinya halus sehingga tidak terlihat bedanya.
    let lo = (960. / b.w.max(1) as f32).min(1.);
    let mut f = Buf::new(((b.w as f32 * lo) as usize).max(1), ((b.h as f32 * lo) as usize).max(1), s * lo);
    let u = z[0].max(z[1]);
    let (col, sz, sd) = (p.c("color"), p.f("scale") / 100., p.n("seed") as u64);
    let (kg, ks, kr, ko, kh) = (k("glow") * g.glow, k("streak"), k("rays") * g.rays.1, k("ring") * g.ring, k("ghosts") * g.ghosts.1);
    let (ch, bl) = (k("chroma") * g.chroma, if p.f("blades") >= 3. { p.f("blades") } else { g.blades });
    let hot: Vec<_> = src.iter().map(|(q, a, c)| {
        // Di dekat tepi layar cahaya boleh menguat, seperti kaca yang tersorot miring.
        let e = ((q[0] / z[0] - 0.5).abs().max((q[1] / z[1] - 0.5).abs()) * 2.).clamp(0., 2.);
        (*q, a * k("bright") * fl * seen(*q) * (1. + k("edge") * smooth(0.6, 1., e)) * (1. - smooth(1.2, 1.7, e)), [c[0] * col[0], c[1] * col[1], c[2] * col[2]])
    }).filter(|q| q.1 > 1e-3).collect();
    if hot.is_empty() { return b }
    struct Ghost { at: f32, r: f32, a: f32, c: [f32; 3], hollow: f32, rot: f32 }
    let gh: Vec<Ghost> = (0..g.ghosts.0 as u64).map(|i| { let r = |k: u64| rnd(sd ^ 0xF1A2E, i * 7 + k) as f32; Ghost { at: lerp(0.25, 2.35, (i as f32 + r(0)) / g.ghosts.0 as f32), r: lerp(0.008, 0.075, r(1).powf(1.8)) * (1. + 0.5 * r(2)), a: 0.05 + 0.13 * r(3), c: { let h = r(4); std::array::from_fn(|k| lerp(g.tint[2][k], [1., 0.6, 0.35][k], h) * (0.5 + 0.5 * r(5))) }, hollow: r(6), rot: 0.3 + r(2) * 0.2 } }).collect();
    let fs = f.scale;
    let (ox, oy) = (b.ox as f32 * lo, b.oy as f32 * lo);
    let ang = p.f("angle").to_radians();
    f.map(|x, y, _| {
        let (px, py) = ((x as f32 + 0.5 + ox) / fs, (y as f32 + 0.5 + oy) / fs);
        let mut l = [0f32; 3];
        for (i, (c, a, tc)) in hot.iter().enumerate() {
            let (dx, dy) = ((px - c[0]) / u / sz, (py - c[1]) / u / sz);
            let d = dx.hypot(dy);
            let t = dy.atan2(dx) + ang;
            let mut e = [0f32; 3];
            // Inti dan lingkar cahaya: tiga peluruhan berbeda, dari putih ke warna tepi.
            let core = kg * 0.0006 / (d * d + 0.00016);
            let (h1, h2) = (kg * (-d * 14.).exp() * 0.5, kg * (-d * 4.5).exp() * 0.14);
            for j in 0..3 { e[j] += core * lerp(1., g.tint[0][j], 0.35) + h1 * g.tint[0][j] + h2 * g.tint[1][j] }
            if kr > 0. && g.rays.0 > 0 {
                let n = g.rays.0 as f32;
                let q = (noise3(t.cos() * n * 0.16, t.sin() * n * 0.16, lt as f32 * p.f("speed") * 0.3, 21 + i as u32).abs() * 1.6).min(1.).powi(3) + (noise3(t.cos() * n * 0.5, t.sin() * n * 0.5, 3., 22) * 0.5 + 0.5).powi(6) * 0.7;
                let r = kr * q * (-d * 7.).exp() * 0.75 * smooth(0., 0.02, d);
                for j in 0..3 { e[j] += r * lerp(g.tint[0][j], g.tint[1][j], (d * 6.).min(1.)) }
            }
            if ks > 0. {
                let (n, len, w, a0) = g.streaks;
                for j in 0..n {
                    let q = a0.to_radians() + ang + j as f32 * PI / n as f32;
                    let (sn, cs) = q.sin_cos();
                    let (m, v) = ((dx * cs + dy * sn).abs(), (-dx * sn + dy * cs).abs());
                    let ww = w * (1. + 0.6 / (1. + m * 40.));
                    let r = ks * ((-(v / ww).powi(2)).exp() + 0.12 * (-v / (ww * 6.)).exp()) * (-m / (len * 0.28)).exp() * 0.9;
                    for c in 0..3 { e[c] += r * lerp(1., g.tint[1][c], smooth(0.02, 0.2, m)) }
                }
            }
            if ko > 0. {
                // Cincin pelangi: tiap warna punya jari-jari sendiri.
                let shimmer = 0.6 + 0.4 * noise3(t.cos() * 9., t.sin() * 9., 1., 23);
                for j in 0..3 { let r = 0.155 + (j as f32 - 1.) * -0.008 * (0.4 + ch); e[j] += ko * 0.2 * shimmer * (-((d - r) / 0.0075).powi(2)).exp() }
            }
            for j in 0..3 { l[j] += e[j] * a * tc[j] }
            if kh > 0. {
                let mid = [z[0] / 2., z[1] / 2.];
                for h in &gh {
                    let q = [c[0] + (mid[0] - c[0]) * h.at, c[1] + (mid[1] - c[1]) * h.at];
                    let (gx, gy) = ((px - q[0]) / u, (py - q[1]) / u);
                    let r = h.r * (1. + 0.4 * h.at) * sz;
                    let d = gx.hypot(gy);
                    if d > r * 1.35 { continue }
                    let d = if bl >= 3. { let w = TAU / bl; let t = (gy.atan2(gx) + h.rot).rem_euclid(w) - w / 2.; d * t.cos() / (w / 2.).cos() * 0.97 } else { d };
                    for j in 0..3 {
                        let r = r * (1. + (j as f32 - 1.) * 0.045 * ch);
                        let v = d / r;
                        let m = (1. - smooth(0.93, 1., v)) * lerp(1., 0.25 + 1.3 * v.powi(5), h.hollow);
                        l[j] += m * h.a * h.c[j] * kh * a * tc[j];
                    }
                }
            }
        }
        [l[0], l[1], l[2], 1.]
    });
    // Debu di kaca depan hanya tampak bila tersorot.
    let dirt = k("dirt");
    if dirt > 0. {
        let r = f.w as f32 * 0.06;
        let g = gauss(&f, r, r, true);
        let w = f.w;
        f.map(|x, y, q| {
            let (u, v) = ((x as f32 + ox) / fs / u * 26., (y as f32 + oy) / fs / u * 26.);
            let mut m = 0f32;
            for z in [1f32, 2.3] {
                let (i, j) = ((u * z).floor(), (v * z).floor());
                for a in -1..=1 { for e in -1..=1 {
                    let id = hash((i as i64 + a) as u64 ^ ((j as i64 + e) as u64) << 24 ^ sd << 48 ^ z.to_bits() as u64);
                    if rnd(id, 0) > 0.4 { continue }
                    let (cx, cy, r) = (i + a as f32 + rnd(id, 1) as f32, j + e as f32 + rnd(id, 2) as f32, 0.12 + 0.6 * (rnd(id, 3) as f32).powi(2));
                    let d = (u * z - cx).hypot(v * z - cy) / r;
                    m = m.max((1. - smooth(0.75, 1., d)) * (0.3 + 0.5 * d.powi(4)) * (0.3 + 0.7 * rnd(id, 4) as f32));
                } }
            }
            m += (noise3(u * 3., v * 0.4, 0., 61).abs() * noise3(u * 0.7, v * 5., 0., 62).abs()) * 0.5;
            let h = g.px[y * w + x];
            std::array::from_fn(|c| if c == 3 { 1. } else { q[c] + h[c] * m * dirt * 3. })
        });
    }
    let only = p.b("only");
    let mut o = if only { b.like() } else { b };
    o.map(|x, y, q| {
        let v = f.sample_clamp((x as f32 + 0.5) * lo, (y as f32 + 0.5) * lo);
        // Kurva film supaya pusat yang sangat terang tetap halus menuju putih.
        light(q, std::array::from_fn(|c| 1. - (-v[c] * 1.25).exp()))
    });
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
    let get = |k: f64| {
        let t = tin + (k / fps).clamp(0., (cx.layer.tout - tin - 0.5 / cf).max(0.)) + 1e-6;
        if matches!(cx.layer.kind, LayerKind::Shape | LayerKind::Text) { at_time(cx, t, b.scale).map(Arc::new) } else { cx.r.layer_content(cx.comp, cx.layer, t, b.scale, cx.depth + 1, Some(cx.index)) }
    };
    let one = |u: f64| -> Option<Buf> {
        let f = u * fps;
        let (a, k) = (f.floor(), (f - f.floor()) as f32);
        match p.i("interp") {
            0 => get((f + 1e-4).floor()).map(|a| (*a).clone()),
            _ if !(0.002..=0.998).contains(&k) => get(f.round()).map(|a| (*a).clone()),
            1 => { let (a, z) = (get(a)?, get(a + 1.)?); crate::retime::blend(&[(a, 1. - k), (z, k)]) }
            _ => { let (x, z) = (get(a)?, get(a + 1.)?); Some(crate::retime::between(&cx.r.cache.flows, &x, &z, k)) }
        }
    };
    let mb = p.f("blur") / 100.;
    if mb <= 0. { return one(u).unwrap_or(b) }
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
pub(crate) struct LeakMap(Buf);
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
