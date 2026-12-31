//! Berkas template: satu komposisi beserta media dan pratinjaunya, siap dibagikan (`.bmtemplate`, arsip ZIP).
use bm_core::ops::clone_layers;
use bm_core::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const EXT: &str = "bmtemplate";
/// Batas isi supaya arsip jahat tidak memenuhi disk atau memori.
const MAX_JSON: u64 = 256 << 20;
const MAX_MEDIA: u64 = 4 << 30;
const MAX_FILES: usize = 20_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldKind {
    Text,
    Media,
}
/// Bagian yang ditawarkan untuk diisi saat template dipakai.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub kind: FieldKind,
    pub label: String,
    /// Layer teks, atau item media.
    pub id: u64,
    /// Isi semula.
    pub value: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meta {
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub note: String,
    pub root: u64,
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub dur: f64,
    #[serde(default)]
    pub fields: Vec<Field>,
    #[serde(default)]
    pub fonts: Vec<String>,
}
/// Hanya komposisi `root` beserta isinya.
fn subset(p: &Project, root: u64) -> Project {
    let ids = bm_render::dependencies(p, root);
    Project { format: p.format, color: p.color.clone(), items: p.items.iter().filter(|i| ids.contains(&i.id)).map(|i| { let mut i = i.clone(); Arc::make_mut(&mut i).folder = None; i }).collect() }
}
/// Semua layer teks dan media yang bisa diganti di dalam komposisi.
pub fn fields(p: &Project, root: u64) -> Vec<Field> {
    let mut v: Vec<Field> = vec![];
    for i in bm_render::dependencies(p, root) {
        match p.item(i).map(|i| (&i.kind, &i.name)) {
            Some((ItemKind::Comp(c), _)) => for l in &c.layers {
                let Some(t) = l.root.child("text").and_then(|g| g.prop("text")).filter(|t| t.expr.is_none() && t.keys.is_empty()) else { continue };
                v.push(Field { kind: FieldKind::Text, label: l.name.clone(), id: l.id, value: t.value.text().into() });
            },
            Some((ItemKind::Footage(f), n)) if !matches!(f.kind, FootageKind::Psd { .. } | FootageKind::Model) => v.push(Field { kind: FieldKind::Media, label: n.clone(), id: i, value: f.path.clone() }),
            _ => {}
        }
    }
    v
}
fn fonts(p: &Project) -> Vec<String> {
    let mut v: Vec<String> = p.comps().flat_map(|(_, _, c)| &c.layers).filter_map(|l| Some(l.root.child("text")?.prop("font")?.value.text().to_string())).filter(|f| !f.is_empty()).collect();
    v.sort();
    v.dedup();
    v
}
/// Berkas `.gltf` membawa tekstur dan data di sampingnya; hanya bentuk satu berkas yang bisa dikemas.
fn packable(f: &Footage) -> Result<(), String> {
    if f.kind == FootageKind::Model && f.path.to_lowercase().ends_with(".obj") { return Err("Model .obj membawa bahan dan tekstur di berkas terpisah. Simpan sebagai .glb dulu supaya bisa ikut dikemas.".into()) }
    if f.kind == FootageKind::Model && f.path.to_lowercase().ends_with(".gltf") { return Err("Model .gltf terdiri dari banyak berkas. Simpan sebagai .glb dulu supaya bisa ikut dikemas.".into()) }
    Ok(())
}
/// Kemas komposisi `root` ke `out`. `png` = gambar pratinjau.
pub fn pack(p: &Project, root: u64, name: &str, note: &str, fields: Vec<Field>, png: &[u8], out: &Path) -> Result<(), String> {
    let mut q = subset(p, root);
    let c = q.comp(root).ok_or("Komposisi tidak ditemukan")?;
    let meta = Meta { format: q.format, name: name.into(), note: note.into(), root, w: c.w, h: c.h, fps: c.fps, dur: c.dur, fields, fonts: fonts(&q) };
    let tmp = out.with_extension("tmp~");
    let r = (|| -> Result<(), String> {
        let e = |e: std::io::Error| format!("Gagal menulis template: {e}");
        let z = |e: zip::result::ZipError| format!("Gagal menulis template: {e}");
        let mut w = zip::ZipWriter::new(std::io::BufWriter::new(std::fs::File::create(&tmp).map_err(e)?));
        let thin = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        // Video dan gambar sudah terkompresi.
        let raw = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).large_file(true);
        let mut names: HashMap<String, String> = HashMap::new();
        for it in &mut q.items {
            let ItemKind::Footage(f) = &mut Arc::make_mut(it).kind else { continue };
            packable(f)?;
            let mut put = |s: &mut String| -> Result<(), String> {
                if !names.contains_key(s.as_str()) {
                    let src = Path::new(s.as_str());
                    let x: String = src.extension().map_or("bin".into(), |e| e.to_string_lossy().chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect());
                    let n = format!("media/{:04}.{}", names.len() + 1, x.to_lowercase());
                    let mut r = std::fs::File::open(src).map_err(|_| format!("Media tidak ditemukan: {s}"))?;
                    w.start_file(&n, raw).map_err(z)?;
                    std::io::copy(&mut r, &mut w).map_err(e)?;
                    names.insert(s.clone(), n);
                }
                *s = names[s.as_str()].clone();
                Ok(())
            };
            put(&mut f.path)?;
            if let FootageKind::Sequence { files } = &mut f.kind { for s in files { put(s)? } }
        }
        let mut meta = meta;
        for f in meta.fields.iter_mut().filter(|f| f.kind == FieldKind::Media) { if let Some(n) = names.get(&f.value) { f.value = n.clone() } }
        for (n, d) in [("template.json", serde_json::to_vec(&meta).map_err(|e| e.to_string())?), ("project.json", q.to_json().into_bytes()), ("preview.png", png.to_vec())] {
            w.start_file(n, thin).map_err(z)?;
            w.write_all(&d).map_err(e)?;
        }
        w.finish().map_err(z)?.flush().map_err(e)?;
        std::fs::rename(&tmp, out).map_err(e)
    })();
    if r.is_err() { let _ = std::fs::remove_file(&tmp); }
    r
}
type Zip = zip::ZipArchive<std::io::BufReader<std::fs::File>>;
fn open(f: &Path) -> Result<Zip, String> {
    let z = zip::ZipArchive::new(std::io::BufReader::new(std::fs::File::open(f).map_err(|e| e.to_string())?)).map_err(|_| "Berkas ini bukan template Bernka Motion".to_string())?;
    if z.len() > MAX_FILES { return Err("Template berisi terlalu banyak berkas".into()) }
    Ok(z)
}
fn entry(z: &mut Zip, n: &str, max: u64) -> Result<Vec<u8>, String> {
    let f = z.by_name(n).map_err(|_| format!("Template tidak lengkap: {n} tidak ada"))?;
    let mut v = vec![];
    f.take(max + 1).read_to_end(&mut v).map_err(|e| format!("Template rusak: {e}"))?;
    if v.len() as u64 > max { return Err("Template terlalu besar".into()) }
    Ok(v)
}
/// Keterangan dan pratinjau tanpa membongkar isinya.
pub fn info(f: &Path) -> Result<(Meta, Vec<u8>), String> {
    let mut z = open(f)?;
    let m: Meta = serde_json::from_slice(&entry(&mut z, "template.json", 16 << 20)?).map_err(|e| format!("Template rusak: {e}"))?;
    if m.format > FORMAT { return Err(format!("Template dibuat dengan versi yang lebih baru (format {}).", m.format)) }
    Ok((m, entry(&mut z, "preview.png", 32 << 20).unwrap_or_default()))
}
/// Bongkar template ke `dir` (untuk medianya) dan kembalikan proyek berisi item dengan nomor baru.
pub fn load(f: &Path, dir: &Path) -> Result<(Project, Meta), String> {
    let (mut meta, _) = info(f)?;
    let mut z = open(f)?;
    let s = String::from_utf8(entry(&mut z, "project.json", MAX_JSON)?).map_err(|_| "Template rusak".to_string())?;
    let mut p = Project::from_json(&s)?;
    if p.comp(meta.root).is_none() { return Err("Template rusak: komposisi utama tidak ada".into()) }
    let mut done: HashMap<String, String> = HashMap::new();
    let mut total = 0u64;
    let mut take = |s: &mut String| -> Result<(), String> {
        if let Some(d) = done.get(s.as_str()) { *s = d.clone(); return Ok(()) }
        // Hanya nama polos di dalam media/ yang diterima, jadi berkas tidak bisa keluar dari folder tujuan.
        let n = s.strip_prefix("media/").filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '.') && !n.starts_with('.') && !n.contains("..")).ok_or("Template rusak: jalur media tidak sah")?;
        let mut e = z.by_name(s).map_err(|_| format!("Template tidak lengkap: {s} tidak ada"))?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let to = dir.join(n);
        if !std::fs::metadata(&to).is_ok_and(|m| m.len() == e.size()) {
            let t = to.with_extension("tmp~");
            let mut w = std::fs::File::create(&t).map_err(|e| e.to_string())?;
            let k = std::io::copy(&mut (&mut e).take(MAX_MEDIA.saturating_sub(total) + 1), &mut w).map_err(|e| format!("Gagal membongkar template: {e}"))?;
            total += k;
            if total > MAX_MEDIA { let _ = std::fs::remove_file(&t); return Err("Media di dalam template terlalu besar".into()) }
            drop(w);
            std::fs::rename(&t, &to).map_err(|e| e.to_string())?;
        }
        let d = to.to_string_lossy().to_string();
        done.insert(s.clone(), d.clone());
        *s = d;
        Ok(())
    };
    for it in &mut p.items {
        if let ItemKind::Footage(f) = &mut Arc::make_mut(it).kind {
            take(&mut f.path)?;
            if let FootageKind::Sequence { files } = &mut f.kind { for s in files { take(s)? } }
        }
    }
    let map = renumber(&mut p);
    let new = |i: u64| map.get(&i).copied().unwrap_or(i);
    meta.root = new(meta.root);
    for f in &mut meta.fields {
        f.id = new(f.id);
        if f.kind == FieldKind::Media { if let Some(d) = done.get(&f.value) { f.value = d.clone() } }
    }
    let have = bm_render::text::font_names();
    meta.fonts.retain(|f| !have.iter().any(|h| h == f));
    Ok((p, meta))
}
/// Beri nomor baru ke semua item dan layer supaya bisa digabung ke proyek mana pun.
fn renumber(p: &mut Project) -> HashMap<u64, u64> {
    let mut map: HashMap<u64, u64> = p.items.iter().map(|i| (i.id, next_id())).collect();
    for it in &mut p.items {
        let it = Arc::make_mut(it);
        it.id = map[&it.id];
        if let ItemKind::Comp(c) = &mut it.kind {
            let v = clone_layers(&c.layers);
            for (a, b) in c.layers.iter().zip(&v) { map.insert(a.id, b.id); }
            c.layers = v;
        }
    }
    for it in &mut p.items {
        if let ItemKind::Comp(c) = &mut Arc::make_mut(it).kind {
            for l in &mut c.layers { if let LayerKind::Item(i) = &mut l.kind { *i = map.get(i).copied().unwrap_or(0) } }
        }
    }
    map
}
/// Isi bidang yang diganti pengguna.
pub fn fill(p: &mut Project, fields: &[Field]) -> Result<(), String> {
    for f in fields {
        match f.kind {
            FieldKind::Text => for it in &mut p.items {
                if !matches!(&it.kind, ItemKind::Comp(c) if c.layer(f.id).is_some()) { continue }
                let ItemKind::Comp(c) = &mut Arc::make_mut(it).kind else { continue };
                if let Some(t) = c.layer_mut(f.id).and_then(|l| l.root.child_mut("text")).and_then(|g| g.prop_mut("text")) { t.value = Value::Text(f.value.clone()) }
            },
            FieldKind::Media => {
                let Some(old) = p.footage(f.id).cloned() else { continue };
                if old.path == f.value { continue }
                let new = crate::probe(Path::new(&f.value))?;
                let n = Path::new(&f.value).file_name().map_or(String::new(), |n| n.to_string_lossy().into());
                let (a, b) = ([old.w as f64, old.h as f64], [new.w as f64, new.h as f64]);
                if let Some(i) = p.item_mut(f.id) { i.kind = ItemKind::Footage(new); i.name = n }
                if a == b || a[0] < 1. || b[0] < 1. { continue }
                // Media berukuran lain dibuat menutup bidang yang sama.
                let k = (a[0] / b[0]).max(a[1] / b[1]);
                for it in &mut p.items {
                    let ItemKind::Comp(c) = &mut Arc::make_mut(it).kind else { continue };
                    for l in c.layers.iter_mut().filter(|l| l.kind == LayerKind::Item(f.id)) {
                        let q = |v: &Value, g: &dyn Fn([f64; 3]) -> [f64; 3]| Value::V3(g(v.v3()));
                        for (key, g) in [("anchor", &(|v: [f64; 3]| [b[0] / 2. + (v[0] - a[0] / 2.) / k, b[1] / 2. + (v[1] - a[1] / 2.) / k, v[2]]) as &dyn Fn([f64; 3]) -> [f64; 3]), ("scale", &|v| [v[0] * k, v[1] * k, v[2]])] {
                            let r = l.tr_mut(key);
                            r.value = q(&r.value, g);
                            r.keys.iter_mut().for_each(|x| x.v = q(&x.v, g));
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
/// Folder media untuk template `f` di dalam `base`; isinya sama untuk berkas yang sama.
pub fn media_dir(base: &Path, f: &Path) -> PathBuf {
    let m = std::fs::metadata(f).ok();
    let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let h = f.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325u64 ^ t ^ m.map_or(0, |m| m.len()).rotate_left(32), |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    base.join(format!("{h:016x}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn roundtrip_with_media_and_new_ids() {
        let d = std::env::temp_dir().join(format!("bmt-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let img = |n: &str, w: u32, h: u32| { let f = d.join(n); image::RgbaImage::from_pixel(w, h, image::Rgba([200, 30, 30, 255])).save(&f).unwrap(); f };
        let a = img("foto saya.png", 64, 32);
        let mut p = Project::default();
        let other = p.add("lain", ItemKind::Comp(Comp::new(10, 10, 25., 1.)), None);
        let m = p.add("foto", ItemKind::Footage(crate::probe(&a).unwrap()), None);
        let mut c = Comp::new(320, 180, 25., 3.);
        let mut t = Layer::new("Judul", LayerKind::Text, 3., [320., 180.]);
        t.root.child_mut("text").unwrap().prop_mut("text").unwrap().value = Value::Text("Asli".into());
        let mut l = Layer::new("Foto", LayerKind::Item(m), 3., [320., 180.]);
        l.tr_mut("anchor").value = Value::V3([32., 16., 0.]);
        l.matte = Some(Matte { layer: t.id, mode: MatteMode::Alpha });
        c.layers = vec![t, l];
        let root = p.add("Utama", ItemKind::Comp(c), None);
        let f = d.join("x.bmtemplate");
        let v = fields(&p, root);
        assert_eq!(v.iter().map(|f| f.label.as_str()).collect::<Vec<_>>(), ["Judul", "foto"]);
        pack(&p, root, "Contoh", "", v, b"png", &f).unwrap();
        let (mut q, meta) = load(&f, &d.join("isi")).unwrap();
        assert!(q.items.iter().all(|i| p.item(i.id).is_none()) && q.items.len() == 2, "nomor baru, tanpa komposisi {other}");
        let c = q.comp(meta.root).unwrap();
        assert_eq!(c.layers[1].matte.unwrap().layer, c.layers[0].id);
        let LayerKind::Item(i) = c.layers[1].kind else { panic!() };
        assert!(Path::new(&q.footage(i).unwrap().path).starts_with(d.join("isi")) && Path::new(&q.footage(i).unwrap().path).is_file());
        let mut fl = meta.fields.clone();
        fl[0].value = "Baru".into();
        fl[1].value = img("b.png", 100, 100).to_string_lossy().into();
        fill(&mut q, &fl).unwrap();
        let c = q.comp(meta.root).unwrap();
        assert_eq!(c.layers[0].root.child("text").unwrap().prop("text").unwrap().value.text(), "Baru");
        assert_eq!((c.layers[1].tr("anchor").value.v3(), c.layers[1].tr("scale").value.v3()), ([50., 50., 0.], [64., 64., 100.]));
        // Arsip yang menunjuk keluar folder ditolak.
        let bad = d.join("jahat.bmtemplate");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&bad).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        let mut j = subset(&p, root);
        for i in &mut j.items { if let ItemKind::Footage(f) = &mut Arc::make_mut(i).kind { f.path = "media/../../keluar.png".into() } }
        for (n, s) in [("template.json", serde_json::to_vec(&Meta { root, fields: vec![], ..meta.clone() }).unwrap()), ("project.json", j.to_json().into_bytes()), ("media/../../keluar.png", vec![1])] { z.start_file(n, o).unwrap(); z.write_all(&s).unwrap(); }
        z.finish().unwrap();
        assert!(load(&bad, &d.join("isi2")).is_err());
        assert!(info(&a).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
