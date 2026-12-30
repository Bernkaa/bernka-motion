//! Pixel Formula: bahasa kecil per piksel. Dihitung per lajur 64 piksel supaya cukup cepat di CPU.
//! Setiap baris berbentuk `nama = rumus`; hasil akhirnya dibaca dari `r`, `g`, `b`, dan `a`.
use crate::buf::{Buf, Px};
use crate::fx::Ctx;
use bm_core::eval::Params;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const L: usize = 64;
const OPS: usize = 4000;
type Lane = [f32; L];
/// Nilai yang tersedia tanpa ditulis lebih dulu.
pub const INPUTS: &[(&str, &str)] = &[
    ("x y", "letak piksel"), ("u v", "letak 0 sampai 1"), ("w h", "ukuran layer"), ("t", "waktu, detik"), ("r g b a", "warna piksel"),
    ("s1 .. s6", "Slider 1 sampai 6"), ("px py", "Point"), ("c1r c1g c1b", "Color 1"), ("c2r c2g c2b", "Color 2"), ("pi", "3,14159"),
];
pub const FUNCTIONS: &str = "sin cos tan atan2 sqrt pow exp log abs sign floor ceil round fract mod min max clamp mix step smoothstep len noise rand red green blue alpha";
const IN: &[&str] = &["x", "y", "u", "v", "w", "h", "t", "r", "g", "b", "a", "s1", "s2", "s3", "s4", "s5", "s6", "px", "py", "c1r", "c1g", "c1b", "c2r", "c2g", "c2b"];
/// Nama fungsi dan banyaknya masukan.
const FNS: &[(&str, usize)] = &[
    ("sin", 1), ("cos", 1), ("tan", 1), ("sqrt", 1), ("exp", 1), ("log", 1), ("abs", 1), ("sign", 1), ("floor", 1), ("ceil", 1), ("round", 1), ("fract", 1),
    ("atan2", 2), ("pow", 2), ("mod", 2), ("min", 2), ("max", 2), ("step", 2), ("len", 2), ("rand", 2), ("red", 2), ("green", 2), ("blue", 2), ("alpha", 2),
    ("clamp", 3), ("mix", 3), ("smoothstep", 3), ("noise", 3),
];
#[derive(Clone, Copy, Debug)]
enum Op {
    Num(f32),
    In(usize),
    Bin(u8, usize, usize),
    Neg(usize),
    Not(usize),
    /// Fungsi ke-n dari `FNS`.
    Fun(usize, [usize; 3]),
    Pick(usize, usize, usize),
}
pub struct Prog {
    ops: Vec<Op>,
    out: [usize; 4],
}
struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    ops: Vec<Op>,
    vars: HashMap<String, usize>,
    deep: usize,
    /// Kurung yang masih terbuka; di dalamnya baris baru diabaikan.
    open: usize,
}
type R<T> = Result<T, String>;
impl Parser<'_> {
    fn line(&self) -> usize { self.s[..self.i.min(self.s.len())].iter().filter(|c| **c == b'\n').count() + 1 }
    fn fail<T>(&self, m: impl std::fmt::Display) -> R<T> { Err(format!("Baris {}: {m}", self.line())) }
    /// Lewati spasi dan komentar; `lines` juga melewati akhir baris.
    fn skip(&mut self, lines: bool) {
        while let Some(c) = self.s.get(self.i) {
            if *c == b' ' || *c == b'\t' || *c == b'\r' || lines && (*c == b'\n' || *c == b';') { self.i += 1 }
            else if self.s[self.i..].starts_with(b"//") { while self.s.get(self.i).is_some_and(|c| *c != b'\n') { self.i += 1 } }
            else { break }
        }
    }
    fn eat(&mut self, t: &str) -> bool {
        self.skip(self.open > 0);
        let ok = self.s[self.i.min(self.s.len())..].starts_with(t.as_bytes());
        if ok { self.i += t.len() }
        ok
    }
    fn word(&mut self) -> Option<String> {
        self.skip(self.open > 0);
        let a = self.i;
        if !self.s.get(a).is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_') { return None }
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') { self.i += 1 }
        Some(String::from_utf8_lossy(&self.s[a..self.i]).into_owned())
    }
    fn push(&mut self, o: Op) -> R<usize> {
        if self.ops.len() >= OPS { return self.fail("rumusnya terlalu panjang") }
        self.ops.push(o);
        Ok(self.ops.len() - 1)
    }
    fn program(mut self) -> R<Prog> {
        loop {
            self.skip(true);
            if self.i >= self.s.len() { break }
            let Some(n) = self.word() else { return self.fail("tulis `nama = rumus`") };
            if FNS.iter().any(|f| f.0 == n) || n == "pi" { return self.fail(format!("`{n}` tidak bisa dipakai sebagai nama")) }
            let op = ["+=", "-=", "*=", "/="].iter().position(|o| self.eat(o));
            if op.is_none() && (self.s[self.i..].starts_with(b"==") || !self.eat("=")) { return self.fail(format!("setelah `{n}` harus ada tanda =")) }
            let mut e = self.pick()?;
            if let Some(o) = op { let v = self.name(&n)?; e = self.push(Op::Bin(b"+-*/"[o], v, e))? }
            self.vars.insert(n, e);
            self.skip(false);
            if self.i < self.s.len() && !matches!(self.s[self.i], b'\n' | b';') { return self.fail(format!("tidak mengerti `{}`", (self.s[self.i] as char).escape_default())) }
        }
        let out = ["r", "g", "b", "a"].map(|n| self.name(n));
        let [r, g, b, a] = out;
        Ok(Prog { out: [r?, g?, b?, a?], ops: self.ops })
    }
    fn name(&mut self, n: &str) -> R<usize> {
        if let Some(i) = self.vars.get(n) { return Ok(*i) }
        if n == "pi" { return self.push(Op::Num(std::f32::consts::PI)) }
        let Some(i) = IN.iter().position(|x| *x == n) else { return self.fail(format!("`{n}` belum dikenal")) };
        let r = self.push(Op::In(i))?;
        self.vars.insert(n.into(), r);
        Ok(r)
    }
    fn pick(&mut self) -> R<usize> {
        let c = self.level(0)?;
        if !self.eat("?") { return Ok(c) }
        // Tingkat dinaikkan supaya rangkaian `? :` yang sangat panjang tidak menghabiskan tumpukan.
        self.enter()?;
        let a = self.pick()?;
        if !self.eat(":") { return self.fail("pilihan `?` butuh `:`") }
        let b = self.pick()?;
        self.deep -= 1;
        self.push(Op::Pick(c, a, b))
    }
    fn level(&mut self, l: usize) -> R<usize> {
        const T: [&[(&str, u8)]; 6] = [&[("||", b'|')], &[("&&", b'&')], &[("==", b'='), ("!=", b'!')], &[("<=", b'l'), (">=", b'g'), ("<", b'<'), (">", b'>')], &[("+", b'+'), ("-", b'-')], &[("*", b'*'), ("/", b'/'), ("%", b'%')]];
        if l == T.len() { return self.unary() }
        let mut a = self.level(l + 1)?;
        while let Some(o) = T[l].iter().find(|o| self.eat(o.0)) { let b = self.level(l + 1)?; a = self.push(Op::Bin(o.1, a, b))? }
        Ok(a)
    }
    fn unary(&mut self) -> R<usize> {
        let mut signs = vec![];
        loop { if self.eat("-") { signs.push(true) } else if self.eat("!") { signs.push(false) } else if !self.eat("+") { break } }
        let mut v = self.atom()?;
        if self.eat("^") {
            self.enter()?;
            let e = self.unary()?;
            self.deep -= 1;
            v = self.push(Op::Fun(FNS.iter().position(|f| f.0 == "pow").unwrap_or(0), [v, e, 0]))?;
        }
        for s in signs.into_iter().rev() { v = self.push(if s { Op::Neg(v) } else { Op::Not(v) })? }
        Ok(v)
    }
    fn enter(&mut self) -> R<()> {
        self.deep += 1;
        if self.deep > 60 { return self.fail("kurungnya terlalu dalam") }
        Ok(())
    }
    fn atom(&mut self) -> R<usize> {
        if self.eat("(") {
            self.enter()?;
            self.open += 1;
            let v = self.pick()?;
            if !self.eat(")") { return self.fail("kurung tutup kurang") }
            self.deep -= 1;
            self.open -= 1;
            return Ok(v);
        }
        if let Some(n) = self.word() {
            let Some(k) = FNS.iter().position(|f| f.0 == n) else { return self.name(&n) };
            if !self.eat("(") { return self.fail(format!("`{n}` butuh kurung, misalnya {n}(...)")) }
            self.enter()?;
            self.open += 1;
            let mut v = vec![];
            loop { v.push(self.pick()?); if !self.eat(",") { break } if v.len() > 3 { break } }
            if !self.eat(")") { return self.fail("kurung tutup kurang") }
            self.deep -= 1;
            self.open -= 1;
            if v.len() != FNS[k].1 { return self.fail(format!("`{n}` butuh {} masukan, yang ditulis {}", FNS[k].1, v.len())) }
            v.resize(3, 0);
            return self.push(Op::Fun(k, [v[0], v[1], v[2]]));
        }
        let a = self.i;
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.') { self.i += 1 }
        match std::str::from_utf8(&self.s[a..self.i]).ok().and_then(|s| s.parse::<f32>().ok()) { Some(v) => self.push(Op::Num(v)), None => self.fail("rumusnya belum lengkap") }
    }
}
pub fn compile(src: &str) -> R<Prog> {
    if src.len() > 20000 { return Err("Kode terlalu panjang".into()) }
    Parser { s: src.as_bytes(), i: 0, ops: vec![], vars: HashMap::new(), deep: 0, open: 0 }.program()
}
fn cached(src: &str) -> Option<Arc<Prog>> {
    static C: Mutex<Vec<(String, Option<Arc<Prog>>)>> = Mutex::new(vec![]);
    let mut c = C.lock().unwrap();
    if let Some(x) = c.iter().find(|x| x.0 == src) { return x.1.clone() }
    let p = compile(src).ok().map(Arc::new);
    if c.len() >= 32 { c.remove(0); }
    c.push((src.into(), p.clone()));
    p
}
struct Env<'a> {
    src: &'a Buf,
    size: [f32; 2],
    t: f32,
    par: [f32; 14],
}
fn rnd(x: f32, y: f32) -> f32 {
    let mut h = (x.to_bits() as u64) << 32 | y.to_bits() as u64;
    h = (h ^ (h >> 33)).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h = (h ^ (h >> 33)).wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    ((h ^ (h >> 33)) >> 40) as f32 / (1u64 << 24) as f32
}
fn straight(q: Px, c: usize) -> f32 {
    if c == 3 { q[3] } else if q[3] > 1e-5 { q[c] / q[3] } else { 0. }
}
impl Prog {
    /// Hitung `n` piksel mulai kolom `x0` di baris `y`; `m` ruang kerja sebanyak operasi.
    fn run(&self, e: &Env, x0: usize, y: usize, n: usize, m: &mut [Lane]) {
        let b = e.src;
        let k = 1. / b.scale;
        for (i, op) in self.ops.iter().enumerate() {
            let (old, new) = m.split_at_mut(i);
            let o = &mut new[0];
            match *op {
                Op::Num(v) => *o = [v; L],
                Op::In(w) => for (j, o) in o.iter_mut().enumerate().take(n) {
                    let (px, py) = ((x0 + j) as f32 + 0.5 + b.ox as f32, y as f32 + 0.5 + b.oy as f32);
                    *o = match w { 0 => px * k, 1 => py * k, 2 => px * k / e.size[0], 3 => py * k / e.size[1], 4 => e.size[0], 5 => e.size[1], 6 => e.t, 7..=10 => straight(b.px[y * b.w + x0 + j], w - 7), _ => e.par[w - 11] };
                },
                Op::Neg(a) => for j in 0..n { o[j] = -old[a][j] },
                Op::Not(a) => for j in 0..n { o[j] = (old[a][j] == 0.) as u8 as f32 },
                Op::Pick(c, a, d) => for j in 0..n { o[j] = if old[c][j] != 0. { old[a][j] } else { old[d][j] } },
                Op::Bin(t, a, d) => {
                    let (a, d) = (&old[a], &old[d]);
                    macro_rules! go { ($f:expr) => { for j in 0..n { let f: fn(f32, f32) -> f32 = $f; o[j] = f(a[j], d[j]) } } }
                    match t {
                        b'+' => for j in 0..n { o[j] = a[j] + d[j] },
                        b'-' => for j in 0..n { o[j] = a[j] - d[j] },
                        b'*' => for j in 0..n { o[j] = a[j] * d[j] },
                        b'/' => go!(|a, b| if b == 0. { 0. } else { a / b }),
                        b'%' => go!(|a, b| if b == 0. { 0. } else { a.rem_euclid(b) }),
                        b'<' => go!(|a, b| (a < b) as u8 as f32),
                        b'>' => go!(|a, b| (a > b) as u8 as f32),
                        b'l' => go!(|a, b| (a <= b) as u8 as f32),
                        b'g' => go!(|a, b| (a >= b) as u8 as f32),
                        b'=' => go!(|a, b| (a == b) as u8 as f32),
                        b'!' => go!(|a, b| (a != b) as u8 as f32),
                        b'&' => go!(|a, b| (a != 0. && b != 0.) as u8 as f32),
                        _ => go!(|a, b| (a != 0. || b != 0.) as u8 as f32),
                    }
                }
                Op::Fun(f, [a, d, c]) => {
                    let (a, d, c) = (&old[a], &old[d], &old[c]);
                    macro_rules! go { ($f:expr) => { for j in 0..n { let f: fn(f32, f32, f32) -> f32 = $f; o[j] = f(a[j], d[j], c[j]) } } }
                    match FNS[f].0 {
                        "sin" => go!(|a, _, _| a.sin()),
                        "cos" => go!(|a, _, _| a.cos()),
                        "tan" => go!(|a, _, _| a.tan()),
                        "sqrt" => go!(|a, _, _| a.max(0.).sqrt()),
                        "exp" => go!(|a, _, _| a.min(80.).exp()),
                        "log" => go!(|a, _, _| a.max(1e-30).ln()),
                        "abs" => go!(|a, _, _| a.abs()),
                        "sign" => go!(|a, _, _| if a == 0. { 0. } else { a.signum() }),
                        "floor" => go!(|a, _, _| a.floor()),
                        "ceil" => go!(|a, _, _| a.ceil()),
                        "round" => go!(|a, _, _| a.round()),
                        "fract" => go!(|a, _, _| a - a.floor()),
                        "atan2" => go!(|a, b, _| a.atan2(b)),
                        "pow" => go!(|a, b, _| if a < 0. && b.fract() != 0. { 0. } else { a.powf(b) }),
                        "mod" => go!(|a, b, _| if b == 0. { 0. } else { a.rem_euclid(b) }),
                        "min" => go!(|a, b, _| a.min(b)),
                        "max" => go!(|a, b, _| a.max(b)),
                        "step" => go!(|e, x, _| (x >= e) as u8 as f32),
                        "len" => go!(|a, b, _| a.hypot(b)),
                        "rand" => go!(|a, b, _| rnd(a, b)),
                        "clamp" => go!(|x, a, b| x.max(a).min(b)),
                        "mix" => go!(|a, b, t| a + (b - a) * t),
                        "smoothstep" => go!(|a, b, x| { let t = if a == b { (x >= a) as u8 as f32 } else { ((x - a) / (b - a)).clamp(0., 1.) }; t * t * (3. - 2. * t) }),
                        "noise" => go!(|a, b, c| if (a + b + c).is_finite() { bm_core::noise::noise3(a, b, c, 0) } else { 0. }),
                        q => {
                            let c = match q { "red" => 0, "green" => 1, "blue" => 2, _ => 3 };
                            for j in 0..n { o[j] = straight(b.sample(a[j] * b.scale - b.ox as f32, d[j] * b.scale - b.oy as f32), c) }
                        }
                    }
                }
            }
        }
    }
}
pub fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let code = p.get("code");
    let Some(g) = cached(code.text()) else { return b };
    let src = crate::fx3::canvas(b, cx);
    let (c1, c2, pt) = (p.c("c1"), p.c("c2"), p.v2("point"));
    let mut par = [0f32; 14];
    for i in 0..6 { par[i] = p.f(["s1", "s2", "s3", "s4", "s5", "s6"][i]) }
    par[6..].copy_from_slice(&[pt[0] as f32, pt[1] as f32, c1[0], c1[1], c1[2], c2[0], c2[1], c2[2]]);
    let e = Env { src: &src, size: [(cx.size[0] as f32).max(1.), (cx.size[1] as f32).max(1.)], t: cx.layer.local(cx.t) as f32, par };
    let mut o = src.like();
    let w = o.w.max(1);
    o.px.par_chunks_mut(w).enumerate().for_each_init(|| vec![[0f32; L]; g.ops.len()], |m, (y, row)| {
        for (i, q) in row.chunks_mut(L).enumerate() {
            g.run(&e, i * L, y, q.len(), m);
            for (j, q) in q.iter_mut().enumerate() {
                let v = g.out.map(|k| { let v = m[k][j]; if v.is_finite() { v } else { 0. } });
                let a = v[3].clamp(0., 1.);
                *q = [v[0].clamp(0., 64.) * a, v[1].clamp(0., 64.) * a, v[2].clamp(0., 64.) * a, a];
            }
        }
    });
    o
}
/// Contoh siap pakai untuk memulai.
pub const EXAMPLES: &[(&str, &str)] = &[
    ("Ripple Rings", "// Cincin warna dari Point. Slider 1: lebar, 2: laju, 3: kekuatan\nd = len(x - px, y - py)\nk = (0.5 + 0.5 * sin(d / max(s1, 1) - t * s2)) * s3 / 100\nr = mix(r, c1r, k)\ng = mix(g, c1g, k)\nb = mix(b, c1b, k)"),
    ("Two-Tone Print", "// Dua warna menurut terang gambar. Slider 1: batas, 2: kelembutan\nl = r * 0.21 + g * 0.72 + b * 0.07\nk = smoothstep(s1 / 100 - s2 / 100, s1 / 100 + s2 / 100, l)\nr = mix(c2r, c1r, k)\ng = mix(c2g, c1g, k)\nb = mix(c2b, c1b, k)"),
    ("Wavy Glass", "// Kaca bergelombang. Slider 1: ukuran, 2: laju, 3: kuat\nn = noise(x / max(s1, 1), y / max(s1, 1), t * s2 / 10)\nm = noise(x / max(s1, 1) + 9, y / max(s1, 1), t * s2 / 10)\nq = x + n * s3\np = y + m * s3\nr = red(q, p)\ng = green(q, p)\nb = blue(q, p)\na = alpha(q, p)"),
    ("Pixel Grid", "// Kotak dengan garis tepi. Slider 1: ukuran, 2: tebal garis\nz = max(s1, 2)\nq = (floor(x / z) + 0.5) * z\np = (floor(y / z) + 0.5) * z\nk = mod(x, z) < s2 || mod(y, z) < s2\nr = k ? c2r : red(q, p)\ng = k ? c2g : green(q, p)\nb = k ? c2b : blue(q, p)"),
    ("Soft Spotlight", "// Sorot lembut di Point. Slider 1: jari-jari, 3: gelap di luar\nd = len(x - px, y - py) / max(s1 * 10, 1)\nk = 1 - smoothstep(0.4, 1, d) \nf = mix(1 - s3 / 100, 1, k)\nr = r * f + c1r * k * 0.15\ng = g * f + c1g * k * 0.15\nb = b * f + c1b * k * 0.15"),
];

#[cfg(test)]
mod tests {
    use super::*;
    fn val(s: &str) -> f32 {
        let g = compile(s).unwrap_or_else(|e| panic!("{s}: {e}"));
        let b = Buf::new(4, 4, 1.);
        let mut m = vec![[0f32; L]; g.ops.len()];
        g.run(&Env { src: &b, size: [4., 4.], t: 2., par: [3.; 14] }, 1, 2, 1, &mut m);
        m[g.out[0]][0]
    }
    #[test]
    fn arithmetic_follows_the_usual_rules() {
        for (s, w) in [("r = 1 + 2 * 3", 7.), ("r = -2^2", -4.), ("r = (1 + 2) * 3 - 4 / 2", 7.), ("r = 7 % 4 + mod(-1, 4)", 6.), ("r = x > 1 && y > 9 ? 5 : 6", 6.), ("q = 3; q += 1; r = q * q", 16.), ("r = clamp(9, 0, 1) + mix(2, 4, 0.5)", 4.), ("r = max(\n 1,\n 2)", 2.), ("r = x + y * 10 // letak", 26.5), ("r = 1 / 0", 0.), ("r = !0 + s1 + t", 6.), ("r = 2 ^ 3 ^ 0", 2.)] { assert!((val(s) - w).abs() < 1e-5, "{s}: {}", val(s)) }
    }
    #[test]
    fn mistakes_are_explained_and_never_crash() {
        for s in ["r = ", "r = 1 +", "r = zz", "= 3", "r 3", "r = sin 3", "r = max(1)", "r = (1", "sin = 3", "r = 1 2", "r = 1 ? 2", "r == 3", "r = é", "\u{1F600}", "r = 1..2"] { assert!(compile(s).is_err(), "{s}") }
        assert!(compile(&format!("r = {}1{}", "(".repeat(5000), ")".repeat(5000))).is_err());
        assert!(compile(&format!("r = {}1", "2^".repeat(5000))).is_err());
        assert!(compile(&format!("r = {}1", "1 ? 2 : ".repeat(2400))).is_err());
        assert!(compile(&"r = r + 1\n".repeat(3000)).is_err());
        assert!(compile("r = 1 +\n 2").is_err_and(|e| e.starts_with("Baris")));
        for (n, s) in EXAMPLES { compile(s).unwrap_or_else(|e| panic!("{n}: {e}")); }
        assert_eq!(FUNCTIONS.split(' ').count(), FNS.len());
        assert!(FUNCTIONS.split(' ').all(|f| FNS.iter().any(|x| x.0 == f)));
    }
}
