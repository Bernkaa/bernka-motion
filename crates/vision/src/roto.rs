//! Seleksi objek dari coretan, lalu penerusannya ke frame berikutnya.
//! Tiap frame: gerak objek memindahkan seleksi, warna lokal di sekitar tepi menilai ulang piksel, dan potongan graf memilih tepi terbaik.
use crate::flow::{corners, lk};
use crate::img::{Gray, Pyr, Rgb};
use crate::la::{eig, median, Rng};
use crate::mincut::Graph;
use crate::planar::{ap, robust, Motion};
use glam::DVec2;
use rayon::prelude::*;

/// Sisi terpanjang gambar kerja.
pub const WORK: usize = 640;

#[derive(Clone, Debug, PartialEq)]
pub struct Mask {
    pub w: usize,
    pub h: usize,
    pub d: Vec<bool>,
}
impl Mask {
    pub fn new(w: usize, h: usize) -> Mask {
        Mask { w, h, d: vec![false; w * h] }
    }
    pub fn count(&self) -> usize {
        self.d.iter().filter(|v| **v).count()
    }
    /// Panjang deret bergantian (dimulai dari kosong), lima bit per huruf.
    pub fn encode(&self) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        let (mut v, mut n) = (false, 0usize);
        let mut put = |mut n: usize| loop {
            let k = n & 31;
            n >>= 5;
            s.push(A[k | if n > 0 { 32 } else { 0 }] as char);
            if n == 0 { break }
        };
        for b in &self.d {
            if *b == v { n += 1 } else { put(n); v = *b; n = 1 }
        }
        put(n);
        s
    }
    pub fn decode(w: usize, h: usize, s: &str) -> Mask {
        let mut d = Vec::with_capacity(w * h);
        let (mut v, mut n, mut sh) = (false, 0usize, 0);
        for c in s.bytes() {
            let k = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, _ => 63 } as usize;
            n |= (k & 31) << sh;
            sh += 5;
            if k & 32 == 0 || sh > 40 {
                let room = (w * h).saturating_sub(d.len());
                d.extend(std::iter::repeat_n(v, n.min(room)));
                (v, n, sh) = (!v, 0, 0);
            }
        }
        d.resize(w * h, false);
        Mask { w, h, d }
    }
    /// Jarak bertanda ke tepi: positif di dalam.
    pub fn distance(&self) -> Vec<f32> {
        let (a, b) = rayon::join(|| edt(self.w, self.h, |i| !self.d[i]), || edt(self.w, self.h, |i| self.d[i]));
        a.iter().zip(&b).map(|(a, b)| if *a > 0. { a - 0.5 } else { 0.5 - b }).collect()
    }
    /// Garis tepi sebagai potongan-potongan pendek (piksel gambar kerja).
    pub fn outline(&self) -> Vec<[[f32; 2]; 2]> {
        let g = |x: i32, y: i32| x >= 0 && y >= 0 && x < self.w as i32 && y < self.h as i32 && self.d[y as usize * self.w + x as usize];
        let mut v = vec![];
        for y in 0..=self.h as i32 {
            for x in 0..=self.w as i32 {
                let c = g(x, y);
                let (fx, fy) = (x as f32, y as f32);
                if c != g(x - 1, y) { v.push([[fx, fy], [fx, fy + 1.]]) }
                if c != g(x, y - 1) { v.push([[fx, fy], [fx + 1., fy]]) }
            }
        }
        v
    }
}
/// Jarak Euklides ke piksel terdekat yang memenuhi `z`.
fn edt(w: usize, h: usize, z: impl Fn(usize) -> bool + Sync) -> Vec<f32> {
    let big = (w + h) as f32 * (w + h) as f32;
    let one = |f: &[f32]| {
        let n = f.len();
        let (mut d, mut v, mut e) = (vec![0f32; n], vec![0usize; n], vec![0f32; n + 1]);
        let mut k = 0;
        (e[0], e[1]) = (f32::MIN, f32::MAX);
        for q in 1..n {
            loop {
                let p = v[k];
                let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2. * (q - p) as f32);
                if s <= e[k] && k > 0 { k -= 1; continue }
                k += 1;
                v[k] = q;
                e[k] = s;
                e[k + 1] = f32::MAX;
                break;
            }
        }
        k = 0;
        for (q, d) in d.iter_mut().enumerate() {
            while e[k + 1] < q as f32 { k += 1 }
            let p = v[k];
            *d = (q as f32 - p as f32).powi(2) + f[p];
        }
        d
    };
    let cols: Vec<Vec<f32>> = (0..w).into_par_iter().map(|x| one(&(0..h).map(|y| if z(y * w + x) { 0. } else { big }).collect::<Vec<_>>())).collect();
    (0..h).into_par_iter().flat_map_iter(|y| one(&cols.iter().map(|c| c[y]).collect::<Vec<_>>()).into_iter().map(|v| v.min(big).sqrt())).collect()
}

// ---------- Model warna ----------
#[derive(Clone)]
struct Gauss {
    m: [f32; 3],
    /// Invers kovarians, simetris.
    i: [f32; 6],
    c: f32,
}
#[derive(Clone, Default)]
struct Mix(Vec<Gauss>);
impl Mix {
    fn fit(px: &[[f32; 3]], k: usize, seed: u64) -> Mix {
        if px.is_empty() { return Mix(vec![]) }
        let mut r = Rng(seed | 1);
        let d2 = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
        let px: Vec<[f32; 3]> = if px.len() > 3000 { (0..3000).map(|_| px[r.below(px.len())]).collect() } else { px.to_vec() };
        let mut ctr = vec![px[r.below(px.len())]];
        while ctr.len() < k {
            let d: Vec<f32> = px.iter().map(|p| ctr.iter().map(|c| d2(p, c)).fold(f32::MAX, f32::min)).collect();
            let mut t = r.f() as f32 * d.iter().sum::<f32>();
            if t <= 1e-6 { break }
            let i = d.iter().position(|v| { t -= v; t <= 0. }).unwrap_or(0);
            ctr.push(px[i]);
        }
        let mut lab = vec![0usize; px.len()];
        for _ in 0..8 {
            for (l, p) in lab.iter_mut().zip(&px) { *l = (0..ctr.len()).min_by(|a, b| d2(p, &ctr[*a]).total_cmp(&d2(p, &ctr[*b]))).unwrap_or(0) }
            for (j, c) in ctr.iter_mut().enumerate() {
                let (mut s, mut n) = ([0f32; 3], 0f32);
                lab.iter().zip(&px).filter(|x| *x.0 == j).for_each(|(_, p)| { (0..3).for_each(|i| s[i] += p[i]); n += 1. });
                if n > 0. { *c = s.map(|v| v / n) }
            }
        }
        Mix((0..ctr.len()).filter_map(|j| {
            let (mut c, mut n) = ([[0f64; 3]; 3], 0f64);
            for (_, p) in lab.iter().zip(&px).filter(|x| *x.0 == j) {
                let e: [f64; 3] = std::array::from_fn(|i| (p[i] - ctr[j][i]) as f64);
                (0..3).for_each(|a| (0..3).for_each(|b| c[a][b] += e[a] * e[b]));
                n += 1.;
            }
            if n < 3. { return None }
            c.iter_mut().flatten().for_each(|v| *v /= n);
            (0..3).for_each(|a| c[a][a] += 2.5e-4);
            let (e, v) = eig(c);
            let inv = |a: usize, b: usize| (0..3).map(|k| v[a][k] * v[b][k] / e[k]).sum::<f64>() as f32;
            Some(Gauss { m: ctr[j], i: [inv(0, 0), inv(0, 1), inv(0, 2), inv(1, 1), inv(1, 2), inv(2, 2)], c: ((n / px.len() as f64) / (e[0] * e[1] * e[2]).sqrt()) as f32 })
        }).collect())
    }
    fn p(&self, x: &[f32; 3]) -> f32 {
        self.0.iter().map(|g| {
            let e = [x[0] - g.m[0], x[1] - g.m[1], x[2] - g.m[2]];
            let q = e[0] * e[0] * g.i[0] + e[1] * e[1] * g.i[3] + e[2] * e[2] * g.i[5] + 2. * (e[0] * e[1] * g.i[1] + e[0] * e[2] * g.i[2] + e[1] * e[2] * g.i[4]);
            g.c * (-0.5 * q).exp()
        }).sum()
    }
}
/// Peluang piksel milik objek menurut dua model warna.
fn ratio(f: &Mix, b: &Mix, x: &[f32; 3]) -> f32 {
    let (p, q) = (f.p(x), b.p(x));
    // Lantai kecil: warna yang tidak dikenal kedua model dianggap 50:50.
    let e = 0.05;
    (p + e) / (p + q + 2. * e)
}

// ---------- Potongan graf ----------
/// `un` = (biaya objek, biaya latar) per piksel, `fix` = keputusan yang sudah pasti.
fn cut(img: &Rgb, un: &(dyn Fn(usize) -> (f32, f32) + Sync), fix: &(dyn Fn(usize) -> Option<bool> + Sync), lambda: f32) -> Mask {
    let (w, h) = (img.w, img.h);
    let fx: Vec<Option<bool>> = (0..w * h).into_par_iter().map(fix).collect();
    let mut id = vec![u32::MAX; w * h];
    let mut list = vec![];
    for i in 0..w * h { if fx[i].is_none() { id[i] = list.len() as u32; list.push(i) } }
    let d2 = |a: usize, b: usize| { let (a, b) = (img.d[a], img.d[b]); (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>() };
    // Kontras rata-rata menentukan seberapa tajam sebuah tepi dianggap tepi.
    let (mut s, mut n) = (0f64, 0f64);
    for &i in list.iter().step_by(3) { if i % w + 1 < w { s += d2(i, i + 1) as f64; n += 1. } if i + w < w * h { s += d2(i, i + w) as f64; n += 1. } }
    let beta = 1. / (2. * (s / n.max(1.)) as f32).max(2e-5);
    let mut g = Graph::new(list.len());
    let cost: Vec<(f32, f32)> = list.par_iter().map(|i| un(*i)).collect();
    for (k, &i) in list.iter().enumerate() {
        g.terminal(k, cost[k].1, cost[k].0);
        let (x, y) = ((i % w) as i32, (i / w) as i32);
        for (dx, dy, q) in [(1, 0, 1f32), (0, 1, 1.), (1, 1, 0.707), (-1, 1, 0.707), (-1, 0, 1.), (0, -1, 1.), (-1, -1, 0.707), (1, -1, 0.707)] {
            let (u, v) = (x + dx, y + dy);
            if u < 0 || v < 0 || u >= w as i32 || v >= h as i32 { continue }
            let j = v as usize * w + u as usize;
            let c = lambda * q * ((-beta * d2(i, j)).exp() * 0.95 + 0.05);
            match fx[j] {
                None => if dy > 0 || (dy == 0 && dx > 0) { g.edge(k, id[j] as usize, c) },
                Some(true) => g.terminal(k, c, 0.),
                Some(false) => g.terminal(k, 0., c),
            }
        }
    }
    let r = g.solve();
    Mask { w, h, d: (0..w * h).map(|i| fx[i].unwrap_or_else(|| r[id[i] as usize])).collect() }
}
/// Label komponen terhubung untuk piksel bernilai `v`; hasil: label per piksel dan luas tiap label.
fn parts(m: &Mask, v: bool) -> (Vec<u32>, Vec<usize>) {
    let mut l = vec![0u32; m.d.len()];
    let mut size = vec![0];
    let mut st = vec![];
    for i in 0..m.d.len() {
        if m.d[i] != v || l[i] != 0 { continue }
        let k = size.len() as u32;
        let mut n = 0;
        st.push(i);
        l[i] = k;
        while let Some(i) = st.pop() {
            n += 1;
            let (x, y) = (i % m.w, i / m.w);
            let mut go = |j: usize| if m.d[j] == v && l[j] == 0 { l[j] = k; st.push(j) };
            if x > 0 { go(i - 1) }
            if x + 1 < m.w { go(i + 1) }
            if y > 0 { go(i - m.w) }
            if y + 1 < m.h { go(i + m.w) }
        }
        size.push(n);
    }
    (l, size)
}

#[derive(Clone, Copy, Debug)]
pub struct Dab {
    pub x: f32,
    pub y: f32,
    pub r: f32,
}
/// Coretan dalam piksel gambar kerja.
#[derive(Clone, Debug)]
pub struct Stroke {
    pub add: bool,
    pub dabs: Vec<Dab>,
}
fn paint(w: usize, h: usize, s: &[Stroke]) -> Vec<i8> {
    let mut d = vec![0i8; w * h];
    for s in s {
        for (i, a) in s.dabs.iter().enumerate() {
            let b = s.dabs[if i + 1 < s.dabs.len() { i + 1 } else { i }];
            let n = ((b.x - a.x).hypot(b.y - a.y) / (a.r * 0.4).max(0.5)).ceil().max(1.) as usize;
            for k in 0..n {
                let t = k as f32 / n as f32;
                let (x, y, r) = (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.r.max(0.8));
                for v in (y - r).floor().max(0.) as usize..((y + r).ceil().max(0.) as usize + 1).min(h) {
                    for u in (x - r).floor().max(0.) as usize..((x + r).ceil().max(0.) as usize + 1).min(w) {
                        if (u as f32 + 0.5 - x).hypot(v as f32 + 0.5 - y) <= r { d[v * w + u] = if s.add { 1 } else { -1 } }
                    }
                }
            }
        }
    }
    d
}
/// Jarak geodesik: menyeberangi tepi warna jauh lebih mahal daripada berjalan di daerah rata.
fn geodesic(img: &Rgb, seed: impl Fn(usize) -> Option<f32>, gamma: f32) -> Vec<f32> {
    let (w, h) = (img.w, img.h);
    let mut d: Vec<f32> = (0..w * h).map(|i| seed(i).unwrap_or(1e9)).collect();
    let c = |a: usize, b: usize, l: f32| { let (p, q) = (img.d[a], img.d[b]); (l * l + gamma * gamma * (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f32>()).sqrt() };
    for _ in 0..3 {
        for y in 0..h { for x in 0..w {
            let i = y * w + x;
            let mut v = d[i];
            if x > 0 { v = v.min(d[i - 1] + c(i, i - 1, 1.)) }
            if y > 0 {
                v = v.min(d[i - w] + c(i, i - w, 1.));
                if x > 0 { v = v.min(d[i - w - 1] + c(i, i - w - 1, 1.414)) }
                if x + 1 < w { v = v.min(d[i - w + 1] + c(i, i - w + 1, 1.414)) }
            }
            d[i] = v;
        } }
        for y in (0..h).rev() { for x in (0..w).rev() {
            let i = y * w + x;
            let mut v = d[i];
            if x + 1 < w { v = v.min(d[i + 1] + c(i, i + 1, 1.)) }
            if y + 1 < h {
                v = v.min(d[i + w] + c(i, i + w, 1.));
                if x > 0 { v = v.min(d[i + w - 1] + c(i, i + w - 1, 1.414)) }
                if x + 1 < w { v = v.min(d[i + w + 1] + c(i, i + w + 1, 1.414)) }
            }
            d[i] = v;
        } }
    }
    d
}
fn logit(p: f32) -> f32 {
    (p / (1. - p)).ln()
}

/// Seleksi satu frame dari coretan. `prev` = seleksi yang sedang dikoreksi oleh coretan terakhir;
/// coretan sebelumnya tetap berlaku sebagai pegangan.
pub fn select(img: &Rgb, strokes: &[Stroke], prev: Option<&Mask>) -> Mask {
    select_with(img, strokes, prev, None)
}
/// Seleksi dari peta peluang objek saja, dirapikan mengikuti tepi gambar.
pub fn from_guide(img: &Rgb, g: &Gray) -> Mask {
    let un = |i: usize| { let l = 1.4 * logit(g.d[i].clamp(0.02, 0.98)); ((-l).max(0.), l.max(0.)) };
    let mut m = cut(img, &un, &|i| if g.d[i] > 0.985 { Some(true) } else if g.d[i] < 0.015 { Some(false) } else { None }, 2.5);
    // Serpihan jauh lebih kecil dari benda utamanya dibuang.
    let (l, sz) = parts(&m, true);
    let big = sz.iter().skip(1).copied().max().unwrap_or(0);
    for (o, l) in m.d.iter_mut().zip(&l) { if *l > 0 && sz[*l as usize] * 25 < big { *o = false } }
    m
}
/// Seperti `from_guide` untuk model teliti: bentuknya sudah tajam, jadi celah kecil tidak ditutup lagi oleh pencocokan warna.
pub fn from_sharp(g: &Gray) -> Mask {
    let mut m = Mask { w: g.w, h: g.h, d: g.d.iter().map(|v| *v > 0.5).collect() };
    let (l, sz) = parts(&m, true);
    let big = sz.iter().skip(1).copied().max().unwrap_or(0);
    for (o, l) in m.d.iter_mut().zip(&l) { if *l > 0 && sz[*l as usize] * 60 < big { *o = false } }
    m
}
/// Seperti `select`; `guide` = peluang tiap piksel milik objek menurut model pengenal.
pub fn select_with(img: &Rgb, strokes: &[Stroke], prev: Option<&Mask>, guide: Option<&Gray>) -> Mask {
    let (w, h) = (img.w, img.h);
    let s = paint(w, h, strokes);
    let fg: Vec<usize> = (0..w * h).filter(|i| s[*i] > 0).collect();
    let bg: Vec<usize> = (0..w * h).filter(|i| s[*i] < 0).collect();
    let prev = prev.filter(|p| p.count() > 0);
    if fg.is_empty() && prev.is_none() { return Mask::new(w, h) }
    let soft = { let g: Vec<Gray> = (0..3).map(|k| Gray { w, h, d: img.d.iter().map(|p| p[k]).collect() }.blur3()).collect(); Rgb { w, h, d: (0..w * h).map(|i| [g[0].d[i], g[1].d[i], g[2].d[i]]).collect() } };
    let px = |v: &[usize]| v.iter().map(|i| soft.d[*i]).collect::<Vec<_>>();
    let diag = (w as f32).hypot(h as f32);

    if let Some(p) = prev {
        // Koreksi: hanya daerah di sekitar coretan baru yang boleh berubah.
        let last = &strokes[strokes.len() - 1..];
        let n = paint(w, h, last);
        let near = geodesic(&soft, |i| (n[i] != 0).then_some(0.), 60.);
        let sd = p.distance();
        let rad = last[0].dabs.iter().map(|d| d.r).fold(4., f32::max);
        let reach = rad * 6. + 36.;
        // Seleksi lama yang jauh dari coretan baru ikut bertahan melawannya.
        let far = edt(w, h, |i| n[i] != 0);
        let hold = |i: usize, on: bool| last[0].add != on && far[i] > rad * 3.5 + 18. && (if on { sd[i] > 2. } else { sd[i] < -2. });
        let dn = geodesic(&soft, |i| if s[i] > 0 { Some(0.) } else { hold(i, true).then_some(12.) }, 60.);
        let dm = geodesic(&soft, |i| if s[i] < 0 { Some(0.) } else { hold(i, false).then_some(12.) }, 60.);
        // Warna dipelajari dari sekitar coretan, tanpa daerah yang sedang dibantah pengguna.
        let local: Vec<usize> = (0..w * h).filter(|i| near[*i] < reach * 2.5).collect();
        let f: Vec<usize> = local.iter().copied().filter(|i| s[*i] > 0 || (s[*i] == 0 && sd[*i] > 2. && dm[*i] > dn[*i].min(reach))).collect();
        let b: Vec<usize> = local.iter().copied().filter(|i| s[*i] < 0 || (s[*i] == 0 && sd[*i] < -2. && dn[*i] > dm[*i].min(reach))).collect();
        let (nf, nb) = (px(&fg), px(&bg));
        let (mf, mb) = (Mix::fit(&px(&f), 5, 3), Mix::fit(&px(&b), 5, 5));
        let (sf, sb) = (Mix::fit(&nf, 3, 7), Mix::fit(&nb, 3, 9));
        let un = |i: usize| {
            let c = &soft.d[i];
            let k = (-near[i] / reach).exp();
            let mut l = 1.1 * logit(ratio(&mf, &mb, c).clamp(0.03, 0.97)) * (1. - 0.75 * k);
            // Coretan yang lebih dekat menang; warna di bawahnya menguatkan.
            let r = reach * 0.6;
            l += 5. * (-dn[i] / r).exp() * if nf.is_empty() { 1. } else { 0.4 + 0.6 * sf.p(c) / (sf.p(c) + mb.p(c) + 0.05) };
            l -= 5. * (-dm[i] / r).exp() * if nb.is_empty() { 1. } else { 0.4 + 0.6 * sb.p(c) / (sb.p(c) + mf.p(c) + 0.05) };
            l += 1.5 * ((dm[i] - dn[i]) / (dm[i] + dn[i] + 1.)) * k;
            l += (sd[i] / 6.).clamp(-1., 1.) * 3.5 * (1. - k).powi(2);
            ((-l).max(0.), l.max(0.))
        };
        let fix = |i: usize| if s[i] != 0 { Some(s[i] > 0) } else if near[i] > reach * 1.6 { Some(p.d[i]) } else { None };
        let m = cut(&soft, &un, &fix, 2.5);
        return tidy(m, &s, Some(p));
    }

    // Seleksi baru: jarak geodesik dari coretan melawan jarak dari tepi gambar dan coretan latar.
    let df = geodesic(&soft, |i| (s[i] > 0).then_some(0.), 90.);
    let far = edt(w, h, |i| s[i] > 0);
    let edge = |i: usize| { let (x, y) = (i % w, i / w); x == 0 || y == 0 || x == w - 1 || y == h - 1 };
    let db = geodesic(&soft, |i| if s[i] < 0 { Some(0.) } else if bg.is_empty() && edge(i) && far[i] > diag * 0.12 { Some(diag * 0.03) } else { None }, 90.);
    let mut mb = Mix::fit(&px(&if bg.is_empty() { (0..w * h).filter(|i| far[*i] > diag * 0.16).step_by(3).collect::<Vec<_>>() } else { let mut b = bg.clone(); b.extend((0..w * h).filter(|i| far[*i] > diag * 0.22).step_by(5)); b }), 6, 5);
    let mut mf = Mix::fit(&px(&fg), 5, 3);
    let mut m = Mask::new(w, h);
    for it in 0..4 {
        let un = |i: usize| {
            let r = ratio(&mf, &mb, &soft.d[i]).clamp(0.02, 0.98);
            let g = (db[i] - df[i]) / (db[i] + df[i]).max(1e-3);
            // Bila bentuknya sudah dikenali, warna dan jarak hanya merapikan tepinya.
            let l = match guide { Some(q) => 0.45 * logit(r) + 0.5 * g + 1.7 * logit(q.d[i].clamp(0.02, 0.98)), None => 1.1 * logit(r) + 2.6 * g - 0.25 * (far[i] / (diag * 0.12)).min(2.) };
            ((-l).max(0.), l.max(0.))
        };
        let n = tidy(cut(&soft, &un, &|i| (s[i] != 0).then_some(s[i] > 0), 3.), &s, None);
        if it > 0 && n.d.iter().zip(&m.d).filter(|(a, b)| a != b).count() < w * h / 2000 { m = n; break }
        m = n;
        // Model warna dipelajari ulang dari hasil sementara, tanpa piksel di dekat tepi.
        let sd = m.distance();
        let f: Vec<usize> = (0..w * h).filter(|i| sd[*i] > 2.5).chain(fg.iter().copied()).collect();
        let b: Vec<usize> = (0..w * h).filter(|i| sd[*i] < -3. && sd[*i] > -diag * 0.25).chain(bg.iter().copied()).collect();
        mf = Mix::fit(&px(&f), 6, 3);
        mb = Mix::fit(&px(&b), 6, 5);
    }
    m
}
/// Buang serpihan yang tidak tersentuh coretan atau seleksi lama, dan tutup lubang kecil.
fn tidy(mut m: Mask, s: &[i8], old: Option<&Mask>) -> Mask {
    // Garis setipis satu-dua piksel hampir selalu tepi benda lain yang ikut terseret.
    let sd = m.distance();
    if sd.iter().any(|d| *d > 4.) {
        let core = edt(m.w, m.h, |i| sd[i] > 1.6);
        for i in 0..m.d.len() { if m.d[i] && core[i] > 2.6 && !s.get(i).is_some_and(|v| *v > 0) { m.d[i] = false } }
    }
    let (l, sz) = parts(&m, true);
    let mut keep = vec![0usize; sz.len()];
    for i in 0..m.d.len() { if s.get(i).is_some_and(|v| *v > 0) || old.is_some_and(|o| o.d[i]) { keep[l[i] as usize] += 1 } }
    let big = sz.iter().copied().max().unwrap_or(0);
    for i in 0..m.d.len() { let k = l[i] as usize; if k > 0 && (keep[k] == 0 || (sz[k] < 24 && sz[k] * 50 < big && !s.get(i).is_some_and(|v| *v > 0))) { m.d[i] = false } }
    let (l, sz) = parts(&m, false);
    let mut neg = vec![false; sz.len()];
    for i in 0..m.d.len() { if s.get(i).is_some_and(|v| *v < 0) || (old.is_some_and(|o| !o.d[i]) && sz[l[i] as usize] > 40) { neg[l[i] as usize] = true } }
    let lim = (big / 150).clamp(12, 400);
    for i in 0..m.d.len() { let k = l[i] as usize; if k > 0 && !neg[k] && sz[k] < lim { m.d[i] = true } }
    m
}

// ---------- Penerusan antarframe ----------
struct Tile {
    x: f32,
    y: f32,
    f: Mix,
    b: Mix,
    /// Seberapa bisa warna membedakan objek dari latar di sini (0..1).
    conf: f32,
}
pub struct Propagator {
    img: Rgb,
    pyr: Pyr,
    pub mask: Mask,
    /// Model warna dari frame yang dikoreksi pengguna, sebagai jangkar.
    base: (Mix, Mix),
}
const TILE: f32 = 18.;
impl Propagator {
    pub fn new(img: Rgb, mask: Mask) -> Propagator {
        let sd = mask.distance();
        let pick = |f: &dyn Fn(f32) -> bool| img.d.iter().zip(&sd).filter(|x| f(*x.1)).map(|x| *x.0).collect::<Vec<_>>();
        let base = (Mix::fit(&pick(&|d| d > 2.), 6, 3), Mix::fit(&pick(&|d| d < -2. && d > -90.), 6, 5));
        Propagator { pyr: Pyr::new(img.gray(), 16), img, mask, base }
    }
    /// Seleksi pada frame berikutnya (boleh juga frame sebelumnya: arah bebas).
    pub fn step(&mut self, img: Rgb) -> &Mask {
        let (w, h) = (img.w, img.h);
        let pyr = Pyr::new(img.gray(), 16);
        if self.mask.count() == 0 {
            (self.img, self.pyr) = (img, pyr);
            return &self.mask;
        }
        let sd0 = self.mask.distance();
        let mv = self.motion(&pyr, &sd0);
        // Tarik seleksi lama ke frame ini lewat balikan medan gerak.
        let back = |x: f32, y: f32| { let mut p = [x, y]; for _ in 0..3 { let u = mv.at(p[0], p[1]); p = [x - u[0], y - u[1]] } p };
        let sdg = Gray { w, h, d: sd0.clone() };
        let sd = Gray::from_fn(w, h, |x, y| {
            let p = back(x as f32, y as f32);
            // Bagian yang baru masuk dari luar gambar mengikuti nilai tepinya.
            sdg.sample(p[0], p[1])
        });
        let tiles = self.tiles(&sd0);
        let band = (7. + mv.jitter * 2.).clamp(9., 20.);
        let cs = TILE;
        let (tw, th) = ((w as f32 / cs) as usize + 2, (h as f32 / cs) as usize + 2);
        let mut grid: Vec<Vec<usize>> = vec![vec![]; tw * th];
        let moved: Vec<[f32; 2]> = tiles.iter().map(|t| { let u = mv.at(t.x, t.y); [t.x + u[0], t.y + u[1]] }).collect();
        for (i, p) in moved.iter().enumerate() {
            let (a, b) = ((p[0] / cs).clamp(0., tw as f32 - 1.) as usize, (p[1] / cs).clamp(0., th as f32 - 1.) as usize);
            grid[b * tw + a].push(i);
        }
        let (bf, bb) = &self.base;
        let un = |i: usize| {
            let (x, y) = ((i % w) as f32, (i / w) as f32);
            let c = &img.d[i];
            let (a, b) = ((x / cs) as i32, (y / cs) as i32);
            let (mut pc, mut cf, mut s) = (0f32, 0f32, 1e-6f32);
            for v in (b - 2).max(0)..(b + 3).min(th as i32) { for u in (a - 2).max(0)..(a + 3).min(tw as i32) {
                for &k in &grid[v as usize * tw + u as usize] {
                    let d = (moved[k][0] - x).hypot(moved[k][1] - y);
                    if d > TILE * 1.9 { continue }
                    let q = 1. / (d + 2.) * (0.1 + tiles[k].conf);
                    pc += q * ratio(&tiles[k].f, &tiles[k].b, c);
                    cf += q * tiles[k].conf;
                    s += q;
                }
            } }
            let d = sd.d[i];
            let (pc, cf) = if s < 1e-5 { (0.5, 0.) } else { (pc / s, cf / s) };
            // Sedikit campuran model jangkar menahan pergeseran warna perlahan.
            let pc = 0.85 * pc + 0.15 * ratio(bf, bb, c);
            // Bentuk lebih berkuasa di tempat warnanya mirip.
            let sg = 1.6 + 5. * cf * cf;
            let ps = 1. / (1. + (-d / sg).exp());
            let p = (cf * pc + (1. - cf) * ps).clamp(0.02, 0.98);
            let l = logit(p) + (d / band).powi(3) * 2.;
            ((-l).max(0.), l.max(0.))
        };
        let fix = |i: usize| (sd.d[i].abs() > band).then_some(sd.d[i] > 0.);
        let m = cut(&img, &un, &fix, 2.2);
        let warped = Mask { w, h, d: sd.d.iter().map(|d| *d > 0.).collect() };
        self.mask = tidy(m, &[], Some(&warped));
        (self.img, self.pyr) = (img, pyr);
        &self.mask
    }
    fn motion(&self, cur: &Pyr, sd: &[f32]) -> Field {
        let (w, h) = (self.mask.w, self.mask.h);
        let area = self.mask.count() as f32;
        let gd = Gray { w, h, d: sd.to_vec() };
        // Hanya piksel objek yang ikut menilai gerak supaya latar tidak menyeret tepinya.
        let wt = |x: f32, y: f32| if gd.sample(x, y) > 0.3 { 1. } else { 0. };
        let ok = |x: f32, y: f32| gd.sample(x, y) > -1.;
        let mut p = corners(&self.pyr.0[0], 260, (area.sqrt() / 20.).clamp(4., 12.), &ok, &[]);
        let st = (area.sqrt() / 14.).clamp(7., 20.) as usize;
        for y in (st / 2..h).step_by(st) { for x in (st / 2..w).step_by(st) { if gd.d[y * w + x] > 0. { p.push([x as f32, y as f32]) } } }
        let v: Vec<([f32; 2], [f32; 2], f32)> = p.par_iter().filter_map(|p| {
            let (q, s) = lk(&self.pyr, cur, *p, *p, 7, Some(&wt))?;
            (s > 0.75).then_some((*p, [q[0] - p[0], q[1] - p[1]], s))
        }).collect();
        let f = |v: [f32; 2]| DVec2::new(v[0] as f64, v[1] as f64);
        let pr: Vec<(DVec2, DVec2)> = v.iter().map(|x| (f(x.0), f(x.0) + f(x.1))).collect();
        let tol = 3. + area.sqrt() as f64 / 60.;
        let g = robust(if pr.len() > 12 { Motion::Affine } else { Motion::Translate }, &pr, tol).map(|x| x.0).filter(|h| (0.6..1.7).contains(&(h.x_axis.x * h.y_axis.y - h.x_axis.y * h.y_axis.x))).unwrap_or(glam::DMat3::IDENTITY);
        // Sisa gerak lokal (tangan, kepala) dihaluskan dengan median tetangga.
        let raw: Vec<([f32; 2], [f32; 2])> = v.iter().map(|(p, u, _)| { let a = ap(&g, f(*p)) - f(*p); (*p, [u[0] - a.x as f32, u[1] - a.y as f32]) }).collect();
        let rad = (area.sqrt() / 5.).clamp(18., 60.);
        let lim = 6. + area.sqrt() / 12.;
        let loc: Vec<([f32; 2], [f32; 2])> = raw.par_iter().filter_map(|(p, _)| {
            let near: Vec<&([f32; 2], [f32; 2])> = raw.iter().filter(|q| (q.0[0] - p[0]).hypot(q.0[1] - p[1]) < rad * 0.6 && q.1[0].hypot(q.1[1]) < lim).collect();
            if near.len() < 3 { return None }
            let md = |k: usize| median(&mut near.iter().map(|q| q.1[k] as f64).collect::<Vec<_>>()) as f32;
            Some((*p, [md(0), md(1)]))
        }).collect();
        let jitter = if loc.is_empty() { 3. } else { median(&mut loc.iter().map(|l| l.1[0].hypot(l.1[1]) as f64).collect::<Vec<_>>()) as f32 };
        // Medan rapat di kisi 8 piksel.
        let (cw, ch) = (w / 8 + 2, h / 8 + 2);
        let d: Vec<[f32; 2]> = (0..cw * ch).into_par_iter().map(|i| {
            let q = [(i % cw) as f32 * 8., (i / cw) as f32 * 8.];
            let (mut s, mut u) = (0.02f32, [0f32; 2]);
            for (p, v) in &loc { let e = ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)) / (rad * rad * 0.18); if e < 9. { let k = (-e).exp(); s += k; u[0] += k * v[0]; u[1] += k * v[1] } }
            let a = ap(&g, f(q)) - f(q);
            [a.x as f32 + u[0] / s, a.y as f32 + u[1] / s]
        }).collect();
        Field { w: cw, h: ch, d, jitter }
    }
    /// Model warna kecil di sepanjang tepi seleksi lama.
    fn tiles(&self, sd: &[f32]) -> Vec<Tile> {
        let (w, h) = (self.mask.w, self.mask.h);
        let st = TILE as usize;
        let mut c = vec![];
        for y in (st / 2..h + st / 2).step_by(st) { for x in (st / 2..w + st / 2).step_by(st) {
            let (x, y) = (x.min(w - 1), y.min(h - 1));
            if sd[y * w + x].abs() < TILE * 1.3 { c.push((x, y)) }
        } }
        let r = (TILE * 1.45) as i32;
        c.into_par_iter().filter_map(|(x, y)| {
            let (mut f, mut b) = (vec![], vec![]);
            for v in (y as i32 - r).max(0)..(y as i32 + r + 1).min(h as i32) { for u in (x as i32 - r).max(0)..(x as i32 + r + 1).min(w as i32) {
                let i = v as usize * w + u as usize;
                if sd[i] > 1. { f.push(self.img.d[i]) } else if sd[i] < -1. { b.push(self.img.d[i]) }
            } }
            if f.len() < 25 || b.len() < 25 { return None }
            let (mf, mb) = (Mix::fit(&f, 3, 3), Mix::fit(&b, 3, 5));
            let e = |v: &[[f32; 3]], fg: bool| v.iter().step_by(3).map(|c| { let p = ratio(&mf, &mb, c); if fg { 1. - p } else { p } }).sum::<f32>() / v.len().div_ceil(3) as f32;
            let err = (e(&f, true) + e(&b, false)) / 2.;
            Some(Tile { x: x as f32, y: y as f32, f: mf, b: mb, conf: (1. - err * 2.6).clamp(0., 0.97) })
        }).collect()
    }
}
struct Field {
    w: usize,
    h: usize,
    d: Vec<[f32; 2]>,
    jitter: f32,
}
impl Field {
    fn at(&self, x: f32, y: f32) -> [f32; 2] {
        let (x, y) = ((x / 8.).clamp(0., self.w as f32 - 1.001), (y / 8.).clamp(0., self.h as f32 - 1.001));
        let (i, j) = (x as usize, y as usize);
        let (a, b) = (x - i as f32, y - j as f32);
        let g = |i: usize, j: usize, k: usize| self.d[j.min(self.h - 1) * self.w + i.min(self.w - 1)][k];
        std::array::from_fn(|k| (g(i, j, k) * (1. - a) + g(i + 1, j, k) * a) * (1. - b) + (g(i, j + 1, k) * (1. - a) + g(i + 1, j + 1, k) * a) * b)
    }
}
/// Ukuran gambar kerja untuk sumber `w`×`h`.
pub fn work_size(w: usize, h: usize) -> (usize, usize) {
    let k = (WORK as f64 / w.max(h) as f64).min(1.);
    (((w as f64 * k).round() as usize).max(1), ((h as f64 * k).round() as usize).max(1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::tests::tex;
    #[test]
    fn mask_text_roundtrip_and_distance() {
        let mut m = Mask::new(50, 40);
        for y in 10..30 { for x in 8..41 { m.d[y * 50 + x] = true } }
        assert_eq!(Mask::decode(50, 40, &m.encode()), m);
        assert_eq!(Mask::decode(50, 40, &Mask::new(50, 40).encode()), Mask::new(50, 40));
        let d = m.distance();
        assert_eq!(d[20 * 50 + 12], 4.5);
        assert_eq!(d[20 * 50 + 2], -5.5);
        assert_eq!(m.outline().len(), 2 * (20 + 33));
    }
    /// Orang-orangan yang bergerak dan mengayun di depan latar bertekstur dengan warna yang sebagian mirip.
    fn frame(f: f32) -> (Rgb, Mask) {
        let (w, h) = (320, 200);
        let mut m = Mask::new(w, h);
        let mut d = vec![[0f32; 3]; w * h];
        let (cx, cy, an) = (110. + f * 2.3, 105. + 5. * (f * 0.3).sin(), 0.5 * (f * 0.15).sin());
        for y in 0..h { for x in 0..w {
            let (px, py) = (x as f32 - cx, y as f32 - cy);
            let arm = { let (s, c) = (an.sin(), an.cos()); let (u, v) = ((px - 25.) * c + (py + 10.) * s, -(px - 25.) * s + (py + 10.) * c); u > -4. && u < 42. && v.abs() < 8. };
            let on = (px / 30.).powi(2) + (py / 48.).powi(2) < 1. || arm || (px.hypot(py + 58.) < 17.);
            let t = tex(px * 2. + 300., py * 2. + 300.);
            let b = tex(x as f32 * 1.4 - f * 0.6, y as f32 * 1.4 + 80.);
            d[y * w + x] = if on { [0.45 + 0.4 * t, 0.2 + 0.4 * t, 0.15 + 0.3 * t] } else { [0.15 + 0.5 * b, 0.3 + 0.4 * b, 0.35 + 0.35 * b] };
            m.d[y * w + x] = on;
        } }
        (Rgb { w, h, d }, m)
    }
    fn iou(a: &Mask, b: &Mask) -> f32 {
        let (mut i, mut u) = (0., 0.);
        a.d.iter().zip(&b.d).for_each(|(a, b)| { if *a && *b { i += 1. } if *a || *b { u += 1. } });
        i / u
    }
    #[test]
    fn stroke_then_propagate_then_correct() {
        let (img, truth) = frame(0.);
        let dab = |x: f32, y: f32| Dab { x, y, r: 5. };
        let s = vec![Stroke { add: true, dabs: vec![dab(110., 50.), dab(110., 130.)] }, Stroke { add: true, dabs: vec![dab(120., 95.), dab(165., 95.)] }];
        let m = select(&img, &s, None);
        assert!(iou(&m, &truth) > 0.93, "coretan awal {}", iou(&m, &truth));
        let mut p = Propagator::new(img, m.clone());
        let mut worst = 1f32;
        for f in 1..=45 {
            let (img, truth) = frame(f as f32);
            worst = worst.min(iou(p.step(img), &truth));
        }
        assert!(worst > 0.93, "penerusan {worst}");
        // Hapus lengan dengan coretan latar.
        let (img, _) = frame(0.);
        let mut s = s; s.push(Stroke { add: false, dabs: vec![dab(146., 95.), dab(172., 95.)] });
        s.remove(1);
        let c = select(&img, &s, Some(&m));
        assert!(!c.d[95 * 320 + 165] && c.d[105 * 320 + 110], "koreksi");
    }
}
