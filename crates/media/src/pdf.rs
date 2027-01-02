//! PDF dan berkas Illustrator (.ai yang disimpan dengan "Create PDF Compatible File") menjadi shape layer.
//! Isinya diterjemahkan ke SVG lebih dulu, lalu memakai jalur impor yang sama.
use crate::svg::Scene;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;
use std::rc::Rc;
use ttf_parser::{cff, GlyphId, OutlineBuilder};

type Dict = BTreeMap<String, O>;
#[derive(Clone, Debug)]
enum O { Null, Bool(bool), Num(f64), Name(String), Str(Vec<u8>), Arr(Vec<O>), Dict(Dict), Stream(Dict, Rc<Vec<u8>>), Ref(u32), Op(String) }
impl O {
    fn num(&self) -> Option<f64> { if let O::Num(v) = self { Some(*v) } else { None } }
    fn name(&self) -> &str { if let O::Name(s) = self { s } else { "" } }
    fn dict(&self) -> Option<&Dict> { match self { O::Dict(d) | O::Stream(d, _) => Some(d), _ => None } }
}
const DEEP: usize = 40;

// ---------- Pembaca token ----------
struct Lex<'a> { d: &'a [u8], i: usize }
fn space(c: u8) -> bool { matches!(c, 0 | 9 | 10 | 12 | 13 | 32) }
fn delim(c: u8) -> bool { matches!(c, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%') }
impl Lex<'_> {
    fn skip(&mut self) {
        while let Some(&c) = self.d.get(self.i) {
            if space(c) { self.i += 1 } else if c == b'%' { while self.d.get(self.i).is_some_and(|c| *c != 10 && *c != 13) { self.i += 1 } } else { break }
        }
    }
    fn next(&mut self, deep: usize) -> Option<O> {
        if deep > DEEP { return None }
        self.skip();
        let c = *self.d.get(self.i)?;
        let hex = |c: u8| (c as char).to_digit(16).map(|v| v as u8);
        match c {
            b'/' => {
                self.i += 1;
                let mut s = vec![];
                while let Some(&c) = self.d.get(self.i).filter(|c| !space(**c) && !delim(**c)) {
                    self.i += 1;
                    if c == b'#' { if let (Some(a), Some(b)) = (self.d.get(self.i).and_then(|c| hex(*c)), self.d.get(self.i + 1).and_then(|c| hex(*c))) { s.push(a * 16 + b); self.i += 2; continue } }
                    s.push(c);
                }
                Some(O::Name(String::from_utf8_lossy(&s).into_owned()))
            }
            b'(' => {
                let (mut s, mut n) = (vec![], 0);
                while let Some(&c) = self.d.get(self.i) {
                    self.i += 1;
                    match c {
                        b'(' => { if n > 0 { s.push(c) } n += 1 }
                        b')' => { n -= 1; if n == 0 { break } s.push(c) }
                        b'\\' => {
                            let Some(&e) = self.d.get(self.i) else { break };
                            self.i += 1;
                            match e {
                                b'n' => s.push(10), b'r' => s.push(13), b't' => s.push(9), b'b' => s.push(8), b'f' => s.push(12),
                                b'0'..=b'7' => { let mut v = (e - b'0') as u32; for _ in 0..2 { if let Some(c @ b'0'..=b'7') = self.d.get(self.i) { v = v * 8 + (c - b'0') as u32; self.i += 1 } else { break } } s.push(v as u8) }
                                13 => if self.d.get(self.i) == Some(&10) { self.i += 1 },
                                10 => {}
                                e => s.push(e),
                            }
                        }
                        c => s.push(c),
                    }
                }
                Some(O::Str(s))
            }
            b'<' if self.d.get(self.i + 1) == Some(&b'<') => {
                self.i += 2;
                let mut m = Dict::new();
                loop {
                    self.skip();
                    if self.d.get(self.i) == Some(&b'>') { self.i = (self.i + 2).min(self.d.len()); break }
                    let O::Name(k) = self.next(deep + 1)? else { return None };
                    let v = self.value(deep + 1)?;
                    m.insert(k, v);
                }
                Some(O::Dict(m))
            }
            b'<' => {
                self.i += 1;
                let mut v = vec![];
                while let Some(&c) = self.d.get(self.i) { self.i += 1; if c == b'>' { break } if let Some(h) = hex(c) { v.push(h) } }
                if v.len() % 2 == 1 { v.push(0) }
                Some(O::Str(v.chunks(2).map(|p| p[0] * 16 + p[1]).collect()))
            }
            b'[' => {
                self.i += 1;
                let mut v = vec![];
                loop { self.skip(); if self.d.get(self.i)? == &b']' { self.i += 1; break } v.push(self.value(deep + 1)?) }
                Some(O::Arr(v))
            }
            b'{' | b'}' | b')' | b'>' | b']' => { self.i += 1; Some(O::Op((c as char).to_string())) }
            _ => {
                let a = self.i;
                while self.d.get(self.i).is_some_and(|c| !space(*c) && !delim(*c)) { self.i += 1 }
                let s = String::from_utf8_lossy(&self.d[a..self.i]);
                Some(match &*s { "true" => O::Bool(true), "false" => O::Bool(false), "null" => O::Null, s => if c.is_ascii_digit() || matches!(c, b'+' | b'-' | b'.') { s.parse().map_or(O::Num(0.), |v: f64| O::Num(if v.is_finite() { v } else { 0. })) } else { O::Op(s.into()) } })
            }
        }
    }
    /// Nilai, termasuk rujukan `12 0 R`.
    fn value(&mut self, deep: usize) -> Option<O> {
        let v = self.next(deep)?;
        if let O::Num(n) = v {
            let at = self.i;
            if n >= 0. && n.fract() == 0. && matches!(self.next(deep), Some(O::Num(_))) && matches!(self.next(deep), Some(O::Op(s)) if s == "R") { return Some(O::Ref(n as u32)) }
            self.i = at;
        }
        Some(v)
    }
}

// ---------- Berkas ----------
struct Doc { o: BTreeMap<u32, O>, root: O }
fn find(d: &[u8], s: &[u8], from: usize) -> Option<usize> { d.get(from..)?.windows(s.len()).position(|w| w == s).map(|i| i + from) }
impl Doc {
    fn load(d: &[u8]) -> Result<Doc, String> {
        let mut doc = Doc { o: BTreeMap::new(), root: O::Null };
        let (mut i, mut packs) = (0, vec![]);
        // Seluruh berkas dipindai: tabel xref yang rusak tidak menjadi masalah.
        while let Some(k) = find(d, b"obj", i) {
            i = k + 3;
            if d[..k].ends_with(b"end") { continue }
            let mut a = k;
            let mut back = |digit: bool| { let z = a; while a > 0 && (if digit { d[a - 1].is_ascii_digit() } else { space(d[a - 1]) }) { a -= 1 } (a, z) };
            back(false); let g = back(true); back(false); let n = back(true);
            if g.0 == g.1 || n.0 == n.1 { continue }
            let Ok(id) = String::from_utf8_lossy(&d[n.0..n.1]).parse::<u32>() else { continue };
            let mut l = Lex { d, i };
            let Some(mut v) = l.value(0) else { continue };
            i = l.i;
            l.skip();
            if let (O::Dict(m), true) = (&v, d[l.i.min(d.len())..].starts_with(b"stream")) {
                let mut s = l.i + 6;
                if d.get(s) == Some(&13) { s += 1 }
                if d.get(s) == Some(&10) { s += 1 }
                let fit = m.get("Length").and_then(O::num).map(|n| s + n as usize).filter(|e| *e <= d.len() && find(&d[*e..(*e + 20).min(d.len())], b"endstream", 0).is_some());
                let e = fit.or_else(|| find(d, b"endstream", s)).unwrap_or(d.len());
                i = e;
                v = O::Stream(m.clone(), Rc::new(d[s..e].to_vec()));
            }
            if let Some(m) = v.dict() {
                if m.get("Type").is_some_and(|t| t.name() == "XRef") { if m.contains_key("Encrypt") { return Err(LOCKED.into()) } if let Some(r) = m.get("Root") { doc.root = r.clone() } }
                if m.get("Type").is_some_and(|t| t.name() == "ObjStm") { packs.push(id) }
            }
            doc.o.insert(id, v);
        }
        for p in packs {
            let Some((m, b)) = doc.o.get(&p).cloned().and_then(|s| doc.data(&s)) else { continue };
            let (n, first) = (doc.n(&m, "N").unwrap_or(0.) as usize, doc.n(&m, "First").unwrap_or(0.) as usize);
            let mut h = Lex { d: &b, i: 0 };
            for _ in 0..n.min(100_000) {
                let (Some(O::Num(id)), Some(O::Num(at))) = (h.next(0), h.next(0)) else { break };
                if let Some(v) = (Lex { d: &b, i: first + at as usize }).value(0) { doc.o.insert(id as u32, v); }
            }
        }
        let mut i = 0;
        while let Some(k) = find(d, b"trailer", i) {
            i = k + 7;
            if let Some(O::Dict(m)) = (Lex { d, i }).value(0) { if m.contains_key("Encrypt") { return Err(LOCKED.into()) } if let Some(r) = m.get("Root") { doc.root = r.clone() } }
        }
        if doc.get(&doc.root).dict().is_none() {
            doc.root = doc.o.values().find(|v| v.dict().and_then(|d| d.get("Type")).is_some_and(|t| t.name() == "Catalog")).cloned().ok_or("PDF ini rusak atau kosong")?;
        }
        Ok(doc)
    }
    fn get(&self, v: &O) -> O { let mut v = v.clone(); for _ in 0..8 { let O::Ref(i) = v else { break }; v = self.o.get(&i).cloned().unwrap_or(O::Null) } v }
    fn key(&self, d: &Dict, k: &str) -> O { d.get(k).map_or(O::Null, |v| self.get(v)) }
    fn n(&self, d: &Dict, k: &str) -> Option<f64> { self.key(d, k).num() }
    fn sub(&self, d: &Dict, k: &str) -> Dict { self.key(d, k).dict().cloned().unwrap_or_default() }
    fn nums(&self, v: &O) -> Vec<f64> { if let O::Arr(a) = self.get(v) { a.iter().filter_map(|v| self.get(v).num()).collect() } else { vec![] } }
    fn list(&self, d: &Dict, k: &str) -> Vec<f64> { d.get(k).map_or(vec![], |v| self.nums(v)) }
    /// Isi stream setelah dibuka; filter gambar dibiarkan.
    fn data(&self, s: &O) -> Option<(Dict, Vec<u8>)> {
        let O::Stream(m, raw) = self.get(s) else { return None };
        let many = |v: O| match v { O::Arr(a) => a.iter().map(|v| self.get(v)).collect(), O::Null => vec![], v => vec![v] };
        let (f, p) = (many(self.key(&m, "Filter")), many(self.key(&m, "DecodeParms")));
        let mut b = (*raw).clone();
        for (i, f) in f.iter().enumerate() {
            let q = p.get(i).and_then(|p| p.dict()).cloned().unwrap_or_default();
            const MAX: u64 = 256 << 20;
            b = match f.name() {
                "FlateDecode" | "Fl" => { use std::io::Read; let mut o = vec![]; let _ = flate2::read::ZlibDecoder::new(&b[..]).take(MAX).read_to_end(&mut o); self.predict(o, &q) }
                "LZWDecode" | "LZW" => {
                    let mut o = vec![];
                    let mut d = if self.n(&q, "EarlyChange") == Some(0.) { weezl::decode::Decoder::new(weezl::BitOrder::Msb, 8) } else { weezl::decode::Decoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8) };
                    let _ = d.into_stream(&mut o).decode_all(&b[..]).status;
                    self.predict(o, &q)
                }
                "ASCIIHexDecode" | "AHx" => if let Some(O::Str(s)) = (Lex { d: &[b"<", &b[..]].concat(), i: 0 }).next(0) { s } else { vec![] },
                "ASCII85Decode" | "A85" => a85(&b),
                _ => return None,
            };
        }
        Some((m, b))
    }
    fn predict(&self, b: Vec<u8>, q: &Dict) -> Vec<u8> {
        let g = |k: &str, d: f64| self.n(q, k).unwrap_or(d).clamp(1., 1e5) as usize;
        let p = g("Predictor", 1.);
        if p < 2 { return b }
        let px = (g("Colors", 1.) * g("BitsPerComponent", 8.)).div_ceil(8);
        let w = (g("Colors", 1.) * g("BitsPerComponent", 8.) * g("Columns", 1.)).div_ceil(8);
        let mut o: Vec<u8> = Vec::with_capacity(b.len());
        let (head, mut up) = (usize::from(p >= 10), vec![0u8; w]);
        for r in b.chunks(w + head) {
            let (t, mut r) = if head == 1 { (r[0], r[1..].to_vec()) } else { (1, r.to_vec()) };
            for i in 0..r.len() {
                let (a, u, c) = (if i >= px { r[i - px] } else { 0 }, up[i], if i >= px { up[i - px] } else { 0 });
                let e = match t {
                    1 => a, 2 => u, 3 => ((a as u16 + u as u16) / 2) as u8,
                    4 => { let p = a as i32 + u as i32 - c as i32; let (x, y, z) = ((p - a as i32).abs(), (p - u as i32).abs(), (p - c as i32).abs()); if x <= y && x <= z { a } else if y <= z { u } else { c } }
                    _ => 0,
                };
                r[i] = r[i].wrapping_add(e);
            }
            o.extend(&r);
            r.resize(w, 0);
            up = r;
        }
        o
    }
}
const LOCKED: &str = "PDF ini dikunci dengan kata sandi atau izin. Simpan ulang tanpa pengaman dulu";
fn a85(b: &[u8]) -> Vec<u8> {
    let (mut o, mut g) = (vec![], vec![]);
    for &c in b {
        match c { b'z' if g.is_empty() => o.extend([0; 4]), b'!'..=b'u' => g.push((c - b'!') as u32), b'~' => break, _ => {} }
        if g.len() == 5 { o.extend(g.iter().fold(0u32, |a, v| a.wrapping_mul(85).wrapping_add(*v)).to_be_bytes()); g.clear() }
    }
    if g.len() > 1 { let n = g.len() - 1; g.resize(5, 84); o.extend(&g.iter().fold(0u32, |a, v| a.wrapping_mul(85).wrapping_add(*v)).to_be_bytes()[..n]) }
    o
}

// ---------- Warna ----------
#[derive(Clone)]
enum Space { Gray, Rgb, Cmyk, Lab, Tint(Rc<Space>, O), Index(Rc<Space>, Rc<Vec<u8>>), Pattern }
impl Space {
    fn n(&self) -> usize { match self { Space::Gray | Space::Index(..) | Space::Pattern => 1, Space::Cmyk => 4, _ => 3 } }
}
impl Doc {
    fn space(&self, v: &O, res: &Dict, deep: usize) -> Space {
        if deep > 8 { return Space::Gray }
        match self.get(v) {
            O::Name(s) => match s.as_str() {
                "DeviceGray" | "G" | "CalGray" => Space::Gray, "DeviceRGB" | "RGB" | "CalRGB" => Space::Rgb, "DeviceCMYK" | "CMYK" => Space::Cmyk, "Pattern" => Space::Pattern,
                s => { let d = self.sub(res, "ColorSpace"); d.get(s).map_or(Space::Gray, |v| self.space(v, res, deep + 1)) }
            },
            O::Arr(a) if !a.is_empty() => match self.get(&a[0]).name() {
                "ICCBased" => { let d = a.get(1).map(|v| self.get(v)); match d.as_ref().and_then(|d| d.dict()).and_then(|d| self.n(d, "N")) { Some(1.) => Space::Gray, Some(4.) => Space::Cmyk, _ => Space::Rgb } }
                "CalGray" | "DeviceGray" => Space::Gray, "DeviceCMYK" => Space::Cmyk, "Lab" => Space::Lab, "Pattern" => Space::Pattern,
                "Separation" | "DeviceN" if a.len() > 3 => Space::Tint(Rc::new(self.space(&a[2], res, deep + 1)), self.get(&a[3])),
                "Indexed" | "I" if a.len() > 3 => Space::Index(Rc::new(self.space(&a[1], res, deep + 1)), Rc::new(match self.get(&a[3]) { O::Str(s) => s, s => self.data(&s).map_or(vec![], |d| d.1) })),
                _ => Space::Rgb,
            },
            _ => Space::Gray,
        }
    }
    fn rgb(&self, s: &Space, v: &[f64]) -> [f64; 3] {
        let g = |i: usize| v.get(i).copied().unwrap_or(0.).clamp(0., 1.);
        match s {
            Space::Gray | Space::Pattern => [g(0); 3],
            Space::Rgb => [g(0), g(1), g(2)],
            Space::Cmyk => {
                // Tinta cetak tidak sebersih rumus dasarnya: cyan condong biru, magenta condong merah.
                let (c, m, y, k) = (g(0), g(1), g(2), 1. - g(3));
                [(1. - c) * (1. - 0.07 * m), (1. - m * 0.95) * (1. - 0.36 * c * (1. - 0.3 * y)), (1. - y * 0.93) * (1. - 0.42 * m * (1. - 0.3 * c)) * (1. - 0.05 * c)].map(|v| v * k + 0.13 * (1. - k) * k)
            }
            Space::Lab => {
                let (l, a, b) = (v.first().copied().unwrap_or(0.), v.get(1).copied().unwrap_or(0.), v.get(2).copied().unwrap_or(0.));
                let y = (l + 16.) / 116.;
                let f = |t: f64| if t > 6. / 29. { t * t * t } else { (t - 4. / 29.) * 108. / 841. };
                let (x, y, z) = (0.9505 * f(y + a / 500.), f(y), 1.089 * f(y - b / 200.));
                [3.2406 * x - 1.5372 * y - 0.4986 * z, -0.9689 * x + 1.8758 * y + 0.0415 * z, 0.0557 * x - 0.204 * y + 1.057 * z].map(|v| { let v = v.clamp(0., 1.); if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 } })
            }
            Space::Tint(b, f) => self.rgb(b, &self.func(f, v, 0)),
            Space::Index(b, t) => { let n = b.n(); let i = v.first().copied().unwrap_or(0.).max(0.) as usize * n; self.rgb(b, &(0..n).map(|k| t.get(i + k).copied().unwrap_or(0) as f64 / 255.).collect::<Vec<_>>()) }
        }
    }
    fn func(&self, f: &O, x: &[f64], deep: usize) -> Vec<f64> {
        if deep > 6 { return vec![] }
        let f = self.get(f);
        if let O::Arr(a) = &f { return a.iter().flat_map(|f| self.func(f, x, deep + 1)).collect() }
        let Some(d) = f.dict() else { return x.to_vec() };
        let (dom, range) = (self.list(d, "Domain"), self.list(d, "Range"));
        let lim = |v: f64, r: &[f64], i: usize| match (r.get(i * 2), r.get(i * 2 + 1)) { (Some(a), Some(b)) if a <= b => v.clamp(*a, *b), _ => v };
        let x: Vec<f64> = x.iter().enumerate().map(|(i, v)| lim(*v, &dom, i)).collect();
        let t = x.first().copied().unwrap_or(0.);
        let o = match self.n(d, "FunctionType") {
            Some(2.) => {
                let (a, b) = (self.list(d, "C0"), self.list(d, "C1"));
                let (a, b) = (if a.is_empty() { vec![0.] } else { a }, if b.is_empty() { vec![1.] } else { b });
                let k = t.powf(self.n(d, "N").unwrap_or(1.));
                a.iter().zip(b).map(|(a, b)| a + (b - a) * k).collect()
            }
            Some(3.) => {
                let (bo, en) = (self.list(d, "Bounds"), self.list(d, "Encode"));
                let i = bo.iter().filter(|b| t >= **b).count();
                let (a, b) = (if i == 0 { dom.first().copied().unwrap_or(0.) } else { bo[i - 1] }, bo.get(i).copied().unwrap_or(dom.get(1).copied().unwrap_or(1.)));
                let (p, q) = (en.get(i * 2).copied().unwrap_or(0.), en.get(i * 2 + 1).copied().unwrap_or(1.));
                let t = if b - a > 1e-9 { p + (t - a) / (b - a) * (q - p) } else { p };
                if let O::Arr(v) = self.key(d, "Functions") { v.get(i).map_or(vec![], |f| self.func(f, &[t], deep + 1)) } else { vec![] }
            }
            Some(0.) => {
                // Tabel contoh: lurus di sumbu pertama, terdekat di sumbu lainnya.
                let Some((_, b)) = self.data(&f) else { return vec![] };
                let (size, bits, dec) = (self.list(d, "Size"), self.n(d, "BitsPerSample").unwrap_or(8.) as usize, { let v = self.list(d, "Decode"); if v.is_empty() { range.clone() } else { v } });
                let n = range.len() / 2;
                let mut at = vec![];
                for (i, v) in x.iter().enumerate() { let (a, z) = (dom.get(i * 2).copied().unwrap_or(0.), dom.get(i * 2 + 1).copied().unwrap_or(1.)); at.push((v - a) / (z - a).max(1e-9) * (size.get(i).copied().unwrap_or(1.) - 1.).max(0.)) }
                let read = |first: usize, c: usize| {
                    let (mut k, mut m) = (0usize, 1usize);
                    for (i, v) in at.iter().enumerate() { k += if i == 0 { first } else { v.round() as usize } * m; m *= size.get(i).copied().unwrap_or(1.) as usize }
                    let bit = (k * n + c) * bits;
                    let mut v = 0u64;
                    for j in 0..bits.min(32) { let p = bit + j; v = v << 1 | b.get(p / 8).map_or(0, |b| (b >> (7 - p % 8)) & 1) as u64 }
                    v as f64 / ((1u64 << bits.min(32)) - 1) as f64
                };
                let u = at.first().copied().unwrap_or(0.);
                let (i, fr) = (u.floor() as usize, u.fract());
                (0..n).map(|c| { let v = read(i, c); let v = if fr > 1e-9 { v + (read(i + 1, c) - v) * fr } else { v }; let (a, z) = (dec.get(c * 2).copied().unwrap_or(0.), dec.get(c * 2 + 1).copied().unwrap_or(1.)); a + v * (z - a) }).collect()
            }
            Some(4.) => { let Some((_, b)) = self.data(&f) else { return vec![] }; let mut l = Lex { d: &b, i: 0 }; l.next(0); let p = block(&mut l, 0); let mut s = x.clone(); post(&p, &mut s, 0); let n = range.len() / 2; if s.len() > n { s.drain(..s.len() - n); } s }
            _ => x.clone(),
        };
        o.into_iter().enumerate().map(|(i, v)| lim(if v.is_finite() { v } else { 0. }, &range, i)).collect()
    }
}
/// Fungsi kalkulator PostScript.
enum Ps { N(f64), Op(String), Block(Vec<Ps>) }
fn block(l: &mut Lex, deep: usize) -> Vec<Ps> {
    let mut v = vec![];
    while let Some(o) = l.next(0) { match o { O::Num(n) => v.push(Ps::N(n)), O::Bool(b) => v.push(Ps::N(b as u8 as f64)), O::Op(s) if s == "{" && deep < DEEP => v.push(Ps::Block(block(l, deep + 1))), O::Op(s) if s == "}" => break, O::Op(s) => v.push(Ps::Op(s)), _ => {} } }
    v
}
fn post(p: &[Ps], s: &mut Vec<f64>, deep: usize) {
    if deep > DEEP { return }
    for (i, q) in p.iter().enumerate() {
        let op = match q { Ps::N(n) => { s.push(*n); continue } Ps::Block(_) => continue, Ps::Op(o) => o.as_str() };
        let blk = |k: usize| if let Some(Ps::Block(b)) = i.checked_sub(k).and_then(|i| p.get(i)) { &b[..] } else { &[] };
        let mut pop = || s.pop().unwrap_or(0.);
        let r = match op {
            "if" => { if pop() != 0. { post(blk(1), s, deep + 1) } continue }
            "ifelse" => { let c = pop(); post(blk(if c != 0. { 2 } else { 1 }), s, deep + 1); continue }
            "pop" => { pop(); continue }
            "dup" => { let a = pop(); s.extend([a, a]); continue }
            "exch" => { let (b, a) = (pop(), pop()); s.extend([b, a]); continue }
            "copy" => { let n = pop() as usize; if n <= s.len() && n < 100 { let v = s[s.len() - n..].to_vec(); s.extend(v) } continue }
            "index" => { let n = pop() as usize; s.len().checked_sub(n + 1).map_or(0., |i| s[i]) }
            "roll" => { let (j, n) = (pop() as i64, pop() as usize); if n > 0 && n <= s.len() { let k = s.len() - n; s[k..].rotate_right(j.rem_euclid(n as i64) as usize) } continue }
            "abs" => pop().abs(), "neg" => -pop(), "ceiling" => pop().ceil(), "floor" => pop().floor(), "round" => pop().round(), "truncate" | "cvi" => pop().trunc(), "cvr" => pop(), "sqrt" => pop().max(0.).sqrt(),
            "sin" => pop().to_radians().sin(), "cos" => pop().to_radians().cos(), "ln" => pop().max(1e-12).ln(), "log" => pop().max(1e-12).log10(), "not" => (pop() == 0.) as u8 as f64,
            _ => { let (b, a) = (pop(), pop()); match op { "add" => a + b, "sub" => a - b, "mul" => a * b, "div" => if b != 0. { a / b } else { 0. }, "idiv" => if b != 0. { (a / b).trunc() } else { 0. }, "mod" => if b != 0. { a % b } else { 0. }, "exp" => a.powf(b), "atan" => a.atan2(b).to_degrees().rem_euclid(360.), "eq" => (a == b) as u8 as f64, "ne" => (a != b) as u8 as f64, "gt" => (a > b) as u8 as f64, "ge" => (a >= b) as u8 as f64, "lt" => (a < b) as u8 as f64, "le" => (a <= b) as u8 as f64, "and" => (a as i64 & b as i64) as f64, "or" => (a as i64 | b as i64) as f64, _ => 0. } }
        };
        s.push(r);
        if s.len() > 1000 { return }
    }
}

// ---------- Huruf ----------
enum Face { Ttf(Vec<u8>), Cff(Vec<u8>), Draw(Dict), None }
struct Font { face: Face, wide: bool, width: BTreeMap<u32, f64>, dw: f64, names: BTreeMap<u32, String>, gid: BTreeMap<u32, u16>, em: f64, family: String, uni: BTreeMap<u32, String>, symbolic: bool, mac: bool }
struct Pen { d: String, m: [f64; 6] }
impl Pen { fn p(&mut self, c: char, v: &[f32]) { self.d.push(c); for q in v.chunks(2) { let r = ap(&self.m, q[0] as f64, q[1] as f64); let _ = write!(self.d, "{:.3} {:.3} ", r[0], r[1]); } } }
impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) { self.p('M', &[x, y]) }
    fn line_to(&mut self, x: f32, y: f32) { self.p('L', &[x, y]) }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) { self.p('Q', &[a, b, x, y]) }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) { self.p('C', &[a, b, c, d, x, y]) }
    fn close(&mut self) { self.d.push('Z') }
}
/// Nama huruf PostScript menjadi karakter; yang tidak dikenal kosong.
fn letter(n: &str) -> Option<char> {
    let mut c = n.chars();
    if let (Some(a), None) = (c.next(), c.next()) { return Some(a) }
    if let Some(h) = n.strip_prefix("uni").filter(|h| h.len() == 4) { return u32::from_str_radix(h, 16).ok().and_then(char::from_u32) }
    const T: &[(&str, char)] = &[("space", ' '), ("exclam", '!'), ("quotedbl", '"'), ("numbersign", '#'), ("dollar", '$'), ("percent", '%'), ("ampersand", '&'), ("quotesingle", '\''), ("parenleft", '('), ("parenright", ')'), ("asterisk", '*'), ("plus", '+'), ("comma", ','), ("hyphen", '-'), ("minus", '−'), ("period", '.'), ("slash", '/'),
        ("zero", '0'), ("one", '1'), ("two", '2'), ("three", '3'), ("four", '4'), ("five", '5'), ("six", '6'), ("seven", '7'), ("eight", '8'), ("nine", '9'), ("colon", ':'), ("semicolon", ';'), ("less", '<'), ("equal", '='), ("greater", '>'), ("question", '?'), ("at", '@'), ("bracketleft", '['), ("backslash", '\\'), ("bracketright", ']'), ("underscore", '_'), ("braceleft", '{'), ("bar", '|'), ("braceright", '}'),
        ("quoteleft", '‘'), ("quoteright", '’'), ("quotedblleft", '“'), ("quotedblright", '”'), ("bullet", '•'), ("endash", '–'), ("emdash", '—'), ("ellipsis", '…'), ("copyright", '©'), ("registered", '®'), ("trademark", '™'), ("degree", '°'), ("eacute", 'é'), ("egrave", 'è'), ("aacute", 'á'), ("adieresis", 'ä'), ("odieresis", 'ö'), ("udieresis", 'ü'), ("ntilde", 'ñ'), ("fi", 'ﬁ'), ("fl", 'ﬂ'), ("Euro", '€'), ("sterling", '£'), ("multiply", '×')];
    T.iter().find(|t| t.0 == n).map(|t| t.1)
}
fn name_of(c: char) -> Option<String> {
    if c.is_ascii_alphabetic() { return Some(c.to_string()) }
    const S: &str = "space exclam quotedbl numbersign dollar percent ampersand quotesingle parenleft parenright asterisk plus comma hyphen period slash zero one two three four five six seven eight nine colon semicolon less equal greater question at bracketleft backslash bracketright underscore braceleft bar braceright quoteleft quoteright quotedblleft quotedblright bullet endash emdash ellipsis copyright registered trademark degree eacute egrave aacute adieresis odieresis udieresis ntilde fi fl Euro sterling multiply";
    S.split(' ').find(|n| letter(n) == Some(c)).map(String::from)
}
/// Huruf menurut WinAnsi.
fn win(c: u32) -> Option<char> {
    const H: [u32; 32] = [0x20ac, 0, 0x201a, 0x192, 0x201e, 0x2026, 0x2020, 0x2021, 0x2c6, 0x2030, 0x160, 0x2039, 0x152, 0, 0x17d, 0, 0, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014, 0x2dc, 0x2122, 0x161, 0x203a, 0x153, 0, 0x17e, 0x178];
    char::from_u32(if (128..160).contains(&c) { H[c as usize - 128] } else { c }).filter(|c| *c as u32 >= 32)
}
impl Doc {
    fn font(&self, d: &Dict) -> Font {
        let mut f = Font { face: Face::None, wide: false, width: BTreeMap::new(), dw: 0., names: BTreeMap::new(), gid: BTreeMap::new(), em: 1000., family: String::new(), uni: BTreeMap::new(), symbolic: false, mac: false };
        f.wide = self.key(d, "Subtype").name() == "Type0";
        let own = if f.wide { if let O::Arr(a) = self.key(d, "DescendantFonts") { a.first().and_then(|v| self.get(v).dict().cloned()).unwrap_or_default() } else { Dict::new() } } else { d.clone() };
        let desc = self.sub(&own, "FontDescriptor");
        if self.key(d, "Subtype").name() == "Type3" { f.face = Face::Draw(d.clone()) }
        f.family = self.key(d, "BaseFont").name().to_string();
        f.symbolic = self.n(&desc, "Flags").unwrap_or(0.) as u32 & 4 != 0;
        if let Some(b) = desc.get("FontFile2").and_then(|s| self.data(s)) { f.face = Face::Ttf(b.1) }
        if let Some((m, b)) = desc.get("FontFile3").and_then(|s| self.data(s)) { f.face = if self.key(&m, "Subtype").name() == "OpenType" { Face::Ttf(b) } else { Face::Cff(b) } }
        if let Face::Ttf(b) = &f.face { match ttf_parser::Face::parse(b, 0) { Ok(t) => f.em = t.units_per_em() as f64, Err(_) => f.face = Face::None } }
        if f.wide {
            f.dw = self.n(&own, "DW").unwrap_or(1000.);
            if let O::Arr(a) = self.key(&own, "W") {
                let a: Vec<O> = a.iter().map(|v| self.get(v)).collect();
                let mut i = 0;
                while i + 1 < a.len() {
                    let c = a[i].num().unwrap_or(0.) as u32;
                    if let O::Arr(w) = &a[i + 1] { for (k, w) in w.iter().enumerate() { f.width.insert(c + k as u32, self.get(w).num().unwrap_or(0.)); } i += 2 } else { let z = a[i + 1].num().unwrap_or(0.) as u32; let w = a.get(i + 2).and_then(|v| v.num()).unwrap_or(0.); for k in c..=z.min(c + 70_000) { f.width.insert(k, w); } i += 3 }
                }
            }
            if let Some((_, b)) = own.get("CIDToGIDMap").and_then(|s| self.data(s)) { f.gid = b.chunks_exact(2).enumerate().map(|(i, g)| (i as u32, u16::from_be_bytes([g[0], g[1]]))).collect() }
            if let Face::Cff(b) = &f.face { if let Some(t) = cff::Table::parse(b) { for g in 0..t.number_of_glyphs() { if let Some(c) = t.glyph_cid(GlyphId(g)) { f.gid.insert(c as u32, g); } } } }
        } else {
            let first = self.n(d, "FirstChar").unwrap_or(0.) as u32;
            f.width = self.list(d, "Widths").into_iter().enumerate().map(|(i, w)| (first + i as u32, w)).collect();
            f.dw = self.n(&desc, "MissingWidth").unwrap_or(0.);
            let e = self.key(d, "Encoding");
            let base = e.dict().map(|e| self.key(e, "BaseEncoding")).unwrap_or(e.clone());
            f.mac = base.name() == "MacRomanEncoding";
            if let Some(O::Arr(a)) = e.dict().map(|e| self.key(e, "Differences")) { let mut c = 0; for v in a { match self.get(&v) { O::Num(n) => c = n as u32, O::Name(n) => { f.names.insert(c, n); c += 1 } _ => {} } } }
            if base.name() == "WinAnsiEncoding" || matches!(e, O::Null) && matches!(f.face, Face::None) { for c in 32..256 { if let Some(n) = win(c).and_then(name_of) { f.names.entry(c).or_insert(n); } } }
        }
        if let Some((_, b)) = d.get("ToUnicode").and_then(|s| self.data(s)) {
            let mut l = Lex { d: &b, i: 0 };
            let mut v: Vec<O> = vec![];
            let num = |s: &[u8]| s.iter().fold(0u32, |a, b| a << 8 | *b as u32);
            let txt = |s: &[u8]| String::from_utf16_lossy(&s.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>());
            while let Some(o) = l.next(0) {
                let O::Op(s) = &o else { v.push(o); continue };
                if s == "endbfchar" { for q in v.chunks_exact(2) { if let [O::Str(a), O::Str(b)] = q { f.uni.insert(num(a), txt(b)); } } }
                if s == "endbfrange" { for q in v.chunks_exact(3) { if let [O::Str(a), O::Str(b), c] = q { let (a, b) = (num(a), num(b)); for i in 0..=(b.saturating_sub(a)).min(65_535) { let t = match c { O::Str(s) => { let mut s = s.clone(); let n = s.len(); if n > 1 { let w = u16::from_be_bytes([s[n - 2], s[n - 1]]).wrapping_add(i as u16).to_be_bytes(); s[n - 2..].copy_from_slice(&w) } txt(&s) } O::Arr(v) => if let Some(O::Str(s)) = v.get(i as usize) { txt(s) } else { continue }, _ => continue }; f.uni.insert(a + i, t); } } } }
                v.clear();
            }
        }
        f
    }
}
impl Font {
    fn text(&self, c: u32) -> String { self.uni.get(&c).cloned().or_else(|| self.names.get(&c).and_then(|n| letter(n)).map(String::from)).or_else(|| if self.wide { None } else { win(c).map(String::from) }).unwrap_or_default() }
    fn outline(&self, c: u32, p: &mut Pen) -> bool {
        match &self.face {
            Face::None | Face::Draw(_) => false,
            Face::Ttf(b) => {
                let Ok(f) = ttf_parser::Face::parse(b, 0) else { return false };
                let g = if self.wide { Some(GlyphId(if self.gid.is_empty() { c as u16 } else { self.gid.get(&c).copied().unwrap_or(0) })) } else {
                    let raw = |c: u32| f.tables().cmap.into_iter().flat_map(|t| t.subtables).find_map(|t| t.glyph_index(c).or_else(|| t.glyph_index(0xf000 + c)));
                    let named = self.names.get(&c).and_then(|n| letter(n).and_then(|c| f.glyph_index(c)).or_else(|| f.glyph_index_by_name(n)));
                    if self.symbolic { raw(c).or(named) } else { named.or_else(|| if self.mac { raw(c) } else { win(c).and_then(|c| f.glyph_index(c)) }).or_else(|| raw(c)) }
                };
                g.is_some_and(|g| { f.outline_glyph(g, p); true })
            }
            Face::Cff(b) => {
                let Some(f) = cff::Table::parse(b) else { return false };
                let g = if self.wide { Some(GlyphId(self.gid.get(&c).copied().unwrap_or(c as u16))) } else { self.names.get(&c).and_then(|n| f.glyph_index_by_name(n)).or_else(|| f.glyph_index(c as u8)) };
                g.is_some_and(|g| { let _ = f.outline(g, p); true })
            }
        }
    }
}

// ---------- Isi halaman ----------
fn cat(a: &[f64; 6], b: &[f64; 6]) -> [f64; 6] { [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]] }
fn ap(m: &[f64; 6], x: f64, y: f64) -> [f64; 2] { [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]] }
#[derive(Clone)]
struct Gs { m: [f64; 6], fill: (Space, String), line: (Space, String), w: f64, cap: u8, join: u8, miter: f64, dash: (Vec<f64>, f64), fa: f64, sa: f64, blend: String, clip: usize, rect: bool, font: Option<Rc<Font>>, size: f64, tc: f64, tw: f64, th: f64, tl: f64, rise: f64, tr: u8 }
struct Page<'a> { doc: &'a Doc, defs: String, parts: Vec<((String, usize, String), String)>, ids: usize, layers: Vec<(String, bool)>, hidden: Vec<String>, size: [f64; 2], base: [f64; 6], notes: Vec<String>, fonts: BTreeMap<String, Rc<Font>>, ops: usize }
fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
impl Page<'_> {
    fn note(&mut self, s: &str) { if !self.notes.iter().any(|n| n == s) { self.notes.push(s.into()) } }
    fn put(&mut self, g: &Gs, s: &str) {
        if self.layers.iter().any(|l| !l.1) { return }
        let k = (self.layers.iter().rev().map(|l| &l.0).find(|l| !l.is_empty()).cloned().unwrap_or_default(), g.clip, g.blend.clone());
        match self.parts.last_mut() { Some(p) if p.0 == k => p.1.push_str(s), _ => self.parts.push((k, s.into())) }
    }
    fn paint(&mut self, g: &Gs, d: &str, fill: u8, line: bool) {
        if d.is_empty() || fill == 0 && !line { return }
        let mut a = if fill > 0 { format!("fill=\"{}\" fill-opacity=\"{:.4}\" fill-rule=\"{}\"", g.fill.1, g.fa, if fill == 2 { "evenodd" } else { "nonzero" }) } else { "fill=\"none\"".into() };
        if line {
            let k = (g.m[0] * g.m[3] - g.m[1] * g.m[2]).abs().sqrt();
            let _ = write!(a, " stroke=\"{}\" stroke-opacity=\"{:.4}\" stroke-width=\"{:.4}\" stroke-linecap=\"{}\" stroke-linejoin=\"{}\" stroke-miterlimit=\"{}\"", g.line.1, g.sa, (g.w * k).max(0.25), ["butt", "round", "square"][g.cap.min(2) as usize], ["miter", "round", "bevel"][g.join.min(2) as usize], g.miter.max(1.));
            if g.dash.0.iter().sum::<f64>() > 0. { let _ = write!(a, " stroke-dasharray=\"{}\" stroke-dashoffset=\"{:.3}\"", g.dash.0.iter().map(|v| format!("{:.3}", v * k)).collect::<Vec<_>>().join(" "), g.dash.1 * k); }
        }
        self.put(g, &format!("<path d=\"{d}\" {a}/>\n"));
    }
    /// Gradien dari kamus Shading; hasilnya nilai cat SVG.
    fn shade(&mut self, sh: &O, m: &[f64; 6], res: &Dict) -> Option<String> {
        let sh = self.doc.get(sh);
        let d = sh.dict()?;
        let ty = self.doc.n(d, "ShadingType")?;
        let sp = self.doc.space(&self.doc.key(d, "ColorSpace"), res, 0);
        if ty != 2. && ty != 3. { self.note("gradien jala menjadi warna rata"); let (c, r) = (d.get("Function").map(|f| self.doc.func(f, &[0.5, 0.5], 0)), [0.5; 4]); let c = self.doc.rgb(&sp, c.as_deref().unwrap_or(&r)); return Some(hex(c)) }
        let c = self.doc.list(d, "Coords");
        if c.len() < if ty == 2. { 4 } else { 6 } { return None }
        let dom = { let v = self.doc.list(d, "Domain"); if v.len() == 2 { v } else { vec![0., 1.] } };
        let f = d.get("Function")?;
        // Lingkaran besar di awal berarti warnanya dibaca terbalik.
        let back = ty == 3. && c[2] > c[5];
        const N: usize = 32;
        let col: Vec<String> = (0..=N).map(|i| { let u = i as f64 / N as f64; let u = if back { 1. - u } else { u }; hex(self.doc.rgb(&sp, &self.doc.func(f, &[dom[0] + (dom[1] - dom[0]) * u], 0))) }).collect();
        let rgb = |s: &str| [1, 3, 5].map(|i| i64::from_str_radix(&s[i..i + 2], 16).unwrap_or(0));
        // Titik yang segaris dengan tetangganya dibuang supaya gradiennya mudah disunting.
        let (mut keep, mut a) = (vec![0], 0);
        for i in 1..N { let ok = (a + 1..=i).all(|k| { let (p, q, r) = (rgb(&col[a]), rgb(&col[k]), rgb(&col[i + 1])); let t = (k - a) as f64 / (i + 1 - a) as f64; (0..3).all(|c| (p[c] as f64 + (r[c] - p[c]) as f64 * t - q[c] as f64).abs() < 3.) }); if !ok { keep.push(i); a = i } }
        keep.push(N);
        let stops: String = keep.iter().map(|i| format!("<stop offset=\"{:.4}\" stop-color=\"{}\"/>", *i as f64 / N as f64, col[*i])).collect();
        self.ids += 1;
        let id = self.ids;
        let t = format!("gradientUnits=\"userSpaceOnUse\" gradientTransform=\"matrix({})\"", m.map(|v| format!("{v:.6}")).join(" "));
        let _ = if ty == 2. { writeln!(self.defs, "<linearGradient id=\"g{id}\" {t} x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\">{stops}</linearGradient>", c[0], c[1], c[2], c[3]) } else {
            let (a, z) = if back { (&c[3..6], &c[0..3]) } else { (&c[0..3], &c[3..6]) };
            writeln!(self.defs, "<radialGradient id=\"g{id}\" {t} cx=\"{}\" cy=\"{}\" r=\"{}\" fx=\"{}\" fy=\"{}\">{stops}</radialGradient>", z[0], z[1], z[2].max(1e-3), a[0], a[1])
        };
        Some(format!("url(#g{id})"))
    }
    fn font(&mut self, res: &Dict, n: &str) -> Option<Rc<Font>> {
        let all = self.doc.sub(res, "Font");
        let v = all.get(n)?;
        let key = if let O::Ref(i) = v { format!("#{i}") } else { n.to_string() };
        if let Some(f) = self.fonts.get(&key) { return Some(f.clone()) }
        let f = Rc::new(self.doc.font(self.doc.get(v).dict()?));
        self.fonts.insert(key, f.clone());
        Some(f)
    }
    fn show(&mut self, g: &Gs, tm: &mut [f64; 6], s: &[u8], res: &Dict, deep: usize) {
        let Some(f) = g.font.clone() else { return };
        let (mut d, mut plain, mut start) = (String::new(), String::new(), None);
        let codes: Vec<u32> = if f.wide { s.chunks_exact(2).map(|c| (c[0] as u32) << 8 | c[1] as u32).collect() } else { s.iter().map(|c| *c as u32).collect() };
        if let Face::Draw(d) = &f.face {
            // Huruf Type 3 adalah gambar kecil dengan perintah halaman biasa.
            let m3 = self.doc.list(d, "FontMatrix");
            let m3 = if m3.len() == 6 { [m3[0], m3[1], m3[2], m3[3], m3[4], m3[5]] } else { [0.001, 0., 0., 0.001, 0., 0.] };
            let (all, r) = (self.doc.sub(d, "CharProcs"), self.doc.sub(d, "Resources"));
            for c in codes {
                let m = cat(&m3, &cat(&cat(&[g.size * g.th, 0., 0., g.size, 0., g.rise], tm), &g.m));
                if g.tr != 3 && g.tr < 7 { if let Some((_, b)) = f.names.get(&c).and_then(|n| all.get(n)).and_then(|s| self.doc.data(s)) { self.run(&b, if r.is_empty() { res } else { &r }, Gs { m, ..g.clone() }, deep + 1) } }
                let w = f.width.get(&c).copied().unwrap_or(0.) * m3[0] * g.size + g.tc + if c == 32 { g.tw } else { 0. };
                *tm = cat(&[1., 0., 0., 1., w * g.th, 0.], tm);
            }
            return;
        }
        for c in codes {
            let m = cat(&cat(&[g.size * g.th, 0., 0., g.size, 0., g.rise], tm), &g.m);
            let mut p = Pen { d: String::new(), m: cat(&[1. / f.em, 0., 0., 1. / f.em, 0., 0.], &m) };
            if f.outline(c, &mut p) { d.push_str(&p.d) } else { start.get_or_insert(m); plain.push_str(&f.text(c)) }
            let w = f.width.get(&c).copied().unwrap_or(f.dw) / 1000. * g.size + g.tc + if c == 32 && !f.wide { g.tw } else { 0. };
            *tm = cat(&[1., 0., 0., 1., w * g.th, 0.], tm);
        }
        if g.tr >= 7 || g.tr == 3 { return }
        self.paint(g, &d, u8::from(g.tr % 4 != 1), matches!(g.tr % 4, 1 | 2));
        if let (Some(m), false) = (start, plain.trim().is_empty()) {
            self.note("sebagian font tidak disertakan di berkasnya dan diganti font komputer");
            let b = f.family.rsplit('+').next().unwrap_or("").to_lowercase();
            let fam = b.split(['-', ',']).next().unwrap_or("").to_string();
            let fam = match fam.as_str() { "helvetica" | "arialmt" | "arial" => "Arial, Helvetica, Liberation Sans, sans-serif".into(), "times" | "timesnewromanpsmt" => "Times New Roman, Liberation Serif, serif".into(), "courier" => "Courier New, Liberation Mono, monospace".into(), _ => format!("{}, sans-serif", esc(&fam)) };
            self.put(g, &format!("<text transform=\"matrix({})\" font-size=\"100\" font-family=\"{fam}\" font-weight=\"{}\" font-style=\"{}\" fill=\"{}\" fill-opacity=\"{:.4}\" xml:space=\"preserve\">{}</text>\n", [m[0] / 100., m[1] / 100., -m[2] / 100., -m[3] / 100., m[4], m[5]].map(|v| format!("{v:.7}")).join(" "), if b.contains("bold") { 700 } else { 400 }, if b.contains("italic") || b.contains("oblique") { "italic" } else { "normal" }, g.fill.1, g.fa, esc(&plain)));
        }
    }
    fn run(&mut self, code: &[u8], res: &Dict, g0: Gs, deep: usize) {
        if deep > 12 { return }
        let mut l = Lex { d: code, i: 0 };
        let (mut g, mut st, mut a): (Gs, Vec<Gs>, Vec<O>) = (g0, vec![], vec![]);
        let (mut d, mut cur, mut rects, mut clip) = (String::new(), [0f64; 2], vec![], 0u8);
        let (mut tm, mut lm) = ([1., 0., 0., 1., 0., 0.], [1., 0., 0., 1., 0., 0.]);
        let depth = self.layers.len();
        while let Some(o) = l.next(0) {
            let O::Op(op) = o else { a.push(o); if a.len() > 4096 { a.clear() } continue };
            self.ops += 1;
            if self.ops > 2_000_000 { self.note("halaman terlalu rumit, sebagian dilewati"); break }
            let v: Vec<f64> = a.iter().filter_map(|v| v.num()).collect();
            let n = |i: usize| v.get(i).copied().unwrap_or(0.);
            let nm = |i: usize| a.get(i).map_or("", |v| v.name()).to_string();
            macro_rules! pts { ($c:expr, $($i:expr),+) => {{ d.push($c); $( let p = ap(&g.m, n($i), n($i + 1)); let _ = write!(d, "{:.3} {:.3} ", p[0], p[1]); )+ }} }
            let op = op.as_str();
            match op {
                "q" => if st.len() < 512 { st.push(g.clone()) },
                "Q" => if let Some(x) = st.pop() { g = x },
                "cm" => if v.len() > 5 { g.m = cat(&[v[0], v[1], v[2], v[3], v[4], v[5]], &g.m) },
                "m" => { pts!('M', 0); cur = [n(0), n(1)]; rects.push(false) }
                "l" => { pts!('L', 0); cur = [n(0), n(1)] }
                "c" => { pts!('C', 0, 2, 4); cur = [n(4), n(5)] }
                "v" => { let p = ap(&g.m, cur[0], cur[1]); let _ = write!(d, "C{:.3} {:.3} ", p[0], p[1]); for i in [0, 2] { let p = ap(&g.m, n(i), n(i + 1)); let _ = write!(d, "{:.3} {:.3} ", p[0], p[1]); } cur = [n(2), n(3)] }
                "y" => { pts!('C', 0, 2, 2); cur = [n(2), n(3)] }
                "h" => d.push('Z'),
                "re" => {
                    let (x, y, w, h) = (n(0), n(1), n(2), n(3));
                    for (i, q) in [[x, y], [x + w, y], [x + w, y + h], [x, y + h]].iter().enumerate() { let p = ap(&g.m, q[0], q[1]); let _ = write!(d, "{}{:.3} {:.3} ", if i == 0 { 'M' } else { 'L' }, p[0], p[1]); }
                    d.push('Z');
                    let (p, q) = (ap(&g.m, x, y), ap(&g.m, x + w, y + h));
                    // Klip sebesar halaman tidak perlu menjadi mask.
                    rects.push(p[0].min(q[0]) <= 0.6 && p[1].min(q[1]) <= 0.6 && p[0].max(q[0]) >= self.size[0] - 0.6 && p[1].max(q[1]) >= self.size[1] - 0.6);
                    cur = [x, y];
                }
                "W" | "W*" => clip = if op == "W" { 1 } else { 2 },
                "S" | "s" | "f" | "F" | "f*" | "B" | "B*" | "b" | "b*" | "n" => {
                    if matches!(op, "s" | "b" | "b*") { d.push('Z') }
                    let fill = match op { "f" | "F" | "B" | "b" => 1, "f*" | "B*" | "b*" => 2, _ => 0 };
                    self.paint(&g, &d, fill, matches!(op, "S" | "s" | "B" | "B*" | "b" | "b*"));
                    if clip > 0 {
                        if !(rects.len() == 1 && rects[0]) && !d.is_empty() {
                            let flat = rects.len() == 1 && d.matches('L').count() == 3 && !d.contains('C');
                            // Kotak di dalam klip yang berbentuk hampir selalu hanya bingkai luarnya: bentuk yang dipertahankan.
                            if flat && g.clip > 0 && !g.rect { clip = 0; d.clear(); rects.clear(); a.clear(); continue }
                            g.rect = flat;
                            self.ids += 1;
                            let _ = writeln!(self.defs, "<clipPath id=\"c{}\"><path d=\"{d}\" clip-rule=\"{}\"/></clipPath>", self.ids, if clip == 2 { "evenodd" } else { "nonzero" });
                            if g.clip > 0 { self.note("clipping mask bertingkat disederhanakan ke yang paling dalam") }
                            g.clip = self.ids;
                        }
                        clip = 0;
                    }
                    d.clear();
                    rects.clear();
                }
                "w" => g.w = n(0), "J" => g.cap = n(0) as u8, "j" => g.join = n(0) as u8, "M" => g.miter = n(0),
                "d" => g.dash = (a.first().map_or(vec![], |v| self.doc.nums(v)), n(0)),
                "g" | "G" | "rg" | "RG" | "k" | "K" => {
                    let s = match op { "g" | "G" => Space::Gray, "rg" | "RG" => Space::Rgb, _ => Space::Cmyk };
                    let c = (s.clone(), hex(self.doc.rgb(&s, &v)));
                    if op.starts_with(|c: char| c.is_lowercase()) { g.fill = c } else { g.line = c }
                }
                "cs" | "CS" => { let s = a.first().map_or(Space::Gray, |v| self.doc.space(v, res, 0)); let z = match &s { Space::Cmyk => vec![0., 0., 0., 1.], Space::Tint(..) => vec![1.; 8], _ => vec![0.; 4] }; let c = (s.clone(), hex(self.doc.rgb(&s, &z))); if op == "cs" { g.fill = c } else { g.line = c } }
                "sc" | "scn" | "SC" | "SCN" => {
                    let s = if op.starts_with('s') { g.fill.0.clone() } else { g.line.0.clone() };
                    let c = if let Some(O::Name(p)) = a.last() {
                        let p = self.doc.key(&self.doc.sub(res, "Pattern"), p);
                        let q = p.dict().cloned().unwrap_or_default();
                        if self.doc.n(&q, "PatternType") == Some(2.) {
                            let m = self.doc.list(&q, "Matrix");
                            let m = if m.len() == 6 { cat(&[m[0], m[1], m[2], m[3], m[4], m[5]], &self.base) } else { self.base };
                            q.get("Shading").and_then(|s| self.shade(s, &m, res)).unwrap_or("#808080".into())
                        } else { self.note("pola isian menjadi abu-abu"); "#808080".into() }
                    } else { hex(self.doc.rgb(&s, &v)) };
                    if op.starts_with('s') { g.fill.1 = c } else { g.line.1 = c }
                }
                "sh" => { let s = self.doc.sub(res, "Shading"); let m = g.m; if let Some(c) = s.get(&nm(0)).and_then(|s| self.shade(s, &m, res)) { let old = std::mem::replace(&mut g.fill.1, c); let [w, h] = self.size; self.paint(&g, &format!("M0 0L{w} 0L{w} {h}L0 {h}Z"), 1, false); g.fill.1 = old } }
                "gs" => {
                    let e = self.doc.sub(&self.doc.sub(res, "ExtGState"), &nm(0));
                    for (k, v) in &e {
                        let v = self.doc.get(v);
                        match (k.as_str(), v.num()) {
                            ("ca", Some(v)) => g.fa = v.clamp(0., 1.), ("CA", Some(v)) => g.sa = v.clamp(0., 1.), ("LW", Some(v)) => g.w = v, ("LC", Some(v)) => g.cap = v as u8, ("LJ", Some(v)) => g.join = v as u8, ("ML", Some(v)) => g.miter = v,
                            ("BM", _) => { let b = if let O::Arr(a) = &v { a.first().map_or("", |v| v.name()).to_string() } else { v.name().to_string() }; g.blend = match b.as_str() { "Normal" | "Compatible" | "" => String::new(), "ColorDodge" => "color-dodge".into(), "ColorBurn" => "color-burn".into(), "HardLight" => "hard-light".into(), "SoftLight" => "soft-light".into(), b => b.to_lowercase() } }
                            ("SMask", _) if v.dict().is_some() => self.note("opacity mask dilewati"),
                            _ => {}
                        }
                    }
                }
                "Do" => {
                    let x = self.doc.key(&self.doc.sub(res, "XObject"), &nm(0));
                    let Some(q) = x.dict().cloned() else { a.clear(); continue };
                    if self.doc.key(&q, "Subtype").name() == "Form" {
                        if let Some((_, b)) = self.doc.data(&x) {
                            let mut h = g.clone();
                            let m = self.doc.list(&q, "Matrix");
                            if m.len() == 6 { h.m = cat(&[m[0], m[1], m[2], m[3], m[4], m[5]], &h.m) }
                            let oc = self.oc(&self.doc.key(&q, "OC"));
                            if let Some(o) = &oc { self.layers.push(o.clone()) }
                            let r = self.doc.sub(&q, "Resources");
                            self.run(&b, if r.is_empty() { res } else { &r }, h, deep + 1);
                            if oc.is_some() { self.layers.pop(); }
                        }
                    } else { self.note("gambar di dalam berkas dilewati, impor gambarnya terpisah") }
                }
                "BI" => { let mut i = l.i; while let Some(k) = find(code, b"EI", i) { i = k + 2; if space(code[k - 1]) && code.get(i).is_none_or(|c| space(*c)) { break } } l.i = i; self.note("gambar di dalam berkas dilewati, impor gambarnya terpisah") }
                "BDC" | "BMC" => {
                    let p = if nm(0) == "OC" { let p = a.get(1).cloned().unwrap_or(O::Null); let p = if let O::Name(k) = &p { self.doc.key(&self.doc.sub(res, "Properties"), k) } else { p }; self.oc(&p) } else { None };
                    self.layers.push(p.unwrap_or((String::new(), true)));
                }
                "EMC" => if self.layers.len() > depth { self.layers.pop(); },
                "BT" => { tm = [1., 0., 0., 1., 0., 0.]; lm = tm }
                "Tf" => { g.font = self.font(res, &nm(0)); g.size = n(0) }
                "Tc" => g.tc = n(0), "Tw" => g.tw = n(0), "Tz" => g.th = n(0) / 100., "TL" => g.tl = n(0), "Ts" => g.rise = n(0), "Tr" => g.tr = n(0) as u8,
                "Td" | "TD" => { if op == "TD" { g.tl = -n(1) } lm = cat(&[1., 0., 0., 1., n(0), n(1)], &lm); tm = lm }
                "Tm" => if v.len() > 5 { lm = [v[0], v[1], v[2], v[3], v[4], v[5]]; tm = lm },
                "T*" | "'" | "\"" => { if op == "\"" { g.tw = n(0); g.tc = n(1) } lm = cat(&[1., 0., 0., 1., 0., -g.tl], &lm); tm = lm; if let Some(O::Str(s)) = a.last() { self.show(&g, &mut tm, s, res, deep) } }
                "Tj" => if let Some(O::Str(s)) = a.last() { self.show(&g, &mut tm, s, res, deep) },
                "TJ" => if let Some(O::Arr(v)) = a.last() { for q in v { match q { O::Str(s) => self.show(&g, &mut tm, s, res, deep), O::Num(k) => tm = cat(&[1., 0., 0., 1., -k / 1000. * g.size * g.th, 0.], &tm), _ => {} } } },
                _ => {}
            }
            a.clear();
        }
        self.layers.truncate(depth);
    }
    /// Layer Illustrator (Optional Content): nama dan terlihat tidaknya.
    fn oc(&self, v: &O) -> Option<(String, bool)> {
        let d = v.dict()?;
        let d = if self.doc.key(d, "Type").name() == "OCMD" { let o = self.doc.key(d, "OCGs"); match &o { O::Arr(a) => self.doc.get(a.first()?).dict()?.clone(), o => o.dict()?.clone() } } else { d.clone() };
        let O::Str(s) = self.doc.key(&d, "Name") else { return None };
        let s = words(&s);
        let on = !self.hidden.contains(&s);
        Some((s, on))
    }
}
fn words(s: &[u8]) -> String { if s.starts_with(&[0xfe, 0xff]) { String::from_utf16_lossy(&s[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { s.iter().map(|c| *c as char).collect() } }
fn hex(c: [f64; 3]) -> String { let c = c.map(|v| (v.clamp(0., 1.) * 255.).round() as u8); format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]) }

/// Halaman pertama sebagai teks SVG beserta catatannya.
pub fn to_svg(d: &[u8]) -> Result<(String, Vec<String>), String> {
    if find(&d[..d.len().min(4096)], b"%PDF", 0).is_none() {
        return Err(if d.starts_with(b"%!PS") || d.starts_with(&[0xc5, 0xd0, 0xd3, 0xc6]) { "Berkas PostScript (EPS atau Illustrator lama) belum bisa dibaca. Buka di Illustrator lalu simpan dengan \"Create PDF Compatible File\", atau ekspor ke SVG" } else { "Berkas ini bukan PDF atau Illustrator yang bisa dibaca" }.into());
    }
    let doc = Doc::load(d)?;
    let root = doc.get(&doc.root).dict().cloned().unwrap_or_default();
    // Turun ke halaman pertama sambil membawa nilai yang diwariskan.
    let (mut p, mut inh) = (doc.sub(&root, "Pages"), Dict::new());
    let pages = doc.n(&p, "Count").unwrap_or(1.);
    for _ in 0..DEEP {
        for k in ["MediaBox", "CropBox", "Resources", "Rotate"] { if let Some(v) = p.get(k) { inh.insert(k.into(), v.clone()); } }
        let O::Arr(k) = doc.key(&p, "Kids") else { break };
        match k.iter().find_map(|k| doc.get(k).dict().cloned()) { Some(x) => p = x, None => break }
    }
    let mut b = doc.list(&inh, "CropBox");
    if b.len() != 4 { b = doc.list(&inh, "MediaBox") }
    if b.len() != 4 { b = vec![0., 0., 612., 792.] }
    let (x0, y0, x1, y1) = (b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3]));
    let (w, h) = ((x1 - x0).clamp(1., 50_000.), (y1 - y0).clamp(1., 50_000.));
    let rot = doc.n(&inh, "Rotate").unwrap_or(0.).rem_euclid(360.) as i32;
    let (base, size) = match rot { 90 => ([0., 1., 1., 0., -y0, -x0], [h, w]), 180 => ([-1., 0., 0., 1., x1, -y0], [w, h]), 270 => ([0., -1., -1., 0., y1, x1], [h, w]), _ => ([1., 0., 0., -1., -x0, y1], [w, h]) };
    let mut code = vec![];
    let c = p.get("Contents").map_or(O::Null, |c| doc.get(c));
    for s in if let O::Arr(a) = &c { a.clone() } else { vec![c] } { if let Some((_, b)) = doc.data(&s) { code.extend(b); code.push(b'\n') } }
    let off = doc.key(&doc.sub(&doc.sub(&root, "OCProperties"), "D"), "OFF");
    let hidden = if let O::Arr(a) = off { a.iter().filter_map(|v| if let O::Str(s) = doc.key(doc.get(v).dict()?, "Name") { Some(words(&s)) } else { None }).collect() } else { vec![] };
    let mut g = Page { doc: &doc, defs: String::new(), parts: vec![], ids: 0, layers: vec![], hidden, size, base, notes: vec![], fonts: BTreeMap::new(), ops: 0 };
    let black = (Space::Gray, "#000000".to_string());
    let gs = Gs { m: base, fill: black.clone(), line: black, w: 1., cap: 0, join: 0, miter: 10., dash: (vec![], 0.), fa: 1., sa: 1., blend: String::new(), clip: 0, rect: true, font: None, size: 1., tc: 0., tw: 0., th: 1., tl: 0., rise: 0., tr: 0 };
    g.run(&code, &doc.sub(&inh, "Resources"), gs, 0);
    if pages > 1. { g.note("hanya halaman pertama yang diimpor") }
    let mut o = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\">\n<defs>\n{}</defs>\n", size[0], size[1], g.defs);
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for ((n, c, b), s) in &g.parts {
        let mut t = String::new();
        if !n.is_empty() { let k = seen.entry(n.clone()).or_default(); *k += 1; let _ = write!(t, " id=\"{}\"", esc(&if *k > 1 { format!("{n} {k}") } else { n.clone() })); }
        if *c > 0 { let _ = write!(t, " clip-path=\"url(#c{c})\""); }
        if !b.is_empty() { let _ = write!(t, " style=\"mix-blend-mode:{b}\""); }
        if t.is_empty() { o.push_str(s) } else { let _ = write!(o, "<g{t}>\n{s}</g>\n"); }
    }
    o.push_str("</svg>");
    Ok((o, g.notes))
}
pub fn import(p: &Path) -> Result<Scene, String> {
    let d = std::fs::read(p).map_err(|e| e.to_string())?;
    let (s, notes) = to_svg(&d)?;
    let mut o = crate::svg::parse(s.as_bytes(), p.file_stem().and_then(|s| s.to_str()).unwrap_or("PDF"), None).map_err(|_| if notes.is_empty() { "Halaman ini tidak memuat bentuk atau teks yang bisa diimpor".to_string() } else { format!("Tidak ada bentuk yang bisa diimpor: {}", notes.join(", ")) })?;
    o.notes.extend(notes);
    Ok(o)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn contoh() -> Vec<u8> {
        let o = |i: u32, s: &str| format!("{i} 0 obj\n{s}\nendobj\n");
        let c = "/OC /L1 BDC 0.9 0.2 0.3 rg 20 20 100 100 re f EMC\n/OC /L2 BDC q 1 0 0 1 150 40 cm 0 0.5 0.9 RG 8 w 0 0 m 40 120 90 -40 120 80 c S Q EMC\n/OC /L3 BDC 0 g 0 0 300 200 re f EMC /CSS cs 1 scn 200 130 60 40 re f BT /F1 20 Tf 30 150 Td (Halo) Tj ET q 10 10 40 40 re W n /SH sh Q";
        let f = "{dup 0 mul exch dup 1 mul exch dup 0 mul exch 0 mul}";
        let mut s = String::from("%PDF-1.5\n");
        s += &o(1, "<</Type/Catalog/Pages 2 0 R/OCProperties<</OCGs[5 0 R 6 0 R 7 0 R]/D<</OFF[7 0 R]>>>>>>");
        s += &o(2, "<</Type/Pages/Kids[3 0 R]/Count 2/MediaBox[0 0 300 200]>>");
        s += &o(3, "<</Type/Page/Parent 2 0 R/Contents 4 0 R/Resources<</Properties<</L1 5 0 R/L2 6 0 R/L3 7 0 R>>/ColorSpace<</CSS[/Separation/Spot/DeviceCMYK 8 0 R]>>/Font<</F1<</Type/Font/Subtype/Type1/BaseFont/Helvetica/FirstChar 65/Widths[600]>>>>/Shading<</SH<</ShadingType 2/ColorSpace/DeviceRGB/Coords[0 0 50 0]/Function<</FunctionType 2/Domain[0 1]/C0[1 0 0]/C1[0 0 1]/N 1>>>>>>>>>>");
        s += &o(4, &format!("<</Length {}>>\nstream\n{c}\nendstream", c.len()));
        s += &o(5, "<</Type/OCG/Name(Latar)>>"); s += &o(6, "<</Type/OCG/Name<FEFF00470061007200690073>>>"); s += &o(7, "<</Type/OCG/Name(Sembunyi)>>");
        s += &o(8, &format!("<</FunctionType 4/Domain[0 1]/Range[0 1 0 1 0 1 0 1]/Length {}>>\nstream\n{f}\nendstream", f.len()));
        (s + "trailer<</Root 1 0 R>>\n%%EOF").into_bytes()
    }
    #[test]
    fn layer_warna_dan_gradien() {
        let (s, n) = to_svg(&contoh()).unwrap();
        assert!(s.contains("id=\"Latar\"") && s.contains("id=\"Garis\"") && !s.contains("Sembunyi"), "{s}");
        assert!(s.contains("M20.000 180.000") && s.contains("#e6334d") && s.contains("linearGradient") && s.contains("clip-path"));
        // Tinta Spot menjadi magenta penuh lewat fungsi PostScript.
        assert!(s.contains("fill=\"#ed0d94\""), "{s}");
        assert!(s.contains(">Halo</text>") && n.iter().any(|n| n.contains("halaman pertama")));
        let c = crate::svg::parse(s.as_bytes(), "x", None).unwrap();
        let ItemKind::Comp(c) = &c.items[0].2 else { panic!() };
        assert_eq!((c.w, c.h), (300, 200));
        assert!(c.layers.iter().any(|l| l.name == "Latar") && c.layers.iter().any(|l| l.masks().count() == 1));
    }
    #[test]
    fn penguraian_dan_prediktor() {
        assert_eq!(a85(b"87cURD]i,\"Ebo80~>"), b"Hello World!");
        let d = Doc { o: BTreeMap::new(), root: O::Null };
        let q: Dict = [("Predictor", 12.), ("Columns", 3.)].map(|(k, v)| (k.to_string(), O::Num(v))).into_iter().collect();
        assert_eq!(d.predict(vec![2, 1, 2, 3, 2, 1, 1, 1], &q), [1, 2, 3, 2, 3, 4]);
        assert!(to_svg(b"%!PS-Adobe-3.0").unwrap_err().contains("PostScript"));
        assert!(to_svg(b"%PDF-1.4 trailer<</Encrypt 1 0 R>>").unwrap_err().contains("dikunci"));
    }
    #[test]
    fn berkas_rusak_tidak_membuat_panik() {
        let a = contoh();
        let mut r = 7u64;
        let mut n = || { r = r.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (r >> 33) as usize };
        for _ in 0..1500 {
            let mut d = a.clone();
            for _ in 0..1 + n() % 12 { let i = n() % d.len(); match n() % 4 { 0 => d[i] = n() as u8, 1 => { d.remove(i); } 2 => d.truncate(i.max(50)), _ => { let k = (i + n() % 60).min(d.len()); let c = d[i..k].to_vec(); d.splice(i..i, c); } } }
            let _ = to_svg(&d);
        }
    }
    use bm_core::ItemKind;
}
