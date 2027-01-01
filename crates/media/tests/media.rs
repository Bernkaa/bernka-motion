//! Uji ujung ke ujung: ekspor lalu impor kembali. Bagian video dilewati bila FFmpeg tidak ada.
use bm_core::*;
use bm_media::export::*;
use bm_media::*;
use bm_render::{ContentCache, Media, Renderer};

fn dir(n: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("bm-test-{n}-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn proj() -> (Project, u64) {
    let mut p = Project::default();
    let mut c = Comp::new(160, 90, 25., 1.);
    let mut l = Layer::new("S", LayerKind::Solid, 1., [160., 90.]);
    let g = l.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2([40., 90.]);
    g.prop_mut("color").unwrap().value = Value::Color([1., 0.2, 0.1, 1.]);
    l.tr_mut("anchor").value = Value::V3([20., 45., 0.]);
    let ps = l.tr_mut("position");
    ps.set_key(0., Value::V3([20., 45., 0.]));
    ps.set_key(0.96, Value::V3([140., 45., 0.]));
    c.layers.push(l);
    let id = p.add("Main", ItemKind::Comp(c), None);
    (p, id)
}
fn set(f: Format, out: std::path::PathBuf) -> Settings {
    Settings { format: f, out, scale: 1., quality: 12, range: (0., 1.), alpha: true, audio: true }
}
#[test]
fn png_sequence_roundtrip() {
    let d = dir("png");
    let (p, id) = proj();
    render(&p, &MediaStore::default(), id, &set(Format::PngSeq, d.join("a.png")), &Progress::default()).unwrap();
    let f = sequence(&d.join("a_00000.png"), 25.).unwrap();
    assert_eq!((f.w, f.h, f.dur), (160, 90, 1.));
    let m = MediaStore::default();
    let b = m.frame(&f, 0.96).unwrap();
    assert!(b.px[45 * 160 + 140][3] > 0.99 && b.px[45 * 160 + 10][3] < 0.01);
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn video_with_audio_roundtrip_is_frame_accurate() {
    if !ffmpeg::available() {
        assert!(std::env::var_os("BERNKA_WAJIB_FFMPEG").is_none(), "FFmpeg tidak ditemukan");
        eprintln!("FFmpeg tidak ada, dilewati");
        return;
    }
    let d = dir("vid");
    // Nada 440 Hz setengah skala.
    let wav = d.join("t.wav");
    let mut w = hound::WavWriter::create(&wav, hound::WavSpec { channels: 1, sample_rate: 44100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int }).unwrap();
    for i in 0..44100 {
        w.write_sample(((i as f32 * 440. * std::f32::consts::TAU / 44100.).sin() * 16000.) as i16).unwrap();
    }
    w.finalize().unwrap();
    let (mut p, id) = proj();
    let f = probe(&wav).unwrap();
    let a = p.add("t", ItemKind::Footage(f), None);
    p.comp_mut(id).unwrap().layers.push(Layer::new("t", LayerKind::Item(a), 1., [0., 0.]));
    for (fmt, n) in [(Format::Mp4H264, "a.mp4"), (Format::WebmVp9, "a.webm"), (Format::MovProRes, "a.mov")] {
        let out = d.join(n);
        render(&p, &MediaStore::default(), id, &set(fmt, out.clone()), &Progress::default()).unwrap();
        let v = probe(&out).unwrap();
        assert_eq!((v.w, v.h, v.has_audio), (160, 90, true), "{n}");
        assert!((v.dur - 1.).abs() < 0.08, "{n} {}", v.dur);
        let m = MediaStore::default();
        // Lompat acak lalu bandingkan posisi balok dengan render asli.
        let (cache, src) = (ContentCache::default(), MediaStore::default());
        let r = Renderer::new(&p, &src, &cache);
        for i in [12, 3, 4, 20, 0] {
            let t = i as f64 / 25.;
            let cx = |b: &bm_render::Buf| { let (mut s, mut w) = (0., 0.); for x in 0..160 { let q = b.px[45 * 160 + x]; s += q[0] * x as f32; w += q[0]; } s / w };
            let (e, g) = (cx(&r.frame(id, t, 1., true)), cx(&m.frame(&v, t).unwrap()));
            assert!((e - g).abs() < 1.5, "{n} frame {i}: {e} vs {g}");
        }
        let au = m.audio(&v).unwrap();
        let rms = (au.data[4800..43200].iter().map(|s| s[0] * s[0]).sum::<f32>() / 38400.).sqrt();
        assert!((rms - 0.345).abs() < 0.03, "{n} rms {rms}");
    }
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn cancel_leaves_no_file() {
    let d = dir("cancel");
    let (p, id) = proj();
    let pr = Progress::default();
    pr.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(render(&p, &MediaStore::default(), id, &set(Format::Gif, d.join("a.gif")), &pr).is_err());
    assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn missing_file_is_reported_not_fatal() {
    let m = MediaStore::default();
    let f = Footage { path: "/tidak/ada.png".into(), kind: FootageKind::Image, w: 1, h: 1, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1 };
    assert!(m.frame(&f, 0.).is_none());
    assert!(m.errors.lock().unwrap().contains_key("/tidak/ada.png"));
    assert!(probe(std::path::Path::new("/tidak/ada.png")).is_err());
}
