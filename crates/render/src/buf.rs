use rayon::prelude::*;

pub type Px = [f32; 4];

/// Buffer RGBA f32 premultiplied. Piksel (i,j) berada di koordinat layer `((i + ox) / scale, (j + oy) / scale)`.
#[derive(Clone, Debug)]
pub struct Buf {
    pub w: usize,
    pub h: usize,
    pub ox: i32,
    pub oy: i32,
    pub scale: f32,
    pub px: Vec<Px>,
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
#[inline]
pub fn mix(a: Px, b: Px, t: f32) -> Px {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t), lerp(a[3], b[3], t)]
}
#[inline]
pub fn mul(a: Px, k: f32) -> Px {
    [a[0] * k, a[1] * k, a[2] * k, a[3] * k]
}
/// `s` di atas `d`, keduanya premultiplied.
#[inline]
pub fn over(s: Px, d: Px) -> Px {
    let k = 1. - s[3];
    [s[0] + d[0] * k, s[1] + d[1] * k, s[2] + d[2] * k, s[3] + d[3] * k]
}
#[inline]
pub fn luma(p: Px) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}
#[inline]
pub fn premul(c: Px, a: f32) -> Px {
    let a = c[3] * a;
    [c[0] * a, c[1] * a, c[2] * a, a]
}
#[inline]
pub fn unmul(p: Px) -> Px {
    if p[3] > 1e-5 { [p[0] / p[3], p[1] / p[3], p[2] / p[3], p[3]] } else { [0.; 4] }
}
#[inline]
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    if (b - a).abs() < 1e-9 {
        return if x < a { 0. } else { 1. };
    }
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Buf {
    pub fn new(w: usize, h: usize, scale: f32) -> Self {
        Buf { w, h, ox: 0, oy: 0, scale, px: vec![[0.; 4]; w * h] }
    }
    pub fn at(w: usize, h: usize, ox: i32, oy: i32, scale: f32) -> Self {
        Buf { w, h, ox, oy, scale, px: vec![[0.; 4]; w * h] }
    }
    pub fn like(&self) -> Self {
        Buf::at(self.w, self.h, self.ox, self.oy, self.scale)
    }
    #[inline]
    pub fn get(&self, x: i32, y: i32) -> Px {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 { [0.; 4] } else { self.px[y as usize * self.w + x as usize] }
    }
    #[inline]
    pub fn clamped(&self, x: i32, y: i32) -> Px {
        if self.px.is_empty() {
            return [0.; 4];
        }
        self.px[y.clamp(0, self.h as i32 - 1) as usize * self.w + x.clamp(0, self.w as i32 - 1) as usize]
    }
    /// Sampel bilinear; (x,y) dalam indeks piksel dengan pusat di +0.5. Di luar buffer = transparan.
    #[inline]
    pub fn sample(&self, x: f32, y: f32) -> Px {
        let (x, y) = (x - 0.5, y - 0.5);
        if !(x > -1. && y > -1. && x < self.w as f32 && y < self.h as f32) {
            return [0.; 4];
        }
        let (fx, fy) = (x.floor(), y.floor());
        let (i, j) = (fx as i32, fy as i32);
        let (u, v) = (x - fx, y - fy);
        mix(mix(self.get(i, j), self.get(i + 1, j), u), mix(self.get(i, j + 1), self.get(i + 1, j + 1), u), v)
    }
    #[inline]
    pub fn sample_clamp(&self, x: f32, y: f32) -> Px {
        self.sample(x.clamp(0.5, (self.w as f32 - 0.5).max(0.5)), y.clamp(0.5, (self.h as f32 - 0.5).max(0.5)))
    }
    /// Proses tiap piksel paralel; (x,y) adalah indeks piksel.
    pub fn map(&mut self, f: impl Fn(usize, usize, Px) -> Px + Sync) {
        let w = self.w.max(1);
        self.px.par_chunks_mut(w).enumerate().for_each(|(y, r)| r.iter_mut().enumerate().for_each(|(x, p)| *p = f(x, y, *p)));
    }
    /// Seperti [`map`](Self::map) pada warna yang sudah di-unpremultiply.
    pub fn map_rgb(&mut self, f: impl Fn([f32; 3]) -> [f32; 3] + Sync) {
        self.map(|_, _, p| {
            if p[3] <= 0. {
                return p;
            }
            let u = unmul(p);
            let c = f([u[0], u[1], u[2]]);
            [c[0].max(0.) * p[3], c[1].max(0.) * p[3], c[2].max(0.) * p[3], p[3]]
        });
    }
    /// Buffer baru yang tiap pikselnya dihitung dari koordinat.
    pub fn gen(&self, f: impl Fn(f32, f32) -> Px + Sync) -> Buf {
        let mut o = self.like();
        o.map(|x, y, _| f(x as f32 + 0.5, y as f32 + 0.5));
        o
    }
    /// Seperti [`gen`](Self::gen) untuk filter yang hanya membaca piksel sejauh `r`: petak yang sekitarnya kosong langsung kosong.
    pub fn gen_near(&self, r: f32, f: impl Fn(f32, f32) -> Px + Sync) -> Buf {
        const Z: usize = 32;
        let (gw, gh) = (self.w.div_ceil(Z), self.h.div_ceil(Z));
        let full: Vec<bool> = (0..gw * gh).into_par_iter().map(|i| { let (x0, y0) = (i % gw * Z, i / gw * Z); (y0..(y0 + Z).min(self.h)).any(|y| self.px[y * self.w + x0..y * self.w + (x0 + Z).min(self.w)].iter().any(|p| *p != [0.; 4])) }).collect();
        // Jumlah kumulatif supaya pertanyaan "ada isi di kotak ini?" murah.
        let mut sum = vec![0u32; (gw + 1) * (gh + 1)];
        for y in 0..gh { for x in 0..gw { sum[(y + 1) * (gw + 1) + x + 1] = sum[y * (gw + 1) + x + 1] + sum[(y + 1) * (gw + 1) + x] - sum[y * (gw + 1) + x] + full[y * gw + x] as u32 } }
        let k = ((r.max(0.) + 2.) / Z as f32).ceil() as usize;
        let need: Vec<bool> = (0..gw * gh).map(|i| {
            let (x, y) = (i % gw, i / gw);
            let (x0, y0, x1, y1) = (x.saturating_sub(k), y.saturating_sub(k), (x + k + 1).min(gw), (y + k + 1).min(gh));
            sum[y1 * (gw + 1) + x1] + sum[y0 * (gw + 1) + x0] != sum[y0 * (gw + 1) + x1] + sum[y1 * (gw + 1) + x0]
        }).collect();
        let mut o = self.like();
        o.map(|x, y, _| if need[y / Z * gw + x / Z] { f(x as f32 + 0.5, y as f32 + 0.5) } else { [0.; 4] });
        o
    }
    /// Koordinat layer → indeks piksel buffer.
    #[inline]
    pub fn to_px(&self, p: [f64; 2]) -> [f32; 2] {
        [p[0] as f32 * self.scale - self.ox as f32, p[1] as f32 * self.scale - self.oy as f32]
    }
    /// Lebarkan kanvas `m` piksel ke segala arah.
    pub fn pad(&self, m: usize) -> Buf {
        if m == 0 {
            return self.clone();
        }
        let mut o = Buf::at(self.w + 2 * m, self.h + 2 * m, self.ox - m as i32, self.oy - m as i32, self.scale);
        for y in 0..self.h {
            let d = (y + m) * o.w + m;
            o.px[d..d + self.w].copy_from_slice(&self.px[y * self.w..(y + 1) * self.w]);
        }
        o
    }
    /// Potong/perluas ke persegi piksel baru dalam ruang layer berskala.
    pub fn window(&self, x: i32, y: i32, w: usize, h: usize) -> Buf {
        let mut o = Buf::at(w, h, x, y, self.scale);
        let (dx, dy) = (x - self.ox, y - self.oy);
        o.map(|i, j, _| self.get(i as i32 + dx, j as i32 + dy));
        o
    }
    /// Isi yang sama pada kanvas berukuran `w`x`h` (tepi dipotong atau diulang).
    pub fn gen_size(&self, w: usize, h: usize) -> Buf {
        let mut o = Buf::new(w, h, self.scale);
        o.map(|x, y, _| self.clamped(x as i32, y as i32));
        o
    }
    pub fn half(&self) -> Buf {
        let (w, h) = (self.w.div_ceil(2), self.h.div_ceil(2));
        let mut o = Buf::new(w, h, self.scale / 2.);
        o.map(|x, y, _| {
            let (x, y) = (x as i32 * 2, y as i32 * 2);
            let mut s = [0f32; 4];
            for q in [self.get(x, y), self.get(x + 1, y), self.get(x, y + 1), self.get(x + 1, y + 1)] {
                for k in 0..4 {
                    s[k] += q[k] * 0.25;
                }
            }
            s
        });
        o
    }
    pub fn from_rgba8(w: usize, h: usize, d: &[u8]) -> Buf {
        let mut b = Buf::new(w, h, 1.);
        let lut: Vec<f32> = (0..256).map(|i| i as f32 / 255.).collect();
        b.px.par_iter_mut().zip(d.par_chunks_exact(4)).for_each(|(o, p)| {
            let a = lut[p[3] as usize];
            *o = [lut[p[0] as usize] * a, lut[p[1] as usize] * a, lut[p[2] as usize] * a, a];
        });
        b
    }
    /// RGBA8 straight alpha.
    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut o = vec![0u8; self.px.len() * 4];
        o.par_chunks_exact_mut(4).zip(self.px.par_iter()).for_each(|(o, p)| {
            let u = unmul(*p);
            for k in 0..4 {
                o[k] = (u[k].clamp(0., 1.) * 255. + 0.5) as u8;
            }
        });
        o
    }
}

/// Blur kotak satu sumbu dengan jari-jari pecahan (jendela geser, O(1) per piksel).
fn box_line(src: &[Px], dst: &mut [Px], r: f32, clampe: bool) {
    let n = src.len() as i32;
    let ri = r.floor() as i32;
    let f = r - ri as f32;
    let inv = 1. / (2. * r + 1.);
    let g = |i: i32| -> Px { if i >= 0 && i < n { src[i as usize] } else if clampe { src[i.clamp(0, n - 1) as usize] } else { [0.; 4] } };
    let mut s = [0f64; 4];
    for i in -ri..=ri {
        let p = g(i);
        for k in 0..4 {
            s[k] += p[k] as f64;
        }
    }
    for i in 0..n {
        let (a, b) = (g(i - ri - 1), g(i + ri + 1));
        for k in 0..4 {
            dst[i as usize][k] = ((s[k] as f32 + (a[k] + b[k]) * f) * inv).max(0.);
        }
        let o = g(i - ri);
        for k in 0..4 {
            s[k] += b[k] as f64 - o[k] as f64;
        }
    }
}
pub fn transpose(b: &Buf) -> Buf {
    let mut o = Buf { w: b.h, h: b.w, ox: b.oy, oy: b.ox, scale: b.scale, px: vec![[0.; 4]; b.px.len()] };
    if b.px.is_empty() {
        return o;
    }
    let (w, h) = (b.w, b.h);
    o.px.par_chunks_mut(h * 16).enumerate().for_each(|(c, rows)| {
        for y in 0..h {
            for (k, row) in rows.chunks_mut(h).enumerate() {
                row[y] = b.px[y * w + c * 16 + k];
            }
        }
    });
    o
}
fn box_h(b: &Buf, r: f32, iter: usize, edge: bool) -> Buf {
    let mut o = b.clone();
    if b.w == 0 {
        return o;
    }
    o.px.par_chunks_mut(b.w).for_each(|row| {
        let mut t = vec![[0.; 4]; row.len()];
        for _ in 0..iter {
            box_line(row, &mut t, r, edge);
            row.copy_from_slice(&t);
        }
    });
    o
}
/// Blur kotak berulang. Ukuran kanvas tetap; panggil [`Buf::pad`] dahulu bila perlu ruang.
pub fn box_blur(b: &Buf, rx: f32, ry: f32, iter: usize, edge: bool) -> Buf {
    let mut o = if rx > 0.01 { box_h(b, rx, iter, edge) } else { b.clone() };
    if ry > 0.01 {
        o = transpose(&box_h(&transpose(&o), ry, iter, edge));
    }
    o
}
/// Gaussian didekati tiga blur kotak.
pub fn gauss(b: &Buf, sx: f32, sy: f32, edge: bool) -> Buf {
    // Radius pecahan yang variansnya tepat sigma²/3 per lintasan.
    let r = |s: f32| {
        let v = s * s / 3.;
        let k = (((1. + 12. * v).sqrt() - 1.) / 2.).floor();
        k + (2. * k + 1.) * (v - k * (k + 1.) / 3.) / (2. * ((k + 1.) * (k + 1.) - v))
    };
    // Blur lebar tidak punya detail halus: kerjakan di resolusi kecil lalu perbesar mulus.
    if sx.min(sy) >= 6. && b.w.min(b.h) >= 32 {
        let k = if sx.min(sy) >= 24. { 8 } else if sx.min(sy) >= 12. { 4 } else { 2 };
        let (sx2, sy2) = (sx * sx, sy * sy);
        // Perkecil dan perbesar ikut mengaburkan sedikit; variansnya dikurangkan.
        let own = (k * k) as f32 / 4. - 1. / 12.;
        let f = |v: f32| ((v - own).max(0.25)).sqrt() / k as f32;
        let sm = shrink(b, k, edge);
        return grow(&box_blur(&sm, r(f(sx2)), r(f(sy2)), 3, edge), k, b);
    }
    box_blur(b, r(sx), r(sy), 3, edge)
}
/// Rata-rata blok k×k; sisa di tepi diisi transparan atau diulang.
fn shrink(b: &Buf, k: usize, edge: bool) -> Buf {
    let (w, h) = (b.w.div_ceil(k), b.h.div_ceil(k));
    let mut o = Buf::new(w, h, b.scale / k as f32);
    let n = 1. / (k * k) as f32;
    o.px.par_chunks_mut(w).enumerate().for_each(|(y, r)| {
        for j in 0..k {
            let j = y * k + j;
            if j >= b.h && !edge {
                break;
            }
            let s = &b.px[j.min(b.h - 1) * b.w..][..b.w];
            for (x, o) in r.iter_mut().enumerate() {
                let a = x * k;
                let z = (a + k).min(b.w);
                let mut t = s[a..z].iter().fold([0f32; 4], |t, q| std::array::from_fn(|c| t[c] + q[c]));
                if edge && z - a < k {
                    let q = mul(s[b.w - 1], (k - (z - a)) as f32);
                    t = std::array::from_fn(|c| t[c] + q[c]);
                }
                for c in 0..4 {
                    o[c] += t[c] * n;
                }
            }
        }
    });
    o
}
fn grow(s: &Buf, k: usize, like: &Buf) -> Buf {
    let mut o = like.like();
    let w = o.w;
    // Bobot kolom sama untuk semua baris.
    let at = |x: usize, n: usize| {
        let u = ((x as f32 + 0.5) / k as f32 - 0.5).clamp(0., n as f32 - 1.);
        let i = (u as usize).min(n.saturating_sub(2));
        (i, u - i as f32)
    };
    let cols: Vec<_> = (0..w).map(|x| at(x, s.w)).collect();
    o.px.par_chunks_mut(w).enumerate().for_each(|(y, r)| {
        let (j, v) = at(y, s.h);
        let (a, b) = (&s.px[j * s.w..][..s.w], &s.px[((j + 1).min(s.h - 1)) * s.w..][..s.w]);
        for (o, &(i, u)) in r.iter_mut().zip(&cols) {
            let i1 = (i + 1).min(s.w - 1);
            *o = mix(mix(a[i], a[i1], u), mix(b[i], b[i1], u), v);
        }
    });
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blur_preserves_energy() {
        let mut b = Buf::new(101, 81, 1.);
        b.px[40 * 101 + 50] = [1.; 4];
        for s in [0.4, 1., 3.7, 8.] {
            let g = gauss(&b, s, s, false);
            let e: f32 = g.px.iter().map(|p| p[3]).sum();
            assert!((e - 1.).abs() < 0.01, "sigma {s}: {e}");
            let var: f32 = g.px.iter().enumerate().map(|(i, p)| p[3] * ((i % 101) as f32 - 50.).powi(2)).sum();
            assert!((var.sqrt() - s).abs() < 0.12 * s + 0.05, "sigma {s} → {}", var.sqrt());
        }
    }
    #[test]
    fn rgba8_roundtrip_and_transpose() {
        let d: Vec<u8> = (0..64u32).flat_map(|i| [(i * 4) as u8, 128, 255 - i as u8, 255]).collect();
        let b = Buf::from_rgba8(16, 4, &d);
        assert_eq!(b.to_rgba8(), d);
        assert_eq!(transpose(&transpose(&b)).px, b.px);
    }
    #[test]
    fn pad_keeps_layer_coordinates() {
        let mut b = Buf::new(4, 4, 1.);
        b.px[5] = [1.; 4];
        let p = b.pad(3);
        let q = p.to_px([1.5, 1.5]);
        assert_eq!(p.sample(q[0], q[1]), [1.; 4]);
    }
}
