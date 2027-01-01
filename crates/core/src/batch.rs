//! Render massal: satu proyek, banyak versi dari baris CSV.
//! Judul kolom = nama layer. Isinya mengganti teks, berkas gambar/video, atau warna solid.
use crate::model::*;
use crate::value::Value;

pub struct Table {
    pub head: Vec<String>,
    pub rows: Vec<Vec<String>>,
}
/// Baca CSV berpemisah koma, titik koma, atau tab (ekspor Excel Indonesia memakai titik koma).
pub fn parse_csv(s: &str) -> Result<Table, String> {
    let s = s.trim_start_matches('\u{feff}');
    let first = s.lines().next().unwrap_or("");
    let sep = [';', '\t', ','].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap_or(',');
    let (mut rows, mut row, mut cur, mut q) = (vec![], vec![], String::new(), false);
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if q && it.peek() == Some(&'"') => { it.next(); cur.push('"') }
            '"' if q || cur.is_empty() => q = !q,
            c if c == sep && !q => row.push(std::mem::take(&mut cur)),
            '\r' if !q => {}
            '\n' if !q => { row.push(std::mem::take(&mut cur)); rows.push(std::mem::take(&mut row)) }
            c => cur.push(c),
        }
    }
    if q {
        return Err("Tanda kutip di CSV tidak ditutup".into());
    }
    if !cur.is_empty() || !row.is_empty() {
        row.push(cur);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    if rows.len() < 2 {
        return Err("CSV butuh baris judul dan minimal satu baris data".into());
    }
    let head: Vec<String> = rows.remove(0).into_iter().map(|h| h.trim().to_string()).collect();
    rows.iter_mut().for_each(|r| r.resize(head.len(), String::new()));
    Ok(Table { head, rows })
}
fn hex(s: &str) -> Option<[f64; 4]> {
    let s = s.trim().strip_prefix('#')?;
    let v = u32::from_str_radix(s, 16).ok().filter(|_| s.len() == 6)?;
    Some([(v >> 16 & 255) as f64 / 255., (v >> 8 & 255) as f64 / 255., (v & 255) as f64 / 255., 1.])
}
/// Proyek dengan isi satu baris. `probe` membaca berkas media pengganti.
pub fn apply(p: &Project, head: &[String], row: &[String], probe: &dyn Fn(&str) -> Result<Footage, String>) -> Result<Project, String> {
    let mut p = p.clone();
    let ids: Vec<u64> = p.comps().map(|c| c.0).collect();
    for (h, v) in head.iter().zip(row) {
        if is_name(h) || v.trim().is_empty() {
            continue;
        }
        let mut hit = false;
        for id in &ids {
            let found: Vec<(u64, LayerKind)> = p.comp(*id).into_iter().flat_map(|c| &c.layers).filter(|l| l.name.eq_ignore_ascii_case(h)).map(|l| (l.id, l.kind.clone())).collect();
            for (lid, kind) in found {
                hit = true;
                let swap = match kind {
                    LayerKind::Item(old) if p.footage(old).is_some() => {
                        let f = probe(v.trim()).map_err(|e| format!("Kolom {h}: {e}"))?;
                        let (o, n) = (p.item_size(old).map_or([1.; 2], |s| s.0), [f.w as f64, f.h as f64]);
                        Some((p.add(v.trim(), ItemKind::Footage(f), None), o, n))
                    }
                    _ => None,
                };
                let Some(l) = p.comp_mut(*id).and_then(|c| c.layer_mut(lid)) else { continue };
                match (&l.kind, swap) {
                    (LayerKind::Text, _) => if let Some(q) = l.root.child_mut("text").and_then(|g| g.prop_mut("text")) {
                        q.keys.clear();
                        q.expr = None;
                        q.value = Value::Text(v.replace("\\n", "\n"));
                    },
                    (LayerKind::Solid, _) => {
                        let k = hex(v).ok_or(format!("Kolom {h}: warna ditulis seperti #FF8A4C"))?;
                        if let Some(q) = l.root.child_mut("source").and_then(|g| g.prop_mut("color")) { q.keys.clear(); q.value = Value::Color(k) }
                    }
                    (LayerKind::Item(_), Some((n, o, z))) if o[0] > 0. && z[0] > 0. => {
                        // Media baru menempati bingkai yang sama dengan yang lama.
                        let k = (o[0] / z[0]).max(o[1] / z[1]);
                        l.kind = LayerKind::Item(n);
                        let f = |v: &Value, m: [f64; 2]| { let c = v.v3(); Value::V3([c[0] * m[0], c[1] * m[1], c[2]]) };
                        for (key, m) in [("anchor", [z[0] / o[0], z[1] / o[1]]), ("scale", [k, k])] {
                            let q = l.tr_mut(key);
                            q.value = f(&q.value, m);
                            q.keys.iter_mut().for_each(|x| x.v = f(&x.v, m));
                        }
                    }
                    (LayerKind::Item(_), Some((n, ..))) => l.kind = LayerKind::Item(n),
                    _ => {}
                }
            }
        }
        if !hit {
            return Err(format!("Tidak ada layer bernama \"{h}\""));
        }
    }
    Ok(p)
}
fn is_name(h: &str) -> bool {
    matches!(h.to_lowercase().as_str(), "berkas" | "file" | "nama berkas" | "output")
}
/// Nama keluaran baris ke-`i` tanpa ekstensi, aman dipakai di Windows.
pub fn output_name(t: &Table, i: usize, base: &str) -> String {
    let n = t.head.iter().position(|h| is_name(h)).map(|k| t.rows[i][k].trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| format!("{base} {:03}", i + 1));
    let n: String = n.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { '_' }).collect();
    n.trim_matches([' ', '.']).to_string()
}
/// CSV contoh dari layer yang bisa diganti di komposisi ini.
pub fn sample_csv(p: &Project, c: &Comp) -> String {
    let q = |s: &str| format!("\"{}\"", s.replace('"', "\"\"").replace('\n', "\\n"));
    let (mut h, mut r) = (vec![q("berkas")], vec![q("versi 1")]);
    for l in &c.layers {
        let v = match &l.kind {
            LayerKind::Text => l.root.child("text").and_then(|g| g.prop("text")).map(|p| p.at(0.).text().to_string()),
            LayerKind::Item(i) => p.footage(*i).map(|f| f.path.clone()),
            _ => None,
        };
        if let Some(v) = v {
            h.push(q(&l.name));
            r.push(q(&v));
        }
    }
    format!("\u{feff}{}\r\n{}\r\n", h.join(";"), r.join(";"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_quotes_and_separators() {
        let t = parse_csv("\u{feff}berkas;Judul\r\na;\"x;\"\"y\"\"\nz\"\r\n\r\nb\r\n").unwrap();
        assert_eq!(t.head, ["berkas", "Judul"]);
        assert_eq!(t.rows, [["a", "x;\"y\"\nz"], ["b", ""]]);
        assert!(parse_csv("a,b").is_err() && parse_csv("a\n\"b").is_err());
    }
    #[test]
    fn rows_replace_text_color_and_media() {
        let mut p = Project::default();
        let mut c = Comp::new(100, 100, 25., 1.);
        c.layers.push(Layer::new("Judul", LayerKind::Text, 1., [100.; 2]));
        c.layers.push(Layer::new("Latar", LayerKind::Solid, 1., [100.; 2]));
        let f = |w, h| Footage { path: "x".into(), kind: FootageKind::Image, w, h, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() };
        let i = p.add("foto", ItemKind::Footage(f(100, 100)), None);
        c.layers.push(Layer::new("Foto", LayerKind::Item(i), 1., [100.; 2]));
        let id = p.add("Main", ItemKind::Comp(c), None);
        let h: Vec<String> = ["berkas", "judul", "Latar", "Foto"].map(String::from).to_vec();
        let ok = |_: &str| Ok(f(200, 400));
        let n = apply(&p, &h, &["a", "Halo", "#ff0000", "b.png"].map(String::from), &ok).unwrap();
        let c = n.comp(id).unwrap();
        assert_eq!(c.layers[0].root.child("text").unwrap().prop("text").unwrap().value.text(), "Halo");
        assert_eq!(c.layers[1].root.child("source").unwrap().prop("color").unwrap().value.color(), [1., 0., 0., 1.]);
        assert_eq!(c.layers[2].tr("scale").value.v3()[0], 50.);
        assert!(apply(&p, &["Salah".into()], &["x".into()], &ok).is_err());
        assert!(apply(&p, &h[2..3], &["merah".into()], &ok).is_err());
        let t = parse_csv(&sample_csv(&p, p.comp(id).unwrap())).unwrap();
        assert_eq!(t.head, ["berkas", "Judul", "Foto"]);
        assert_eq!(output_name(&t, 0, "X"), "versi 1");
    }
}
