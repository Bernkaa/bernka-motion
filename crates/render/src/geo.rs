//! Geometri buatan: bentuk dasar 3D serta ekstrusi teks dan shape.
use crate::mesh::{Mat, Model, NodeT, Prim, Texture, Vert};
use crate::vector::{Draw, Paint};
use crate::Buf;
use bm_core::eval::Params;
use bm_core::value::{BPath, BPt};
use glam::{Quat, Vec2, Vec3, Vec4};
use std::f32::consts::{PI, TAU};

#[derive(Default)]
struct Build {
    v: Vec<Vert>,
    t: Vec<[u32; 3]>,
}
impl Build {
    fn v(&mut self, p: Vec3, n: Vec3, uv: Vec2) -> u32 {
        self.v.push(Vert { p, n, uv, joints: [0; 4], weights: [0.; 4] });
        self.v.len() as u32 - 1
    }
    /// Permukaan berparameter (u, v) dalam 0..1; `f` memberi titik dan normal.
    fn grid(&mut self, nu: usize, nv: usize, f: impl Fn(f32, f32) -> (Vec3, Vec3)) {
        let o = self.v.len() as u32;
        for j in 0..=nv { for i in 0..=nu {
            let (u, v) = (i as f32 / nu as f32, j as f32 / nv as f32);
            let (p, n) = f(u, v);
            self.v(p, n.normalize_or(Vec3::Y), Vec2::new(u, v));
        } }
        let w = nu as u32 + 1;
        for j in 0..nv as u32 { for i in 0..nu as u32 { let a = o + j * w + i; self.t.push([a, a + 1, a + w]); self.t.push([a + 1, a + w + 1, a + w]) } }
    }
}
fn model(prims: Vec<(Build, Mat)>, texs: Vec<Texture>) -> Option<Model> {
    let mut m = Model { texs: texs.into_iter().map(std::sync::Arc::new).collect(), raw: true, ..Default::default() };
    for (b, mt) in prims {
        if b.t.is_empty() { continue }
        m.prims.push(Prim { verts: b.v, tris: b.t, mat: m.mats.len() });
        m.mats.push(mt);
    }
    m.nodes.push(NodeT { parent: None, t: Vec3::ZERO, r: Quat::IDENTITY, s: Vec3::ONE, prims: (0..m.prims.len()).collect(), skin: None });
    m.finish().ok()
}
/// Warna sRGB dari panel menjadi linear.
fn color(c: [f32; 4], a: f32) -> Vec4 {
    Vec4::new(crate::mesh::lin(c[0]), crate::mesh::lin(c[1]), crate::mesh::lin(c[2]), a)
}
/// Gambar menjadi tekstur. Bagian tembus diisi warna terdekat supaya tepi tidak gelap.
pub fn texture(b: &Buf, keep_alpha: bool) -> Texture {
    let mut lv: Vec<(usize, usize, Vec<[f32; 4]>)> = vec![(b.w, b.h, b.px.clone())];
    while let Some((w, h, s)) = lv.last().filter(|l| l.0 > 1 || l.1 > 1) {
        let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
        let mut d = vec![[0f32; 4]; nw * nh];
        for y in 0..*h { for x in 0..*w { let q = &mut d[y / 2 * nw + x / 2]; for c in 0..4 { q[c] += s[y * w + x][c] } } }
        for q in &mut d { if q[3] > 1. { let k = 1. / q[3]; q.iter_mut().for_each(|v| *v *= k) } }
        lv.push((nw, nh, d));
    }
    for i in (0..lv.len() - 1).rev() {
        let (a, z) = lv.split_at_mut(i + 1);
        let ((w, h, s), (nw, _, up)) = (&mut a[i], &z[0]);
        for y in 0..*h { for x in 0..*w {
            let q = &mut s[y * *w + x];
            let u = up[y / 2 * nw + x / 2];
            let r = 1. - q[3].min(1.);
            for c in 0..4 { q[c] += u[c] * r }
        } }
    }
    let px = lv[0].2.iter().zip(&b.px).map(|(q, o)| { let k = 1. / q[3].max(1e-4); let f = |c: usize| (q[c] * k * 255.).clamp(0., 255.).round() as u8; [f(0), f(1), f(2), if keep_alpha { (o[3] * 255.).round() as u8 } else { 255 }] }).collect();
    Texture::new(b.w, b.h, px)
}
/// Bahan dari panel objek adegan.
pub fn material(p: &Params) -> Mat {
    let a = (p.f("opacity") / 100.).clamp(0., 1.);
    let mut m = Mat { color: color(p.c("color"), a), metal: p.f("metal") / 100., rough: p.f("rough") / 100., alpha: if a < 0.999 { 2 } else { 0 }, ..Default::default() };
    m.emissive = (color(p.c("emit"), 1.) * (p.f("glow") / 100.)).truncate();
    if let Some(k) = p.group.prop("sss").map(|_| p.f("sss") / 100.).filter(|k| *k > 0.) { m.sss = color(p.c("sss_color"), 1.).truncate() * k }
    if p.group.prop("wire").is_some() { m.wire = p.f("wire"); if m.wire > 0. { m.alpha = 1 } }
    m
}
/// Peta ketinggian (terang gambar) menjadi peta normal.
pub fn bumps(b: &Buf, k: f32) -> Texture {
    let l = |x: i32, y: i32| crate::buf::luma(b.clamped(x, y));
    let px = (0..b.w * b.h).map(|i| {
        let (x, y) = ((i % b.w) as i32, (i / b.w) as i32);
        let n = Vec3::new((l(x - 1, y) - l(x + 1, y)) * k * 6., (l(x, y + 1) - l(x, y - 1)) * k * 6., 1.).normalize();
        let f = |v: f32| ((v * 0.5 + 0.5) * 255.).round() as u8;
        [f(n.x), f(n.y), f(n.z), 255]
    }).collect();
    Texture::new(b.w, b.h, px)
}
/// Bentuk dasar; pusatnya di tengah bidang layer.
pub fn shape(p: &Params, tex: Option<&Buf>) -> Option<Model> {
    let z = p.get("size").v3().map(|v| (v as f32 / 2.).max(0.05));
    let (rx, ry, rz) = (z[0], z[1], z[2]);
    let c = Vec3::new(rx, ry, 0.);
    let n = p.i("detail").clamp(3, 256);
    let tube = (p.f("tube") / 100.).clamp(0.01, 1.);
    let rd = (p.f("round") / 100.).clamp(0., 1.) * rx.min(ry).min(rz);
    let mut b = Build::default();
    // Elipsoid: normal mengikuti gradien permukaan, bukan arah titiknya.
    let nr = |d: Vec3| Vec3::new(d.x / rx, d.y / ry, d.z / rz);
    let ring = |b: &mut Build, y: f32, r: f32, up: f32| {
        let o = b.v(c + Vec3::new(0., y, 0.), Vec3::Y * up, Vec2::splat(0.5));
        for i in 0..=n { let a = i as f32 / n as f32 * TAU; b.v(c + Vec3::new(a.cos() * rx * r, y, a.sin() * rz * r), Vec3::Y * up, Vec2::new(0.5 + a.cos() / 2., 0.5 + a.sin() / 2.)); }
        for i in 0..n as u32 { b.t.push(if up < 0. { [o, o + 1 + i, o + 2 + i] } else { [o, o + 2 + i, o + 1 + i] }) }
    };
    match p.i("shape") {
        0 => b.grid(n, n / 2 + 1, |u, v| { let (a, e) = (-u * TAU + PI / 2., v * PI); let d = Vec3::new(e.sin() * a.cos(), -e.cos(), -e.sin() * a.sin()); (c + d * Vec3::new(rx, ry, rz), nr(d)) }),
        1 => {
            // Titik sudut dirapatkan supaya lengkung tepinya halus.
            let k = if rd > 0.01 { (n / 6).clamp(2, 10) } else { 0 };
            let line = |h: f32| -> Vec<f32> { let e = h - rd; if k == 0 { return vec![-h, h] } let a: Vec<f32> = (0..=k).map(|i| rd * (PI / 4. * (1. - i as f32 / k as f32)).tan()).collect(); a.iter().map(|t| -e - t).chain(a.iter().rev().map(|t| e + t)).collect() };
            let h = Vec3::new(rx, ry, rz);
            for (ax, sg) in [(2, -1.), (2, 1.), (0, -1.), (0, 1.), (1, -1.), (1, 1.)] {
                let (iu, iv) = match ax { 0 => (2, 1), 1 => (0, 2), _ => (0, 1) };
                let (lu, lv) = (line(h[iu]), line(h[iv]));
                let o = b.v.len() as u32;
                for y in &lv { for x in &lu {
                    let mut q = Vec3::ZERO;
                    q[ax] = h[ax] * sg;
                    q[iu] = *x;
                    q[iv] = *y;
                    let i = q.clamp(-(h - rd), h - rd);
                    let mut m = Vec3::ZERO;
                    m[ax] = sg;
                    let (p, m) = if k > 0 { let m = (q - i).normalize_or(m); (i + m * rd, m) } else { (q, m) };
                    let mut u = Vec2::new(x / h[iu] / 2. + 0.5, y / h[iv] / 2. + 0.5);
                    // Gambar tidak terbalik dilihat dari luar.
                    if ax == 2 && sg > 0. || ax == 0 && sg > 0. { u.x = 1. - u.x }
                    b.v(c + p, m, u);
                } }
                let w = lu.len() as u32;
                for j in 0..lv.len() as u32 - 1 { for i in 0..w - 1 { let a = o + j * w + i; b.t.push([a, a + 1, a + w]); b.t.push([a + 1, a + w + 1, a + w]) } }
            }
        }
        2 => {
            // Silinder dengan tepi membulat bila Roundness > 0.
            let r = rd / rx.min(rz).max(0.01);
            let k = if rd > 0.01 { 6 } else { 0 };
            for i in 0..k { let (a0, a1) = (i as f32 / k as f32 * PI / 2., (i + 1) as f32 / k as f32 * PI / 2.);
                for s in [-1f32, 1.] { b.grid(n, 1, |u, v| { let e = if v < 0.5 { a0 } else { a1 }; let a = -u * TAU + PI / 2.; let q = 1. - r + r * e.cos(); (c + Vec3::new(a.cos() * rx * q, s * (ry - rd + rd * e.sin()), -a.sin() * rz * q), Vec3::new(a.cos() * e.cos(), s * e.sin(), -a.sin() * e.cos())) }) } }
            b.grid(n, 1, |u, v| { let a = -u * TAU + PI / 2.; (c + Vec3::new(a.cos() * rx, (v * 2. - 1.) * (ry - rd), -a.sin() * rz), Vec3::new(a.cos() / rx, 0., -a.sin() / rz)) });
            ring(&mut b, -ry, 1. - r, -1.);
            ring(&mut b, ry, 1. - r, 1.);
        }
        3 => {
            b.grid(n, n / 3 + 2, |u, v| { let a = -u * TAU + PI / 2.; (c + Vec3::new(a.cos() * rx * v, (v * 2. - 1.) * ry, -a.sin() * rz * v), Vec3::new(a.cos() / rx, -1. / (2. * ry), -a.sin() / rz)) });
            ring(&mut b, ry, 1., 1.);
        }
        4 => {
            // Torus menghadap kamera, seperti cincin.
            let t = tube * 0.5 * rx.min(ry);
            b.grid(n, n / 2 + 3, |u, v| { let (a, e) = (u * TAU, v * TAU); let (cx, cy) = (a.cos() * (rx - t), a.sin() * (ry - t)); let m = Vec3::new(a.cos() * e.cos(), a.sin() * e.cos(), -e.sin()); (c + Vec3::new(cx, cy, 0.) + m * t, m) });
        }
        5 => {
            let r = rx.min(rz).min(ry);
            let q = ry - r;
            b.grid(n, n + 1, |u, v| { let (a, e) = (-u * TAU + PI / 2., v * PI); let d = Vec3::new(e.sin() * a.cos(), -e.cos(), -e.sin() * a.sin()); (c + d * r + Vec3::Y * if v < 0.5 { -q } else { q }, d) });
        }
        _ => b.grid(1, 1, |u, v| (c + Vec3::new((u * 2. - 1.) * rx, (v * 2. - 1.) * ry, 0.), Vec3::NEG_Z)),
    }
    let mut m = Mat { color: color(p.c("color"), 1.), metal: p.f("metal") / 100., rough: p.f("rough") / 100., ..Default::default() };
    let e = color(p.c("emit"), 1.) * (p.f("glow") / 100.);
    m.emissive = e.truncate();
    let mut tx = vec![];
    if let Some(t) = tex {
        tx.push(texture(t, true));
        m.tex[0] = Some(0);
        m.color = Vec4::ONE;
        // Tekstur tembus dipotong di setengah alpha.
        if t.px.iter().any(|q| q[3] < 0.99) { m.alpha = 1 }
    }
    model(vec![(b, m)], tx)
}

fn outline(d: &Draw) -> Vec<Vec<Vec<[f64; 2]>>> {
    use i_overlay::core::{fill_rule::FillRule as F, overlay_rule::OverlayRule as O};
    use i_overlay::float::single::SingleFloatOverlay;
    let Some(p) = d.path.clone().transform(d.t) else { return vec![] };
    let mut v: Vec<BPath> = vec![];
    let f = |p: tiny_skia::Point| [p.x as f64, p.y as f64];
    use tiny_skia::PathSegment as S;
    for s in p.segments() {
        match s {
            S::MoveTo(a) => v.push(BPath { pts: vec![BPt::corner(a.x as f64, a.y as f64)], closed: true }),
            S::LineTo(a) => if let Some(q) = v.last_mut() { q.pts.push(BPt::corner(a.x as f64, a.y as f64)) },
            S::QuadTo(c, a) => {
                let (c, a) = (f(c), f(a));
                let k = |p: [f64; 2]| [(c[0] - p[0]) * 2. / 3., (c[1] - p[1]) * 2. / 3.];
                if let Some(q) = v.last_mut() { if let Some(l) = q.pts.last_mut() { l.o = k(l.p) } q.pts.push(BPt { p: a, i: k(a), o: [0.; 2] }) }
            }
            S::CubicTo(b, c, a) => {
                let (b, c, a) = (f(b), f(c), f(a));
                if let Some(q) = v.last_mut() { if let Some(l) = q.pts.last_mut() { l.o = [b[0] - l.p[0], b[1] - l.p[1]] } q.pts.push(BPt { p: a, i: [c[0] - a[0], c[1] - a[1]], o: [0.; 2] }) }
            }
            S::Close => {}
        }
    }
    let c: Vec<Vec<[f64; 2]>> = v.iter().map(crate::vector::poly).filter(|c| c.len() > 2).collect();
    c.overlay(&Vec::<Vec<[f64; 2]>>::new(), O::Subject, if d.rule == tiny_skia::FillRule::EvenOdd { F::EvenOdd } else { F::NonZero })
}
/// Teks atau shape menjadi benda padat. `front` = gambar datarnya, dipakai sebagai warna permukaan depan.
pub fn extrude(draws: &[Draw], g: &Params, front: &Buf) -> Option<Model> {
    let (depth, style, bev) = (g.f("depth").max(0.01), g.i("bevel"), g.f("bevel_size").max(0.));
    let (metal, rough) = (g.f("metal") / 100., g.f("rough") / 100.);
    let own_side = g.b("side_on").then(|| color(g.c("side"), 1.));
    let fs = front.scale;
    let uv = |x: f32, y: f32| Vec2::new((x * fs - front.ox as f32) / front.w as f32, (y * fs - front.oy as f32) / front.h as f32);
    let mut out: Vec<(Build, Mat)> = vec![];
    let mut slot: std::collections::HashMap<(u32, bool), usize> = Default::default();
    let base = Mat { metal, rough, tex: [Some(0), None, None, None, None], ..Default::default() };
    for (k, d) in draws.iter().enumerate() {
        let op = (d.opacity.clamp(0., 1.) * 32.).round() as u32;
        if op == 0 { continue }
        let (al, mode) = (op as f32 / 32., if op < 32 { 2 } else { 0 });
        // Isian yang menumpuk pada bidang sama dipisah sedikit supaya tidak saling bergetar.
        let z0 = -(k as f32) * 0.02;
        let pa = match &d.paint { Paint::Solid(c) => c[3], _ => 1. };
        if pa <= 0. { continue }
        let mut id = |side: bool, out: &mut Vec<(Build, Mat)>| *slot.entry((op, side)).or_insert_with(|| {
            let m = match (side, own_side) { (true, Some(c)) => Mat { color: Vec4::new(c.x, c.y, c.z, al), alpha: mode, tex: [None; 5], ..base.clone() }, _ => Mat { color: Vec4::new(1., 1., 1., al), alpha: mode, ..base.clone() } };
            out.push((Build::default(), m));
            out.len() - 1
        });
        let (fi, si) = (id(false, &mut out), id(true, &mut out));
        for sh in outline(d) {
            let (mut area, mut per) = (0f64, 0f64);
            for c in &sh { for i in 0..c.len() { let (a, b) = (c[i], c[(i + 1) % c.len()]); area += (a[0] * b[1] - b[0] * a[1]) / 2.; per += (b[0] - a[0]).hypot(b[1] - a[1]) } }
            let area = area.abs();
            if area < 0.05 { continue }
            // Bevel tidak boleh lebih tebal daripada batang hurufnya.
            let bv = if style == 0 { 0. } else { bev.min((area / per.max(1e-6)) as f32 * 0.85).min(depth * 0.48) };
            let steps: Vec<(f32, f32)> = match (style, bv > 0.05) {
                (_, false) => vec![(0., 0.)],
                (1, _) => vec![(1., 0.), (0., 1.)],
                _ => (0..=5).map(|i| { let a = i as f32 / 5. * PI / 2.; (1. - a.sin(), 1. - a.cos()) }).collect(),
            };
            // Arah ke dalam tiap titik; orientasi kontur menentukan mana sisi luar.
            let sum = |c: &Vec<[f64; 2]>| (0..c.len()).map(|i| { let (a, b) = (c[i], c[(i + 1) % c.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>();
            let rings: Vec<(Vec<Vec2>, Vec<Vec2>, Vec<[Vec2; 2]>)> = sh.iter().enumerate().map(|(ci, c)| {
                let s = (sum(c).signum() * if ci == 0 { 1. } else { -1. }) as f32;
                let p: Vec<Vec2> = c.iter().map(|q| Vec2::new(q[0] as f32, q[1] as f32)).collect();
                let n = p.len();
                // Normal keluar tiap tepi.
                let e: Vec<Vec2> = (0..n).map(|i| { let d = (p[(i + 1) % n] - p[i]).normalize_or_zero(); Vec2::new(d.y, -d.x) * s }).collect();
                let inw = (0..n).map(|i| { let (a, b) = (e[(i + n - 1) % n], e[i]); let m = (a + b).normalize_or(b); -m / m.dot(b).max(0.4) }).collect();
                // Tepi yang hampir segaris berbagi normal supaya lengkung tampak halus.
                let nn = (0..n).map(|i| { let (a, b) = (e[(i + n - 1) % n], e[i]); if a.dot(b) > 0.8 { let m = (a + b).normalize_or(b); [m, m] } else { [a, b] } }).collect();
                (p, inw, nn)
            }).collect();
            for back in [false, true] {
                let (mut flat, mut holes, mut pts) = (vec![], vec![], vec![]);
                for (i, (p, inw, _)) in rings.iter().enumerate() {
                    if i > 0 { holes.push(pts.len()) }
                    for (q, d) in p.iter().zip(inw) { let q = *q + *d * bv; flat.extend([q.x as f64, q.y as f64]); pts.push(q) }
                }
                let Ok(t) = earcutr::earcut(&flat, &holes, 2) else { continue };
                let b = &mut out[if back { si } else { fi }].0;
                let o = b.v.len() as u32;
                let (z, n) = if back { (depth, Vec3::Z) } else { (z0, Vec3::NEG_Z) };
                for q in &pts { b.v(q.extend(z), n, uv(q.x, q.y)); }
                b.t.extend(t.chunks_exact(3).map(|t| [o + t[0] as u32, o + t[1] as u32, o + t[2] as u32]));
            }
            for (p, inw, nn) in &rings {
                let n = p.len();
                // Profil dari depan ke belakang: (masuk, kedalaman, miring normal ke depan).
                let mut prof: Vec<(f32, f32)> = steps.iter().map(|(i, z)| (i * bv, z0 + z * bv)).collect();
                let m = prof.len();
                prof.extend(steps.iter().rev().map(|(i, z)| (i * bv, depth - z * bv)));
                for w in 0..prof.len() - 1 {
                    let ((i0, a0), (i1, a1)) = (prof[w], prof[w + 1]);
                    if (a1 - a0).abs() < 1e-5 && (i1 - i0).abs() < 1e-5 { continue }
                    // Bidang bevel memakai warna depan, dinding memakai warna sisi.
                    let b = &mut out[if w + 1 < m { fi } else { si }].0;
                    let tilt = |t: f32| if style == 2 && bv > 0.05 && w + 1 != m { let a = if w + 1 < m { (w as f32 + t) / 5. } else { 1. - ((w - m) as f32 + t) / 5. }; let a = a * PI / 2.; (a.sin(), if w + 1 < m { -a.cos() } else { a.cos() }) } else { let (di, dz) = (i1 - i0, a1 - a0); let l = di.hypot(dz).max(1e-6); (dz / l, di / l) };
                    let (t0, t1) = (tilt(0.), tilt(1.));
                    for i in 0..n {
                        let j = (i + 1) % n;
                        let q = |k: usize, ins: f32, z: f32, nm: Vec2, t: (f32, f32)| { let x = p[k] + inw[k] * ins; let u = p[k] + inw[k] * (ins + 1.2 / fs).min(ins + 2.); (x.extend(z), (nm * t.0).extend(t.1), uv(u.x, u.y)) };
                        let v = [q(i, i0, a0, nn[i][1], t0), q(j, i0, a0, nn[j][0], t0), q(j, i1, a1, nn[j][0], t1), q(i, i1, a1, nn[i][1], t1)];
                        let o = b.v.len() as u32;
                        for (p, n, u) in v { b.v(p, n.normalize_or(Vec3::Z), u); }
                        b.t.push([o, o + 1, o + 2]);
                        b.t.push([o, o + 2, o + 3]);
                    }
                }
            }
        }
    }
    model(out, vec![texture(front, false)])
}

/// Batas segitiga hasil penggandaan supaya komposisi besar tidak menghabiskan memori.
const MAX_TRIS: usize = 4_000_000;
/// Susunan salinan: grid, cincin, bola, spiral, atau sebaran acak.
pub fn places(p: &Params, size: Vec3) -> Vec<glam::Affine3A> {
    use bm_core::noise::rnd;
    let (mode, sp) = (p.i("mode"), Vec3::from(p.get("spacing").v3().map(|v| v as f32)));
    let (nx, ny, nz) = (p.i("nx").max(1), p.i("ny").max(1), p.i("nz").max(1));
    let n = if mode == 0 { nx * ny * nz } else { p.i("count").max(1) };
    let (rad, sd, face) = (p.f("radius"), p.n("seed") as u64, p.b("face"));
    let (turn, rr) = (p.get("turn").v3().map(|v| (v as f32).to_radians()), p.f("rand_rot") / 100.);
    let (rp, sc0, rs, grow) = (Vec3::from(p.get("rand_pos").v3().map(|v| v as f32)), p.f("scale") / 100., p.f("rand_scale") / 100., (p.f("done") / 100.).clamp(0., 1.));
    let step = p.f("step") / 100.;
    let mid = size;
    (0..n).filter_map(|i| {
        let r = |k: u64| rnd(sd ^ 0x3D, i as u64 * 16 + k) as f32 * 2. - 1.;
        let f = i as f32 / n.max(1) as f32;
        let (mut at, mut dir) = match mode {
            0 => (Vec3::new((i % nx) as f32 - (nx - 1) as f32 / 2., (i / nx % ny) as f32 - (ny - 1) as f32 / 2., (i / nx / ny) as f32 - (nz - 1) as f32 / 2.) * sp, Vec3::Z),
            // Cincin mendatar mengelilingi sumbu tegak.
            1 => { let a = f * std::f32::consts::TAU; let d = Vec3::new(a.sin(), 0., -a.cos()); (d * rad, d) }
            // Bola Fibonacci: jarak antarsalinan hampir sama di seluruh permukaan.
            2 => { let z = 1. - 2. * (i as f32 + 0.5) / n as f32; let a = i as f32 * 2.399_963; let k = (1. - z * z).max(0.).sqrt(); let d = Vec3::new(k * a.cos(), z, k * a.sin()); (d * rad, d) }
            3 => { let a = i as f32 * sp.x.max(1.) / rad.max(1.); let d = Vec3::new(a.sin(), 0., -a.cos()); (d * rad + Vec3::Y * (i as f32 - (n - 1) as f32 / 2.) * sp.y / 10., d) }
            _ => (Vec3::ZERO, Vec3::Z),
        };
        at += rp * Vec3::new(r(0), r(1), r(2)) * if mode == 4 { 1. } else { 0.5 };
        if mode == 4 && dir == Vec3::ZERO { dir = Vec3::Z }
        // Kemunculan bertahap: tiap salinan tumbuh bergantian.
        let g = if grow >= 1. { 1. } else { crate::buf::smooth(0., 1., (grow * 1.35 - f) / 0.35) };
        let s = sc0 * (1. - rs * (r(3) * 0.5 + 0.5)) * (1. + step * f) * g;
        if s <= 1e-4 { return None }
        let q = glam::Quat::from_euler(glam::EulerRot::YXZ, turn[1] * i as f32 + r(4) * std::f32::consts::PI * rr, turn[0] * i as f32 + r(5) * std::f32::consts::PI * rr, turn[2] * i as f32 + r(6) * std::f32::consts::PI * rr);
        // Menghadap keluar: sisi depan (z negatif) mengikuti arah dari pusat.
        let o = if face && matches!(mode, 1..=3) { let yaw = (-dir.x).atan2(-dir.z); let pit = dir.y.clamp(-1., 1.).asin(); glam::Quat::from_rotation_y(yaw) * glam::Quat::from_rotation_x(pit) } else { glam::Quat::IDENTITY };
        Some(glam::Affine3A::from_translation(mid + at) * glam::Affine3A::from_scale_rotation_translation(Vec3::splat(s), o * q, Vec3::ZERO) * glam::Affine3A::from_translation(-mid))
    }).collect()
}
pub fn replicate(m: &crate::mesh::Posed, p: &Params) -> crate::mesh::Posed {
    let (a, b) = m.bounds();
    let mut v = places(p, (a + b) / 2.);
    v.truncate((MAX_TRIS / m.tris.len().max(1)).max(1));
    m.many(&v)
}
/// Puntir, runcingkan, lengkungkan, gelombangkan, dan pecahkan bentuk 3D.
pub fn deform(m: &crate::mesh::Posed, p: &Params) -> crate::mesh::Posed {
    use bm_core::noise::{noise3, rnd};
    if m.tris.is_empty() { return crate::mesh::Posed { tris: vec![], bvh: Default::default() } }
    let (a, b) = m.bounds();
    let (c, z) = ((a + b) / 2., (b - a).max(Vec3::splat(1e-3)));
    let (twist, taper, bend) = (p.f("twist").to_radians(), p.f("taper") / 100., p.f("bend").to_radians());
    let (na, ns, ne) = (p.f("noise"), p.f("noise_size").max(1.), p.f("evolution") / 90.);
    let (boom, sd, grav) = (p.f("explode") / 100., p.n("seed") as u64, p.f("fall") / 100.);
    let r = z.max_element() / 2.;
    // Bidang datar yang besar dibelah dulu supaya bisa melengkung.
    let split;
    let m = if twist != 0. || taper != 0. || bend != 0. || na != 0. || boom > 0. { split = crate::mesh::Posed { tris: m.fine(r / if boom > 0. { 20. } else { 14. }, 400_000), bvh: crate::mesh::Bvh::default() }; &split } else { m };
    let f = move |q: Vec3| {
        let mut q = q - c;
        let v = q.y / z.y;
        if taper != 0. { let k = (1. - taper * (0.5 - v)).max(0.); q.x *= k; q.z *= k }
        if twist != 0. { let (s, k) = (twist * v).sin_cos(); q = Vec3::new(q.x * k - q.z * s, q.y, q.x * s + q.z * k) }
        if bend.abs() > 1e-4 {
            // Melengkung mengikuti busur; panjang garis tengah tetap.
            let rad = z.x / bend;
            let (s, k) = (q.x / rad).sin_cos();
            q = Vec3::new((rad - q.z) * s, q.y, rad - (rad - q.z) * k);
        }
        if na != 0. { let g = q / ns; q += Vec3::new(noise3(g.x, g.y, g.z + ne, 31), noise3(g.x + 19.1, g.y, g.z + ne, 32), noise3(g.x, g.y + 47.7, g.z + ne, 33)) * na }
        q + c
    };
    let shift = move |i: usize| {
        if boom <= 0. { return glam::Affine3A::IDENTITY }
        let q = m.tris[i];
        // Pecahan kecil: segitiga berdekatan dalam satu sel terbang bersama.
        let o = (q.p[0] + q.p[1] + q.p[2]) / 3. - c;
        let cell = (o / (r * 0.22)).floor();
        let id = (cell.x as i64 as u64).wrapping_mul(73_856_093) ^ (cell.y as i64 as u64).wrapping_mul(19_349_663) ^ (cell.z as i64 as u64).wrapping_mul(83_492_791) ^ sd;
        let k = |n: u64| rnd(id, n) as f32 * 2. - 1.;
        let d = ((cell + 0.5).normalize_or_zero() + Vec3::new(k(0), k(1), k(2)) * 0.7) * r * boom * (1.2 + k(3) * 0.8) + Vec3::Y * grav * r * boom * boom * 2.;
        // Tiap pecahan berputar utuh di sekitar titik tengah selnya.
        let mid = (cell + 0.5) * r * 0.22 + c;
        glam::Affine3A::from_translation(mid + d) * glam::Affine3A::from_quat(glam::Quat::from_scaled_axis(Vec3::new(k(4), k(5), k(6)) * boom * 4.)) * glam::Affine3A::from_translation(-mid)
    };
    m.bent(&f, &shift, r * 1e-3 + 0.01)
}

/// Pindahkan, putar, dan skalakan satu bagian model di sekitar titik tengahnya.
pub fn part(m: &crate::mesh::Posed, p: &Params) -> crate::mesh::Posed {
    use rayon::prelude::*;
    let id = p.i("part").max(1) as u32;
    let (a, b) = m.tris.iter().filter(|t| t.part == id).flat_map(|t| t.p).fold((Vec3::MAX, Vec3::MIN), |r, p| (r.0.min(p), r.1.max(p)));
    if a.x > b.x { return m.many(&[glam::Affine3A::IDENTITY]) }
    let v = |k: &str| Vec3::from(p.get(k).v3().map(|v| v as f32));
    let c = (a + b) / 2. + v("pivot");
    let q = Quat::from_rotation_x(p.f("rotation_x").to_radians()) * Quat::from_rotation_y(p.f("rotation_y").to_radians()) * Quat::from_rotation_z(p.f("rotation_z").to_radians());
    let s = p.f("scale").max(0.) / 100.;
    let x = glam::Affine3A::from_scale_rotation_translation(Vec3::splat(s.max(1e-4)), q, c + v("position")) * glam::Affine3A::from_translation(-c);
    let hide = p.b("hide") || s <= 0.;
    let tris: Vec<_> = m.tris.par_iter().filter(|t| !(hide && t.part == id)).map(|t| if t.part == id { crate::mesh::Tri { p: t.p.map(|p| x.transform_point3(p)), n: t.n.map(|n| x.transform_vector3(n).normalize_or(n)), ..*t } } else { *t }).collect();
    crate::mesh::Posed::new(tris)
}
