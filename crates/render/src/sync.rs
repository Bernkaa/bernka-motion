//! Mencari selisih waktu dua rekaman dari kejadian yang sama lewat kecocokan suaranya.
use crate::Audio;
use rayon::prelude::*;

/// Lonjakan energi per jendela, dinormalkan. Lonjakan lebih tahan beda mikrofon dan volume daripada gelombangnya.
fn onset(a: &Audio, hz: f64, from: f64, to: f64) -> Vec<f32> {
    let w = a.rate as f64 / hz;
    let (i0, i1) = ((from * hz).floor() as i64, (to * hz).ceil() as i64);
    let e: Vec<f32> = (i0 - 1..i1).into_par_iter().map(|i| {
        let (x, y) = (((i as f64 * w).max(0.)) as usize, (((i + 1) as f64 * w).max(0.)) as usize);
        let s = &a.data[x.min(a.data.len())..y.min(a.data.len())];
        (s.iter().map(|v| ((v[0] + v[1]) * 0.5).powi(2)).sum::<f32>() / s.len().max(1) as f32 + 1e-7).ln()
    }).collect();
    let mut d: Vec<f32> = e.windows(2).map(|q| (q[1] - q[0]).max(0.)).collect();
    let m = d.iter().sum::<f32>() / d.len().max(1) as f32;
    d.iter_mut().for_each(|v| *v -= m);
    d
}
/// Kecocokan `b` yang digeser `k` terhadap `a`, dinormalkan ke bagian yang bertumpuk.
fn score(a: &[f32], b: &[f32], k: i64) -> f32 {
    let (x, y) = (k.max(0) as usize, (-k).max(0) as usize);
    if x >= a.len() || y >= b.len() { return 0. }
    let (mut s, mut p, mut q) = (0f32, 1e-6f32, 1e-6f32);
    for (u, v) in a[x..].iter().zip(&b[y..]) { s += u * v; p += u * u; q += v * v }
    s / (p * q).sqrt()
}
/// Detik di `a` tempat awal `b` berada; `None` bila tidak ada kecocokan yang meyakinkan.
pub fn offset(a: &Audio, b: &Audio) -> Option<f64> {
    let len = |a: &Audio| a.data.len() as f64 / a.rate.max(1) as f64;
    let (la, lb) = (len(a), len(b));
    if la < 1. || lb < 1. { return None }
    const HZ: f64 = 50.;
    let (x, y) = (onset(a, HZ, 0., la), onset(b, HZ, 0., lb));
    // Bagian yang bertumpuk minimal dua detik atau setengah rekaman terpendek.
    let min = ((la.min(lb) * 0.5).min(2.) * HZ) as i64;
    let r: Vec<(f32, i64)> = (min - y.len() as i64..=x.len() as i64 - min).into_par_iter().map(|k| { let n = (x.len() as i64 - k.max(0)).min(y.len() as i64 - (-k).max(0)); (score(&x, &y, k) * (n as f32 / (n as f32 + 4. * HZ as f32)).sqrt(), k) }).collect();
    let best = *r.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    // Puncak harus menonjol dari puncak lain; suara yang tidak berhubungan menghasilkan banyak puncak serupa.
    let second = r.iter().filter(|q| (q.1 - best.1).abs() > 5).map(|q| q.0).fold(0f32, f32::max);
    if best.0 < 0.12 || best.0 < second * 1.35 { return None }
    // Perhalus sampai milidetik di sekitar puncak.
    let c = best.1 as f64 / HZ;
    let from = c.max(0.);
    let dur = (la - from).min(lb - (-c).max(0.)).min(30.);
    const F: f64 = 1000.;
    let (x, y) = (onset(a, F, from, from + dur), onset(b, F, (-c).max(0.), (-c).max(0.) + dur));
    let k = (-40i64..=40).into_par_iter().map(|k| (score(&x, &y, k), k)).max_by(|a, b| a.0.total_cmp(&b.0))?.1;
    Some(c + k as f64 / F)
}
#[cfg(test)]
mod tests {
    use super::*;
    use bm_core::noise::rnd;
    /// Ketukan acak dengan derau; `gain` dan benih derau meniru mikrofon berbeda.
    fn clip(from: f64, dur: f64, gain: f32, noise: u64, tune: u64) -> Audio {
        let rate = 22_050;
        let beats: Vec<f64> = { let mut t = 0.; (0..400).map(|i| { t += 0.12 + rnd(tune, i) * 0.7; t }).collect() };
        let data = (0..(dur * rate as f64) as usize).map(|i| {
            let t = from + i as f64 / rate as f64;
            let s: f64 = beats.iter().filter(|b| t >= **b && t - **b < 0.2).map(|b| (-(t - b) * 30.).exp() * ((t - b) * 1400.).sin()).sum();
            let v = (s as f32 * gain) + (rnd(noise, i as u64) as f32 - 0.5) * 0.04;
            [v, v]
        }).collect();
        Audio { rate, data }
    }
    #[test]
    fn two_recordings_of_one_event_line_up() {
        let a = clip(3., 40., 0.8, 1, 5);
        for (from, want) in [(10.123, 7.123), (1.5, -1.5)] {
            let d = offset(&a, &clip(from, 15., 0.25, 9, 5)).expect("cocok");
            assert!((d - want).abs() < 0.004, "{d} {want}");
        }
        assert_eq!(offset(&a, &clip(5., 15., 0.5, 3, 77)), None);
    }
}
