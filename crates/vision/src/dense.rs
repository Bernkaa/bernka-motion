//! Aliran optik padat: gerak tiap piksel dari gambar `a` ke `b`, dari kasar ke halus.
use crate::img::{Gray, Pyr};
use rayon::prelude::*;

#[derive(Clone, Debug)]
pub struct Flow {
    pub w: usize,
    pub h: usize,
    pub d: Vec<[f32; 2]>,
}
impl Flow {
    #[inline]
    fn at(&self, x: i32, y: i32) -> [f32; 2] {
        self.d[y.clamp(0, self.h as i32 - 1) as usize * self.w + x.clamp(0, self.w as i32 - 1) as usize]
    }
    /// Sampel bilinear; piksel (0,0) berpusat di (0,0).
    pub fn sample(&self, x: f32, y: f32) -> [f32; 2] {
        let (fx, fy) = (x.floor(), y.floor());
        let (u, v, i, j) = (x - fx, y - fy, fx as i32, fy as i32);
        let (a, b, c, d) = (self.at(i, j), self.at(i + 1, j), self.at(i, j + 1), self.at(i + 1, j + 1));
        std::array::from_fn(|k| (a[k] * (1. - u) + b[k] * u) * (1. - v) + (c[k] * (1. - u) + d[k] * u) * v)
    }
    fn median(&self) -> Flow {
        let mut o = self.clone();
        o.d.par_chunks_mut(self.w).enumerate().for_each(|(y, r)| {
            for (x, p) in r.iter_mut().enumerate() {
                for k in 0..2 {
                    let mut v = [0f32; 25];
                    for (n, q) in v.iter_mut().enumerate() {
                        *q = self.at(x as i32 + (n % 5) as i32 - 2, y as i32 + (n / 5) as i32 - 2)[k];
                    }
                    v.select_nth_unstable_by(12, f32::total_cmp);
                    p[k] = v[12];
                }
            }
        });
        o
    }
}

/// Aliran dari `a` ke `b`; kedua piramida harus seukuran.
pub fn flow(a: &Pyr, b: &Pyr) -> Flow {
    let n = a.0.len().min(b.0.len());
    let mut f: Option<Flow> = None;
    for l in (0..n).rev() {
        let (ga, gb) = (&a.0[l], &b.0[l]);
        let (w, h) = (ga.w, ga.h);
        let mut cur = match &f {
            None => Flow { w, h, d: vec![[0.; 2]; w * h] },
            Some(p) => {
                let (sx, sy) = (p.w as f32 / w as f32, p.h as f32 / h as f32);
                let mut c = Flow { w, h, d: vec![[0.; 2]; w * h] };
                c.d.par_chunks_mut(w).enumerate().for_each(|(y, r)| for (x, q) in r.iter_mut().enumerate() {
                    let v = p.sample((x as f32 + 0.5) * sx - 0.5, (y as f32 + 0.5) * sy - 0.5);
                    *q = [v[0] / sx, v[1] / sy];
                });
                c
            }
        };
        for it in 0..if l == 0 { 3 } else { 5 } {
            // Jendela mengecil: awalnya stabil, akhirnya mengikuti tepi.
            let r = if it < 2 { 5 } else { 3 };
            let mk = |g: &(dyn Fn(f32, f32, f32) -> f32 + Sync)| {
                Gray::from_fn(w, h, |x, y| {
                    let v = cur.d[y * w + x];
                    let (xf, yf) = (x as f32, y as f32);
                    let (ia, ax, ay) = ga.grad(xf, yf);
                    let (ib, bx, by) = gb.grad(xf + v[0], yf + v[1]);
                    let (dx, dy, e) = ((ax + bx) / 2., (ay + by) / 2., ia - ib);
                    // Piksel yang sangat meleset (tertutup objek lain) diberi bobot kecil.
                    let k = 1. / (1. + (e / 0.08).powi(2));
                    g(dx, dy, e) * k
                }).boxf(r)
            };
            let (xx, xy, yy, xt, yt) = (mk(&|x, _, _| x * x), mk(&|x, y, _| x * y), mk(&|_, y, _| y * y), mk(&|x, _, e| x * e), mk(&|_, y, e| y * e));
            cur.d.par_iter_mut().enumerate().for_each(|(i, v)| {
                let k = 2e-5;
                let (a, b, c) = (xx.d[i] + k, xy.d[i], yy.d[i] + k);
                let det = a * c - b * b;
                if det > 1e-14 {
                    let (dx, dy) = ((c * xt.d[i] - b * yt.d[i]) / det, (a * yt.d[i] - b * xt.d[i]) / det);
                    v[0] += dx.clamp(-1.5, 1.5);
                    v[1] += dy.clamp(-1.5, 1.5);
                }
            });
            cur = cur.median();
        }
        f = Some(cur);
    }
    f.unwrap_or(Flow { w: 1, h: 1, d: vec![[0.; 2]] })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tex(x: f32, y: f32) -> f32 {
        let f = |a: f32, b: f32, s: f32| ((x * a + s).sin() * (y * b + s * 2.).cos()) * 0.12;
        0.5 + f(0.11, 0.09, 0.) + f(0.31, 0.23, 1.) + f(0.05, 0.37, 2.) + f(0.6, 0.5, 3.)
    }
    #[test]
    fn finds_large_shift_and_moving_square() {
        let (w, h) = (240, 160);
        let a = Gray::from_fn(w, h, |x, y| tex(x as f32, y as f32));
        let b = Gray::from_fn(w, h, |x, y| tex(x as f32 - 14., y as f32 + 6.));
        let f = flow(&Pyr::new(a, 12), &Pyr::new(b, 12));
        let mut e: Vec<f32> = (30..130).flat_map(|y| (40..200).map(move |x| (x, y))).map(|(x, y)| { let v = f.d[y * w + x]; (v[0] - 14.).hypot(v[1] + 6.) }).collect();
        e.sort_by(f32::total_cmp);
        assert!(e[e.len() / 2] < 0.15 && e[e.len() * 9 / 10] < 0.5, "{} {}", e[e.len() / 2], e[e.len() * 9 / 10]);
        // Kotak bergerak di atas latar diam.
        let sq = |s: f32| Gray::from_fn(w, h, move |x, y| { let (x, y) = (x as f32, y as f32); if (80. + s..130. + s).contains(&x) && (50. ..100.).contains(&y) { tex(x * 1.7 - s * 1.7 + 90., y * 1.3) * 0.7 } else { tex(x, y) } });
        let f = flow(&Pyr::new(sq(0.), 12), &Pyr::new(sq(9.), 12));
        assert!((f.d[75 * w + 105][0] - 9.).abs() < 0.6, "{:?}", f.d[75 * w + 105]);
        assert!(f.d[130 * w + 200][0].abs() < 0.2);
    }
}
