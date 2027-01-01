//! Pembungkus proses `ffmpeg`/`ffprobe`.
use bm_core::{Footage, FootageKind};
use bm_render::{Audio, Buf};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};

static CUSTOM: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Setel folder FFmpeg pilihan pengguna.
pub fn set_dir(d: Option<PathBuf>) {
    *CUSTOM.lock().unwrap() = d;
}
fn exe(name: &str) -> PathBuf {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let mut dirs: Vec<PathBuf> = CUSTOM.lock().unwrap().iter().cloned().collect();
    if let Some(d) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
        dirs.push(d.join("ffmpeg"));
        dirs.push(d);
    }
    // Berkas di samping aplikasi atau pilihan pengguna didahulukan, lalu PATH.
    dirs.into_iter().flat_map(|d| [d.join("bin").join(&file), d.join(&file)]).find(|p| p.is_file()).unwrap_or_else(|| file.into())
}
pub fn command(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(exe(name));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // tanpa jendela konsol
    }
    c
}
pub fn available() -> bool {
    command("ffmpeg").arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}
pub const MISSING: &str = "FFmpeg tidak ditemukan. Pasang ulang Bernka Motion, atau pilih folder FFmpeg di Pengaturan.";

/// Encoder yang tersedia pada FFmpeg terpasang.
pub fn has_encoder(n: &str) -> bool {
    static L: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    let mut g = L.get_or_init(Default::default).lock().unwrap();
    let s = g.get_or_insert_with(|| command("ffmpeg").args(["-hide_banner", "-encoders"]).output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default());
    s.split_whitespace().any(|w| w == n)
}
fn ratio(s: &str) -> f64 {
    let mut i = s.split('/').filter_map(|x| x.parse::<f64>().ok());
    match (i.next(), i.next()) { (Some(a), Some(b)) if b > 0. => a / b, (Some(a), None) => a, _ => 0. }
}

/// Dekode video di kartu grafis bila FFmpeg dan drivernya mendukung; bila tidak, FFmpeg kembali ke prosesor.
pub static HW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Buat proxy: MP4 H.264 setengah ukuran tanpa suara, dengan frame rate yang sama.
pub fn make_proxy(src: &Path, out: &Path, w: u32, fps: f64, tick: &dyn Fn(f64) -> bool) -> Result<(), String> {
    use std::io::BufRead;
    let w = (w / 2).max(2) / 2 * 2;
    let tmp = out.with_extension("sebagian.mp4");
    let mut p = command("ffmpeg").args(["-y", "-v", "error", "-progress", "pipe:1", "-i"]).arg(src).args(["-an", "-vf", &format!("fps={fps:.6},scale={w}:-2"), "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-g", "15", "-pix_fmt", "yuv420p"]).arg(&tmp).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| MISSING.to_string())?;
    let mut ok = true;
    if let Some(o) = p.stdout.take() {
        for l in std::io::BufReader::new(o).lines().map_while(Result::ok) { if let Some(t) = l.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) { if !tick(t / 1e6) { ok = false; let _ = p.kill(); break } } }
    }
    let st = p.wait().map_err(|e| e.to_string())?;
    if !ok || !st.success() { let _ = std::fs::remove_file(&tmp); return Err(if ok { "FFmpeg gagal membuat proxy".into() } else { "Dibatalkan".into() }) }
    std::fs::rename(&tmp, out).map_err(|e| e.to_string())
}
pub fn probe(p: &Path) -> Result<Footage, String> {
    // FFmpeg bawaan installer tidak menyertakan ffprobe; info dibaca dari keluaran ffmpeg.
    let Ok(o) = command("ffprobe").args(["-v", "error", "-print_format", "json", "-show_streams", "-show_format"]).arg(p).output() else {
        let o = command("ffmpeg").args(["-hide_banner", "-i"]).arg(p).stdin(Stdio::null()).output().map_err(|_| MISSING.to_string())?;
        return parse_info(&p.to_string_lossy(), &String::from_utf8_lossy(&o.stderr));
    };
    let j: serde_json::Value = serde_json::from_slice(&o.stdout).map_err(|e| e.to_string())?;
    let st = j["streams"].as_array().cloned().unwrap_or_default();
    // Sampul album pada MP3/M4A bukan video.
    let v = st.iter().find(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] != 1);
    let has_audio = st.iter().any(|s| s["codec_type"] == "audio");
    let num = |x: &serde_json::Value| x.as_str().and_then(|s| s.parse::<f64>().ok());
    let dur = num(&j["format"]["duration"]).or_else(|| st.iter().find_map(|s| num(&s["duration"]))).unwrap_or(0.);
    let path = p.to_string_lossy().to_string();
    if let Some(v) = v {
        let (mut w, mut h) = (v["width"].as_u64().unwrap_or(0) as u32, v["height"].as_u64().unwrap_or(0) as u32);
        let rot = v["side_data_list"].as_array().and_then(|a| a.iter().find_map(|x| x["rotation"].as_f64())).unwrap_or(0.);
        if (rot.abs() / 90.).round() as i64 % 2 == 1 {
            std::mem::swap(&mut w, &mut h);
        }
        let mut fps = ratio(v["avg_frame_rate"].as_str().unwrap_or(""));
        if fps <= 0. {
            fps = ratio(v["r_frame_rate"].as_str().unwrap_or(""));
        }
        if w == 0 || h == 0 {
            return Err("Ukuran video tidak terbaca".into());
        }
        let fps = if fps > 0. { fps.min(240.) } else { 25. };
        return Ok(Footage { path, kind: FootageKind::Video, w, h, fps, dur: num(&v["duration"]).filter(|d| *d > 0.).unwrap_or(dur).max(1. / fps), has_audio, rate: 1., loops: 1, proxy: None, interp: Default::default() });
    }
    if has_audio && dur > 0. {
        return Ok(Footage { path, kind: FootageKind::Audio, w: 0, h: 0, fps: 0., dur, has_audio, rate: 1., loops: 1, proxy: None, interp: Default::default() });
    }
    Err(format!("Berkas tidak bisa dibaca: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("tidak ada stream")))
}

/// Angka fps yang dibulatkan FFmpeg dikembalikan ke pecahan NTSC aslinya.
fn exact_fps(f: f64) -> f64 {
    [24., 30., 48., 60., 120., 240.].into_iter().map(|b| b * 1000. / 1001.).find(|n| (n - f).abs() < 0.006).unwrap_or(f)
}
/// Baca keluaran `ffmpeg -i`.
fn parse_info(path: &str, s: &str) -> Result<Footage, String> {
    let dur = s.lines().find_map(|l| l.trim().strip_prefix("Duration: ")).and_then(|l| l.split(',').next()).and_then(|t| t.split(':').try_fold(0., |a, x| Some(a * 60. + x.trim().parse::<f64>().ok()?))).unwrap_or(0.);
    // Hanya stream masukan; sampul album bukan video.
    let st: Vec<&str> = s.lines().map(str::trim).filter(|l| l.starts_with("Stream #")).collect();
    let has_audio = st.iter().any(|l| l.contains(": Audio: "));
    if let Some(v) = st.iter().find(|l| l.contains(": Video: ") && !l.contains("(attached pic)")) {
        // Koma di dalam kurung tidak memisahkan kolom.
        let mut d = 0;
        let cols: Vec<&str> = v.split(|c| { match c { '(' | '[' => d += 1, ')' | ']' => d -= 1, _ => {} } c == ',' && d == 0 }).map(str::trim).collect();
        let size = cols.iter().skip(1).find_map(|c| { let (a, b) = c.split(' ').next()?.split_once('x')?; Some((a.parse::<u32>().ok()?, b.parse::<u32>().ok()?)) });
        let rate = |u: &str| cols.iter().find_map(|c| c.strip_suffix(u)?.trim().parse::<f64>().ok()).filter(|f| *f > 0.);
        let (mut w, mut h) = size.filter(|s| s.0 > 0 && s.1 > 0).ok_or("Ukuran video tidak terbaca")?;
        let fps = exact_fps(rate(" fps").or_else(|| rate(" tbr")).unwrap_or(25.)).min(240.);
        let rot = s.lines().find_map(|l| l.split_once("rotation of ")?.1.split(' ').next()?.parse::<f64>().ok()).unwrap_or(0.);
        if (rot.abs() / 90.).round() as i64 % 2 == 1 {
            std::mem::swap(&mut w, &mut h);
        }
        return Ok(Footage { path: path.into(), kind: FootageKind::Video, w, h, fps, dur: dur.max(1. / fps), has_audio, rate: 1., loops: 1, proxy: None, interp: Default::default() });
    }
    if has_audio && dur > 0. {
        return Ok(Footage { path: path.into(), kind: FootageKind::Audio, w: 0, h: 0, fps: 0., dur, has_audio, rate: 1., loops: 1, proxy: None, interp: Default::default() });
    }
    Err(format!("Berkas tidak bisa dibaca: {}", s.lines().rev().find(|l| !l.trim().is_empty() && !l.contains("At least one output")).unwrap_or("tidak ada stream").trim()))
}

pub fn decode_audio(p: &Path) -> Result<Audio, String> {
    let o = command("ffmpeg").args(["-v", "error", "-i"]).arg(p).args(["-vn", "-f", "f32le", "-ac", "2", "-ar", "48000", "-"]).stdin(Stdio::null()).output().map_err(|_| MISSING.to_string())?;
    if o.stdout.is_empty() {
        return Err(String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("Audio kosong").to_string());
    }
    let f = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    Ok(Audio { rate: 48_000, data: o.stdout.chunks_exact(8).map(|c| [f(&c[..4]), f(&c[4..])]).collect() })
}

/// Pembaca video berurutan; melompat hanya bila perlu.
pub struct Reader {
    path: String,
    w: usize,
    h: usize,
    scale: f32,
    fps: f64,
    proc: Option<(Child, ChildStdout)>,
    next: i64,
    last: Option<Buf>,
}
impl Reader {
    /// `scale` di bawah 1 membaca gambar yang diperkecil, untuk pratinjau.
    pub fn new(f: &Footage, scale: f32) -> Self {
        let z = |v: u32| ((v as f32 * scale).round() as usize).max(1);
        Reader { path: f.path.clone(), w: z(f.w), h: z(f.h), scale, fps: f.fps / if f.rate > 0. { f.rate } else { 1. }, proc: None, next: 0, last: None }
    }
    fn stop(&mut self) {
        if let Some((mut c, o)) = self.proc.take() {
            drop(o);
            let _ = c.kill();
            let _ = c.wait();
        }
    }
    fn start(&mut self, i: i64) -> Result<(), String> {
        self.stop();
        let mut c = command("ffmpeg");
        c.args(["-v", "error"]);
        if HW.load(std::sync::atomic::Ordering::Relaxed) { c.args(["-hwaccel", "auto"]); }
        if i > 0 {
            // Seperempat frame lebih awal supaya pembulatan tidak melewati frame tujuan.
            c.args(["-ss", &format!("{:.6}", (i as f64 - 0.25) / self.fps)]);
        }
        let flags = if self.scale < 1. { "fast_bilinear" } else { "bicubic+accurate_rnd+full_chroma_int+full_chroma_inp" };
        let vf = format!("fps={:.6}:round=near,scale={}:{}:flags={flags}", self.fps, self.w, self.h);
        let mut p = c.arg("-i").arg(&self.path).args(["-an", "-vf", &vf, "-f", "rawvideo", "-pix_fmt", "rgba", "-"]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| MISSING.to_string())?;
        let o = p.stdout.take().ok_or("Tidak ada keluaran FFmpeg")?;
        self.proc = Some((p, o));
        self.next = i;
        Ok(())
    }
    pub fn read(&mut self, i: i64) -> Result<Buf, String> {
        if self.proc.is_none() || i < self.next || i > self.next + 48 {
            self.start(i)?;
        }
        let mut d = vec![0u8; self.w * self.h * 4];
        loop {
            let ok = self.proc.as_mut().is_some_and(|p| p.1.read_exact(&mut d).is_ok());
            if !ok {
                self.stop();
                // Ujung berkas: durasi metadata kadang lebih panjang dari frame yang ada.
                return self.last.clone().ok_or_else(|| "Frame video tidak bisa dibaca".into());
            }
            self.next += 1;
            if self.next > i {
                let mut b = Buf::from_rgba8(self.w, self.h, &d);
                b.scale = self.scale;
                self.last = Some(b.clone());
                return Ok(b);
            }
        }
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn info_from_ffmpeg_output() {
        let s = "  Duration: 00:01:02.50, start: 0.0, bitrate: 1 kb/s\n  Stream #0:0[0x1](und): Video: hevc (Main) (hvc1 / 0x31637668), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 780 kb/s, 29.97 fps, 30 tbr, 15360 tbn (default)\n      Side data:\n        displaymatrix: rotation of -90.00 degrees\n  Stream #0:1(und): Audio: aac (LC), 44100 Hz, mono";
        let f = parse_info("a.mp4", s).unwrap();
        assert_eq!((f.w, f.h, f.dur, f.has_audio), (1080, 1920, 62.5, true));
        assert_eq!(f.fps, 30000. / 1001.);
        let s = "  Duration: 00:00:03.00\n  Stream #0:0: Audio: mp3, 44100 Hz\n  Stream #0:1: Video: mjpeg, yuvj444p(pc), 500x500, 90k tbr (attached pic)";
        assert_eq!(parse_info("a.mp3", s).unwrap().kind, FootageKind::Audio);
        assert!(parse_info("x", "x: Invalid data found when processing input").unwrap_err().contains("Invalid data"));
    }
    /// Kedua jalur harus sepakat pada berkas sungguhan.
    #[test]
    fn info_matches_ffprobe() {
        if !available() || command("ffprobe").arg("-version").output().is_err() {
            return;
        }
        let d = std::env::temp_dir();
        for (rate, name) in [("30", "a.mp4"), ("24000/1001", "b.mkv"), ("25", "c.webm"), ("60", "d.mov")] {
            let p = d.join(format!("bm-info-{}-{name}", std::process::id()));
            let src = format!("testsrc=s=320x180:r={rate}:d=1");
            assert!(command("ffmpeg").args(["-y", "-v", "error", "-f", "lavfi", "-i", &src, "-f", "lavfi", "-i", "sine=d=1"]).arg(&p).status().unwrap().success());
            let a = probe(&p).unwrap();
            let o = command("ffmpeg").args(["-hide_banner", "-i"]).arg(&p).output().unwrap();
            let b = parse_info(&a.path, &String::from_utf8_lossy(&o.stderr)).unwrap();
            std::fs::remove_file(&p).unwrap();
            assert_eq!((a.w, a.h, a.has_audio, &a.kind), (b.w, b.h, b.has_audio, &b.kind), "{name}");
            assert!((a.fps - b.fps).abs() < 0.001 && (a.dur - b.dur).abs() < 0.06, "{name}: {a:?} {b:?}");
        }
    }
}
