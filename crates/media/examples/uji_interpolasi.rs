//! Buang tiap frame ganjil, bangun lagi, lalu bandingkan dengan aslinya (PSNR).
use bm_render::{retime, Buf, Media};
use std::sync::Arc;
fn psnr(a: &Buf, b: &Buf) -> f64 {
    let e: f64 = a.px.iter().zip(&b.px).map(|(p, q)| (0..3).map(|i| ((p[i] - q[i]) as f64).powi(2)).sum::<f64>()).sum::<f64>() / (a.px.len() * 3) as f64;
    -10. * e.max(1e-9).log10()
}
fn main() {
    for p in std::env::args().skip(1) {
        let m = bm_media::MediaStore::default();
        let f = bm_media::probe(std::path::Path::new(&p)).unwrap();
        let c = retime::FlowCache::default();
        let (mut s, mut n, mut ms) = ([0f64; 3], 0, 0.);
        for i in (20..120i64).step_by(10) {
            let g = |i: i64| m.frame(&f, i as f64 / f.fps + 1e-6);
            let (Some(a), Some(t), Some(b)) = (g(i), g(i + 1), g(i + 2)) else { break };
            let t0 = std::time::Instant::now();
            let o = retime::between(&c, &a, &b, 0.5);
            ms += t0.elapsed().as_secs_f64() * 1000.;
            let k = retime::blend(&[(a.clone(), 0.5), (b.clone(), 0.5)]).unwrap();
            for (x, y) in s.iter_mut().zip([psnr(&a, &t), psnr(&k, &t), psnr(&o, &t)]) { *x += y }
            n += 1;
            let _: Arc<Buf> = a;
        }
        let k = n.max(1) as f64;
        println!("{:28} {}x{}  diulang {:.2}  campur {:.2}  gerak {:.2} dB  {:.0} ms", p.rsplit('/').next().unwrap(), f.w, f.h, s[0] / k, s[1] / k, s[2] / k, ms / k);
    }
}
