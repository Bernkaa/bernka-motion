//! Aljabar linear padat secukupnya.

/// Selesaikan A x = b untuk A simetris definit positif (n×n, baris demi baris). Hasil menimpa `b`.
pub fn cholesky(a: &mut [f64], n: usize, b: &mut [f64]) -> bool {
    for j in 0..n {
        let (top, bot) = a.split_at_mut((j + 1) * n);
        let rj = &mut top[j * n..];
        let d = rj[j] - rj[..j].iter().map(|v| v * v).sum::<f64>();
        if d <= 1e-14 * rj[j].abs().max(1e-300) || !d.is_finite() {
            return false;
        }
        let d = d.sqrt();
        rj[j] = d;
        let rj = &rj[..j];
        let f = |ri: &mut [f64]| ri[j] = (ri[j] - ri[..j].iter().zip(rj).map(|(a, b)| a * b).sum::<f64>()) / d;
        // Matriks besar dibagi ke beberapa thread.
        if (n - j) * j > 60_000 {
            use rayon::prelude::*;
            bot.par_chunks_mut(n).with_min_len(16).for_each(f);
        } else {
            bot.chunks_mut(n).for_each(f);
        }
    }
    for i in 0..n {
        let s: f64 = (0..i).map(|k| a[i * n + k] * b[k]).sum();
        b[i] = (b[i] - s) / a[i * n + i];
    }
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|k| a[k * n + i] * b[k]).sum();
        b[i] = (b[i] - s) / a[i * n + i];
    }
    b.iter().all(|v| v.is_finite())
}

/// Nilai dan vektor eigen matriks simetris kecil (Jacobi). Vektor ke-k = kolom k, urut dari nilai terkecil.
pub fn eig<const N: usize>(mut a: [[f64; N]; N]) -> ([f64; N], [[f64; N]; N]) {
    let mut v = [[0.; N]; N];
    (0..N).for_each(|i| v[i][i] = 1.);
    for _ in 0..60 {
        let off: f64 = (0..N).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        let tr: f64 = (0..N).map(|i| a[i][i] * a[i][i]).sum();
        if off <= 1e-30 * tr {
            break;
        }
        for p in 0..N {
            for q in p + 1..N {
                if a[p][q].abs() < 1e-300 {
                    continue;
                }
                let th = (a[q][q] - a[p][p]) / (2. * a[p][q]);
                let t = th.signum() / (th.abs() + (th * th + 1.).sqrt());
                let t = if th == 0. { 1. } else { t };
                let c = 1. / (t * t + 1.).sqrt();
                let s = t * c;
                for k in 0..N {
                    let (x, y) = (a[k][p], a[k][q]);
                    a[k][p] = c * x - s * y;
                    a[k][q] = s * x + c * y;
                }
                for k in 0..N {
                    let (x, y) = (a[p][k], a[q][k]);
                    a[p][k] = c * x - s * y;
                    a[q][k] = s * x + c * y;
                }
                for r in v.iter_mut() {
                    let (x, y) = (r[p], r[q]);
                    r[p] = c * x - s * y;
                    r[q] = s * x + c * y;
                }
            }
        }
    }
    let mut ix: Vec<usize> = (0..N).collect();
    ix.sort_by(|i, j| a[*i][*i].total_cmp(&a[*j][*j]));
    (std::array::from_fn(|k| a[ix[k]][ix[k]]), std::array::from_fn(|i| std::array::from_fn(|k| v[i][ix[k]])))
}

/// Bilangan acak deterministik (xorshift) supaya hasil selalu sama.
pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() >> 11) as usize % n.max(1)
    }
    pub fn f(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}
pub fn median(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return 0.;
    }
    let k = v.len() / 2;
    *v.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn solves_and_decomposes() {
        let mut a = vec![4., 1., 0.5, 1., 3., 0.2, 0.5, 0.2, 2.];
        let mut b = vec![7.5, 7.6, 6.9];
        assert!(cholesky(&mut a, 3, &mut b));
        for (x, y) in b.iter().zip([1., 2., 3.]) { assert!((x - y).abs() < 1e-9, "{b:?}") }
        let m = [[2., 1., 0.], [1., 2., 0.], [0., 0., 5.]];
        let (e, v) = eig(m);
        assert!((e[0] - 1.).abs() < 1e-9 && (e[2] - 5.).abs() < 1e-9);
        assert!((v[0][0] + v[1][0]).abs() < 1e-9);
    }
}
