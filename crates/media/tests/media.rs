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
    Settings { format: f, out, scale: 1., quality: 12, range: (0., 1.), alpha: true, audio: true, ..Default::default() }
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
    let f = Footage { path: "/tidak/ada.png".into(), kind: FootageKind::Image, w: 1, h: 1, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() };
    assert!(m.frame(&f, 0.).is_none());
    assert!(m.errors.lock().unwrap().contains_key("/tidak/ada.png"));
    assert!(probe(std::path::Path::new("/tidak/ada.png")).is_err());
}
#[test]
fn beberapa_keluaran_sekali_render() {
    let d = dir("banyak");
    let (p, id) = proj();
    let mut v = vec![set(Format::PngSeq, d.join("a.png")), set(Format::Gif, d.join("b.gif")), set(Format::Wav, d.join("c.wav")), set(Format::ExrSeq, d.join("e.exr"))];
    if ffmpeg::available() { v.push(set(Format::Mp4H264, d.join("d.mp4"))) }
    render_all(&p, &MediaStore::default(), id, &v, &Progress::default()).unwrap();
    assert!(d.join("a_00024.png").is_file() && d.join("b.gif").is_file() && d.join("c.wav").is_file() && d.join("e_00024.exr").is_file());
    // Hasilnya sama persis dengan render satu per satu.
    render(&p, &MediaStore::default(), id, &set(Format::PngSeq, d.join("z.png")), &Progress::default()).unwrap();
    assert_eq!(std::fs::read(d.join("a_00012.png")).unwrap(), std::fs::read(d.join("z_00012.png")).unwrap());
    if ffmpeg::available() { assert!((probe(&d.join("d.mp4")).unwrap().dur - 1.).abs() < 0.05) }
    // Satu tujuan yang gagal tidak menahan yang lain.
    let bad = vec![set(Format::PngSeq, d.join("f.png")), set(Format::Gif, d.join("c.wav").join("ada.gif"))];
    assert!(render_all(&p, &MediaStore::default(), id, &bad, &Progress::default()).is_err());
    assert!(d.join("f_00024.png").is_file());
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn proxy_dipakai_di_pratinjau_bukan_di_hasil() {
    if !ffmpeg::available() { return }
    let d = dir("proxy");
    let v = d.join("v.mp4");
    assert!(ffmpeg::command("ffmpeg").args(["-y", "-v", "error", "-f", "lavfi", "-i", "testsrc=s=320x180:r=25:d=1", "-pix_fmt", "yuv420p"]).arg(&v).status().unwrap().success());
    let out = d.join("v_proxy.mp4");
    ffmpeg::make_proxy(&v, &out, 320, 25., &|_| true).unwrap();
    let mut f = probe(&v).unwrap();
    let m = MediaStore::default();
    let a = m.frame(&f, 0.52).unwrap();
    f.proxy = Some((out.to_string_lossy().into(), true));
    let b = m.frame(&f, 0.52).unwrap();
    assert_eq!((a.w, b.w, b.scale), (320, 160, 0.5));
    // Komposisi yang memuatnya tetap tampil di tempat yang sama.
    let shot = |f: Footage| { let mut p = Project::default(); let i = p.add("v", ItemKind::Footage(f), None); let mut c = Comp::new(320, 180, 25., 1.); let mut l = Layer::new("v", LayerKind::Item(i), 1., [320., 180.]); l.tr_mut("anchor").value = Value::V3([160., 90., 0.]); c.layers.push(l); let id = p.add("c", ItemKind::Comp(c), None); (p, id) };
    let see = |f: Footage| { let (p, id) = shot(f); let cc = Default::default(); bm_render::Renderer::new(&p, &m, &cc).frame(id, 0.52, 1., false) };
    let (x, y) = (see(Footage { proxy: None, interp: Default::default(), ..f.clone() }), see(f.clone()));
    let e = x.px.iter().zip(&y.px).map(|(a, b)| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() + (a[2] - b[2]).abs()).sum::<f32>() / x.px.len() as f32;
    assert!(e > 0.001 && e < 0.12, "{e}");
    // Proxy yang hilang kembali ke aslinya.
    f.proxy = Some((d.join("hilang.mp4").to_string_lossy().into(), true));
    assert_eq!(m.frame(&f, 0.52).unwrap().w, 320);
    // Windows mengunci berkas selama pembacanya masih hidup.
    drop(m);
    let _ = std::fs::remove_dir_all(d);
}
/// Render Settings dan Output Module: span, fps, crop, resize, alpha saja, penomoran, lewati yang sudah ada.
#[test]
fn render_settings_dan_output_module() {
    let d = dir("modul");
    let (p, id) = proj();
    let (cw, ch) = { let c = p.comp(id).unwrap(); (c.w, c.h) };
    let go = |s: &Settings| render(&p, &MediaStore::default(), id, s, &Progress::default()).unwrap();
    let mut s = set(Format::PngSeq, d.join("x_[###].png"));
    s.range = (0., 0.2);
    s.om.first = 7;
    s.om.crop = [10, 20, 0, 0];
    go(&s);
    let i = image::open(d.join("x_007.png")).unwrap().to_rgba8();
    assert_eq!((i.width(), i.height()), (cw - 20, ch - 10));
    let f = { let mut a = set(Format::PngSeq, d.join("y.png")); a.range = (0., 0.04); go(&a); image::open(d.join("y_00000.png")).unwrap().to_rgba8() };
    assert_eq!(i.get_pixel(3, 4), f.get_pixel(23, 14));
    // Berkas yang ada dilewati.
    std::fs::write(d.join("x_008.png"), b"lama").unwrap();
    s.rs.skip = true;
    go(&s);
    assert_eq!(std::fs::read(d.join("x_008.png")).unwrap(), b"lama");
    s.rs = RenderSet { fps: 10., ..Default::default() };
    s.om = OutMod { first: 0, resize: Some([64, 32]), channels: 1, ..Default::default() };
    s.out = d.join("z.png");
    s.range = (0., 0.5);
    go(&s);
    assert!(d.join("z_00004.png").is_file() && !d.join("z_00005.png").exists());
    let a = image::open(d.join("z_00000.png")).unwrap().to_rgba8();
    assert!((a.width(), a.height()) == (64, 32) && a.pixels().all(|p| p[3] == 255 && p[0] == p[1]));
    for f in [Format::JpgSeq, Format::TiffSeq, Format::TgaSeq] { let mut s = set(f, d.join("s.x")); s.range = (0., 0.04); go(&s); assert_eq!(image::open(d.join(format!("s_00000.{}", f.ext()))).unwrap().width(), cw) }
    if ffmpeg::available() {
        for f in [Format::ProRes422Hq, Format::ProRes422Proxy, Format::MovAnim, Format::DnxHr, Format::Avi, Format::Mp3, Format::Aiff] {
            let o = d.join(format!("v{}.{}", f as u8, f.ext()));
            let mut s = set(f, o.clone());
            s.range = (0., 0.4);
            if f == Format::DnxHr { s.om.resize = Some([1280, 720]) }
            go(&s);
            assert!((probe(&o).unwrap().dur - 0.4).abs() < 0.1, "{f:?}");
        }
        let mut s = set(Format::DpxSeq, d.join("dd.dpx")); s.range = (0., 0.08); go(&s);
        assert!(d.join("dd_00001.dpx").is_file());
        let mut s = set(Format::Mp4H264, d.join("b.mp4")); s.om.kbps = 800; go(&s);
        assert!(probe(&d.join("b.mp4")).is_ok());
    }
    std::fs::remove_dir_all(d).unwrap();
}
