//! Caption: baca SRT, VTT, atau ASS lalu ubah menjadi satu layer teks yang tetap bisa disunting.
use crate::anim::{Interp, Key};
use crate::model::*;
use crate::registry::new_group;
use crate::value::Value;

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub a: f64,
    pub b: f64,
    pub text: String,
}
fn time(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let mut t = 0.;
    for p in s.split(':') {
        t = t * 60. + p.trim().parse::<f64>().ok().filter(|v| *v >= 0.)?;
    }
    Some(t)
}
/// Buang tag HTML dan kode gaya ASS.
fn clean(s: &str) -> String {
    let (mut o, mut d) = (String::new(), 0);
    for c in s.replace("\\N", "\n").replace("\\n", "\n").replace("\\h", " ").chars() {
        match c {
            '<' | '{' => d += 1,
            '>' | '}' if d > 0 => d -= 1,
            _ if d == 0 => o.push(c),
            _ => {}
        }
    }
    o.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n")
}
pub fn parse(src: &str) -> Result<Vec<Cue>, String> {
    let src = src.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    let mut v = vec![];
    let add = |v: &mut Vec<Cue>, a: Option<f64>, b: Option<f64>, t: &str| {
        let t = clean(t);
        if let (Some(a), Some(b), false) = (a, b, t.is_empty()) {
            if b > a {
                v.push(Cue { a, b, text: t });
            }
        }
    };
    if src.contains("[Events]") {
        // Urutan kolom ASS dibaca dari baris Format.
        let mut cols: Vec<String> = vec![];
        for l in src.lines() {
            if let Some(f) = l.strip_prefix("Format:") {
                cols = f.split(',').map(|c| c.trim().to_lowercase()).collect();
            } else if let Some(d) = l.strip_prefix("Dialogue:") {
                let n = cols.len().max(1);
                let p: Vec<&str> = d.splitn(n, ',').collect();
                let g = |k: &str| cols.iter().position(|c| c == k).and_then(|i| p.get(i)).copied().unwrap_or("");
                add(&mut v, time(g("start")), time(g("end")), g("text"));
            }
        }
    } else {
        for b in src.split("\n\n") {
            let l: Vec<&str> = b.lines().collect();
            if let Some(i) = l.iter().position(|x| x.contains("-->")) {
                let (a, z) = l[i].split_once("-->").unwrap_or(("", ""));
                add(&mut v, time(a), time(z.trim().split(' ').next().unwrap_or("")), &l[i + 1..].join("\n"));
            }
        }
    }
    v.sort_by(|a, b| a.a.total_cmp(&b.a));
    // Caption bertumpuk: yang baru menggantikan yang lama.
    for i in 1..v.len() {
        if v[i - 1].b > v[i].a {
            v[i - 1].b = v[i].a;
        }
    }
    v.retain(|c| c.b - c.a > 0.01);
    if v.is_empty() { Err("Tidak ada baris subtitle yang terbaca di berkas ini".into()) } else { Ok(v) }
}

pub const STYLES: &[(&str, &str)] = &[
    ("Sorot kata", "Kata yang diucapkan berganti warna dan membesar"),
    ("Muncul per kata", "Kata muncul satu per satu mengikuti ucapan"),
    ("Kotak bersih", "Teks putih di atas kotak gelap, tanpa gerakan"),
    ("Satu kata besar", "Satu kata memenuhi layar pada satu waktu"),
];
#[derive(Clone, Debug)]
pub struct Options {
    pub style: usize,
    /// Kata per tampilan; 0 = ikuti baris subtitle.
    pub words: usize,
    pub color: [f64; 4],
    /// Posisi vertikal 0..1.
    pub y: f64,
}
impl Default for Options {
    fn default() -> Self {
        Options { style: 0, words: 4, color: [1., 0.78, 0.2, 1.], y: 0.72 }
    }
}
/// Pecah menjadi (awal, akhir, kata-kata). Waktu dibagi menurut panjang kata.
fn chunks(cues: &[Cue], n: usize) -> Vec<Vec<(f64, f64, String)>> {
    let mut out = vec![];
    for c in cues {
        let w: Vec<&str> = c.text.split_whitespace().collect();
        let len = |s: &str| s.chars().count() as f64 + 2.;
        let tot: f64 = w.iter().map(|s| len(s)).sum();
        let mut t = c.a;
        let timed: Vec<_> = w.iter().map(|s| { let a = t; t += len(s) / tot * (c.b - c.a); (a, t, s.to_string()) }).collect();
        // Potongan terakhir tidak dibiarkan satu kata sendirian.
        let k = if n == 0 { timed.len() } else { n };
        let parts = timed.len().div_ceil(k).max(1);
        let mut i = 0;
        for p in 0..parts {
            let m = (timed.len() - i).div_ceil(parts - p);
            out.push(timed[i..i + m].to_vec());
            i += m;
        }
    }
    out
}
/// Bungkus kata supaya tiap baris tidak melebihi `max` huruf.
fn wrap(w: &[(f64, f64, String)], max: usize) -> String {
    let (mut s, mut n) = (String::new(), 0);
    for (_, _, x) in w {
        let k = x.chars().count();
        if n > 0 && n + k + 1 > max {
            s.push('\n');
            n = 0;
        } else if n > 0 {
            s.push(' ');
            n += 1;
        }
        s += x;
        n += k;
    }
    s
}
pub fn layer(cues: &[Cue], c: &Comp, o: &Options) -> Layer {
    let size = [c.w as f64, c.h as f64];
    let mut l = Layer::new("Caption", LayerKind::Text, c.dur, size);
    let big = o.style == 3;
    let fs = size[0].min(size[1]) * if big { 0.17 } else { 0.074 };
    l.tr_mut("position").value = Value::V3([size[0] / 2., size[1] * if big { 0.52 } else { o.y }, 0.]);
    let hold = |t: f64, v: Value| Key { interp: Interp::Hold, ..Key::new(t, v) };
    let snap = |t: f64| (t * c.fps).round() / c.fps;
    // Lebar huruf rata-rata sekitar 0,6 ukuran font.
    let max = ((size[0] * 0.86) / (fs * 0.6)).max(6.) as usize;
    let mut text = vec![hold(0., Value::Text(String::new()))];
    let (mut st, mut en) = (vec![], vec![]);
    let ch = chunks(cues, if big { 1 } else { o.words });
    for (i, w) in ch.iter().enumerate() {
        let (a, b) = (snap(w[0].0), snap(w[w.len() - 1].1));
        text.push(hold(a, Value::Text(wrap(w, max))));
        if ch.get(i + 1).is_none_or(|n| snap(n[0].0) > b + 0.5 / c.fps) {
            text.push(hold(b, Value::Text(String::new())));
        }
        let n = w.len() as f64;
        for (k, x) in w.iter().enumerate() {
            let (p, q) = match o.style { 1 => ((k + 1) as f64, n), _ => (k as f64, (k + 1) as f64) };
            st.push(hold(snap(x.0), Value::Num(p / n * 100.)));
            en.push(hold(snap(x.0), Value::Num(q / n * 100.)));
        }
    }
    if let Some(g) = l.root.child_mut("text") {
        for (k, v) in [("size", Value::Num(fs)), ("leading", Value::Num(118.)), ("stroke_width", Value::Num(if o.style == 2 { 0. } else { fs * 0.13 })), ("box_on", Value::Num((o.style == 2) as u8 as f64)), ("box_pad", Value::Num(fs * 0.32)), ("box_round", Value::Num(fs * 0.24)), ("case", Value::Num(if big { 1. } else { 0. })), ("fill", Value::Color(if big { o.color } else { [1.; 4] }))] {
            if let Some(p) = g.prop_mut(k) {
                p.value = v;
            }
        }
        if let Some(p) = g.prop_mut("text") {
            p.keys = text;
            p.sort_keys();
        }
    }
    if o.style < 2 {
        let mut g = new_group("animator", size).with("based", Value::Num(2.));
        g = if o.style == 0 { g.with("color_on", Value::Num(1.)).with("color", Value::Color(o.color)).with("scale", Value::V2([112., 112.])) } else { g.with("opacity", Value::Num(0.)) };
        g.name = STYLES[o.style].0.into();
        for (k, v) in [("start", st), ("end", en)] {
            if let Some(p) = g.prop_mut(k) {
                p.keys = v;
                p.sort_keys();
            }
        }
        if let Some(a) = l.root.child_mut("animators") {
            a.items.push(Node::Group(g));
        }
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_srt_vtt_ass() {
        let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,500\r\n<i>Halo</i> dunia\r\n\r\n2\r\n00:00:02,000 --> 00:00:04,000\r\nBaris satu\r\nBaris dua\r\n";
        let v = parse(srt).unwrap();
        assert_eq!(v[0], Cue { a: 1., b: 2., text: "Halo dunia".into() });
        assert_eq!(v[1].text, "Baris satu\nBaris dua");
        assert_eq!(parse("WEBVTT\n\n00:01.000 --> 00:02.000 align:start\nHai").unwrap()[0].a, 1.);
        let ass = "[Events]\nFormat: Layer, Start, End, Style, Text\nDialogue: 0,0:00:01.50,0:00:03.00,Default,{\\an8}Satu, dua\\Ntiga";
        assert_eq!(parse(ass).unwrap()[0], Cue { a: 1.5, b: 3., text: "Satu, dua\ntiga".into() });
        for bad in ["", "acak", "1\n--> \nx", "00:00:05,000 --> 00:00:01,000\nx"] {
            assert!(parse(bad).is_err());
        }
    }
    #[test]
    fn layer_shows_right_word_at_right_time() {
        let c = Comp::new(1080, 1920, 30., 10.);
        let cues = [Cue { a: 1., b: 3., text: "satu dua tiga empat lima".into() }, Cue { a: 5., b: 6., text: "akhir".into() }];
        for s in 0..STYLES.len() {
            let l = layer(&cues, &c, &Options { style: s, words: 3, ..Default::default() });
            let t = l.root.child("text").unwrap().prop("text").unwrap();
            let at = |x: f64| t.at(x).text().to_string();
            assert!(at(0.5).is_empty() && at(4.).is_empty() && at(9.).is_empty(), "gaya {s}");
            assert!(at(1.1).starts_with("satu") && at(5.5) == "akhir", "gaya {s}");
        }
        let l = layer(&cues, &c, &Options { words: 3, ..Default::default() });
        let a = l.root.child("animators").unwrap().groups().next().unwrap();
        assert_eq!(a.prop("start").unwrap().at(1.05).num(), 0.);
        assert!((a.prop("start").unwrap().at(1.5).num() - 100. / 3.).abs() < 1e-6);
    }
}
