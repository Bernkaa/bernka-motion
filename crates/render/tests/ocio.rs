//! OpenColorIO dan tampilan ACES dibandingkan dengan pustaka resminya (data dari `tools/uji-ocio.py`).
use bm_render::ocio::{aces_view, Config};
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/ocio")
}
fn tri(v: &serde_json::Value) -> Vec<[f32; 3]> {
    v.as_array().unwrap().iter().map(|c| std::array::from_fn(|i| c[i].as_f64().unwrap() as f32)).collect()
}
/// Rec.709 linear ke AP1, acuan konfigurasi contoh.
fn ap1(c: [f32; 3]) -> [f32; 3] {
    let m = [[0.6130974024, 0.3395231462, 0.0473794514], [0.0701937225, 0.9163538791, 0.0134523985], [0.0206155929, 0.1095697729, 0.8698146342]];
    m.map(|r: [f32; 3]| r[0] * c[0] + r[1] * c[1] + r[2] * c[2])
}
fn back(c: [f32; 3]) -> [f32; 3] {
    let m = [[1.7050509927, -0.6217921207, -0.083258872], [-0.1302564175, 1.1408047366, -0.0105483191], [-0.0240033568, -0.1289689761, 1.1529723329]];
    m.map(|r: [f32; 3]| r[0] * c[0] + r[1] * c[1] + r[2] * c[2])
}
#[test]
fn views_match_the_official_library() {
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir().join("hasil.json")).unwrap()).unwrap();
    let input = tri(&j["masuk"]);
    let (mut ok, mut skip, mut bad) = (0, vec![], vec![]);
    for v in j["view"].as_array().unwrap() {
        let (c, d, w) = (v[0].as_str().unwrap(), v[1].as_str().unwrap(), v[2].as_str().unwrap());
        let cfg = Config::open(dir().join(format!("{c}.ocio")).to_str().unwrap()).unwrap();
        let p = match cfg.view(d, w) { Ok(p) => p, Err(e) => { skip.push(format!("{c} {d} / {w}: {e}")); continue } };
        let want = tri(&v[3]);
        let e = input.iter().zip(&want).map(|(i, o)| {
            let i = if c == "lokal" && w != "Mentah" { back(*i) } else { *i };
            let r = p.run(i);
            (0..3).map(|k| (r[k] - o[k]).abs() / o[k].abs().max(1.)).fold(0f32, f32::max)
        }).fold(0f32, f32::max);
        if e < 0.008 { ok += 1 } else { bad.push(format!("{c} {d} / {w}: {e:.4} {:?} -> {:?}", p.run(input[2]), want[2])) }
    }
    println!("{ok} cocok\n{}", skip.join("\n"));
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(ok > 20);
    assert!(skip.iter().all(|s| s.contains("HDR") || s.contains("PQ") || s.contains("HLG") || s.contains("2084") || s.contains("nit") || s.contains("sim") || s.contains("lim")), "{skip:?}");
}
#[test]
fn color_spaces_match_the_official_library() {
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir().join("hasil.json")).unwrap()).unwrap();
    let input = tri(&j["masuk"]);
    let (mut ok, mut skip, mut bad) = (0, vec![], vec![]);
    for v in j["space"].as_array().unwrap() {
        let (c, s) = (v[0].as_str().unwrap(), v[1].as_str().unwrap());
        let cfg = Config::open(dir().join(format!("{c}.ocio")).to_str().unwrap()).unwrap();
        let p = match cfg.space(s, false) { Ok(p) => p, Err(e) => { skip.push(format!("{c} {s}: {e}")); continue } };
        let want = tri(&v[2]);
        let raw = s.eq_ignore_ascii_case("raw");
        let e = input.iter().zip(&want).map(|(i, o)| { let r = p.run(*i); let r = if c == "lokal" && !raw { ap1(r) } else { r }; (0..3).map(|k| (r[k] - o[k]).abs() / o[k].abs().max(0.2)).fold(0f32, f32::max) }).fold(0f32, f32::max);
        if e < 0.006 { ok += 1 } else { bad.push(format!("{c} {s}: {e:.4} {:?} -> {:?}", p.run(input[0]), want[0])) }
    }
    println!("{ok} cocok\n{}", skip.join("\n"));
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(ok > 45 && skip.len() < 8, "{ok} {skip:?}");
}
#[test]
fn round_trip_through_a_camera_space() {
    let c = Config::open(dir().join("studio13.ocio").to_str().unwrap()).unwrap();
    for s in ["ACEScct", "ACEScg", "ACES2065-1", "S-Log3 S-Gamut3.Cine", "ARRI LogC4", "sRGB - Texture"] {
        let (a, b) = (c.space(s, true).unwrap(), c.space(s, false).unwrap());
        let v = [0.4f32, 0.18, 0.06];
        let r = b.run(a.run(v));
        assert!((0..3).all(|i| (r[i] - v[i]).abs() < 2e-3), "{s}: {r:?}");
    }
}
#[test]
fn builtin_aces_views_need_no_config() {
    for two in [false, true] {
        let g = aces_view(two).run([0.18; 3]);
        // Abu-abu 18 persen: sekitar 0,35 sampai 0,42 di layar; putih sangat terang tidak lewat 1.
        assert!(g.iter().all(|v| (0.33..0.45).contains(v)) && (g[0] - g[2]).abs() < 0.01, "{g:?}");
        let w = aces_view(two).run([50.; 3]);
        assert!(w.iter().all(|v| (0.97..=1.005).contains(v)), "{w:?}");
    }
}
#[test]
fn broken_configs_explain_themselves() {
    for s in ["", "abc", "a: [", "ocio_profile_version: 2\ncolorspaces: 3\n"] {
        if let Ok(c) = Config::parse(s, std::path::Path::new("/")) { assert!(c.view("x", "y").is_err() && c.space("x", false).is_err()) }
    }
    let loopy = "ocio_profile_version: 2\ncolorspaces:\n  - !<ColorSpace> {name: lin_rec709, to_scene_reference: !<ColorSpaceTransform> {src: a, dst: lin_rec709}}\n  - !<ColorSpace> {name: a, to_scene_reference: !<ColorSpaceTransform> {src: lin_rec709, dst: a}}\n";
    assert!(Config::parse(loopy, std::path::Path::new("/")).unwrap().space("a", false).is_err());
    assert!(Config::open("/tidak/ada.ocio").is_err());
}
