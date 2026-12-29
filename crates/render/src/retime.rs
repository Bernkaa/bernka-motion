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
pub struct FlowCache(Mutex<Vec<Pair>>);
impl FlowCache {
    pub fn clear(&self) {
        self.0.lock().unwrap().clear();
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

/// Gambar pada waktu `u` (0..1) di antara `a` dan `b`.
pub fn between(c: &FlowCache, a: &Arc<Buf>, b: &Arc<Buf>, u: f32) -> Buf {
    if (a.w, a.h) != (b.w, b.h) || a.w < 16 || a.h < 16 {
        return if u < 0.5 { (**a).clone() } else { (**b).clone() };
    }
    let fl = c.get(a, b);
    let (f, r) = (&fl.0, &fl.1);
    let (kx, ky) = (a.w as f32 / f.w as f32, a.h as f32 / f.h as f32);
    let mut o = a.like();
    o.map(|x, y, _| {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let (qx, qy) = (px / kx - 0.5, py / ky - 0.5);
        // Cari titik asal di `a` yang pada waktu `u` berada di piksel ini, dan sebaliknya dari `b`.
        let seek = |g: &Flow, t: f32| {
            let mut v = g.sample(qx, qy);
            for _ in 0..3 {
                v = g.sample(qx - v[0] * t, qy - v[1] * t);
            }
            v
        };
        let (va, vb) = (seek(f, u), seek(r, 1. - u));
        let (ax, ay) = (qx - va[0] * u, qy - va[1] * u);
        let (bx, by) = (qx - vb[0] * (1. - u), qy - vb[1] * (1. - u));
        // Bila maju lalu mundur tidak kembali ke asal, titik itu tertutup di frame seberang.
        let miss = |g: &Flow, x: f32, y: f32, v: [f32; 2]| { let w = g.sample(x + v[0], y + v[1]); (v[0] + w[0]).hypot(v[1] + w[1]) };
        let trust = |e: f32| 1. - smooth(0.8, 3., e) * 0.98;
        let (ta, tb) = (trust(miss(r, ax, ay, va)), trust(miss(f, bx, by, vb)));
        let ca = a.sample_clamp((ax + 0.5) * kx, (ay + 0.5) * ky);
        let cb = b.sample_clamp((bx + 0.5) * kx, (by + 0.5) * ky);
        let (wa, wb) = ((1. - u) * ta, u * tb);
        let p: Px = mix(ca, cb, wb / (wa + wb).max(1e-6));
        // Bila kedua arah sama-sama tidak yakin, kembali ke campuran biasa.
        let sure = ta.max(tb);
        if sure > 0.6 { p } else { mix(mix(a.px[y * a.w + x], b.px[y * a.w + x], u), p, lerp(0., 1., sure / 0.6)) }
    });
    o
}
