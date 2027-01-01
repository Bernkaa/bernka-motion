//! Gaya berbeda per huruf dalam satu teks. Disimpan sebagai JSON di properti `runs`: rentang huruf dan nilai yang ditimpa.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Style {
    #[serde(skip_serializing_if = "Option::is_none")] pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] pub size: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub fill: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")] pub fill_on: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")] pub stroke: Option<[f64; 4]>,
    #[serde(skip_serializing_if = "Option::is_none")] pub stroke_width: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub tracking: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub baseline: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub hscale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub vscale: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] pub bold: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")] pub italic: Option<bool>,
    /// 0 normal, 1 superscript, 2 subscript.
    #[serde(skip_serializing_if = "Option::is_none")] pub script: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")] pub wght: Option<f64>,
}
impl Style {
    /// Nilai di `o` menimpa nilai di sini.
    pub fn over(&mut self, o: &Style) {
        macro_rules! f { ($($k:ident)*) => { $(if o.$k.is_some() { self.$k = o.$k.clone() })* } }
        f!(font size fill fill_on stroke stroke_width tracking baseline hscale vscale bold italic script wght);
    }
}
/// Huruf ke-`a` sampai sebelum `z`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub a: usize,
    pub z: usize,
    #[serde(flatten)]
    pub s: Style,
}
pub fn parse(s: &str) -> Vec<Run> {
    if s.is_empty() { return vec![] }
    serde_json::from_str(s).unwrap_or_default()
}
pub fn write(v: &[Run]) -> String {
    if v.is_empty() { String::new() } else { serde_json::to_string(v).unwrap_or_default() }
}
/// Gaya di huruf `i`.
pub fn at(v: &[Run], i: usize) -> Style {
    let mut s = Style::default();
    for r in v.iter().filter(|r| r.a <= i && i < r.z) { s.over(&r.s) }
    s
}
/// Terapkan `st` pada huruf `a..z`; rentang yang sama dan bersebelahan disatukan.
pub fn apply(v: &mut Vec<Run>, a: usize, z: usize, st: &Style) {
    if a >= z { return }
    let mut cut: Vec<usize> = v.iter().flat_map(|r| [r.a, r.z]).chain([a, z]).collect();
    cut.sort_unstable();
    cut.dedup();
    let mut out: Vec<Run> = vec![];
    for w in cut.windows(2) {
        let mut s = at(v, w[0]);
        if w[0] >= a && w[1] <= z { s.over(st) }
        if s == Style::default() { continue }
        match out.last_mut() { Some(r) if r.z == w[0] && r.s == s => r.z = w[1], _ => out.push(Run { a: w[0], z: w[1], s }) }
    }
    *v = out;
}
/// Buang semua gaya khusus di `a..z`.
pub fn clear(v: &mut Vec<Run>, a: usize, z: usize) {
    *v = v.iter().flat_map(|r| [Run { z: r.z.min(a), ..r.clone() }, Run { a: r.a.max(z), ..r.clone() }]).filter(|r| r.a < r.z).collect();
}
/// Sesuaikan rentang saat teksnya diketik ulang dari `old` ke `new`.
pub fn retype(v: &mut Vec<Run>, old: &str, new: &str) {
    if v.is_empty() || old == new { return }
    let (o, n): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let head = o.iter().zip(&n).take_while(|(a, b)| a == b).count();
    let tail = o[head..].iter().rev().zip(n[head..].iter().rev()).take_while(|(a, b)| a == b).count();
    let (gone, add) = (o.len() - head - tail, n.len() - head - tail);
    for r in v.iter_mut() {
        // Ketikan di ujung sebuah rentang ikut gaya huruf sebelumnya.
        let f = |i: usize, end: bool| if i < head || i == head && !end { if i == head && !end && gone == 0 && head > 0 { i + add } else { i } } else if i >= head + gone { i + add - gone } else if end { head + add } else { head };
        (r.a, r.z) = (f(r.a, false), f(r.z, true));
    }
    v.retain(|r| r.a < r.z);
}
#[cfg(test)]
mod tests {
    use super::*;
    fn red() -> Style { Style { fill: Some([1., 0., 0., 1.]), ..Default::default() } }
    #[test]
    fn rentang_dipotong_dan_disatukan() {
        let mut v = vec![];
        apply(&mut v, 2, 6, &red());
        apply(&mut v, 4, 8, &Style { size: Some(50.), ..Default::default() });
        assert_eq!(v.iter().map(|r| (r.a, r.z)).collect::<Vec<_>>(), [(2, 4), (4, 6), (6, 8)]);
        assert_eq!((at(&v, 5).size, at(&v, 5).fill, at(&v, 7).fill), (Some(50.), red().fill, None));
        apply(&mut v, 6, 8, &red());
        assert_eq!(v.len(), 2);
        assert_eq!(parse(&write(&v)), v);
        clear(&mut v, 3, 5);
        assert_eq!(v.iter().map(|r| (r.a, r.z)).collect::<Vec<_>>(), [(2, 3), (5, 8)]);
    }
    #[test]
    fn mengetik_menggeser_gaya() {
        let run = |a, z| vec![Run { a, z, s: red() }];
        let go = |mut v: Vec<Run>, o: &str, n: &str| { retype(&mut v, o, n); v.first().map(|r| (r.a, r.z)) };
        assert_eq!(go(run(4, 7), "abc def", "xabc def"), Some((5, 8)));
        assert_eq!(go(run(4, 7), "abc def", "abc deZf"), Some((4, 8)));
        assert_eq!(go(run(4, 7), "abc def", "abc defg"), Some((4, 8)));
        assert_eq!(go(run(4, 7), "abc def", "abc "), None);
        assert_eq!(go(run(0, 3), "abc def", "abc deg"), Some((0, 3)));
    }
}
