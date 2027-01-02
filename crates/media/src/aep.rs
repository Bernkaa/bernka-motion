//! Proyek After Effects (`.aep` biner dan `.aepx` XML) menjadi komposisi Bernka Motion.
//! Hanya membaca. Ditulis sendiri dari catatan format terbuka; rujukannya ada di THIRD-PARTY.md.
//! Yang tidak punya padanan dicatat di `Scene::notes`, tidak dibuang diam-diam.
use crate::svg::Scene;
use bm_core::registry::new_group;
use bm_core::*;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

// ---------- Pohon chunk ----------
/// Satu chunk RIFX. Daftar punya `kids`, selain itu `data`.
#[derive(Default, Debug)]
struct Ch {
    id: String,
    data: Vec<u8>,
    kids: Vec<Ch>,
}
const DEPTH: usize = 64;
const MAX_CHUNKS: usize = 4_000_000;
impl Ch {
    fn kid(&self, id: &str) -> Option<&Ch> {
        self.kids.iter().find(|c| c.id == id)
    }
    fn all<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Ch> + 'a {
        self.kids.iter().filter(move |c| c.id == id)
    }
    fn u8(&self, i: usize) -> u8 {
        self.data.get(i).copied().unwrap_or(0)
    }
    fn u16(&self, i: usize) -> u16 {
        u16::from_be_bytes([self.u8(i), self.u8(i + 1)])
    }
    fn u32(&self, i: usize) -> u32 {
        (self.u16(i) as u32) << 16 | self.u16(i + 2) as u32
    }
    fn i32(&self, i: usize) -> i32 {
        self.u32(i) as i32
    }
    fn f32(&self, i: usize) -> f64 {
        fine(f32::from_bits(self.u32(i)) as f64)
    }
    fn f64(&self, i: usize) -> f64 {
        fine(f64::from_bits((self.u32(i) as u64) << 32 | self.u32(i + 4) as u64))
    }
    fn ratio(&self, i: usize) -> f64 {
        self.i32(i) as f64 / (self.u32(i + 4) as f64).max(1.)
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.data).into_owned()
    }
    /// Isi `Utf8` pertama.
    fn label(&self) -> String {
        self.kid("Utf8").map(|c| c.text()).unwrap_or_default()
    }
    fn find(&self, id: &str) -> Option<&Ch> {
        self.kids.iter().find_map(|c| if c.id == id { Some(c) } else { c.find(id) })
    }
}
fn fine(v: f64) -> f64 {
    if v.is_finite() { v } else { 0. }
}
fn ascii(d: &[u8]) -> String {
    d.iter().take_while(|c| **c != 0).map(|c| *c as char).collect()
}
fn riff(d: &[u8], depth: usize, left: &mut usize) -> Option<Vec<Ch>> {
    let (mut v, mut i) = (vec![], 0);
    while i + 8 <= d.len() {
        *left = left.checked_sub(1)?;
        let n = u32::from_be_bytes(d[i + 4..i + 8].try_into().ok()?) as usize;
        let body = d.get(i + 8..(i + 8).checked_add(n)?)?;
        let name = |b: &[u8]| String::from_utf8_lossy(b).trim_end().to_string();
        let id = name(&d[i..i + 4]);
        let c = if id == "LIST" && n >= 4 {
            let t = name(&body[..4]);
            // Dokumen teks bukan deretan chunk.
            if t == "btdk" || depth >= DEPTH { Ch { id: t, data: body[4..].to_vec(), kids: vec![] } } else {
                match riff(&body[4..], depth + 1, left) { Some(kids) => Ch { id: t, data: vec![], kids }, None => Ch { id: t, data: body[4..].to_vec(), kids: vec![] } }
            }
        } else if matches!(id.as_str(), "tdsn" | "pdnm" | "fnam") && depth < DEPTH {
            Ch { id, data: vec![], kids: riff(body, depth + 1, left).unwrap_or_default() }
        } else {
            Ch { id, data: body.to_vec(), kids: vec![] }
        };
        v.push(c);
        i += 8 + n + (n & 1);
    }
    Some(v)
}
fn xml(n: usvg::roxmltree::Node, depth: usize) -> Option<Ch> {
    let tag = n.tag_name().name();
    if depth > DEPTH || tag == "ProjectXMPMetadata" {
        return None;
    }
    if tag == "string" {
        return Some(Ch { id: "Utf8".into(), data: n.descendants().filter(|t| t.is_text()).filter_map(|t| t.text()).collect::<String>().into_bytes(), kids: vec![] });
    }
    if tag == "fileReference" {
        let m: serde_json::Map<String, serde_json::Value> = n.attributes().map(|a| (a.name().to_string(), a.value().into())).collect();
        return Some(Ch { id: "alas".into(), data: serde_json::Value::Object(m).to_string().into_bytes(), kids: vec![] });
    }
    let data = match n.attribute("bdata") {
        Some(h) => h.as_bytes().chunks(2).map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect::<Option<Vec<u8>>>()?,
        None => vec![],
    };
    Some(Ch { id: tag.into(), data, kids: n.children().filter(|c| c.is_element()).filter_map(|c| xml(c, depth + 1)).collect() })
}
fn tree(d: &[u8]) -> Result<Ch, String> {
    if d.starts_with(b"RIFX") && d.get(8..12) == Some(b"Egg!") {
        let n = (u32::from_be_bytes(d[4..8].try_into().unwrap()) as usize).saturating_add(8);
        let mut left = MAX_CHUNKS;
        let kids = d.get(12..n).and_then(|b| riff(b, 0, &mut left)).ok_or("Berkas .aep terpotong atau rusak")?;
        return Ok(Ch { id: "root".into(), data: vec![], kids });
    }
    let s = std::str::from_utf8(d).map_err(|_| "Ini bukan proyek After Effects")?;
    if !s.contains("<AfterEffectsProject") {
        return Err("Ini bukan proyek After Effects".into());
    }
    let x = usvg::roxmltree::Document::parse(s.trim_start_matches('\u{feff}')).map_err(|e| format!("Berkas .aepx rusak: {e}"))?;
    xml(x.root_element(), 0).ok_or_else(|| "Berkas .aepx rusak".into())
}

// ---------- Properti ----------
/// Isi satu grup properti: nama tetap, chunk nilainya, dan `mkif` sebelumnya untuk mask.
struct Ent<'a> {
    name: String,
    c: &'a Ch,
    mask: Option<&'a Ch>,
}
fn props(g: &Ch) -> Vec<Ent<'_>> {
    let (mut v, mut name, mut mask) = (vec![], None, None);
    for c in &g.kids {
        match c.id.as_str() {
            "tdmn" => name = Some(ascii(&c.data)),
            "mkif" => mask = Some(c),
            "tdsb" | "tdsn" => {}
            _ => if let Some(n) = name.take() { v.push(Ent { name: n, c, mask: mask.take() }) },
        }
    }
    v
}
fn get<'a>(g: &'a Ch, name: &str) -> Option<&'a Ch> {
    props(g).into_iter().find(|e| e.name == name).map(|e| e.c)
}
/// Bit 0 = menyala, bit 1 = masih bawaan.
fn flags(c: &Ch) -> u32 {
    c.kid("tdsb").map_or(1, |t| t.u32(0))
}
fn user_name(c: &Ch) -> Option<String> {
    c.kid("tdsn").map(|t| t.label()).filter(|s| !s.is_empty() && s != "-_0_/-")
}

#[derive(Default, Clone, Debug)]
struct K {
    t: f64,
    /// 1 linear, 2 bezier, 3 hold.
    into: u8,
    out: u8,
    v: Vec<f64>,
    /// Kecepatan dan pengaruh tiap komponen: masuk, lalu keluar.
    si: Vec<f64>,
    ii: Vec<f64>,
    so: Vec<f64>,
    io: Vec<f64>,
    tan: Option<([f64; 3], [f64; 3])>,
}
fn keys(p: &Ch) -> Vec<K> {
    let Some(h) = p.kid("tdb4") else { return vec![] };
    let Some((l, d)) = p.kid("list").and_then(|l| Some((l.kid("lhd3")?, l.kid("ldat")?))) else { return vec![] };
    let (n, unit) = ((h.u8(3) as usize).clamp(1, 4), (h.u32(12) as f64).max(1.));
    let (count, size) = (l.u32(8) as usize, l.u32(16) as usize);
    if size < 8 {
        return vec![];
    }
    (0..count.min(d.data.len() / size)).map(|i| {
        let o = i * size;
        let f = |j: usize, n: usize| (0..n).map(|k| d.f64(o + j + 8 * k)).collect::<Vec<_>>();
        let mut k = K { t: d.i32(o) as f64 / unit, into: d.u8(o + 4), out: d.u8(o + 5), ..K::default() };
        if h.u8(7) != 0 && size >= 56 + 24 * n {
            (k.si, k.ii, k.so, k.io, k.v) = (f(24, 1), f(32, 1), f(40, 1), f(48, 1), f(56, n));
            let t = |j: usize| { let v = f(j, n.min(3)); [v[0], v.get(1).copied().unwrap_or(0.), v.get(2).copied().unwrap_or(0.)] };
            k.tan = Some((t(56 + 8 * n), t(56 + 16 * n)));
        } else if size >= 8 + 40 * n {
            let b = 8 + 8 * n;
            (k.v, k.si, k.ii, k.so, k.io) = (f(8, n), f(b, n), f(b + 8 * n, n), f(b + 16 * n, n), f(b + 24 * n, n));
        } else if size >= 56 {
            (k.si, k.ii, k.so, k.io) = (f(24, 1), f(32, 1), f(40, 1), f(48, 1));
        }
        k
    }).collect()
}
fn arc(a: [f64; 3], ta: [f64; 3], tb: [f64; 3], b: [f64; 3]) -> f64 {
    let q = |u: f64| {
        let v = 1. - u;
        [0, 1, 2].map(|i| v * v * v * a[i] + 3. * v * v * u * (a[i] + ta[i]) + 3. * v * u * u * (b[i] + tb[i]) + u * u * u * b[i])
    };
    (0..32).map(|i| { let (p, q) = (q(i as f64 / 32.), q((i + 1) as f64 / 32.)); (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt() }).sum()
}
/// Sisi linear berdampingan dengan sisi bezier.
const STRAIGHT: Handle = Handle { x: 1. / 6., y: 1. / 6. };
/// Keyframe After Effects menjadi keyframe di sini. `size` mengubah pecahan ukuran layer ke piksel untuk nilai spasial.
fn convert(ks: &[K], conv: &dyn Fn(&[f64]) -> Value, size: Option<[f64; 2]>) -> Vec<Key> {
    let px = size.unwrap_or([1.; 2]);
    let dim = [px[0], px[1], 1.];
    let sc = |v: [f64; 3]| [v[0] * dim[0], v[1] * dim[1], v[2]];
    let at = |k: &K| { let g = |i: usize| k.v.get(i).copied().unwrap_or(0.); sc([g(0), g(1), g(2)]) };
    let mut out: Vec<Key> = ks.iter().map(|k| {
        let mut q = Key::new(k.t, conv(&k.v));
        if let (Some((a, b)), true) = (k.tan, k.v.len() < 4) {
            if a != [0.; 3] || b != [0.; 3] { (q.ti, q.to) = (Some(sc(a)), Some(sc(b))) }
        }
        q
    }).collect();
    for i in 0..ks.len() {
        let Some(b) = ks.get(i + 1) else { break };
        let a = &ks[i];
        let dt = (b.t - a.t).max(1e-9);
        if a.out == 3 || b.into == 3 { out[i].interp = Interp::Hold; continue }
        if a.out != 2 && b.into != 2 { out[i].interp = Interp::Linear; continue }
        // Perubahan nilai segmen ini, dalam satuan yang sama dengan kecepatannya.
        let (j, d) = if a.tan.is_some() && a.v.len() < 4 {
            let z = [0.; 3];
            (0, arc(at(a), a.tan.map_or(z, |t| sc(t.1)), b.tan.map_or(z, |t| sc(t.0)), at(b)) / size.map_or(1., |s| s[1].max(1e-9)))
        } else if a.v.len() == 4 && a.si.len() == 1 {
            (0, a.v.iter().zip(&b.v).map(|(x, y)| (x - y).powi(2)).sum::<f64>().sqrt())
        } else {
            // Satu kurva untuk semua komponen: diambil dari yang paling banyak berubah.
            let j = (0..a.v.len()).max_by(|x, y| (b.v[*x] - a.v[*x]).abs().total_cmp(&(b.v[*y] - a.v[*y]).abs())).unwrap_or(0);
            (j, if a.v.is_empty() { 0. } else { b.v[j] - a.v[j] })
        };
        let hand = |kind: u8, s: &[f64], f: &[f64]| {
            if kind != 2 { return STRAIGHT }
            let x = f.get(j).copied().unwrap_or(0.).clamp(0., 1.);
            Handle { x, y: if d.abs() > 1e-9 { (s.get(j).copied().unwrap_or(0.) * x * dt / d).clamp(-20., 20.) } else { 0. } }
        };
        out[i].interp = Interp::Bezier;
        out[i].hout = hand(a.out, &a.so, &a.io);
        out[i + 1].hin = hand(b.into, &b.si, &b.ii);
    }
    out
}
type Conv<'a> = &'a dyn Fn(&[f64]) -> Value;

#[derive(Default)]
struct Notes(BTreeMap<String, usize>);
impl Notes {
    fn add(&mut self, s: impl Into<String>) {
        *self.0.entry(s.into()).or_default() += 1;
    }
}
/// Isi satu properti dari `tdbs`: nilai diam, keyframe, dan ekspresi.
fn put(p: &mut Prop, c: &Ch, conv: Conv, size: Option<[f64; 2]>, n: &mut Notes) {
    let Some(h) = c.kid("tdb4") else { return };
    let ks = keys(c);
    if !ks.is_empty() {
        p.keys = convert(&ks, conv, size);
        p.value = p.keys[0].v.clone();
    } else if let Some(d) = c.kid("cdat") {
        let m = (h.u8(3) as usize).clamp(1, 4).min(d.data.len() / 8);
        if m > 0 { p.value = conv(&(0..m).map(|i| d.f64(i * 8)).collect::<Vec<_>>()) }
    }
    if h.u8(120) == 1 {
        let s = c.label();
        if !s.trim().is_empty() {
            p.expr = Some(s.replace("\r\n", "\n").replace('\r', "\n"));
            p.expr_on = h.u8(119) == 0;
            n.add("ekspresi ikut, periksa hasilnya");
        }
    }
}
fn at(v: &[f64], i: usize) -> f64 {
    v.get(i).copied().unwrap_or(0.)
}
fn argb(v: &[f64]) -> Value {
    Value::Color([at(v, 1) / 255., at(v, 2) / 255., at(v, 3) / 255., 1.])
}

/// Cara membaca satu parameter dan nilai bawaannya di After Effects.
#[derive(Clone, Copy)]
enum C {
    /// Angka dikali faktor.
    N(f64, f64),
    /// Dua angka dikali faktor.
    P(f64, [f64; 2]),
    /// Titik sebagai pecahan ukuran layer.
    Pt([f64; 2]),
    /// Warna ARGB 0..255.
    Col([f64; 3]),
    /// Pilihan mulai dari 1, lalu padanannya di sini.
    Pop(&'static [u8], u8),
    Chk(bool),
}
type Row = (&'static str, &'static str, C);
fn fill(g: &mut Group, src: &Ch, rows: &[Row], size: [f64; 2], n: &mut Notes) {
    fill_from(g, &|k| get(src, k).filter(|c| flags(c) & 2 == 0), rows, size, n)
}
/// `find` memberi properti tersimpan untuk nama di tabel; yang tidak ada memakai bawaan After Effects.
fn fill_from<'a>(g: &mut Group, find: &dyn Fn(&str) -> Option<&'a Ch>, rows: &[Row], size: [f64; 2], n: &mut Notes) {
    for (name, key, c) in rows {
        let Some(p) = g.prop_mut(key) else { debug_assert!(false, "{key}"); continue };
        let conv: Box<dyn Fn(&[f64]) -> Value> = match *c {
            C::N(k, d) => { p.value = Value::Num(d); Box::new(move |v| Value::Num(at(v, 0) * k)) }
            C::P(k, d) => { p.value = Value::V2(d); Box::new(move |v| Value::V2([at(v, 0) * k, at(v, 1) * k])) }
            C::Pt(d) => { p.value = Value::V2([d[0] * size[0], d[1] * size[1]]); Box::new(move |v| Value::V2([at(v, 0) * size[0], at(v, 1) * size[1]])) }
            C::Col(d) => { p.value = Value::Color([d[0], d[1], d[2], 1.]); Box::new(argb) }
            C::Pop(m, d) => { p.value = Value::Num(d as f64); Box::new(move |v| Value::Num(*m.get((at(v, 0).round() as usize).saturating_sub(1)).unwrap_or(&d) as f64)) }
            C::Chk(d) => { p.value = Value::Num(d as u8 as f64); Box::new(|v| Value::Num((at(v, 0) > 0.5) as u8 as f64)) }
        };
        if let Some(r) = find(name) { put(p, r, &*conv, matches!(c, C::Pt(_)).then_some(size), n) }
    }
}

// ---------- Path, mask, shape ----------
/// Bentuk bezier; `s` = ukuran layer untuk mask (kotaknya pecahan), 1 untuk shape.
fn bezier(c: &Ch, s: [f64; 2]) -> Option<BPath> {
    let (h, l) = (c.kid("shph")?, c.kid("list")?);
    let (x0, y0, x1, y1) = (h.f32(4), h.f32(8), h.f32(12), h.f32(16));
    let d = l.kid("ldat")?;
    let q: Vec<[f64; 2]> = (0..(l.kid("lhd3")?.u32(8) as usize).min(d.data.len() / 8)).map(|i| [(x0 + d.f32(i * 8) * (x1 - x0)) * s[0], (y0 + d.f32(i * 8 + 4) * (y1 - y0)) * s[1]]).collect();
    let n = q.len() / 3;
    let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    (n > 0).then(|| BPath { closed: h.u8(3) & 8 == 0, pts: (0..n).map(|i| BPt { p: q[i * 3], o: sub(q[i * 3 + 1], q[i * 3]), i: sub(q[(i * 3 + 3 * n - 1) % (3 * n)], q[i * 3]) }).collect() })
}
/// Properti path (`om-s`): satu bentuk, atau satu per keyframe.
fn put_path(p: &mut Prop, om: &Ch, s: [f64; 2], n: &mut Notes) {
    let v: Vec<BPath> = om.kid("omks").into_iter().flat_map(|o| o.all("shap")).filter_map(|c| bezier(c, s)).collect();
    let Some(a) = v.first() else { return };
    p.value = Value::Path(a.clone());
    let Some(t) = om.kid("tdbs") else { return };
    let ks = keys(t);
    if ks.len() > 1 && ks.len() == v.len() {
        // Satuan kecepatan path tidak diketahui; pengaruhnya saja yang dipakai.
        p.keys = convert(&ks, &|_| Value::Num(0.), None);
        for (k, b) in p.keys.iter_mut().zip(v) { k.v = Value::Path(b) }
    }
    if t.kid("tdb4").is_some_and(|h| h.u8(120) == 1) { n.add("ekspresi pada path dilewati") }
}
fn mask(e: &Ent, size: [f64; 2], n: &mut Notes) -> Group {
    let mut g = new_group("mask", size);
    let k = e.mask;
    let mode = k.map_or(1, |k| k.u32(4));
    if matches!(mode, 4 | 5) { n.add("mode mask Lighten/Darken disederhanakan") }
    for (key, v) in [("mode", match mode { 2 => 1., 3 | 5 => 2., 6 => 3., 0 => 4., _ => 0. }), ("invert", k.map_or(0., |k| (k.u8(0) != 0) as u8 as f64))] {
        if let Some(p) = g.prop_mut(key) { p.value = Value::Num(v) }
    }
    if let Some(s) = user_name(e.c) { g.name = s }
    if let Some(p) = g.prop_mut("path") {
        // Mask tanpa bentuk tersimpan berarti seluruh layer.
        p.value = Value::Path(BPath::rect(0., 0., size[0], size[1]));
        if let Some(o) = get(e.c, "ADBE Mask Shape") { put_path(p, o, size, n) }
    }
    if let (Some(p), Some(c)) = (g.prop_mut("feather"), get(e.c, "ADBE Mask Feather")) { put(p, c, &|v| Value::Num((at(v, 0) + at(v, 1)) / 2.), None, n) }
    fill(&mut g, e.c, &[("ADBE Mask Opacity", "opacity", C::N(100., 100.)), ("ADBE Mask Offset", "expansion", C::N(1., 0.))], size, n);
    g
}
const CAP: &[u8] = &[0, 1, 2];
const TWO: &[u8] = &[0, 1];
const W: [f64; 3] = [1.; 3];
/// Jenis item, grupnya di sini, dan parameternya.
type Item3 = (&'static str, &'static str, &'static [Row]);
const SHAPES: &[Item3] = &[
    ("ADBE Vector Shape - Rect", "shape.rect", &[("ADBE Vector Rect Size", "size", C::P(1., [100.; 2])), ("ADBE Vector Rect Position", "position", C::P(1., [0.; 2])), ("ADBE Vector Rect Roundness", "round", C::N(1., 0.))]),
    ("ADBE Vector Shape - Ellipse", "shape.ellipse", &[("ADBE Vector Ellipse Size", "size", C::P(1., [100.; 2])), ("ADBE Vector Ellipse Position", "position", C::P(1., [0.; 2]))]),
    ("ADBE Vector Shape - Star", "shape.star", &[
        ("ADBE Vector Star Type", "type", C::Pop(TWO, 0)), ("ADBE Vector Star Points", "points", C::N(1., 5.)), ("ADBE Vector Star Position", "position", C::P(1., [0.; 2])), ("ADBE Vector Star Rotation", "rotation", C::N(1., 0.)),
        ("ADBE Vector Star Inner Radius", "inner", C::N(1., 50.)), ("ADBE Vector Star Outer Radius", "outer", C::N(1., 100.)), ("ADBE Vector Star Inner Roundess", "inner_round", C::N(1., 0.)), ("ADBE Vector Star Outer Roundess", "outer_round", C::N(1., 0.)),
    ]),
    ("ADBE Vector Graphic - Fill", "shape.fill", &[("ADBE Vector Fill Color", "color", C::Col([1., 0., 0.])), ("ADBE Vector Fill Opacity", "opacity", C::N(1., 100.)), ("ADBE Vector Fill Rule", "rule", C::Pop(TWO, 0))]),
    ("ADBE Vector Graphic - Stroke", "shape.stroke", &[
        ("ADBE Vector Stroke Color", "color", C::Col(W)), ("ADBE Vector Stroke Opacity", "opacity", C::N(1., 100.)), ("ADBE Vector Stroke Width", "width", C::N(1., 2.)),
        ("ADBE Vector Stroke Line Cap", "cap", C::Pop(CAP, 0)), ("ADBE Vector Stroke Line Join", "join", C::Pop(CAP, 0)), ("ADBE Vector Stroke Miter Limit", "miter", C::N(1., 4.)),
    ]),
    ("ADBE Vector Graphic - G-Fill", "shape.gfill", &[("ADBE Vector Grad Type", "type", C::Pop(TWO, 0)), ("ADBE Vector Grad Start Pt", "start", C::P(1., [0.; 2])), ("ADBE Vector Grad End Pt", "end", C::P(1., [100., 0.])), ("ADBE Vector Fill Opacity", "opacity", C::N(1., 100.)), ("ADBE Vector Fill Rule", "rule", C::Pop(TWO, 0))]),
    ("ADBE Vector Graphic - G-Stroke", "shape.gstroke", &[
        ("ADBE Vector Grad Type", "type", C::Pop(TWO, 0)), ("ADBE Vector Grad Start Pt", "start", C::P(1., [0.; 2])), ("ADBE Vector Grad End Pt", "end", C::P(1., [100., 0.])), ("ADBE Vector Stroke Opacity", "opacity", C::N(1., 100.)), ("ADBE Vector Stroke Width", "width", C::N(1., 2.)),
        ("ADBE Vector Stroke Line Cap", "cap", C::Pop(CAP, 0)), ("ADBE Vector Stroke Line Join", "join", C::Pop(CAP, 0)), ("ADBE Vector Stroke Miter Limit", "miter", C::N(1., 4.)),
    ]),
    ("ADBE Vector Filter - Trim", "shape.trim", &[("ADBE Vector Trim Start", "start", C::N(1., 0.)), ("ADBE Vector Trim End", "end", C::N(1., 100.)), ("ADBE Vector Trim Offset", "offset", C::N(1., 0.)), ("ADBE Vector Trim Type", "mode", C::Pop(TWO, 0))]),
    ("ADBE Vector Filter - RC", "shape.round", &[("ADBE Vector RoundCorner Radius", "radius", C::N(1., 10.))]),
    ("ADBE Vector Filter - Merge", "shape.merge", &[("ADBE Vector Merge Type", "mode", C::Pop(&[0, 1, 2, 3, 4], 1))]),
    ("ADBE Vector Filter - Offset", "shape.offset", &[("ADBE Vector Offset Amount", "amount", C::N(1., 10.)), ("ADBE Vector Offset Line Join", "join", C::Pop(CAP, 0)), ("ADBE Vector Offset Miter Limit", "miter", C::N(1., 4.))]),
    ("ADBE Vector Filter - PB", "shape.pucker", &[("ADBE Vector PuckerBloat Amount", "amount", C::N(1., 0.))]),
    ("ADBE Vector Filter - Zigzag", "shape.zigzag", &[("ADBE Vector Zigzag Size", "size", C::N(1., 10.)), ("ADBE Vector Zigzag Detail", "ridges", C::N(1., 5.))]),
    ("ADBE Vector Filter - Repeater", "shape.repeater", &[("ADBE Vector Repeater Copies", "copies", C::N(1., 3.)), ("ADBE Vector Repeater Offset", "offset", C::N(1., 0.))]),
];
const GROUP_TR: &[Row] = &[("ADBE Vector Anchor", "anchor", C::P(1., [0.; 2])), ("ADBE Vector Position", "position", C::P(1., [0.; 2])), ("ADBE Vector Scale", "scale", C::P(1., [100.; 2])), ("ADBE Vector Rotation", "rotation", C::N(1., 0.)), ("ADBE Vector Group Opacity", "opacity", C::N(1., 100.))];
const REPEAT_TR: &[Row] = &[
    ("ADBE Vector Repeater Anchor", "anchor", C::P(1., [0.; 2])), ("ADBE Vector Repeater Position", "position", C::P(1., [100., 0.])), ("ADBE Vector Repeater Scale", "scale", C::P(1., [100.; 2])),
    ("ADBE Vector Repeater Rotation", "rotation", C::N(1., 0.)), ("ADBE Vector Repeater Opacity 1", "start_opacity", C::N(1., 100.)), ("ADBE Vector Repeater Opacity 2", "end_opacity", C::N(1., 100.)),
];
const DASH: &[Row] = &[("ADBE Vector Stroke Dash 1", "dash", C::N(1., 0.)), ("ADBE Vector Stroke Gap 1", "gap", C::N(1., 0.)), ("ADBE Vector Stroke Offset", "dash_offset", C::N(1., 0.))];
const Z: [f64; 2] = [100.; 2];
fn shapes(src: &Ch, depth: usize, n: &mut Notes) -> Vec<Node> {
    let mut v = vec![];
    for e in props(src) {
        if depth > 24 { break }
        let mut g = match e.name.as_str() {
            "ADBE Vector Group" => {
                let mut g = new_group("shape.group", Z);
                g.items = get(e.c, "ADBE Vectors Group").map_or(vec![], |c| shapes(c, depth + 1, n));
                let mut t = new_group("shape.transform", Z);
                if let Some(c) = get(e.c, "ADBE Vector Transform Group") {
                    fill(&mut t, c, GROUP_TR, Z, n);
                    if get(c, "ADBE Vector Skew").is_some_and(|s| flags(s) & 2 == 0) { n.add("skew pada grup shape dilewati") }
                }
                g.push(t)
            }
            "ADBE Vector Shape - Group" => {
                let mut g = new_group("shape.path", Z);
                if let (Some(p), Some(o)) = (g.prop_mut("path"), get(e.c, "ADBE Vector Shape")) { put_path(p, o, [1.; 2], n) }
                g
            }
            name => {
                let Some((_, kind, rows)) = SHAPES.iter().find(|s| s.0 == name) else {
                    if name != "ADBE Group End" { n.add(format!("item shape \"{}\" dilewati", name.trim_start_matches("ADBE Vector ").trim_start_matches("Filter - "))) }
                    continue;
                };
                let mut g = new_group(kind, Z);
                fill(&mut g, e.c, rows, Z, n);
                if let Some(t) = get(e.c, "ADBE Vector Repeater Transform") { fill(&mut g, t, REPEAT_TR, Z, n) }
                if kind.ends_with("stroke") {
                    if let Some(d) = get(e.c, "ADBE Vector Stroke Dashes").filter(|d| get(d, "ADBE Vector Stroke Dash 1").is_some()) {
                        fill(&mut g, d, DASH, Z, n);
                        // Garis putus tanpa Gap memakai panjang yang sama.
                        let same = get(d, "ADBE Vector Stroke Gap 1").is_none();
                        let v = g.prop("dash").map(|p| p.value.clone());
                        if let (true, Some(p), Some(v)) = (same, g.prop_mut("gap"), v) { p.value = v }
                    }
                }
                if kind.starts_with("shape.g") { gradient(&mut g, e.c, n) }
                g
            }
        };
        if let Some(s) = user_name(e.c) { g.name = s }
        g.enabled = flags(e.c) & 1 == 1;
        v.push(Node::Group(g));
    }
    v
}
/// Warna gradien disimpan sebagai XML, satu dokumen per keyframe.
fn gradient(g: &mut Group, src: &Ch, n: &mut Notes) {
    let docs: Vec<String> = get(src, "ADBE Vector Grad Colors").and_then(|c| c.find("GCky").or((c.id == "GCky").then_some(c))).map_or(vec![], |k| k.all("Utf8").map(|u| u.text()).collect());
    if docs.len() > 1 { n.add("animasi warna gradien dilewati") }
    let (mut col, mut alpha) = (vec![(0., [1.; 3]), (1., [0.; 3])], vec![]);
    if let Some(d) = docs.first().and_then(|d| usvg::roxmltree::Document::parse(d).ok()) {
        let list = |name: &str| -> Vec<Vec<f64>> {
            d.descendants().filter(|n| n.tag_name().name() == "key" && n.text() == Some(name)).filter_map(|k| k.next_sibling_element()).map(|a| a.children().filter(|f| f.tag_name().name() == "float").filter_map(|f| f.text()?.trim().parse().ok()).collect()).collect()
        };
        let c: Vec<_> = list("Stops Color").into_iter().filter(|v| v.len() >= 5).map(|v| (v[0].clamp(0., 1.), [v[2], v[3], v[4]])).collect();
        if c.len() > 1 { col = c }
        alpha = list("Stops Alpha").into_iter().filter(|v| v.len() >= 3).map(|v| (v[0].clamp(0., 1.), v[2])).collect::<Vec<_>>();
    }
    col.sort_by(|a, b| a.0.total_cmp(&b.0));
    alpha.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mix = |v: &[(f64, f64)], t: f64| -> f64 {
        let i = v.partition_point(|s| s.0 <= t);
        if i == 0 { v[0].1 } else if i == v.len() { v[i - 1].1 } else { let (a, b) = (v[i - 1], v[i]); a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0).max(1e-9) }
    };
    let look = |t: f64| -> [f64; 4] { [0, 1, 2, 3].map(|c| if c < 3 { mix(&col.iter().map(|s| (s.0, s.1[c])).collect::<Vec<_>>(), t) } else if alpha.is_empty() { 1. } else { mix(&alpha, t) }.clamp(0., 1.)) };
    let mut at: Vec<f64> = col.iter().map(|s| s.0).chain(alpha.iter().map(|s| s.0)).filter(|t| *t > 1e-4 && *t < 1. - 1e-4).collect();
    at.sort_by(f64::total_cmp);
    at.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    let mid: Vec<String> = at.iter().map(|t| { let c = look(*t).map(|v| (v * 255.).round() as u8); format!("{:.2}% #{:02x}{:02x}{:02x}{:02x}", t * 100., c[0], c[1], c[2], c[3]) }).collect();
    for (k, v) in [("color1", Value::Color(look(0.))), ("color2", Value::Color(look(1.))), ("stops", Value::Text(mid.join(", ")))] { if let Some(p) = g.prop_mut(k) { p.value = v } }
}

// ---------- Efek ----------
const DIRS: &[u8] = &[0, 1, 2];
const B3: [f64; 3] = [0.; 3];
const MID: [f64; 2] = [0.5; 2];
/// Nama internal After Effects untuk efek dan shape, dipakai skrip: `addProperty("ADBE Gaussian Blur 2")`.
pub fn script_names() -> Vec<(String, &'static str, Vec<(String, &'static str)>)> {
    EFFECTS.iter().chain(SHAPES).map(|(m, k, r)| (m.to_string(), *k, r.iter().map(|r| (r.0.to_string(), r.1)).collect())).collect()
}
const EFFECTS: &[Item3] = &[
    ("ADBE Slider Control", "fx.slider", &[("1", "slider", C::N(1., 0.))]),
    ("ADBE Angle Control", "fx.angle", &[("1", "angle", C::N(1., 0.))]),
    ("ADBE Checkbox Control", "fx.checkbox", &[("1", "checkbox", C::Chk(false))]),
    ("ADBE Color Control", "fx.color", &[("1", "color", C::Col([1., 0., 0.]))]),
    ("ADBE Point Control", "fx.point", &[("1", "point", C::Pt(MID))]),
    ("ADBE Gaussian Blur 2", "fx.gaussian", &[("1", "radius", C::N(1., 25.)), ("2", "dir", C::Pop(DIRS, 0)), ("3", "edge", C::Chk(true))]),
    ("ADBE Gaussian Blur", "fx.gaussian", &[("1", "radius", C::N(1., 0.)), ("2", "dir", C::Pop(DIRS, 0))]),
    ("ADBE Box Blur2", "fx.box", &[("1", "radius", C::N(1., 20.)), ("2", "iter", C::N(1., 3.)), ("3", "dir", C::Pop(DIRS, 0)), ("4", "edge", C::Chk(true))]),
    ("ADBE Motion Blur", "fx.directional", &[("1", "angle", C::N(1., 0.)), ("2", "length", C::N(1., 0.))]),
    ("ADBE Radial Blur", "fx.radial", &[("1", "amount", C::N(1., 10.)), ("2", "center", C::Pt(MID)), ("3", "type", C::Pop(TWO, 0))]),
    ("ADBE Fill", "fx.fill", &[("3", "color", C::Col([1., 0., 0.])), ("7", "opacity", C::N(100., 100.))]),
    ("ADBE Tint", "fx.tint", &[("1", "black", C::Col(B3)), ("2", "white", C::Col(W)), ("3", "amount", C::N(1., 100.))]),
    ("ADBE Tritone", "fx.tritone", &[("1", "high", C::Col(W)), ("2", "mid", C::Col([0.5, 0.4, 0.3])), ("3", "low", C::Col(B3)), ("4", "blend", C::N(1., 0.))]),
    ("ADBE Drop Shadow", "fx.shadow", &[("1", "color", C::Col(B3)), ("2", "opacity", C::N(100. / 255., 50.)), ("3", "dir", C::N(1., 135.)), ("4", "dist", C::N(1., 5.)), ("5", "soft", C::N(1., 0.)), ("6", "only", C::Chk(false))]),
    ("ADBE Glo2", "fx.glow", &[("2", "threshold", C::N(100. / 255., 60.)), ("3", "radius", C::N(1., 10.)), ("4", "intensity", C::N(1., 1.))]),
    ("ADBE Ramp", "fx.ramp", &[("1", "start", C::Pt([0.5, 0.])), ("2", "c1", C::Col(B3)), ("3", "end", C::Pt([0.5, 1.])), ("4", "c2", C::Col(W)), ("5", "shape", C::Pop(TWO, 0)), ("6", "scatter", C::N(1., 0.)), ("7", "blend", C::N(100., 0.))]),
    ("ADBE Exposure2", "fx.exposure", &[("3", "exposure", C::N(1., 0.)), ("4", "offset", C::N(1., 0.)), ("5", "gamma", C::N(1., 1.))]),
    ("ADBE Invert", "fx.invert", &[("1", "channel", C::Pop(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1], 0)), ("2", "blend", C::N(1., 0.))]),
    ("ADBE HUE SATURATION", "fx.hue", &[("6", "colorize", C::Chk(false))]),
    ("ADBE Easy Levels2", "fx.levels", &[("1", "channel", C::Pop(&[0, 1, 2, 3, 4], 0))]),
    ("ADBE CurvesCustom", "fx.curves", &[]),
    ("ADBE Brightness & Contrast 2", "fx.brightness", &[("1", "brightness", C::N(1., 0.)), ("2", "contrast", C::N(1., 0.))]),
    ("ADBE Sharpen", "fx.sharpen", &[("1", "amount", C::N(1., 0.))]),
    ("ADBE Corner Pin", "fx.corner", &[("1", "tl", C::Pt([0., 0.])), ("2", "tr", C::Pt([1., 0.])), ("3", "bl", C::Pt([0., 1.])), ("4", "br", C::Pt([1., 1.]))]),
    ("ADBE Linear Wipe", "fx.linwipe", &[("1", "done", C::N(1., 0.)), ("2", "angle", C::N(1., 90.)), ("3", "feather", C::N(1., 0.))]),
    ("ADBE Radial Wipe", "fx.radwipe", &[("1", "done", C::N(1., 0.)), ("2", "angle", C::N(1., 0.)), ("3", "center", C::Pt(MID)), ("4", "dir", C::Pop(DIRS, 0)), ("5", "feather", C::N(1., 0.))]),
    ("ADBE Offset", "fx.offset", &[("1", "shift", C::Pt(MID))]),
    ("ADBE Mosaic", "fx.mosaic", &[("1", "h", C::N(1., 10.)), ("2", "v", C::N(1., 10.))]),
    ("ADBE Echo", "fx.echo", &[("1", "time", C::N(1., -1. / 30.)), ("2", "count", C::N(1., 1.)), ("3", "start", C::N(1., 1.)), ("4", "decay", C::N(1., 1.)), ("5", "op", C::Pop(&[0, 3, 3, 4, 1, 2, 2], 0))]),
    ("ADBE Posterize Time", "fx.postime", &[("1", "fps", C::N(1., 24.))]),
];
/// Definisi satu parameter efek.
#[derive(Default)]
struct Par {
    id: String,
    kind: u32,
    label: String,
    pard: Ch,
    items: Vec<String>,
}
impl Par {
    fn fixed(&self, i: usize) -> f64 { self.pard.i32(i) as f64 / 65536. }
    fn max(&self) -> f64 { if self.kind == 10 { self.pard.f32(108) } else { self.fixed(128) } }
    /// Nilai bawaan dalam bentuk yang sama dengan nilai tersimpan.
    fn start(&self) -> Vec<f64> {
        match self.kind {
            1 | 4 | 7 => vec![self.pard.u32(56) as f64],
            2 | 3 => vec![self.fixed(56)],
            5 => (0..4).map(|i| self.pard.u8(56 + i) as f64).collect(),
            6 => vec![self.fixed(56), self.fixed(60)],
            10 => vec![self.pard.f64(56)],
            _ => vec![],
        }
    }
}
/// Efek bawaan di luar tabel dicocokkan menurut nama efek dan nama kendalinya, karena namanya di sini sama.
fn by_name(e: &Ent, vals: &Ch, size: [f64; 2], ids: &HashMap<u32, u64>, defs: &HashMap<String, Vec<Par>>, n: &mut Notes) -> Option<Group> {
    use bm_core::registry::{effects, group_spec, PKind};
    if !["ADBE ", "CC ", "CS "].iter().any(|p| e.name.starts_with(p)) { return None }
    let own = e.c.kid("fnam").map(|f| f.label()).unwrap_or_default();
    // Awalan "CC" dan dua nama yang berbeda di sini disesuaikan dulu.
    let bare = own.strip_prefix("CC ").unwrap_or(&own);
    let own = match bare { "Mr. Mercury" => "Liquid Mercury", "Mr. Smoothie" => "Color Smoothie", "Smear" if own.starts_with("CC ") => "Push Smear", _ => bare };
    let kind = if own == "Color Balance (HLS)" { "fx.hue" } else { effects().find(|s| s.label == own)?.kind };
    let (pars, spec) = (defs.get(&e.name)?, group_spec(kind)?);
    let flat = |s: &str| -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() };
    let fits = |k: u32, p: &PKind| match k {
        0 => matches!(p, PKind::Layer),
        1..=3 | 10 => matches!(p, PKind::Num(..) | PKind::Percent(..) | PKind::Angle),
        4 => matches!(p, PKind::Check),
        5 => matches!(p, PKind::Color),
        6 => matches!(p, PKind::Point | PKind::Pair(..)),
        7 => matches!(p, PKind::Choice(_)),
        _ => false,
    };
    // Nama yang sama persis lebih dulu, lalu nama yang termuat di nama lain.
    let mut pair: Vec<Option<usize>> = vec![None; pars.len()];
    for loose in [false, true] {
        for (i, p) in pars.iter().enumerate().skip(1) {
            let a = flat(&p.label);
            if pair[i].is_some() || a.is_empty() { continue }
            let free = |j: &usize| !pair.contains(&Some(*j));
            let hit: Vec<usize> = spec.props.iter().enumerate().filter(|(_, s)| fits(p.kind, &s.kind)).filter(|(_, s)| { let b = flat(s.label); if loose { a.len() > 3 && b.len() > 3 && (a.contains(&b) || b.contains(&a)) } else { a == b } }).map(|x| x.0).filter(free).collect();
            if let (Some(j), true) = (hit.first(), hit.len() == 1 || !loose) { pair[i] = Some(*j) }
        }
    }
    let mut g = new_group(kind, size);
    let mut lost = vec![];
    for (i, p) in pars.iter().enumerate().skip(1) {
        let rec = get(vals, &p.id);
        let Some(s) = pair[i].map(|j| &spec.props[j]) else {
            if rec.is_some_and(|c| flags(c) & 3 == 1) && matches!(p.kind, 1..=7 | 10) && !p.label.is_empty() { lost.push(p.label.clone()) }
            continue;
        };
        let Some(q) = g.prop_mut(s.key) else { continue };
        if p.kind == 0 {
            if let Some(id) = rec.and_then(|c| c.kid("tdpi")).and_then(|c| ids.get(&c.u32(0))) { q.value = Value::Num(*id as f64) }
            continue;
        }
        let k = match s.kind { PKind::Percent(..) if p.max() > 0. && p.max() <= 1.01 => 100., PKind::Percent(..) if (p.max() - 255.).abs() < 0.5 => 100. / 255., _ => 1. };
        let conv: Box<dyn Fn(&[f64]) -> Value> = match &s.kind {
            PKind::Color => Box::new(argb),
            PKind::Point => Box::new(move |v| Value::V2([at(v, 0) * size[0], at(v, 1) * size[1]])),
            PKind::Pair(..) => Box::new(move |v| Value::V2([(at(v, 0) - 0.5) * size[0], (at(v, 1) - 0.5) * size[1]])),
            PKind::Check => Box::new(|v| Value::Num((at(v, 0) > 0.5) as u8 as f64)),
            PKind::Choice(o) => { let (o, d) = (*o, q.value.num()); Box::new(move |v| { let w = p.items.get((at(v, 0).round() as usize).wrapping_sub(1)).map(|s| flat(s)); Value::Num(o.iter().position(|o| Some(flat(o)) == w).map_or(d, |i| i as f64)) }) }
            _ => Box::new(move |v| Value::Num(at(v, 0) * k)),
        };
        q.value = conv(&p.start());
        if let Some(r) = rec { put(q, r, &*conv, (p.kind == 6).then_some(size), n) }
    }
    if kind == "fx.transform" {
        // Skala di After Effects berupa dua kendali terpisah.
        let one = |w: &str| pars.iter().find(|p| flat(&p.label) == w).map(|p| get(vals, &p.id).and_then(|c| c.kid("cdat")).map_or(at(&p.start(), 0), |d| d.f64(0)));
        let h = one("scaleheight").or_else(|| one("scale")).unwrap_or(100.);
        let w = if one("uniformscale").unwrap_or(1.) > 0.5 { h } else { one("scalewidth").unwrap_or(h) };
        if let Some(q) = g.prop_mut("scale") { q.value = Value::V2([w, h]) }
        lost.retain(|l| !l.contains("Scale"));
    }
    n.add(if lost.is_empty() { format!("efek \"{own}\" dicocokkan menurut nama kendalinya") } else { format!("efek \"{own}\" ikut tanpa kendali {}", lost.join(", ")) });
    Some(g)
}
/// Layer Styles menjadi grup Layer Styles yang sama di ujung daftar efek.
fn styles(l: &mut Layer, c: &Ch, n: &mut Notes) {
    const W: [f64; 3] = [1., 1., 0.745];
    const ROWS: &[(&str, &str, &[Row])] = &[
        ("dropShadow", "style.shadow", &[("dropShadow/color", "color", C::Col(B3)), ("dropShadow/opacity", "opacity", C::N(1., 75.)), ("dropShadow/useGlobalAngle", "global", C::Chk(true)), ("dropShadow/localLightingAngle", "angle", C::N(1., 120.)), ("dropShadow/distance", "dist", C::N(1., 5.)), ("dropShadow/chokeMatte", "spread", C::N(1., 0.)), ("dropShadow/blur", "size", C::N(1., 5.)), ("dropShadow/noise", "noise", C::N(1., 0.)), ("dropShadow/layerConceals", "knock", C::Chk(true))]),
        ("innerShadow", "style.ishadow", &[("innerShadow/color", "color", C::Col(B3)), ("innerShadow/opacity", "opacity", C::N(1., 75.)), ("innerShadow/useGlobalAngle", "global", C::Chk(true)), ("innerShadow/localLightingAngle", "angle", C::N(1., 120.)), ("innerShadow/distance", "dist", C::N(1., 5.)), ("innerShadow/chokeMatte", "choke", C::N(1., 0.)), ("innerShadow/blur", "size", C::N(1., 5.)), ("innerShadow/noise", "noise", C::N(1., 0.))]),
        ("outerGlow", "style.glow", &[("outerGlow/opacity", "opacity", C::N(1., 75.)), ("outerGlow/noise", "noise", C::N(1., 0.)), ("outerGlow/color", "color", C::Col(W)), ("outerGlow/chokeMatte", "spread", C::N(1., 0.)), ("outerGlow/blur", "size", C::N(1., 5.)), ("outerGlow/inputRange", "range", C::N(1., 50.))]),
        ("innerGlow", "style.iglow", &[("innerGlow/opacity", "opacity", C::N(1., 75.)), ("innerGlow/noise", "noise", C::N(1., 0.)), ("innerGlow/color", "color", C::Col(W)), ("innerGlow/innerGlowSource", "source", C::Pop(&[1, 0], 0)), ("innerGlow/chokeMatte", "choke", C::N(1., 0.)), ("innerGlow/blur", "size", C::N(1., 5.)), ("innerGlow/inputRange", "range", C::N(1., 50.))]),
        ("bevelEmboss", "style.bevel", &[("bevelEmboss/bevelStyle", "style", C::Pop(&[0, 1, 2, 3, 2], 1)), ("bevelEmboss/bevelTechnique", "tech", C::Pop(&[0, 1, 2], 0)), ("bevelEmboss/strengthRatio", "depth", C::N(1., 100.)), ("bevelEmboss/bevelDirection", "dir", C::Pop(&[0, 1], 0)), ("bevelEmboss/blur", "size", C::N(1., 5.)), ("bevelEmboss/softness", "soften", C::N(1., 0.)), ("bevelEmboss/useGlobalAngle", "global", C::Chk(true)), ("bevelEmboss/localLightingAngle", "angle", C::N(1., 120.)), ("bevelEmboss/localLightingAltitude", "alt", C::N(1., 30.)),
            ("bevelEmboss/highlightColor", "hi_color", C::Col([1.; 3])), ("bevelEmboss/highlightOpacity", "hi_op", C::N(1., 75.)), ("bevelEmboss/shadowColor", "lo_color", C::Col(B3)), ("bevelEmboss/shadowOpacity", "lo_op", C::N(1., 75.))]),
        ("chromeFX", "style.satin", &[("chromeFX/color", "color", C::Col(B3)), ("chromeFX/opacity", "opacity", C::N(1., 50.)), ("chromeFX/localLightingAngle", "angle", C::N(1., 19.)), ("chromeFX/distance", "dist", C::N(1., 11.)), ("chromeFX/blur", "size", C::N(1., 14.)), ("chromeFX/invert", "invert", C::Chk(true))]),
        ("solidFill", "style.color", &[("solidFill/color", "color", C::Col([1., 0., 0.])), ("solidFill/opacity", "opacity", C::N(1., 100.))]),
        ("gradientFill", "style.gradient", &[("gradientFill/opacity", "opacity", C::N(1., 100.)), ("gradientFill/angle", "angle", C::N(1., 90.)), ("gradientFill/type", "style", C::Pop(&[0, 1, 2, 3, 4], 0)), ("gradientFill/reverse", "reverse", C::Chk(false)), ("gradientFill/align", "align", C::Chk(true)), ("gradientFill/scale", "scale", C::N(1., 100.))]),
        ("frameFX", "style.stroke", &[("frameFX/color", "color", C::Col([1., 0., 0.])), ("frameFX/size", "size", C::N(1., 3.)), ("frameFX/opacity", "opacity", C::N(1., 100.)), ("frameFX/style", "pos", C::Pop(&[0, 1, 2], 0))]),
    ];
    let all = props(c);
    let used = |k: &str| all.iter().find(|e| e.name == format!("{k}/enabled") && flags(e.c) & 3 != 2).map(|e| e.c);
    if used("patternFill").is_some() { n.add("Layer Style Pattern Overlay dilewati") }
    let mut o = new_group("fx.styles", Z);
    let opt = get(c, "ADBE Blend Options Group");
    for (name, key) in [("ADBE Global Angle2", "angle"), ("ADBE Global Altitude2", "alt")] { if let (Some(v), Some(p)) = (opt.and_then(|b| get(b, name)).and_then(|c| c.kid("cdat")), o.prop_mut(key)) { p.value = Value::Num(v.f64(0)) } }
    let adv = opt.and_then(|b| get(b, "ADBE Adv Blend Group"));
    if let (Some(v), Some(p)) = (adv.and_then(|b| get(b, "ADBE Layer Fill Opacity2")).and_then(|c| c.kid("cdat")), o.prop_mut("fill")) { let v = v.f64(0); p.value = Value::Num(if v <= 1. { v * 100. } else { v }) }
    for (k, kind, rows) in ROWS {
        let Some(s) = used(k) else { continue };
        let mut g = new_group(kind, Z);
        g.enabled = flags(s) & 1 == 1;
        fill(&mut g, s, rows, Z, n);
        if get(s, &format!("{k}/mode2")).is_some_and(|m| flags(m) & 2 == 0) { n.add("mode blend pada Layer Style memakai nilai bawaannya") }
        if *k == "gradientFill" { n.add("warna gradien pada Layer Style Gradient Overlay memakai hitam ke putih") }
        o.items.push(Node::Group(g));
    }
    if o.groups().next().is_none() { return }
    if let Some(e) = l.root.child_mut("effects") { e.items.push(Node::Group(o)) }
}
fn effect(e: &Ent, size: [f64; 2], ids: &HashMap<u32, u64>, defs: &HashMap<String, Vec<Par>>, n: &mut Notes) -> Option<Group> {
    let vals = e.c.kid("tdgp")?;
    let label = user_name(vals).unwrap_or_else(|| e.c.kid("fnam").map(|f| f.label()).unwrap_or_default());
    let par = |i: usize| format!("{}-{i:04}", e.name);
    if e.name == "ADBE Layer Control" {
        let mut g = new_group("fx.layerctl", size);
        let id = get(vals, &par(1)).and_then(|c| c.kid("tdpi")).and_then(|c| ids.get(&c.u32(0)));
        if let (Some(p), Some(id)) = (g.prop_mut("layer"), id) { p.value = Value::Num(*id as f64) }
        if !label.is_empty() { g.name = label }
        return Some(g);
    }
    let Some((_, kind, rows)) = EFFECTS.iter().find(|x| x.0 == e.name) else {
        if let Some(mut g) = by_name(e, vals, size, ids, defs, n) {
            g.enabled = flags(vals) & 1 == 1;
            if !label.is_empty() { g.name = label }
            return Some(g);
        }
        n.add(format!("efek \"{}\" belum punya padanan", if label.is_empty() { &e.name } else { &label }));
        return None;
    };
    let mut g = new_group(kind, size);
    // Nomor di tabel adalah urutan parameter; akhiran nama aslinya kadang berbeda (misalnya Fill).
    let order = defs.get(&e.name);
    let find = |k: &str| {
        let i: usize = k.parse().unwrap_or(0);
        get(vals, order.and_then(|o| o.get(i)).map_or(&par(i), |p| &p.id))
    };
    fill_from(&mut g, &find, rows, size, n);
    if let Some(d) = vals.find("aRbp") {
        let mut set = |k: &str, v: f64| if let Some(p) = g.prop_mut(k) { p.value = Value::Num(v) };
        match *kind {
            "fx.hue" if d.data.len() >= 12 => { set("hue", d.i32(0) as f64); set("sat", d.i32(4) as f64); set("light", d.i32(8) as f64) }
            "fx.levels" if d.data.len() >= 28 => for (i, (k, m)) in [("in_black", 255.), ("in_white", 255.), ("gamma", 1.), ("out_black", 255.), ("out_white", 255.)].into_iter().enumerate() { set(k, d.f32(8 + i * 4) * m) },
            "fx.curves" if d.data.len() >= 4 + 5 * 256 + 4 * 72 => for (i, k) in ["rgb", "r", "g", "b"].into_iter().enumerate() {
                let o = 4 + 5 * 256 + i * 72;
                let m = (d.i32(o + 64).clamp(0, 16)) as usize;
                let mut v: Vec<[f64; 2]> = (0..m).map(|j| [d.u16(o + j * 4) as f64 / 255., d.u16(o + j * 4 + 2) as f64 / 255.]).collect();
                v.sort_by(|a, b| a[0].total_cmp(&b[0]));
                if let (Some(p), true) = (g.prop_mut(k), m >= 2) { p.value = Value::Curve(v) }
            },
            _ => {}
        }
    }
    g.enabled = flags(vals) & 1 == 1;
    if !label.is_empty() { g.name = label }
    Some(g)
}

// ---------- Teks ----------
/// Kamus dokumen teks, mirip objek PDF.
#[derive(Debug)]
enum Cos {
    Num(f64),
    Str(String),
    Word(String),
    List(Vec<Cos>),
    Dict(Vec<(String, Cos)>),
}
impl Cos {
    /// Ambil lewat jalur seperti "1/1/0/0": nama kunci kamus atau nomor urut daftar.
    fn at(&self, path: &str) -> Option<&Cos> {
        path.split('/').try_fold(self, |c, k| match c {
            Cos::Dict(d) => d.iter().find(|x| x.0 == k).map(|x| &x.1),
            Cos::List(l) => l.get(k.parse::<usize>().ok()?),
            _ => None,
        })
    }
    fn num(&self, p: &str) -> Option<f64> {
        if let Some(Cos::Num(v)) = self.at(p) { Some(*v) } else { None }
    }
    fn yes(&self, p: &str) -> Option<bool> {
        if let Some(Cos::Word(w)) = self.at(p) { Some(w == "true") } else { None }
    }
    fn list(&self, p: &str) -> &[Cos] {
        if let Some(Cos::List(l)) = self.at(p) { l } else { &[] }
    }
}
fn cos(d: &[u8]) -> Option<Cos> {
    fn ws(d: &[u8], i: &mut usize) { while d.get(*i).is_some_and(|c| c.is_ascii_whitespace() || *c == 0) { *i += 1 } }
    fn word(d: &[u8], i: &mut usize) -> String {
        let a = *i;
        while d.get(*i).is_some_and(|c| !c.is_ascii_whitespace() && !b"<>[]()/\0".contains(c)) { *i += 1 }
        String::from_utf8_lossy(&d[a..*i]).into_owned()
    }
    fn val(d: &[u8], i: &mut usize, depth: usize) -> Option<Cos> {
        if depth > 200 { return None }
        ws(d, i);
        match d.get(*i)? {
            b'<' if d.get(*i + 1) == Some(&b'<') => { *i += 2; dict(d, i, depth, true) }
            b'[' => {
                *i += 1;
                let mut v = vec![];
                loop { ws(d, i); if *d.get(*i)? == b']' { *i += 1; return Some(Cos::List(v)) } v.push(val(d, i, depth + 1)?) }
            }
            b'(' => {
                *i += 1;
                let (mut b, mut lvl) = (vec![], 0);
                loop {
                    match *d.get(*i)? {
                        b'\\' => {
                            *i += 1;
                            let c = *d.get(*i)?;
                            match c {
                                b'n' => b.push(b'\n'), b'r' => b.push(b'\r'), b't' => b.push(b'\t'), b'b' => b.push(8), b'f' => b.push(12),
                                b'0'..=b'7' => {
                                    let mut v = 0u32;
                                    let a = *i;
                                    while *i < a + 3 && d.get(*i).is_some_and(|c| (b'0'..=b'7').contains(c)) { v = v * 8 + (d[*i] - b'0') as u32; *i += 1 }
                                    *i -= 1;
                                    b.push(v as u8);
                                }
                                c => b.push(c),
                            }
                        }
                        b'(' => { lvl += 1; b.push(b'(') }
                        b')' if lvl == 0 => { *i += 1; break }
                        b')' => { lvl -= 1; b.push(b')') }
                        c => b.push(c),
                    }
                    *i += 1;
                }
                Some(Cos::Str(if b.starts_with(&[0xfe, 0xff]) { String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { b.iter().map(|c| *c as char).collect() }))
            }
            b'/' => { *i += 1; Some(Cos::Word(word(d, i))) }
            b'>' | b']' | b')' | b'<' => None,
            _ => { let w = word(d, i); if w.is_empty() { return None } Some(w.parse().map_or(Cos::Word(w), Cos::Num)) }
        }
    }
    fn dict(d: &[u8], i: &mut usize, depth: usize, inner: bool) -> Option<Cos> {
        let mut v = vec![];
        loop {
            ws(d, i);
            match d.get(*i) {
                None if !inner => return Some(Cos::Dict(v)),
                Some(b'>') => { *i += 2; return Some(Cos::Dict(v)) }
                Some(b'/') => { *i += 1; let k = word(d, i); v.push((k, val(d, i, depth + 1)?)) }
                _ => return None,
            }
        }
    }
    let mut i = 0;
    ws(d, &mut i);
    if d.get(i..i + 2) == Some(b"<<") { return val(d, &mut i, 0) }
    dict(d, &mut i, 0, false)
}
/// Hasilnya letak awal teks di dalam kotak paragraf, bila ada.
fn text(l: &mut Layer, src: &Ch, n: &mut Notes) -> Option<[f64; 2]> {
    let Some(doc) = src.find("btdk").and_then(|b| cos(&b.data)) else { n.add("isi teks tidak terbaca"); return None };
    let g = l.root.child_mut("text")?;
    let mut set = |k: &str, v: Value| if let Some(p) = g.prop_mut(k) { p.value = v };
    let Some(run) = doc.at("1/1/0/0") else { n.add("isi teks tidak terbaca"); return None };
    if let Some(Cos::Str(s)) = run.at("0") { set("text", Value::Text(s.trim_end_matches(['\r', '\u{3}']).replace("\r\n", "\n").replace(['\r', '\u{3}'], "\n"))) }
    let runs = run.list("6/0");
    if runs.len() > 1 { n.add("gaya campuran dalam satu teks memakai gaya huruf pertama") }
    set("align", Value::Num(match run.num("5/0/0/0/0/5/0").unwrap_or(0.) as i32 { 1 | 4 => 2., 2 | 5 => 1., _ => 0. }));
    if let Some(s) = runs.first().and_then(|r| r.at("0/0/6")) {
        let size = s.num("1").unwrap_or(36.);
        set("size", Value::Num(size));
        if let Some(f) = s.num("0").and_then(|i| doc.at(&format!("0/1/0/{}/0/0/0", i as usize))) {
            if let Cos::Str(f) | Cos::Word(f) = f {
                let f = f.trim_start_matches('/');
                match bm_render::text::font_by_postscript(f) { Some(f) => set("font", Value::Text(f)), None => n.add(format!("font {f} belum terpasang")) }
            }
        }
        let col = |p: &str| { let c = s.list(p); (c.len() == 4).then(|| Value::Color([1, 2, 3].map(|i| if let Cos::Num(v) = c[i] { v } else { 0. }).into_iter().chain([1.]).collect::<Vec<_>>().try_into().unwrap())) };
        if let Some(c) = col("53/0/1") { set("fill", c) }
        if let Some(c) = col("54/0/1") { set("stroke", c) }
        set("fill_on", Value::Num(s.yes("56").unwrap_or(true) as u8 as f64));
        set("stroke_width", Value::Num(if s.yes("57") == Some(true) { s.num("63").unwrap_or(1.) } else { 0. }));
        set("tracking", Value::Num(s.num("8").unwrap_or(0.)));
        set("baseline", Value::Num(s.num("9").unwrap_or(0.)));
        set("leading", Value::Num(match (s.yes("4"), s.num("5")) { (Some(false), Some(v)) if v > 0.01 => v / size.max(0.1) * 100., _ => 120. }));
        set("case", Value::Num((s.num("12") == Some(2.)) as u8 as f64));
    }
    // Kotak paragraf: 16 titik mengelilingi persegi panjangnya.
    let num = |c: &Cos| if let Cos::Num(v) = c { *v } else { 0. };
    let q: Vec<f64> = doc.list("0/8/0/0/0/1/0").iter().map(num).collect();
    if q.len() >= 8 {
        let side = |o: usize| q.iter().skip(o).step_by(2).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
        let ((x0, x1), (y0, _)) = (side(0), side(1));
        let t = l.root.child_mut("text").unwrap();
        let (al, size) = (t.prop("align").map_or(0., |p| p.value.num()), t.prop("size").map_or(36., |p| p.value.num()));
        if let Some(p) = t.prop_mut("wrap") { p.value = Value::Num((x1 - x0).max(1.)) }
        n.add("letak baris pertama teks berkotak diperkirakan");
        return Some([match al as i32 { 0 => x0, 2 => x1, _ => (x0 + x1) / 2. }, y0 + size * 0.8]);
    }
    None
}
/// Persen animator teks bisa tersimpan sebagai pecahan; batas tertinggi kendalinya yang menentukan.
fn hundred(c: &Ch) -> f64 {
    c.kid("tduM").map(|m| m.f64(0)).filter(|m| *m > 0. && *m <= 1.).map_or(1., |_| 100.)
}
fn animators(l: &mut Layer, src: &Ch, n: &mut Notes) {
    let Some(list) = get(src, "ADBE Text Animators") else { return };
    for e in props(list).iter().filter(|e| e.name == "ADBE Text Animator") {
        let mut g = new_group("animator", Z);
        if let Some(s) = user_name(e.c) { g.name = s }
        g.enabled = flags(e.c) & 1 == 1;
        let sel: Vec<Ent> = get(e.c, "ADBE Text Selectors").map_or(vec![], props);
        if sel.iter().filter(|s| s.name != "ADBE Group End").count() > 1 { n.add("selektor teks kedua dan seterusnya dilewati") }
        if let Some(s) = sel.iter().find(|s| s.name == "ADBE Text Selector") {
            for (m, k) in [("ADBE Text Percent Start", "start"), ("ADBE Text Percent End", "end"), ("ADBE Text Percent Offset", "offset")] {
                if let (Some(c), Some(p)) = (get(s.c, m).filter(|c| flags(c) & 2 == 0), g.prop_mut(k)) { let h = hundred(c); put(p, c, &|v| Value::Num(at(v, 0) * h), None, n) }
            }
            if let Some(a) = get(s.c, "ADBE Text Range Advanced") {
                let pop = |m: &str| get(a, m).filter(|c| flags(c) & 2 == 0).and_then(|c| c.kid("cdat")).map(|d| d.f64(0));
                for (m, k, t) in [("ADBE Text Range Type2", "based", [0., 1., 2., 3., 0., 0.]), ("ADBE Text Range Shape", "shape", [0., 1., 2., 3., 4., 5.])] {
                    if let (Some(v), Some(p)) = (pop(m), g.prop_mut(k)) { p.value = Value::Num(t[(v as usize).saturating_sub(1).min(5)]) }
                }
                if let (Some(v), Some(p)) = (pop("ADBE Text Randomize Order"), g.prop_mut("random")) { p.value = Value::Num(v) }
            }
        }
        if let Some(s) = sel.iter().find(|s| s.name == "ADBE Text Expressible Selector") {
            if let (Some(c), Some(p)) = (get(s.c, "ADBE Text Expressible Amount"), g.prop_mut("amount")) {
                let x = c.label();
                p.expr = Some(if x.trim().is_empty() { "selectorValue * textIndex / textTotal".into() } else { x.replace("\r\n", "\n").replace('\r', "\n") });
                p.expr_on = true;
                n.add("ekspresi ikut, periksa hasilnya");
            }
            if let Some(v) = get(s.c, "ADBE Text Range Type2").filter(|c| flags(c) & 2 == 0).and_then(|c| c.kid("cdat")).map(|d| d.f64(0)) { if let Some(p) = g.prop_mut("based") { p.value = Value::Num([0., 1., 2., 3.][(v as usize).saturating_sub(1).min(3)]) } }
        }
        for q in get(e.c, "ADBE Text Animator Properties").map_or(vec![], props) {
            let set = |g: &mut Group, k: &str, conv: Conv, n: &mut Notes| if let Some(p) = g.prop_mut(k) { put(p, q.c, conv, None, n) };
            match q.name.as_str() {
                "ADBE Text Position 3D" => set(&mut g, "position", &|v| Value::V2([at(v, 0), at(v, 1)]), n),
                "ADBE Text Scale 3D" => {
                    let big = keys(q.c).iter().flat_map(|k| k.v.clone()).chain(q.c.kid("cdat").map(|d| d.f64(0))).fold(0f64, |a, b| a.max(b.abs()));
                    let h = if big <= 10. { 100. } else { 1. };
                    set(&mut g, "scale", &|v| Value::V2([at(v, 0) * h, at(v, 1) * h]), n)
                }
                "ADBE Text Rotation" => set(&mut g, "rotation", &|v| Value::Num(at(v, 0)), n),
                "ADBE Text Rotation X" => set(&mut g, "rotation_x", &|v| Value::Num(at(v, 0)), n),
                "ADBE Text Rotation Y" => set(&mut g, "rotation_y", &|v| Value::Num(at(v, 0)), n),
                "ADBE Text Opacity" => { let h = hundred(q.c); set(&mut g, "opacity", &|v| Value::Num(at(v, 0) * h), n) }
                "ADBE Text Tracking Amount" => set(&mut g, "tracking", &|v| Value::Num(at(v, 0)), n),
                "ADBE Text Blur" => set(&mut g, "blur", &|v| Value::Num((at(v, 0) + at(v, 1)) / 2.), n),
                "ADBE Text Fill Color" => {
                    set(&mut g, "color", &argb, n);
                    if let Some(p) = g.prop_mut("color_on") { p.value = Value::Num(1.) }
                }
                "ADBE Group End" | "ADBE Text Track Type" => {}
                x => n.add(format!("properti animator \"{}\" dilewati", x.trim_start_matches("ADBE Text "))),
            }
        }
        if let Some(a) = l.root.child_mut("animators") { a.items.push(Node::Group(g)) }
    }
}

// ---------- Proyek ----------
/// Sumber sebuah layer.
enum Src {
    Solid { size: [f64; 2], color: [f64; 3] },
    Item { id: u64, size: [f64; 2] },
}
struct Items<'a> {
    list: Vec<(u32, &'a Ch, Option<u32>)>,
    src: HashMap<u32, (String, Src)>,
    /// Nama parameter tiap efek menurut urutannya.
    defs: HashMap<String, Vec<Par>>,
}
fn collect<'a>(l: &'a Ch, up: Option<u32>, out: &mut Vec<(u32, &'a Ch, Option<u32>)>) {
    for it in l.all("Item") {
        let id = it.kid("idta").map_or(0, |d| d.u32(16));
        out.push((id, it, up));
        if let Some(s) = it.kid("Sfdr") { collect(s, Some(id), out) }
    }
}
/// Definisi parameter hanya ditulis lengkap pada satu contoh tiap efek, jadi dikumpulkan dari seluruh proyek.
fn learn(c: &Ch, defs: &mut HashMap<String, Vec<Par>>) {
    let mut name = String::new();
    for k in &c.kids {
        match k.id.as_str() {
            "tdmn" => name = ascii(&k.data),
            "sspc" => if let Some(p) = k.kid("parT") {
                let mut v: Vec<Par> = vec![];
                for q in &p.kids {
                    match (q.id.as_str(), v.last_mut()) {
                        ("tdmn", _) => v.push(Par { id: ascii(&q.data), ..Par::default() }),
                        ("pard", Some(l)) => { l.kind = q.u32(12); l.label = ascii(q.data.get(16..48.min(q.data.len())).unwrap_or(&[])); l.pard = Ch { id: String::new(), data: q.data.clone(), kids: vec![] } }
                        ("pdnm", Some(l)) => { let s = q.label(); if l.kind == 7 { l.items = s.split('|').map(str::to_string).collect() } else if l.label.is_empty() { l.label = s } }
                        _ => {}
                    }
                }
                if v.len() > 1 { defs.entry(name.clone()).or_insert(v); }
            },
            _ => {}
        }
        learn(k, defs);
    }
}
/// Cari berkas di jalur aslinya, lalu menurut nama di folder proyek.
struct Finder {
    dir: Option<PathBuf>,
    found: Option<HashMap<String, PathBuf>>,
}
impl Finder {
    fn get(&mut self, path: &str) -> Option<PathBuf> {
        let p = PathBuf::from(path);
        if p.exists() { return Some(p) }
        let dir = self.dir.clone()?;
        let m = self.found.get_or_insert_with(|| {
            let (mut m, mut todo, mut left) = (HashMap::new(), vec![(dir, 0)], 20_000);
            while let Some((d, n)) = todo.pop() {
                for f in std::fs::read_dir(d).into_iter().flatten().flatten() {
                    left -= 1;
                    if left == 0 { return m }
                    let q = f.path();
                    if q.is_dir() && n < 4 { todo.push((q.clone(), n + 1)) }
                    m.insert(f.file_name().to_string_lossy().to_lowercase(), q);
                }
            }
            m
        });
        m.get(&path.rsplit(['/', '\\']).next()?.to_lowercase()).cloned()
    }
}
fn footage(pin: &Ch, find: &mut Finder, n: &mut Notes) -> Option<(String, Footage)> {
    let s = pin.kid("sspc")?;
    let o = pin.kid("opti");
    let j: serde_json::Value = serde_json::from_slice(&pin.find("alas")?.data).ok()?;
    let full = j["fullpath"].as_str()?.to_string();
    let folder = matches!(&j["target_is_folder"], serde_json::Value::Bool(true)) || j["target_is_folder"].as_str().is_some_and(|s| s == "1" || s == "true") || j["target_is_folder"].as_u64() == Some(1);
    let first = o.map(|o| ascii(o.data.get(58..).unwrap_or(&[]))).unwrap_or_default();
    let (rate, dur) = (s.u32(56) as f64, s.ratio(38).clamp(0., 86400.));
    let name = if folder { first.clone() } else { full.rsplit(['/', '\\']).next().unwrap_or("Footage").to_string() };
    let hit = if folder { find.get(&full).filter(|d| d.is_dir()).map(|d| d.join(&first)).filter(|f| f.is_file()) } else { find.get(&full).filter(|f| f.is_file()) };
    let layer = (o.is_some_and(|o| o.data.starts_with(b"8BPS"))).then(|| o.map_or(-1, |o| o.i32(14))).filter(|i| *i >= 0).map(|i| i as u32);
    if let Some(p) = &hit {
        let f = if folder { crate::sequence(p, if rate > 0. { rate } else { 25. }) } else { crate::probe(p) };
        match f {
            Ok(mut f) => {
                if let (FootageKind::Psd { layer: l }, Some(i)) = (&mut f.kind, layer) { *l = Some(i) }
                return Some((name, f));
            }
            Err(_) => n.add(format!("{name} tidak bisa dibaca")),
        }
    } else {
        n.add(format!("berkas {name} tidak ditemukan"));
    }
    // Tetap dibuat supaya susunannya utuh dan berkasnya bisa dihubungkan lewat Replace Footage.
    let (w, h) = (s.u32(30).min(30000), s.u32(34).min(30000));
    let kind = if w == 0 { FootageKind::Audio } else if folder { FootageKind::Sequence { files: vec![format!("{full}/{first}")] } } else if dur > 0. { FootageKind::Video } else { FootageKind::Image };
    Some((name, Footage { path: if folder { format!("{full}/{first}") } else { full }, kind, w, h, fps: rate, dur, has_audio: s.f64(160) > 0., rate: 1., loops: 1, proxy: None, interp: Default::default() }))
}
fn blend(c: u8, n: &mut Notes) -> Blend {
    match c {
        0 | 2 => Blend::Normal, 3 => Blend::Dissolve, 4 | 29 => Blend::Add, 5 => Blend::Multiply, 6 => Blend::Screen, 7 => Blend::Overlay, 8 => Blend::SoftLight, 9 => Blend::HardLight, 10 => Blend::Darken, 11 => Blend::Lighten,
        12 | 26 => Blend::Difference, 13 => Blend::Hue, 14 => Blend::Saturation, 15 => Blend::Color, 16 => Blend::Luminosity, 17 => Blend::StencilAlpha, 18 => Blend::StencilLuma, 19 => Blend::SilhouetteAlpha, 20 => Blend::SilhouetteLuma,
        23 | 28 => Blend::ColorBurn, 24 | 27 => Blend::ColorDodge, 25 => Blend::Exclusion, 30 => Blend::LinearBurn, 31 => Blend::LinearLight, 32 => Blend::VividLight, 33 => Blend::PinLight, 34 => Blend::HardMix,
        _ => { n.add("sebuah mode blend memakai Normal"); Blend::Normal }
    }
}
fn markers(src: &Ch) -> Vec<Marker> {
    let Some(m) = get(src, "ADBE Marker") else { return vec![] };
    let t = m.find("tdbs").map_or(vec![], keys);
    let names: Vec<String> = m.find("mrky").into_iter().flat_map(|k| k.all("Nmrd")).map(|k| k.label()).collect();
    t.iter().enumerate().map(|(i, k)| Marker::at(k.t, names.get(i).cloned().unwrap_or_default().replace('\r', " "))).collect()
}
fn transform(l: &mut Layer, src: &Ch, size: Option<[f64; 2]>, center: [f64; 2], n: &mut Notes) {
    let used = |c: &&Ch| flags(c) & 2 == 0;
    let three = |v: &[f64]| Value::V3([at(v, 0), at(v, 1), at(v, 2)]);
    let s = size.unwrap_or([0.; 2]);
    let anchor = l.tr_mut("anchor");
    anchor.value = Value::V3([s[0] / 2., s[1] / 2., 0.]);
    if let Some(c) = get(src, "ADBE Anchor Point").filter(used) {
        let k = size.unwrap_or([1.; 2]);
        put(anchor, c, &|v| Value::V3([at(v, 0) * k[0], at(v, 1) * k[1], at(v, 2)]), size, n);
    }
    let pos = l.tr_mut("position");
    pos.value = Value::V3([center[0], center[1], 0.]);
    let parts: Vec<Option<&Ch>> = (0..3).map(|i| get(src, &format!("ADBE Position_{i}"))).collect();
    if parts[0].is_some_and(|c| used(&c)) || parts[1].is_some_and(|c| used(&c)) {
        if let Some(c) = get(src, "ADBE Position") { put(pos, c, &three, None, n); pos.keys.clear() }
        pos.separate([next_id(), next_id(), next_id()]);
        if let Some(v) = &mut pos.split { for (p, c) in v.iter_mut().zip(&parts) { if let Some(c) = c.filter(|c| used(&c)) { put(p, c, &|v| Value::Num(at(v, 0)), None, n) } } }
    } else if let Some(c) = get(src, "ADBE Position").filter(used) {
        put(pos, c, &three, None, n);
    }
    if let Some(c) = get(src, "ADBE Scale").filter(used) { put(l.tr_mut("scale"), c, &|v| Value::V3([at(v, 0) * 100., at(v, 1) * 100., at(v, 2) * 100.]), None, n) }
    for (m, k, f) in [("ADBE Rotate Z", "rotation", 1.), ("ADBE Rotate X", "rotation_x", 1.), ("ADBE Rotate Y", "rotation_y", 1.), ("ADBE Opacity", "opacity", 100.)] {
        if let Some(c) = get(src, m).filter(used) { put(l.tr_mut(k), c, &|v| Value::Num(at(v, 0) * f), None, n) }
    }
    if let Some(o) = get(src, "ADBE Orientation") {
        let v: Vec<Value> = o.kid("otky").into_iter().flat_map(|k| k.all("otda")).map(|d| Value::V3([d.f64(0), d.f64(8), d.f64(16)])).collect();
        if let (Some(a), p) = (v.first(), l.tr_mut("orientation")) {
            p.value = a.clone();
            let ks = o.kid("tdbs").map_or(vec![], keys);
            if ks.len() == v.len() && v.len() > 1 { p.keys = ks.iter().zip(v).map(|(k, v)| Key::new(k.t, v)).collect() }
        }
    }
}
fn layer(y: &Ch, comp: [f64; 2], dur: f64, its: &Items, ids: &HashMap<u32, u64>, n: &mut Notes) -> Option<Layer> {
    let h = y.kid("ldta").filter(|h| h.data.len() >= 136)?;
    let empty = Ch::default();
    let root = y.kid("tdgp").unwrap_or(&empty);
    let (b37, b38, b39) = (h.u8(37), h.u8(38), h.u8(39));
    let src = its.src.get(&h.u32(40));
    let (kind, size) = match h.u32(128) {
        1 => (LayerKind::Light, None),
        2 => (LayerKind::Camera, None),
        3 => (LayerKind::Text, None),
        4 => (LayerKind::Shape, None),
        _ if b38 & 0x80 != 0 => (LayerKind::Null, Some(match src { Some((_, Src::Solid { size, .. })) => *size, _ => [100.; 2] })),
        _ => match src {
            Some((_, Src::Solid { size, .. })) => (LayerKind::Solid, Some(*size)),
            Some((_, Src::Item { id, size })) => (LayerKind::Item(*id), Some(*size)),
            None => { n.add("layer tanpa sumber dilewati"); return None }
        },
    };
    let name = Some(y.label()).filter(|s| !s.is_empty()).or_else(|| src.map(|s| s.0.clone())).unwrap_or_else(|| match kind { LayerKind::Light => "Light", LayerKind::Camera => "Camera", LayerKind::Text => "Text", LayerKind::Shape => "Shape Layer", _ => "Layer" }.into());
    let mut l = Layer::new(&name, kind, dur, comp);
    l.id = *ids.get(&h.u32(0))?;
    let k = h.i32(8) as f64 / (h.u32(108) as f64).max(1.);
    let k = if k == 0. || !k.is_finite() { 1. } else { k };
    l.stretch = k * 100.;
    l.start = h.ratio(12);
    let (a, b) = (l.start + h.ratio(20) * k, l.start + h.ratio(28) * k);
    (l.tin, l.tout) = (a.min(b), a.max(b));
    (l.visible, l.audio, l.fx_on, l.motion_blur) = (b39 & 1 != 0, b39 & 2 != 0, b39 & 4 != 0, b39 & 8 != 0);
    (l.lock, l.shy, l.solo, l.adjustment, l.three_d) = (b39 & 32 != 0, b39 & 64 != 0, b38 & 8 != 0, b38 & 2 != 0, b38 & 4 != 0);
    l.guide = b37 & 2 != 0;
    if b39 & 0x80 != 0 && matches!(src, Some((_, Src::Item { .. }))) { l.collapse = matches!(l.kind, LayerKind::Item(_)) }
    l.blend = blend(h.u8(99), n);
    l.parent = ids.get(&h.u32(132)).copied().filter(|_| h.u32(132) != 0);
    l.markers = markers(root);
    if l.kind == LayerKind::Solid {
        if let (Some(g), Some((_, Src::Solid { size, color }))) = (l.root.child_mut("source"), src) {
            if let Some(p) = g.prop_mut("size") { p.value = Value::V2(*size) }
            if let Some(p) = g.prop_mut("color") { p.value = Value::Color([color[0], color[1], color[2], 1.]) }
        }
    }
    let tr = get(root, "ADBE Transform Group").unwrap_or(&empty);
    match l.kind {
        LayerKind::Camera | LayerKind::Light => {
            let cam = l.kind == LayerKind::Camera;
            let zoom = comp[0] * 2666.67 / 1920.;
            let z = if cam { -zoom } else { -zoom / 2. };
            // Kamera dan cahaya baru menyimpan titik pandang di Anchor Point.
            let g = l.root.child_mut(if cam { "camera" } else { "light" })?;
            if cam {
                let o = get(root, "ADBE Camera Options Group").unwrap_or(&empty);
                fill(g, o, &[("ADBE Camera Zoom", "zoom", C::N(1., 0.)), ("ADBE Camera Depth of Field", "dof", C::Chk(false)), ("ADBE Camera Focus Distance", "focus", C::N(1., 0.)), ("ADBE Camera Aperture", "aperture", C::N(1., 25.3)), ("ADBE Camera Blur Level", "blur_level", C::N(1., 100.))], comp, n);
                for k in ["zoom", "focus"] { if let Some(p) = g.prop_mut(k).filter(|p| p.keys.is_empty() && p.value.num() <= 0.) { p.value = Value::Num(zoom) } }
                if let Some(p) = g.prop_mut("two_node") { p.value = Value::Num((b38 & 0x40 != 0) as u8 as f64) }
            } else {
                let o = get(root, "ADBE Light Options Group").unwrap_or(&empty);
                fill(g, o, &[("ADBE Light Intensity", "intensity", C::N(1., 100.)), ("ADBE Light Color", "color", C::Col(W)), ("ADBE Light Cone Angle", "cone", C::N(1., 90.)), ("ADBE Light Cone Feather 2", "feather", C::N(1., 50.)), ("ADBE Casts Shadows", "shadows", C::Chk(false)), ("ADBE Light Shadow Darkness", "darkness", C::N(1., 100.)), ("ADBE Light Shadow Diffusion", "diffusion", C::N(1., 0.))], comp, n);
                if let Some(p) = g.prop_mut("type") { p.value = Value::Num(match h.u32(136) { 0 => 3., 1 => 2., 3 => 0., _ => 1. }) }
            }
            if let Some(p) = g.prop_mut("target") {
                p.value = Value::V3([comp[0] / 2., comp[1] / 2., 0.]);
                if let Some(c) = get(tr, "ADBE Anchor Point") { put(p, c, &|v| Value::V3([at(v, 0), at(v, 1), at(v, 2)]), None, n) }
            }
            let stored = get(tr, "ADBE Position").is_some();
            transform(&mut l, tr, None, [comp[0] / 2., comp[1] / 2.], n);
            let a = l.tr_mut("anchor");
            (a.value, a.expr) = (Value::V3([0.; 3]), None);
            a.keys.clear();
            if !stored { l.tr_mut("position").value = Value::V3([comp[0] / 2., comp[1] / 2., z]) }
            return Some(l);
        }
        _ => transform(&mut l, tr, size, [comp[0] / 2., comp[1] / 2.], n),
    }
    if let Some(r) = get(root, "ADBE Time Remapping").filter(|c| !keys(c).is_empty()) {
        if let Some(p) = l.root.child_mut("remap").and_then(|g| g.prop_mut("time")) { put(p, r, &|v| Value::Num(at(v, 0)), None, n); l.remap = true }
    }
    if let (Some(c), Some(p)) = (get(root, "ADBE Audio Group").and_then(|g| get(g, "ADBE Audio Levels")).filter(|c| flags(c) & 2 == 0), l.root.child_mut("audio").and_then(|g| g.prop_mut("level"))) { put(p, c, &|v| Value::Num(at(v, 0)), None, n) }
    if let Some(c) = get(root, "ADBE Root Vectors Group") { if let Some(g) = l.root.child_mut("contents") { g.items = shapes(c, 0, n) } }
    if let Some(c) = get(root, "ADBE Text Properties") {
        if let Some(d) = get(c, "ADBE Text Document") {
            if let Some(o) = text(&mut l, d, n) {
                let p = l.tr_mut("anchor");
                let m = |v: &Value| { let v = v.v3(); Value::V3([v[0] - o[0], v[1] - o[1], v[2]]) };
                p.value = m(&p.value);
                for k in &mut p.keys { k.v = m(&k.v) }
            }
        }
        animators(&mut l, c, n);
    }
    // Teks dan shape tidak punya ukuran sumber; mask-nya sudah dalam piksel.
    let ms = size.unwrap_or([1.; 2]);
    if let Some(c) = get(root, "ADBE Mask Parade") {
        let v: Vec<Node> = props(c).iter().filter(|e| e.name == "ADBE Mask Atom").map(|e| Node::Group(mask(e, ms, n))).collect();
        if let Some(g) = l.root.child_mut("masks") { g.items = v }
    }
    if let Some(c) = get(root, "ADBE Effect Parade") {
        let v: Vec<Node> = props(c).iter().filter(|e| e.name != "ADBE Group End").filter_map(|e| effect(e, size.unwrap_or(comp), ids, &its.defs, n)).map(Node::Group).collect();
        if let Some(g) = l.root.child_mut("effects") { g.items = v }
    }
    if let Some(c) = get(root, "ADBE Layer Styles") { styles(&mut l, c, n) }
    Some(l)
}

pub fn import(p: &Path) -> Result<Scene, String> {
    parse(&std::fs::read(p).map_err(|e| e.to_string())?, p.parent())
}
pub fn parse(d: &[u8], dir: Option<&Path>) -> Result<Scene, String> {
    let t = tree(d)?;
    let fold = t.kid("Fold").ok_or("Proyek After Effects ini kosong atau versinya tidak dikenal")?;
    let mut its = Items { list: vec![], src: HashMap::new(), defs: HashMap::new() };
    learn(&t, &mut its.defs);
    collect(fold, None, &mut its.list);
    let mut n = Notes::default();
    let mut find = Finder { dir: dir.map(|d| d.to_path_buf()), found: None };
    let new: HashMap<u32, u64> = its.list.iter().map(|i| (i.0, next_id())).collect();
    let mut out: Vec<(u64, String, ItemKind, Option<u64>)> = vec![];
    // Folder Solids tidak diperlukan: warna solid tersimpan di layernya.
    let mut solids: HashMap<u32, usize> = HashMap::new();
    for (id, it, up) in &its.list {
        let (kind, name, folder) = (it.kid("idta").map_or(0, |d| d.u16(0)), it.label(), up.and_then(|u| new.get(&u).copied()));
        match kind {
            1 => out.push((new[id], if name.is_empty() { "Folder".into() } else { name }, ItemKind::Folder, folder)),
            4 => if let Some(c) = it.kid("cdta") { its.src.insert(*id, (name, Src::Item { id: new[id], size: [c.u16(140).max(1) as f64, c.u16(142).max(1) as f64] })); },
            7 => {
                let Some(pin) = it.kid("Pin") else { continue };
                if let Some(o) = pin.kid("opti").filter(|o| o.data.starts_with(b"Soli")) {
                    let s = pin.kid("sspc").map_or([100.; 2], |s| [s.u32(30).clamp(1, 30000) as f64, s.u32(34).clamp(1, 30000) as f64]);
                    its.src.insert(*id, (ascii(o.data.get(26..).unwrap_or(&[])), Src::Solid { size: s, color: [o.f32(14), o.f32(18), o.f32(22)].map(|v| v.clamp(0., 1.)) }));
                    if let Some(u) = up { *solids.entry(*u).or_default() += 1 }
                } else if let Some((file, f)) = footage(pin, &mut find, &mut n) {
                    let name = if name.is_empty() { file } else { name };
                    its.src.insert(*id, (name.clone(), Src::Item { id: new[id], size: [f.w.max(1) as f64, f.h.max(1) as f64] }));
                    out.push((new[id], name, ItemKind::Footage(f), folder));
                } else {
                    n.add("sebuah footage tidak dikenali");
                }
            }
            _ => {}
        }
    }
    // Folder yang hanya berisi solid menjadi kosong di sini.
    out.retain(|o| !matches!(o.2, ItemKind::Folder) || its.list.iter().any(|(_, it, up)| up.is_some_and(|u| new[&u] == o.0) && !(it.kid("Pin").and_then(|p| p.kid("opti")).is_some_and(|o| o.data.starts_with(b"Soli")))) || !solids.keys().any(|u| new[u] == o.0));
    let mut comps: Vec<(u64, usize)> = vec![];
    let mut used: Vec<u64> = vec![];
    for (id, it, up) in &its.list {
        let Some(c) = it.kid("cdta").filter(|c| c.data.len() >= 144) else { continue };
        let scale = (c.u32(8) as f64).max(1.);
        let fps = (scale / (c.u32(4) as f64).max(1.)).clamp(1., 999.);
        let dur = c.ratio(44).clamp(1. / fps, 86400.);
        let size = [c.u16(140).max(1) as f64, c.u16(142).max(1) as f64];
        let mut k = Comp::new(size[0] as u32, size[1] as u32, fps, dur);
        k.bg = [c.u8(52), c.u8(53), c.u8(54)].map(|v| v as f64 / 255.);
        k.motion_blur = c.u8(139) & 8 != 0;
        if c.data.len() >= 176 { k.shutter = (c.u32(172) as f64).clamp(0., 720.) }
        let (w0, w1) = (c.u32(28) as f64 / scale, c.u32(36));
        k.work = (w0.min(dur), if w1 == u32::MAX { dur } else { (w1 as f64 / scale).min(dur) });
        if k.work.1 <= k.work.0 { k.work = (0., dur) }
        if c.data.len() >= 152 && c.u32(144) != c.u32(148) { n.add("rasio piksel tidak persegi diabaikan") }
        let ys: Vec<&Ch> = it.all("Layr").collect();
        let ids: HashMap<u32, u64> = ys.iter().filter_map(|y| y.kid("ldta")).map(|h| (h.u32(0), next_id())).collect();
        for (i, y) in ys.iter().enumerate() {
            let Some(mut l) = layer(y, size, dur, &its, &ids, &mut n) else { continue };
            if let LayerKind::Item(i) = &l.kind { used.push(*i) }
            if let Some(h) = y.kid("ldta") {
                let mode = match h.u8(107) { 1 => Some(MatteMode::Alpha), 2 => Some(MatteMode::AlphaInv), 3 => Some(MatteMode::Luma), 4 => Some(MatteMode::LumaInv), _ => None };
                // Sebelum versi 23 matte selalu layer tepat di atasnya.
                let m = if h.u32(160) != 0 { ids.get(&h.u32(160)) } else { i.checked_sub(1).and_then(|i| ys[i].kid("ldta")).and_then(|h| ids.get(&h.u32(0))) };
                l.matte = mode.zip(m).map(|(mode, m)| Matte { layer: *m, mode });
            }
            k.layers.push(l);
        }
        // Rujukan ke layer yang dilewati dilepas.
        let have: Vec<u64> = k.layers.iter().map(|l| l.id).collect();
        for l in &mut k.layers {
            l.parent = l.parent.filter(|p| have.contains(p));
            l.matte = l.matte.filter(|m| have.contains(&m.layer));
        }
        k.markers = it.all("SecL").find_map(|s| s.kid("tdgp")).map_or(vec![], markers);
        comps.push((new[id], k.layers.len()));
        out.push((new[id], it.label(), ItemKind::Comp(k), up.and_then(|u| new.get(&u).copied())));
    }
    // Yang dibuka lebih dulu: komposisi utama, yaitu yang tidak dipakai di komposisi lain.
    let root = comps.iter().filter(|c| !used.contains(&c.0)).chain(&comps).max_by_key(|c| (!used.contains(&c.0), c.1)).map(|c| c.0).ok_or("Proyek ini tidak memuat komposisi")?;
    let mut v: Vec<_> = n.0.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Ok(Scene { items: out, root, notes: v.into_iter().map(|(k, n)| if n > 1 { format!("{k} ({n}x)") } else { k }).collect() })
}
