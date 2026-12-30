//! Frame di antara frame: campuran (Frame Mix) dan gerak antara (Pixel Motion).
use crate::buf::{gauss, lerp, luma, mix, smooth, Buf, Px};
use bm_vision::dense::{flow, Flow};
use bm_vision::img::{Gray, Pyr};
use rayon::prelude::*;
use std::sync::{Arc, Mutex, Weak};

/// Rata-rata berbobot beberapa frame sumber.
pub fn blend(v: &[(Arc<Buf>, f32)]) -> Option<Buf> {
    let mut o = v.first()?.0.like();
    let k: f32 = v.iter().map(|x| x.1).sum();
    for (b, w) in v {
        let w = w / k;
        if (b.w, b.h) == (o.w, o.h) {
            o.px.par_iter_mut().zip(&b.px).for_each(|(o, p)| for i in 0..4 { o[i] += p[i] * w });
        }
    }
    Some(o)
}

type Pair = (Weak<Buf>, Weak<Buf>, u8, Arc<(Flow, Flow)>);
/// Aliran beberapa pasangan frame terakhir; satu pasangan dipakai banyak frame keluaran saat lambat.
#[derive(Default)]
pub struct FlowCache(Mutex<Vec<Pair>>, Mutex<Vec<Split>>, Mutex<Vec<Union>>);
/// Gabungan beberapa matte dalam satu frame.
type Union = (Vec<Weak<Buf>>, Arc<Buf>);
/// Frame dan mattenya, beserta gambar depan dan belakang yang lubangnya sudah diisi.
type Split = (Weak<Buf>, Weak<Buf>, Arc<Buf>, Arc<Buf>);
impl FlowCache {
    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
        self.1.lock().unwrap().clear();
        self.2.lock().unwrap().clear();
    }
    pub(crate) fn get(&self, a: &Arc<Buf>, b: &Arc<Buf>) -> Arc<(Flow, Flow)> {
        self.with(a, b, 0)
    }
    /// `mode`: bit 0 = cepat (resolusi kecil), bit 1 = kontras lokal diratakan dulu untuk gambar gelap.
    pub(crate) fn with(&self, a: &Arc<Buf>, b: &Arc<Buf>, mode: u8) -> Arc<(Flow, Flow)> {
        let same = |w: &Weak<Buf>, x: &Arc<Buf>| w.upgrade().is_some_and(|y| Arc::ptr_eq(&y, x));
        if let Some(p) = self.0.lock().unwrap().iter().find(|p| same(&p.0, a) && same(&p.1, b) && p.2 == mode) {
            return p.3.clone();
        }
        let k = (a.w.max(a.h) as f32 / if mode & 1 > 0 { 360. } else { 720. }).max(1.);
        let (w, h) = (((a.w as f32 / k) as usize).max(16), ((a.h as f32 / k) as usize).max(16));
        let g = |b: &Buf| {
            // Rata-rata kecil supaya pengecilan tidak menimbulkan alias.
            let n = k.ceil() as i32;
            Pyr::new(Gray::from_fn(w, h, |x, y| {
                let mut s = 0.;
                for i in 0..n * n {
                    let (u, v) = (((i % n) as f32 + 0.5) / n as f32, ((i / n) as f32 + 0.5) / n as f32);
                    s += luma(b.clamped(((x as f32 + u) * k) as i32, ((y as f32 + v) * k) as i32));
                }
                (s / (n * n) as f32).max(0.).sqrt()
            }), 10)
        };
        let g = |b: &Buf| { if mode & 2 == 0 { return g(b) } let r = b.w.max(b.h) as f32 / 40.; let mut l = b.clone(); l.map(|_, _, q| { let v = luma(q).max(0.); [v, v * v, 0., 1.] }); let m = gauss(&l, r, r, true); let w = l.w; let mut o = l; o.map(|x, y, q| { let g = m.px[y * w + x]; let sd = (g[1] - g[0] * g[0]).max(0.).sqrt(); let v = ((q[0] - g[0]) / (sd + 0.015) * 0.16 + 0.5).clamp(0., 1.); [v, v, v, 1.] }); g(&o) };
        let (pa, pb) = rayon::join(|| g(a), || g(b));
        let (f, r) = rayon::join(|| flow(&pa, &pb), || flow(&pb, &pa));
        let r = Arc::new((f, r));
        let mut m = self.0.lock().unwrap();
        m.retain(|p| p.0.strong_count() > 0 && p.1.strong_count() > 0);
        if m.len() >= 10 {
            m.remove(0);
        }
        m.push((Arc::downgrade(a), Arc::downgrade(b), mode, r.clone()));
        r
    }
}

/// Titik asal piksel (x, y) di kedua frame dan seberapa bisa dipercaya: (ax, ay, yakin a, bx, by, yakin b).
struct Path2<'a> {
    f: &'a Flow,
    r: &'a Flow,
    k: [f32; 2],
    u: f32,
    /// Gerak menurut titik pemandu, maju dan mundur.
    lead: [Vec<([f32; 2], [f32; 2])>; 2],
}
impl Path2<'_> {
    fn at(&self, x: usize, y: usize) -> [f32; 6] {
        let (u, [kx, ky]) = (self.u, self.k);
        let (qx, qy) = ((x as f32 + 0.5) / kx - 0.5, (y as f32 + 0.5) / ky - 0.5);
        // Cari titik asal di `a` yang pada waktu `u` berada di piksel ini, dan sebaliknya dari `b`.
        let seek = |g: &Flow, t: f32, lead: &[([f32; 2], [f32; 2])]| {
            // Lompatan jauh tidak terjangkau dari sini, jadi titik pemandu dicoba lebih dulu.
            for (_, d) in lead {
                let v = g.sample(qx - d[0] * t, qy - d[1] * t);
                let v = g.sample(qx - v[0] * t, qy - v[1] * t);
                if (v[0] - d[0]).hypot(v[1] - d[1]) < 3. + 0.2 * d[0].hypot(d[1]) && d[0].hypot(d[1]) > 1. { return (v, true) }
            }
            let mut v = g.sample(qx, qy);
            for _ in 0..3 {
                v = g.sample(qx - v[0] * t, qy - v[1] * t);
            }
            (v, false)
        };
        let ((va, la), (vb, lb)) = (seek(self.f, u, &self.lead[0]), seek(self.r, 1. - u, &self.lead[1]));
        let (ax, ay) = (qx - va[0] * u, qy - va[1] * u);
        let (bx, by) = (qx - vb[0] * (1. - u), qy - vb[1] * (1. - u));
        // Bila maju lalu mundur tidak kembali ke asal, titik itu tertutup di frame seberang.
        let miss = |g: &Flow, x: f32, y: f32, v: [f32; 2]| { let w = g.sample(x + v[0], y + v[1]); (v[0] + w[0]).hypot(v[1] + w[1]) };
        let trust = |e: f32| 1. - smooth(0.8, 3., e) * 0.98;
        let (ta, tb) = (trust(miss(self.r, ax, ay, va)), trust(miss(self.f, bx, by, vb)));
        // Hanya satu sisi yang mengikuti titik pemandu: sisi itu yang dipakai.
        let (ta, tb) = match (la, lb) { (true, false) => (ta.max(0.7), 0.01), (false, true) => (0.01, tb.max(0.7)), _ => (ta, tb) };
        [(ax + 0.5) * kx, (ay + 0.5) * ky, ta, (bx + 0.5) * kx, (by + 0.5) * ky, tb]
    }
}
/// Pilihan perkiraan gerak.
#[derive(Default)]
pub struct Opt<'a> {
    pub mode: u8,
    /// Gambar lain yang dipakai untuk membaca gerak.
    pub track: Option<[&'a Arc<Buf>; 2]>,
    /// Pasangan titik pemandu: letak di frame `a` dan `b`, dalam piksel.
    pub guides: Vec<([f32; 2], [f32; 2])>,
    pub reach: f32,
    /// Vektor gerak dari luar pada frame `a` dan `b`: gambar, jangkauan (piksel), arah tegak.
    pub field: Option<([&'a Arc<Buf>; 2], f32, f32)>,
    /// Perpindahan terjauh sebagai pecahan lebar gambar; 0 = tanpa batas.
    pub limit: f32,
    pub forward: bool,
    pub smart: bool,
}
impl Opt<'_> {
    /// Titik pemandu sebagai (letak, gerak) dalam piksel aliran, dari frame `from` ke frame seberangnya.
    fn leads(&self, k: [f32; 2], from: usize) -> Vec<([f32; 2], [f32; 2])> {
        self.guides.iter().map(|q| { let (p, q) = if from == 0 { (q.0, q.1) } else { (q.1, q.0) }; ([p[0] / k[0], p[1] / k[1]], [(q[0] - p[0]) / k[0], (q[1] - p[1]) / k[1]]) }).collect()
    }
    fn flows(&self, c: &FlowCache, a: &Arc<Buf>, b: &Arc<Buf>) -> Arc<(Flow, Flow)> {
        let [ta, tb] = self.track.filter(|t| (t[0].w, t[0].h, t[1].w, t[1].h) == (a.w, a.h, a.w, a.h)).unwrap_or([a, b]);
        let f = match self.field { Some((v, z, up)) => Arc::new((given(v[0], a, z, up, 1.), given(v[1], b, z, up, -1.))), None => c.with(ta, tb, self.mode) };
        if self.guides.is_empty() && self.limit <= 0. { return f }
        let k = [a.w as f32 / f.0.w as f32, a.h as f32 / f.0.h as f32];
        let fix = |g: &Flow, from: usize| {
            let v = self.leads(k, from);
            let r = (self.reach / k[0]).max(1.);
            let w = g.w;
            let (src, dst) = if from == 0 { (ta, tb) } else { (tb, ta) };
            // Beda gambar di sekitar titik bila digeser sejauh `v`: penentu piksel mana yang ikut titik pemandu.
            let cost = |x: f32, y: f32, v: [f32; 2]| {
                let mut s = 0f32;
                for j in -2..=2 { for i in -2..=2 {
                    let (p, q) = ((x + i as f32 + 0.5) * k[0], (y + j as f32 + 0.5) * k[1]);
                    let (c, d) = (src.sample_clamp(p, q), dst.sample_clamp(p + v[0] * k[0], q + v[1] * k[1]));
                    s += (c[0] - d[0]).abs() + (c[1] - d[1]).abs() + (c[2] - d[2]).abs();
                } }
                s / 75.
            };
            let d = g.d.par_iter().enumerate().map(|(i, o)| {
                let (x, y) = ((i % w) as f32, (i / w) as f32);
                let mut q = *o;
                let mut best = f32::MAX;
                for (p, d) in &v {
                    let m = (-((x - p[0]).powi(2) + (y - p[1]).powi(2)) / (2. * r * r)).exp();
                    if m < 0.03 { continue }
                    if best == f32::MAX { best = cost(x, y, q) - 0.004 }
                    // Titik cukup menunjuk kira-kira; pergeseran halusnya dicari di sekitarnya.
                    let mut c = *d;
                    let mut e = cost(x, y, c);
                    for st in [2f32, 1., 0.5] { let o = c; for (i, j) in [(1., 0.), (-1., 0.), (0., 1.), (0., -1.)] { let t = [o[0] + i * st, o[1] + j * st]; let z = cost(x, y, t); if z < e - 0.001 { (e, c) = (z, t) } } }
                    if e < best { (best, q) = (e, c) }
                }
                if self.limit <= 0. { return q }
                let l = q[0].hypot(q[1]);
                let m = self.limit * w as f32;
                if l > m { [q[0] * m / l, q[1] * m / l] } else { q }
            }).collect();
            Flow { w: g.w, h: g.h, d }
        };
        Arc::new((fix(&f.0, 0), fix(&f.1, 1)))
    }
}
/// Aliran dari gambar vektor: merah = ke kanan, hijau = tegak, abu-abu = diam. Mundur memakai gerak yang tiba di `b`.
fn given(m: &Buf, like: &Buf, z: f32, up: f32, sg: f32) -> Flow {
    let k = (like.w.max(like.h) as f32 / 720.).max(1.);
    let (w, h) = (((like.w as f32 / k) as usize).max(16), ((like.h as f32 / k) as usize).max(16));
    let (kx, ky) = (like.w as f32 / w as f32, like.h as f32 / h as f32);
    let d = (0..w * h).into_par_iter().map(|i| {
        let q = m.sample_clamp(((i % w) as f32 + 0.5) * kx + (like.ox - m.ox) as f32, ((i / w) as f32 + 0.5) * ky + (like.oy - m.oy) as f32);
        if q[3] < 0.01 { return [0.; 2] }
        [(q[0] / q[3] - 0.5) * 2. * z / kx * sg, (q[1] / q[3] - 0.5) * 2. * z * up / ky * sg]
    }).collect();
    Flow { w, h, d }
}
/// Pergantian adegan: gerak yang ditemukan tidak menjelaskan bedanya kedua frame.
fn cut(a: &Buf, b: &Buf, f: &Flow, k: [f32; 2]) -> bool {
    let (mut raw, mut fit) = (0f32, 0f32);
    for i in 0..32 * 18 {
        let (x, y) = (((i % 32) as f32 + 0.5) / 32. * a.w as f32, ((i / 32) as f32 + 0.5) / 18. * a.h as f32);
        let v = f.sample(x / k[0], y / k[1]);
        let q = a.sample_clamp(x, y);
        let d = |o: Px| (0..3).map(|c| (q[c] - o[c]).abs()).sum::<f32>() / 3.;
        raw += d(b.sample_clamp(x, y));
        fit += d(b.sample_clamp(x + v[0] * k[0], y + v[1] * k[1]));
    }
    let n = 32. * 18.;
    raw / n > 0.14 && fit / n > 0.09
}
/// Dorong tiap piksel ke tempatnya pada waktu `u`; celah ditambal dari `back`.
fn push(a: &Buf, b: &Buf, fl: &(Flow, Flow), k: [f32; 2], u: f32, back: &Buf, lead: f32) -> Buf {
    let mut acc = vec![[0f32; 5]; a.w * a.h];
    for (src, f, t, w0) in [(a, &fl.0, u, 1. - u), (b, &fl.1, 1. - u, u)] {
        let r = &if t == u { &fl.1 } else { &fl.0 };
        for y in 0..a.h { for x in 0..a.w {
            let (qx, qy) = ((x as f32 + 0.5) / k[0] - 0.5, (y as f32 + 0.5) / k[1] - 0.5);
            let v = f.sample(qx, qy);
            let m = r.sample(qx + v[0], qy + v[1]);
            let tr = 1. - smooth(0.8, 3., (v[0] + m[0]).hypot(v[1] + m[1])) * 0.95;
            let (px, py) = (x as f32 + v[0] * k[0] * t, y as f32 + v[1] * k[1] * t);
            // Vektor dari luar tidak menyebut mana yang di depan; yang bergerak lebih jauh dianggap menutupi yang diam.
            let front = 1. + lead * smooth(1., 12., (v[0] * k[0]).hypot(v[1] * k[1]));
            let (i, j) = (px.floor(), py.floor());
            let (fx, fy) = (px - i, py - j);
            for (dx, dy, w) in [(0, 0, (1. - fx) * (1. - fy)), (1, 0, fx * (1. - fy)), (0, 1, (1. - fx) * fy), (1, 1, fx * fy)] {
                let (i, j) = (i as i32 + dx, j as i32 + dy);
                if i < 0 || j < 0 || i >= a.w as i32 || j >= a.h as i32 { continue }
                let w = w * w0 * tr * front;
                let q = src.px[y * a.w + x];
                let d = &mut acc[j as usize * a.w + i as usize];
                for c in 0..4 { d[c] += q[c] * w }
                d[4] += w;
            }
        } }
    }
    let mut o = back.clone();
    let w = o.w;
    o.map(|x, y, q| { let d = acc[y * w + x]; if d[4] < 1e-4 { return q } mix(q, [d[0] / d[4], d[1] / d[4], d[2] / d[4], d[3] / d[4]], if lead > 0. { smooth(0.002, 0.02, d[4]) } else { smooth(0.05, 0.45, d[4]) }) });
    o
}
/// Gambar pada waktu `u` (0..1) di antara `a` dan `b`.
pub fn between(c: &FlowCache, a: &Arc<Buf>, b: &Arc<Buf>, u: f32) -> Buf {
    guided(c, a, b, u, &Opt::default())
}
pub fn guided(c: &FlowCache, a: &Arc<Buf>, b: &Arc<Buf>, u: f32, op: &Opt) -> Buf {
    let near = || if u < 0.5 { (**a).clone() } else { (**b).clone() };
    if (a.w, a.h) != (b.w, b.h) || a.w < 16 || a.h < 16 { return near() }
    let fl = op.flows(c, a, b);
    let k = [a.w as f32 / fl.0.w as f32, a.h as f32 / fl.0.h as f32];
    if op.smart && cut(a, b, &fl.0, k) { return near() }
    let w = Path2 { f: &fl.0, r: &fl.1, k, u, lead: [op.leads(k, 0), op.leads(k, 1)] };
    let mut o = a.like();
    o.map(|x, y, _| {
        let [ax, ay, ta, bx, by, tb] = w.at(x, y);
        let (ca, cb) = (a.sample_clamp(ax, ay), b.sample_clamp(bx, by));
        let (wa, wb) = ((1. - u) * ta, u * tb);
        let p: Px = mix(ca, cb, wb / (wa + wb).max(1e-6));
        // Bila kedua arah sama-sama tidak yakin, kembali ke campuran biasa.
        let sure = ta.max(tb);
        if sure > 0.6 { p } else { mix(mix(a.px[y * a.w + x], b.px[y * a.w + x], u), p, lerp(0., 1., sure / 0.6)) }
    });
    if op.forward || op.field.is_some() { push(a, b, &fl, k, u, &o, if op.field.is_some() { 60. } else { 0. }) } else { o }
}
/// Tampilan pemeriksaan: arah gerak sebagai warna (rona = arah, jenuh = jauh) atau keyakinan.
pub fn inspect(c: &FlowCache, a: &Arc<Buf>, b: &Arc<Buf>, op: &Opt, trust: bool) -> Buf {
    if (a.w, a.h) != (b.w, b.h) || a.w < 16 || a.h < 16 { return (**a).clone() }
    let fl = op.flows(c, a, b);
    let k = [a.w as f32 / fl.0.w as f32, a.h as f32 / fl.0.h as f32];
    let mut o = a.like();
    o.map(|x, y, _| {
        let (qx, qy) = ((x as f32 + 0.5) / k[0] - 0.5, (y as f32 + 0.5) / k[1] - 0.5);
        let v = fl.0.sample(qx, qy);
        if trust { let w = fl.1.sample(qx + v[0], qy + v[1]); let t = 1. - smooth(0.4, 3., (v[0] + w[0]).hypot(v[1] + w[1])); return [t, t, t, 1.] }
        let h = v[1].atan2(v[0]) / std::f32::consts::TAU;
        let m = (v[0].hypot(v[1]) / fl.0.w as f32 * 25.).powf(0.6).min(1.);
        let c = crate::fx5::wheel_rgb(h.rem_euclid(1.));
        [c[0] * m, c[1] * m, c[2] * m, 1.]
    });
    o
}
/// Isi bagian yang bobotnya nol dari sekelilingnya, halus dari skala besar ke kecil.
fn fill(b: &Buf, m: &(dyn Fn(usize, usize) -> f32 + Sync)) -> Buf {
    let mut c = b.clone();
    c.map(|x, y, q| { let k = m(x, y); [q[0] * k, q[1] * k, q[2] * k, k] });
    let mut v = vec![c];
    while v[v.len() - 1].w.min(v[v.len() - 1].h) > 2 { let h = v[v.len() - 1].half(); v.push(h) }
    let mut o = v.pop().unwrap_or_else(|| b.clone());
    let norm = |q: Px| if q[3] > 1e-4 { [q[0] / q[3], q[1] / q[3], q[2] / q[3], 1.] } else { [0., 0., 0., 1.] };
    o.map(|_, _, q| norm(q));
    while let Some(f) = v.pop() {
        let mut n = f.clone();
        let (kx, ky) = (o.w as f32 / f.w as f32, o.h as f32 / f.h as f32);
        n.map(|x, y, q| { let g = o.sample_clamp((x as f32 + 0.5) * kx, (y as f32 + 0.5) * ky); let k = q[3].min(1.); [q[0] + g[0] * (1. - k), q[1] + g[1] * (1. - k), q[2] + g[2] * (1. - k), 1.] });
        o = n;
    }
    o
}
impl FlowCache {
    fn split(&self, b: &Arc<Buf>, m: &Arc<Buf>) -> (Arc<Buf>, Arc<Buf>) {
        let same = |w: &Weak<Buf>, x: &Arc<Buf>| w.upgrade().is_some_and(|y| Arc::ptr_eq(&y, x));
        if let Some(p) = self.1.lock().unwrap().iter().find(|p| same(&p.0, b) && same(&p.1, m)) {
            return (p.2.clone(), p.3.clone());
        }
        let k = |x: usize, y: usize| m.px[y * m.w + x][3].clamp(0., 1.);
        // Tepi setengah tembus tidak dipakai sisi mana pun supaya warnanya tidak saling bocor.
        let (f, g) = rayon::join(|| Arc::new(fill(b, &|x, y| smooth(0.55, 0.98, k(x, y)))), || Arc::new(fill(b, &|x, y| 1. - smooth(0.02, 0.45, k(x, y)))));
        let mut v = self.1.lock().unwrap();
        v.retain(|p| p.0.strong_count() > 0);
        if v.len() >= 12 { v.remove(0); }
        v.push((Arc::downgrade(b), Arc::downgrade(m), f.clone(), g.clone()));
        (f, g)
    }
}
impl FlowCache {
    /// Nilai terbesar dari beberapa matte.
    fn union(&self, v: &[&Arc<Buf>]) -> Arc<Buf> {
        if v.len() == 1 { return v[0].clone() }
        let same = |k: &Vec<Weak<Buf>>| k.len() == v.len() && k.iter().zip(v).all(|(w, x)| w.upgrade().is_some_and(|y| Arc::ptr_eq(&y, x)));
        if let Some(q) = self.2.lock().unwrap().iter().find(|q| same(&q.0)) { return q.1.clone() }
        let mut o = (**v[0]).clone();
        for m in &v[1..] { let w = o.w; o.map(|x, y, q| { let g = m.px[y * w + x][3]; [0., 0., 0., q[3].max(g)] }) }
        let o = Arc::new(o);
        let mut l = self.2.lock().unwrap();
        if l.len() >= 6 { l.remove(0); }
        l.push((v.iter().map(|m| Arc::downgrade(m)).collect(), o.clone()));
        o
    }
}
/// Seperti `guided`, tetapi tiap benda depan (alpha di `m`, yang pertama paling depan) dan latar dihitung geraknya sendiri-sendiri.
pub fn layered(c: &FlowCache, a: &Arc<Buf>, b: &Arc<Buf>, m: &[[Arc<Buf>; 2]], u: f32, op: &Opt) -> Buf {
    if m.is_empty() || (b.w, b.h) != (a.w, a.h) || m.iter().flatten().any(|x| (x.w, x.h) != (a.w, a.h)) || a.w < 16 || a.h < 16 {
        return guided(c, a, b, u, op);
    }
    let (ma, mb) = (c.union(&m.iter().map(|m| &m[0]).collect::<Vec<_>>()), c.union(&m.iter().map(|m| &m[1]).collect::<Vec<_>>()));
    let ((_, ga), (_, gb)) = (c.split(a, &ma), c.split(b, &mb));
    let plain = Opt { mode: op.mode, limit: op.limit, ..Default::default() };
    let fg = plain.flows(c, &ga, &gb);
    let k = [a.w as f32 / fg.0.w as f32, a.h as f32 / fg.0.h as f32];
    let wg = Path2 { f: &fg.0, r: &fg.1, k, u, lead: Default::default() };
    let mut o = a.like();
    o.map(|x, y, _| {
        // Latar: ambil dari frame yang memperlihatkannya, bukan yang tertutup benda.
        let [ax, ay, ta, bx, by, tb] = wg.at(x, y);
        let (oa, ob) = (1. - ma.sample_clamp(ax, ay)[3], 1. - mb.sample_clamp(bx, by)[3]);
        let (wa, wb) = ((1. - u) * (ta * oa * oa + 1e-4), u * (tb * ob * ob + 1e-4));
        mix(ga.sample_clamp(ax, ay), gb.sample_clamp(bx, by), wb / (wa + wb).max(1e-9))
    });
    for [ma, mb] in m.iter().rev() {
        let ((fa, _), (fb, _)) = (c.split(a, ma), c.split(b, mb));
        let front = Opt { mode: op.mode, limit: op.limit, guides: op.guides.clone(), reach: op.reach, ..Default::default() };
        let ff = front.flows(c, &fa, &fb);
        let wf = Path2 { f: &ff.0, r: &ff.1, k, u, lead: [op.leads(k, 0), op.leads(k, 1)] };
        o.map(|x, y, g| {
            let [ax, ay, ta, bx, by, tb] = wf.at(x, y);
            let (wa, wb) = ((1. - u) * ta, u * tb);
            let t = wb / (wa + wb).max(1e-9);
            let k = lerp(ma.sample_clamp(ax, ay)[3], mb.sample_clamp(bx, by)[3], t).clamp(0., 1.);
            if k <= 0. { return g }
            mix(g, mix(fa.sample_clamp(ax, ay), fb.sample_clamp(bx, by), t), k)
        });
    }
    o
}
