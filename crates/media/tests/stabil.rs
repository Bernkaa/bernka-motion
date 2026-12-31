//! Janji versi 1.0: proyek lama tetap terbuka utuh, berkas rusak tidak menjatuhkan aplikasi,
//! dan pekerjaan yang terputus selalu bisa dipulihkan.
use bm_core::*;
use bm_media::{backup, MediaStore};
use bm_render::{ContentCache, Renderer};
use serde_json::Value as J;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn lama() -> Vec<(String, String)> {
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/lama");
    let mut v: Vec<_> = std::fs::read_dir(d).unwrap().flatten().map(|f| (f.file_name().to_string_lossy().into_owned(), std::fs::read_to_string(f.path()).unwrap())).collect();
    v.sort();
    assert!(v.len() >= 4);
    v
}
fn tmp(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bm-stabil-{n}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
/// Semua properti menurut uid: kunci, nilai, keyframe.
fn props(j: &J, o: &mut HashMap<u64, J>) {
    match j {
        J::Object(m) => {
            if let (Some(u), Some(_), Some(_)) = (m.get("uid").and_then(J::as_u64), m.get("key"), m.get("value")) {
                o.insert(u, serde_json::json!([m["key"], m["value"], m.get("keys")]));
            }
            m.values().for_each(|v| props(v, o));
        }
        J::Array(a) => a.iter().for_each(|v| props(v, o)),
        _ => {}
    }
}
fn frame(p: &Project, t: f64, res: u32) -> Vec<[f32; 4]> {
    let id = p.items.iter().find(|i| matches!(i.kind, ItemKind::Comp(_))).unwrap().id;
    Renderer::new(p, &MediaStore::default(), &ContentCache::default()).shown(id, t, 1. / res as f32, true).px.to_vec()
}

#[test]
fn old_projects_keep_every_value() {
    for (n, s) in lama() {
        let p = Project::from_json(&s).unwrap_or_else(|e| panic!("{n}: {e}"));
        assert_eq!(p.format, FORMAT);
        let (mut a, mut b) = (HashMap::new(), HashMap::new());
        props(&serde_json::from_str(&s).unwrap(), &mut a);
        props(&serde_json::from_str(&p.to_json()).unwrap(), &mut b);
        assert!(a.len() > 400, "{n}: {}", a.len());
        let lost: Vec<_> = a.iter().filter(|(u, v)| b.get(u) != Some(v)).map(|(u, v)| format!("{u} {v} -> {:?}", b.get(u))).collect();
        assert!(lost.is_empty(), "{n}: {} nilai berubah\n{}", lost.len(), lost[..lost.len().min(12)].join("\n"));
    }
}
#[test]
fn save_and_reopen_is_lossless() {
    for (n, s) in lama() {
        let p = Project::from_json(&s).unwrap();
        let j = p.to_json();
        let q = Project::from_json(&j).unwrap();
        assert!(q.to_json() == j, "{n}: simpan-buka mengubah isi");
        if n.contains("0.12") { assert!(frame(&p, 0.8, 4) == frame(&q, 0.8, 4), "{n}: gambar berubah") }
    }
}
#[test]
fn newer_format_is_refused_clearly() {
    let e = Project::from_json(&Project::default().to_json().replace(&format!("\"format\": {FORMAT}"), "\"format\": 99")).unwrap_err();
    assert!(e.contains("lebih baru") && e.contains("99"), "{e}");
    // Tetap jelas walau versi baru itu memuat jenis layer yang belum dikenal.
    let e = Project::from_json(r#"{"format":99,"items":[{"baru":true}]}"#).unwrap_err();
    assert!(e.contains("lebih baru"), "{e}");
}
#[test]
fn truncated_or_scrambled_files_never_crash() {
    let (_, s) = lama().pop().unwrap();
    let b = s.as_bytes();
    for i in 0..200 { assert!(Project::from_json(&String::from_utf8_lossy(&b[..b.len() * i / 200])).is_err()) }
    let mut r = 12345u64;
    let mut next = || { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r };
    let mut ok = 0;
    for _ in 0..300 {
        let mut v = b.to_vec();
        for _ in 0..1 + next() % 4 { let i = next() as usize % v.len(); v[i] = b"0123456789-.e{}[],\"nA"[next() as usize % 21] }
        ok += Project::from_json(&String::from_utf8_lossy(&v)).is_ok() as u32;
    }
    assert!(ok > 0);
    for s in ["", "null", "[]", "{}", "{\"format\":4}", "\0\0\0\0", "\u{feff}{}"] { let _ = Project::from_json(s); }
}
#[test]
fn hostile_numbers_still_render() {
    // Ganti angka secara acak dengan nilai ekstrem; proyek yang masih terbuka juga harus bisa digambar.
    fn walk(j: &mut J, f: &mut dyn FnMut(&mut J)) {
        match j {
            J::Object(m) => m.iter_mut().filter(|(k, _)| !matches!(k.as_str(), "uid" | "format")).for_each(|(_, v)| walk(v, f)),
            J::Array(a) => a.iter_mut().for_each(|v| walk(v, f)),
            J::Number(_) => f(j),
            _ => {}
        }
    }
    let v = lama();
    let base: Vec<J> = [&v[2].1, &v[3].1].map(|s| serde_json::from_str(s).unwrap()).into();
    let mut r = 99u64;
    let mut next = move || { r ^= r << 13; r ^= r >> 7; r ^= r << 17; r };
    let mut drawn = 0;
    for i in 0..40 {
        let mut j = base[i % 2].clone();
        walk(&mut j, &mut |v| if next() % 60 == 0 { *v = [J::from(0), J::from(-1), J::from(1e300), J::from(-1e300), J::from(1e-300), J::from(4000000000u64)][next() as usize % 6].clone() });
        if let Ok(mut p) = Project::from_json(&j.to_string()) {
            let id = p.items[0].id;
            let c = p.comp(id).unwrap();
            assert!(c.w >= 1 && c.h >= 1 && c.w <= 32768 && c.h <= 32768 && c.fps > 0. && c.dur > 0., "{} {} {} {}", c.w, c.h, c.fps, c.dur);
            if c.w * c.h > 1_000_000 { continue }
            // Layer kecil saja supaya uji ini cepat; ukuran ekstrem punya ujinya sendiri di bawah.
            for l in &mut p.comp_mut(id).unwrap().layers { if let Some(q) = l.root.child_mut("source").and_then(|g| g.prop_mut("size")) { q.value = Value::V2([320., 180.]) } }
            frame(&p, 0.5, 4);
            drawn += 1;
        }
    }
    assert!(drawn > 5, "{drawn}");
}
/// Semua kendali sekaligus di ujung batasnya: tidak boleh berhenti mendadak atau menggantung.
#[test]
fn every_effect_survives_its_extremes() {
    let s = [320., 180.];
    let mut slow = vec![];
    for e in registry::effects() {
        for v in [1e9, -1e9, f64::NAN] {
            let mut g = new_group(e.kind, s);
            for i in &mut g.items { if let Node::Prop(q) = i { q.value = match &q.value { Value::Num(_) => Value::Num(v), Value::V2(_) => Value::V2([v, v]), Value::V3(_) => Value::V3([v, v, v]), o => o.clone() } } }
            let mut p = Project::default();
            let mut c = Comp::new(320, 180, 25., 4.);
            let mut l = Layer::new("a", LayerKind::Solid, 4., s);
            l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
            c.layers = vec![l];
            p.add("c", ItemKind::Comp(c), None);
            let q = std::time::Instant::now();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| frame(&p, 0.5, 4)));
            let d = q.elapsed().as_secs_f64();
            if r.is_err() || d > 40. { eprintln!("{} {v:e}: {d:.1} dtk{}", e.kind, if r.is_err() { " BERHENTI" } else { "" }); slow.push(e.kind) }
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}
/// Hal yang sama untuk tiap kendali layer (ukuran, skala, teks, shape, material, kamera), satu per satu.
#[test]
fn layer_settings_survive_their_extremes() {
    let s = [320., 180.];
    fn nth(g: &mut Group, n: &mut usize, v: f64) -> Option<String> {
        let kind = g.kind.clone();
        for i in &mut g.items {
            match i {
                Node::Group(g) => if let Some(k) = nth(g, n, v) { return Some(k) },
                Node::Prop(q) => {
                    if *n == 0 {
                        q.value = match &q.value { Value::Num(_) => Value::Num(v), Value::V2(_) => Value::V2([v, v]), Value::V3(_) => Value::V3([v, v, v]), o => o.clone() };
                        return Some(format!("{kind}.{}", q.key));
                    }
                    *n -= 1;
                }
            }
        }
        None
    }
    let mut slow = vec![];
    for k in [LayerKind::Solid, LayerKind::Shape, LayerKind::Text, LayerKind::Camera, LayerKind::Light, LayerKind::Mesh] {
        for v in [1e9, -1e9, 1e-9] { for i in 0.. {
            let mut l = Layer::new("a", k.clone(), 4., s);
            l.three_d = i % 2 == 0;
            if k == LayerKind::Shape {
                let g = l.root.child_mut("contents").unwrap();
                for x in ["shape.rect", "shape.star", "shape.stroke", "shape.fill"] { g.items.push(Node::Group(new_group(x, s))) }
            }
            if k == LayerKind::Text { l.root.child_mut("text").unwrap().prop_mut("text").unwrap().value = Value::Text("Halo".into()) }
            let mut n = i;
            let Some(key) = nth(&mut l.root, &mut n, v) else { break };
            let mut b = Layer::new("b", LayerKind::Solid, 4., s);
            b.three_d = true;
            let mut p = Project::default();
            let mut c = Comp::new(320, 180, 25., 4.);
            c.layers = vec![l, b];
            p.add("c", ItemKind::Comp(c), None);
            let q = std::time::Instant::now();
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| frame(&p, 0.5, 4)));
            let d = q.elapsed().as_secs_f64();
            if r.is_err() || d > 40. { eprintln!("{k:?} {key} {v:e}: {d:.1} dtk{}", if r.is_err() { " BERHENTI" } else { "" }); slow.push(key) }
        } }
    }
    assert!(slow.is_empty(), "{slow:?}");
}
#[test]
fn circular_references_are_cut() {
    let mut p = Project::default();
    let a = p.add("A", ItemKind::Comp(Comp::new(64, 64, 25., 1.)), None);
    let b = p.add("B", ItemKind::Comp(Comp::new(64, 64, 25., 1.)), None);
    for (x, y) in [(a, b), (b, a)] { p.comp_mut(x).unwrap().layers.push(Layer::new("isi", LayerKind::Item(y), 1., [64.; 2])) }
    let (mut l, mut m) = (Layer::new("1", LayerKind::Solid, 1., [64.; 2]), Layer::new("2", LayerKind::Solid, 1., [64.; 2]));
    l.parent = Some(m.id);
    m.parent = Some(l.id);
    p.comp_mut(a).unwrap().layers.extend([l, m]);
    let q = Project::from_json(&p.to_json()).unwrap();
    assert!(!(q.contains_strict(a, a)));
    frame(&q, 0., 1);
}

#[test]
fn interrupted_session_is_offered_and_running_one_is_not() {
    let d = tmp("sesi");
    assert!(backup::orphans(&d).is_empty());
    let s = backup::Session::start(&d);
    let t = backup::Session::start(&d);
    assert_ne!(s.file, t.file, "dua jendela tidak boleh berbagi salinan");
    s.write("satu").unwrap();
    t.write("dua").unwrap();
    assert!(backup::orphans(&d).is_empty(), "jendela yang masih hidup tidak ditawarkan");
    let f = s.file.clone();
    drop(s); // proses mati tanpa menutup proyek
    assert_eq!(backup::orphans(&d), vec![f.clone()]);
    // Ditolak pengguna: hilang dari tawaran, isinya masih ada di cadangan.
    let b = d.join("versi");
    backup::retire(&b, &f);
    assert!(backup::orphans(&d).is_empty());
    assert_eq!(std::fs::read_to_string(b.join("Tidak dipulihkan.bmotion")).unwrap(), "satu");
    t.clear();
    drop(t);
    assert!(backup::orphans(&d).is_empty());
    // Salinan otomatis dari versi sebelum 1.0 tetap ditemukan.
    std::fs::write(d.join("autosave.bmotion"), "lama").unwrap();
    assert_eq!(backup::orphans(&d).len(), 1);
    let _ = std::fs::remove_dir_all(d);
}
#[test]
fn failed_save_leaves_the_old_file() {
    let d = tmp("gagal");
    let f = d.join("p.bmotion");
    backup::save(&d.join("v"), &f, "isi lama").unwrap();
    std::fs::create_dir(d.join("p.bmotion.tmp")).unwrap(); // berkas sementara tidak bisa dibuat
    assert!(backup::save(&d.join("v"), &f, "isi baru").is_err());
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "isi lama");
    let _ = std::fs::remove_dir_all(d);
}

