//! Pustaka preset per efek. Tiap baris: jenis efek, kelompok, nama, isi.
//! Isi: `kunci=nilai ...` untuk efek itu sendiri, lalu `| jenis kunci=nilai ...` untuk tiap elemen di dalamnya.
use crate::model::{Group, Node};
use crate::presets::literal;
use crate::registry::{group_spec, new_group};

pub type Entry = (&'static str, &'static str, &'static str, &'static str);
include!("gallery_data.rs");

pub fn of(kind: &str) -> impl Iterator<Item = (usize, &'static Entry)> + '_ {
    GALLERY.iter().enumerate().filter(move |(_, e)| e.0 == kind)
}
pub fn has(kind: &str) -> bool {
    GALLERY.iter().any(|e| e.0 == kind)
}
/// Jenis anak yang ikut diganti saat preset dimuat.
pub fn child(kind: &str) -> bool {
    kind.starts_with("fx.") || kind.starts_with("flare.") || kind.starts_with("paint.") || kind.starts_with("liq.") || kind.starts_with("part.") || kind.starts_with("obj.")
}
fn fill(g: &mut Group, args: &str, size: [f64; 2]) -> Result<(), String> {
    for a in args.split_whitespace() {
        let (k, v) = a.split_once('=').ok_or_else(|| format!("{}: {a}", g.kind))?;
        let v = literal(&g.kind, k, v, size).ok_or_else(|| format!("{}: {a}", g.kind))?;
        let n = g.kind.clone();
        g.prop_mut(k).ok_or(format!("{n}.{k}"))?.value = v;
    }
    Ok(())
}
/// Nilai yang tidak ikut preset: tempat, layer rujukan, dan benih milik pengguna.
fn keep(k: &str) -> bool {
    matches!(k, "pos" | "center" | "seed" | "source" | "layer" | "sprite" | "matte" | "track" | "mask" | "map" | "to" | "back" | "next" | "extra" | "p2" | "p3" | "p4" | "p5")
}
/// Bangun grup dari teks isi preset.
pub fn parse(kind: &str, text: &str, size: [f64; 2]) -> Result<Group, String> {
    if group_spec(kind).is_none() { return Err(format!("Jenis tidak dikenal: {kind}")) }
    let mut g = new_group(kind, size);
    let mut parts = text.split('|');
    fill(&mut g, parts.next().unwrap_or(""), size)?;
    for p in parts {
        let (k, a) = p.trim().split_once(' ').unwrap_or((p.trim(), ""));
        g.items.push(Node::Group(parse(k, a, size)?));
    }
    Ok(g)
}
/// Terapkan preset ke-`i` pada `g`: parameter kembali ke bawaan lalu diisi, elemen lama diganti.
pub fn load(g: &mut Group, i: usize, size: [f64; 2]) -> Result<(), String> {
    let e = GALLERY.get(i).filter(|e| e.0 == g.kind).ok_or("Preset bukan untuk efek ini")?;
    let mut q = parse(e.0, e.3, size)?;
    let own = e.3.split('|').next().unwrap_or("");
    let named: Vec<&str> = own.split_whitespace().filter_map(|a| a.split_once('=')).map(|a| a.0).collect();
    // Preset bahan hanya menyentuh bahannya; letak dan ukuran objek tetap.
    let part = e.0.starts_with("obj.");
    for n in &mut g.items {
        if let Node::Prop(p) = n {
            if part && !named.contains(&p.key.as_str()) { continue }
            if keep(&p.key) && !named.contains(&p.key.as_str()) { continue }
            if let Some(q) = q.prop(&p.key) { p.value = q.value.clone(); p.keys.clear(); p.expr = None }
        }
    }
    g.items.retain(|n| !matches!(n, Node::Group(x) if child(&x.kind)));
    g.items.extend(q.items.drain(..).filter(|n| matches!(n, Node::Group(_))));
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_entry_loads() {
        let mut seen = std::collections::HashSet::new();
        let mut bad = vec![];
        for (i, e) in GALLERY.iter().enumerate() {
            let mut g = new_group(e.0, [1920., 1080.]);
            if let Err(x) = load(&mut g, i, [1920., 1080.]) { bad.push(format!("{}: {x}", e.2)) }
            assert!(seen.insert((e.0, e.2)), "ganda: {} {}", e.0, e.2);
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
