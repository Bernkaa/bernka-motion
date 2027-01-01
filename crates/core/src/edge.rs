//! Variable-Width Mask Feather: lebar feather berbeda di sepanjang tepi mask.
use crate::value::{BPath, BPt};

/// Tepi mask dan titik feather. Titik disimpan sebagai path: p = (letak 0..1 sepanjang mask, lebar; negatif = ke dalam).
pub struct Edge {
    /// (titik, letak)
    pub line: Vec<([f64; 2], f64)>,
    pub pts: Vec<[f64; 2]>,
    /// Arah putar: +1 bila sisi luar ada di kanan arah jalan.
    turn: f64,
}
impl Edge {
    pub fn new(mask: &BPath, feather: &BPath) -> Edge {
        let n = mask.pts.len();
        let k = (240 / n.max(1)).clamp(1, 20);
        let mut line = Vec::with_capacity(n * k + 1);
        for i in 0..n {
            let (a, b) = (&mask.pts[i], &mask.pts[(i + 1) % n]);
            let k = if a.o == [0.; 2] && b.i == [0.; 2] { 1 } else { k };
            for j in 0..k { let t = j as f64 / k as f64; line.push((cubic(a, b, t), (i as f64 + t) / n as f64)) }
        }
        if let Some(f) = line.first().copied() { line.push((f.0, 1.)) }
        let area: f64 = line.windows(2).map(|w| w[0].0[0] * w[1].0[1] - w[1].0[0] * w[0].0[1]).sum();
        let mut pts: Vec<[f64; 2]> = feather.pts.iter().map(|q| [q.p[0].rem_euclid(1.), q.p[1]]).collect();
        pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
        Edge { line, pts, turn: if area >= 0. { 1. } else { -1. } }
    }
    /// Sepotong tepi yang sama, untuk mempercepat pencarian.
    pub fn part(&self, line: Vec<([f64; 2], f64)>) -> Edge {
        Edge { line, pts: vec![], turn: self.turn }
    }
    /// Lebar feather di letak `u`, menyambung mulus antartitik.
    pub fn radius(&self, u: f64) -> f64 {
        let n = self.pts.len();
        if n == 0 { return 0. }
        let i = self.pts.partition_point(|p| p[0] <= u);
        let (a, b) = (self.pts[(i + n - 1) % n], self.pts[i % n]);
        let w = (b[0] - a[0]).rem_euclid(1.);
        if w < 1e-9 { return a[1] }
        let t = ((u - a[0]).rem_euclid(1.) / w).clamp(0., 1.);
        a[1] + (b[1] - a[1]) * t * t * (3. - 2. * t)
    }
    /// Titik di letak `u` dan arah keluarnya.
    pub fn at(&self, u: f64) -> Option<([f64; 2], [f64; 2])> {
        let i = self.line.partition_point(|p| p.1 <= u).clamp(1, self.line.len().checked_sub(1)?.max(1));
        let (a, b) = (self.line.get(i - 1)?, self.line.get(i)?);
        let t = ((u - a.1) / (b.1 - a.1).max(1e-12)).clamp(0., 1.);
        let d = [b.0[0] - a.0[0], b.0[1] - a.0[1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        Some(([a.0[0] + d[0] * t, a.0[1] + d[1] * t], [d[1] / l * self.turn, -d[0] / l * self.turn]))
    }
    /// (jarak, letak) tepi terdekat dari `q`.
    pub fn near(&self, q: [f64; 2]) -> (f64, f64) {
        let mut best = (f64::MAX, 0.);
        for w in self.line.windows(2) {
            let (a, d) = (w[0].0, [w[1].0[0] - w[0].0[0], w[1].0[1] - w[0].0[1]]);
            let t = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-12)).clamp(0., 1.);
            let e = (q[0] - a[0] - d[0] * t).powi(2) + (q[1] - a[1] - d[1] * t).powi(2);
            if e < best.0 { best = (e, w[0].1 + (w[1].1 - w[0].1) * t) }
        }
        (best.0.sqrt(), best.1)
    }
}
fn cubic(a: &BPt, b: &BPt, t: f64) -> [f64; 2] {
    let u = 1. - t;
    std::array::from_fn(|k| u * u * u * a.p[k] + 3. * u * u * t * (a.p[k] + a.o[k]) + 3. * u * t * t * (b.p[k] + b.i[k]) + t * t * t * b.p[k])
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lebar_mengikuti_titiknya() {
        for flip in [false, true] {
            let mut m = BPath::rect(0., 0., 100., 100.);
            if flip { m.pts.reverse() }
            let f = BPath { pts: vec![BPt::corner(0.125, 40.), BPt::corner(0.625, -10.)], closed: false };
            let e = Edge::new(&m, &f);
            assert!((e.radius(0.125) - 40.).abs() < 1e-9 && (e.radius(0.625) + 10.).abs() < 1e-9 && (e.radius(0.375) - 15.).abs() < 1e-9 && (e.radius(0.875) - 15.).abs() < 1e-9);
            let (p, n) = e.at(0.125).unwrap();
            // Arah keluar menjauhi pusat.
            assert!((p[0] + n[0] - 50.).hypot(p[1] + n[1] - 50.) > (p[0] - 50.).hypot(p[1] - 50.));
            assert!((e.near([50., -20.]).0 - 20.).abs() < 1e-9);
        }
    }
}
