//! Uji pelacak kamera pada video nyata.
//! kamera_nyata <video> <frame awal> <jumlah> <lebar kerja> [pose sebenarnya: teks 16 angka per baris, kamera→dunia] [langkah]
use bm_vision::{camera::*, Gray};
use glam::{DMat4, DVec3};
use std::io::Read;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (s, n, w): (usize, usize, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap(), a[3].parse().unwrap());
    let probe = std::process::Command::new("ffprobe").args(["-v", "error", "-select_streams", "v", "-show_entries", "stream=width,height", "-of", "csv=p=0", &a[0]]).output().unwrap();
    let d: Vec<usize> = String::from_utf8_lossy(&probe.stdout).trim().split(',').filter_map(|v| v.parse().ok()).collect();
    let h = w * d[1] / d[0];
    let mut p = std::process::Command::new("ffmpeg").args(["-v", "error", "-i", &a[0], "-vf", &format!("select='between(n,{s},{})',scale={w}:{h}", s + n - 1), "-vsync", "0", "-f", "rawvideo", "-pix_fmt", "gray", "-"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut o = p.stdout.take().unwrap();
    let mut b = vec![0u8; w * h];
    let t0 = std::time::Instant::now();
    let mut tr = Tracks::new(400);
    while o.read_exact(&mut b).is_ok() { tr.push(Gray { w, h, d: b.iter().map(|v| *v as f32 / 255.).collect() }, &|_, _| true) }
    let t1 = t0.elapsed();
    let r = solve(&tr.trails, tr.n, w as f64, None, &|_, _| true);
    print!("{} [{s}+{}] lacak {:.1}s hitung {:.1}s: ", a[0].rsplit('/').next().unwrap(), tr.n, t1.as_secs_f32(), (t0.elapsed() - t1).as_secs_f32());
    let r = match r { Ok(r) => r, Err(e) => return println!("GAGAL {e}") };
    print!("fokus {:.3} x lebar, titik {}, rms {:.2} px, tripod {}", r.focal / w as f64, r.points.len(), r.rms, r.nodal);
    if let Some(g) = a.get(4).filter(|g| *g != "-") {
        let g: Vec<DMat4> = std::fs::read_to_string(g).unwrap().lines().skip(s).take(tr.n).map(|l| { let v: Vec<f64> = l.split_whitespace().map(|v| v.parse().unwrap()).collect(); DMat4::from_cols_slice(&v).transpose() }).collect();
        let q: Vec<DVec3> = g.iter().map(|m| (g[0].inverse() * *m).w_axis.truncate()).collect();
        let c: Vec<DVec3> = r.cams.iter().map(|c| c.center()).collect();
        // Samakan skala, putaran, dan geser (Umeyama lewat iterasi sederhana).
        let (e, rot) = fit(&c, &q);
        let len: f64 = q.windows(2).map(|w| (w[1] - w[0]).length()).sum();
        let ang = |k: usize| { let a = r.cams[k].r.transpose(); let b = glam::DMat3::from_mat4(g[0].inverse() * g[k]); let d = rot * a * rot.transpose() * b.transpose(); ((d.x_axis.x + d.y_axis.y + d.z_axis.z - 1.) / 2.).clamp(-1., 1.).acos().to_degrees() };
        print!(", lintasan meleset {:.2}% dari {len:.2} m, putaran akhir meleset {:.2} derajat", e / len * 100., ang(q.len() - 1));
    }
    println!();
}
fn fit(a: &[DVec3], b: &[DVec3]) -> (f64, glam::DMat3) {
    let n = a.len() as f64;
    let (ma, mb) = (a.iter().sum::<DVec3>() / n, b.iter().sum::<DVec3>() / n);
    let mut r = glam::DMat3::IDENTITY;
    let mut s = 1.;
    for _ in 0..200 {
        let (mut h, mut g) = (glam::DMat3::ZERO, DVec3::ZERO);
        let (mut num, mut den) = (0., 0.);
        for (x, y) in a.iter().zip(b) {
            let (p, q) = (r * (*x - ma), *y - mb);
            num += p.dot(q);
            den += p.length_squared();
        }
        s = num / den;
        for (x, y) in a.iter().zip(b) {
            let (p, q) = (r * (*x - ma) * s, *y - mb);
            h += glam::DMat3::IDENTITY * p.length_squared() - glam::DMat3::from_cols(p * p.x, p * p.y, p * p.z);
            g += p.cross(q);
        }
        let w = (h + glam::DMat3::IDENTITY * 1e-9).inverse() * g;
        if w.length() > 1e-12 { r = glam::DMat3::from_axis_angle(w.normalize(), w.length().min(0.5)) * r }
    }
    ((a.iter().zip(b).map(|(x, y)| (r * (*x - ma) * s - (*y - mb)).length_squared()).sum::<f64>() / n).sqrt(), r)
}
