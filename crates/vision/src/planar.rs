//! Pelacak bidang datar: homografi dari frame acuan ke setiap frame.
//! Titik fitur memberi gerak kasar, lalu seluruh tekstur bidang diselaraskan dengan frame acuan supaya tidak melenceng.
use crate::flow::{corners, track};
use crate::img::{down, Gray, Pyr};
use crate::la::{cholesky, eig, Rng};
use glam::{DMat3, DVec2, DVec3};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Motion {
    Translate,
    Similarity,
    Affine,
    Perspective,
}
pub fn ap(h: &DMat3, p: DVec2) -> DVec2 {
    let v = *h * DVec3::new(p.x, p.y, 1.);
    DVec2::new(v.x / v.z, v.y / v.z)
}
fn norm(h: DMat3) -> DMat3 {
    if h.z_axis.z.abs() > 1e-12 { h * (1. / h.z_axis.z) } else { h }
}
fn normalizer(p: impl Iterator<Item = (DVec2, f64)> + Clone) -> DMat3 {
    let w: f64 = p.clone().map(|q| q.1).sum::<f64>().max(1e-12);
    let c = p.clone().map(|q| q.0 * q.1).sum::<DVec2>() / w;
    let d = (p.map(|q| (q.0 - c).length_squared() * q.1).sum::<f64>() / w).sqrt().max(1e-9);
    let s = std::f64::consts::SQRT_2 / d;
    DMat3::from_cols_array(&[s, 0., 0., 0., s, 0., -s * c.x, -s * c.y, 1.])
}
/// Homografi terbaik (kuadrat terkecil berbobot) dari pasangan titik.
pub fn fit(m: Motion, p: &[(DVec2, DVec2, f64)]) -> Option<DMat3> {
    let need = match m { Motion::Translate => 1, Motion::Similarity => 2, Motion::Affine => 3, Motion::Perspective => 4 };
    if p.iter().filter(|x| x.2 > 0.).count() < need {
        return None;
    }
    if m == Motion::Translate {
        let w: f64 = p.iter().map(|x| x.2).sum();
        let d = p.iter().map(|x| (x.1 - x.0) * x.2).sum::<DVec2>() / w.max(1e-12);
        return Some(DMat3::from_cols_array(&[1., 0., 0., 0., 1., 0., d.x, d.y, 1.]));
    }
    let (ta, tb) = (normalizer(p.iter().map(|x| (x.0, x.2))), normalizer(p.iter().map(|x| (x.1, x.2))));
    let q = p.iter().map(|x| (ap(&ta, x.0), ap(&tb, x.1), x.2));
    let h = match m {
        Motion::Perspective => {
            let mut a = [[0f64; 9]; 9];
            for (s, d, w) in q {
                for r in [[s.x, s.y, 1., 0., 0., 0., -d.x * s.x, -d.x * s.y, -d.x], [0., 0., 0., s.x, s.y, 1., -d.y * s.x, -d.y * s.y, -d.y]] {
                    for i in 0..9 { for j in 0..9 { a[i][j] += w * r[i] * r[j] } }
                }
            }
            let (_, v) = eig(a);
            DMat3::from_cols_array(&[v[0][0], v[3][0], v[6][0], v[1][0], v[4][0], v[7][0], v[2][0], v[5][0], v[8][0]])
        }
        _ => {
            let sim = m == Motion::Similarity;
            let n = if sim { 4 } else { 6 };
            let (mut a, mut b) = (vec![0.; n * n], vec![0.; n]);
            for (s, d, w) in q {
                let rows: [(Vec<f64>, f64); 2] = if sim { [(vec![s.x, -s.y, 1., 0.], d.x), (vec![s.y, s.x, 0., 1.], d.y)] } else { [(vec![s.x, s.y, 1., 0., 0., 0.], d.x), (vec![0., 0., 0., s.x, s.y, 1.], d.y)] };
                for (r, y) in rows {
                    for i in 0..n { b[i] += w * r[i] * y; for j in 0..n { a[i * n + j] += w * r[i] * r[j] } }
                }
            }
            (0..n).for_each(|i| a[i * n + i] += 1e-12);
            if !cholesky(&mut a, n, &mut b) { return None }
            if sim { DMat3::from_cols_array(&[b[0], b[1], 0., -b[1], b[0], 0., b[2], b[3], 1.]) } else { DMat3::from_cols_array(&[b[0], b[3], 0., b[1], b[4], 0., b[2], b[5], 1.]) }
        }
    };
    let h = norm(tb.inverse() * h * ta);
    h.is_finite().then_some(h)
}
/// Penduga tahan pencilan (RANSAC lalu kuadrat terkecil berulang).
pub fn robust(m: Motion, p: &[(DVec2, DVec2)], tol: f64) -> Option<(DMat3, Vec<bool>)> {
    let need = match m { Motion::Translate => 1, Motion::Similarity => 2, Motion::Affine => 3, Motion::Perspective => 4 };
    if p.len() < need { return None }
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let cost = |h: &DMat3| p.iter().map(|x| ((ap(h, x.0) - x.1).length_squared() / (tol * tol)).min(1.)).sum::<f64>();
    let mut best: Option<(f64, DMat3)> = None;
    for _ in 0..300 {
        let mut s = vec![];
        while s.len() < need { let k = rng.below(p.len()); if !s.contains(&k) { s.push(k) } }
        let Some(h) = fit(m, &s.iter().map(|k| (p[*k].0, p[*k].1, 1.)).collect::<Vec<_>>()) else { continue };
        let c = cost(&h);
        if c.is_finite() && best.is_none_or(|b| c < b.0) { best = Some((c, h)) }
    }
    let (_, mut h) = best?;
    for _ in 0..6 {
        let w: Vec<_> = p.iter().map(|x| { let e = (ap(&h, x.0) - x.1).length_squared() / (tol * tol * 2.); (x.0, x.1, if e < 1. { (1. - e) * (1. - e) } else { 0. }) }).collect();
        h = fit(m, &w).unwrap_or(h);
    }
    let ok: Vec<bool> = p.iter().map(|x| (ap(&h, x.0) - x.1).length() < tol).collect();
    Some((h, ok))
}
pub fn inside(poly: &[[f64; 2]], p: DVec2) -> bool {
    let mut c = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p.y) != (b[1] > p.y) && p.x < (b[0] - a[0]) * (p.y - a[1]) / (b[1] - a[1]) + a[0] { c = !c }
        j = i;
    }
    c
}

struct Anchor {
    img: Pyr,
    /// Homografi frame acuan utama → frame jangkar ini.
    h: DMat3,
}
pub struct Tracker {
    motion: Motion,
    poly: Vec<[f64; 2]>,
    prev: Pyr,
    /// Frame acuan utama → frame terakhir.
    pub h: DMat3,
    anchor: Anchor,
    since: usize,
}
pub struct Step {
    pub h: DMat3,
    /// Mutu 0..1; di bawah 0,5 berarti hasilnya meragukan.
    pub score: f64,
}
impl Tracker {
    /// `poly` = batas bidang pada frame acuan, dalam piksel gambar.
    pub fn new(img: Pyr, poly: Vec<[f64; 2]>, motion: Motion) -> Tracker {
        Tracker { motion, poly, prev: img.clone(), h: DMat3::IDENTITY, anchor: Anchor { img, h: DMat3::IDENTITY }, since: 0 }
    }
    fn region(&self, h: &DMat3) -> Vec<[f64; 2]> {
        self.poly.iter().map(|p| ap(h, DVec2::from_array(*p)).to_array()).collect()
    }
    pub fn step(&mut self, cur: Pyr) -> Option<Step> {
        let area = self.region(&self.h);
        if !area.iter().flatten().all(|v| v.is_finite() && v.abs() < 1e5) { return None }
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        area.iter().for_each(|p| (0..2).for_each(|i| { lo[i] = lo[i].min(p[i]); hi[i] = hi[i].max(p[i]) }));
        let size = ((hi[0] - lo[0]) * (hi[1] - lo[1])).max(1.).sqrt();
        let ok = |x: f32, y: f32| (x as f64) >= lo[0] && (x as f64) <= hi[0] && inside(&area, DVec2::new(x as f64, y as f64));
        let pts = corners(&self.prev.0[0], 220, (size / 22.).clamp(4., 18.) as f32, &ok, &[]);
        let r = if size < 60. { 6 } else { 9 };
        let q = track(&self.prev, &cur, &pts.iter().map(|p| (*p, *p)).collect::<Vec<_>>(), r, 0.8);
        let pair: Vec<(DVec2, DVec2)> = pts.iter().zip(q).filter_map(|(p, q)| q.map(|q| (DVec2::new(p[0] as f64, p[1] as f64), DVec2::new(q[0] as f64, q[1] as f64)))).collect();
        // Bidang dengan sedikit fitur memakai model gerak yang lebih sederhana untuk tebakan awal.
        let m = match (self.motion, pair.len()) { (_, 0..=3) => Motion::Translate, (Motion::Perspective, 4..=9) => Motion::Similarity, (Motion::Affine, 4..=6) => Motion::Similarity, (m, _) => m };
        let mut feat = 0.;
        let mut h = self.h;
        if let Some((d, ok)) = robust(m, &pair, 1.5) {
            feat = ok.iter().filter(|v| **v).count() as f64 / pts.len().max(8) as f64;
            h = norm(d * self.h);
        }
        // Penyelarasan langsung terhadap jangkar menghapus kesalahan yang menumpuk.
        let rel = norm(h * self.anchor.h.inverse());
        let a = self.region(&self.anchor.h);
        let before = photometric(&self.anchor.img, &cur, &rel, &a);
        let (rf, after) = align(&self.anchor.img, &cur, rel, &a, self.motion);
        let mut score = before;
        if after >= before - 0.002 && after > 0.35 {
            h = norm(rf * self.anchor.h);
            score = after;
        }
        self.since += 1;
        let good = score.max((feat * 0.9).min(0.85));
        if good < 0.25 || !h.is_finite() || h.determinant() <= 1e-6 { return None }
        self.h = h;
        // Rupa yang sudah jauh berubah butuh jangkar baru; selama masih mirip, jangkar lama dipertahankan.
        if score < 0.72 && self.since > 4 && feat > 0.45 {
            self.anchor = Anchor { img: cur.clone(), h };
            self.since = 0;
        }
        self.prev = cur;
        Some(Step { h, score: good })
    }
}
fn grid(poly: &[[f64; 2]], w: usize, h: usize, n: usize, l: usize) -> Vec<[f32; 2]> {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    poly.iter().for_each(|p| (0..2).for_each(|i| { lo[i] = lo[i].min(p[i]); hi[i] = hi[i].max(p[i]) }));
    let k = (1u32 << l) as f64;
    let (lo, hi) = ([lo[0].max(1.), lo[1].max(1.)], [hi[0].min(w as f64 - 2.), hi[1].min(h as f64 - 2.)]);
    let st = (((hi[0] - lo[0]) * (hi[1] - lo[1])).max(1.) / n as f64).sqrt().max(k);
    let mut v = vec![];
    let mut y = lo[1] + st / 2.;
    while y <= hi[1] {
        let mut x = lo[0] + st / 2.;
        while x <= hi[0] {
            if inside(poly, DVec2::new(x, y)) { v.push([x as f32, y as f32]) }
            x += st;
        }
        y += st;
    }
    v
}
/// Kemiripan tekstur (korelasi tahan pencilan) antara acuan dan frame yang dipetakan.
fn photometric(a: &Pyr, b: &Pyr, h: &DMat3, poly: &[[f64; 2]]) -> f64 {
    let l = 1.min(a.0.len() - 1);
    let mut v: Vec<(f32, f32)> = grid(poly, a.w(), a.h(), 2500, l).into_iter().filter_map(|p| {
        let q = ap(h, DVec2::new(p[0] as f64, p[1] as f64));
        (q.x > 1. && q.y > 1. && q.x < b.w() as f64 - 2. && q.y < b.h() as f64 - 2.).then(|| (a.0[l].sample(down(p[0], l), down(p[1], l)), b.0[l].sample(down(q.x as f32, l), down(q.y as f32, l))))
    }).collect();
    if v.len() < 20 { return 0. }
    // Sepertiga terburuk boleh tertutup benda lain.
    let c = |v: &[(f32, f32)]| {
        let n = v.len() as f64;
        let (ma, mb) = (v.iter().map(|x| x.0 as f64).sum::<f64>() / n, v.iter().map(|x| x.1 as f64).sum::<f64>() / n);
        let (mut aa, mut bb, mut ab) = (1e-9, 1e-9, 0.);
        for x in v { let (p, q) = (x.0 as f64 - ma, x.1 as f64 - mb); aa += p * p; bb += q * q; ab += p * q }
        (ab / (aa * bb).sqrt(), (bb / aa).sqrt(), ma, mb)
    };
    let (_, g, ma, mb) = c(&v);
    let e = |x: &(f32, f32)| ((x.0 as f64 - ma) * g - (x.1 as f64 - mb)).abs();
    v.sort_by(|x, y| e(x).total_cmp(&e(y)));
    v.truncate((v.len() * 7).div_ceil(10));
    c(&v).0.max(0.)
}
fn align(a: &Pyr, b: &Pyr, h0: DMat3, poly: &[[f64; 2]], m: Motion) -> (DMat3, f64) {
    let mut h = h0;
    let n = match m { Motion::Translate => 2, Motion::Similarity => 4, Motion::Affine => 6, Motion::Perspective => 8 };
    let c = poly.iter().map(|p| DVec2::from_array(*p)).sum::<DVec2>() / poly.len().max(1) as f64;
    let sc = poly.iter().map(|p| (DVec2::from_array(*p) - c).length()).fold(1., f64::max);
    // Parameter bekerja di ruang acuan ternormalisasi supaya persamaannya seimbang.
    let nm = DMat3::from_cols_array(&[1. / sc, 0., 0., 0., 1. / sc, 0., -c.x / sc, -c.y / sc, 1.]);
    let inv = nm.inverse();
    let top = (((sc / 12.).max(1.)).log2() as usize).min(a.0.len() - 1).min(2);
    for l in (0..=top).rev() {
        let (ga, gb) = (&a.0[l], &b.0[l]);
        let k = 1. / (1u32 << l) as f64;
        let g: Vec<(DVec2, f32)> = grid(poly, a.w(), a.h(), 5000, l).into_iter().map(|p| (ap(&nm, DVec2::new(p[0] as f64, p[1] as f64)), ga.sample(down(p[0], l), down(p[1], l)))).collect();
        if g.len() < 30 { continue }
        let (mut gain, mut bias) = (1f64, 0f64);
        for it in 0..14 {
            let hn = h * inv;
            let s: Vec<(DVec2, DVec2, f64, f64, f64, f64, f64)> = g.iter().filter_map(|(p, i0)| {
                let v = hn * DVec3::new(p.x, p.y, 1.);
                if v.z <= 1e-6 { return None }
                let q = DVec2::new(v.x / v.z, v.y / v.z);
                if q.x < 1. || q.y < 1. || q.x > b.w() as f64 - 2. || q.y > b.h() as f64 - 2. { return None }
                let (i, gx, gy) = gb.grad(down(q.x as f32, l), down(q.y as f32, l));
                Some((*p, q, v.z, *i0 as f64, i as f64, gx as f64 * k, gy as f64 * k))
            }).collect();
            if s.len() < 30 { return (h, 0.) }
            let mut e: Vec<f64> = s.iter().map(|x| (x.4 - gain * x.3 - bias).abs()).collect();
            let sg = (crate::la::median(&mut e) * 1.4826).max(0.006) * 4.;
            let nn = n + 2;
            let (mut ata, mut atb) = (vec![0.; nn * nn], vec![0.; nn]);
            for (p, _, z, i0, i, gx, gy) in &s {
                let r = i - gain * i0 - bias;
                let w = 1. - (r / sg).powi(2);
                if w <= 0. { continue }
                let w = w * w;
                // d(H(I+Δ)p): turunan terhadap Δ di ruang acuan.
                let dv = |e: DVec3| { let u = hn * e; (gx * u.x + gy * u.y) / z - (gx * (hn.row(0).dot(DVec3::new(p.x, p.y, 1.))) + gy * (hn.row(1).dot(DVec3::new(p.x, p.y, 1.)))) * u.z / (z * z) };
                let mut j = [0f64; 10];
                let (ex, ey, ez) = (dv(DVec3::X), dv(DVec3::Y), dv(DVec3::Z));
                match m {
                    Motion::Translate => { j[0] = ex; j[1] = ey }
                    Motion::Similarity => { j[0] = ex * p.x + ey * p.y; j[1] = -ex * p.y + ey * p.x; j[2] = ex; j[3] = ey }
                    _ => { j[0] = ex * p.x; j[1] = ex * p.y; j[2] = ex; j[3] = ey * p.x; j[4] = ey * p.y; j[5] = ey; if n == 8 { j[6] = ez * p.x; j[7] = ez * p.y } }
                }
                j[n] = -i0;
                j[n + 1] = -1.;
                for a in 0..nn { atb[a] -= w * j[a] * r; for b in 0..=a { ata[a * nn + b] += w * j[a] * j[b] } }
            }
            for a in 0..nn { for b in 0..a { ata[b * nn + a] = ata[a * nn + b] } ata[a * nn + a] = ata[a * nn + a] * (1. + 1e-4) + 1e-9 }
            if !cholesky(&mut ata, nn, &mut atb) { break }
            let d = &atb;
            let dl = match m {
                Motion::Translate => [0., 0., d[0], 0., 0., d[1], 0., 0.],
                Motion::Similarity => [d[0], -d[1], d[2], d[1], d[0], d[3], 0., 0.],
                Motion::Affine => [d[0], d[1], d[2], d[3], d[4], d[5], 0., 0.],
                Motion::Perspective => [d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]],
            };
            if dl.iter().any(|v| v.abs() > 0.5) { break }
            let dm = DMat3::from_cols_array(&[1. + dl[0], dl[3], dl[6], dl[1], 1. + dl[4], dl[7], dl[2], dl[5], 1.]);
            h = norm(hn * dm * nm);
            gain += d[n];
            bias += d[n + 1];
            if it > 2 && dl.iter().map(|v| v.abs()).fold(0., f64::max) * sc < 0.004 { break }
        }
    }
    let s = photometric(a, b, &h, poly);
    (h, s)
}
/// Perkecil bila gambar terlalu besar; kembalikan juga skalanya.
pub fn work(g: Gray, max: usize) -> (Gray, f64) {
    let mut g = g;
    let mut k = 1.;
    while g.w.max(g.h) > max {
        g = g.half();
        k /= 2.;
    }
    (g, k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flow::tests::tex;
    #[test]
    fn follows_perspective_with_occluder_and_light_change() {
        let quad = [[90., 60.], [250., 70.], [240., 190.], [80., 180.]];
        // Gerak sebenarnya: perspektif yang makin miring, bergeser, dan berputar.
        let truth = |f: f64| {
            let to: Vec<(DVec2, DVec2, f64)> = quad.iter().enumerate().map(|(i, q)| {
                let s = [[1.2, 0.8], [1.9, 1.5], [0.7, 0.4], [1.4, -0.9]][i];
                (DVec2::from_array(*q), DVec2::new(q[0] + s[0] * f + 6. * (f * 0.2).sin(), q[1] + s[1] * f), 1.)
            }).collect();
            fit(Motion::Perspective, &to).unwrap()
        };
        let frame = |f: f64| {
            let inv = truth(f).inverse();
            Pyr::new(Gray::from_fn(400, 300, |x, y| {
                let p = DVec2::new(x as f64, y as f64);
                let q = ap(&inv, p);
                // Tangan yang lewat di depan bidang.
                if (p - DVec2::new(40. + f * 9., 130.)).length() < 26. { return 0.9 }
                let v = if inside(&quad, q) { tex(q.x as f32 * 1.3, q.y as f32 * 1.3) } else { tex(x as f32 + 500., y as f32 + 90. - f as f32) };
                v * (1. - 0.006 * f as f32) + 0.002 * f as f32
            }), 24)
        };
        let mut t = Tracker::new(frame(0.), quad.to_vec(), Motion::Perspective);
        let mut worst = 0f64;
        for f in 1..=40 {
            let s = t.step(frame(f as f64)).expect("bidang tetap terlacak");
            let w = truth(f as f64);
            for q in quad { worst = worst.max((ap(&s.h, DVec2::from_array(q)) - ap(&w, DVec2::from_array(q))).length()) }
        }
        assert!(worst < 0.8, "meleset {worst} piksel");
    }
}
