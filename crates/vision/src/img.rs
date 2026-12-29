use rayon::prelude::*;

#[derive(Clone, Debug, Default)]
pub struct Gray {
    pub w: usize,
    pub h: usize,
    pub d: Vec<f32>,
}
impl Gray {
    pub fn new(w: usize, h: usize) -> Self {
        Gray { w, h, d: vec![0.; w * h] }
    }
    pub fn from_fn(w: usize, h: usize, f: impl Fn(usize, usize) -> f32 + Sync) -> Self {
        let mut g = Gray::new(w, h);
        g.d.par_chunks_mut(w.max(1)).enumerate().for_each(|(y, r)| r.iter_mut().enumerate().for_each(|(x, v)| *v = f(x, y)));
        g
    }
    #[inline]
    pub fn at(&self, x: i32, y: i32) -> f32 {
        self.d[y.clamp(0, self.h as i32 - 1) as usize * self.w + x.clamp(0, self.w as i32 - 1) as usize]
    }
    /// Sampel bilinear; piksel (0,0) berpusat di koordinat (0,0).
    #[inline]
    pub fn sample(&self, x: f32, y: f32) -> f32 {
        let (fx, fy) = (x.floor(), y.floor());
        let (a, b) = (x - fx, y - fy);
        let (i, j) = (fx as i32, fy as i32);
        if i >= 0 && j >= 0 && i + 1 < self.w as i32 && j + 1 < self.h as i32 {
            let k = j as usize * self.w + i as usize;
            let d = &self.d;
            return (d[k] * (1. - a) + d[k + 1] * a) * (1. - b) + (d[k + self.w] * (1. - a) + d[k + self.w + 1] * a) * b;
        }
        (self.at(i, j) * (1. - a) + self.at(i + 1, j) * a) * (1. - b) + (self.at(i, j + 1) * (1. - a) + self.at(i + 1, j + 1) * a) * b
    }
    /// Nilai dan gradien sekaligus.
    #[inline]
    pub fn grad(&self, x: f32, y: f32) -> (f32, f32, f32) {
        (self.sample(x, y), (self.sample(x + 0.5, y) - self.sample(x - 0.5, y)), (self.sample(x, y + 0.5) - self.sample(x, y - 0.5)))
    }
    pub fn blur3(&self) -> Gray {
        // Binomial 1-2-1 dua arah.
        let t = Gray::from_fn(self.w, self.h, |x, y| { let (x, y) = (x as i32, y as i32); (self.at(x - 1, y) + 2. * self.at(x, y) + self.at(x + 1, y)) / 4. });
        Gray::from_fn(self.w, self.h, |x, y| { let (x, y) = (x as i32, y as i32); (t.at(x, y - 1) + 2. * t.at(x, y) + t.at(x, y + 1)) / 4. })
    }
    /// Setengah ukuran; pusat piksel baru x terletak di 2x + 0.5.
    pub fn half(&self) -> Gray {
        let b = self.blur3();
        Gray::from_fn((self.w / 2).max(1), (self.h / 2).max(1), |x, y| {
            let (x, y) = (2 * x as i32, 2 * y as i32);
            (b.at(x, y) + b.at(x + 1, y) + b.at(x, y + 1) + b.at(x + 1, y + 1)) / 4.
        })
    }
    /// Rata-rata kotak (2r+1)², tepi dinormalisasi.
    pub fn boxf(&self, r: usize) -> Gray {
        let (w, h) = (self.w, self.h);
        let pass = |s: &Gray| {
            // Hasil ditransposisi sehingga dua kali panggilan kembali ke susunan semula.
            let (w, h) = (s.w, s.h);
            let mut o = Gray::new(h, w);
            let rows: Vec<Vec<f32>> = (0..h).into_par_iter().map(|y| {
                let r_ = &s.d[y * w..(y + 1) * w];
                let mut acc: f64 = r_[..(r + 1).min(w)].iter().map(|v| *v as f64).sum();
                (0..w).map(|x| {
                    let (a, b) = (x.saturating_sub(r), (x + r + 1).min(w));
                    let v = acc / (b - a) as f64;
                    if x + r + 1 < w { acc += r_[x + r + 1] as f64 }
                    if x >= r { acc -= r_[x - r] as f64 }
                    v as f32
                }).collect()
            }).collect();
            o.d.par_chunks_mut(h).enumerate().for_each(|(x, c)| c.iter_mut().zip(&rows).for_each(|(o, r)| *o = r[x]));
            o
        };
        let o = pass(&pass(self));
        debug_assert_eq!((o.w, o.h), (w, h));
        o
    }
}

/// Piramida gambar, level 0 = resolusi penuh.
#[derive(Clone, Debug)]
pub struct Pyr(pub Vec<Gray>);
impl Pyr {
    pub fn new(g: Gray, min: usize) -> Pyr {
        let mut v = vec![g];
        while v.len() < 6 && v[v.len() - 1].w.min(v[v.len() - 1].h) >= min * 2 {
            v.push(v[v.len() - 1].half());
        }
        Pyr(v)
    }
    pub fn w(&self) -> usize {
        self.0[0].w
    }
    pub fn h(&self) -> usize {
        self.0[0].h
    }
}
/// Koordinat level 0 → level `l`.
#[inline]
pub fn down(x: f32, l: usize) -> f32 {
    let k = (1u32 << l) as f32;
    (x + 0.5) / k - 0.5
}

#[derive(Clone, Debug, Default)]
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub d: Vec<[f32; 3]>,
}
impl Rgb {
    pub fn gray(&self) -> Gray {
        Gray { w: self.w, h: self.h, d: self.d.iter().map(|c| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]).collect() }
    }
    #[inline]
    pub fn at(&self, x: i32, y: i32) -> [f32; 3] {
        self.d[y.clamp(0, self.h as i32 - 1) as usize * self.w + x.clamp(0, self.w as i32 - 1) as usize]
    }
    /// Perkecil dengan rata-rata luas ke ukuran tepat.
    pub fn resize(&self, w: usize, h: usize) -> Rgb {
        if (w, h) == (self.w, self.h) { return self.clone() }
        let (kx, ky) = (self.w as f32 / w as f32, self.h as f32 / h as f32);
        let mut o = Rgb { w, h, d: vec![[0.; 3]; w * h] };
        o.d.par_chunks_mut(w).enumerate().for_each(|(y, r)| {
            let (y0, y1) = (y as f32 * ky, (y + 1) as f32 * ky);
            for (x, p) in r.iter_mut().enumerate() {
                let (x0, x1) = (x as f32 * kx, (x + 1) as f32 * kx);
                let (mut s, mut n) = ([0f32; 3], 0.);
                for j in y0 as usize..(y1.ceil() as usize).min(self.h) {
                    let a = (y1.min(j as f32 + 1.) - y0.max(j as f32)).max(0.);
                    for i in x0 as usize..(x1.ceil() as usize).min(self.w) {
                        let b = a * (x1.min(i as f32 + 1.) - x0.max(i as f32)).max(0.);
                        let c = self.d[j * self.w + i];
                        (0..3).for_each(|k| s[k] += c[k] * b);
                        n += b;
                    }
                }
                *p = s.map(|v| v / n.max(1e-9));
            }
        });
        o
    }
}
