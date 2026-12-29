//! roto_nyata <video> <awal> <jumlah> <keluaran.png> <coretan: +|-x,y,x,y,...;...> (koordinat gambar kerja) [radius]
use bm_vision::{roto::*, Rgb};
use std::io::{Read, Write};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (s, n): (usize, usize) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let probe = std::process::Command::new("ffprobe").args(["-v", "error", "-select_streams", "v", "-show_entries", "stream=width,height", "-of", "csv=p=0", &a[0]]).output().unwrap();
    let d: Vec<usize> = String::from_utf8_lossy(&probe.stdout).trim().split(',').filter_map(|v| v.parse().ok()).collect();
    let (w, h) = work_size(d[0], d[1]);
    let mut p = std::process::Command::new("ffmpeg").args(["-v", "error", "-i", &a[0], "-vf", &format!("select='between(n,{s},{})',scale={w}:{h}", s + n - 1), "-vsync", "0", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"]).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut o = p.stdout.take().unwrap();
    let mut b = vec![0u8; w * h * 3];
    let r: f32 = a.get(5).map_or(6., |r| r.parse().unwrap());
    let sets: Vec<Vec<Stroke>> = a[4].split('|').map(|x| x.split(';').map(|s| { let v: Vec<f32> = s[1..].split(',').map(|v| v.parse().unwrap()).collect(); Stroke { add: s.starts_with('+'), dabs: v.chunks(2).map(|c| Dab { x: c[0], y: c[1], r }).collect() } }).collect()).collect();
    let mut pr: Option<Propagator> = None;
    let mut out = vec![];
    let every = (n - 1).max(1) as f32 / 7.;
    let mut k = 0;
    let t = std::time::Instant::now();
    while o.read_exact(&mut b).is_ok() {
        let img = Rgb { w, h, d: b.chunks(3).map(|c| [c[0] as f32 / 255., c[1] as f32 / 255., c[2] as f32 / 255.]).collect() };
        let m = match &mut pr { None => { let mut m = select(&img, &sets[0], None); let mut all = sets[0].clone(); for c in sets[1..].iter().flatten() { all.push(c.clone()); let t = std::time::Instant::now(); m = select(&img, &all, Some(&m)); println!("koreksi {} ms", t.elapsed().as_millis()) } pr = Some(Propagator::new(img.clone(), m.clone())); m } Some(p) => p.step(img.clone()).clone() };
        if k as f32 + 0.5 >= out.len() as f32 * every {
            let sd = m.distance();
            out.push(img.d.iter().zip(&sd).flat_map(|(c, d)| { let c = if d.abs() < 1.3 { [1., 0.1, 0.8] } else if *d > 0. { *c } else { c.map(|v| v * 0.3) }; c.map(|v| (v * 255.) as u8) }).collect::<Vec<u8>>());
        }
        k += 1;
    }
    println!("{} frame, {:.0} ms/frame", k, t.elapsed().as_millis() as f32 / k as f32);
    let mut f = std::process::Command::new("ffmpeg").args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", &format!("{w}x{h}"), "-i", "-", "-vf", "scale=360:-2,tile=4x2", "-frames:v", "1", &a[3]]).stdin(std::process::Stdio::piped()).spawn().unwrap();
    let mut i = f.stdin.take().unwrap();
    out.iter().for_each(|x| i.write_all(x).unwrap());
    drop(i);
    f.wait().unwrap();
}
