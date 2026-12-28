//! Pelacak gerak satu titik: pencocokan pola dengan korelasi silang ternormalisasi.
use crate::buf::{luma, Buf};

pub struct Tracker {
    pat: Vec<f32>,
    r: i32,
    pub search: i32,
}
fn patch(b: &Buf, x: f32, y: f32, r: i32) -> Vec<f32> {
    let mut v = Vec::with_capacity(((2 * r + 1) * (2 * r + 1)) as usize);
    for j in -r..=r {
        for i in -r..=r {
            v.push(luma(b.sample_clamp(x + i as f32, y + j as f32)));
        }
    }
    let m = v.iter().sum::<f32>() / v.len() as f32;
    let n = v.iter().map(|a| (a - m) * (a - m)).sum::<f32>().sqrt().max(1e-6);
    v.iter_mut().for_each(|a| *a = (*a - m) / n);
    v
}
impl Tracker {
    /// `r` = setengah sisi pola, `search` = jangkauan cari per frame (piksel buffer).
    pub fn new(b: &Buf, p: [f32; 2], r: i32, search: i32) -> Self {
        Tracker { pat: patch(b, p[0], p[1], r), r, search }
    }
    fn score(&self, b: &Buf, x: f32, y: f32) -> f32 {
        patch(b, x, y, self.r).iter().zip(&self.pat).map(|(a, b)| a * b).sum()
    }
    /// Posisi baru di sekitar `p` beserta keyakinan (-1..1).
    pub fn step(&mut self, b: &Buf, p: [f32; 2]) -> ([f32; 2], f32) {
        let mut best = (p, -2f32);
        let mut st = (self.search as f32 / 6.).max(1.);
        let mut range = self.search as f32;
        // Kasar ke halus sampai seperdelapan piksel.
        while st >= 0.12 {
            let c = best.0;
            let n = (range / st).ceil() as i32;
            for j in -n..=n {
                for i in -n..=n {
                    let q = [c[0] + i as f32 * st, c[1] + j as f32 * st];
                    let s = self.score(b, q[0], q[1]);
                    if s > best.1 {
                        best = (q, s);
                    }
                }
            }
            range = st * 1.5;
            st /= 2.;
        }
        // Adaptasi perlahan terhadap perubahan rupa, hanya saat yakin.
        if best.1 > 0.85 {
            let n = patch(b, best.0[0], best.0[1], self.r);
            self.pat.iter_mut().zip(n).for_each(|(a, b)| *a = *a * 0.9 + b * 0.1);
        }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bm_core::noise::noise3;
    #[test]
    fn follows_moving_texture() {
        let frame = |dx: f32, dy: f32| Buf::new(200, 160, 1.).gen(|x, y| { let v = 0.5 + 0.5 * noise3((x - dx) / 9., (y - dy) / 9., 0., 3); [v, v, v, 1.] });
        let mut p = [80.5, 70.5];
        let mut tr = Tracker::new(&frame(0., 0.), p, 9, 14);
        for i in 1..=8 {
            let (q, s) = tr.step(&frame(i as f32 * 5.3, i as f32 * -2.7), p);
            assert!(s > 0.9);
            p = q;
        }
        assert!((p[0] - 122.9).abs() < 0.5 && (p[1] - 48.9).abs() < 0.5, "{p:?}");
    }
}
