//! Motion Graphics Template (`.mogrt`): arsip ZIP yang memuat proyek After Effects di dalam `project.aegraphic`.
//! Template dari Premiere Pro memakai proyek Premiere dan tidak bisa dibuka.
use crate::svg::Scene;
use std::io::{Cursor, Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Folder tempat media di dalam template dibongkar; diisi aplikasi saat mulai.
pub static DIR: OnceLock<PathBuf> = OnceLock::new();
const MAX: u64 = 2 << 30;
const FILES: usize = 20_000;

fn bytes<R: Read + Seek>(z: &mut zip::ZipArchive<R>, i: usize, left: &mut u64) -> Result<Vec<u8>, String> {
    let mut v = vec![];
    z.by_index(i).map_err(|e| e.to_string())?.take(*left + 1).read_to_end(&mut v).map_err(|e| format!("Template rusak: {e}"))?;
    *left = left.checked_sub(v.len() as u64).ok_or("Isi template terlalu besar")?;
    Ok(v)
}
pub fn import(p: &Path) -> Result<Scene, String> {
    let base = DIR.get().cloned().unwrap_or_else(|| std::env::temp_dir().join("BernkaMotion"));
    unpack(p, &crate::template::media_dir(&base, p))
}
fn unpack(p: &Path, to: &Path) -> Result<Scene, String> {
    let bad = |_| "Berkas ini bukan Motion Graphics Template yang sah".to_string();
    let mut z = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(p).map_err(|e| e.to_string())?)).map_err(bad)?;
    let mut left = MAX;
    let names: Vec<String> = z.file_names().filter_map(|s| s.ok()).map(|s| s.to_string()).collect();
    if names.len() > FILES { return Err("Template berisi terlalu banyak berkas".into()) }
    let Some(i) = (0..z.len()).find(|i| z.by_index(*i).is_ok_and(|f| f.name().is_ok_and(|n| n.to_lowercase().ends_with(".aegraphic")))) else {
        return Err(if names.iter().any(|n| n.to_lowercase().ends_with(".prproj") || n.to_lowercase().ends_with(".prgraphic")) { "Template ini dibuat di Premiere Pro, bukan After Effects, jadi isinya tidak bisa dibuka".into() } else { "Tidak ada proyek After Effects di dalam template ini".into() });
    };
    let inner = bytes(&mut z, i, &mut left)?;
    let mut q = zip::ZipArchive::new(Cursor::new(inner)).map_err(bad)?;
    if q.len() > FILES { return Err("Template berisi terlalu banyak berkas".into()) }
    std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
    let mut aep = None;
    for i in 0..q.len() {
        let (name, dir) = { let f = q.by_index(i).map_err(|e| e.to_string())?; (f.enclosed_name(), f.is_dir()) };
        // Jalur yang keluar dari folder tujuan dilewati.
        let Some(name) = name.filter(|_| !dir) else { continue };
        let d = bytes(&mut q, i, &mut left)?;
        let t = to.join(&name);
        if let Some(p) = t.parent() { std::fs::create_dir_all(p).map_err(|e| e.to_string())? }
        if !std::fs::metadata(&t).is_ok_and(|m| m.len() == d.len() as u64) { std::fs::write(&t, &d).map_err(|e| format!("Gagal membongkar template: {e}"))? }
        if name.extension().is_some_and(|e| e.eq_ignore_ascii_case("aep") || e.eq_ignore_ascii_case("aepx")) { aep = Some(t) }
    }
    let mut s = crate::aep::import(&aep.ok_or("Tidak ada proyek After Effects di dalam template ini")?)?;
    // Komposisi yang bisa diisi: teks yang namanya terdaftar di definisi template.
    if let (Some(n), Some(stem)) = (s.items.iter_mut().find(|i| i.0 == s.root), p.file_stem().and_then(|s| s.to_str())) { if n.1.is_empty() { n.1 = stem.into() } }
    essential(&mut s);
    Ok(s)
}
/// Teks dan kendali ekspresi pada komposisi utama dijadikan Essential Graphics, karena itulah yang biasanya dibuka pembuat template.
fn essential(s: &mut Scene) {
    use bm_core::*;
    let Some((_, _, ItemKind::Comp(c), _)) = s.items.iter_mut().find(|i| i.0 == s.root) else { return };
    let mut v = vec![];
    for l in &c.layers {
        if l.kind == LayerKind::Text { if let Some(p) = l.root.child("text").and_then(|g| g.prop("text")).filter(|p| p.expr.is_none()) { v.push(essential::Essential { name: l.name.clone(), prop: p.uid }) } }
        for g in l.effects().filter(|g| matches!(g.kind.as_str(), "fx.color" | "fx.slider" | "fx.checkbox" | "fx.angle" | "fx.point" | "fx.menu")) {
            for n in &g.items { if let Node::Prop(p) = n { if essential::can(g, p) && p.key != "items" { v.push(essential::Essential { name: g.name.clone(), prop: p.uid }); break } } }
        }
    }
    c.essential = v;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn zip_of(v: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(vec![]));
        for (n, d) in v { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(d).unwrap() }
        z.finish().unwrap().into_inner()
    }
    #[test]
    fn rejects_what_is_not_an_after_effects_template() {
        let d = std::env::temp_dir().join(format!("bm-mogrt-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("a.mogrt");
        let go = |b: &[u8]| { std::fs::write(&f, b).unwrap(); match unpack(&f, &d.join("isi")) { Ok(_) => String::new(), Err(e) => e } };
        assert!(go(b"bukan zip").contains("bukan Motion"));
        assert!(go(&zip_of(&[("definition.json", b"{}"), ("x.prproj", b"")])).contains("Premiere"));
        assert!(go(&zip_of(&[("project.aegraphic", &zip_of(&[("../../jahat.aep", b"x"), ("catatan.txt", b"x")]))])).contains("Tidak ada proyek"));
        assert!(!go(&zip_of(&[("project.aegraphic", &zip_of(&[("p.aep", b"RIFX....")]))])).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
