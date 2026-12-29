//! Pelacak kamera 3D (structure from motion): jejak titik 2D → pose kamera tiap frame, titik 3D, dan panjang fokus.
//! Sumbu mengikuti komposisi: x ke kanan, y ke bawah, z menjauhi kamera.
use crate::flow::{corners, track};
use crate::img::{Gray, Pyr};
use crate::la::{cholesky, median, Rng};
use glam::{DMat3, DVec2, DVec3};
use rayon::prelude::*;

/// Jejak satu titik mulai frame `start`; koordinat relatif terhadap pusat gambar.
#[derive(Clone, Debug)]
pub struct Trail {
    pub start: usize,
    pub p: Vec<DVec2>,
}
impl Trail {
    fn at(&self, f: usize) -> Option<DVec2> {
        f.checked_sub(self.start).and_then(|i| self.p.get(i)).copied()
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    /// Dunia → kamera: `r * x + t`.
    pub r: DMat3,
    pub t: DVec3,
}
impl Pose {
    pub fn apply(&self, x: DVec3) -> DVec3 {
        self.r * x + self.t
    }
    pub fn center(&self) -> DVec3 {
        -(self.r.transpose() * self.t)
    }
    fn nudge(&self, d: &[f64]) -> Pose {
        let q = exp(DVec3::new(d[0], d[1], d[2]));
        Pose { r: ortho(q * self.r), t: q * self.t + DVec3::new(d[3], d[4], d[5]) }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub trail: usize,
    pub x: DVec3,
    /// Kesalahan proyeksi rata-rata (piksel gambar kerja).
    pub err: f64,
}
#[derive(Clone, Debug)]
pub struct Solution {
    pub focal: f64,
    pub cams: Vec<Pose>,
    pub points: Vec<Point>,
    pub rms: f64,
    /// Kamera hanya berputar di tempat (tripod); kedalaman titik tidak diketahui.
    pub nodal: bool,
}

fn exp(w: DVec3) -> DMat3 {
    let a = w.length();
    if a < 1e-12 { DMat3::from_cols(DVec3::new(1., w.z, -w.y), DVec3::new(-w.z, 1., w.x), DVec3::new(w.y, -w.x, 1.)) } else { DMat3::from_axis_angle(w / a, a) }
}
fn ortho(m: DMat3) -> DMat3 {
    let x = m.x_axis.normalize();
    let y = (m.y_axis - x * x.dot(m.y_axis)).normalize();
    DMat3::from_cols(x, y, x.cross(y))
}

// ---------- Jejak titik ----------
pub struct Tracks {
    prev: Option<Pyr>,
    live: Vec<(usize, [f32; 2], [f32; 2])>,
    pub trails: Vec<Trail>,
    pub n: usize,
    want: usize,
}
impl Tracks {
    pub fn new(want: usize) -> Tracks {
        Tracks { prev: None, live: vec![], trails: vec![], n: 0, want }
    }
    /// Frame berikutnya. Alpha nol pada `mask` (bila ada) tidak ditanami titik.
    pub fn push(&mut self, g: Gray, ok: &(dyn Fn(f32, f32) -> bool + Sync)) {
        let (w, h) = (g.w as f32, g.h as f32);
        let c = [(w - 1.) / 2., (h - 1.) / 2.];
        let f = self.n;
        let cur = Pyr::new(g, 20);
        if let Some(p) = &self.prev {
            let q = track(p, &cur, &self.live.iter().map(|l| (l.1, [l.1[0] + l.2[0], l.1[1] + l.2[1]])).collect::<Vec<_>>(), 9, 0.6);
            let mut keep = vec![];
            for (l, q) in self.live.iter().zip(q) {
                let Some(q) = q else { continue };
                if q[0] < 4. || q[1] < 4. || q[0] > w - 5. || q[1] > h - 5. || !ok(q[0], q[1]) { continue }
                self.trails[l.0].p.push(DVec2::new((q[0] - c[0]) as f64, (q[1] - c[1]) as f64));
                keep.push((l.0, q, [q[0] - l.1[0], q[1] - l.1[1]]));
            }
            self.live = keep;
        }
        if self.live.len() < self.want * 4 / 5 {
            let have: Vec<[f32; 2]> = self.live.iter().map(|l| l.1).collect();
            let d = ((w * h) / self.want as f32).sqrt() * 0.62;
            // Titik baru mewarisi gerak tetangga terdekat sebagai tebakan.
            for p in corners(&cur.0[0], self.want - self.live.len(), d, ok, &have) {
                let v = self.live.iter().min_by(|a, b| (a.1[0] - p[0]).hypot(a.1[1] - p[1]).total_cmp(&(b.1[0] - p[0]).hypot(b.1[1] - p[1]))).map_or([0.; 2], |l| l.2);
                self.trails.push(Trail { start: f, p: vec![DVec2::new((p[0] - c[0]) as f64, (p[1] - c[1]) as f64)] });
                self.live.push((self.trails.len() - 1, p, v));
            }
        }
        self.prev = Some(cur);
        self.n += 1;
    }
}

// ---------- Dua pandangan ----------
/// Rotasi yang paling cocok bila kamera tidak berpindah.
fn rotation_only(m: &[(DVec2, DVec2)], f: f64) -> (DMat3, f64) {
    let mut r = DMat3::IDENTITY;
    let mut scale = 30.;
    let mut err = vec![];
    for _ in 0..12 {
        let (mut a, mut b) = (vec![0.; 9], vec![0.; 3]);
        err.clear();
        for (p, q) in m {
            let x = r * DVec3::new(p.x / f, p.y / f, 1.);
            if x.z < 0.05 { continue }
            let e = DVec2::new(f * x.x / x.z - q.x, f * x.y / x.z - q.y);
            err.push(e.length());
            let w = 1. / (1. + e.length_squared() / (scale * scale));
            let (u, v) = (x.x / x.z, x.y / x.z);
            let j = [[-u * v * f, (1. + u * u) * f, -v * f], [-(1. + v * v) * f, u * v * f, u * f]];
            for (j, e) in j.iter().zip([e.x, e.y]) { for i in 0..3 { b[i] -= w * j[i] * e; for k in 0..3 { a[i * 3 + k] += w * j[i] * j[k] } } }
        }
        (0..3).for_each(|i| a[i * 4] += 1e-9);
        if !cholesky(&mut a, 3, &mut b) { break }
        r = ortho(exp(DVec3::new(b[0], b[1], b[2])) * r);
        scale = (median(&mut err) * 2.).max(1.);
    }
    (r, median(&mut err))
}
fn skew(t: DVec3) -> DMat3 {
    DMat3::from_cols(DVec3::new(0., t.z, -t.y), DVec3::new(-t.z, 0., t.x), DVec3::new(t.y, -t.x, 0.))
}
fn basis(t: DVec3) -> (DVec3, DVec3) {
    let a = if t.x.abs() < 0.6 { DVec3::X } else { DVec3::Y };
    let u = t.cross(a).normalize();
    (u, t.cross(u))
}
/// Perkecil jarak Sampson atas (R, arah t) mulai dari tebakan. Tahan terhadap adegan yang hampir datar.
fn epipolar(m: &[(DVec2, DVec2)], f: f64, mut r: DMat3, mut t: DVec3) -> (DMat3, DVec3, f64) {
    let res = |r: &DMat3, t: &DVec3, p: &DVec2, q: &DVec2| {
        let e = skew(*t) * *r;
        let (x, y) = (DVec3::new(p.x / f, p.y / f, 1.), DVec3::new(q.x / f, q.y / f, 1.));
        let (l, k) = (e * x, e.transpose() * y);
        f * y.dot(l) / (l.x * l.x + l.y * l.y + k.x * k.x + k.y * k.y).sqrt().max(1e-12)
    };
    let mut err: Vec<f64> = vec![];
    for it in 0..14 {
        let (u, v) = basis(t);
        let e0: Vec<f64> = m.iter().map(|(p, q)| res(&r, &t, p, q)).collect();
        err = e0.iter().map(|e| e.abs()).collect();
        let s = (median(&mut err) * 2.5).max(0.6);
        let h = 1e-6;
        let var = |k: usize, h: f64| match k { 0 => (ortho(exp(DVec3::X * h) * r), t), 1 => (ortho(exp(DVec3::Y * h) * r), t), 2 => (ortho(exp(DVec3::Z * h) * r), t), 3 => (r, (t + u * h).normalize()), _ => (r, (t + v * h).normalize()) };
        let vs: Vec<_> = (0..5).map(|k| var(k, h)).collect();
        let (mut a, mut b) = (vec![0.; 25], vec![0.; 5]);
        for ((p, q), e) in m.iter().zip(&e0) {
            let w = 1. / (1. + (e / s).powi(2)).powi(2);
            let j: [f64; 5] = std::array::from_fn(|k| (res(&vs[k].0, &vs[k].1, p, q) - e) / h);
            for i in 0..5 { b[i] -= w * j[i] * e; for k in 0..5 { a[i * 5 + k] += w * j[i] * j[k] } }
        }
        (0..5).for_each(|i| a[i * 6] = a[i * 6] * (1. + if it < 6 { 1e-2 } else { 1e-5 }) + 1e-9);
        if !cholesky(&mut a, 5, &mut b) { break }
        r = ortho(exp(DVec3::new(b[0], b[1], b[2]).clamp_length_max(0.2)) * r);
        let st = (b[3] * u + b[4] * v).clamp_length_max(0.6);
        t = (t + st).normalize();
        if b.iter().map(|v| v * v).sum::<f64>() < 1e-16 { break }
    }
    let c = median(&mut err).max(0.25) * 3.;
    let cost = m.iter().map(|(p, q)| { let e = res(&r, &t, p, q); (e * e / (c * c)).min(1.) * c * c }).sum::<f64>() / m.len() as f64;
    (r, t, cost)
}

/// Titik 3D dari beberapa pengamatan; `None` bila di belakang kamera atau sudutnya terlalu sempit.
fn triangulate(o: &[(Pose, DVec2)], f: f64, min_angle: f64) -> Option<DVec3> {
    let rays: Vec<(DVec3, DVec3)> = o.iter().map(|(c, p)| (c.center(), (c.r.transpose() * DVec3::new(p.x / f, p.y / f, 1.)).normalize())).collect();
    let mut wide = 1f64;
    let d0 = rays[0].1;
    rays.iter().for_each(|r| wide = wide.min(r.1.dot(d0)));
    if wide > min_angle.cos() {
        // Bandingkan juga semua pasangan ujung; sudut terlebar belum tentu dengan pengamatan pertama.
        for a in rays.iter().step_by((rays.len() / 8).max(1)) { for b in rays.iter().step_by((rays.len() / 8).max(1)) { wide = wide.min(a.1.dot(b.1)) } }
        if wide > min_angle.cos() { return None }
    }
    let (mut a, mut b) = (DMat3::ZERO, DVec3::ZERO);
    for (c, d) in &rays {
        let m = DMat3::IDENTITY - DMat3::from_cols(*d * d.x, *d * d.y, *d * d.z);
        a += m;
        b += m * *c;
    }
    let mut x = a.inverse() * b;
    if !x.is_finite() { return None }
    for _ in 0..6 {
        let (mut h, mut g) = (vec![0.; 9], vec![0.; 3]);
        for (c, p) in o {
            let y = c.apply(x);
            if y.z <= 1e-9 { return None }
            let e = DVec2::new(f * y.x / y.z - p.x, f * y.y / y.z - p.y);
            let w = 1. / (1. + e.length_squared() / 4.);
            let k = f / y.z;
            for (r, e) in [(DVec3::new(k, 0., -k * y.x / y.z), e.x), (DVec3::new(0., k, -k * y.y / y.z), e.y)] {
                let j = (c.r.transpose() * r).to_array();
                for i in 0..3 { g[i] -= w * j[i] * e; for q in 0..3 { h[i * 3 + q] += w * j[i] * j[q] } }
            }
        }
        (0..3).for_each(|i| h[i * 4] *= 1. + 1e-9);
        if !cholesky(&mut h, 3, &mut g) { return None }
        x += DVec3::new(g[0], g[1], g[2]);
    }
    (x.is_finite() && o.iter().all(|(c, _)| c.apply(x).z > 1e-9)).then_some(x)
}
fn proj(c: &Pose, x: DVec3, f: f64) -> Option<DVec2> {
    let y = c.apply(x);
    (y.z > 1e-9).then(|| DVec2::new(f * y.x / y.z, f * y.y / y.z))
}

/// Pose satu kamera dari titik 3D yang sudah diketahui.
fn resect(mut c: Pose, o: &[(DVec3, DVec2)], f: f64, fix_t: bool) -> (Pose, f64, usize) {
    let n = if fix_t { 3 } else { 6 };
    let mut lam = 1e-3;
    let mut err: Vec<f64> = o.iter().map(|(x, p)| proj(&c, *x, f).map_or(1e3, |q| (q - *p).length())).collect();
    let mut s = (median(&mut err.clone()) * 2.).clamp(1., 60.);
    let cost = |e: &[f64], s: f64| e.iter().map(|e| (1. + (e / s).powi(2)).ln()).sum::<f64>();
    for _ in 0..25 {
        let (mut a, mut b) = (vec![0.; n * n], vec![0.; n]);
        for (x, p) in o {
            let y = c.apply(*x);
            if y.z <= 1e-9 { continue }
            let (u, v) = (y.x / y.z, y.y / y.z);
            let e = DVec2::new(f * u - p.x, f * v - p.y);
            let w = 1. / (1. + e.length_squared() / (s * s));
            let k = f / y.z;
            let j = [[-u * v * f, (1. + u * u) * f, -v * f, k, 0., -k * u], [-(1. + v * v) * f, u * v * f, u * f, 0., k, -k * v]];
            for (j, e) in j.iter().zip([e.x, e.y]) { for i in 0..n { b[i] -= w * j[i] * e; for q in 0..n { a[i * n + q] += w * j[i] * j[q] } } }
        }
        (0..n).for_each(|i| a[i * n + i] = a[i * n + i] * (1. + lam) + 1e-12);
        if !cholesky(&mut a, n, &mut b) { lam *= 10.; if lam > 1e6 { break } continue }
        b.resize(6, 0.);
        let c2 = c.nudge(&b);
        let e2: Vec<f64> = o.iter().map(|(x, p)| proj(&c2, *x, f).map_or(1e3, |q| (q - *p).length())).collect();
        if cost(&e2, s) < cost(&err, s) {
            let small = b.iter().map(|v| v * v).sum::<f64>() < 1e-20;
            c = c2;
            err = e2;
            lam = (lam * 0.2).max(1e-9);
            s = (median(&mut err.clone()) * 2.).clamp(1., s);
            if small { break }
        } else {
            lam *= 8.;
            if lam > 1e6 { break }
        }
    }
    let good = err.iter().filter(|e| **e < 4.).count();
    (c, median(&mut err), good)
}

// ---------- Bundle adjustment ----------
struct Bundle<'a> {
    trails: &'a [Trail],
    f: f64,
    /// Indeks kamera = nomor frame; `None` = belum terpasang.
    cams: Vec<Option<Pose>>,
    pts: Vec<Option<DVec3>>,
    nodal: bool,
}
impl Bundle<'_> {
    fn obs(&self, p: usize) -> Vec<(usize, DVec2)> {
        let t = &self.trails[p];
        t.p.iter().enumerate().filter(|(i, _)| self.cams[t.start + i].is_some()).map(|(i, q)| (t.start + i, *q)).collect()
    }
    fn err(&self, p: usize, x: DVec3) -> (f64, usize) {
        let o = self.obs(p);
        let s: f64 = o.iter().map(|(c, q)| proj(&self.cams[*c].unwrap(), x, self.f).map_or(1e4, |r| (r - *q).length_squared())).sum();
        ((s / o.len().max(1) as f64).sqrt(), o.len())
    }
    fn errors(&self) -> Vec<f64> {
        (0..self.pts.len()).into_par_iter().filter_map(|i| self.pts[i].map(|x| (i, x))).flat_map_iter(|(i, x)| self.obs(i).into_iter().map(move |(c, q)| proj(&self.cams[c].unwrap(), x, self.f).map_or(50., |r| (r - q).length()))).collect()
    }
    /// Levenberg-Marquardt dengan komplemen Schur atas titik. `free_f` ikut mencari panjang fokus.
    fn adjust(&mut self, iters: usize, free_f: bool) -> f64 {
        let ids: Vec<usize> = (0..self.cams.len()).filter(|i| self.cams[*i].is_some()).collect();
        let slot: Vec<usize> = { let mut s = vec![usize::MAX; self.cams.len()]; ids.iter().enumerate().for_each(|(k, i)| s[*i] = k); s };
        let cd = if self.nodal { 3 } else { 6 };
        let n = ids.len() * cd + 1;
        let g = n - 1;
        let mut e = self.errors();
        if e.is_empty() { return 1e9 }
        let mut s = (median(&mut e) * 3.).clamp(0.5, 20.);
        let cost = |b: &Bundle, s: f64| b.errors().iter().map(|e| (1. + (e / s).powi(2)).ln()).sum::<f64>();
        let mut cur = cost(self, s);
        let mut lam = 1e-4;
        for _ in 0..iters {
            type Part = (Vec<(usize, [f64; 36], [f64; 6], [f64; 6])>, f64, f64, Vec<(usize, usize, [f64; 36])>, Vec<(usize, [f64; 6], [f64; 6])>, f64, f64, usize, DMat3, DVec3, Vec<(usize, [[f64; 3]; 6])>, DVec3);
            let live: Vec<usize> = (0..self.pts.len()).filter(|i| self.pts[*i].is_some()).collect();
            // Tiap titik menyumbang blok kamera, fokus, dan suku Schur-nya sendiri.
            let parts: Vec<Part> = live.par_iter().filter_map(|&i| {
                let x = self.pts[i].unwrap();
                let (mut v, mut bv, mut wf) = (DMat3::ZERO, DVec3::ZERO, DVec3::ZERO);
                let (mut hff, mut bf) = (0., 0.);
                let mut cam = vec![];
                let mut wc: Vec<(usize, [[f64; 3]; 6])> = vec![];
                for (c, p) in self.obs(i) {
                    let cp = self.cams[c].unwrap();
                    let y = cp.apply(x);
                    if y.z <= 1e-9 { continue }
                    let (u, w_) = (y.x / y.z, y.y / y.z);
                    let f = self.f;
                    let e = DVec2::new(f * u - p.x, f * w_ - p.y);
                    let w = 1. / (1. + e.length_squared() / (s * s));
                    let k = f / y.z;
                    let jc = [[-u * w_ * f, (1. + u * u) * f, -w_ * f, k, 0., -k * u], [-(1. + w_ * w_) * f, u * w_ * f, u * f, 0., k, -k * w_]];
                    let rt = cp.r.transpose();
                    let jp = [rt * DVec3::new(k, 0., -k * u), rt * DVec3::new(0., k, -k * w_)];
                    let jf = if free_f { [f * u, f * w_] } else { [0.; 2] };
                    let (mut h, mut b, mut hf, mut wcp) = ([0f64; 36], [0f64; 6], [0f64; 6], [[0f64; 3]; 6]);
                    for (r, er) in [(0, e.x), (1, e.y)] {
                        let q = jp[r].to_array();
                        for a in 0..cd {
                            b[a] -= w * jc[r][a] * er;
                            hf[a] += w * jc[r][a] * jf[r];
                            for z in 0..cd { h[a * 6 + z] += w * jc[r][a] * jc[r][z] }
                            for z in 0..3 { wcp[a][z] += w * jc[r][a] * q[z] }
                        }
                        v += DMat3::from_cols(jp[r] * q[0], jp[r] * q[1], jp[r] * q[2]) * w;
                        bv -= jp[r] * (w * er);
                        wf += jp[r] * (w * jf[r]);
                        hff += w * jf[r] * jf[r];
                        bf -= w * jf[r] * er;
                    }
                    cam.push((slot[c], h, b, hf));
                    wc.push((slot[c], wcp));
                }
                if cam.is_empty() { return None }
                let d = DVec3::new(v.x_axis.x, v.y_axis.y, v.z_axis.z) * lam + DVec3::splat((v.x_axis.x + v.y_axis.y + v.z_axis.z) * if self.nodal { 1e-3 } else { 1e-9 } + 1e-12);
                let vi = (v + DMat3::from_diagonal(d)).inverse();
                if !vi.is_finite() { return None }
                let yb = vi * bv;
                let yf = vi * wf;
                let ys: Vec<(usize, [DVec3; 6])> = wc.iter().map(|(c, w)| (*c, std::array::from_fn(|a| vi * DVec3::from_array(w[a])))).collect();
                let mut sc = Vec::with_capacity(wc.len() * (wc.len() + 1) / 2);
                let mut scf = vec![];
                for (c1, y) in &ys {
                    for (c2, w) in &wc {
                        if c2 > c1 { continue }
                        let mut m = [0f64; 36];
                        for a in 0..cd { for z in 0..cd { m[a * 6 + z] = y[a].dot(DVec3::from_array(w[z])) } }
                        sc.push((*c1, *c2, m));
                    }
                    let k = wc.iter().find(|w| w.0 == *c1).map(|w| w.1).unwrap();
                    scf.push((*c1, std::array::from_fn(|a| DVec3::from_array(k[a]).dot(yf)), std::array::from_fn(|a| DVec3::from_array(k[a]).dot(yb))));
                }
                Some((cam, hff, bf, sc, scf, wf.dot(yf), wf.dot(yb), i, vi, bv, wc, wf))
            }).collect();
            let (mut a, mut b) = (vec![0f64; n * n], vec![0f64; n]);
            for p in &parts {
                for (c, h, bb, hf) in &p.0 {
                    let o = c * cd;
                    for i in 0..cd { b[o + i] += bb[i]; a[g * n + o + i] += hf[i]; for j in 0..cd { a[(o + i) * n + o + j] += h[i * 6 + j] } }
                }
                a[g * n + g] += p.1;
                b[g] += p.2;
            }
            (0..n).for_each(|i| a[i * n + i] = a[i * n + i] * (1. + lam) + 1e-9);
            if !free_f { a[g * n + g] = 1.; b[g] = 0. }
            for p in &parts {
                for (c1, c2, m) in &p.3 { for i in 0..cd { for j in 0..cd { a[(c1 * cd + i) * n + c2 * cd + j] -= m[i * 6 + j] } } }
                if free_f { a[g * n + g] -= p.5; b[g] -= p.6 }
                for (c, k, y) in &p.4 { for i in 0..cd { b[c * cd + i] -= y[i]; if free_f { a[g * n + c * cd + i] -= k[i] } } }
            }
            for i in 0..n { for j in 0..i { a[j * n + i] = a[i * n + j] } }
            // Kamera pertama menjadi acuan; kebebasan lain ditahan redaman.
            for i in 0..cd { for j in 0..n { a[i * n + j] = 0.; a[j * n + i] = 0. } a[i * n + i] = 1.; b[i] = 0.; }
            if !cholesky(&mut a, n, &mut b) { lam *= 10.; if lam > 1e4 { break } continue }
            let mut nb = Bundle { trails: self.trails, f: self.f * b[g].clamp(-0.3, 0.3).exp(), cams: self.cams.clone(), pts: self.pts.clone(), nodal: self.nodal };
            for (k, i) in ids.iter().enumerate() {
                let mut d = b[k * cd..(k + 1) * cd].to_vec();
                d.resize(6, 0.);
                nb.cams[*i] = Some(self.cams[*i].unwrap().nudge(&d));
            }
            for p in &parts {
                let mut r = p.9 - p.11 * b[g];
                for (c, w) in &p.10 { for a in 0..cd { r -= DVec3::from_array(w[a]) * b[c * cd + a] } }
                let mut x = self.pts[p.7].unwrap() + p.8 * r;
                if self.nodal { x = x.normalize() }
                nb.pts[p.7] = Some(x);
            }
            let c2 = cost(&nb, s);
            if c2.is_finite() && c2 < cur {
                let gain = (cur - c2) / cur.max(1e-12);
                (self.f, self.cams, self.pts) = (nb.f, nb.cams, nb.pts);
                lam = (lam * 0.2).max(1e-8);
                let mut e = self.errors();
                s = (median(&mut e) * 3.).clamp(0.5, s);
                cur = cost(self, s);
                if gain < 1e-6 { break }
            } else {
                lam *= 6.;
                if lam > 1e5 { break }
            }
        }
        let mut e = self.errors();
        median(&mut e)
    }
    fn prune(&mut self, lim: f64) {
        let bad: Vec<usize> = (0..self.pts.len()).into_par_iter().filter(|i| self.pts[*i].is_some_and(|x| { let (e, n) = self.err(*i, x); !(e < lim) || n < 2 })).collect();
        bad.into_iter().for_each(|i| self.pts[i] = None);
    }
    fn grow(&mut self, min_angle: f64, lim: f64) {
        let new: Vec<(usize, DVec3)> = (0..self.pts.len()).into_par_iter().filter(|i| self.pts[*i].is_none()).filter_map(|i| {
            let o: Vec<(Pose, DVec2)> = self.obs(i).into_iter().map(|(c, p)| (self.cams[c].unwrap(), p)).collect();
            if o.len() < 2 { return None }
            let x = triangulate(&o, self.f, min_angle)?;
            (self.err(i, x).0 < lim).then_some((i, x))
        }).collect();
        new.into_iter().for_each(|(i, x)| self.pts[i] = Some(x));
    }
    fn seen(&self, f: usize) -> Vec<(DVec3, DVec2)> {
        self.trails.iter().zip(&self.pts).filter_map(|(t, x)| Some(((*x)?, t.at(f)?))).collect()
    }
}
fn pairs(t: &[Trail], a: usize, b: usize) -> Vec<(DVec2, DVec2)> {
    t.iter().filter_map(|t| Some((t.at(a)?, t.at(b)?))).collect()
}

/// Selesaikan gerak kamera. `width` = lebar gambar kerja (untuk menebak panjang fokus).
pub fn solve(all: &[Trail], frames: usize, width: f64, focal: Option<f64>, tick: crate::Tick) -> Result<Solution, String> {
    let trails: Vec<Trail> = all.iter().map(|t| if t.p.len() >= 4 { t.clone() } else { Trail { start: t.start, p: vec![] } }).collect();
    let stop = || Err::<Solution, String>("Dibatalkan".into());
    if frames < 5 { return Err("Klip terlalu pendek. Pelacak kamera butuh minimal 5 frame.".into()) }
    let poor = (0..frames).filter(|f| trails.iter().filter(|t| t.at(*f).is_some()).count() < 12).count();
    if poor > frames / 10 { return Err("Terlalu sedikit detail yang bisa dilacak. Coba bagian klip yang lebih tajam, terang, dan tidak buram.".into()) }
    // Frame kunci: setiap kali gambar bergeser cukup jauh.
    let mut kf = vec![0usize];
    for f in 1..frames {
        let l = kf[kf.len() - 1];
        let mut m: Vec<f64> = pairs(&trails, l, f).iter().map(|(a, b)| (*a - *b).length()).collect();
        if m.len() < 25 || f - l >= 25 || (f - l >= 2 && median(&mut m) > width * 0.018) { kf.push(f) }
    }
    if kf[kf.len() - 1] != frames - 1 { kf.push(frames - 1) }
    while kf.len() > 90 { let last = kf[kf.len() - 1]; kf = kf.iter().step_by(2).copied().collect(); if kf[kf.len() - 1] != last { kf.push(last) } }
    if !tick(1, 10) { return stop() }

    let guess: Vec<f64> = focal.map_or(vec![0.6, 0.8, 1.05, 1.4, 2., 3.], |f| vec![f]).into_iter().map(|k| k * width).collect();
    let min_common = 24usize;
    // Pasangan awal: banyak titik bersama dan paralaks yang tidak bisa dijelaskan oleh putaran saja.
    let mut cand: Vec<(f64, usize, usize)> = vec![];
    for i in 0..kf.len() {
        for j in i + 1..kf.len() {
            let m = pairs(&trails, kf[i], kf[j]);
            if m.len() < min_common { break }
            // Paralaks dinilai dengan fokus yang paling menguntungkan putaran murni.
            let e = guess.iter().step_by(2).map(|f| rotation_only(&m, *f).1).fold(f64::MAX, f64::min);
            cand.push((e * (m.len() as f64 / 100.).min(1.).sqrt(), i, j));
        }
    }
    if cand.is_empty() { return Err("Gerak antarframe terlalu cepat atau buram sehingga titiknya tidak bersambung.".into()) }
    cand.sort_by(|a, b| b.0.total_cmp(&a.0));
    if !tick(2, 10) { return stop() }
    let parallax = cand[0].0;

    // Tripod: seluruh klip cocok dengan putaran saja.
    let nodal = if parallax < 6. { solve_nodal(&trails, frames, &kf, &guess, focal.is_none()) } else { None };
    if parallax < 1.2 || nodal.as_ref().is_some_and(|n| n.rms < 0.6) {
        let still = || "Kamera di klip ini diam, jadi tidak ada gerak yang perlu dilacak. Layer baru bisa langsung ditempel.".to_string();
        let n = nodal.ok_or_else(still)?;
        // Putaran yang tidak sampai dua piksel dianggap diam.
        let turn = n.cams.iter().map(|c| (c.r * DVec3::Z).truncate().length() * n.focal).fold(0., f64::max);
        return if turn < 2. { Err(still()) } else { Ok(n) };
    }

    // Beberapa pasangan awal × fokus × arah geser dicoba, lalu yang paling cocok diteruskan.
    let mut picks: Vec<(usize, usize)> = vec![];
    for (_, i, j) in &cand {
        if picks.iter().all(|p| p.0.abs_diff(*i) + p.1.abs_diff(*j) > 3) { picks.push((*i, *j)) }
        if picks.len() == 4 { break }
    }
    let jobs: Vec<((usize, usize), f64)> = picks.iter().flat_map(|p| guess.iter().map(move |f| (*p, *f))).collect();
    let mut seeds: Vec<(f64, Bundle, usize)> = jobs.par_iter().flat_map_iter(|((i, j), f)| {
        let (a, b) = (kf[*i], kf[*j]);
        let m = pairs(&trails, a, b);
        let sub: Vec<_> = { let mut rng = Rng(77); if m.len() > 220 { (0..220).map(|_| m[rng.below(m.len())]).collect() } else { m.clone() } };
        let r0 = rotation_only(&sub, *f).0;
        let mut sol: Vec<(DMat3, DVec3, f64)> = vec![];
        for k in 0..18 {
            // Arah tersebar merata di setengah bola.
            let z = 1. - (k as f64 + 0.5) / 18.;
            let ph = k as f64 * 2.399_963;
            let q = (1. - z * z).sqrt();
            let s = epipolar(&sub, *f, r0, DVec3::new(q * ph.cos(), q * ph.sin(), z));
            if s.2.is_finite() && sol.iter().all(|o| o.1.dot(s.1).abs() < 0.995 || (o.0 - s.0).to_cols_array().iter().any(|v| v.abs() > 0.02)) { sol.push(s) }
        }
        sol.sort_by(|a, b| a.2.total_cmp(&b.2));
        let mut out = vec![];
        for (r, t, _) in sol.into_iter().take(3) {
            // Tanda t dipilih yang menaruh titik di depan kedua kamera.
            let mk = |t: DVec3| {
                let mut b_ = Bundle { trails: &trails, f: *f, cams: vec![None; frames], pts: vec![None; trails.len()], nodal: false };
                b_.cams[a] = Some(Pose { r: DMat3::IDENTITY, t: DVec3::ZERO });
                b_.cams[b] = Some(Pose { r, t });
                b_.grow(0.3f64.to_radians(), 6.);
                let n = b_.pts.iter().flatten().count();
                (n, b_)
            };
            let (p, q) = (mk(t), mk(-t));
            let (n, mut bu) = if p.0 >= q.0 { p } else { q };
            if n < 15 { continue }
            bu.adjust(8, false);
            // Pasang beberapa frame kunci di antaranya untuk membedakan tebakan yang benar.
            let mid: Vec<usize> = { let s = ((j - i) / 7).max(1); (*i..=*j).step_by(s).map(|k| kf[k]).filter(|k| *k != a && *k != b).collect() };
            for k in mid {
                let near = [a, b].into_iter().chain((0..frames).filter(|x| bu.cams[*x].is_some())).min_by_key(|x| x.abs_diff(k)).unwrap();
                let o = bu.seen(k);
                if o.len() < 12 { continue }
                let (c, _, _) = resect(bu.cams[near].unwrap(), &o, bu.f, false);
                bu.cams[k] = Some(c);
            }
            bu.adjust(12, focal.is_none());
            bu.prune(4.);
            bu.grow(0.5f64.to_radians(), 3.);
            let e = bu.adjust(10, focal.is_none());
            let n = bu.pts.iter().flatten().count();
            let sane = bu.f > 0.3 * width && bu.f < 8. * width;
            if n >= 12 { out.push((e * if sane { 1. } else { 3. } * (m.len() as f64 / n as f64).max(1.).powf(0.7), bu, *i)) }
        }
        out
    }).collect();
    seeds.sort_by(|a, b| a.0.total_cmp(&b.0));
    if !tick(4, 10) { return stop() }

    let mut best: Option<(f64, Bundle)> = None;
    let mut used: Vec<usize> = vec![];
    for (_, bu, i) in seeds {
        if used.len() >= 3 { break }
        used.push(i);
        let mut b = bu;
        if !extend(&mut b, &kf, focal.is_none()) { continue }
        let mut e = b.errors();
        let m = median(&mut e);
        let n = b.pts.iter().flatten().count() as f64;
        let s = m * (1. + 200. / n.max(1.)) * if b.f > 0.3 * width && b.f < 8. * width { 1. } else { 3. };
        let good = m < 0.8;
        if best.as_ref().is_none_or(|x| s < x.0) { best = Some((s, b)) }
        if good { break }
        if !tick(4 + used.len(), 10) { return stop() }
    }
    let Some((_, mut b)) = best else {
        return nodal.filter(|n| n.rms < 2.5).ok_or_else(|| "Gerak kamera tidak bisa dipecahkan. Biasanya karena benda bergerak memenuhi gambar, gambar buram, atau klip memuat pergantian adegan.".into());
    };
    if !tick(7, 10) { return stop() }

    // Frame di antara frame kunci.
    let mut last = b.cams[kf[0]].or_else(|| b.cams.iter().flatten().next().copied()).unwrap();
    for f in 0..frames {
        if let Some(c) = b.cams[f] { last = c; continue }
        let o = b.seen(f);
        if o.len() < 8 { return Err(format!("Titik terlacak habis di sekitar frame {}. Persempit work area ke bagian yang lebih jelas.", f + 1)) }
        let (c, _, _) = resect(last, &o, b.f, false);
        b.cams[f] = Some(c);
        last = c;
    }
    if !tick(8, 10) { return stop() }
    b.prune(3.5);
    b.grow(0.6f64.to_radians(), 2.5);
    // Penyelesaian akhir atas semua frame bila ukurannya wajar; klip panjang memakai pose per frame.
    if frames <= 260 { b.adjust(8, focal.is_none()); } else {
        for f in 0..frames { let o = b.seen(f); if o.len() >= 8 { b.cams[f] = Some(resect(b.cams[f].unwrap(), &o, b.f, false).0) } }
    }
    b.prune(3.);
    if !tick(9, 10) { return stop() }
    finish(b, frames)
}
/// Tambahkan frame kunci satu per satu, dari yang paling banyak melihat titik yang sudah dikenal.
fn extend(b: &mut Bundle, kf: &[usize], free_f: bool) -> bool {
    let mut added = 0;
    loop {
        let todo: Vec<usize> = kf.iter().copied().filter(|k| b.cams[*k].is_none()).collect();
        let Some((k, o)) = todo.into_iter().map(|k| (k, b.seen(k))).max_by_key(|x| x.1.len()) else { break };
        // Frame yang tidak melihat titik mana pun dilaporkan nanti beserta nomornya.
        if o.len() < 8 { break }
        let near = (0..b.cams.len()).filter(|x| b.cams[*x].is_some()).min_by_key(|x| x.abs_diff(k)).unwrap();
        let (c, e, good) = resect(b.cams[near].unwrap(), &o, b.f, false);
            if e > 12. || good < 6 { return false }
        b.cams[k] = Some(c);
        b.grow(1f64.to_radians(), 3.);
        added += 1;
        if added % 4 == 0 {
            b.adjust(if added % 12 == 0 { 10 } else { 4 }, free_f);
            b.prune(4.);
        }
    }
    b.grow(0.7f64.to_radians(), 3.);
    b.adjust(15, free_f);
    b.prune(3.);
    b.grow(0.7f64.to_radians(), 2.5);
    b.adjust(15, free_f);
    true
}
fn solve_nodal(trails: &[Trail], frames: usize, kf: &[usize], guess: &[f64], free_f: bool) -> Option<Solution> {
    let run = |f: f64, iters: usize, all: bool| {
        let mut b = Bundle { trails, f, cams: vec![None; frames], pts: vec![None; trails.len()], nodal: true };
        b.cams[0] = Some(Pose { r: DMat3::IDENTITY, t: DVec3::ZERO });
        let list: Vec<usize> = if all { (0..frames).collect() } else { kf.to_vec() };
        let mut prev = 0;
        for k in list {
            if k > 0 {
                let mut o = b.seen(k);
                if o.len() < 8 { return None }
                o.truncate(400);
                b.cams[k] = Some(resect(b.cams[prev].unwrap(), &o, f, true).0);
            }
            let c = b.cams[k].unwrap();
            for (i, t) in trails.iter().enumerate() {
                if b.pts[i].is_none() { if let Some(p) = t.at(k) { b.pts[i] = Some((c.r.transpose() * DVec3::new(p.x / f, p.y / f, 1.)).normalize()) } }
            }
            prev = k;
        }
        let e = b.adjust(iters, free_f);
        Some((e, b))
    };
    let (_, b) = guess.iter().filter_map(|f| run(*f, 12, false)).min_by(|a, b| a.0.total_cmp(&b.0))?;
    let f = b.f.clamp(guess[0] * 0.5, guess[guess.len() - 1] * 3.);
    let (_, mut b) = run(f, if frames <= 260 { 8 } else { 0 }, true)?;
    b.prune(3.);
    finish(b, frames).ok()
}
fn finish(b: Bundle, frames: usize) -> Result<Solution, String> {
    let mut e = b.errors();
    let rms = (e.iter().map(|e| e * e).sum::<f64>() / e.len().max(1) as f64).sqrt();
    let points: Vec<Point> = (0..b.pts.len()).filter_map(|i| { let x = b.pts[i]?; let (err, n) = b.err(i, x); (n >= 3).then_some(Point { trail: i, x, err }) }).collect();
    if points.len() < 8 || median(&mut e) > 3. { return Err("Hasil pelacakan tidak cukup akurat untuk dipakai. Coba bagian klip yang lebih stabil dan tajam.".into()) }
    let cams: Vec<Pose> = (0..frames).map(|f| b.cams[f].unwrap()).collect();
    // Frame pertama menjadi titik nol dunia.
    let c0 = cams[0];
    let cams = cams.iter().map(|c| { let r = c.r * c0.r.transpose(); Pose { r, t: c.t - r * c0.t } }).collect();
    let points = points.into_iter().map(|p| Point { x: c0.apply(p.x), ..p }).collect();
    Ok(Solution { focal: b.f, cams, points, rms, nodal: b.nodal })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene(nodal: bool, flat: bool, f: f64) -> (Vec<Trail>, Vec<Pose>, usize) {
        let mut rng = Rng(12345);
        let n = 80;
        let cams: Vec<Pose> = (0..n).map(|i| {
            let t = i as f64 / n as f64;
            let r = exp(DVec3::new(0.05 * (t * 5.).sin(), 0.35 * t, 0.03 * t));
            let c = if nodal { DVec3::ZERO } else { DVec3::new(2.4 * t, 0.3 * (t * 6.).sin(), 1.1 * t) };
            Pose { r, t: -(r * c) }
        }).collect();
        let mut tr = vec![];
        for k in 0..420 {
            let z = if flat { 8. } else { 5. + 12. * rng.f() };
            let x = DVec3::new((rng.f() - 0.4) * 1.7 * z, (rng.f() - 0.5) * 1. * z, z);
            let mut cur: Option<Trail> = None;
            let mut noise = |s: f64| DVec2::new(rng.f() + rng.f() - 1., rng.f() + rng.f() - 1.) * s;
            for (i, c) in cams.iter().enumerate() {
                let p = proj(c, x, f).filter(|p| p.x.abs() < 480. && p.y.abs() < 270.);
                match (p, &mut cur) {
                    // Sepersepuluh titik adalah benda yang bergerak sendiri.
                    (Some(p), Some(t)) => t.p.push(p + noise(0.3) + if k % 10 == 0 { DVec2::new(i as f64 * 0.9, 0.) } else { DVec2::ZERO }),
                    (Some(p), None) => cur = Some(Trail { start: i, p: vec![p + noise(0.3)] }),
                    (None, Some(_)) => tr.push(cur.take().unwrap()),
                    _ => {}
                }
            }
            tr.extend(cur);
        }
        (tr, cams, n)
    }
    /// Kesalahan lintasan relatif terhadap panjangnya, setelah skala disamakan.
    fn path_error(s: &[Pose], w: &[Pose]) -> f64 {
        let (a, b): (Vec<DVec3>, Vec<DVec3>) = (s.iter().map(|c| c.center()).collect(), w.iter().map(|c| w[0].r * (c.center() - w[0].center())).collect());
        let k = a.iter().zip(&b).map(|(a, b)| a.dot(*b)).sum::<f64>() / a.iter().map(|a| a.length_squared()).sum::<f64>();
        let e = (a.iter().zip(&b).map(|(a, b)| (*a * k - *b).length_squared()).sum::<f64>() / a.len() as f64).sqrt();
        e / b.windows(2).map(|w| (w[1] - w[0]).length()).sum::<f64>()
    }
    #[test]
    fn recovers_path_and_focal() {
        for (flat, tol) in [(false, 0.01), (true, 0.03)] {
            let (t, w, n) = scene(false, flat, 900.);
            let s = solve(&t, n, 960., None, &|_, _| true).unwrap();
            let e = path_error(&s.cams, &w);
            assert!(!s.nodal && e < tol && (s.focal / 900. - 1.).abs() < 0.08, "datar {flat}: lintasan {e:.4}, fokus {:.0}, rms {:.2}", s.focal, s.rms);
        }
    }
    #[test]
    fn detects_tripod() {
        let (t, w, n) = scene(true, false, 1100.);
        let s = solve(&t, n, 960., None, &|_, _| true).unwrap();
        assert!(s.nodal && (s.focal / 1100. - 1.).abs() < 0.05, "fokus {:.0} nodal {}", s.focal, s.nodal);
        let d = (s.cams[n - 1].r * w[0].r * w[n - 1].r.transpose()).to_cols_array();
        assert!((d[0] - 1.).abs() < 1e-3 && (d[4] - 1.).abs() < 1e-3);
    }
}
