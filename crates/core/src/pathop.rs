//! Menyunting path yang sudah jadi: tambah, hapus, dan ubah titik, titik awal, arah, RotoBezier, dan transform bebas.
use crate::value::{cubic, BPath, BPt, KAPPA};
type V2 = [f64; 2];
fn mix(a: V2, b: V2, t: f64) -> V2 { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] }
fn sub(a: V2, b: V2) -> V2 { [a[0] - b[0], a[1] - b[1]] }

/// Tempat terdekat pada garis path: (segmen, parameter 0..1, jarak).
pub fn nearest(b: &BPath, q: V2) -> Option<(usize, f64, f64)> {
    let d = |s: &[V2; 4], t: f64| { let p = cubic(s, t); (p[0] - q[0]).hypot(p[1] - q[1]) };
    b.segments().iter().enumerate().map(|(i, s)| {
        let k = (0..=32).min_by(|a, b| d(s, *a as f64 / 32.).total_cmp(&d(s, *b as f64 / 32.))).unwrap_or(0) as f64 / 32.;
        let (mut lo, mut hi) = ((k - 1. / 32.).max(0.), (k + 1. / 32.).min(1.));
        for _ in 0..24 { let (a, z) = (lo + (hi - lo) / 3., hi - (hi - lo) / 3.); if d(s, a) < d(s, z) { hi = z } else { lo = a } }
        let t = (lo + hi) / 2.;
        (i, t, d(s, t))
    }).min_by(|a, b| a.2.total_cmp(&b.2))
}
/// Titik baru pada segmen `i` tanpa mengubah bentuknya. Mengembalikan nomor titik itu.
pub fn insert(b: &mut BPath, i: usize, t: f64) -> Option<usize> {
    let s = *b.segments().get(i)?;
    let n = b.pts.len();
    let straight = b.pts[i].o == [0.; 2] && b.pts[(i + 1) % n].i == [0.; 2];
    if straight { b.pts.insert(i + 1, { let p = mix(s[0], s[3], t); BPt::corner(p[0], p[1]) }); return Some(i + 1) }
    let (a, m, c) = (mix(s[0], s[1], t), mix(s[1], s[2], t), mix(s[2], s[3], t));
    let (d, e) = (mix(a, m, t), mix(m, c, t));
    let p = mix(d, e, t);
    b.pts[i].o = sub(a, s[0]);
    b.pts[(i + 1) % n].i = sub(c, s[3]);
    b.pts.insert(i + 1, BPt { p, i: sub(d, p), o: sub(e, p) });
    Some(i + 1)
}
/// Buang titik; paling sedikit dua titik tersisa.
pub fn remove(b: &mut BPath, idx: &[usize]) -> bool {
    if b.pts.len() < idx.len() + 2 { return false }
    let mut k = 0;
    b.pts.retain(|_| { k += 1; !idx.contains(&(k - 1)) });
    true
}
/// Tangen halus yang mengikuti dua tetangganya.
pub fn auto(b: &BPath, i: usize) -> (V2, V2) {
    let n = b.pts.len();
    let (p, a, z) = (b.pts[i].p, if i > 0 || b.closed { Some(b.pts[(i + n - 1) % n].p) } else { None }, if i + 1 < n || b.closed { Some(b.pts[(i + 1) % n].p) } else { None });
    let (Some(a), Some(z)) = (a, z) else { return ([0.; 2], [0.; 2]) };
    let (da, dz, d) = ((p[0] - a[0]).hypot(p[1] - a[1]), (z[0] - p[0]).hypot(z[1] - p[1]), (z[0] - a[0]).hypot(z[1] - a[1]).max(1e-9));
    let u = [(z[0] - a[0]) / d, (z[1] - a[1]) / d];
    ([-u[0] * da / 3., -u[1] * da / 3.], [u[0] * dz / 3., u[1] * dz / 3.])
}
pub fn is_corner(k: &BPt) -> bool { k.i == [0.; 2] && k.o == [0.; 2] }
/// Sudut menjadi lengkung dan sebaliknya.
pub fn convert(b: &mut BPath, idx: &[usize]) {
    let smooth = idx.iter().any(|i| b.pts.get(*i).is_some_and(is_corner));
    for &i in idx { if i < b.pts.len() { let (a, z) = if smooth { auto(b, i) } else { ([0.; 2], [0.; 2]) }; b.pts[i].i = a; b.pts[i].o = z } }
}
/// Semua gagang dihitung sendiri dari letak titiknya.
pub fn rotobezier(b: &mut BPath) { let t: Vec<_> = (0..b.pts.len()).map(|i| auto(b, i)).collect(); for (k, t) in b.pts.iter_mut().zip(t) { k.i = t.0; k.o = t.1 } }
pub fn set_first(b: &mut BPath, i: usize) { if b.closed && i < b.pts.len() { b.pts.rotate_left(i) } }
pub fn reverse(b: &mut BPath) { b.pts.reverse(); for k in &mut b.pts { std::mem::swap(&mut k.i, &mut k.o) } if b.closed && !b.pts.is_empty() { b.pts.rotate_right(1) } }
/// Kotak titik terpilih (semua bila kosong), beserta lengkungnya bila semua dipilih.
pub fn bounds(b: &BPath, idx: &[usize]) -> Option<[f64; 4]> {
    let v: Vec<V2> = if idx.is_empty() || idx.len() == b.pts.len() { b.flatten(16) } else { idx.iter().filter_map(|i| b.pts.get(*i)).map(|k| k.p).collect() };
    v.iter().fold(None, |r: Option<[f64; 4]>, p| Some(match r { None => [p[0], p[1], p[0], p[1]], Some(r) => [r[0].min(p[0]), r[1].min(p[1]), r[2].max(p[0]), r[3].max(p[1])] }))
}
/// Terapkan skala, putaran (radian), dan geseran di sekitar `c` pada titik terpilih.
pub fn transform(b: &mut BPath, idx: &[usize], c: V2, s: V2, r: f64, d: V2) {
    let (sn, cs) = r.sin_cos();
    let lin = |v: V2| { let v = [v[0] * s[0], v[1] * s[1]]; [v[0] * cs - v[1] * sn, v[0] * sn + v[1] * cs] };
    for (i, k) in b.pts.iter_mut().enumerate() {
        if !idx.is_empty() && !idx.contains(&i) { continue }
        let p = lin(sub(k.p, c));
        *k = BPt { p: [p[0] + c[0] + d[0], p[1] + c[1] + d[1]], i: lin(k.i), o: lin(k.o) };
    }
}
/// Rectangle, Ellipse, atau Polystar sebagai path biasa.
pub fn from_shape(kind: &str, n: &dyn Fn(&str) -> f64, v: &dyn Fn(&str) -> V2) -> Option<BPath> {
    let c = v("position");
    Some(match kind {
        "shape.ellipse" => { let s = v("size"); BPath::ellipse(c[0], c[1], s[0].abs() / 2., s[1].abs() / 2.) }
        "shape.rect" => {
            let s = v("size"); let (w, h) = (s[0].abs(), s[1].abs()); let (x, y) = (c[0] - w / 2., c[1] - h / 2.);
            let r = n("round").clamp(0., w.min(h) / 2.);
            if r < 1e-6 { BPath::rect(x, y, w, h) } else {
                let k = r * KAPPA; let z = [0.; 2]; let q = |x, y, i, o| BPt { p: [x, y], i, o };
                BPath { closed: true, pts: vec![q(x + r, y, [-k, 0.], z), q(x + w - r, y, z, [k, 0.]), q(x + w, y + r, [0., -k], z), q(x + w, y + h - r, z, [0., k]), q(x + w - r, y + h, [k, 0.], z), q(x + r, y + h, z, [-k, 0.]), q(x, y + h - r, [0., k], z), q(x, y + r, z, [0., -k])] }
            }
        }
        "shape.star" => {
            let star = n("type") < 0.5; let m = n("points").clamp(3., 200.).round() as usize * if star { 2 } else { 1 };
            BPath { closed: true, pts: (0..m).map(|i| {
                let inner = star && i % 2 == 1;
                let (r, q) = if inner { (n("inner"), n("inner_round") / 100.) } else { (n("outer"), n("outer_round") / 100.) };
                let a = (n("rotation") - 90. + 360. * i as f64 / m as f64).to_radians();
                let h = r * q * (std::f64::consts::TAU / m as f64 / 4.).tan() * 4. / 3.;
                let t = [-a.sin() * h, a.cos() * h];
                BPt { p: [c[0] + a.cos() * r, c[1] + a.sin() * r], i: [-t[0], -t[1]], o: t }
            }).collect() }
        }
        _ => return None,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn titik_baru_tidak_mengubah_bentuk() {
        let a = BPath::ellipse(100., 80., 60., 40.);
        let mut b = a.clone();
        let (i, t, _) = nearest(&b, [150., 110.]).unwrap();
        assert_eq!(insert(&mut b, i, t), Some(i + 1));
        assert_eq!(b.pts.len(), 5);
        for p in b.flatten(20) { assert!(nearest(&a, p).unwrap().2 < 0.01) }
        // Segmen penutup juga bisa dibelah.
        let mut r = BPath::rect(0., 0., 10., 10.);
        insert(&mut r, 3, 0.5);
        assert_eq!(r.pts[4].p, [0., 5.]);
        assert!(remove(&mut r, &[4]) && r == BPath::rect(0., 0., 10., 10.));
        assert!(!remove(&mut r, &[0, 1, 2]));
    }
    #[test]
    fn arah_awal_dan_transform() {
        let a = BPath::ellipse(0., 0., 10., 20.);
        let mut b = a.clone();
        reverse(&mut b);
        assert_eq!(b.pts[0].p, a.pts[0].p);
        reverse(&mut b);
        assert_eq!(a, b);
        set_first(&mut b, 2);
        assert_eq!(b.pts[0], a.pts[2]);
        transform(&mut b, &[], [0., 0.], [2., 1.], std::f64::consts::FRAC_PI_2, [5., 0.]);
        let r = bounds(&b, &[]).unwrap();
        assert!((r[0] + 15.).abs() < 0.1 && (r[2] - 25.).abs() < 0.1 && (r[3] - 20.).abs() < 0.1, "{r:?}");
        let mut q = BPath::rect(0., 0., 10., 10.);
        convert(&mut q, &[0]);
        assert!(!is_corner(&q.pts[0]) && is_corner(&q.pts[1]));
        convert(&mut q, &[0]);
        assert_eq!(q, BPath::rect(0., 0., 10., 10.));
    }
}
