//! Bantuan keyframe: Smoother, Wiggler, Motion Sketch, dan Mask Interpolation. Murni terhadap model.
use crate::anim::{Handle, Interp, Key, Prop};
use crate::noise::{hash, noise1, rnd};
use crate::value::{BPath, BPt, Value};

fn dist(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum::<f64>().sqrt()
}
/// Indeks titik yang harus dipertahankan supaya garis lurus antartitik meleset paling banyak `tol`.
fn keep(t: &[f64], v: &[Vec<f64>], tol: f64) -> Vec<usize> {
    let mut on = vec![false; t.len()];
    if t.is_empty() { return vec![] }
    (on[0], on[t.len() - 1]) = (true, true);
    let mut st = vec![(0, t.len() - 1)];
    while let Some((a, z)) = st.pop() {
        let mut far = (0., a);
        for i in a + 1..z {
            let k = (t[i] - t[a]) / (t[z] - t[a]).max(1e-12);
            let l: Vec<f64> = v[a].iter().zip(&v[z]).map(|(a, z)| a + (z - a) * k).collect();
            let d = dist(&v[i], &l);
            if d > far.0 { far = (d, i) }
        }
        if far.0 > tol { on[far.1] = true; st.push((a, far.1)); st.push((far.1, z)) }
    }
    on.iter().enumerate().filter(|x| *x.1).map(|x| x.0).collect()
}
/// Gagang Bezier yang menyambung mulus melewati tiap keyframe di `i0..=i1`.
fn flow(p: &mut Prop, i0: usize, i1: usize) {
    let n = p.keys.len();
    let c: Vec<(f64, Vec<f64>)> = p.keys.iter().map(|k| (k.t, k.v.comps())).collect();
    for i in i0..=i1.min(n - 1) {
        // Kemiringan dari tetangga; di ujung dan di puncak geraknya dibiarkan datar.
        for out in [false, true] {
            let (a, b) = if out { (i, i + 1) } else { (i.wrapping_sub(1), i) };
            if b >= n || a >= n { continue }
            let (dt, big) = (c[b].0 - c[a].0, (0..c[a].1.len()).max_by(|x, y| (c[b].1[*x] - c[a].1[*x]).abs().total_cmp(&(c[b].1[*y] - c[a].1[*y]).abs())).unwrap_or(0));
            let dv = c[b].1[big] - c[a].1[big];
            let s = if i == 0 || i + 1 >= n { dv / dt.max(1e-9) } else {
                let (u, w) = ((c[i].1[big] - c[i - 1].1[big]) / (c[i].0 - c[i - 1].0).max(1e-9), (c[i + 1].1[big] - c[i].1[big]) / (c[i + 1].0 - c[i].0).max(1e-9));
                if u * w <= 0. { 0. } else { 2. * u * w / (u + w) }
            };
            let h = Handle { x: 1. / 3., y: if dv.abs() < 1e-9 { 1. / 3. } else { (s * dt / 3. / dv).clamp(0., 3.) } };
            if out { p.keys[i].hout = h } else { p.keys[i].hin = h }
        }
        if i < i1 || i1 + 1 < n { p.keys[i].interp = Interp::Bezier }
    }
}
/// Smoother: kurangi keyframe di antara yang dipilih, lalu haluskan. Kembaliannya jumlah yang dibuang.
pub fn smoother(p: &mut Prop, sel: &[usize], tol: f64) -> usize {
    let (Some(a), Some(z)) = (sel.iter().copied().min(), sel.iter().copied().max()) else { return 0 };
    if z >= p.keys.len() || z - a < 2 { return 0 }
    let (t, v): (Vec<f64>, Vec<Vec<f64>>) = p.keys[a..=z].iter().map(|k| (k.t, k.v.comps())).unzip();
    if v[0].is_empty() { return 0 }
    let k = keep(&t, &v, tol.max(0.));
    let old = p.keys.len();
    let mut i = 0;
    p.keys.retain(|_| { let j = i; i += 1; j < a || j > z || k.contains(&(j - a)) });
    let end = a + k.len() - 1;
    flow(p, a, end);
    if p.spatial() { p.keys[a..=end].iter_mut().for_each(|k| { k.smooth = true; (k.ti, k.to) = (None, None) }) }
    p.retime();
    old - p.keys.len()
}
/// Wiggler: keyframe acak `freq` per detik di antara yang dipilih. `dims`: 0 satu sumbu X, 1 satu sumbu Y, 2 semua sama, 3 semua sendiri-sendiri.
pub fn wiggler(p: &mut Prop, sel: &[usize], freq: f64, mag: f64, jagged: bool, dims: usize, seed: u64) -> usize {
    let (Some(a), Some(z)) = (sel.iter().filter_map(|i| p.keys.get(*i)).map(|k| k.t).reduce(f64::min), sel.iter().filter_map(|i| p.keys.get(*i)).map(|k| k.t).reduce(f64::max)) else { return 0 };
    let n = ((z - a) * freq.clamp(0.1, 120.)).floor() as usize;
    if n < 2 || p.value.comps().is_empty() { return 0 }
    let src = p.clone();
    for i in 1..n {
        let t = a + (z - a) * i as f64 / n as f64;
        let base = src.at(t);
        let r = |d: u64| if jagged { rnd(hash(seed ^ (i as u64) << 8 ^ d), 1) * 2. - 1. } else { noise1(i as f64 * 0.63 + d as f64 * 97.3, seed) * 1.5 };
        let v: Vec<f64> = base.comps().iter().enumerate().map(|(d, x)| x + mag * match dims { 0 => if d == 0 { r(0) } else { 0. }, 1 => if d == 1 { r(0) } else { 0. }, 2 => r(0), _ => r(d as u64) }).collect();
        let k = p.set_key(t, base.with_comps(&v));
        if let Some(k) = p.keys.get_mut(k) { k.interp = Interp::Linear; if !jagged { k.smooth = true } }
    }
    n - 1
}
/// Coretan tangan menjadi path mulus dengan titik sesedikit mungkin.
pub fn trace(q: &[[f64; 2]], tol: f64) -> BPath {
    let mut q = q.to_vec();
    q.dedup();
    let v: Vec<Vec<f64>> = q.iter().map(|p| p.to_vec()).collect();
    let k: Vec<[f64; 2]> = keep_line(&v, tol).into_iter().map(|i| q[i]).collect();
    let n = k.len();
    BPath { closed: false, pts: (0..n).map(|i| {
        if i == 0 || i + 1 == n { return BPt::corner(k[i][0], k[i][1]) }
        let (a, c, b) = (k[i - 1], k[i], k[i + 1]);
        let (da, db) = (dist(&a, &c), dist(&c, &b));
        let d = [b[0] - a[0], b[1] - a[1]];
        let l = dist(&d, &[0.; 2]).max(1e-9);
        // Belokan tajam tetap tajam.
        let turn = ((c[0] - a[0]) * (b[0] - c[0]) + (c[1] - a[1]) * (b[1] - c[1])) / (da * db).max(1e-12);
        if turn < 0.25 { return BPt::corner(c[0], c[1]) }
        BPt { p: c, i: [-d[0] / l * da / 3., -d[1] / l * da / 3.], o: [d[0] / l * db / 3., d[1] / l * db / 3.] }
    }).collect() }
}
/// Seperti `keep`, tetapi jaraknya diukur tegak lurus terhadap garis, tanpa waktu.
fn keep_line(v: &[Vec<f64>], tol: f64) -> Vec<usize> {
    if v.is_empty() { return vec![] }
    let mut on = vec![false; v.len()];
    (on[0], on[v.len() - 1]) = (true, true);
    let mut st = vec![(0, v.len() - 1)];
    while let Some((a, z)) = st.pop() {
        let d = [v[z][0] - v[a][0], v[z][1] - v[a][1]];
        let l = (d[0] * d[0] + d[1] * d[1]).max(1e-12);
        let mut far = (0., a);
        for i in a + 1..z {
            let e = [v[i][0] - v[a][0], v[i][1] - v[a][1]];
            let k = ((e[0] * d[0] + e[1] * d[1]) / l).clamp(0., 1.);
            let x = dist(&e, &[d[0] * k, d[1] * k]);
            if x > far.0 { far = (x, i) }
        }
        if far.0 > tol { on[far.1] = true; st.push((a, far.1)); st.push((far.1, z)) }
    }
    on.iter().enumerate().filter(|x| *x.1).map(|x| x.0).collect()
}
/// Keyframe End 0 sampai 100% mengikuti kecepatan tangan: `rec` = (waktu, panjang yang sudah tergambar).
pub fn write_on(p: &mut Prop, rec: &[(f64, f64)]) {
    let Some(z) = rec.last().map(|r| r.1).filter(|z| *z > 1e-9) else { return };
    let (t, v): (Vec<f64>, Vec<Vec<f64>>) = rec.iter().map(|r| (r.0, vec![r.1 / z * 100.])).unzip();
    for i in keep(&t, &v, 1.5) { p.set_key(t[i], Value::Num(v[i][0])); }
}
/// Motion Sketch: rekaman (waktu lokal, posisi) menjadi keyframe posisi.
pub fn sketch(p: &mut Prop, rec: &[(f64, [f64; 3])], tol: f64) -> usize {
    if rec.len() < 2 { return 0 }
    let (a, z) = (rec[0].0, rec[rec.len() - 1].0);
    p.join();
    p.expr = None;
    p.keys.retain(|k| k.t < a - 1e-6 || k.t > z + 1e-6);
    let (t, v): (Vec<f64>, Vec<Vec<f64>>) = rec.iter().map(|r| (r.0, r.1.to_vec())).unzip();
    let k = keep(&t, &v, tol.max(0.01));
    for i in &k { let mut q = Key::new(t[*i], Value::V3(rec[*i].1)); q.smooth = tol > 0.01; p.keys.push(q) }
    p.sort_keys();
    p.retime();
    k.len()
}
/// Titik dengan jarak sama di sepanjang path.
fn even(b: &BPath, n: usize) -> Vec<[f64; 2]> {
    let mut q = b.flatten(24);
    if b.closed { if let Some(f) = q.first().copied() { q.push(f) } }
    if q.len() < 2 { return vec![q.first().copied().unwrap_or([0.; 2]); n] }
    let mut s = vec![0.];
    for w in q.windows(2) { s.push(s[s.len() - 1] + dist(&w[0], &w[1])) }
    let total = s[s.len() - 1].max(1e-9);
    (0..n).map(|i| {
        let d = total * i as f64 / if b.closed { n } else { n - 1 } as f64;
        let j = s.partition_point(|x| *x <= d).clamp(1, s.len() - 1);
        let k = (d - s[j - 1]) / (s[j] - s[j - 1]).max(1e-9);
        [q[j - 1][0] + (q[j][0] - q[j - 1][0]) * k, q[j - 1][1] + (q[j][1] - q[j - 1][1]) * k]
    }).collect()
}
/// Mask Interpolation: peralihan dua path dengan jumlah titik berbeda; titiknya dipasangkan menurut letak, bukan nomor.
pub fn morph(a: &BPath, b: &BPath, n: usize) -> impl Fn(f64) -> BPath {
    let n = n.clamp(8, 400);
    let (p, mut q) = (even(a, n), even(b, n));
    let area = |v: &[[f64; 2]]| (0..v.len()).map(|i| { let (a, b) = (v[i], v[(i + 1) % v.len()]); a[0] * b[1] - b[0] * a[1] }).sum::<f64>();
    if a.closed && b.closed {
        if area(&p) * area(&q) < 0. { q.reverse() }
        let mid = |v: &[[f64; 2]]| { let s = v.iter().fold([0.; 2], |a, q| [a[0] + q[0], a[1] + q[1]]); [s[0] / n as f64, s[1] / n as f64] };
        let (ca, cb) = (mid(&p), mid(&q));
        // Putaran awal yang membuat total perpindahan paling kecil.
        let cost = |k: usize| (0..n).map(|i| { let (x, y) = (p[i], q[(i + k) % n]); let d = [x[0] - ca[0] - y[0] + cb[0], x[1] - ca[1] - y[1] + cb[1]]; d[0] * d[0] + d[1] * d[1] }).sum::<f64>();
        let k = (0..n).min_by(|x, y| cost(*x).total_cmp(&cost(*y))).unwrap_or(0);
        q.rotate_left(k);
    }
    let closed = a.closed;
    move |u: f64| {
        let v: Vec<[f64; 2]> = p.iter().zip(&q).map(|(a, b)| [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u]).collect();
        // Garis singgung dari tetangga supaya lengkungnya tetap mulus; di sudut tajam dibiarkan lurus.
        BPath { closed, pts: (0..n).map(|i| {
            let (a, c, b) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
            let (d, e) = ([c[0] - a[0], c[1] - a[1]], [b[0] - c[0], b[1] - c[1]]);
            let cos = (d[0] * e[0] + d[1] * e[1]) / (dist(&d, &[0.; 2]) * dist(&e, &[0.; 2])).max(1e-9);
            if cos < 0.75 || !closed && (i == 0 || i == n - 1) { return BPt::corner(c[0], c[1]) }
            let t = [(b[0] - a[0]) / 6., (b[1] - a[1]) / 6.];
            BPt { p: c, i: [-t[0], -t[1]], o: t }
        }).collect() }
    }
}
/// Keyframe peralihan di antara keyframe path yang dipilih. Kembaliannya jumlah keyframe baru.
pub fn tween(p: &mut Prop, sel: &[usize], rate: f64, n: usize) -> usize {
    let mut add: Vec<Key> = vec![];
    let old = p.keys.len();
    for w in sel.windows(2).rev() {
        if w[1] != w[0] + 1 { continue }
        let (Some(a), Some(z)) = (p.keys.get(w[0]), p.keys.get(w[1])) else { continue };
        let (Value::Path(x), Value::Path(y)) = (&a.v, &z.v) else { continue };
        let m = ((z.t - a.t) * rate).round() as usize;
        if m < 2 { continue }
        let (f, t0, dt) = (morph(x, y, n), a.t, (z.t - a.t) / m as f64);
        // Keyframe asli tetap utuh; peralihan di antaranya ditahan supaya jumlah titik yang berbeda tidak saling bercampur.
        add.extend((1..m).map(|i| { let mut k = Key::new(t0 + dt * i as f64, Value::Path(f(i as f64 / m as f64))); k.interp = Interp::Hold; k }));
        p.keys[w[0]].interp = Interp::Hold;
    }
    p.keys.extend(add);
    p.sort_keys();
    p.keys.len() - old
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smoother_membuang_keyframe_tanpa_mengubah_gerak() {
        let mut p = Prop::new(1, "x", Value::Num(0.));
        for i in 0..=60 { let t = i as f64 / 30.; p.set_key(t, Value::Num((t * 2.).sin() * 100.)) ; }
        let all: Vec<usize> = (0..=60).collect();
        let n = smoother(&mut p, &all, 2.);
        assert!(n > 40, "{n} dibuang");
        for i in 0..=60 { let t = i as f64 / 30.; assert!((p.at(t).num() - (t * 2.).sin() * 100.).abs() < 5., "t {t}: {}", p.at(t).num()) }
    }
    #[test]
    fn wiggler_mengguncang_di_dalam_batas() {
        let mut p = Prop::new(1, "position", Value::V3([0.; 3]));
        p.set_key(0., Value::V3([0.; 3]));
        p.set_key(2., Value::V3([0.; 3]));
        assert_eq!(wiggler(&mut p, &[0, 1], 5., 20., true, 0, 3), 9);
        assert!(p.keys.iter().any(|k| k.v.v3()[0].abs() > 5.) && p.keys.iter().all(|k| k.v.v3()[0].abs() <= 20. && k.v.v3()[1] == 0.));
        assert_eq!((p.keys[0].v.v3(), p.keys[10].v.v3()), ([0.; 3], [0.; 3]));
    }
    #[test]
    fn mask_berbeda_jumlah_titik_tetap_mulus() {
        let (a, b) = (BPath::rect(0., 0., 100., 100.), BPath::ellipse(300., 50., 50., 50.));
        let f = morph(&a, &b, 80);
        let box_ = |p: &BPath| p.pts.iter().fold([f64::MAX, f64::MIN], |m, q| [m[0].min(q.p[0]), m[1].max(q.p[0])]);
        let (x, m, y) = (box_(&f(0.)), box_(&f(0.5)), box_(&f(1.)));
        assert!((x[0]).abs() < 2. && (x[1] - 100.).abs() < 2. && (y[0] - 250.).abs() < 2.);
        // Di tengah jalan bentuknya tidak mengempis.
        assert!((m[1] - m[0] - 100.).abs() < 6., "{m:?}");
    }
}
