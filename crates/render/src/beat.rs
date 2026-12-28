//! Deteksi beat musik: kekuatan serangan nada, tempo, lalu pelacakan ketukan (pemrograman dinamis).
use crate::fx::fft_mag;
use rayon::prelude::*;

pub struct Beats {
    pub bpm: f64,
    pub times: Vec<f64>,
}
const N: usize = 1024;
const HOP: usize = 256;
pub fn detect(audio: &[[f32; 2]], rate: u32) -> Option<Beats> {
    // Turunkan ke sekitar 11 kHz; beat tidak butuh frekuensi tinggi.
    let k = (rate as usize / 11_025).max(1);
    let x: Vec<f32> = audio.chunks(k).map(|c| c.iter().map(|s| s[0] + s[1]).sum::<f32>() / (2 * c.len()) as f32).collect();
    let fr = rate as f64 / k as f64 / HOP as f64;
    if x.len() < N * 8 {
        return None;
    }
    let n = (x.len() - N) / HOP;
    let spec: Vec<Vec<f32>> = (0..n).into_par_iter().map(|i| {
        let w: Vec<f32> = x[i * HOP..i * HOP + N].iter().enumerate().map(|(j, v)| v * (0.5 - 0.5 * (std::f32::consts::TAU * j as f32 / N as f32).cos())).collect();
        // Pita logaritmik supaya bas dan simbal sama berpengaruh.
        let m = fft_mag(&w);
        (0..24).map(|b| { let e = |b: f32| (2. * 256f32.powf(b / 24.)) as usize; let (a, z) = (e(b as f32), e(b as f32 + 1.).max(e(b as f32) + 1)); (1. + 200. * m[a.min(511)..z.min(512)].iter().sum::<f32>() / N as f32).ln() }).collect()
    }).collect();
    let mut on: Vec<f64> = (0..n).map(|i| if i < 2 { 0. } else { spec[i].iter().zip(&spec[i - 2]).map(|(a, b)| (a - b).max(0.) as f64).sum() }).collect();
    // Kurangi rata-rata lokal, lalu normalkan.
    let r = (fr * 0.5) as usize;
    let avg: Vec<f64> = (0..n).map(|i| { let (a, z) = (i.saturating_sub(r), (i + r).min(n)); on[a..z].iter().sum::<f64>() / (z - a) as f64 }).collect();
    on.iter_mut().zip(avg).for_each(|(o, a)| *o = (*o - a).max(0.));
    let sd = (on.iter().map(|v| v * v).sum::<f64>() / n as f64).sqrt();
    if sd < 1e-3 {
        return None;
    }
    on.iter_mut().for_each(|v| *v /= sd);
    // Tempo dari autokorelasi, dengan kecenderungan ke sekitar 120 BPM.
    let ac = |lag: f64| { let (a, f) = (lag as usize, lag.fract()); (0..n.saturating_sub(a + 1)).map(|i| on[i] * (on[i + a] * (1. - f) + on[i + a + 1] * f)).sum::<f64>() / (n - a) as f64 };
    let (mut best, mut lag) = (f64::MIN, 0.);
    let mut bpm = 60.;
    while bpm <= 200. {
        let l = fr * 60. / bpm;
        if l * 4. < n as f64 {
            let w = (-0.5 * ((bpm / 120f64).log2() / 0.9).powi(2)).exp();
            let v = (ac(l) + 0.5 * ac(2. * l) + 0.25 * ac(4. * l)) * w;
            if v > best { (best, lag) = (v, l) }
        }
        bpm += 0.25;
    }
    if lag <= 0. {
        return None;
    }
    let (mut score, mut prev) = (vec![0f64; n], vec![usize::MAX; n]);
    let (a, z) = ((lag * 0.5) as usize, (lag * 2.) as usize);
    for i in 0..n {
        let mut b = (0., usize::MAX);
        for d in a.max(1)..=z.min(i) {
            let v = score[i - d] - 100. * (d as f64 / lag).ln().powi(2);
            if v > b.0 { b = (v, i - d) }
        }
        score[i] = on[i] + b.0;
        prev[i] = b.1;
    }
    let tail = n.saturating_sub(lag as usize + 1);
    let mut i = (tail..n).max_by(|a, b| score[*a].total_cmp(&score[*b]))?;
    let mut t = vec![];
    loop {
        // Puncak serangan berada di tengah jendela analisis.
        t.push((i as f64 * HOP as f64 + N as f64 / 2.) * k as f64 / rate as f64);
        if prev[i] == usize::MAX { break }
        i = prev[i];
    }
    t.reverse();
    Some(Beats { bpm: 60. * fr / lag, times: t })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bm_core::noise::rnd;
    fn song(bpm: f64, start: f64) -> Vec<[f32; 2]> {
        let r = 44_100.;
        (0..(20. * r) as usize).map(|i| {
            let t = i as f64 / r - start;
            let b = 60. / bpm;
            let (p, h) = (t.rem_euclid(b), t.rem_euclid(b / 2.));
            let kick = if t > 0. { (p * 55. * 6.28).sin() * (-p * 18.).exp() } else { 0. };
            let hat = if t > 0. { (rnd(1, i as u64) - 0.5) * (-h * 70.).exp() * 0.25 } else { 0. };
            let pad = (t * 220. * 6.28).sin() * 0.08;
            [(kick * 0.7 + hat + pad) as f32; 2]
        }).collect()
    }
    #[test]
    fn finds_tempo_and_phase() {
        for (bpm, s) in [(90., 0.31), (120., 0.), (128., 0.5), (150., 0.2)] {
            let b = detect(&song(bpm, s), 44_100).unwrap();
            assert!((b.bpm - bpm).abs() < 2., "{bpm} → {}", b.bpm);
            let p = 60. / bpm;
            let bad = b.times.iter().filter(|t| **t > s + 0.1).filter(|t| { let e = (*t - s).rem_euclid(p); e.min(p - e) > 0.045 }).count();
            assert!(bad <= b.times.len() / 10, "{bpm}: {bad} dari {}", b.times.len());
        }
    }
    #[test]
    fn silence_has_no_beats() {
        assert!(detect(&vec![[0.; 2]; 400_000], 44_100).is_none());
        assert!(detect(&[], 44_100).is_none());
    }
}
