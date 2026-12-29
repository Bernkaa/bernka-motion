//! Titik yang mudah dilacak dan pelacak Lucas-Kanade berpiramida.
use crate::img::{down, Gray, Pyr};
use rayon::prelude::*;

/// Sudut-sudut kontras tinggi yang tersebar merata. `ok` membatasi daerah, `have` = titik yang sudah ada.
pub fn corners(g: &Gray, n: usize, dist: f32, ok: &(dyn Fn(f32, f32) -> bool + Sync), have: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let (w, h) = (g.w, g.h);
    if w < 24 || h < 24 {
        return vec![];
    }
    let b = g.blur3();
    let gx = Gray::from_fn(w, h, |x, y| { let (x, y) = (x as i32, y as i32); (b.at(x + 1, y) - b.at(x - 1, y)) / 2. });
    let gy = Gray::from_fn(w, h, |x, y| { let (x, y) = (x as i32, y as i32); (b.at(x, y + 1) - b.at(x, y - 1)) / 2. });
    let prod = |a: &Gray, b: &Gray| Gray { w, h, d: a.d.iter().zip(&b.d).map(|(a, b)| a * b).collect() }.boxf(3);
    let (xx, yy, xy) = (prod(&gx, &gx), prod(&gy, &gy), prod(&gx, &gy));
    let s = Gray::from_fn(w, h, |x, y| {
        let k = y * w + x;
        let (a, b, c) = (xx.d[k], yy.d[k], xy.d[k]);
        (a + b) / 2. - (((a - b) / 2.).powi(2) + c * c).sqrt()
    });
    let m = 9usize;
    let mut c: Vec<(f32, usize, usize)> = (m..h - m).into_par_iter().flat_map_iter(|y| {
        let s = &s;
        (m..w - m).filter_map(move |x| {
            let v = s.d[y * w + x];
            // Ambang mutlak menolak bising kamera di daerah polos.
            (v > 4e-6 && (-1..=1).all(|j: i32| (-1..=1).all(|i: i32| s.at(x as i32 + i, y as i32 + j) <= v)) && ok(x as f32, y as f32)).then_some((v, x, y))
        })
    }).collect();
    c.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)).then(a.1.cmp(&b.1)));
    let cs = dist.max(2.);
    let (cw, ch) = ((w as f32 / cs) as usize + 1, (h as f32 / cs) as usize + 1);
    let mut grid: Vec<Vec<[f32; 2]>> = vec![vec![]; cw * ch];
    let cell = |p: [f32; 2]| (((p[0] / cs) as usize).min(cw - 1), ((p[1] / cs) as usize).min(ch - 1));
    for p in have {
        let (i, j) = cell([p[0].max(0.), p[1].max(0.)]);
        grid[j * cw + i].push(*p);
    }
    let mut out = vec![];
    // Dua putaran: jarak lebar dulu supaya merata, lalu isi sisanya.
    for (_, x, y) in &c {
        if out.len() >= n {
            break;
        }
        let p = [*x as f32, *y as f32];
        let (i, j) = cell(p);
        let near = (j.saturating_sub(1)..(j + 2).min(ch)).any(|j| (i.saturating_sub(1)..(i + 2).min(cw)).any(|i| grid[j * cw + i].iter().any(|q| (q[0] - p[0]).hypot(q[1] - p[1]) < dist)));
        if !near {
            grid[j * cw + i].push(p);
            out.push(p);
        }
    }
    out
}

/// Bobot opsional per piksel pola (level 0), misalnya hanya piksel objek.
pub type Weight<'a> = Option<&'a (dyn Fn(f32, f32) -> f32 + Sync)>;

/// Lacak satu titik dari `a` ke `b`. Hasil: posisi dan korelasi pola (0..1).
pub fn lk(a: &Pyr, b: &Pyr, p: [f32; 2], guess: [f32; 2], r: i32, wt: Weight) -> Option<([f32; 2], f32)> {
    let top = a.0.len().min(b.0.len()).min(5) - 1;
    let k = (1u32 << top) as f32;
    let mut d = [(guess[0] - p[0]) / k, (guess[1] - p[1]) / k];
    let n = ((2 * r + 1) * (2 * r + 1)) as usize;
    let (mut iv, mut gx, mut gy, mut ww) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
    let mut score = 0.;
    for l in (0..=top).rev() {
        let (ga, gb) = (&a.0[l], &b.0[l]);
        let q = [down(p[0], l), down(p[1], l)];
        (iv.clear(), gx.clear(), gy.clear(), ww.clear());
        let sc = (1u32 << l) as f32;
        let (mut sw, mut m) = (0f32, 0f32);
        for j in -r..=r {
            for i in -r..=r {
                let (x, y) = (q[0] + i as f32, q[1] + j as f32);
                let (v, dx, dy) = ga.grad(x, y);
                let w = wt.map_or(1., |f| f((x + 0.5) * sc - 0.5, (y + 0.5) * sc - 0.5)) * (1. - 0.5 * ((i * i + j * j) as f32 / (2 * r * r) as f32));
                iv.push(v);
                gx.push(dx);
                gy.push(dy);
                ww.push(w);
                sw += w;
                m += v * w;
            }
        }
        if sw < n as f32 * 0.12 {
            if l == 0 { return None }
            d = [d[0] * 2., d[1] * 2.];
            continue;
        }
        m /= sw;
        let (mut h, mut va) = ([0f32; 3], 0f32);
        for k in 0..iv.len() {
            let w = ww[k];
            h[0] += w * gx[k] * gx[k];
            h[1] += w * gx[k] * gy[k];
            h[2] += w * gy[k] * gy[k];
            va += w * (iv[k] - m) * (iv[k] - m);
        }
        let det = h[0] * h[2] - h[1] * h[1];
        let mine = (h[0] + h[2]) / 2. - (((h[0] - h[2]) / 2.).powi(2) + h[1] * h[1]).sqrt();
        if mine / sw < 2e-6 || det <= 0. {
            if l == 0 { return None }
            d = [d[0] * 2., d[1] * 2.];
            continue;
        }
        let d0 = d;
        for _ in 0..if l == 0 { 20 } else { 10 } {
            // Rata-rata dan kontras disamakan supaya perubahan cahaya tidak menyeret titik.
            let (mut mb, mut vb, mut cc) = (0f32, 0f32, 0f32);
            let mut jv = [0f32; 1024];
            let mut k = 0;
            for j in -r..=r {
                for i in -r..=r {
                    let v = gb.sample(q[0] + d[0] + i as f32, q[1] + d[1] + j as f32);
                    if k < 1024 { jv[k] = v }
                    mb += v * ww[k];
                    k += 1;
                }
            }
            mb /= sw;
            for k in 0..iv.len() {
                let e = jv[k] - mb;
                vb += ww[k] * e * e;
                cc += ww[k] * e * (iv[k] - m);
            }
            score = cc / (va * vb).sqrt().max(1e-9);
            let gain = if vb > 1e-9 { (va / vb).sqrt().clamp(0.4, 2.5) } else { 1. };
            let mut e = [0f32; 2];
            for k in 0..iv.len() {
                let r = ((iv[k] - m) - (jv[k] - mb) * gain) * ww[k];
                e[0] += r * gx[k];
                e[1] += r * gy[k];
            }
            let u = [(h[2] * e[0] - h[1] * e[1]) / det, (h[0] * e[1] - h[1] * e[0]) / det];
            d = [d[0] + u[0], d[1] + u[1]];
            if u[0].hypot(u[1]) < if l == 0 { 0.003 } else { 0.02 } {
                break;
            }
        }
        if !(d[0] - d0[0]).is_finite() || (d[0] - d0[0]).hypot(d[1] - d0[1]) > 2. * r as f32 {
            return None;
        }
        if l > 0 {
            d = [d[0] * 2., d[1] * 2.];
        }
    }
    let o = [p[0] + d[0], p[1] + d[1]];
    (o[0] >= 0. && o[1] >= 0. && o[0] <= (b.w() - 1) as f32 && o[1] <= (b.h() - 1) as f32).then_some((o, score))
}

/// Lacak banyak titik dengan pemeriksaan bolak-balik.
pub fn track(a: &Pyr, b: &Pyr, pts: &[([f32; 2], [f32; 2])], r: i32, tol: f32) -> Vec<Option<[f32; 2]>> {
    pts.par_iter().map(|(p, g)| {
        let (q, s) = lk(a, b, *p, *g, r, None)?;
        if s < 0.8 { return None }
        let (z, _) = lk(b, a, q, *p, r, None)?;
        ((z[0] - p[0]).hypot(z[1] - p[1]) < tol).then_some(q)
    }).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    /// Tekstur acak mulus tanpa pola berulang.
    pub fn tex(x: f32, y: f32) -> f32 {
        let h = |i: i32, j: i32| { let mut n = (i.wrapping_mul(374_761_393)).wrapping_add(j.wrapping_mul(668_265_263)) as u32; n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177); ((n ^ (n >> 16)) & 0xffff) as f32 / 65535. };
        let v = |x: f32, y: f32| {
            let (i, j) = (x.floor(), y.floor());
            let s = |t: f32| t * t * (3. - 2. * t);
            let (a, b) = (s(x - i), s(y - j));
            let (i, j) = (i as i32, j as i32);
            (h(i, j) * (1. - a) + h(i + 1, j) * a) * (1. - b) + (h(i, j + 1) * (1. - a) + h(i + 1, j + 1) * a) * b
        };
        0.5 * v(x / 11., y / 11.) + 0.3 * v(x / 5. + 40., y / 5.) + 0.2 * v(x / 29., y / 29. + 9.)
    }
    #[test]
    fn subpixel_motion_with_light_change() {
        let a = Pyr::new(Gray::from_fn(320, 240, |x, y| tex(x as f32, y as f32)), 16);
        let b = Pyr::new(Gray::from_fn(320, 240, |x, y| 0.1 + 0.7 * tex(x as f32 - 13.37, y as f32 + 6.21)), 16);
        let c = corners(&a.0[0], 80, 15., &|_, _| true, &[]);
        assert!(c.len() > 60);
        let r = track(&a, &b, &c.iter().map(|p| (*p, *p)).collect::<Vec<_>>(), 8, 0.5);
        let good: Vec<f32> = c.iter().zip(&r).filter_map(|(p, q)| q.map(|q| (q[0] - p[0] - 13.37).hypot(q[1] - p[1] + 6.21))).collect();
        assert!(good.len() > 50, "{}", good.len());
        let mut g: Vec<f64> = good.iter().map(|v| *v as f64).collect();
        assert!(crate::la::median(&mut g) < 0.05);
        assert!(good.iter().filter(|v| **v > 0.5).count() <= 1);
    }
}
