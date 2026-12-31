//! Render ke berkas. Dipakai render queue GUI dan CLI.
use crate::ffmpeg;
use bm_core::Project;
use bm_render::{ContentCache, Media, Renderer};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Mp4H264,
    Mp4H265,
    MovProRes,
    WebmVp9,
    Gif,
    PngSeq,
    Wav,
    Mp4H265x10,
    PngSeq16,
    ExrSeq,
}
impl Format {
    pub const ALL: &'static [(Format, &'static str, &'static str)] = &[
        (Format::Mp4H264, "MP4 (H.264)", "mp4"),
        (Format::Mp4H265, "MP4 (H.265/HEVC)", "mp4"),
        (Format::MovProRes, "MOV (ProRes 4444 + alpha)", "mov"),
        (Format::WebmVp9, "WebM (VP9 + alpha)", "webm"),
        (Format::Gif, "GIF animasi", "gif"),
        (Format::PngSeq, "Urutan PNG + alpha", "png"),
        (Format::Mp4H265x10, "MP4 (H.265 10-bit)", "mp4"),
        (Format::PngSeq16, "Urutan PNG 16-bit + alpha", "png"),
        (Format::ExrSeq, "Urutan OpenEXR 32-bit + alpha", "exr"),
        (Format::Wav, "Audio WAV", "wav"),
    ];
    pub fn label(self) -> &'static str {
        Self::ALL.iter().find(|f| f.0 == self).map_or("", |f| f.1)
    }
    pub fn ext(self) -> &'static str {
        Self::ALL.iter().find(|f| f.0 == self).map_or("", |f| f.2)
    }
    pub fn needs_ffmpeg(self) -> bool {
        !matches!(self, Format::Gif | Format::Wav) && !self.sequence()
    }
    pub fn alpha(self) -> bool {
        matches!(self, Format::MovProRes | Format::WebmVp9) || self.sequence()
    }
    /// Satu berkas per frame.
    pub fn sequence(self) -> bool {
        matches!(self, Format::PngSeq | Format::PngSeq16 | Format::ExrSeq)
    }
    /// Frame dikirim 16 bit per kanal supaya gradasi halus tidak bergaris.
    pub fn deep(self) -> bool {
        matches!(self, Format::MovProRes | Format::Mp4H265x10 | Format::PngSeq16)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub format: Format,
    pub out: PathBuf,
    /// 1 = penuh, 0.5 = setengah.
    pub scale: f32,
    /// CRF: makin kecil makin bagus.
    pub quality: u32,
    pub range: (f64, f64),
    pub alpha: bool,
    pub audio: bool,
}
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    pub total: AtomicU64,
    pub cancel: AtomicBool,
}
const RATE: u32 = 48_000;

fn write_wav(p: &Path, r: &Renderer, cid: u64, t0: f64, dur: f64, pr: &Progress, count: bool) -> Result<(), String> {
    let e = |e: hound::Error| format!("Gagal menulis WAV: {e}");
    let mut w = hound::WavWriter::create(p, hound::WavSpec { channels: 2, sample_rate: RATE, bits_per_sample: 24, sample_format: hound::SampleFormat::Int }).map_err(e)?;
    let n = (dur * RATE as f64).round() as usize;
    if count {
        pr.total.store(n as u64, Relaxed);
    }
    for s in (0..n).step_by(RATE as usize) {
        if pr.cancel.load(Relaxed) {
            return Err("Dibatalkan".into());
        }
        let k = (n - s).min(RATE as usize);
        for v in r.audio(cid, t0 + s as f64 / RATE as f64, k, RATE) {
            for x in v {
                w.write_sample((x.clamp(-1., 1.) * 8_388_607.) as i32).map_err(e)?;
            }
        }
        if count {
            pr.done.store((s + k) as u64, Relaxed);
        }
    }
    w.finalize().map_err(e)
}

/// Render sesuai pengaturan. Berkas setengah jadi dihapus bila gagal atau dibatalkan.
pub fn render(proj: &Project, media: &dyn Media, cid: u64, s: &Settings, pr: &Progress) -> Result<(), String> {
    let r = run(proj, media, cid, s, pr);
    if r.is_err() && !s.format.sequence() {
        let _ = std::fs::remove_file(part(&s.out));
    }
    r
}
fn part(p: &Path) -> PathBuf {
    let e = p.extension().and_then(|e| e.to_str()).unwrap_or("tmp");
    p.with_extension(format!("part.{e}"))
}
fn run(proj: &Project, media: &dyn Media, cid: u64, s: &Settings, pr: &Progress) -> Result<(), String> {
    let c = proj.comp(cid).ok_or("Komposisi tidak ditemukan")?;
    let cache = ContentCache::default();
    let r = Renderer::new(proj, media, &cache).with_gpu();
    let (t0, t1) = (s.range.0.clamp(0., c.dur), s.range.1.clamp(0., c.dur));
    let (f0, n) = (c.frame_of(t0), ((t1 - t0) * c.fps).round().max(1.) as i64);
    if let Some(d) = s.out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d).map_err(|e| format!("Folder tujuan tidak bisa dibuat: {e}"))?;
    }
    let tmp = part(&s.out);
    let finish = || std::fs::rename(&tmp, &s.out).map_err(|e| format!("Berkas akhir tidak bisa ditulis: {e}"));
    if s.format == Format::Wav {
        write_wav(&tmp, &r, cid, t0, t1 - t0, pr, true)?;
        return finish();
    }
    pr.total.store(n as u64, Relaxed);
    // yuv420p butuh ukuran genap.
    let sz = |v: u32| { let v = (v as f32 * s.scale).round().max(1.) as u32; if s.format.needs_ffmpeg() { v.div_ceil(2) * 2 } else { v } };
    let (w, h) = (sz(c.w) as usize, sz(c.h) as usize);
    let alpha = s.alpha && s.format.alpha();
    let frame = |i: i64| -> Result<Vec<u8>, String> {
        if pr.cancel.load(Relaxed) {
            return Err("Dibatalkan".into());
        }
        let t = c.time_of(f0 + i);
        let px = if s.format.deep() { 8 } else { 4 };
        let (bw, bh, d) = if px == 8 {
            let b = r.shown(cid, t, s.scale, !alpha);
            (b.w, b.h, b.px.iter().flat_map(|p| { let k = if p[3] > 0. { 1. / p[3] } else { 0. }; [p[0] * k, p[1] * k, p[2] * k, p[3]] }).flat_map(|v| ((v.clamp(0., 1.) * 65_535. + 0.5) as u16).to_ne_bytes()).collect())
        } else { r.frame_rgba8(cid, t, s.scale, !alpha, false) };
        pr.done.store(i as u64 + 1, Relaxed);
        if (bw, bh) == (w, h) {
            return Ok(d);
        }
        // Ukuran digenapkan dengan mengulang baris dan kolom terakhir.
        Ok((0..w * h).flat_map(|k| { let j = ((k / w).min(bh - 1) * bw + (k % w).min(bw - 1)) * px; d[j..j + px].to_vec() }).collect())
    };
    match s.format {
        Format::ExrSeq => {
            let stem = s.out.file_stem().and_then(|x| x.to_str()).unwrap_or("frame").trim_end_matches('_').to_string();
            for i in 0..n {
                if pr.cancel.load(Relaxed) {
                    return Err("Dibatalkan".into());
                }
                // Cahaya linear, premultiplied, tanpa view transform: bahan mentah untuk aplikasi lain.
                let b = r.frame_f32(cid, c.time_of(f0 + i), s.scale, !alpha);
                let v: Vec<f32> = b.px.iter().flat_map(|p| { let k = if p[3] > 0. { 1. / p[3] } else { 1. }; let l = |c: usize| bm_render::view::lin(p[c] * k) / k; [l(0), l(1), l(2), p[3]] }).collect();
                let p = s.out.with_file_name(format!("{stem}_{:05}.exr", f0 + i));
                let img = image::Rgba32FImage::from_raw(b.w as u32, b.h as u32, v).ok_or("Ukuran frame salah")?;
                img.save(&p).map_err(|e| format!("Gagal menulis {}: {e}", p.display()))?;
                pr.done.store(i as u64 + 1, Relaxed);
            }
            Ok(())
        }
        Format::PngSeq | Format::PngSeq16 => {
            let stem = s.out.file_stem().and_then(|x| x.to_str()).unwrap_or("frame").trim_end_matches('_').to_string();
            for i in 0..n {
                let p = s.out.with_file_name(format!("{stem}_{:05}.png", f0 + i));
                image::save_buffer(&p, &frame(i)?, w as u32, h as u32, if s.format.deep() { image::ColorType::Rgba16 } else { image::ColorType::Rgba8 }).map_err(|e| format!("Gagal menulis {}: {e}", p.display()))?;
            }
            Ok(())
        }
        Format::Gif => {
            let e = |e: image::ImageError| format!("Gagal menulis GIF: {e}");
            {
                let f = std::fs::File::create(&tmp).map_err(|e| format!("Berkas tujuan tidak bisa ditulis: {e}"))?;
                let mut g = image::codecs::gif::GifEncoder::new_with_speed(std::io::BufWriter::new(f), 10);
                g.set_repeat(image::codecs::gif::Repeat::Infinite).map_err(e)?;
                // Banyak pemutar membatasi GIF di 50 fps; lewati frame bila perlu.
                let step = (c.fps / 50.).ceil().max(1.) as i64;
                for i in (0..n).step_by(step as usize) {
                    let img = image::RgbaImage::from_raw(w as u32, h as u32, frame(i)?).ok_or("Ukuran frame salah")?;
                    // GIF memakai satuan 10 ms; galat pembulatan disebar antar frame.
                    let cs = |k: i64| (k as f64 * 100. / c.fps).round() as i64;
                    let d = ((cs(i + step) - cs(i)) * 10) as u32;
                    g.encode_frame(image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(d, 1))).map_err(e)?;
                }
            }
            finish()
        }
        _ => {
            if !ffmpeg::available() {
                return Err(ffmpeg::MISSING.into());
            }
            let wav = tmp.with_extension("audio.wav");
            struct Rm(PathBuf);
            impl Drop for Rm { fn drop(&mut self) { let _ = std::fs::remove_file(&self.0); } }
            let _rm = Rm(wav.clone());
            let audio = s.audio && has_audio(proj, cid);
            if audio {
                write_wav(&wav, &r, cid, t0, n as f64 / c.fps, pr, false)?;
            }
            let mut a: Vec<String> = ["-y", "-v", "error", "-f", "rawvideo", "-pix_fmt", if s.format.deep() { "rgba64le" } else { "rgba" }, "-s"].map(String::from).to_vec();
            a.extend([format!("{w}x{h}"), "-r".into(), format!("{}", c.fps), "-i".into(), "-".into()]);
            if audio {
                a.extend(["-i".into(), wav.to_string_lossy().to_string()]);
            }
            let q = s.quality.to_string();
            let pick = |l: &[&'static str]| l.iter().find(|e| ffmpeg::has_encoder(e)).copied();
            // RGB → YUV BT.709 supaya warna konsisten di pemutar modern.
            let to709 = "scale=out_color_matrix=bt709:out_range=tv";
            let tag = ["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv"];
            let v: Vec<String> = match s.format {
                Format::Mp4H265x10 => {
                    if pick(&["libx265"]).is_none() { return Err("FFmpeg ini tidak punya libx265 untuk H.265 10-bit".into()) }
                    ["-vf", to709, "-pix_fmt", "yuv420p10le", "-c:v", "libx265", "-crf", &q, "-preset", "medium", "-tag:v", "hvc1", "-movflags", "+faststart", "-c:a", "aac", "-b:a", "256k"].into_iter().chain(tag).map(String::from).collect()
                }
                Format::Mp4H264 | Format::Mp4H265 => {
                    let l: &[&'static str] = if s.format == Format::Mp4H264 { &["libx264", "h264_nvenc", "h264_qsv", "h264_amf", "h264_mf", "libopenh264"] } else { &["libx265", "hevc_nvenc", "hevc_qsv", "hevc_amf", "hevc_mf"] };
                    let e = pick(l).ok_or("FFmpeg ini tidak punya encoder H.264/H.265")?;
                    let mut v = vec!["-vf", to709, "-pix_fmt", if e.ends_with("_mf") || e.ends_with("_qsv") { "nv12" } else { "yuv420p" }, "-c:v", e];
                    if e.starts_with("libx26") { v.extend(["-crf", &q, "-preset", "medium"]) } else if e.ends_with("nvenc") { v.extend(["-cq", &q, "-b:v", "0"]) } else { v.extend(["-b:v", "20M"]) }
                    if s.format == Format::Mp4H265 { v.extend(["-tag:v", "hvc1"]) }
                    v.extend(["-movflags", "+faststart", "-c:a", "aac", "-b:a", "256k"]);
                    v.into_iter().chain(tag).map(String::from).collect()
                }
                Format::MovProRes => ["-vf", to709, "-c:v", "prores_ks", "-profile:v", "4", "-pix_fmt", if alpha { "yuva444p10le" } else { "yuv444p10le" }, "-vendor", "apl0", "-c:a", "pcm_s24le"].into_iter().chain(tag).map(String::from).collect(),
                _ => ["-vf", to709, "-c:v", "libvpx-vp9", "-crf", &q, "-b:v", "0", "-row-mt", "1", "-pix_fmt", if alpha { "yuva420p" } else { "yuv420p" }, "-c:a", "libopus"].into_iter().chain(tag).map(String::from).collect(),
            };
            let errf = tmp.with_extension("log");
            let _rm2 = Rm(errf.clone());
            let log = std::fs::File::create(&errf).map_err(|e| format!("Folder tujuan tidak bisa ditulis: {e}"))?;
            let mut p = ffmpeg::command("ffmpeg").args(a).args(v).arg(&tmp).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(log).spawn().map_err(|_| ffmpeg::MISSING.to_string())?;
            let mut i = p.stdin.take().ok_or("FFmpeg tidak menerima masukan")?;
            // Frame dikirim ke FFmpeg di thread lain supaya render tidak menunggu encoder.
            let res = std::thread::scope(|sc| {
                let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(3);
                let w = sc.spawn(move || rx.into_iter().try_for_each(|d| i.write_all(&d)));
                let mut r = Ok(());
                for k in 0..n {
                    r = frame(k).and_then(|d| tx.send(d).map_err(|_| "FFmpeg berhenti di tengah jalan".to_string()));
                    if r.is_err() {
                        break;
                    }
                }
                drop(tx);
                let e = w.join().is_ok_and(|r| r.is_ok());
                r.and(if e { Ok(()) } else { Err("FFmpeg berhenti di tengah jalan".to_string()) })
            });
            if pr.cancel.load(Relaxed) {
                let _ = p.kill();
            }
            let st = p.wait().map_err(|e| e.to_string())?;
            if pr.cancel.load(Relaxed) {
                return Err("Dibatalkan".into());
            }
            if !st.success() || res.is_err() {
                let l = std::fs::read_to_string(&errf).unwrap_or_default();
                return Err(format!("FFmpeg gagal: {}", l.lines().last().unwrap_or("tanpa pesan")));
            }
            finish()
        }
    }
}
pub fn has_audio(p: &Project, cid: u64) -> bool {
    bm_render::dependencies(p, cid).iter().any(|i| p.footage(*i).is_some_and(|f| f.has_audio))
}
