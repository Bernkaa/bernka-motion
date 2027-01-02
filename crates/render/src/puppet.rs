//! Boneka: jaring segitiga mengikuti pin sekaku mungkin (as-rigid-as-possible).
use crate::buf::over;
use crate::Buf;
use rayon::prelude::*;

#[derive(Clone, Copy, Debug)]
pub struct Pin {
    pub rest: [f32; 2],
    pub pos: [f32; 2],
    /// 0 Position, 1 Starch, 2 Bend (letaknya mengikuti pin lain), 3 Advanced.
    pub kind: u8,
    pub depth: f32,
    pub radius: f32,
    /// Putaran (derajat) dan skala di sekitar pin Bend dan Advanced.
    pub turn: f32,
    pub scale: f32,
}
impl Pin {
    /// Pin ini tidak mengubah bentuk apa pun.
    pub fn idle(&self) -> bool { match self.kind { 1 => true, 2 => self.turn == 0. && self.scale == 1., 3 => self.turn == 0. && self.scale == 1. && self.pos == self.rest, _ => self.pos == self.rest } }
}
pub struct Mesh {
    pub rest: Vec<[f32; 2]>,
    pub pos: Vec<[f32; 2]>,
    /// Sudah diurutkan dari belakang ke depan.
    pub tris: Vec<[u32; 3]>,
}
/// Jaring dari alpha `b`. Semua koordinat dalam piksel layer.
fn build(b: &Buf, density: f32, expand: f32) -> Option<(Vec<[f32; 2]>, Vec<[u32; 3]>, f32)> {
    let (w, h, s) = (b.w, b.h, b.scale);
    // Citra integral alpha: menjawab "adakah isi di kotak ini" seketika.
    let mut sat = vec![0u32; (w + 1) * (h + 1)];
    let rows: Vec<Vec<u32>> = b.px.par_chunks(w).map(|r| { let mut a = 0; r.iter().map(|p| { a += (p[3] > 0.02) as u32; a }).collect() }).collect();
    for y in 0..h { for x in 0..w { sat[(y + 1) * (w + 1) + x + 1] = sat[y * (w + 1) + x + 1] + rows[y][x] } }
    let any = |x0: f32, y0: f32, x1: f32, y1: f32| {
        let f = |v: f32, m: usize| v.clamp(0., m as f32) as usize;
        let (a, c, d, e) = (f(x0.floor(), w), f(y0.floor(), h), f(x1.ceil(), w), f(y1.ceil(), h));
        d > a && e > c && sat[e * (w + 1) + d] + sat[c * (w + 1) + a] > sat[c * (w + 1) + d] + sat[e * (w + 1) + a]
    };
    let cols: Vec<usize> = (0..w).filter(|x| any(*x as f32, 0., *x as f32 + 1., h as f32)).collect();
    let rws: Vec<usize> = (0..h).filter(|y| any(0., *y as f32, w as f32, *y as f32 + 1.)).collect();
    let (x0, x1, y0, y1) = (*cols.first()? as f32, *cols.last()? as f32 + 1., *rws.first()? as f32, *rws.last()? as f32 + 1.);
    let big = (x1 - x0).max(y1 - y0) / s;
    // Ukuran sel dibulatkan bertingkat supaya jaring tidak berganti saat isinya sedikit berubah.
    let cell = 2f32.powf(((big / density.clamp(4., 100.)).max(2.).log2() * 3.).round() / 3.);
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    let e = expand + cell * 0.15;
    let gx = |v: f32| ((v + ox) / s / cell).floor() as i32;
    let (i0, i1) = (gx(x0) - (e / cell).ceil() as i32 - 1, gx(x1) + (e / cell).ceil() as i32 + 1);
    let gy = |v: f32| ((v + oy) / s / cell).floor() as i32;
    let (j0, j1) = (gy(y0) - (e / cell).ceil() as i32 - 1, gy(y1) + (e / cell).ceil() as i32 + 1);
    let nw = (i1 - i0 + 2) as usize;
    let mut id = vec![u32::MAX; nw * (j1 - j0 + 2) as usize];
    let (mut v, mut t) = (vec![], vec![]);
    for j in j0..=j1 { for i in i0..=i1 {
        let (x, y) = (i as f32 * cell, j as f32 * cell);
        if !any((x - e) * s - ox, (y - e) * s - oy, (x + cell + e) * s - ox, (y + cell + e) * s - oy) { continue }
        let mut p = |i: i32, j: i32| {
            let k = (j - j0) as usize * nw + (i - i0) as usize;
            if id[k] == u32::MAX { id[k] = v.len() as u32; v.push([i as f32 * cell, j as f32 * cell]) }
            id[k]
        };
        let (a, b, c, d) = (p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1));
        // Diagonal berselang-seling supaya lenturnya tidak condong ke satu arah.
        if (i + j) & 1 == 0 { t.push([a, b, c]); t.push([a, c, d]) } else { t.push([a, b, d]); t.push([b, c, d]) }
    } }
    (!t.is_empty()).then_some((v, t, cell))
}
pub fn solve(b: &Buf, pins: &[Pin], density: f32, expand: f32) -> Option<Mesh> {
    // Pin Bend mengikuti letak dan arah yang dibentuk pin lain, lalu menambah putaran dan skalanya sendiri.
    if pins.iter().any(|p| p.kind == 2) {
        let base: Vec<Pin> = pins.iter().filter(|p| p.kind != 2).copied().collect();
        let m = solve(b, &base, density, expand)?;
        let v: Vec<Pin> = pins.iter().map(|q| if q.kind != 2 { *q } else {
            let (mut w, mut p, mut c, mut s) = (1e-9f32, [0f32; 2], 0f32, 0f32);
            let near = m.rest.iter().map(|r| (r[0] - q.rest[0]).hypot(r[1] - q.rest[1])).fold(f32::MAX, f32::min).max(1e-3) * 3.;
            let pick: Vec<usize> = (0..m.rest.len()).filter(|i| (m.rest[*i][0] - q.rest[0]).hypot(m.rest[*i][1] - q.rest[1]) <= near.max(density.recip() * 40.)).collect();
            for i in &pick { let k = 1. / ((m.rest[*i][0] - q.rest[0]).hypot(m.rest[*i][1] - q.rest[1]) + near * 0.1); w += k; (0..2).for_each(|a| p[a] += k * (m.pos[*i][a] - m.rest[*i][a])) }
            let d = [p[0] / w, p[1] / w];
            for i in &pick { let (e, f) = ([m.rest[*i][0] - q.rest[0], m.rest[*i][1] - q.rest[1]], [m.pos[*i][0] - q.rest[0] - d[0], m.pos[*i][1] - q.rest[1] - d[1]]); c += e[0] * f[0] + e[1] * f[1]; s += e[0] * f[1] - e[1] * f[0] }
            Pin { kind: 3, pos: [q.rest[0] + d[0], q.rest[1] + d[1]], turn: q.turn + s.atan2(c).to_degrees(), ..*q }
        }).collect();
        return solve(b, &v, density, expand);
    }
    let (rest, mut tris, cell) = build(b, density, expand)?;
    let n = rest.len();
    let mut nb: Vec<Vec<(u32, f32)>> = vec![vec![]; n];
    let stiff: Vec<f32> = rest.iter().map(|p| 1. + pins.iter().filter(|q| q.kind == 1).map(|q| 12. * (1. - ((p[0] - q.rest[0]).hypot(p[1] - q.rest[1]) / q.radius.max(1.)).powi(2)).max(0.)).fold(0., f32::max)).collect();
    for t in &tris { for k in 0..3 {
        let (a, c) = (t[k] as usize, t[(k + 1) % 3] as usize);
        if nb[a].iter().any(|x| x.0 == c as u32) { continue }
        let d = (rest[a][0] - rest[c][0]).abs() > 0.1 && (rest[a][1] - rest[c][1]).abs() > 0.1;
        let w = if d { 0.35 } else { 1. } * (stiff[a] + stiff[c]) / 2.;
        nb[a].push((c as u32, w));
        nb[c].push((a as u32, w));
    } }
    // Tiap pin menahan titik di dalam segitiganya.
    const PULL: f32 = 60.;
    let mut hold: Vec<([u32; 3], [f32; 3], [f32; 2], f32)> = vec![];
    for q in pins {
        if q.kind == 1 { continue }
        let mut best: Option<(f32, [u32; 3], [f32; 3])> = None;
        for t in &tris {
            let [a, b, c] = t.map(|i| rest[i as usize]);
            let d = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
            let u = ((q.rest[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (q.rest[1] - a[1])) / d;
            let v = ((b[0] - a[0]) * (q.rest[1] - a[1]) - (q.rest[0] - a[0]) * (b[1] - a[1])) / d;
            let out = (-u).max(-v).max(u + v - 1.).max(0.);
            if best.is_none_or(|x| out < x.0) { best = Some((out, *t, [1. - u - v, u, v])) }
        }
        // Pin jauh di luar isi layer tidak menarik apa pun.
        if let Some((o, t, w)) = best.filter(|x| x.0 < 3.) { let _ = o; hold.push((t, w, [q.pos[0], q.pos[1]], PULL));
            // Pin Advanced juga memegang arah dan besar jaring di sekelilingnya.
            if q.kind == 3 {
                let (sn, cs) = q.turn.to_radians().sin_cos();
                for (i, r) in rest.iter().enumerate() {
                    let e = [r[0] - q.rest[0], r[1] - q.rest[1]];
                    if e[0].hypot(e[1]) > cell * 1.6 { continue }
                    let e = e.map(|v| v * q.scale);
                    hold.push(([i as u32; 3], [1., 0., 0.], [q.pos[0] + cs * e[0] - sn * e[1], q.pos[1] + sn * e[0] + cs * e[1]], PULL / 6.));
                }
            }
        }
    }
    // Besar setempat: merata di antara pin menurut jaraknya.
    let big: Vec<f32> = if pins.iter().any(|q| q.kind == 3 && q.scale != 1.) {
        rest.iter().map(|p| { let (mut s, mut w) = (0., 1e-12); for q in pins.iter().filter(|q| q.kind != 1) { let k = 1. / ((p[0] - q.rest[0]).powi(2) + (p[1] - q.rest[1]).powi(2) + cell * cell); s += k * q.scale; w += k } s / w }).collect()
    } else { vec![1.; n] };
    let mut pos = rest.clone();
    if !hold.is_empty() {
        // Bagian yang terpisah tanpa pin dibiarkan di tempat.
        let mut comp = vec![usize::MAX; n];
        let mut held = vec![];
        for i in 0..n {
            if comp[i] != usize::MAX { continue }
            let c = held.len();
            held.push(false);
            let mut st = vec![i];
            comp[i] = c;
            while let Some(i) = st.pop() { for (j, _) in &nb[i] { if comp[*j as usize] == usize::MAX { comp[*j as usize] = c; st.push(*j as usize) } } }
        }
        hold.iter().for_each(|h| held[comp[h.0[0] as usize]] = true);
        let free: Vec<bool> = comp.iter().map(|c| held[*c]).collect();
        let mut diag: Vec<f32> = nb.iter().map(|v| v.iter().map(|x| x.1).sum::<f32>() + 1e-4).collect();
        hold.iter().for_each(|(t, w, _, k)| (0..3).for_each(|i| diag[t[i] as usize] += k * w[i] * w[i]));
        let mul = |x: &[[f32; 2]], o: &mut [[f32; 2]]| {
            for i in 0..n {
                let mut s = [1e-4 * x[i][0], 1e-4 * x[i][1]];
                for (j, w) in &nb[i] { let y = x[*j as usize]; s[0] += w * (x[i][0] - y[0]); s[1] += w * (x[i][1] - y[1]) }
                o[i] = s;
            }
            for (t, w, _, k) in &hold {
                let v: [f32; 2] = std::array::from_fn(|a| (0..3).map(|i| w[i] * x[t[i] as usize][a]).sum::<f32>() * k);
                (0..3).for_each(|i| (0..2).for_each(|a| o[t[i] as usize][a] += w[i] * v[a]));
            }
        };
        let mut rot = vec![[1f32, 0f32]; n];
        let dot = |a: &[[f32; 2]], b: &[[f32; 2]]| -> [f64; 2] { a.iter().zip(b).fold([0.; 2], |s, (a, b)| [s[0] + (a[0] * b[0]) as f64, s[1] + (a[1] * b[1]) as f64]) };
        let (mut ap, mut r, mut z) = (vec![[0f32; 2]; n], vec![[0f32; 2]; n], vec![[0f32; 2]; n]);
        for it in 0..60 {
            // Langkah global: posisi yang paling sesuai dengan putaran tiap titik (gradien konjugat).
            let mut rhs: Vec<[f32; 2]> = (0..n).map(|i| {
                let mut s = [1e-4 * pos[i][0], 1e-4 * pos[i][1]];
                for (j, w) in &nb[i] {
                    let j = *j as usize;
                    let g = (big[i] + big[j]) / 2.;
                    let e = [(rest[i][0] - rest[j][0]) * g, (rest[i][1] - rest[j][1]) * g];
                    let (c, sn) = ((rot[i][0] + rot[j][0]) / 2., (rot[i][1] + rot[j][1]) / 2.);
                    s[0] += w * (c * e[0] - sn * e[1]);
                    s[1] += w * (sn * e[0] + c * e[1]);
                }
                s
            }).collect();
            for (t, w, p, k) in &hold { (0..3).for_each(|i| (0..2).for_each(|a| rhs[t[i] as usize][a] += k * w[i] * p[a])) }
            mul(&pos, &mut ap);
            for i in 0..n { r[i] = [rhs[i][0] - ap[i][0], rhs[i][1] - ap[i][1]]; z[i] = [r[i][0] / diag[i], r[i][1] / diag[i]] }
            let mut p = z.clone();
            let mut rz = dot(&r, &z);
            let stop = [rz[0] * 1e-6 + 1e-9, rz[1] * 1e-6 + 1e-9];
            for _ in 0..if it == 0 { 200 } else { 40 } {
                mul(&p, &mut ap);
                let pa = dot(&p, &ap);
                let a = [if pa[0] > 1e-20 { rz[0] / pa[0] } else { 0. } as f32, if pa[1] > 1e-20 { rz[1] / pa[1] } else { 0. } as f32];
                for i in 0..n { for k in 0..2 { pos[i][k] += a[k] * p[i][k]; r[i][k] -= a[k] * ap[i][k]; z[i][k] = r[i][k] / diag[i] } }
                let nz = dot(&r, &z);
                if nz[0] < stop[0] && nz[1] < stop[1] { break }
                let be = [(nz[0] / rz[0].max(1e-30)) as f32, (nz[1] / rz[1].max(1e-30)) as f32];
                for i in 0..n { for k in 0..2 { p[i][k] = z[i][k] + be[k] * p[i][k] } }
                rz = nz;
            }
            // Langkah lokal: putaran terbaik di sekitar tiap titik.
            let mut ch = 0f32;
            for i in 0..n {
                let (mut c, mut s) = (0f32, 0f32);
                for (j, w) in &nb[i] {
                    let j = *j as usize;
                    let (e, d) = ([rest[i][0] - rest[j][0], rest[i][1] - rest[j][1]], [pos[i][0] - pos[j][0], pos[i][1] - pos[j][1]]);
                    c += w * (e[0] * d[0] + e[1] * d[1]);
                    s += w * (e[0] * d[1] - e[1] * d[0]);
                }
                let l = c.hypot(s);
                if l > 1e-9 { let q = [c / l, s / l]; ch = ch.max((q[0] - rot[i][0]).abs() + (q[1] - rot[i][1]).abs()); rot[i] = q }
            }
            if ch < 2e-3 && it > 2 { break }
        }
        for i in 0..n { if !free[i] { pos[i] = rest[i] } }
    }
    if pins.iter().any(|p| p.depth != 0.) {
        let d = |i: u32| { let p = rest[i as usize]; let (mut s, mut w) = (0., 1e-9); for q in pins { let k = 1. / ((p[0] - q.rest[0]).powi(2) + (p[1] - q.rest[1]).powi(2) + cell * cell); let k = k * k; s += k * q.depth; w += k } s / w };
        let mut o: Vec<(f32, [u32; 3])> = tris.iter().map(|t| (d(t[0]) + d(t[1]) + d(t[2]), *t)).collect();
        o.sort_by(|a, b| a.0.total_cmp(&b.0));
        tris = o.into_iter().map(|x| x.1).collect();
    }
    Some(Mesh { rest, pos, tris })
}
/// Gambar `b` mengikuti jaring yang sudah berubah bentuk.
pub fn draw(b: &Buf, m: &Mesh) -> Buf {
    let s = b.scale;
    let q: Vec<[f32; 2]> = m.pos.iter().map(|p| [p[0] * s, p[1] * s]).collect();
    let src: Vec<[f32; 2]> = m.rest.iter().map(|p| [p[0] * s - b.ox as f32, p[1] * s - b.oy as f32]).collect();
    let lim = 2. * b.w.max(b.h) as f32 + 2000.;
    let f = |i: usize, g: fn(f32, f32) -> f32, z: f32| q.iter().map(|p| p[i]).fold(z, g).clamp(b.ox as f32 - lim, b.ox as f32 + lim);
    let (x0, y0, x1, y1) = (f(0, f32::min, f32::MAX).floor(), f(1, f32::min, f32::MAX).floor(), f(0, f32::max, f32::MIN).ceil(), f(1, f32::max, f32::MIN).ceil());
    let mut o = Buf::at((x1 - x0).max(1.) as usize, (y1 - y0).max(1.) as usize, x0 as i32, y0 as i32, s);
    let w = o.w;
    const BAND: usize = 32;
    o.px.par_chunks_mut(w * BAND).enumerate().for_each(|(bi, px)| {
        let (r0, r1) = (bi * BAND, bi * BAND + px.len() / w);
        for t in &m.tris {
            let p = t.map(|i| [q[i as usize][0] - x0, q[i as usize][1] - y0]);
            let (lo, hi) = (p[0][1].min(p[1][1]).min(p[2][1]), p[0][1].max(p[1][1]).max(p[2][1]));
            if hi < r0 as f32 || lo > r1 as f32 { continue }
            let d = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
            if d.abs() < 1e-6 { continue }
            let u = t.map(|i| src[i as usize]);
            let edge = |a: [f32; 2], c: [f32; 2], x: f32, y: f32| ((c[0] - a[0]) * (y - a[1]) - (c[1] - a[1]) * (x - a[0])) * d.signum();
            // Tepi bersama hanya dimiliki satu segitiga supaya tidak ada celah atau garis ganda.
            let own = |a: [f32; 2], c: [f32; 2]| { let e = [(c[0] - a[0]) * d.signum(), (c[1] - a[1]) * d.signum()]; e[1] < 0. || (e[1] == 0. && e[0] > 0.) };
            let ow = [own(p[0], p[1]), own(p[1], p[2]), own(p[2], p[0])];
            let (xa, xb) = (p[0][0].min(p[1][0]).min(p[2][0]).floor().max(0.) as usize, (p[0][0].max(p[1][0]).max(p[2][0]).ceil().max(0.) as usize).min(w));
            for y in (lo.floor().max(r0 as f32) as usize)..(hi.ceil().max(0.) as usize).min(r1) {
                let fy = y as f32 + 0.5;
                for x in xa..xb {
                    let fx = x as f32 + 0.5;
                    let e = [edge(p[0], p[1], fx, fy), edge(p[1], p[2], fx, fy), edge(p[2], p[0], fx, fy)];
                    if (0..3).any(|i| e[i] < 0. || (e[i] == 0. && !ow[i])) { continue }
                    let (a, c) = (e[2] / d.abs(), e[0] / d.abs());
                    let k = 1. - a - c;
                    let v = b.sample(u[0][0] * k + u[1][0] * a + u[2][0] * c, u[0][1] * k + u[1][1] * a + u[2][1] * c);
                    if v[3] > 0. { let z = &mut px[(y - r0) * w + x]; *z = over(v, *z) }
                }
            }
        }
    });
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn bar() -> Buf {
        Buf::new(400, 200, 1.).gen(|x, y| if (40. ..360.).contains(&x) && (80. ..120.).contains(&y) { let v = if ((x / 20.) as i32) % 2 == 0 { 1. } else { 0.5 }; [v, v, v, 1.] } else { [0.; 4] })
    }
    fn pin(a: [f32; 2], b: [f32; 2]) -> Pin {
        Pin { rest: a, pos: b, kind: 0, depth: 0., radius: 50., turn: 0., scale: 1. }
    }
    fn near(m: &Mesh, r: [f32; 2]) -> [f32; 2] {
        let k = (0..m.rest.len()).min_by(|a, b| { let d = |i: usize| (m.rest[i][0] - r[0]).hypot(m.rest[i][1] - r[1]); d(*a).total_cmp(&d(*b)) }).unwrap();
        [m.pos[k][0] - m.rest[k][0] + r[0], m.pos[k][1] - m.rest[k][1] + r[1]]
    }
    #[test]
    fn bend_and_advanced_pins_turn_and_scale() {
        let b = bar();
        let l = pin([60., 100.], [60., 100.]);
        // Pin Advanced di kanan diputar 90 derajat searah jarum jam: ujung kanan turun.
        let a = Pin { kind: 3, turn: 90., ..pin([280., 100.], [280., 100.]) };
        let m = solve(&b, &[l, a], 26., 6.).unwrap();
        let e = near(&m, [355., 100.]);
        assert!((e[0] - 280.).abs() < 25. && e[1] > 150., "{e:?}");
        // Skala memperbesar sekitarnya.
        let m = solve(&b, &[l, Pin { turn: 0., scale: 2., ..a }], 26., 6.).unwrap();
        let (p, q) = (near(&m, [280., 82.]), near(&m, [280., 118.]));
        assert!(q[1] - p[1] > 55., "{p:?} {q:?}");
        // Pin Bend ikut bergeser bersama pin lain, lalu menambah putarannya.
        let mv = [pin([60., 100.], [60., 150.]), pin([200., 100.], [200., 150.]), Pin { kind: 2, turn: 0., ..pin([300., 100.], [300., 100.]) }];
        let m = solve(&b, &mv, 26., 6.).unwrap();
        let e = near(&m, [300., 100.]);
        assert!((e[1] - 150.).abs() < 4., "{e:?}");
        let m = solve(&b, &[mv[0], mv[1], Pin { turn: 60., ..mv[2] }], 26., 6.).unwrap();
        assert!(near(&m, [355., 100.])[1] > 170., "{:?}", near(&m, [355., 100.]));
    }
    #[test]
    fn resting_pins_change_nothing() {
        let b = bar();
        let m = solve(&b, &[pin([60., 100.], [60., 100.]), pin([340., 100.], [340., 100.])], 26., 6.).unwrap();
        assert!(m.pos.iter().zip(&m.rest).all(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.05));
        let o = draw(&b, &m);
        let e = (0..200).flat_map(|y| (0..400).map(move |x| (x, y))).map(|(x, y)| (o.get(x - o.ox, y - o.oy)[0] - b.get(x, y)[0]).abs()).fold(0., f32::max);
        assert!(e < 0.06, "{e}");
    }
    #[test]
    fn bends_without_stretching() {
        let b = bar();
        // Ujung kanan diangkat 90 derajat mengelilingi tengah.
        let m = solve(&b, &[pin([60., 100.], [60., 100.]), pin([200., 100.], [200., 100.]), pin([340., 100.], [200., -40.])], 26., 6.).unwrap();
        for (r, p) in [([60., 100.], [60., 100.]), ([340., 100.], [200., -40.])] {
            let k = (0..m.rest.len()).min_by(|a, b| { let d = |i: usize| (m.rest[i][0] - r[0] as f32).hypot(m.rest[i][1] - r[1] as f32); d(*a).total_cmp(&d(*b)) }).unwrap();
            let off = [m.rest[k][0] - r[0], m.rest[k][1] - r[1]];
            assert!((m.pos[k][0] - p[0]).hypot(m.pos[k][1] - p[1]) < off[0].hypot(off[1]) + 6., "{:?}", m.pos[k]);
        }
        let area = |v: &Vec<[f32; 2]>| m.tris.iter().map(|t| { let [a, b, c] = t.map(|i| v[i as usize]); ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1])) / 2. }).sum::<f32>();
        let k = area(&m.pos) / area(&m.rest);
        assert!((0.93..1.07).contains(&k), "luas berubah {k}");
        let o = draw(&b, &m);
        assert!(o.px.iter().map(|p| p[3]).sum::<f32>() / b.px.iter().map(|p| p[3]).sum::<f32>() > 0.9);
    }
}
