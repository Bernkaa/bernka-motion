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
pub const MISSING: &str = "FFmpeg tidak ditemukan. Pasang FFmpeg (mis. `winget install Gyan.FFmpeg`) atau pilih foldernya di Pengaturan.";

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

pub fn probe(p: &Path) -> Result<Footage, String> {
    let o = command("ffprobe").args(["-v", "error", "-print_format", "json", "-show_streams", "-show_format"]).arg(p).output().map_err(|_| MISSING.to_string())?;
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
        return Ok(Footage { path, kind: FootageKind::Video, w, h, fps, dur: num(&v["duration"]).filter(|d| *d > 0.).unwrap_or(dur).max(1. / fps), has_audio });
    }
    if has_audio && dur > 0. {
        return Ok(Footage { path, kind: FootageKind::Audio, w: 0, h: 0, fps: 0., dur, has_audio });
    }
    Err(format!("Berkas tidak bisa dibaca: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("tidak ada stream")))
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
    fps: f64,
    proc: Option<(Child, ChildStdout)>,
    next: i64,
    last: Option<Buf>,
}
impl Reader {
    pub fn new(f: &Footage) -> Self {
        Reader { path: f.path.clone(), w: f.w as usize, h: f.h as usize, fps: f.fps, proc: None, next: 0, last: None }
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
        if i > 0 {
            // Seperempat frame lebih awal supaya pembulatan tidak melewati frame tujuan.
            c.args(["-ss", &format!("{:.6}", (i as f64 - 0.25) / self.fps)]);
        }
        let vf = format!("fps={:.6}:round=near,scale={}:{}", self.fps, self.w, self.h);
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
                let b = Buf::from_rgba8(self.w, self.h, &d);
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
