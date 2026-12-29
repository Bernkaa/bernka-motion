//! Frame di antara frame: campuran (Frame Mix) dan gerak antara (Pixel Motion).
use crate::buf::{lerp, luma, mix, smooth, Buf, Px};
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

type Pair = (Weak<Buf>, Weak<Buf>, Arc<(Flow, Flow)>);
/// Aliran beberapa pasangan frame terakhir; satu pasangan dipakai banyak frame keluaran saat lambat.
#[derive(Default)]
pub struct FlowCache(Mutex<Vec<Pair>>, Mutex<Vec<Split>>);
/// Frame dan mattenya, beserta gambar depan dan belakang yang lubangnya sudah diisi.
type Split = (Weak<Buf>, Weak<Buf>, Arc<Buf>, Arc<Buf>);
impl FlowCache {
    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
        self.1.lock().unwrap().clear();
    }
    pub(crate) fn get(&self, a: &Arc<Buf>, b: &Arc<Buf>) -> Arc<(Flow, Flow)> {
        let same = |w: &Weak<Buf>, x: &Arc<Buf>| w.upgrade().is_some_and(|y| Arc::ptr_eq(&y, x));
        if let Some(p) = self.0.lock().unwrap().iter().find(|p| same(&p.0, a) && same(&p.1, b)) {
            return p.2.clone();
        }
        let k = (a.w.max(a.h) as f32 / 720.).max(1.);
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
        let (pa, pb) = rayon::join(|| g(a), || g(b));
        let (f, r) = rayon::join(|| flow(&pa, &pb), || flow(&pb, &pa));
        let r = Arc::new((f, r));
        let mut m = self.0.lock().unwrap();
        m.retain(|p| p.0.strong_count() > 0 && p.1.strong_count() > 0);
        if m.len() >= 6 {
            m.remove(0);
        }
        m.push((Arc::downgrade(a), Arc::downgrade(b), r.clone()));
        r
    }
}

/// Titik asal piksel (x, y) di kedua frame dan seberapa bisa dipercaya: (ax, ay, yakin a, bx, by, yakin b).
struct Path2<'a> {
    f: &'a Flow,
    r: &'a Flow,
    k: [f32; 2],
    u: f32,
}
impl Path2<'_> {
    fn at(&self, x: usize, y: usize) -> [f32; 6] {
        let (u, [kx, ky]) = (self.u, self.k);
        let (qx, qy) = ((x as f32 + 0.5) / kx - 0.5, (y as f32 + 0.5) / ky - 0.5);
        // Cari titik asal di `a` yang pada waktu `u` berada di piksel ini, dan sebaliknya dari `b`.
        let seek = |g: &Flow, t: f32| {
            let mut v = g.sample(qx, qy);
            for _ in 0..3 {
                v = g.sample(qx - v[0] * t, qy - v[1] * t);
            }
            v
        };
        let (va, vb) = (seek(self.f, u), seek(self.r, 1. - u));
        let (ax, ay) = (qx - va[0] * u, qy - va[1] * u);
        let (bx, by) = (qx - vb[0] * (1. - u), qy - vb[1] * (1. - u));
        // Bila maju lalu mundur tidak kembali ke asal, titik itu tertutup di frame seberang.
        let miss = |g: &Flow, x: f32, y: f32, v: [f32; 2]| { let w = g.sample(x + v[0], y + v[1]); (v[0] + w[0]).hypot(v[1] + w[1]) };
        let trust = |e: f32| 1. - smooth(0.8, 3., e) * 0.98;
        [(ax + 0.5) * kx, (ay + 0.5) * ky, trust(miss(self.r, ax, ay, va)), (bx + 0.5) * kx, (by + 0.5) * ky, trust(miss(self.f, bx, by, vb))]
    }
}
/// Gambar pada waktu `u` (0..1) di antara `a` dan `b`.
pub fn between(c: &FlowCache, a: &Arc<Buf>, b: &Arc<Buf>, u: f32) -> Buf {
    if (a.w, a.h) != (b.w, b.h) || a.w < 16 || a.h < 16 {
        return if u < 0.5 { (**a).clone() } else { (**b).clone() };
    }
    let fl = c.get(a, b);
    let w = Path2 { f: &fl.0, r: &fl.1, k: [a.w as f32 / fl.0.w as f32, a.h as f32 / fl.0.h as f32], u };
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
        if v.len() >= 4 { v.remove(0); }
        v.push((Arc::downgrade(b), Arc::downgrade(m), f.clone(), g.clone()));
        (f, g)
    }
}
/// Seperti `between`, tetapi benda depan (alpha `ma`, `mb`) dan latar dihitung geraknya sendiri-sendiri.
pub fn layered(c: &FlowCache, a: [&Arc<Buf>; 2], b: [&Arc<Buf>; 2], u: f32) -> Buf {
    let ([a, ma], [b, mb]) = (a, b);
    if [b, ma, mb].iter().any(|x| (x.w, x.h) != (a.w, a.h)) || a.w < 16 || a.h < 16 {
        return between(c, a, b, u);
    }
    let ((fa, ga), (fb, gb)) = (c.split(a, ma), c.split(b, mb));
    let (ff, fg) = (c.get(&fa, &fb), c.get(&ga, &gb));
    let k = [a.w as f32 / ff.0.w as f32, a.h as f32 / ff.0.h as f32];
    let (wf, wg) = (Path2 { f: &ff.0, r: &ff.1, k, u }, Path2 { f: &fg.0, r: &fg.1, k, u });
    let mut o = a.like();
    o.map(|x, y, _| {
        // Latar: ambil dari frame yang memperlihatkannya, bukan yang tertutup benda.
        let [ax, ay, ta, bx, by, tb] = wg.at(x, y);
        let (oa, ob) = (1. - ma.sample_clamp(ax, ay)[3], 1. - mb.sample_clamp(bx, by)[3]);
        let (wa, wb) = ((1. - u) * (ta * oa * oa + 1e-4), u * (tb * ob * ob + 1e-4));
        let g = mix(ga.sample_clamp(ax, ay), gb.sample_clamp(bx, by), wb / (wa + wb).max(1e-9));
        let [ax, ay, ta, bx, by, tb] = wf.at(x, y);
        let (wa, wb) = ((1. - u) * ta, u * tb);
        let t = wb / (wa + wb).max(1e-9);
        let k = lerp(ma.sample_clamp(ax, ay)[3], mb.sample_clamp(bx, by)[3], t).clamp(0., 1.);
        if k <= 0. { return g }
        mix(g, mix(fa.sample_clamp(ax, ay), fb.sample_clamp(bx, by), t), k)
    });
    o
}
