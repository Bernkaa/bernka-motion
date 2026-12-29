//! Pemisah green/blue screen. Tiap piksel tepi dianggap campuran `C = aF + (1-a)S`:
//! S (warna layar) dan F (warna objek) diperkirakan per wilayah, lalu `a` dan F dipecahkan dari sana.
use crate::buf::{lerp, smooth, unmul};
use crate::Buf;
use rayon::prelude::*;

pub struct Opt {
    /// 0 = hijau, 1 = biru, 2 = otomatis.
    pub screen: usize,
    pub balance: f32,
    pub gain: f32,
    pub black: f32,
    pub white: f32,
    /// Perbaikan tepi memakai terang-gelap gambar (0..1).
    pub detail: f32,
    /// Penekanan bising layar (0..1).
    pub clean: f32,
    /// Penutup lubang di bagian dalam objek (0..1).
    pub core: f32,
    pub spill: f32,
    /// 0 = tekan kuat, 1 = jaga warna kuning dan cyan.
    pub bias: f32,
}
/// Hasil: warna objek murni dan alpha per piksel, serta warna layar bersih.
pub struct Keyed {
    pub color: Vec<[f32; 3]>,
    pub alpha: Vec<f32>,
    pub plate: Vec<[f32; 3]>,
}

/// Kisi warna berbobot; lubangnya diisi dari sekitar lewat piramida.
#[derive(Clone)]
struct Grid {
    w: usize,
    h: usize,
    /// rgb × bobot, bobot.
    d: Vec<[f32; 4]>,
}
impl Grid {
    fn fill(&self) -> Grid {
        let norm = |g: &Grid| Grid { d: g.d.iter().map(|p| if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3], 1.] } else { [0.; 4] }).collect(), ..*g };
        if self.w.max(self.h) <= 2 {
            let mut s = [0f32; 4];
            self.d.iter().for_each(|p| (0..4).for_each(|k| s[k] += p[k]));
            return norm(&Grid { d: vec![s; self.d.len()], ..*self });
        }
        // Turun: gabungkan; naik: isi yang kosong dari tingkat di atasnya.
        let (w, h) = (self.w.div_ceil(2), self.h.div_ceil(2));
        let mut half = Grid { w, h, d: vec![[0.; 4]; w * h] };
        for y in 0..self.h { for x in 0..self.w { let p = self.d[y * self.w + x]; let q = &mut half.d[y / 2 * w + x / 2]; (0..4).for_each(|k| q[k] += p[k]) } }
        // Bobot dijepit supaya daerah kecil tidak kalah oleh daerah luas yang jauh.
        half.d.iter_mut().for_each(|q| if q[3] > 1. { let k = 1. / q[3]; q.iter_mut().for_each(|v| *v *= k) });
        let up = half.fill();
        let mut o = self.clone();
        for y in 0..self.h { for x in 0..self.w {
            let p = &mut o.d[y * self.w + x];
            let k = p[3].min(1.);
            let c = if p[3] > 1e-6 { [p[0] / p[3], p[1] / p[3], p[2] / p[3]] } else { [0.; 3] };
            let u = up.at((x as f32 + 0.5) / 2. - 0.5, (y as f32 + 0.5) / 2. - 0.5);
            *p = [lerp(u[0], c[0], k), lerp(u[1], c[1], k), lerp(u[2], c[2], k), 1.];
        } }
        o
    }
    fn at(&self, x: f32, y: f32) -> [f32; 3] {
        let (x, y) = (x.clamp(0., self.w as f32 - 1.), y.clamp(0., self.h as f32 - 1.));
        let (i, j) = (x as usize, y as usize);
        let (a, b) = (x - i as f32, y - j as f32);
        let (i1, j1) = ((i + 1).min(self.w - 1), (j + 1).min(self.h - 1));
        let g = |i: usize, j: usize| self.d[j * self.w + i];
        let (p, q, r, s) = (g(i, j), g(i1, j), g(i, j1), g(i1, j1));
        std::array::from_fn(|k| (p[k] * (1. - a) + q[k] * a) * (1. - b) + (r[k] * (1. - a) + s[k] * a) * b)
    }
    fn blur(&self) -> Grid {
        let g = |x: i32, y: i32| self.d[y.clamp(0, self.h as i32 - 1) as usize * self.w + x.clamp(0, self.w as i32 - 1) as usize];
        let mut o = self.clone();
        for y in 0..self.h as i32 { for x in 0..self.w as i32 {
            let mut s = [0f32; 4];
            for (dy, a) in [(-1, 1.), (0, 2.), (1, 1.)] { for (dx, b) in [(-1, 1.), (0, 2.), (1, 1.)] { let q = g(x + dx, y + dy); (0..4).for_each(|k| s[k] += q[k] * a * b / 16.) } }
            o.d[y as usize * self.w + x as usize] = s;
        } }
        o
    }
}
/// Kumpulkan piksel terpilih ke kisi bersel `c` piksel.
fn gather(px: &[[f32; 3]], w: usize, h: usize, c: usize, pick: impl Fn(usize) -> f32 + Sync) -> Grid {
    let (gw, gh) = (w.div_ceil(c), h.div_ceil(c));
    let mut d = vec![[0f32; 4]; gw * gh];
    d.par_chunks_mut(gw).enumerate().for_each(|(j, r)| {
        for y in j * c..((j + 1) * c).min(h) { for x in 0..w {
            let i = y * w + x;
            let k = pick(i);
            if k > 0. { let q = &mut r[x / c]; (0..3).for_each(|a| q[a] += px[i][a] * k); q[3] += k }
        } }
        // Sel yang hanya memuat sedikit piksel terpilih kurang dipercaya.
        let need = (c * c) as f32 * 0.12;
        r.iter_mut().for_each(|q| { let k = 1. / q[3].max(need); q.iter_mut().for_each(|v| *v *= k) });
    });
    Grid { w: gw, h: gh, d }
}
fn percentile(mut v: Vec<f32>, p: f32) -> f32 {
    if v.is_empty() { return 0. }
    let i = ((v.len() - 1) as f32 * p) as usize;
    *v.select_nth_unstable_by(i, f32::total_cmp).1
}
fn box3(a: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    bm_vision::Gray { w, h, d: a.to_vec() }.boxf(r).d
}

/// Kepercayaan pada kemiringan awal terang-gelap dibanding data di jendela.
const RIDGE: f32 = 0.02;
fn blur121(a: &[f32], w: usize, h: usize) -> Vec<f32> {
    bm_vision::Gray { w, h, d: a.to_vec() }.blur3().d
}
/// Seberapa besar kemungkinan warnanya hasil pembesaran dari setengah resolusi (0..1).
fn coarse_chroma(px: &[[f32; 3]], near: &[f32], w: usize, h: usize, c: impl Fn(&[f32; 3]) -> f32) -> f32 {
    let (mut a, mut b) = (0f64, 0f64);
    for y in (2..h.saturating_sub(2)).step_by(2) { for x in 2..w.saturating_sub(2) {
        let i = y * w + x;
        if near[i] < 0.15 || near[i] > 0.9 { continue }
        let q = 2. * c(&px[i]);
        a += (c(&px[i - 1]) - q + c(&px[i + 1])).abs() as f64;
        b += (c(&px[i - 2]) - q + c(&px[i + 2])).abs() as f64;
    } }
    if b < 1e-3 { return 0.5 }
    1. - smooth(0.42, 0.62, (a / b) as f32)
}

pub fn key(b: &Buf, o: &Opt) -> Option<Keyed> {
    let (w, h) = (b.w, b.h);
    let px: Vec<[f32; 3]> = b.px.par_iter().map(|p| { let u = unmul(*p); [u[0], u[1], u[2]] }).collect();
    let live = |i: usize| b.px[i][3] > 0.9;
    let step = (px.len() / 40_000).max(1);
    let m = match o.screen {
        0 => 1,
        1 => 2,
        _ => { let (mut g, mut l) = (0., 0.); for i in (0..px.len()).step_by(step) { let c = px[i]; g += (c[1] - c[0].max(c[2]) - 0.05).max(0.); l += (c[2] - c[0].max(c[1]) - 0.05).max(0.) } if l > g { 2 } else { 1 } }
    };
    let n = if m == 1 { 2 } else { 1 };
    // Kelebihan warna layar terhadap dua kanal lain.
    let dif = |c: &[f32; 3]| { let (hi, lo) = (c[0].max(c[n]), c[0].min(c[n])); c[m] - lerp(lo, hi, o.balance) };

    // 1. Warna layar per wilayah: mulai dari piksel yang jelas layar, lalu naik ke selubung atasnya.
    let full = percentile((0..px.len()).step_by(step).filter(|i| live(*i)).map(|i| dif(&px[i])).collect(), 0.97).max(0.04);
    // Bayangan menggelapkan layar tanpa mengubah kemurnian warnanya; kain tipis, asap, dan kaca memudarkannya.
    let pure = |c: &[f32; 3]| dif(c) / c[m].max(0.02);
    let clear = percentile((0..px.len()).step_by(step).filter(|i| live(*i) && dif(&px[*i]) > full * 0.45).map(|i| pure(&px[i])).collect(), 0.7) * 0.84;
    let at = |g: &Grid, c: f32, i: usize| g.at(((i % w) as f32 + 0.5) / c - 0.5, ((i / w) as f32 + 0.5) / c - 0.5);
    // Warna layar berubah pelan, jadi cukup dicari pada gambar yang dicuplik jarang.
    let k = (w.max(h) / 640).max(1);
    let (lw, lh) = ((w / k).max(1), (h / k).max(1));
    let cell = (lw.max(lh) / 160).max(2);
    let pick = |i: usize| (i / lw * k + k / 2).min(h - 1) * w + (i % lw * k + k / 2).min(w - 1);
    let small: Vec<[f32; 3]> = (0..lw * lh).map(|i| px[pick(i)]).collect();
    let plate = {
        let (px, w, h) = (&small, lw, lh);
        let live = |i: usize| live(pick(i));
        let at = |g: &Grid, c: usize, i: usize| g.at(((i % w) as f32 + 0.5) / c as f32 - 0.5, ((i / w) as f32 + 0.5) / c as f32 - 0.5);
        // Hanya bagian layar yang rata yang dipakai; tepi rambut gelap mudah disangka bayangan.
        let flat = |pick: &(dyn Fn(usize) -> bool + Sync)| { let v: Vec<f32> = (0..px.len()).into_par_iter().map(|i| pick(i) as u8 as f32).collect(); box3(&v, w, h, (cell / 3).max(2)) };
        let hit = flat(&|i| live(i) && dif(&px[i]) > full * 0.3 && pure(&px[i]) > clear);
        let mut plate = gather(px, w, h, cell, |i| if hit[i] > 0.98 { 1. } else { 0. });
        if !plate.d.iter().any(|p| p[3] > 0.) { plate = gather(px, w, h, cell, |i| if hit[i] > 0. && dif(&px[i]) > full * 0.8 { 1. } else { 0. }) }
        let mut plate = plate.fill();
        for lim in [0.86, 0.9, 0.92] {
            let ok = |i: usize| { let d = dif(&at(&plate, cell, i)); live(i) && d > 0.03 && dif(&px[i]) > d * lim && pure(&px[i]) > clear };
            let hit = flat(&ok);
            let next = gather(px, w, h, cell, |i| if ok(i) && hit[i] > 0.9 { 1. } else { 0. });
            if !next.d.iter().any(|p| p[3] > 0.) { break }
            plate = next.fill();
        }
        plate.blur().blur()
    };
    let scr: Vec<[f32; 3]> = (0..px.len()).into_par_iter().map(|i| at(&plate, (cell * k) as f32, i)).collect();

    // 2. Alpha kasar dari selisih warna, untuk menandai bagian yang pasti objek dan pasti layar.
    let rough: Vec<f32> = (0..px.len()).into_par_iter().map(|i| (1. - dif(&px[i]).max(0.) / dif(&scr[i]).max(0.03)).clamp(0., 1.)).collect();
    let near = box3(&rough, w, h, 1);
    let noise = { let v: Vec<f32> = (0..px.len()).step_by(step).filter(|i| near[*i] < 0.12).map(|i| rough[i]).collect(); (percentile(v, 0.8)).clamp(0.002, 0.12) };

    // 3. Warna objek di dekat tepi, disebarkan keluar dari bagian yang pasti objek.
    let fc = (w.max(h) / 480).max(1);
    // Pirang dan kuning juga "sedikit hijau"; yang memastikan objek adalah kanal layar tidak menonjol di atas keduanya.
    let hard: Vec<f32> = (0..px.len()).into_par_iter().map(|i| {
        let (c, s) = (&px[i], &scr[i]);
        rough[i].max(1. - ((c[m] - c[0].max(c[n])) / (s[m] - s[0].max(s[n])).max(0.03)).clamp(0., 1.))
    }).collect();
    // Contoh diambil sedikit ke dalam; warna di tepi sudah tercampur layar.
    let deep = box3(&hard, w, h, 2);
    let solid = |i: usize| deep[i] > 0.985 && hard[i] > 0.97 && live(i);
    // Yang jauh dari tepi lebih dipercaya; yang dangkal hanya dipakai bila tidak ada pilihan lain.
    let far = box3(&hard, w, h, (w.max(h) / 160).max(4));
    let trust = |i: usize| if solid(i) { lerp(0.03, 1., smooth(0.93, 0.995, far[i])) } else { 0. };
    // Tepi yang buram fokus tampak padat padahal tercampur: buang contoh yang lebih berwarna layar daripada sekitarnya.
    let wc = (w.max(h) / 40).max(4);
    let mut mean = gather(&px, w, h, wc, trust).fill();
    let pass = |mean: &Grid, i: usize| dif(&px[i]) < dif(&at(mean, wc as f32, i)) + 0.17 * dif(&scr[i]).max(0.03);
    for _ in 0..2 { mean = gather(&px, w, h, wc, |i| if pass(&mean, i) { trust(i) } else { 0. }).fill() }
    let fg = gather(&px, w, h, fc, |i| if pass(&mean, i) { trust(i) } else { 0. });
    if !fg.d.iter().any(|p| p[3] > 0.) {
        return Some(Keyed { alpha: rough, color: px, plate: scr });
    }
    let fg = fg.fill().blur();
    let obj: Vec<[f32; 3]> = (0..px.len()).into_par_iter().map(|i| at(&fg, fc as f32, i)).collect();

    // 4. Pecahkan campuran. Selisih warna objek sendiri ikut dihitung: rambut pirang dan kulit tidak bernilai nol.
    let vary = |a: &[f32], lo: f32, hi: f32| -> Vec<f32> {
        let (m1, m2) = (box3(a, w, h, 2), box3(&a.iter().map(|v| v * v).collect::<Vec<_>>(), w, h, 2));
        m1.iter().zip(&m2).map(|(a, b)| smooth(lo, hi, (b - a * a).max(0.).sqrt())).collect()
    };
    let mix = |i: usize, k: f32| {
        let s = dif(&scr[i]).max(0.03);
        let f = dif(&obj[i]).clamp(-1.3 * s, 0.4 * s) * k;
        ((s - dif(&px[i])) / (s - f)).clamp(0., 1.)
    };
    let skip = |i: usize| rough[i] <= 0. && near[i] <= noise;
    let full: Vec<f32> = (0..px.len()).into_par_iter().map(|i| if skip(i) { 0. } else { mix(i, 1.) }).collect();
    // Bidang rata yang tembus (kain, asap) belum tentu sewarna dengan objek di dekatnya; koreksi hanya untuk tepi.
    let edge = vary(&full, 0.02, 0.08);
    let mut a: Vec<f32> = (0..px.len()).into_par_iter().map(|i| if skip(i) { 0. } else {
        // Di bagian padat (hampir satu) koreksi penuh juga aman.
        mix(i, edge[i].max(smooth(0.8, 0.95, full[i])))
    }).collect();
    // Jauh di dalam objek warnanya bisa apa saja; cukup dipastikan warna layar tidak menonjol di atas kedua kanal lain.
    let inner = box3(&a, w, h, 1);
    a.par_iter_mut().enumerate().for_each(|(i, v)| *v = lerp(*v, v.max(hard[i]), smooth(0.75, 0.95, inner[i])));

    // 5. Video 4:2:0 menyimpan warna setengah resolusi, tetapi terang-gelapnya utuh. Bentuk helai diambil dari sana.
    let lum = |c: &[f32; 3]| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
    let soft = coarse_chroma(&px, &near, w, h, |c| c[m] - (c[0] + c[n]) / 2.);
    if o.detail > 0. {
        let y: Vec<f32> = px.iter().map(|c| 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]).collect();
        let keep = lerp(0.15, 1., soft) * o.detail;
        let r = 2i32;
        // Warna setengah resolusi dihaluskan dulu supaya tidak meninggalkan pola kotak.
        let src = if soft > 0.05 { let q = blur121(&a, w, h); a.iter().zip(q).map(|(a, q)| lerp(*a, q, soft)).collect() } else { a.clone() };
        a.par_chunks_mut(w).enumerate().for_each(|(j, row)| for (x, v) in row.iter_mut().enumerate() {
            let i = j * w + x;
            if near[i] <= noise || near[i] > 0.995 { continue }
            let (mut sw, mut sy, mut sa, mut yy, mut ya) = (0f32, 0f32, 0f32, 0f32, 0f32);
            for v in (j as i32 - r).max(0)..=(j as i32 + r).min(h as i32 - 1) { for u in (x as i32 - r).max(0)..=(x as i32 + r).min(w as i32 - 1) {
                let q = v as usize * w + u as usize;
                let k = [1., 0.8, 0.45][(u - x as i32).unsigned_abs() as usize] * [1., 0.8, 0.45][(v - j as i32).unsigned_abs() as usize];
                sw += k; sy += k * y[q]; sa += k * src[q]; yy += k * y[q] * y[q]; ya += k * y[q] * src[q];
            } }
            let (my, ma) = (sy / sw, sa / sw);
            let (vy, cv) = (yy / sw - my * my, ya / sw - my * ma);
            // Kemiringan awal dari beda terang objek dan layar; data di jendela memperbaikinya.
            let d = lum(&obj[i]) - lum(&scr[i]);
            let g0 = d / (d * d + 0.01);
            let g = (cv + RIDGE * g0) / (vy + RIDGE);
            *v = lerp(*v, (ma + g * (y[i] - my)).clamp(0., 1.), keep);
        });
    }
    // 6. Bising layar dibuang memakai rata-rata sekitar, jadi helai tipis yang bersambung tidak ikut hilang.
    let (g, k0, k1) = (o.gain, o.black, o.white);
    let (m3, wide) = rayon::join(|| box3(&a, w, h, 1), || box3(&a, w, h, (h / 180).max(3)));
    let alpha: Vec<f32> = (0..a.len()).into_par_iter().map(|i| {
        let mut v = 1. - (1. - a[i]) * g;
        let t = noise * 1.3 * o.clean;
        if t > 0. { v *= smooth(t * 0.7, t * 2.2, m3[i].max(a[i] * 0.45)) }
        v = ((v - k0) / (k1 - k0).max(0.01)).clamp(0., 1.);
        // Isi objek yang dikelilingi objek dijadikan padat; tepi dan kain tipis tidak tersentuh.
        let c = o.core * smooth(0.9, 0.985, wide[i]) * smooth(0.55, 0.85, v);
        lerp(v, 1., c)
    }).collect();

    // Helai halus: alphanya berubah cepat dalam beberapa piksel. Kain dan asap tidak.
    let fine = vary(&alpha, 0.03, 0.12);
    // 7. Warna objek murni: sisa campuran setelah bagian layar dikurangi.
    let color: Vec<[f32; 3]> = (0..px.len()).into_par_iter().map(|i| {
        let (v, c, s, f) = (alpha[i], px[i], scr[i], obj[i]);
        if v <= 0. { return f }
        let mut u: [f32; 3] = if v >= 0.999 { c } else {
            // Makin tembus pandang, makin besar kesalahan pembagian; di sana dipakai warna sekitarnya.
            let k = smooth(0.04, 0.4, v);
            let raw: [f32; 3] = std::array::from_fn(|k| ((c[k] - (1. - v) * s[k]) / v).clamp(0., 1.));
            // Terang tiap helai diambil dari gambar, coraknya dari rambut di sekitarnya; warna video terlalu kasar untuk satu helai.
            let t = lum(&raw) / lum(&f).max(0.02);
            // Jauh lebih terang daripada rambutnya berarti bukan helai rambut itu.
            let q = (1. - smooth(1.5, 2.4, t)) * lerp(0.35, 1., soft) * (1. - smooth(0.85, 1., v)) * fine[i];
            // Di bidang rata hasil pembagian bisa dipercaya sampai alpha kecil.
            let k = lerp(smooth(0.02, 0.15, v), k, fine[i]);
            std::array::from_fn(|i| lerp(f[i], lerp(raw[i], (f[i] * t).min(1.), q), k))
        };
        // Batas rata-rata membuat pirang dan kuning menjadi oranye; batas tertinggi menyisakan hijau.
        // Bila objek di sekitarnya sendiri tidak condong ke warna layar, sisanya pasti pantulan.
        let avg = (u[0] + u[n]) / 2.;
        let own = f[m] - (f[0] + f[n]) / 2.;
        let own = if own > 0. { own } else { own * (1. - smooth(0.85, 1., v)) * fine[i] * (lum(&u) / lum(&f).max(0.02)).min(1.) };
        let lim = lerp(avg, u[0].max(u[n]), o.bias).min(avg + own);
        if u[m] > lim {
            let over = (u[m] - lim) * o.spill;
            u[m] -= over;
            // Terang yang ikut hilang dikembalikan sebagian supaya tepinya tidak menggelap.
            let back = over * if m == 1 { 0.25 } else { 0.06 };
            u.iter_mut().for_each(|v| *v += back);
        }
        u
    }).collect();
    Some(Keyed { color, alpha, plate: scr })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bm_core::noise::rnd;
    const W: usize = 420;
    const H: usize = 300;
    fn opt() -> Opt {
        Opt { screen: 2, balance: 0.5, gain: 1., black: 0., white: 1., detail: 0.85, clean: 1., core: 1., spill: 1., bias: 0.5 }
    }
    /// Objek pirang bertepi lembut dan selembar kain 40% di depan layar yang terangnya tidak rata.
    fn scene(m: usize, seed: u64) -> (Buf, Vec<f32>) {
        let mut a = vec![0f32; W * H];
        let mut b = Buf::new(W, H, 1.);
        for y in 0..H { for x in 0..W {
            let i = y * W + x;
            let r = (x as f32 - 150.).hypot(y as f32 - 160.);
            a[i] = smooth(92., 78., r);
            let mut f = [0.8, 0.62, 0.36];
            if (300..370).contains(&x) && (60..240).contains(&y) { a[i] = 0.4; f = [0.8, 0.8, 0.84] }
            let k = 1. - 0.4 * x as f32 / W as f32 - 0.15 * y as f32 / H as f32;
            let mut s = [0.12 * k, 0.2 * k, 0.2 * k];
            s[m] = 0.72 * k;
            b.px[i] = std::array::from_fn(|q| if q == 3 { 1. } else { (f[q] * a[i] + s[q] * (1. - a[i]) + (rnd(seed, (i * 3 + q) as u64) as f32 - 0.5) * 0.02).clamp(0., 1.) });
        } }
        (b, a)
    }
    #[test]
    fn soft_edges_cloth_and_uneven_light() {
        for m in [1, 2] {
            let (b, a) = scene(m, 3);
            let k = key(&b, &opt()).unwrap();
            let mean = |f: &dyn Fn(usize) -> bool| { let v: Vec<f32> = (0..a.len()).filter(|i| f(*i)).map(|i| (k.alpha[i] - a[i]).abs()).collect(); v.iter().sum::<f32>() / v.len() as f32 };
            let (edge, cloth, flat) = (mean(&|i| a[i] > 0.02 && a[i] < 0.98 && i % W < 260), mean(&|i| a[i] == 0.4), mean(&|i| a[i] == 0. || a[i] == 1.));
            assert!(edge < 0.05 && cloth < 0.07 && flat < 0.004, "kanal {m}: tepi {edge:.3} kain {cloth:.3} rata {flat:.4}");
            // Pirang harus tetap pirang, termasuk di tepi setengah tembus.
            let i = (0..a.len()).find(|i| i / W == 160 && i % W > 150 && a[*i] < 0.6).unwrap();
            let c = k.color[i];
            assert!((c[0] - 0.8).abs() < 0.1 && (c[1] - 0.62).abs() < 0.1 && (c[2] - 0.36).abs() < 0.1, "{c:?}");
        }
    }
    #[test]
    fn stable_between_noisy_frames() {
        let (p, q) = (key(&scene(1, 5).0, &opt()).unwrap(), key(&scene(1, 6).0, &opt()).unwrap());
        let d = p.alpha.iter().zip(&q.alpha).map(|(a, b)| (a - b).abs()).sum::<f32>() / p.alpha.len() as f32;
        assert!(d < 0.004, "berkedip {d}");
    }
    #[test]
    fn image_without_screen_survives() {
        let b = Buf::new(64, 48, 1.).gen(|x, _| [x / 64., 0.3, 0.3, 1.]);
        assert!(key(&b, &opt()).is_none_or(|k| k.alpha.iter().all(|v| v.is_finite())));
        assert!(key(&Buf::new(3, 2, 1.), &opt()).is_none_or(|k| k.alpha.len() == 6));
    }
}
