//! Manajemen warna: penggabungan linear, rentang di atas putih, view transform, EXR, LUT, dan cadangan proyek.
use bm_core::*;
use bm_media::export::{render, Format, Progress, Settings};
use bm_media::{backup, probe, MediaStore};
use bm_render::{gpu, view, ContentCache, Renderer};
use std::path::{Path, PathBuf};

const S: [f64; 2] = [64., 64.];
fn tmp(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bm-warna-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn solid(c: [f64; 4], op: f64, m: Blend) -> Layer {
    let mut l = Layer::new("s", LayerKind::Solid, 1., S);
    let g = l.root.child_mut("source").unwrap();
    g.prop_mut("size").unwrap().value = Value::V2(S);
    g.prop_mut("color").unwrap().value = Value::Color(c);
    l.tr_mut("opacity").value = Value::Num(op);
    l.blend = m;
    l
}
fn proj(v: Vec<Layer>, color: ColorSettings) -> (Project, u64) {
    let mut p = Project { color, ..Project::default() };
    let mut c = Comp::new(64, 64, 25., 1.);
    c.layers = v;
    let id = p.add("c", ItemKind::Comp(c), None);
    (p, id)
}
fn px(p: &Project, id: u64) -> [f32; 4] {
    Renderer::new(p, &MediaStore::default(), &ContentCache::default()).shown(id, 0., 1., true).px[32 * 64 + 32]
}
fn k(linear: bool, hdr: bool, view: u32) -> ColorSettings {
    ColorSettings { linear, hdr, view, exposure: 0., ..Default::default() }
}
fn half() -> Vec<Layer> {
    vec![solid([1.; 4], 50., Blend::Normal), solid([0., 0., 0., 1.], 100., Blend::Normal)]
}

#[test]
fn half_white_over_black_follows_the_light() {
    let (p, id) = proj(half(), ColorSettings::default());
    assert!((px(&p, id)[0] - 0.5).abs() < 0.002);
    let (p, id) = proj(half(), k(true, false, 0));
    assert!((px(&p, id)[0] - 0.7354).abs() < 0.003, "{:?}", px(&p, id));
}
#[test]
fn light_above_white_survives_until_the_view() {
    let add = || (0..3).map(|_| solid([0.8, 0.8, 0.8, 1.], 100., Blend::Add)).collect::<Vec<_>>();
    let (p, id) = proj(add(), ColorSettings::default());
    assert!((px(&p, id)[0] - 1.).abs() < 1e-3);
    let (p, id) = proj(add(), k(true, true, 0));
    let v = px(&p, id)[0];
    assert!((view::lin(v) - 3. * view::lin(0.8)).abs() < 0.01, "{v}");
    for t in [1, 2] {
        let (p, id) = proj(add(), k(true, true, t));
        let v = px(&p, id)[0];
        assert!(v > 0.8 && v <= 1.001, "view {t}: {v}");
    }
}
#[test]
fn views_are_monotonic_and_keep_black_and_transparency() {
    for t in 0..3 {
        let mut last = -1f32;
        for i in 0..=100 {
            let mut b = bm_render::Buf::new(1, 1, 1.);
            let v = i as f32 / 40.;
            b.px[0] = [v, v, v, 1.];
            view::apply(&k(false, false, t), &mut b);
            assert!(b.px[0][1] >= last - 1e-5, "view {t} turun di {v}");
            last = b.px[0][1];
            if i == 0 { assert!(last.abs() < 0.01) }
        }
    }
    let mut b = bm_render::Buf::new(1, 1, 1.);
    view::apply(&k(false, false, 1), &mut b);
    assert_eq!(b.px[0], [0.; 4]);
}
#[test]
fn view_is_the_same_on_gpu() {
    gpu::force();
    let (p, id) = proj(half(), k(false, false, 1));
    let (m, c) = (MediaStore::default(), ContentCache::default());
    let mut r = Renderer::new(&p, &m, &c);
    let a = r.frame_rgba8(id, 0., 1., true, false).2;
    r.gpu = gpu::shared();
    let b = r.frame_rgba8(id, 0., 1., true, false).2;
    assert!(a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) <= 1));
}
#[test]
fn exr_round_trip_keeps_values_above_white() {
    let d = tmp("exr");
    let v = vec![solid([0.8, 0.4, 0.1, 1.], 100., Blend::Add), solid([0.8, 0.4, 0.1, 1.], 100., Blend::Add)];
    // View transform tidak boleh ikut tersimpan.
    let (p, id) = proj(v, k(true, true, 1));
    let s = |f, o: &str, a| Settings { format: f, out: d.join(o), scale: 1., quality: 18, range: (0., 0.04), alpha: a, audio: false, ..Default::default() };
    render(&p, &MediaStore::default(), id, &s(Format::ExrSeq, "a.exr", false), &Progress::default()).unwrap();
    let f = probe(&d.join("a_00000.exr")).unwrap();
    let b = bm_render::Media::frame(&MediaStore::default(), &f, 0.).unwrap();
    let q = b.px[32 * 64 + 32];
    for (c, w) in [0.8f32, 0.4, 0.1].into_iter().enumerate() { assert!((view::lin(q[c]) - 2. * view::lin(w)).abs() < 0.005, "{q:?}") }
    // Setengah tembus: warna aslinya kembali.
    let (p, id) = proj(vec![solid([0.6, 0.3, 0.2, 1.], 50., Blend::Normal)], k(true, true, 0));
    render(&p, &MediaStore::default(), id, &s(Format::ExrSeq, "b.exr", true), &Progress::default()).unwrap();
    let b = bm_render::Media::frame(&MediaStore::default(), &probe(&d.join("b_00000.exr")).unwrap(), 0.).unwrap();
    let q = b.px[32 * 64 + 32];
    assert!((q[3] - 0.5).abs() < 0.003 && (q[0] / q[3] - 0.6).abs() < 0.005, "{q:?}");
    render(&p, &MediaStore::default(), id, &s(Format::PngSeq16, "c.png", true), &Progress::default()).unwrap();
    let i = image_depth(&d.join("c_00000.png"));
    assert_eq!(i, 16);
    std::fs::remove_dir_all(d).unwrap();
}
fn image_depth(p: &Path) -> u8 { std::fs::read(p).unwrap()[24] }
#[test]
fn look_becomes_a_lut_and_spatial_tools_are_left_out() {
    let d = tmp("lut");
    let mut l = solid([0.6, 0.35, 0.2, 1.], 100., Blend::Normal);
    let mut st = new_group("fx.stack", S);
    st.items.push(Node::Group({ let mut g = new_group("fx.scurve", S); g.prop_mut("contrast").unwrap().value = Value::Num(40.); g }));
    st.items.push(Node::Group(new_group("fx.twotone", S)));
    let e = l.root.child_mut("effects").unwrap();
    e.items = vec![Node::Group(st)];
    let (p, id) = proj(vec![l.clone()], ColorSettings::default());
    let want = px(&p, id);
    // Vignette ditambahkan setelahnya hanya untuk memastikan ia dilewati.
    let mut w = l.clone();
    if let Some(Node::Group(g)) = w.root.child_mut("effects").unwrap().items.first_mut() { g.items.push(Node::Group(new_group("fx.vignette", S))) }
    let (pv, iv) = proj(vec![w.clone()], ColorSettings::default());
    let k = Renderer::new(&pv, &MediaStore::default(), &ContentCache::default()).look_lut(iv, w.id, 0., 33).unwrap();
    assert_eq!((k.v.len(), k.skipped.len()), (33 * 33 * 33, 1), "{:?}", k.skipped);
    std::fs::write(d.join("a.cube"), k.text("uji")).unwrap();
    // Dipasang lagi lewat Apply Color LUT: warnanya sama dengan look aslinya.
    let mut g = new_group("fx.lut", S);
    g.prop_mut("file").unwrap().value = Value::Text(d.join("a.cube").to_string_lossy().into());
    l.root.child_mut("effects").unwrap().items = vec![Node::Group(g)];
    let (p, id) = proj(vec![l], ColorSettings::default());
    let got = px(&p, id);
    assert!((0..3).all(|c| (got[c] - want[c]).abs() < 0.01), "{got:?} {want:?}");
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn old_projects_open_unchanged_and_color_is_saved() {
    let (p, _) = proj(half(), ColorSettings::default());
    assert!(!p.to_json().contains("\"color\": {"), "proyek biasa tidak memuat pengaturan baru");
    let (p, _) = proj(half(), k(true, false, 2));
    assert_eq!(Project::from_json(&p.to_json()).unwrap().color, k(true, false, 2));
}
#[test]
fn saving_keeps_earlier_versions() {
    let d = tmp("cadangan");
    let (root, f) = (d.join("versi"), d.join("Proyek saya.bmotion"));
    let keep = backup::KEEP.load(std::sync::atomic::Ordering::Relaxed);
    for i in 0..keep + 6 { backup::save(&root, &f, &format!("isi {i}")).unwrap() }
    backup::save(&root, &f, &format!("isi {}", keep + 5)).unwrap();
    let v = backup::list(&root, &f);
    assert_eq!(v.len(), keep);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), format!("isi {}", keep + 5));
    assert_eq!(std::fs::read_to_string(&v[0].0).unwrap(), format!("isi {}", keep + 4), "terbaru lebih dulu, tanpa salinan kembar");
    assert!(backup::list(&root, &d.join("lain.bmotion")).is_empty());
    // Folder cadangan yang rusak tidak menghalangi penyimpanan.
    let bad = d.join("berkas");
    std::fs::write(&bad, "x").unwrap();
    backup::save(&bad, &f, "tetap tersimpan").unwrap();
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "tetap tersimpan");
    std::fs::remove_dir_all(d).unwrap();
}
