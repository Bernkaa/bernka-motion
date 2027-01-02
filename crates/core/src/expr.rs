//! Mesin ekspresi: subset JavaScript yang ditulis sendiri, dengan API animasi
//! (`wiggle`, `loopOut`, `thisComp.layer(...)`, `linear`, `ease`, ...).
use crate::anim::Prop;
use crate::eval::{eval_prop_result, layer_matrix, layer_to_comp};
use crate::model::*;
use crate::noise::{hash, noise1, rnd};
use crate::registry::{group_spec, prop_spec};
use crate::value::{cubic, BPath, BPt, Value};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

pub mod script;

// ---------- Leksikal ----------
#[derive(Clone, Debug, PartialEq)]
enum T {
    Num(f64),
    Str(String),
    Tpl(Vec<(String, Option<String>)>),
    Id(String),
    Re(String, String),
    P(&'static str),
    Eof,
}
struct Tok {
    t: T,
    nl: bool,
    line: usize,
}
const PUNCT: &[&str] = &[
    ">>>", "===", "!==", "**=", "...", "&&=", "||=", "??=", "<<=", ">>=", "?.", "<<", ">>", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "++", "--", "+=", "-=", "*=", "/=", "%=", "**", "+", "-", "*", "/", "%", "=", "<", ">", "!", "&=", "|=", "^=", "&", "|", "^", "~",
    "?", ":", ";", ",", ".", "(", ")", "[", "]", "{", "}",
];
type R<X> = Result<X, String>;

fn lex(src: &str) -> R<Vec<Tok>> {
    let s: Vec<char> = src.chars().collect();
    let (mut i, mut nl, mut line, mut out) = (0, false, 1, vec![]);
    while i < s.len() {
        let c = s[i];
        if c == '\n' {
            nl = true;
            line += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '/' && s.get(i + 1) == Some(&'/') {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '/' && s.get(i + 1) == Some(&'*') {
            i += 2;
            while i < s.len() && !(s[i] == '*' && s.get(i + 1) == Some(&'/')) {
                if s[i] == '\n' {
                    line += 1;
                }
                i += 1;
            }
            i += 2;
            continue;
        }
        // Garis miring sesudah operator adalah awal pola, sesudah nilai adalah pembagian.
        let value = match out.last().map(|t: &Tok| &t.t) { Some(T::Num(_) | T::Str(_) | T::Tpl(_) | T::Re(..)) => true, Some(T::Id(k)) => !matches!(k.as_str(), "return" | "typeof" | "case" | "in" | "of"), Some(T::P(p)) => matches!(*p, ")" | "]" | "}" | "++" | "--"), _ => false };
        let t = if c == '/' && !value {
            let (mut pat, mut set) = (String::new(), false);
            i += 1;
            loop {
                match s.get(i) {
                    None | Some('\n') => return Err(format!("Baris {line}: pola tidak ditutup")),
                    Some('/') if !set => break,
                    Some('\\') => { pat.push('\\'); i += 1; if let Some(x) = s.get(i) { pat.push(*x) } }
                    Some(&x) => { if x == '[' { set = true } else if x == ']' { set = false } pat.push(x) }
                }
                i += 1;
            }
            i += 1;
            let b = i;
            while i < s.len() && s[i].is_ascii_alphabetic() { i += 1 }
            T::Re(pat, s[b..i].iter().collect())
        } else if c.is_ascii_digit() || (c == '.' && s.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let b = i;
            if c == '0' && matches!(s.get(i + 1), Some('x' | 'X' | 'b' | 'B' | 'o' | 'O')) {
                let rx = match s[i + 1] { 'x' | 'X' => 16, 'b' | 'B' => 2, _ => 8 };
                i += 2;
                while i < s.len() && (s[i].is_digit(rx) || s[i] == '_') { i += 1 }
                let x: String = s[b + 2..i].iter().filter(|c| **c != '_').collect();
                out.push(Tok { t: T::Num(u64::from_str_radix(&x, rx).map_err(|_| format!("Baris {line}: angka tidak valid"))? as f64), nl, line });
                nl = false;
                continue;
            }
            while i < s.len() && (s[i].is_ascii_digit() || s[i] == '_' || s[i] == '.' || matches!(s[i], 'e' | 'E') || (matches!(s[i], '+' | '-') && matches!(s[i - 1], 'e' | 'E'))) {
                i += 1;
            }
            let x: String = s[b..i].iter().filter(|c| **c != '_').collect();
            T::Num(x.parse().map_err(|_| format!("Baris {line}: angka tidak valid '{x}'"))?)
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let b = i;
            while i < s.len() && (s[i].is_alphanumeric() || s[i] == '_' || s[i] == '$') {
                i += 1;
            }
            T::Id(s[b..i].iter().collect())
        } else if c == '"' || c == '\'' || c == '`' {
            i += 1;
            let (mut cur, mut parts) = (String::new(), vec![]);
            loop {
                match s.get(i) {
                    None => return Err(format!("Baris {line}: teks tidak ditutup")),
                    Some(&x) if x == c => {
                        i += 1;
                        break;
                    }
                    Some('\\') => {
                        i += 1;
                        cur.push(match s.get(i) { Some('n') | Some('r') => '\n', Some('t') => '\t',
                            Some(k @ ('u' | 'x')) => {
                                let (b, e) = if s.get(i + 1) == Some(&'{') { let e = (i + 2..s.len()).find(|j| s[*j] == '}').unwrap_or(s.len()); (i + 2, e) } else { (i + 1, (i + if *k == 'u' { 5 } else { 3 }).min(s.len())) };
                                let x: String = s[b..e].iter().collect();
                                i = if s.get(i + 1) == Some(&'{') { e } else { e - 1 };
                                u32::from_str_radix(&x, 16).ok().and_then(char::from_u32).ok_or_else(|| format!("Baris {line}: kode huruf tidak valid"))?
                            }
                            Some(&x) => x, None => return Err("teks tidak ditutup".into()) });
                        i += 1;
                    }
                    Some('$') if c == '`' && s.get(i + 1) == Some(&'{') => {
                        let (b, mut d) = (i + 2, 1);
                        i += 2;
                        while i < s.len() {
                            match s[i] { '{' => d += 1, '}' => d -= 1, _ => {} }
                            if d == 0 {
                                break;
                            }
                            i += 1;
                        }
                        if i >= s.len() {
                            return Err(format!("Baris {line}: ${{ tidak ditutup"));
                        }
                        parts.push((std::mem::take(&mut cur), Some(s[b..i].iter().collect())));
                        i += 1;
                    }
                    Some(&x) => {
                        if x == '\n' {
                            line += 1;
                        }
                        cur.push(x);
                        i += 1;
                    }
                }
            }
            if parts.is_empty() { T::Str(cur) } else { parts.push((cur, None)); T::Tpl(parts) }
        } else {
            let p = PUNCT.iter().find(|p| p.chars().enumerate().all(|(k, x)| s.get(i + k) == Some(&x)) && !(**p == "?." && s.get(i + 2).is_some_and(|c| c.is_ascii_digit())));
            let p = p.ok_or_else(|| format!("Baris {line}: karakter tidak dikenal '{c}'"))?;
            i += p.len();
            T::P(p)
        };
        out.push(Tok { t, nl, line });
        nl = false;
    }
    out.push(Tok { t: T::Eof, nl: true, line });
    Ok(out)
}

// ---------- Sintaks ----------
#[derive(Debug)]
enum E {
    Num(f64),
    Str(String),
    Bool(bool),
    Undef,
    Tpl(Vec<(String, Option<E>)>),
    Var(String),
    Arr(Vec<E>),
    Obj(Vec<(String, E)>),
    Un(&'static str, Box<E>),
    /// `new F(...)`, hanya di skrip.
    New(Box<E>, Vec<E>),
    Bin(&'static str, Box<E>, Box<E>),
    And(Box<E>, Box<E>),
    Or(Box<E>, Box<E>),
    Nul(Box<E>, Box<E>),
    Cond(Box<E>, Box<E>, Box<E>),
    Set(Box<E>, Option<&'static str>, Box<E>),
    /// target, delta, apakah prefix
    Inc(Box<E>, f64, bool),
    Mem(Box<E>, String),
    Idx(Box<E>, Box<E>),
    Call(Box<E>, Vec<E>),
    Fun(Rc<Fun>),
    Spread(Box<E>),
    Re(String, String),
    /// `a?.b.c`: rantai sesudahnya membaca nilai kiri lewat [`HOLE`].
    Opt(Box<E>, Box<E>),
    /// Kunci objek yang dihitung.
    Key(Box<E>, Box<E>),
}
const HOLE: &str = "?.";
/// Sasaran deklarasi: nama, atau larik dan objek yang dibongkar.
#[derive(Debug)]
enum Pat {
    Id(String),
    Arr(Vec<Option<(Pat, Option<E>)>>, Option<Box<Pat>>),
    Obj(Vec<(String, Pat, Option<E>)>, Option<String>),
}
#[derive(Debug)]
struct Fun {
    params: Vec<(Pat, Option<E>)>,
    rest: Option<Pat>,
    body: Vec<S>,
}
#[derive(Debug)]
enum S {
    Ex(E),
    Let(Vec<(Pat, Option<E>)>),
    If(E, Vec<S>, Vec<S>),
    For(Option<Box<S>>, Option<E>, Option<E>, Vec<S>),
    /// nama, sumber, isi, apakah `for..in`
    ForOf(Pat, E, Vec<S>, bool),
    While(E, Vec<S>),
    Do(Vec<S>, E),
    Switch(E, Vec<(Option<E>, Vec<S>)>),
    Throw(E),
    Ret(Option<E>),
    Break,
    Continue,
    Block(Vec<S>),
    Fun(String, Rc<Fun>),
    Try(Vec<S>, Option<String>, Vec<S>, Vec<S>),
    /// Nomor baris asal; hanya dicatat untuk skrip.
    At(usize, Box<S>),
}
struct Parser {
    t: Vec<Tok>,
    i: usize,
    depth: u32,
    /// Aturan skrip: nomor baris dicatat dan `new` membuat objek.
    script: bool,
}
fn parse(src: &str) -> R<Vec<S>> { parse_as(src, false) }
fn parse_as(src: &str, script: bool) -> R<Vec<S>> {
    let mut p = Parser { t: lex(src)?, i: 0, depth: 0, script };
    let mut out = vec![];
    while p.t[p.i].t != T::Eof {
        out.push(p.stmt()?);
    }
    Ok(out)
}
impl Parser {
    fn peek(&self) -> &T {
        &self.t[self.i].t
    }
    fn is(&self, s: &str) -> bool {
        matches!(self.peek(), T::P(p) if *p == s)
    }
    fn is_id(&self, s: &str) -> bool {
        matches!(self.peek(), T::Id(p) if p == s)
    }
    fn next(&mut self) -> T {
        let t = self.t[self.i].t.clone();
        if self.i + 1 < self.t.len() {
            self.i += 1;
        }
        t
    }
    fn eat(&mut self, s: &str) -> bool {
        let r = self.is(s) || self.is_id(s);
        if r {
            self.next();
        }
        r
    }
    fn err<X>(&self, m: &str) -> R<X> {
        Err(format!("Baris {}: {m}", self.t[self.i].line))
    }
    fn want(&mut self, s: &str) -> R<()> {
        if self.eat(s) { Ok(()) } else { self.err(&format!("diharapkan '{s}'")) }
    }
    fn id(&mut self) -> R<String> {
        match self.next() { T::Id(s) => Ok(s), _ => self.err("diharapkan nama") }
    }
    fn body(&mut self) -> R<Vec<S>> {
        if self.is("{") { self.block() } else { Ok(vec![self.stmt()?]) }
    }
    fn block(&mut self) -> R<Vec<S>> {
        self.want("{")?;
        let mut v = vec![];
        while !self.eat("}") {
            if *self.peek() == T::Eof {
                return self.err("kurung '}' kurang");
            }
            v.push(self.stmt()?);
        }
        Ok(v)
    }
    fn end(&mut self) -> R<()> {
        if self.eat(";") || self.is("}") || self.t[self.i].nl || *self.peek() == T::Eof { Ok(()) } else { self.err("sintaks tidak dikenali") }
    }
    fn decl(&mut self) -> R<S> {
        let mut v = vec![];
        loop {
            let n = self.pat()?;
            let e = if self.eat("=") { Some(self.assign()?) } else { None };
            v.push((n, e));
            if !self.eat(",") {
                return Ok(S::Let(v));
            }
        }
    }
    fn pat(&mut self) -> R<Pat> {
        self.depth += 1;
        if self.depth > 60 { return self.err("ekspresi bersarang terlalu dalam") }
        let r = self.pat_inner();
        self.depth -= 1;
        r
    }
    fn pat_inner(&mut self) -> R<Pat> {
        if self.eat("[") {
            let (mut v, mut rest) = (vec![], None);
            while !self.eat("]") {
                if self.eat(",") { v.push(None); continue }
                if self.eat("...") { rest = Some(Box::new(self.pat()?)); self.want("]")?; break }
                let p = self.pat()?;
                let d = if self.eat("=") { Some(self.assign()?) } else { None };
                v.push(Some((p, d)));
                if !self.is("]") { self.want(",")? }
            }
            return Ok(Pat::Arr(v, rest));
        }
        if self.eat("{") {
            let (mut v, mut rest) = (vec![], None);
            while !self.eat("}") {
                if self.eat("...") { rest = Some(self.id()?); self.want("}")?; break }
                let k = self.id()?;
                let p = if self.eat(":") { self.pat()? } else { Pat::Id(k.clone()) };
                let d = if self.eat("=") { Some(self.assign()?) } else { None };
                v.push((k, p, d));
                if !self.is("}") { self.want(",")? }
            }
            return Ok(Pat::Obj(v, rest));
        }
        Ok(Pat::Id(self.id()?))
    }
    fn stmt(&mut self) -> R<S> {
        self.depth += 1;
        if self.depth > 60 { return self.err("ekspresi bersarang terlalu dalam") }
        let line = self.t[self.i].line;
        let r = self.stmt_inner().map(|s| if self.script && !matches!(s, S::Fun(..)) { S::At(line, Box::new(s)) } else { s });
        self.depth -= 1;
        r
    }
    fn stmt_inner(&mut self) -> R<S> {
        if self.eat(";") {
            return Ok(S::Block(vec![]));
        }
        if self.is("{") {
            return Ok(S::Block(self.block()?));
        }
        let kw = if let T::Id(s) = self.peek() { s.clone() } else { String::new() };
        match kw.as_str() {
            "var" | "let" | "const" => {
                self.next();
                let s = self.decl()?;
                self.end()?;
                Ok(s)
            }
            "if" => {
                self.next();
                self.want("(")?;
                let c = self.expr()?;
                self.want(")")?;
                let a = self.body()?;
                let b = if self.eat("else") { self.body()? } else { vec![] };
                Ok(S::If(c, a, b))
            }
            "while" => {
                self.next();
                self.want("(")?;
                let c = self.expr()?;
                self.want(")")?;
                Ok(S::While(c, self.body()?))
            }
            "do" => {
                self.next();
                let b = self.body()?;
                self.want("while")?;
                self.want("(")?;
                let c = self.expr()?;
                self.want(")")?;
                self.eat(";");
                Ok(S::Do(b, c))
            }
            "switch" => {
                self.next();
                self.want("(")?;
                let e = self.expr()?;
                self.want(")")?;
                self.want("{")?;
                let mut v = vec![];
                while !self.eat("}") {
                    let c = if self.eat("default") { None } else { self.want("case")?; Some(self.expr()?) };
                    self.want(":")?;
                    let mut b = vec![];
                    while !self.is("}") && !self.is_id("case") && !self.is_id("default") {
                        if *self.peek() == T::Eof { return self.err("kurung '}' kurang") }
                        b.push(self.stmt()?);
                    }
                    v.push((c, b));
                }
                Ok(S::Switch(e, v))
            }
            "throw" => {
                self.next();
                let e = self.expr()?;
                self.end()?;
                Ok(S::Throw(e))
            }
            "for" => {
                self.next();
                self.want("(")?;
                let mut init = None;
                if !self.is(";") {
                    let d = self.eat("var") || self.eat("let") || self.eat("const");
                    let at = self.i;
                    if d || matches!(self.peek(), T::Id(_)) {
                        if let Ok(p) = self.pat() {
                            if self.is_id("of") || self.is_id("in") {
                                let keys = self.is_id("in");
                                self.next();
                                let e = self.expr()?;
                                self.want(")")?;
                                return Ok(S::ForOf(p, e, self.body()?, keys));
                            }
                        }
                    }
                    self.i = at;
                    init = Some(Box::new(if d { self.decl()? } else { S::Ex(self.expr()?) }));
                }
                self.want(";")?;
                let c = if self.is(";") { None } else { Some(self.expr()?) };
                self.want(";")?;
                let s = if self.is(")") { None } else { Some(self.expr()?) };
                self.want(")")?;
                Ok(S::For(init, c, s, self.body()?))
            }
            "function" => {
                self.next();
                let n = self.id()?;
                Ok(S::Fun(n, self.fun()?))
            }
            "return" => {
                self.next();
                let e = if self.is(";") || self.is("}") || self.t[self.i].nl { None } else { Some(self.expr()?) };
                self.end()?;
                Ok(S::Ret(e))
            }
            "break" => {
                self.next();
                self.end()?;
                Ok(S::Break)
            }
            "continue" => {
                self.next();
                self.end()?;
                Ok(S::Continue)
            }
            "try" => {
                self.next();
                let a = self.block()?;
                let (mut n, mut c) = (None, vec![]);
                if self.eat("catch") {
                    if self.eat("(") {
                        n = Some(self.id()?);
                        self.want(")")?;
                    }
                    c = self.block()?;
                } else if !self.is_id("finally") {
                    return self.err("diharapkan 'catch'");
                }
                let f = if self.eat("finally") { self.block()? } else { vec![] };
                Ok(S::Try(a, n, c, f))
            }
            _ => {
                let e = self.expr()?;
                self.end()?;
                Ok(S::Ex(e))
            }
        }
    }
    #[allow(clippy::type_complexity)]
    fn params(&mut self) -> R<(Vec<(Pat, Option<E>)>, Option<Pat>)> {
        self.want("(")?;
        let (mut v, mut rest) = (vec![], None);
        while !self.eat(")") {
            if self.eat("...") { rest = Some(self.pat()?); self.want(")")?; break }
            let n = self.pat()?;
            let d = if self.eat("=") { Some(self.assign()?) } else { None };
            v.push((n, d));
            if !self.is(")") {
                self.want(",")?;
            }
        }
        Ok((v, rest))
    }
    fn fun(&mut self) -> R<Rc<Fun>> {
        let (params, rest) = self.params()?;
        Ok(Rc::new(Fun { params, rest, body: self.block()? }))
    }
    fn expr(&mut self) -> R<E> {
        let mut e = self.assign()?;
        while self.eat(",") {
            e = E::Bin(",", Box::new(e), Box::new(self.assign()?));
        }
        Ok(e)
    }
    fn arrow_ahead(&self) -> bool {
        match self.peek() {
            T::Id(_) => matches!(self.t.get(self.i + 1).map(|t| &t.t), Some(T::P("=>"))),
            T::P("(") => {
                let (mut d, mut k) = (0, self.i);
                while k < self.t.len() {
                    match self.t[k].t { T::P("(") => d += 1, T::P(")") => d -= 1, _ => {} }
                    k += 1;
                    if d == 0 {
                        break;
                    }
                }
                matches!(self.t.get(k).map(|t| &t.t), Some(T::P("=>")))
            }
            _ => false,
        }
    }
    fn assign(&mut self) -> R<E> {
        if self.arrow_ahead() {
            let (params, rest) = if self.is("(") { self.params()? } else { (vec![(Pat::Id(self.id()?), None)], None) };
            self.want("=>")?;
            let body = if self.is("{") { self.block()? } else { vec![S::Ret(Some(self.assign()?))] };
            return Ok(E::Fun(Rc::new(Fun { params, rest, body })));
        }
        let l = self.bin(0)?;
        if self.eat("?") {
            let a = self.assign()?;
            self.want(":")?;
            let b = self.assign()?;
            return Ok(E::Cond(Box::new(l), Box::new(a), Box::new(b)));
        }
        let op = match self.peek() {
            T::P("=") => None,
            T::P("+=") => Some("+"),
            T::P("-=") => Some("-"),
            T::P("*=") => Some("*"),
            T::P("/=") => Some("/"),
            T::P("%=") => Some("%"),
            T::P("**=") => Some("**"),
            T::P("&&=") => Some("&&"),
            T::P("||=") => Some("||"),
            T::P("??=") => Some("??"),
            T::P("&=") => Some("&"),
            T::P("|=") => Some("|"),
            T::P("^=") => Some("^"),
            T::P("<<=") => Some("<<"),
            T::P(">>=") => Some(">>"),
            _ => return Ok(l),
        };
        if !matches!(l, E::Var(_) | E::Idx(..) | E::Mem(..)) && !(op.is_none() && matches!(l, E::Arr(_))) {
            return self.err("sasaran penugasan tidak valid");
        }
        self.next();
        Ok(E::Set(Box::new(l), op, Box::new(self.assign()?)))
    }
    fn bin(&mut self, min: u8) -> R<E> {
        let mut l = self.unary()?;
        loop {
            let (op, pr) = match self.peek() {
                T::P(p) => match *p {
                    "??" => ("??", 1), "||" => ("||", 2), "&&" => ("&&", 3), "|" => ("|", 4), "^" => ("^", 5), "&" => ("&", 6),
                    "==" | "===" => ("==", 7), "!=" | "!==" => ("!=", 7),
                    "<" => ("<", 8), ">" => (">", 8), "<=" => ("<=", 8), ">=" => (">=", 8),
                    "<<" => ("<<", 9), ">>" => (">>", 9), ">>>" => (">>>", 9),
                    "+" => ("+", 10), "-" => ("-", 10), "*" => ("*", 11), "/" => ("/", 11), "%" => ("%", 11), "**" => ("**", 12),
                    _ => break,
                },
                T::Id(k) if k == "in" => ("in", 8),
                T::Id(k) if k == "instanceof" => ("instanceof", 8),
                _ => break,
            };
            if pr <= min {
                break;
            }
            self.next();
            let r = Box::new(self.bin(if op == "**" { pr - 1 } else { pr })?);
            let a = Box::new(l);
            l = match op { "&&" => E::And(a, r), "||" => E::Or(a, r), "??" => E::Nul(a, r), _ => E::Bin(op, a, r) };
        }
        Ok(l)
    }
    fn unary(&mut self) -> R<E> {
        self.depth += 1;
        if self.depth > 60 {
            return self.err("ekspresi bersarang terlalu dalam");
        }
        let r = self.unary_inner();
        self.depth -= 1;
        r
    }
    fn unary_inner(&mut self) -> R<E> {
        for op in ["-", "+", "!", "~"] {
            if self.eat(op) {
                return Ok(E::Un(op, Box::new(self.unary()?)));
            }
        }
        if self.eat("typeof") {
            return Ok(E::Un("typeof", Box::new(self.unary()?)));
        }
        for (op, d) in [("++", 1.), ("--", -1.)] {
            if self.eat(op) {
                return Ok(E::Inc(Box::new(self.unary()?), d, true));
            }
        }
        if self.script && self.is_id("new") {
            self.next();
            // Nama pembuatnya boleh bertitik; argumennya milik `new`, sisanya rantai biasa.
            let mut f = if self.eat("(") { let e = self.expr()?; self.want(")")?; e } else if self.is_id("function") { self.primary()? } else { E::Var(self.id()?) };
            while self.eat(".") { f = E::Mem(Box::new(f), self.id()?) }
            let a = if self.eat("(") { self.list(")")? } else { vec![] };
            return self.chain(E::New(Box::new(f), a));
        }
        if self.is_id("new") && matches!(self.t.get(self.i + 1).map(|t| &t.t), Some(T::Id(_))) { self.next(); }
        let e = self.primary()?;
        self.chain(e)
    }
    fn chain(&mut self, mut e: E) -> R<E> {
        loop {
            if self.eat("?.") {
                let h = Box::new(E::Var(HOLE.into()));
                let head = if self.is("(") || self.is("[") { *h } else { E::Mem(h, self.id()?) };
                let rest = self.chain(head)?;
                return Ok(E::Opt(Box::new(e), Box::new(rest)));
            } else if self.eat(".") {
                e = E::Mem(Box::new(e), self.id()?);
            } else if self.is("[") {
                self.next();
                let i = self.expr()?;
                self.want("]")?;
                e = E::Idx(Box::new(e), Box::new(i));
            } else if self.is("(") {
                self.next();
                e = E::Call(Box::new(e), self.list(")")?);
            } else if !self.t[self.i].nl && self.eat("++") {
                e = E::Inc(Box::new(e), 1., false);
            } else if !self.t[self.i].nl && self.eat("--") {
                e = E::Inc(Box::new(e), -1., false);
            } else {
                return Ok(e);
            }
        }
    }
    fn list(&mut self, end: &str) -> R<Vec<E>> {
        let mut v = vec![];
        while !self.eat(end) {
            let sp = self.eat("...");
            let e = self.assign()?;
            v.push(if sp { E::Spread(Box::new(e)) } else { e });
            if !self.is(end) {
                self.want(",")?;
            }
        }
        Ok(v)
    }
    fn primary(&mut self) -> R<E> {
        Ok(match self.next() {
            T::Num(n) => E::Num(n),
            T::Str(s) => E::Str(s),
            T::Re(p, f) => E::Re(p, f),
            T::Tpl(p) => {
                let mut v = vec![];
                for (s, e) in p {
                    let e = match e {
                        Some(x) => Some(Parser { t: lex(&x)?, i: 0, depth: 0, script: self.script }.expr()?),
                        None => None,
                    };
                    v.push((s, e));
                }
                E::Tpl(v)
            }
            T::Id(s) => match s.as_str() {
                "true" => E::Bool(true),
                "false" => E::Bool(false),
                "null" | "undefined" => E::Undef,
                "function" => {
                    if let T::Id(_) = self.peek() {
                        self.next();
                    }
                    E::Fun(self.fun()?)
                }
                _ => E::Var(s),
            },
            T::P("(") => {
                let e = self.expr()?;
                self.want(")")?;
                e
            }
            T::P("[") => E::Arr(self.list("]")?),
            T::P("{") => {
                let mut v = vec![];
                while !self.eat("}") {
                    if self.eat("...") {
                        v.push((String::new(), E::Spread(Box::new(self.assign()?))));
                        if !self.is("}") { self.want(",")? }
                        continue;
                    }
                    if self.eat("[") {
                        let k = self.assign()?;
                        self.want("]")?;
                        self.want(":")?;
                        v.push((String::new(), E::Key(Box::new(k), Box::new(self.assign()?))));
                        if !self.is("}") { self.want(",")? }
                        continue;
                    }
                    let k = match self.next() { T::Id(s) | T::Str(s) => s, T::Num(n) => fmt(n), _ => return self.err("kunci objek tidak valid") };
                    let e = if self.eat(":") { self.assign()? } else if self.is("(") { E::Fun(self.fun()?) } else { E::Var(k.clone()) };
                    v.push((k, e));
                    if !self.is("}") {
                        self.want(",")?;
                    }
                }
                E::Obj(v)
            }
            T::Eof => return self.err("ekspresi belum selesai"),
            t => {
                self.i -= 1;
                return self.err(&format!("tidak menyangka {}", if let T::P(p) = t { format!("'{p}'") } else { "token ini".into() }));
            }
        })
    }
}

// ---------- Nilai runtime ----------
#[derive(Clone)]
enum V {
    U,
    B(bool),
    N(f64),
    S(Rc<str>),
    A(Rc<RefCell<Vec<V>>>),
    O(Rc<RefCell<BTreeMap<String, V>>>),
    F(Rc<Fun>, Rc<Scope>),
    /// Fungsi bawaan, dengan penerima opsional.
    Nat(Rc<str>, Option<Box<V>>),
    Math,
    Comp(u64),
    Layer(u64, u64),
    Group(u64, u64, u64),
    Prop(u64, u64, u64),
    /// Daftar marker: (comp, layer atau 0)
    Marks(u64, u64),
    Path(Rc<BPath>),
    Re(Rc<Pattern>),
    /// Gaya teks: properti Source Text asalnya dan nilai yang sudah diganti.
    Style(u64, u64, u64, Rc<BTreeMap<String, Value>>),
    Foot(u64),
    /// Benda milik skrip: aplikasi, item, layer, jendela, berkas.
    H(script::H),
}
struct Pattern {
    re: Rc<regex::Regex>,
    all: bool,
    last: Cell<usize>,
}
#[derive(Default)]
struct Scope {
    vars: RefCell<HashMap<String, V>>,
    up: Option<Rc<Scope>>,
}
impl Scope {
    fn get(&self, k: &str) -> Option<V> {
        self.vars.borrow().get(k).cloned().or_else(|| self.up.as_ref()?.get(k))
    }
    fn set(&self, k: &str, v: V) -> bool {
        if let Some(x) = self.vars.borrow_mut().get_mut(k) {
            *x = v;
            return true;
        }
        self.up.as_ref().is_some_and(|u| u.set(k, v))
    }
}
enum Flow {
    Next,
    Ret(V),
    Break,
    Cont,
}
fn arr(v: Vec<V>) -> V {
    V::A(Rc::new(RefCell::new(v)))
}
fn nums(v: &[f64]) -> V {
    arr(v.iter().map(|x| V::N(*x)).collect())
}
fn st(s: impl AsRef<str>) -> V {
    V::S(s.as_ref().into())
}
fn fmt(n: f64) -> String {
    if n.is_nan() { "NaN".into() } else if n.is_infinite() { if n > 0. { "Infinity".into() } else { "-Infinity".into() } } else { format!("{}", if n == 0. { 0. } else { n }) }
}
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

/// Konteks tempat ekspresi berjalan.
pub struct Env<'a> {
    pub proj: &'a Project,
    pub comp: &'a Comp,
    pub layer: &'a Layer,
    pub prop: &'a Prop,
    pub t: f64,
}
struct Vm<'a> {
    e: &'a Env<'a>,
    base: RefCell<Value>,
    t: Cell<f64>,
    steps: Cell<u32>,
    seed: Cell<u64>,
    calls: Cell<u64>,
    cid: u64,
    /// Ada hanya saat menjalankan skrip.
    host: Option<&'a script::Host<'a>>,
    line: Cell<usize>,
}

/// Pembaca piksel layer untuk `sampleImage`: (proyek, comp, layer, titik, radius, sesudah efek, waktu).
pub type Sampler = Box<dyn Fn(&Project, u64, u64, [f64; 2], [f64; 2], bool, f64) -> [f64; 4] + Send + Sync>;
pub static SAMPLER: std::sync::OnceLock<Sampler> = std::sync::OnceLock::new();
/// Batas isi layer untuk `sourceRectAtTime`: (proyek, comp, layer, waktu) menjadi kiri, atas, lebar, tinggi.
pub type Bounds = fn(&Project, u64, u64, f64) -> Option<[f64; 4]>;
pub static BOUNDS: std::sync::OnceLock<Bounds> = std::sync::OnceLock::new();
/// Jalankan `f` dengan `textIndex`, `textTotal`, dan `selectorValue` (persen) untuk satu huruf.
pub fn with_text<X>(i: usize, n: usize, sel: f64, f: impl FnOnce() -> X) -> X {
    let old = LETTER.replace(Some([i as f64, n as f64, sel]));
    let r = f();
    LETTER.set(old);
    r
}
/// Selama posisi atau batas sebuah layer dihitung untuk ekspresi, properti pemilik ekspresi itu memakai nilai keyframe-nya.
struct Plain;
impl Plain {
    fn new(uid: u64) -> Plain { PLAIN.with(|p| p.borrow_mut().push(uid)); Plain }
}
impl Drop for Plain {
    fn drop(&mut self) { PLAIN.with(|p| p.borrow_mut().pop()); }
}
pub(crate) fn plain(uid: u64) -> bool {
    PLAIN.with(|p| p.borrow().contains(&uid))
}
thread_local! {
    static PLAIN: RefCell<Vec<u64>> = const { RefCell::new(vec![]) };
    static LETTER: Cell<Option<[f64; 3]>> = const { Cell::new(None) };
    static REGEX: RefCell<HashMap<(String, String), Rc<regex::Regex>>> = RefCell::new(HashMap::new());
    static SAMPLING: Cell<bool> = const { Cell::new(false) };
    static CACHE: RefCell<HashMap<String, Rc<Vec<S>>>> = RefCell::new(HashMap::new());
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}
const MAX_STEPS: u32 = 400_000;
/// Batas gabungan rekursi fungsi dan referensi antar properti; menjaga stack thread.
const MAX_DEPTH: u32 = 72;
thread_local! {
    /// Skrip berjalan di thread bertumpukan besar, jadi batasnya dinaikkan di sana.
    static DEEP: Cell<u32> = const { Cell::new(MAX_DEPTH) };
}

/// Periksa sintaks tanpa menjalankan.
pub fn check(src: &str) -> R<()> {
    parse(src).map(|_| ())
}

fn compiled(src: &str) -> R<Rc<Vec<S>>> {
    CACHE.with(|c| -> R<_> {
        if let Some(a) = c.borrow().get(src) {
            return Ok(a.clone());
        }
        let a = Rc::new(parse(src)?);
        let mut m = c.borrow_mut();
        if m.len() > 512 {
            m.clear();
        }
        m.insert(src.into(), a.clone());
        Ok(a)
    })
}
fn eval<X>(src: &str, e: &Env, base: Value, f: impl FnOnce(&Vm, V) -> R<X>) -> R<X> {
    let ast = compiled(src)?;
    if DEPTH.get() > MAX_DEPTH {
        return Err("Referensi ekspresi melingkar".into());
    }
    DEPTH.set(DEPTH.get() + 6);
    let cid = e.proj.comps().find(|c| std::ptr::eq(c.2, e.comp)).map_or(0, |c| c.0);
    let seed = hash(e.layer.id) ^ e.prop.key.bytes().fold(7, |a, b| hash(a ^ b as u64));
    let vm = Vm { e, base: RefCell::new(base), t: Cell::new(e.t), steps: Cell::new(0), seed: Cell::new(seed), calls: Cell::new(0), cid, host: None, line: Cell::new(0) };
    let r = vm.program(&ast).and_then(|v| f(&vm, v));
    DEPTH.set(DEPTH.get() - 6);
    r
}
pub fn run(src: &str, e: &Env, base: Value) -> R<Value> {
    eval(src, e, base, |vm, v| vm.output(v))
}
/// Gaya yang dipilih ekspresi Source Text (`style.setFontSize(...)`), menurut nama properti grup teks.
pub fn text_style(src: &str, e: &Env, base: Value) -> Option<BTreeMap<String, Value>> {
    if !src.contains("tyle") { return None }
    eval(src, e, base, |vm, v| Ok(match vm.deref(v)? { V::Style(c, l, p, m) => Some(vm.style_done(c, l, p, &m)?), _ => None })).ok().flatten()
}

impl<'a> Vm<'a> {
    fn program(&self, ast: &[S]) -> R<V> {
        let sc = Rc::new(Scope::default());
        self.hoist(ast, &sc);
        let mut last = V::U;
        for s in ast {
            if let S::Ex(e) = s {
                last = self.ev(e, &sc)?;
                continue;
            }
            // Nilai pernyataan terakhir di dalam if/blok juga menjadi hasil ekspresi.
            match self.stmt(s, &sc, &mut last)? { Flow::Ret(v) => return Ok(v), _ => {} }
        }
        Ok(last)
    }
    fn output(&self, v: V) -> R<Value> {
        let v = self.deref(v)?;
        let base = self.base.borrow();
        Ok(match (&*base, &v) {
            (_, V::U) => return Err("Ekspresi tidak menghasilkan nilai".into()),
            (Value::Text(_), v) => Value::Text(self.text(v)?),
            (Value::Path(_), V::Path(p)) => Value::Path((**p).clone()),
            (Value::Path(_), _) => return Err("Properti ini butuh path, misalnya createPath(...)".into()),
            (Value::Curve(_) | Value::Data(_), _) => base.clone(),
            (b, V::A(a)) => {
                let c = a.borrow().iter().map(|x| self.num(x)).collect::<R<Vec<_>>>()?;
                if c.is_empty() || c.iter().any(|x| !x.is_finite()) {
                    return Err("Hasil ekspresi bukan angka".into());
                }
                b.with_comps(&c)
            }
            (b, v) => {
                let n = self.num(v)?;
                if !n.is_finite() {
                    return Err("Hasil ekspresi bukan angka".into());
                }
                match b {
                    Value::V3(_) if self.e.prop.key == "scale" => Value::V3([n; 3]),
                    Value::V2(_) if self.e.prop.key == "scale" => Value::V2([n; 2]),
                    Value::V2(_) | Value::V3(_) => return Err("Properti ini butuh larik, misalnya [x, y]".into()),
                    b => b.with_comps(&[n]),
                }
            }
        })
    }
    fn tick(&self) -> R<()> {
        if let Some(h) = self.host { return h.tick(&self.steps) }
        self.steps.set(self.steps.get() + 1);
        if self.steps.get() > MAX_STEPS { Err("Ekspresi terlalu lama (loop tak berujung?)".into()) } else { Ok(()) }
    }
    fn hoist(&self, b: &[S], sc: &Rc<Scope>) {
        for s in b {
            let s = if let S::At(_, s) = s { s } else { s };
            if let S::Fun(n, f) = s {
                sc.vars.borrow_mut().insert(n.clone(), V::F(f.clone(), sc.clone()));
            }
        }
    }
    fn block(&self, b: &[S], sc: &Rc<Scope>, last: &mut V) -> R<Flow> {
        self.hoist(b, sc);
        for s in b {
            match self.stmt(s, sc, last)? { Flow::Next => {} f => return Ok(f) }
        }
        Ok(Flow::Next)
    }
    fn stmt(&self, s: &S, sc: &Rc<Scope>, last: &mut V) -> R<Flow> {
        self.tick()?;
        // Semantik `var` dipakai untuk semua deklarasi: blok berbagi scope fungsi.
        macro_rules! body { ($b:expr) => { match self.block($b, sc, last)? { Flow::Break => break, Flow::Ret(v) => return Ok(Flow::Ret(v)), _ => {} } }; }
        match s {
            S::Ex(e) => *last = self.ev(e, sc)?,
            S::Let(v) => {
                for (n, e) in v {
                    let x = match e { Some(e) => self.ev(e, sc)?, None => V::U };
                    self.bind(n, x, sc)?;
                }
            }
            S::If(c, a, b) => return self.block(if self.truthy(&self.ev(c, sc)?)? { a } else { b }, sc, last),
            S::While(c, b) => {
                while self.truthy(&self.ev(c, sc)?)? {
                    self.tick()?;
                    body!(b);
                }
            }
            S::For(i, c, st, b) => {
                if let Some(i) = i {
                    self.stmt(i, sc, last)?;
                }
                loop {
                    self.tick()?;
                    if let Some(c) = c {
                        if !self.truthy(&self.ev(c, sc)?)? {
                            break;
                        }
                    }
                    body!(b);
                    if let Some(s) = st {
                        self.ev(s, sc)?;
                    }
                }
            }
            S::Do(b, c) => loop {
                self.tick()?;
                body!(b);
                if !self.truthy(&self.ev(c, sc)?)? { break }
            },
            S::Switch(e, cases) => {
                let v = self.ev(e, sc)?;
                let mut at = None;
                for (i, (c, _)) in cases.iter().enumerate() {
                    if let Some(c) = c { if self.same(&v, &self.ev(c, sc)?)? { at = Some(i); break } }
                }
                let at = at.or_else(|| cases.iter().position(|c| c.0.is_none()));
                for (_, b) in cases.iter().skip(at.unwrap_or(cases.len())) {
                    match self.block(b, sc, last)? { Flow::Next => {} Flow::Break => break, f => return Ok(f) }
                }
            }
            S::Throw(e) => {
                let v = self.ev(e, sc)?;
                let v = if let V::O(o) = &v { o.borrow().get("message").cloned().unwrap_or(V::U) } else { v };
                return Err(self.text(&v)?);
            }
            S::ForOf(n, e, b, keys) => {
                let v = self.deref(self.ev(e, sc)?)?;
                let list = match (&v, keys) {
                    (V::A(a), true) => (0..a.borrow().len()).map(|i| st(i.to_string())).collect(),
                    (V::O(o), true) => o.borrow().keys().filter(|k| !k.starts_with(script::HIDE)).map(st).collect(),
                    (_, true) => return Err("for..in butuh objek atau larik".into()),
                    _ => self.list(v)?,
                };
                for x in list {
                    self.bind(n, x, sc)?;
                    body!(b);
                }
            }
            S::Ret(e) => return Ok(Flow::Ret(match e { Some(e) => self.ev(e, sc)?, None => V::U })),
            S::Break => return Ok(Flow::Break),
            S::Continue => return Ok(Flow::Cont),
            S::Block(b) => return self.block(b, sc, last),
            S::Fun(..) => {}
            S::At(n, s) => { self.line.set(*n); return self.stmt(s, sc, last) }
            S::Try(a, n, c, f) => {
                let mut r = self.block(a, sc, last);
                if let Err(m) = &r {
                    if self.steps.get() > MAX_STEPS && self.host.is_none() || m.as_str() == script::STOP { return r }
                    if let Some(n) = n { sc.vars.borrow_mut().insert(n.clone(), obj([("message", st(m)), ("name", st("Error")), ("description", st(m)), ("line", V::N(self.line.get() as f64))])); }
                    r = if c.is_empty() && !f.is_empty() && n.is_none() { r } else { self.block(c, sc, last) };
                }
                match self.block(f, sc, last)? { Flow::Next => return r, f => return Ok(f) }
            }
        }
        Ok(Flow::Next)
    }
    fn bind(&self, p: &Pat, v: V, sc: &Rc<Scope>) -> R<()> {
        let or = |v: V, d: &Option<E>| -> R<V> { match (v, d) { (V::U, Some(d)) => self.ev(d, sc), (v, _) => Ok(v) } };
        match p {
            Pat::Id(n) => { sc.vars.borrow_mut().insert(n.clone(), v); }
            Pat::Arr(a, rest) => {
                let l = self.list(self.deref(v)?)?;
                for (i, q) in a.iter().enumerate() { if let Some((q, d)) = q { self.bind(q, or(l.get(i).cloned().unwrap_or(V::U), d)?, sc)? } }
                if let Some(q) = rest { self.bind(q, arr(l.into_iter().skip(a.len()).collect()), sc)? }
            }
            Pat::Obj(o, rest) => {
                for (k, q, d) in o {
                    let x = match &v { V::O(m) => m.borrow().get(k).cloned().unwrap_or(V::U), v => self.member(v.clone(), k)? };
                    self.bind(q, or(x, d)?, sc)?;
                }
                if let (Some(n), V::O(m)) = (rest, &v) {
                    let m = m.borrow().iter().filter(|(k, _)| !o.iter().any(|q| q.0 == **k)).map(|(k, v)| (k.clone(), v.clone())).collect();
                    sc.vars.borrow_mut().insert(n.clone(), V::O(Rc::new(RefCell::new(m))));
                }
            }
        }
        Ok(())
    }
    /// Isi sebuah larik atau huruf-huruf sebuah teks.
    fn list(&self, v: V) -> R<Vec<V>> {
        match self.deref(v)? {
            V::A(a) => Ok(a.borrow().clone()),
            V::S(s) => Ok(s.chars().map(|c| st(c.to_string())).collect()),
            _ => Err("Di sini dibutuhkan larik".into()),
        }
    }
    fn args(&self, v: &[E], sc: &Rc<Scope>) -> R<Vec<V>> {
        let mut o = Vec::with_capacity(v.len());
        for e in v { if let E::Spread(e) = e { o.extend(self.list(self.ev(e, sc)?)?) } else { o.push(self.ev(e, sc)?) } }
        Ok(o)
    }
    fn same(&self, a: &V, b: &V) -> R<bool> {
        let (a, b) = (self.deref(a.clone())?, self.deref(b.clone())?);
        Ok(match (&a, &b) {
            (V::U, V::U) => true,
            (V::U, _) | (_, V::U) => false,
            (V::S(x), V::S(y)) => x == y,
            (V::Layer(c, x), V::Layer(d, y)) => c == d && x == y,
            (V::Comp(x), V::Comp(y)) => x == y,
            (V::A(x), V::A(y)) => Rc::ptr_eq(x, y),
            (V::O(x), V::O(y)) => Rc::ptr_eq(x, y),
            (V::H(x), V::H(y)) => x == y,
            (V::N(_) | V::B(_) | V::S(_) | V::A(_), V::N(_) | V::B(_) | V::S(_) | V::A(_)) => self.num(&a)? == self.num(&b)?,
            _ => false,
        })
    }
    fn truthy(&self, v: &V) -> R<bool> {
        Ok(match self.deref(v.clone())? { V::U => false, V::B(b) => b, V::N(n) => n != 0. && !n.is_nan(), V::S(s) => !s.is_empty(), _ => true })
    }
    /// Referensi properti → nilainya.
    fn deref(&self, v: V) -> R<V> {
        if let V::Prop(c, l, p) = v { self.prop_value(c, l, p, self.t.get()) } else { Ok(v) }
    }
    fn num(&self, v: &V) -> R<f64> {
        match self.deref(v.clone())? {
            V::N(n) => Ok(n),
            V::B(b) => Ok(b as u8 as f64),
            V::S(s) => Ok(s.trim().parse().unwrap_or(f64::NAN)),
            V::A(a) => a.borrow().first().map_or(Ok(0.), |x| self.num(x)),
            V::U if self.host.is_some() => Ok(f64::NAN),
            V::U => Err("Nilai tidak terdefinisi dipakai sebagai angka".into()),
            _ => Err("Nilai ini bukan angka".into()),
        }
    }
    fn vec(&self, v: &V) -> R<Vec<f64>> {
        match self.deref(v.clone())? { V::A(a) => a.borrow().iter().map(|x| self.num(x)).collect(), v => Ok(vec![self.num(&v)?]) }
    }
    fn text(&self, v: &V) -> R<String> {
        Ok(match self.deref(v.clone())? {
            V::S(s) => s.to_string(),
            V::N(n) => fmt(n),
            V::B(b) => b.to_string(),
            V::U => "undefined".into(),
            V::A(a) => a.borrow().iter().map(|x| self.text(x)).collect::<R<Vec<_>>>()?.join(","),
            V::Style(c, l, p, m) => match m.get("text") { Some(v) => v.text().to_string(), None => self.prop(c, l, p)?.at(self.layer(c, l)?.local(self.t.get())).text().to_string() },
            V::H(h) => self.h_text(&h),
            V::O(o) if self.host.is_some() => match o.borrow().get("message") { Some(V::S(s)) => format!("Error: {s}"), _ => "[object Object]".into() },
            _ => "[object]".into(),
        })
    }
    fn ev(&self, e: &E, sc: &Rc<Scope>) -> R<V> {
        self.tick()?;
        Ok(match e {
            E::Num(n) => V::N(*n),
            E::Str(s) => st(s),
            E::Bool(b) => V::B(*b),
            E::Undef => V::U,
            E::Tpl(p) => {
                let mut o = String::new();
                for (s, e) in p {
                    o += s;
                    if let Some(e) = e {
                        o += &self.text(&self.ev(e, sc)?)?;
                    }
                }
                st(o)
            }
            E::New(f, a) => { let f = self.ev(f, sc)?; let a = self.args(a, sc)?; self.make(f, a)? }
            E::Var(n) => match sc.get(n) { Some(v) => v, None => match self.host { Some(h) => self.host_global(h, n)?, None => self.global(n)? } },
            E::Arr(v) => arr(self.args(v, sc)?.into_iter().map(|v| self.deref(v)).collect::<R<_>>()?),
            E::Obj(v) => {
                let mut m = BTreeMap::new();
                for (k, e) in v {
                    match e {
                        E::Spread(e) => if let V::O(o) = self.ev(e, sc)? { m.extend(o.borrow().iter().map(|(k, v)| (k.clone(), v.clone()))) },
                        E::Key(k, e) => { let k = self.text(&self.ev(k, sc)?)?; m.insert(k, self.ev(e, sc)?); }
                        e => { m.insert(k.clone(), self.ev(e, sc)?); }
                    }
                }
                V::O(Rc::new(RefCell::new(m)))
            }
            E::Spread(_) | E::Key(..) => return Err("'...' tidak bisa dipakai di sini".into()),
            E::Re(p, f) => self.pattern(p, f)?,
            E::Opt(o, rest) => {
                let v = self.ev(o, sc)?;
                if matches!(v, V::U) { return Ok(V::U) }
                let s = Rc::new(Scope { vars: Default::default(), up: Some(sc.clone()) });
                s.vars.borrow_mut().insert(HOLE.into(), v);
                self.ev(rest, &s)?
            }
            // `typeof` nama yang tidak ada bukan galat.
            E::Un("typeof", x) if self.host.is_some() && matches!(**x, E::Var(_)) => match self.ev(x, sc) { Ok(v) => self.ev(&E::Un("typeof", Box::new(E::Var(HOLE.into()))), &{ let s = Rc::new(Scope { vars: Default::default(), up: Some(sc.clone()) }); s.vars.borrow_mut().insert(HOLE.into(), v); s }).or(Ok::<V, String>(st("object")))?, Err(_) => st("undefined") },
            E::Un(op, x) => {
                let v = self.ev(x, sc)?;
                match *op {
                    "!" => V::B(!self.truthy(&v)?),
                    "typeof" => st(match self.deref(v)? { V::N(_) => "number", V::S(_) => "string", V::B(_) => "boolean", V::U => "undefined", V::F(..) | V::Nat(..) => "function", _ => "object" }),
                    "-" => self.bin("*", v, V::N(-1.))?,
                    "~" => V::N(!int(self.num(&v)?) as f64),
                    _ => V::N(self.num(&v)?),
                }
            }
            E::Bin(",", a, b) => {
                self.ev(a, sc)?;
                self.ev(b, sc)?
            }
            E::Bin(op, a, b) => {
                let (a, b) = (self.ev(a, sc)?, self.ev(b, sc)?);
                self.bin(op, a, b)?
            }
            E::And(a, b) => { let v = self.ev(a, sc)?; if self.truthy(&v)? { self.ev(b, sc)? } else { v } }
            E::Or(a, b) => { let v = self.ev(a, sc)?; if self.truthy(&v)? { v } else { self.ev(b, sc)? } }
            E::Nul(a, b) => { let v = self.ev(a, sc)?; if matches!(v, V::U) { self.ev(b, sc)? } else { v } }
            E::Cond(c, a, b) => if self.truthy(&self.ev(c, sc)?)? { self.ev(a, sc)? } else { self.ev(b, sc)? },
            E::Set(l, Some(op @ ("&&" | "||" | "??")), r) => {
                let v = self.ev(l, sc)?;
                let go = match *op { "&&" => self.truthy(&v)?, "||" => !self.truthy(&v)?, _ => matches!(v, V::U) };
                if !go { return Ok(v) }
                let v = self.ev(r, sc)?;
                self.store(l, v.clone(), sc)?;
                v
            }
            E::Set(l, op, r) => {
                let mut v = self.ev(r, sc)?;
                if let Some(op) = op {
                    v = self.bin(op, self.ev(l, sc)?, v)?;
                }
                self.store(l, v.clone(), sc)?;
                v
            }
            E::Inc(l, d, pre) => {
                let o = self.num(&self.ev(l, sc)?)?;
                self.store(l, V::N(o + d), sc)?;
                V::N(if *pre { o + d } else { o })
            }
            E::Mem(o, k) => self.member(self.ev(o, sc)?, k)?,
            E::Idx(o, i) => {
                let (o, i) = (self.deref(self.ev(o, sc)?)?, self.deref(self.ev(i, sc)?)?);
                match (&o, &i) {
                    (V::A(a), V::N(n)) => if *n >= 0. { a.borrow().get(*n as usize).cloned().unwrap_or(V::U) } else { V::U },
                    (V::S(s), V::N(n)) => s.chars().nth(n.max(0.) as usize).map_or(V::U, |c| st(c.to_string())),
                    (V::N(_), V::N(n)) if *n == 0. => o,
                    (V::H(h), _) => self.h_index(h, &i)?,
                    _ => self.member(o, &self.text(&i)?)?,
                }
            }
            E::Call(f, a) => {
                if self.host.is_some() {
                    // `this` di dalam fungsi adalah benda tempat fungsi itu dipanggil.
                    let (this, f) = match &**f {
                        E::Mem(o, k) => { let o = self.ev(o, sc)?; (Some(o.clone()), self.member(o, k)?) }
                        E::Idx(o, _) => (Some(self.ev(o, sc)?), self.ev(f, sc)?),
                        f => (None, self.ev(f, sc)?),
                    };
                    let a = self.args(a, sc)?;
                    return self.call_with(f, this, a);
                }
                let f = self.ev(f, sc)?;
                let a = self.args(a, sc)?;
                self.call(f, a)?
            }
            E::Fun(f) => V::F(f.clone(), sc.clone()),
        })
    }
    fn store(&self, l: &E, v: V, sc: &Rc<Scope>) -> R<()> {
        match l {
            E::Var(n) => {
                if !sc.set(n, v.clone()) {
                    // Nama tanpa `var` di skrip menjadi milik seluruh skrip.
                    let mut sc = sc;
                    if self.host.is_some() { while let Some(u) = &sc.up { sc = u } }
                    sc.vars.borrow_mut().insert(n.clone(), v);
                }
                Ok(())
            }
            E::Idx(o, i) => match (self.ev(o, sc)?, self.ev(i, sc)?) {
                (V::A(a), i) => {
                    let i = self.num(&i)?;
                    if !(0. ..100_000.).contains(&i) {
                        return Err("Indeks larik di luar batas".into());
                    }
                    let mut a = a.borrow_mut();
                    if a.len() <= i as usize {
                        a.resize(i as usize + 1, V::U);
                    }
                    a[i as usize] = v;
                    Ok(())
                }
                (V::O(o), i) => {
                    o.borrow_mut().insert(self.text(&i)?, v);
                    Ok(())
                }
                (V::H(h), i) => self.h_set(&h, &self.text(&i)?, v),
                _ => Err("Tidak bisa menugaskan ke nilai ini".into()),
            },
            E::Mem(o, k) => match self.ev(o, sc)? {
                V::O(o) => {
                    o.borrow_mut().insert(k.clone(), v);
                    Ok(())
                }
                V::H(h) => self.h_set(&h, k, v),
                V::A(a) if k == "length" => { let n = self.num(&v)?.clamp(0., 1e6) as usize; a.borrow_mut().resize(n, V::U); Ok(()) }
                V::F(f, _) => { self.host.map(|h| h.own(&f)).ok_or("Fungsi tidak bisa diberi properti")?.borrow_mut().insert(k.clone(), v); Ok(()) }
                _ => Err(format!("Properti '{k}' hanya bisa dibaca")),
            },
            E::Arr(t) => {
                let l = self.list(v)?;
                for (i, t) in t.iter().enumerate() {
                    if let E::Spread(t) = t { return self.store(t, arr(l.into_iter().skip(i).collect()), sc) }
                    self.store(t, l.get(i).cloned().unwrap_or(V::U), sc)?;
                }
                Ok(())
            }
            _ => Err("Sasaran penugasan tidak valid".into()),
        }
    }
    fn bin(&self, op: &str, a: V, b: V) -> R<V> {
        let (a, b) = (self.deref(a)?, self.deref(b)?);
        let f = |x: f64, y: f64| match op { "+" => x + y, "-" => x - y, "*" => x * y, "/" => x / y, "%" => x % y, _ => x.powf(y) };
        Ok(match op {
            "==" | "!=" => V::B(self.same(&a, &b)? == (op == "==")),
            "&" | "|" | "^" | "<<" | ">>" | ">>>" => {
                let (x, y) = (int(self.num(&a)?), int(self.num(&b)?));
                let k = (y & 31) as u32;
                V::N(match op { "&" => (x & y) as f64, "|" => (x | y) as f64, "^" => (x ^ y) as f64, "<<" => x.wrapping_shl(k) as f64, ">>" => x.wrapping_shr(k) as f64, _ => (x as u32).wrapping_shr(k) as f64 })
            }
            "in" => match &b {
                V::O(o) => V::B(o.borrow().contains_key(&self.text(&a)?)),
                V::A(v) => { let i = self.num(&a)?; V::B(i >= 0. && i < v.borrow().len() as f64) }
                _ => return Err("'in' butuh objek atau larik".into()),
            },
            "instanceof" if self.host.is_some() => V::B(self.instance(&a, &b)),
            "instanceof" => V::B(match &b { V::Nat(n, None) => match &**n { "Array" => matches!(a, V::A(_)), "Object" => matches!(a, V::A(_) | V::O(_)), _ => false }, _ => false }),
            "<" | ">" | "<=" | ">=" => {
                if let (V::S(x), V::S(y)) = (&a, &b) {
                    return Ok(V::B(match op { "<" => x < y, ">" => x > y, "<=" => x <= y, _ => x >= y }));
                }
                let (x, y) = (self.num(&a)?, self.num(&b)?);
                V::B(match op { "<" => x < y, ">" => x > y, "<=" => x <= y, _ => x >= y })
            }
            "+" if matches!(a, V::S(_)) || matches!(b, V::S(_)) => st(self.text(&a)? + &self.text(&b)?),
            _ => match (&a, &b) {
                // Aritmetika vektor, seperti add/sub/mul/div.
                (V::A(_), V::A(_)) => {
                    let (x, y) = (self.vec(&a)?, self.vec(&b)?);
                    let n = x.len().max(y.len());
                    nums(&(0..n).map(|i| f(x.get(i).copied().unwrap_or(0.), y.get(i).copied().unwrap_or(0.))).collect::<Vec<_>>())
                }
                (V::A(_), _) => {
                    let (mut x, n) = (self.vec(&a)?, self.num(&b)?);
                    if matches!(op, "+" | "-") {
                        if let Some(q) = x.first_mut() { *q = f(*q, n) }
                    } else {
                        x.iter_mut().for_each(|q| *q = f(*q, n));
                    }
                    nums(&x)
                }
                (_, V::A(_)) => {
                    let (n, mut y) = (self.num(&a)?, self.vec(&b)?);
                    if matches!(op, "+" | "-") {
                        if let Some(q) = y.first_mut() { *q = f(n, *q) }
                    } else {
                        y.iter_mut().for_each(|q| *q = f(n, *q));
                    }
                    nums(&y)
                }
                _ => V::N(f(self.num(&a)?, self.num(&b)?)),
            },
        })
    }

    // ---------- Akses proyek ----------
    fn comp(&self, c: u64) -> R<&'a Comp> {
        if c == self.cid { Ok(self.e.comp) } else { self.e.proj.comp(c).ok_or_else(|| "Komposisi tidak ditemukan".into()) }
    }
    fn layer(&self, c: u64, l: u64) -> R<&'a Layer> {
        if c == self.cid && l == self.e.layer.id { return Ok(self.e.layer) }
        self.comp(c)?.layer(l).ok_or_else(|| "Layer tidak ditemukan".into())
    }
    fn prop(&self, c: u64, l: u64, p: u64) -> R<&'a Prop> {
        if p == self.e.prop.uid { return Ok(self.e.prop) }
        self.layer(c, l)?.root.find_prop(p).map(|x| x.1).ok_or_else(|| "Properti tidak ditemukan".into())
    }
    fn prop_value(&self, c: u64, l: u64, p: u64, t: f64) -> R<V> {
        let (cm, ly, pr) = (self.comp(c)?, self.layer(c, l)?, self.prop(c, l, p)?);
        if p == self.e.prop.uid {
            return Ok(self.from_value(pr.at(ly.local(t)), ly, &pr.key));
        }
        Ok(self.from_value(eval_prop_result(self.e.proj, cm, ly, pr, t)?, ly, &pr.key))
    }
    fn from_value(&self, v: Value, l: &Layer, key: &str) -> V {
        match v {
            Value::Num(n) => V::N(n),
            Value::Text(s) => st(s),
            Value::Path(p) => V::Path(Rc::new(p)),
            Value::V3(v) if !l.is_3d() && matches!(key, "position" | "scale" | "anchor") => nums(&v[..2]),
            v => nums(&v.comps()),
        }
    }
    fn me(&self) -> (u64, u64) {
        (self.cid, self.e.layer.id)
    }
    fn global(&self, n: &str) -> R<V> {
        let (c, l) = self.me();
        Ok(match n {
            "time" => V::N(self.t.get()),
            "value" => self.from_value(self.base.borrow().clone(), self.e.layer, &self.e.prop.key),
            "thisComp" => V::Comp(c),
            "colorDepth" => V::N(32.),
            "thisProject" => {
                let p = HOME.lock().map(|p| p.clone()).unwrap_or_default();
                let k = &self.e.proj.color;
                V::O(Rc::new(RefCell::new([("fullPath".to_string(), st(p.as_str())), ("bitsPerChannel".into(), V::N(32.)), ("linearBlending".into(), V::B(k.linear)), ("linearizeWorkingSpace".into(), V::B(k.linear)), ("workingSpace".into(), st("sRGB"))].into_iter().collect())))
            }
            "thisLayer" => V::Layer(c, l),
            "thisProperty" => V::Prop(c, l, self.e.prop.uid),
            "Math" => V::Math,
            "NaN" => V::N(f64::NAN),
            "Infinity" => V::N(f64::INFINITY),
            "undefined" | "null" => V::U,
            HOLE => return Err("Rantai '?.' tidak lengkap".into()),
            "textIndex" | "textTotal" | "selectorValue" => {
                let v = LETTER.get().ok_or_else(|| format!("'{n}' hanya ada di Amount pada animator teks"))?;
                V::N(v[match n { "textIndex" => 0, "textTotal" => 1, _ => 2 }])
            }
            "createPath" => V::Nat(n.into(), None),
            "points" | "inTangents" | "outTangents" | "isClosed" | "pointOnPath" | "tangentOnPath" | "normalOnPath" if matches!(self.e.prop.value, Value::Path(_)) => V::Nat(n.into(), Some(Box::new(V::Prop(c, l, self.e.prop.uid)))),
            "createStyle" | "getStyleAt" => V::Nat(n.into(), Some(Box::new(V::Prop(c, l, self.e.prop.uid)))),
            "style" if self.e.prop.key == "text" => return self.member(V::Prop(c, l, self.e.prop.uid), n),
            "propertyIndex" | "propertyGroup" => return self.member(V::Prop(c, l, self.e.prop.uid), n),
            n if PROP_FN.contains(&n) => V::Nat(n.into(), Some(Box::new(V::Prop(c, l, self.e.prop.uid)))),
            "numKeys" | "velocity" | "speed" => return self.member(V::Prop(c, l, self.e.prop.uid), n),
            "linear" | "ease" | "easeIn" | "easeOut" | "clamp" | "random" | "gaussRandom" | "seedRandom" | "noise" | "length" | "add" | "sub" | "mul" | "div" | "normalize" | "dot"
            | "cross" | "lookAt" | "degreesToRadians" | "radiansToDegrees" | "timeToFrames" | "framesToTime" | "timeToTimecode" | "posterizeTime" | "comp" | "parseInt" | "parseFloat"
            | "Number" | "String" | "Boolean" | "isNaN" | "isFinite" | "hslToRgb" | "rgbToHsl" | "hexToRgb" | "Array" | "Object" | "JSON" | "RegExp" | "Error" | "footage" | "timeToCurrentFormat"
            | "timeToFeetAndFrames" | "timeToNTSCTimecode" | "eval" => V::Nat(n.into(), None),
            _ => return self.member(V::Layer(c, l), n).map_err(|_| format!("'{n}' tidak dikenal")),
        })
    }
    fn find_in(&self, c: u64, l: u64, g: &'a Group, name: &str) -> Option<V> {
        let k = norm(name);
        let k = match k.as_str() {
            "anchorpoint" => "anchor", "rotationz" | "zrotation" => "rotation", "rotationx" => "rotationx", "sourcetext" => "text", "pointofinterest" => "target",
            "maskpath" => "path", "maskopacity" => "opacity", "maskfeather" => "feather", "maskexpansion" => "expansion", "audiolevels" => "level", "content" => "contents",
            "lighttransmission" => "transmit", "castsshadows" if g.kind == "material" => "cast", "castsshadows" => "shadows", "acceptsshadows" => "accept", "acceptslights" => "lights", "specularintensity" => "specular", "specularshininess" => "shininess",
            "materialoption" => "material", "cameraoption" => "camera", "lightoption" => "light", "geometryoption" => "geometry", "focusdistance" => "focus", "irisshape" => "iris", "irisrotation" => "irisrot", "irisroundness" => "irisround", "irisaspectratio" => "irisaspect", "irisdiffractionfringe" => "irisfringe", "highlightgain" => "hlgain", "highlightthreshold" => "hlth", "highlightsaturation" => "hlsat",
            "coneangle" => "cone", "conefeather" => "feather", "shadowdarkness" => "darkness", "shadowdiffusion" => "diffusion", "falloffradius" => "fradius", "falloffdistance" => "fdist", x => x,
        }.to_string();
        g.items.iter().find_map(|n| match n {
            Node::Prop(Prop { split: Some(s), .. }) if s.iter().any(|p| norm(&p.key) == k || prop_spec(&g.kind, &p.key).is_some_and(|x| norm(x.label) == k)) => s.iter().find(|p| norm(&p.key) == k || prop_spec(&g.kind, &p.key).is_some_and(|x| norm(x.label) == k)).map(|p| V::Prop(c, l, p.uid)),
            Node::Prop(p) if norm(&p.key) == k || prop_spec(&g.kind, &p.key).is_some_and(|s| norm(s.label) == k) => Some(V::Prop(c, l, p.uid)),
            Node::Group(x) if x.name == name || norm(&x.name) == k || norm(&x.kind) == k || group_spec(&x.kind).is_some_and(|s| norm(s.label) == k) => Some(V::Group(c, l, x.uid)),
            _ => None,
        })
    }
    fn child(&self, c: u64, l: u64, g: &'a Group, a: &V, what: &str) -> R<V> {
        if let V::N(n) = a {
            return match g.items.get((*n as usize).wrapping_sub(1)) {
                Some(Node::Group(g)) => Ok(V::Group(c, l, g.uid)),
                Some(Node::Prop(p)) => Ok(V::Prop(c, l, p.uid)),
                None => Err(format!("{what} nomor {} tidak ada", fmt(*n))),
            };
        }
        let s = self.text(a)?;
        self.find_in(c, l, g, &s).ok_or_else(|| format!("{what} '{s}' tidak ada"))
    }
    fn member(&self, o: V, k: &str) -> R<V> {
        let bad = |w: &str| Err(format!("{w} tidak punya '{k}'"));
        match &o {
            V::U => Err(format!("Tidak bisa membaca '{k}' dari undefined")),
            V::Nat(n, None) => Ok(match (&**n, k) {
                ("Number", "MAX_SAFE_INTEGER") => V::N(9_007_199_254_740_991.),
                ("Number", "EPSILON") => V::N(f64::EPSILON),
                _ if self.host.is_some() && script::constant(n) => st(format!("{n}.{k}")),
                _ => V::Nat(format!("{n}.{k}").into(), None),
            }),
            V::Foot(i) => {
                let f = self.e.proj.footage(*i).ok_or("Footage tidak ditemukan")?;
                Ok(match k {
                    "name" => st(self.e.proj.item(*i).map_or("", |i| &i.name)),
                    "width" => V::N(f.w as f64),
                    "height" => V::N(f.h as f64),
                    "duration" => V::N(f.dur),
                    "frameDuration" => V::N(if f.fps > 0. { 1. / f.fps } else { 0. }),
                    "pixelAspect" => V::N(f.interp.par),
                    "ntscDropFrame" => V::B(false),
                    _ => return bad("Footage"),
                })
            }
            V::Path(p) => match k {
                "isClosed" | "points" | "inTangents" | "outTangents" | "pointOnPath" | "tangentOnPath" | "normalOnPath" => { let _ = p; Ok(V::Nat(k.into(), Some(Box::new(o)))) }
                _ => bad("Path"),
            },
            V::Re(p) => Ok(match k { "global" => V::B(p.all), "source" => st(p.re.as_str()), "lastIndex" => V::N(p.last.get() as f64), _ => V::Nat(k.into(), Some(Box::new(o))) }),
            V::Style(c, l, p, m) => self.style_get(*c, *l, *p, m, k),
            V::Math => Ok(match k { "PI" => V::N(std::f64::consts::PI), "E" => V::N(std::f64::consts::E), "SQRT2" => V::N(std::f64::consts::SQRT_2), _ => V::Nat(k.into(), Some(Box::new(V::Math))) }),
            V::Comp(c) => {
                let m = self.comp(*c)?;
                Ok(match k {
                    "width" => V::N(m.w as f64),
                    "height" => V::N(m.h as f64),
                    "duration" => V::N(m.dur),
                    "frameDuration" => V::N(1. / m.fps),
                    "frameRate" => V::N(m.fps),
                    "numLayers" => V::N(m.layers.len() as f64),
                    "displayStartTime" => V::N(m.start as f64 / m.fps),
                    "displayStartFrame" => V::N(m.start as f64),
                    "shutterPhase" => V::N(m.phase),
                    "pixelAspect" => V::N(1.),
                    "ntscDropFrame" => V::B(m.drop),
                    "shutterAngle" => V::N(m.shutter),
                    "bgColor" => nums(&[m.bg[0], m.bg[1], m.bg[2], 1.]),
                    "name" => st(self.e.proj.item(*c).map_or("", |i| &i.name)),
                    "marker" => V::Marks(*c, 0),
                    "activeCamera" => m.layers.iter().find(|l| l.kind == LayerKind::Camera).map_or(V::U, |l| V::Layer(*c, l.id)),
                    "layer" | "layerByComment" => V::Nat(k.into(), Some(Box::new(o))),
                    _ => return bad("Komposisi"),
                })
            }
            V::Layer(c, l) => {
                let (cm, y) = (self.comp(*c)?, self.layer(*c, *l)?);
                let sz = self.e.proj.layer_size(cm, y);
                Ok(match k {
                    "index" => V::N(cm.index_of(*l).map_or(0., |i| i as f64 + 1.)),
                    "name" => st(&y.name),
                    "comment" => st(&y.note),
                    "inPoint" => V::N(y.tin),
                    "outPoint" => V::N(y.tout),
                    "startTime" => V::N(y.start),
                    "width" => V::N(sz[0]),
                    "height" => V::N(sz[1]),
                    "active" => V::B(y.visible && y.active(self.t.get())),
                    "enabled" => V::B(y.visible),
                    "hasParent" => V::B(y.parent.is_some()),
                    "parent" => y.parent.map_or(V::U, |p| V::Layer(*c, p)),
                    "marker" => V::Marks(*c, *l),
                    "time" => V::N(y.local(self.t.get())),
                    "hasTrackMatte" => V::B(y.matte.is_some()),
                    "threeDLayer" => V::B(y.is_3d()),
                    "hasVideo" => V::B(!matches!(y.kind, LayerKind::Camera | LayerKind::Light) && !matches!(y.kind, LayerKind::Item(i) if self.e.proj.footage(i).is_some_and(|f| f.w == 0))),
                    "hasAudio" | "audioActive" => V::B(matches!(y.kind, LayerKind::Item(i) if self.e.proj.footage(i).is_some_and(|f| f.has_audio) || self.e.proj.comp(i).is_some()) && (k == "hasAudio" || y.active(self.t.get()))),
                    "source" => match y.kind { LayerKind::Item(i) if self.e.proj.comp(i).is_some() => V::Comp(i), LayerKind::Item(i) if self.e.proj.footage(i).is_some() => V::Foot(i), _ => V::U },
                    "effect" | "mask" | "content" | "toComp" | "toWorld" | "toCompVec" | "toWorldVec" | "fromCompVec" | "fromComp" | "fromWorld" | "fromWorldVec" | "fromCompToSurface" | "sourceTime" | "sourceRectAtTime" | "sampleImage" => V::Nat(k.into(), Some(Box::new(o))),
                    "timeRemap" => y.root.child("remap").and_then(|g| g.prop("time")).map_or(V::U, |p| V::Prop(*c, *l, p.uid)),
                    _ => match self.find_in(*c, *l, &y.root, k).or_else(|| y.root.groups().filter(|g| matches!(g.kind.as_str(), "transform" | "camera" | "light" | "audio" | "material")).find_map(|g| self.find_in(*c, *l, g, k))) {
                        Some(v) => v,
                        None => return bad("Layer"),
                    },
                })
            }
            V::Group(c, l, g) => {
                let y = self.layer(*c, *l)?;
                let g = y.root.find_group(*g).ok_or("Grup hilang")?;
                Ok(match k {
                    "name" => st(&g.name),
                    "active" | "enabled" => V::B(g.enabled),
                    "numProperties" => V::N(g.items.len() as f64),
                    "param" | "content" | "property" => V::Nat("param".into(), Some(Box::new(o))),
                    "propertyIndex" => V::N(up(&y.root, g.uid).last().map_or(0., |u| u.1 as f64 + 1.)),
                    "propertyGroup" => V::Nat(k.into(), Some(Box::new(o))),
                    _ => match self.find_in(*c, *l, g, k) { Some(v) => v, None => return bad(&g.name) },
                })
            }
            V::Prop(c, l, p) => {
                let (y, pr) = (self.layer(*c, *l)?, self.prop(*c, *l, *p)?);
                Ok(match k {
                    "value" => self.deref(o)?,
                    "numKeys" => V::N(pr.keys.len() as f64),
                    "name" => st(&pr.key),
                    "velocity" => return self.velocity(*c, *l, *p, self.t.get()),
                    "speed" => V::N(self.vec(&self.velocity(*c, *l, *p, self.t.get())?)?.iter().map(|x| x * x).sum::<f64>().sqrt()),
                    "propertyIndex" => V::N(up(&y.root, *p).last().map_or(0., |u| u.1 as f64 + 1.)),
                    "propertyGroup" => V::Nat(k.into(), Some(Box::new(o))),
                    "style" if pr.key == "text" => V::Style(*c, *l, *p, Default::default()),
                    "getStyleAt" | "createStyle" if pr.key == "text" => V::Nat(k.into(), Some(Box::new(o))),
                    "isClosed" | "points" | "inTangents" | "outTangents" | "pointOnPath" | "tangentOnPath" | "normalOnPath" | "createPath" if matches!(pr.value, Value::Path(_)) => V::Nat(k.into(), Some(Box::new(o))),
                    k if PROP_FN.contains(&k) => V::Nat(k.into(), Some(Box::new(o))),
                    _ => {
                        return self.member(self.deref(o)?, k);
                    }
                })
            }
            V::Marks(c, l) => match k {
                "numKeys" => Ok(V::N(self.marks(*c, *l)?.len() as f64)),
                "key" | "nearestKey" => Ok(V::Nat(k.into(), Some(Box::new(o)))),
                _ => bad("Marker"),
            },
            V::O(m) => { let v = m.borrow().get(k).cloned(); Ok(match v { Some(v) => v, None if self.host.is_some() && matches!(k, "hasOwnProperty" | "toString") => V::Nat(k.into(), Some(Box::new(o.clone()))), None => V::U }) }
            V::H(h) => self.h_get(h, k),
            V::F(f, _) => match self.host {
                Some(h) => { let v = h.own(f).borrow().get(k).cloned(); Ok(match v { Some(v) => v, None if k == "prototype" => { let p = obj([]); h.own(f).borrow_mut().insert(k.into(), p.clone()); p } None if matches!(k, "call" | "apply") => V::Nat(k.into(), Some(Box::new(o.clone()))), None => V::U }) }
                None => bad("Fungsi"),
            },
            V::S(s) if k == "length" => Ok(V::N(s.chars().count() as f64)),
            V::A(a) if k == "length" => Ok(V::N(a.borrow().len() as f64)),
            V::S(_) | V::A(_) | V::N(_) => Ok(V::Nat(k.into(), Some(Box::new(o)))),
            _ => bad("Nilai ini"),
        }
    }
    fn marks(&self, c: u64, l: u64) -> R<Vec<(f64, String, f64, f64)>> {
        Ok(if l == 0 {
            self.comp(c)?.markers.iter().map(|m| (m.t, m.text.clone(), m.dur, m.color as f64)).collect()
        } else {
            let y = self.layer(c, l)?;
            y.markers.iter().map(|m| (y.to_comp(m.t), m.text.clone(), m.dur * (y.stretch / 100.).abs(), m.color as f64)).collect()
        })
    }
    fn velocity(&self, c: u64, l: u64, p: u64, t: f64) -> R<V> {
        let h = 0.001;
        let d = self.bin("-", self.prop_value(c, l, p, t + h)?, self.prop_value(c, l, p, t - h)?)?;
        self.bin("/", d, V::N(2. * h))
    }
    fn call(&self, f: V, a: Vec<V>) -> R<V> { self.call_with(f, None, a) }
    fn call_with(&self, f: V, this: Option<V>, a: Vec<V>) -> R<V> {
        match f {
            V::H(h) => self.h_call(&h, &a),
            V::Nat(n, Some(o)) if matches!(*o, V::H(_)) => { let V::H(h) = *o else { return Ok(V::U) }; self.h_method(&h, &n, &a) }
            V::Nat(n, Some(o)) if self.host.is_some() && matches!(*o, V::F(..) | V::O(_)) => self.own_method(*o, &n, a),
            V::Nat(n, None) if self.host.is_some() => match self.host_func(&n, &a)? { Some(v) => Ok(v), None => self.func(&n, &a) },
            V::F(f, up) => {
                if DEPTH.get() > DEEP.get() {
                    return Err("Rekursi terlalu dalam".into());
                }
                let sc = Rc::new(Scope { vars: Default::default(), up: Some(up) });
                if self.host.is_some() {
                    let mut v = sc.vars.borrow_mut();
                    if let Some(t) = this { v.insert("this".into(), t); }
                    v.insert("arguments".into(), arr(a.clone()));
                }
                for (i, (n, d)) in f.params.iter().enumerate() {
                    let v = match (a.get(i), d) { (Some(v), _) if !matches!(v, V::U) => v.clone(), (_, Some(d)) => self.ev(d, &sc)?, _ => V::U };
                    self.bind(n, v, &sc)?;
                }
                if let Some(p) = &f.rest { self.bind(p, arr(a.iter().skip(f.params.len()).cloned().collect()), &sc)? }
                DEPTH.set(DEPTH.get() + 1);
                let r = self.block(&f.body, &sc, &mut V::U);
                DEPTH.set(DEPTH.get() - 1);
                Ok(match r? { Flow::Ret(v) => v, _ => V::U })
            }
            V::Nat(n, None) => self.func(&n, &a),
            V::Nat(n, Some(o)) => self.method(*o, &n, &a),
            V::Group(c, l, g) => {
                let y = self.layer(c, l)?;
                self.child(c, l, y.root.find_group(g).ok_or("Grup hilang")?, &self.arg(&a, 0)?, "Properti")
            }
            V::Layer(c, l) => {
                let y = self.layer(c, l)?;
                self.child(c, l, &y.root, &self.arg(&a, 0)?, "Properti").or_else(|_| self.member(V::Layer(c, l), &self.text(&self.arg(&a, 0)?)?))
            }
            _ => Err("Nilai ini bukan fungsi".into()),
        }
    }
    fn arg(&self, a: &[V], i: usize) -> R<V> {
        a.get(i).cloned().map_or(Ok(V::U), |v| self.deref(v))
    }
    fn n(&self, a: &[V], i: usize, d: f64) -> R<f64> {
        match a.get(i) { None | Some(V::U) => Ok(d), Some(v) => self.num(v) }
    }
    fn rand(&self) -> f64 {
        self.calls.set(self.calls.get() + 1);
        rnd(self.seed.get(), self.calls.get())
    }
    fn func(&self, f: &str, a: &[V]) -> R<V> {
        let fps = self.e.comp.fps;
        Ok(match f {
            "linear" | "ease" | "easeIn" | "easeOut" => {
                let t = self.n(a, 0, 0.)?;
                let (lo, hi, v1, v2) = if a.len() <= 3 { (0., 1., self.arg(a, 1)?, self.arg(a, 2)?) } else { (self.n(a, 1, 0.)?, self.n(a, 2, 1.)?, self.arg(a, 3)?, self.arg(a, 4)?) };
                let mut x = if (hi - lo).abs() < 1e-12 { if t < lo { 0. } else { 1. } } else { ((t - lo) / (hi - lo)).clamp(0., 1.) };
                x = match f { "ease" => x * x * (3. - 2. * x), "easeIn" => x * x, "easeOut" => 1. - (1. - x) * (1. - x), _ => x };
                let d = self.bin("-", v2, v1.clone())?;
                self.bin("+", v1, self.bin("*", d, V::N(x))?)?
            }
            "clamp" => {
                let (v, lo, hi) = (self.vec(&self.arg(a, 0)?)?, self.n(a, 1, 0.)?, self.n(a, 2, 1.)?);
                let r: Vec<f64> = v.iter().map(|x| x.max(lo.min(hi)).min(lo.max(hi))).collect();
                if matches!(self.arg(a, 0)?, V::A(_)) { nums(&r) } else { V::N(r[0]) }
            }
            "seedRandom" => {
                let tl = a.get(1).map_or(Ok(false), |v| self.truthy(v))?;
                let s = hash(self.n(a, 0, 0.)? as i64 as u64) ^ hash(self.e.layer.id);
                self.seed.set(if tl { s } else { s ^ hash(self.t.get().to_bits()) });
                self.calls.set(if tl { 0 } else { 1 << 32 });
                V::U
            }
            "random" | "gaussRandom" => {
                if self.calls.get() == 0 && self.seed.get() == (hash(self.e.layer.id) ^ self.e.prop.key.bytes().fold(7, |a, b| hash(a ^ b as u64))) {
                    self.seed.set(self.seed.get() ^ hash(self.t.get().to_bits()));
                }
                let one = || if f == "random" { self.rand() } else { let (u, v) = (self.rand().max(1e-12), self.rand()); 0.5 + (-2. * u.ln()).sqrt() * (v * std::f64::consts::TAU).cos() / 6. };
                let (lo, hi) = match a.len() { 0 => return Ok(V::N(one())), 1 => (None, self.arg(a, 0)?), _ => (Some(self.arg(a, 0)?), self.arg(a, 1)?) };
                let h = self.vec(&hi)?;
                let l = lo.map_or(Ok(vec![0.; h.len()]), |l| self.vec(&l))?;
                let r: Vec<f64> = h.iter().enumerate().map(|(i, h)| { let l = l.get(i).copied().unwrap_or(0.); l + (h - l) * one() }).collect();
                if matches!(hi, V::A(_)) { nums(&r) } else { V::N(r[0]) }
            }
            "noise" => {
                let v = self.vec(&self.arg(a, 0)?)?;
                let g = |i: usize| v.get(i).copied().unwrap_or(0.) as f32;
                V::N(crate::noise::noise3(g(0), g(1), g(2), 11) as f64)
            }
            "add" => self.bin("+", self.arg(a, 0)?, self.arg(a, 1)?)?,
            "sub" => self.bin("-", self.arg(a, 0)?, self.arg(a, 1)?)?,
            "mul" => self.bin("*", self.arg(a, 0)?, self.arg(a, 1)?)?,
            "div" => self.bin("/", self.arg(a, 0)?, self.arg(a, 1)?)?,
            "length" => {
                let mut v = self.vec(&self.arg(a, 0)?)?;
                if a.len() > 1 {
                    v = self.vec(&self.bin("-", nums(&v), self.arg(a, 1)?)?)?;
                }
                V::N(v.iter().map(|x| x * x).sum::<f64>().sqrt())
            }
            "normalize" => {
                let v = self.vec(&self.arg(a, 0)?)?;
                let l = v.iter().map(|x| x * x).sum::<f64>().sqrt();
                nums(&v.iter().map(|x| if l > 0. { x / l } else { 0. }).collect::<Vec<_>>())
            }
            "dot" => V::N(self.vec(&self.arg(a, 0)?)?.iter().zip(self.vec(&self.arg(a, 1)?)?).map(|(x, y)| x * y).sum()),
            "cross" => {
                let g = |v: Vec<f64>| [v.first().copied().unwrap_or(0.), v.get(1).copied().unwrap_or(0.), v.get(2).copied().unwrap_or(0.)];
                let (x, y) = (g(self.vec(&self.arg(a, 0)?)?), g(self.vec(&self.arg(a, 1)?)?));
                nums(&[x[1] * y[2] - x[2] * y[1], x[2] * y[0] - x[0] * y[2], x[0] * y[1] - x[1] * y[0]])
            }
            "lookAt" => {
                let d = self.vec(&self.bin("-", self.arg(a, 1)?, self.arg(a, 0)?)?)?;
                let g = |i: usize| d.get(i).copied().unwrap_or(0.);
                nums(&[(-g(1)).atan2(g(0).hypot(g(2))).to_degrees(), g(0).atan2(g(2)).to_degrees(), 0.])
            }
            "degreesToRadians" => V::N(self.n(a, 0, 0.)?.to_radians()),
            "radiansToDegrees" => V::N(self.n(a, 0, 0.)?.to_degrees()),
            "timeToFrames" => V::N((self.n(a, 0, self.t.get())? * self.n(a, 1, fps)? + 1e-6).floor()),
            "framesToTime" => V::N(self.n(a, 0, 0.)? / self.n(a, 1, fps)?),
            "eval" => match self.arg(a, 0)? {
                V::S(s) => { if DEPTH.get() > MAX_DEPTH { return Err("Rekursi terlalu dalam".into()) } DEPTH.set(DEPTH.get() + 2); let r = compiled(&s).and_then(|p| self.program(&p)); DEPTH.set(DEPTH.get() - 2); r? }
                v => v,
            },
            "timeToTimecode" => st(self.e.comp.timecode(self.n(a, 0, self.t.get())?)),
            // Sisa ekspresi melihat waktu yang dibulatkan, termasuk `value` dan `wiggle`.
            "posterizeTime" => {
                let r = self.n(a, 0, fps)?.max(1e-3);
                let t = (self.t.get() * r + 1e-9).floor() / r;
                self.t.set(t);
                *self.base.borrow_mut() = self.e.prop.at(self.e.layer.local(t));
                V::N(t)
            }
            "comp" => {
                let s = self.text(&self.arg(a, 0)?)?;
                self.e.proj.comps().find(|c| c.1 == s).map(|c| V::Comp(c.0)).ok_or(format!("Komposisi '{s}' tidak ada"))?
            }
            "parseInt" | "parseFloat" | "Number" => {
                let s = self.text(&self.arg(a, 0)?)?;
                let s = s.trim();
                let k = s.char_indices().take_while(|(i, c)| c.is_ascii_digit() || (*c == '.' && f != "parseInt") || (*i == 0 && matches!(c, '-' | '+'))).count();
                V::N(s[..k].parse().unwrap_or(f64::NAN))
            }
            "String" => st(self.text(&self.arg(a, 0)?)?),
            "isNaN" => V::B(self.n(a, 0, f64::NAN)?.is_nan()),
            "hslToRgb" | "rgbToHsl" => {
                let mut v = self.vec(&self.arg(a, 0)?)?;
                v.resize(4, 1.);
                let r = if f == "hslToRgb" { hsl_to_rgb(v[0], v[1], v[2]) } else { rgb_to_hsl(v[0], v[1], v[2]) };
                nums(&[r[0], r[1], r[2], v[3]])
            }
            "hexToRgb" => {
                let s = self.text(&self.arg(a, 0)?)?;
                let s = s.trim().trim_start_matches('#').trim_start_matches("0x");
                let n = u32::from_str_radix(s, 16).map_err(|_| format!("Warna '{s}' tidak valid"))?;
                let g = |k: u32| (n >> k & 255) as f64 / 255.;
                if s.len() == 8 { nums(&[g(24), g(16), g(8), g(0)]) } else { nums(&[g(16), g(8), g(0), 1.]) }
            }
            "timeToCurrentFormat" | "timeToNTSCTimecode" => st(self.e.comp.timecode(self.n(a, 0, self.t.get())?)),
            "timeToFeetAndFrames" => { let n = (self.n(a, 0, self.t.get())? * self.n(a, 1, fps)? + 1e-6).floor() as i64; st(format!("{}+{:02}", n / 16, n % 16)) }
            "footage" => {
                let s = self.text(&self.arg(a, 0)?)?;
                self.e.proj.items.iter().find(|i| i.name == s && matches!(i.kind, ItemKind::Footage(_))).map(|i| V::Foot(i.id)).ok_or(format!("Footage '{s}' tidak ada"))?
            }
            "createPath" => {
                let g = |i: usize| -> R<Vec<[f64; 2]>> { match self.arg(a, i)? { V::U => Ok(vec![]), v => self.list(v)?.iter().map(|p| { let p = self.vec(p)?; Ok([p.first().copied().unwrap_or(0.), p.get(1).copied().unwrap_or(0.)]) }).collect() } };
                let (p, i, o) = (if a.is_empty() { vec![[0., 0.], [100., 0.], [100., 100.], [0., 100.]] } else { g(0)? }, g(1)?, g(2)?);
                let z = |v: &[[f64; 2]], k: usize| v.get(k).copied().unwrap_or([0.; 2]);
                if p.len() > 20_000 || p.iter().chain(&i).chain(&o).flatten().any(|v| !v.is_finite()) { return Err("Titik path tidak valid".into()) }
                V::Path(Rc::new(BPath { pts: p.iter().enumerate().map(|(k, p)| BPt { p: *p, i: z(&i, k), o: z(&o, k) }).collect(), closed: a.get(3).map_or(Ok(true), |v| self.truthy(v))? }))
            }
            "Boolean" => V::B(self.truthy(&self.arg(a, 0)?)?),
            "isFinite" | "Number.isFinite" => V::B(self.num(&self.arg(a, 0)?).is_ok_and(f64::is_finite)),
            "Number.isInteger" => V::B(matches!(self.arg(a, 0)?, V::N(n) if n.fract() == 0.)),
            "Number.isNaN" => V::B(matches!(self.arg(a, 0)?, V::N(n) if n.is_nan())),
            "Number.parseInt" => return self.func("parseInt", a),
            "Number.parseFloat" => return self.func("parseFloat", a),
            "String.fromCharCode" | "String.fromCodePoint" => st(a.iter().map(|x| Ok(char::from_u32(self.num(x)? as u32).unwrap_or('\u{fffd}'))).collect::<R<String>>()?),
            "Error" => obj([("message", st(self.text(&self.arg(a, 0)?)?)), ("name", st("Error"))]),
            "RegExp" => return self.pattern(&self.text(&self.arg(a, 0)?)?, &if a.len() > 1 { self.text(&a[1])? } else { String::new() }),
            "Array" if a.len() == 1 && matches!(a[0], V::N(_)) => arr(vec![V::U; self.n(a, 0, 0.)?.clamp(0., 100_000.) as usize]),
            "Array" | "Array.of" => arr(a.to_vec()),
            "Array.isArray" => V::B(matches!(self.arg(a, 0)?, V::A(_))),
            "Array.from" => {
                let v = match self.arg(a, 0)? { V::O(o) => { let n = match o.borrow().get("length") { Some(n) => self.num(n)?, None => 0. }; vec![V::U; n.clamp(0., 100_000.) as usize] } v => self.list(v)? };
                match a.get(1) { None => arr(v), Some(f) => arr(v.into_iter().enumerate().map(|(i, x)| self.call(f.clone(), vec![x, V::N(i as f64)])).collect::<R<_>>()?) }
            }
            "Object.keys" | "Object.values" | "Object.entries" => {
                let m: Vec<(String, V)> = match self.arg(a, 0)? { V::O(o) => o.borrow().iter().map(|(k, v)| (k.clone(), v.clone())).collect(), V::A(v) => v.borrow().iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(), _ => return Err(format!("{f} butuh objek")) };
                arr(m.into_iter().map(|(k, v)| match f { "Object.keys" => st(k), "Object.values" => v, _ => arr(vec![st(k), v]) }).collect())
            }
            "Object.assign" => {
                let V::O(o) = self.arg(a, 0)? else { return Err("Object.assign butuh objek".into()) };
                for x in &a[1..] { if let V::O(x) = self.deref(x.clone())? { if !Rc::ptr_eq(&x, &o) { o.borrow_mut().extend(x.borrow().iter().map(|(k, v)| (k.clone(), v.clone()))) } } }
                V::O(o)
            }
            "JSON.parse" => from_json(&serde_json::from_str(&self.text(&self.arg(a, 0)?)?).map_err(|e| format!("JSON tidak valid: {e}"))?),
            "JSON.stringify" => st(self.json(&self.arg(a, 0)?, 0)?.to_string()),
            _ => return Err(format!("Fungsi '{f}' tidak dikenal")),
        })
    }
    fn method(&self, o: V, f: &str, a: &[V]) -> R<V> {
        match &o {
            V::Math => {
                let (x, y) = (self.n(a, 0, f64::NAN)?, self.n(a, 1, f64::NAN)?);
                Ok(V::N(match f {
                    "sin" => x.sin(), "cos" => x.cos(), "tan" => x.tan(), "asin" => x.asin(), "acos" => x.acos(), "atan" => x.atan(), "atan2" => x.atan2(y),
                    "abs" => x.abs(), "floor" => x.floor(), "ceil" => x.ceil(), "round" => (x + 0.5).floor(), "trunc" => x.trunc(), "sqrt" => x.sqrt(), "cbrt" => x.cbrt(),
                    "exp" => x.exp(), "log" => x.ln(), "log2" => x.log2(), "log10" => x.log10(), "pow" => x.powf(y), "hypot" => x.hypot(y),
                    "sign" => if x == 0. { 0. } else { x.signum() }, "random" => return self.func("random", &[]),
                    "min" | "max" => {
                        let v = a.iter().map(|x| self.num(x)).collect::<R<Vec<_>>>()?;
                        if f == "min" { v.into_iter().fold(f64::INFINITY, f64::min) } else { v.into_iter().fold(f64::NEG_INFINITY, f64::max) }
                    }
                    _ => return Err(format!("Math.{f} tidak dikenal")),
                }))
            }
            V::Comp(c) => {
                let m = self.comp(*c)?;
                let l = match self.arg(a, 0)? {
                    V::N(n) => m.layers.get((n as usize).wrapping_sub(1)),
                    V::Layer(_, i) => m.index_of(i).and_then(|i| m.layers.get((i as f64 + self.n(a, 1, 0.).unwrap_or(0.)) as usize)),
                    v => { let s = self.text(&v)?; m.layers.iter().find(|l| if f == "layerByComment" { l.note == s } else { l.name == s }) }
                };
                l.map(|l| V::Layer(*c, l.id)).ok_or(format!("Layer '{}' tidak ada", self.text(&self.arg(a, 0)?)?))
            }
            V::Layer(c, l) => {
                let (cm, y) = (self.comp(*c)?, self.layer(*c, *l)?);
                let _own = Plain::new(self.e.prop.uid);
                let grp = |k: &str| y.root.child(k).ok_or(format!("Layer tidak punya {k}"));
                match f {
                    "effect" => self.child(*c, *l, grp("effects")?, &self.arg(a, 0)?, "Efek"),
                    "essentialProperty" => self.child(*c, *l, grp(crate::essential::KIND)?, &self.arg(a, 0)?, "Essential Property"),
                    "mask" => self.child(*c, *l, grp("masks")?, &self.arg(a, 0)?, "Mask"),
                    "content" => self.child(*c, *l, grp("contents")?, &self.arg(a, 0)?, "Isi"),
                    "sampleImage" => {
                        let p = self.vec(&self.arg(a, 0)?)?;
                        let r = match a.get(1) { Some(v) => self.vec(v)?, None => vec![0.5, 0.5] };
                        let post = a.get(2).is_none_or(|v| !matches!(v, V::B(false)));
                        let t = self.n(a, 3, self.t.get())?;
                        let f = SAMPLER.get().ok_or("sampleImage belum tersedia di sini")?;
                        // Layer yang membaca dirinya sendiri tidak boleh berputar tanpa akhir.
                        if SAMPLING.with(|s| s.replace(true)) { return Ok(nums(&[0.; 4])) }
                        struct Off;
                        impl Drop for Off { fn drop(&mut self) { SAMPLING.with(|s| s.set(false)) } }
                        let _off = Off;
                        Ok(nums(&f(self.e.proj, *c, *l, [p.first().copied().unwrap_or(0.), p.get(1).copied().unwrap_or(0.)], [r.first().copied().unwrap_or(0.5), r.get(1).copied().unwrap_or(0.5)], post, t)))
                    }
                    "sourceRectAtTime" => {
                        let t = self.n(a, 0, self.t.get())?;
                        let s = self.e.proj.layer_size(cm, y);
                        let b = match y.kind { LayerKind::Text | LayerKind::Shape => BOUNDS.get().and_then(|f| f(self.e.proj, *c, *l, t)).unwrap_or([0.; 4]), _ => [0., 0., s[0], s[1]] };
                        Ok(obj([("left", V::N(b[0])), ("top", V::N(b[1])), ("width", V::N(b[2])), ("height", V::N(b[3]))]))
                    }
                    "sourceTime" => Ok(V::N(y.local(self.n(a, 0, self.t.get())?))),
                    "fromWorld" | "fromWorldVec" | "toWorldVec" => {
                        let mut p = self.vec(&self.arg(a, 0)?)?;
                        p.resize(3, 0.);
                        let m = layer_matrix(self.e.proj, cm, y, self.n(a, 1, self.t.get())?);
                        let p = glam::DVec3::new(p[0], p[1], p[2]);
                        if f != "toWorldVec" && m.determinant().abs() < 1e-12 { return Err("Skala layer nol".into()) }
                        Ok(nums(&match f { "fromWorld" => m.inverse().transform_point3(p), "toWorldVec" => m.transform_vector3(p), _ => m.inverse().transform_vector3(p) }.to_array()))
                    }
                    "fromCompVec" => {
                        let t = self.n(a, 1, self.t.get())?;
                        let p = self.vec(&self.arg(a, 0)?)?;
                        let z = self.method(o.clone(), "toComp", &[nums(&[0., 0., 0.]), V::N(t)]).and_then(|v| self.vec(&v))?;
                        let q = self.method(o.clone(), "fromComp", &[nums(&[z[0] + p.first().copied().unwrap_or(0.), z[1] + p.get(1).copied().unwrap_or(0.)]), V::N(t)]);
                        q
                    }
                    "toCompVec" => {
                        let t = self.n(a, 1, self.t.get())?;
                        let mut p = self.vec(&self.arg(a, 0)?)?;
                        p.resize(3, 0.);
                        let g = |p| layer_to_comp(self.e.proj, cm, y, t, p).ok_or("Titik di belakang kamera");
                        let (q, z) = (g([p[0], p[1], p[2]])?, g([0.; 3])?);
                        Ok(nums(&[q[0] - z[0], q[1] - z[1]]))
                    }
                    "fromComp" | "fromCompToSurface" => {
                        // Titik di permukaan layer yang jatuh di titik komposisi itu, dicari dengan metode Newton.
                        let (w, t) = (self.vec(&self.arg(a, 0)?)?, self.n(a, 1, self.t.get())?);
                        let w = [w.first().copied().unwrap_or(0.), w.get(1).copied().unwrap_or(0.)];
                        let g = |p: [f64; 2]| layer_to_comp(self.e.proj, cm, y, t, [p[0], p[1], 0.]).ok_or("Titik di belakang kamera");
                        let mut p = [0.; 2];
                        for _ in 0..16 {
                            let (q, u, v) = (g(p)?, g([p[0] + 0.5, p[1]])?, g([p[0], p[1] + 0.5])?);
                            let (a, c, b, d) = ((u[0] - q[0]) * 2., (u[1] - q[1]) * 2., (v[0] - q[0]) * 2., (v[1] - q[1]) * 2.);
                            let (e, k) = ([w[0] - q[0], w[1] - q[1]], a * d - b * c);
                            if k.abs() < 1e-12 { return Err("Layer terlihat tepat menyamping".into()) }
                            p = [p[0] + (d * e[0] - b * e[1]) / k, p[1] + (a * e[1] - c * e[0]) / k];
                            if e[0].hypot(e[1]) < 1e-9 { break }
                        }
                        Ok(nums(&if y.is_3d() { vec![p[0], p[1], 0.] } else { p.to_vec() }))
                    }
                    _ => {
                        let mut p = self.vec(&self.arg(a, 0)?)?;
                        p.resize(3, 0.);
                        let (p, t) = ([p[0], p[1], p[2]], self.n(a, 1, self.t.get())?);
                        if f == "toWorld" {
                            return Ok(nums(&layer_matrix(self.e.proj, cm, y, t).transform_point3(p.into()).to_array()));
                        }
                        layer_to_comp(self.e.proj, cm, y, t, p).map(|v| nums(&v)).ok_or("Titik di belakang kamera".into())
                    }
                }
            }
            V::Group(c, l, u) if f == "propertyGroup" => self.above(*c, *l, *u, self.n(a, 0, 1.)?),
            V::Prop(c, l, u) if f == "propertyGroup" => self.above(*c, *l, *u, self.n(a, 0, 1.)?),
            V::Prop(c, l, p) if matches!(f, "createStyle" | "getStyleAt") => Ok(V::Style(*c, *l, *p, Default::default())),
            V::Prop(..) if f == "createPath" => self.func(f, a),
            V::Prop(c, l, p) if matches!(f, "isClosed" | "points" | "inTangents" | "outTangents" | "pointOnPath" | "tangentOnPath" | "normalOnPath") => {
                let t = self.n(a, if f.ends_with("OnPath") { 1 } else { 0 }, self.t.get())?;
                match self.prop_value(*c, *l, *p, t)? { V::Path(p) => self.path_method(&p, f, a), _ => Err(format!("Properti tidak punya '{f}'")) }
            }
            V::Path(p) => self.path_method(p, f, a),
            V::Style(c, l, p, m) => self.style_set(*c, *l, *p, m, f, a),
            V::Re(p) => {
                let s = self.text(&self.arg(a, 0)?)?;
                let from = if p.all && p.last.get() <= s.len() && s.is_char_boundary(p.last.get()) { p.last.get() } else { 0 };
                let m = p.re.captures_at(&s, from);
                if p.all { p.last.set(m.as_ref().map_or(0, |m| m.get(0).map_or(0, |m| m.end().max(m.start() + 1)))) }
                match f { "test" => Ok(V::B(m.is_some())), "exec" => Ok(m.map_or(V::U, |m| caps(&m))), _ => Err(format!("Pola tidak punya '{f}'")) }
            }
            V::Group(..) => self.call(o, a.to_vec()),
            V::Prop(c, l, p) => self.prop_method((*c, *l, *p), f, a),
            V::Marks(c, l) => {
                let m = self.marks(*c, *l)?;
                let i = if let ("key", V::S(s)) = (f, self.arg(a, 0)?) { 1 + m.iter().position(|m| m.1 == *s).ok_or("Marker tidak ada")? } else if f == "key" { self.n(a, 0, 1.)? as usize } else { let t = self.n(a, 0, self.t.get())?; 1 + (0..m.len()).min_by(|x, y| (m[*x].0 - t).abs().total_cmp(&(m[*y].0 - t).abs())).unwrap_or(0) };
                let k = m.get(i.wrapping_sub(1)).ok_or("Marker tidak ada")?;
                Ok(V::O(Rc::new(RefCell::new([("time".to_string(), V::N(k.0)), ("comment".into(), st(&k.1)), ("name".into(), st(&k.1)), ("duration".into(), V::N(k.2)), ("index".into(), V::N(i as f64)), ("chapter".into(), st("")), ("url".into(), st("")), ("frameTarget".into(), st("")), ("cuePointName".into(), st("")), ("eventCuePoint".into(), V::B(false)), ("protectedRegion".into(), V::B(false)), ("label".into(), V::N(k.3)), ("parameters".into(), V::O(Default::default()))].into_iter().collect()))))
            }
            V::N(n) => match f {
                "toFixed" => Ok(st(format!("{:.*}", self.n(a, 0, 0.)?.clamp(0., 20.) as usize, n))),
                "toString" => { let r = self.n(a, 0, 10.)?; Ok(st(if r != 10. && (2. ..=36.).contains(&r) { radix(*n, r as u64) } else { fmt(*n) })) }
                "toPrecision" => { let p = self.n(a, 0, 6.)?.clamp(1., 21.); let d = if *n == 0. { 0. } else { n.abs().log10().floor() }; Ok(st(format!("{:.*}", (p - 1. - d).clamp(0., 20.) as usize, n))) }
                "toLocaleString" => {
                    let l = match self.arg(a, 0)? { V::U => "en".to_string(), v => self.text(&v)?.to_lowercase() };
                    let o = self.arg(a, 1)?;
                    let g = |k: &str| -> R<Option<f64>> { match &o { V::O(o) => o.borrow().get(k).map(|v| self.num(v)).transpose(), _ => Ok(None) } };
                    let lo = g("minimumFractionDigits")?.unwrap_or(0.).clamp(0., 20.) as usize;
                    let hi = g("maximumFractionDigits")?.unwrap_or(3.).clamp(0., 20.).max(lo as f64) as usize;
                    Ok(st(local(*n, &l, lo, hi, g("useGrouping")? != Some(0.))))
                }
                _ => Err(format!("Angka tidak punya '{f}'")),
            },
            V::S(s) => self.str_method(s, f, a),
            V::A(v) => self.arr_method(v, f, a),
            _ => Err(format!("'{f}' bukan fungsi")),
        }
    }
    fn prop_method(&self, (c, l, p): (u64, u64, u64), f: &str, a: &[V]) -> R<V> {
        let (y, pr) = (self.layer(c, l)?, self.prop(c, l, p)?);
        let t = self.t.get();
        let val = |lt: f64| self.from_value(pr.at(lt), y, &pr.key);
        match f {
            "valueAtTime" => self.prop_value(c, l, p, self.n(a, 0, t)?),
            "velocityAtTime" => self.velocity(c, l, p, self.n(a, 0, t)?),
            "key" | "nearestKey" | "nextKey" | "previousKey" => {
                let x = || Ok::<_, String>(y.local(self.n(a, 0, t)?));
                let i = if f == "key" { self.n(a, 0, 1.)? as usize } else if f == "nextKey" { let x = x()?; 1 + pr.keys.iter().position(|k| k.t > x + 1e-6).ok_or("Tidak ada keyframe sesudah waktu itu")? } else if f == "previousKey" { let x = x()?; 1 + pr.keys.iter().rposition(|k| k.t < x - 1e-6).ok_or("Tidak ada keyframe sebelum waktu itu")? } else { let x = y.local(self.n(a, 0, t)?); 1 + (0..pr.keys.len()).min_by(|i, j| (pr.keys[*i].t - x).abs().total_cmp(&(pr.keys[*j].t - x).abs())).unwrap_or(0) };
                let k = pr.keys.get(i.wrapping_sub(1)).ok_or(format!("Keyframe nomor {i} tidak ada"))?;
                Ok(V::O(Rc::new(RefCell::new([("time".to_string(), V::N(y.to_comp(k.t))), ("value".into(), self.from_value(k.v.clone(), y, &pr.key)), ("index".into(), V::N(i as f64))].into_iter().collect()))))
            }
            "wiggle" => {
                let (fr, amp, oct, mul, t) = (self.n(a, 0, 1.)?, self.n(a, 1, 10.)?, self.n(a, 2, 1.)?.clamp(1., 10.), self.n(a, 3, 0.5)?, self.n(a, 4, t)?);
                let base = self.prop_value(c, l, p, t)?;
                let one = |i: u64| {
                    let (mut s, mut am, mut fq) = (0., 1., fr);
                    for o in 0..oct as u64 {
                        s += noise1(t * fq, hash(self.seed.get() ^ (i * 131 + o))) * am;
                        am *= mul;
                        fq *= 2.;
                    }
                    s * amp
                };
                Ok(match &base {
                    V::A(v) => nums(&v.borrow().iter().enumerate().map(|(i, x)| Ok(self.num(x)? + one(i as u64))).collect::<R<Vec<_>>>()?),
                    v => V::N(self.num(v)? + one(0)),
                })
            }
            "loopOut" | "loopIn" => {
                let lt = y.local(t);
                let (ks, n) = (&pr.keys, pr.keys.len());
                if n < 2 {
                    return Ok(val(lt));
                }
                let ty = match a.first() { Some(v) => self.text(v)?, None => "cycle".into() };
                let k = self.n(a, 1, 0.)? as usize;
                let out = f == "loopOut";
                let (t0, t1) = if out { (ks[if k == 0 || k >= n { 0 } else { n - 1 - k }].t, ks[n - 1].t) } else { (ks[0].t, ks[if k == 0 || k >= n { n - 1 } else { k }].t) };
                self.cycle(pr, y, out, t0, t1, ty)
            }
            "speedAtTime" => Ok(V::N(self.vec(&self.velocity(c, l, p, self.n(a, 0, t)?)?)?.iter().map(|x| x * x).sum::<f64>().sqrt())),
            "loopOutDuration" | "loopInDuration" => {
                let (n, out) = (pr.keys.len(), f == "loopOutDuration");
                let d = self.n(a, 1, 0.)?;
                if n < 2 || d <= 0. { return self.prop_method((c, l, p), if out { "loopOut" } else { "loopIn" }, &a[..a.len().min(1)]) }
                let (t0, t1) = if out { (pr.keys[n - 1].t - d, pr.keys[n - 1].t) } else { (pr.keys[0].t, pr.keys[0].t + d) };
                self.cycle(pr, y, out, t0, t1, match a.first() { Some(v) => self.text(v)?, None => "cycle".into() })
            }
            "temporalWiggle" => {
                let (fr, amp, oct, mul, t) = (self.n(a, 0, 1.)?, self.n(a, 1, 1.)?, self.n(a, 2, 1.)?.clamp(1., 10.), self.n(a, 3, 0.5)?, self.n(a, 4, t)?);
                let (mut s, mut am, mut fq) = (0., amp, fr);
                for o in 0..oct as u64 { s += noise1(t * fq, hash(self.seed.get() ^ (977 + o))) * am; am *= mul; fq *= 2.; }
                self.prop_value(c, l, p, t + s)
            }
            "smooth" => {
                let (w, n, t) = (self.n(a, 0, 0.2)?, (self.n(a, 1, 5.)?.clamp(1., 200.) as usize) | 1, self.n(a, 2, t)?);
                let (mut s, mut k) = (None, 0.);
                for i in 0..n {
                    let u = if n == 1 { 0. } else { i as f64 / (n - 1) as f64 - 0.5 };
                    let g = (-u * u * 8.).exp();
                    let v = self.bin("*", self.prop_value(c, l, p, t + u * w)?, V::N(g))?;
                    s = Some(match s { None => v, Some(s) => self.bin("+", s, v)? });
                    k += g;
                }
                self.bin("/", s.unwrap_or(V::N(0.)), V::N(k))
            }
            _ => Err(format!("Properti tidak punya '{f}'")),
        }
    }
    /// Ulangi bagian `t0..t1` (waktu layer) sesudah atau sebelum keyframe.
    fn cycle(&self, pr: &Prop, y: &Layer, out: bool, t0: f64, t1: f64, ty: String) -> R<V> {
        let lt = y.local(self.t.get());
        let val = |lt: f64| self.from_value(pr.at(lt), y, &pr.key);
        if (out && lt <= t1) || (!out && lt >= t0) {
            return Ok(val(lt));
        }
        let d = t1 - t0;
        let (cyc, ph) = (((lt - t0) / d).floor(), (lt - t0).rem_euclid(d));
        match ty.as_str() {
            "cycle" => Ok(val(t0 + ph)),
            "pingpong" => Ok(val(if cyc.rem_euclid(2.) == 1. { t1 - ph } else { t0 + ph })),
            "offset" => {
                let step = self.bin("*", self.bin("-", val(t1), val(t0))?, V::N(cyc))?;
                self.bin("+", val(t0 + ph), step)
            }
            "continue" => {
                let (e, h) = if out { (t1, -1e-3) } else { (t0, 1e-3) };
                let vel = self.bin("/", self.bin("-", val(e), val(e + h))?, V::N(-h))?;
                self.bin("+", val(e), self.bin("*", vel, V::N(lt - e))?)
            }
            _ => Err(format!("Jenis loop '{ty}' tidak dikenal")),
        }
    }
    fn above(&self, c: u64, l: u64, u: u64, n: f64) -> R<V> {
        let v = up(&self.layer(c, l)?.root, u);
        let n = n.max(1.) as usize;
        if n == v.len() { return Ok(V::Layer(c, l)) }
        v.len().checked_sub(n).and_then(|i| v.get(i)).map(|g| V::Group(c, l, g.0)).ok_or_else(|| "propertyGroup terlalu jauh ke atas".into())
    }
    fn pattern(&self, p: &str, f: &str) -> R<V> {
        let re = REGEX.with(|c| -> R<_> {
            let k = (p.to_string(), f.to_string());
            if let Some(r) = c.borrow().get(&k) { return Ok(r.clone()) }
            let r = regex::RegexBuilder::new(p).case_insensitive(f.contains('i')).multi_line(f.contains('m')).dot_matches_new_line(f.contains('s')).size_limit(1 << 20).build().map_err(|_| format!("Pola /{p}/ tidak didukung"))?;
            let mut m = c.borrow_mut();
            if m.len() > 128 { m.clear() }
            Ok(m.entry(k).or_insert(Rc::new(r)).clone())
        })?;
        Ok(V::Re(Rc::new(Pattern { re, all: f.contains('g') || f.contains('y'), last: Cell::new(0) })))
    }
    fn json(&self, v: &V, d: u32) -> R<serde_json::Value> {
        use serde_json::Value as J;
        if d > 40 { return Err("Objek terlalu dalam untuk JSON".into()) }
        Ok(match self.deref(v.clone())? {
            V::B(b) => J::Bool(b),
            V::N(n) => if n.fract() == 0. && n.abs() < 9e15 { J::from(n as i64) } else { serde_json::Number::from_f64(n).map_or(J::Null, J::Number) },
            V::S(s) => J::String(s.to_string()),
            V::A(a) => J::Array(a.borrow().iter().map(|x| self.json(x, d + 1)).collect::<R<_>>()?),
            V::O(o) => J::Object(o.borrow().iter().filter(|x| !matches!(x.1, V::F(..) | V::Nat(..) | V::U)).map(|(k, v)| Ok((k.clone(), self.json(v, d + 1)?))).collect::<R<_>>()?),
            _ => J::Null,
        })
    }
    fn path_method(&self, p: &Rc<BPath>, f: &str, a: &[V]) -> R<V> {
        let all = |g: fn(&BPt) -> [f64; 2]| arr(p.pts.iter().map(|q| nums(&g(q))).collect());
        Ok(match f {
            "isClosed" => V::B(p.closed),
            "points" => all(|q| q.p),
            "inTangents" => all(|q| q.i),
            "outTangents" => all(|q| q.o),
            _ => {
                let u = self.n(a, 0, 0.5)?.clamp(0., 1.);
                let seg = p.segments();
                if seg.is_empty() { return Err("Path butuh dua titik".into()) }
                // Panjang busur dari potongan pendek, supaya jaraknya merata.
                const N: usize = 48;
                let len = |s: &[[f64; 2]; 4]| -> Vec<f64> { let mut v = vec![0.]; let mut q = s[0]; for i in 1..=N { let r = cubic(s, i as f64 / N as f64); v.push(v[i - 1] + (r[0] - q[0]).hypot(r[1] - q[1])); q = r; } v };
                let l: Vec<Vec<f64>> = seg.iter().map(len).collect();
                let mut w = u * l.iter().map(|v| v[N]).sum::<f64>();
                let mut k = 0;
                while k + 1 < seg.len() && w > l[k][N] { w -= l[k][N]; k += 1 }
                let i = l[k].partition_point(|v| *v < w).clamp(1, N);
                let t = (i as f64 - 1. + ((w - l[k][i - 1]) / (l[k][i] - l[k][i - 1]).max(1e-12)).clamp(0., 1.)) / N as f64;
                if f == "pointOnPath" { return Ok(nums(&cubic(&seg[k], t))) }
                let (x, y) = (cubic(&seg[k], (t - 1e-3).max(0.)), cubic(&seg[k], (t + 1e-3).min(1.)));
                let (dx, dy) = (y[0] - x[0], y[1] - x[1]);
                let n = dx.hypot(dy).max(1e-12);
                nums(&if f == "tangentOnPath" { [dx / n, dy / n] } else { [dy / n, -dx / n] })
            }
        })
    }
    /// Nilai sebuah properti grup teks tanpa gaya dari ekspresi.
    fn style_raw(&self, c: u64, l: u64, m: &BTreeMap<String, Value>, k: &str) -> R<Value> {
        if let Some(v) = m.get(k) { return Ok(v.clone()) }
        let y = self.layer(c, l)?;
        let p = y.root.child("text").and_then(|g| g.prop(k)).ok_or("Layer ini bukan teks")?;
        eval_prop_result(self.e.proj, self.comp(c)?, y, p, self.t.get())
    }
    fn style_get(&self, c: u64, l: u64, p: u64, m: &Rc<BTreeMap<String, Value>>, k: &str) -> R<V> {
        let raw = |k: &str| self.style_raw(c, l, m, k);
        Ok(match k {
            "fontSize" => V::N(raw("size")?.num()),
            "font" => st(raw("font")?.text()),
            "fillColor" => nums(&raw("fill")?.color()[..3]),
            "strokeColor" => nums(&raw("stroke")?.color()[..3]),
            "strokeWidth" => V::N(raw("stroke_width")?.num()),
            "applyFill" => V::B(raw("fill_on")?.num() > 0.5),
            "applyStroke" => V::B(raw("stroke_width")?.num() > 0.),
            "tracking" => V::N(raw("tracking")?.num()),
            "baselineShift" => V::N(raw("baseline")?.num()),
            "leading" => if let Some(v) = m.get("leading_px") { V::N(v.num()) } else { V::N(raw("leading")?.num() / 100. * raw("size")?.num()) },
            "isAllCaps" => V::B(raw("case")?.num() == 1.),
            "isSmallCaps" => V::B(raw("case")?.num() == 3.),
            "isFauxBold" => V::B(raw("bold")?.num() > 0.5),
            "isFauxItalic" => V::B(raw("italic")?.num() > 0.5),
            "isSuperscript" => V::B(raw("script")?.num() == 1.),
            "isSubscript" => V::B(raw("script")?.num() == 2.),
            "horizontalScaling" => V::N(raw("hscale")?.num()),
            "verticalScaling" => V::N(raw("vscale")?.num()),
            "isAutoLeading" => V::B(!m.contains_key("leading_px")),
            "leftMargin" => V::N(raw("ind_l")?.num()),
            "rightMargin" => V::N(raw("ind_r")?.num()),
            "firstLineIndent" => V::N(raw("ind_f")?.num()),
            "spaceBefore" => V::N(raw("sp_b")?.num()),
            "spaceAfter" => V::N(raw("sp_a")?.num()),
            "justification" => st(["alignLeft", "alignCenter", "alignRight"][(raw("align")?.num().max(0.) as usize).min(2)]),
            "length" | "toString" => return self.member(st(self.text(&V::Style(c, l, p, m.clone()))?), k),
            _ if k.starts_with("set") || str_fn(k) => V::Nat(k.into(), Some(Box::new(V::Style(c, l, p, m.clone())))),
            _ => return Err(format!("Gaya teks tidak punya '{k}'")),
        })
    }
    fn style_set(&self, c: u64, l: u64, p: u64, m: &Rc<BTreeMap<String, Value>>, f: &str, a: &[V]) -> R<V> {
        if a.len() > 1 {
            // Gaya untuk sebagian huruf: (nilai, huruf pertama, banyaknya).
            let one = self.style_set(c, l, p, &Rc::default(), f, &a[..1])?;
            let V::Style(.., one) = one else { return Err("Gaya teks tidak dikenal".into()) };
            let mut s = crate::rich::Style::default();
            for (k, v) in one.iter() {
                match k.as_str() {
                    "size" => s.size = Some(v.num()), "font" => s.font = Some(v.text().into()), "fill" => s.fill = Some(v.color()), "stroke" => s.stroke = Some(v.color()), "stroke_width" => s.stroke_width = Some(v.num()), "tracking" => s.tracking = Some(v.num()), "baseline" => s.baseline = Some(v.num()),
                    "fill_on" => s.fill_on = Some(v.num() > 0.5), "bold" => s.bold = Some(v.num() > 0.5), "italic" => s.italic = Some(v.num() > 0.5), "script" => s.script = Some(v.num() as u8), "hscale" => s.hscale = Some(v.num()), "vscale" => s.vscale = Some(v.num()),
                    _ => return Err(format!("{f} hanya berlaku untuk seluruh teks")),
                }
            }
            let (from, n) = (self.n(a, 1, 0.)?.max(0.) as usize, self.n(a, 2, 1e9)?.max(0.) as usize);
            let mut runs = crate::rich::parse(self.style_raw(c, l, m, "runs")?.text());
            crate::rich::apply(&mut runs, from, from.saturating_add(n), &s);
            let mut m = (**m).clone();
            m.insert("runs".into(), Value::Text(crate::rich::write(&runs)));
            return Ok(V::Style(c, l, p, Rc::new(m)));
        }
        let v = self.arg(a, 0)?;
        let n = || self.num(&v).map(Value::Num);
        let col = || self.vec(&v).map(|x| Value::Color([x.first().copied().unwrap_or(0.), x.get(1).copied().unwrap_or(0.), x.get(2).copied().unwrap_or(0.), 1.]));
        let on = || self.truthy(&v).map(|b| Value::Num(b as u8 as f64));
        let (k, v) = match f {
            "setText" => ("text", Value::Text(self.text(&v)?)),
            "setFont" => ("font", Value::Text(self.text(&v)?)),
            "setFontSize" => ("size", n()?),
            "setFillColor" => ("fill", col()?),
            "setApplyFill" => ("fill_on", on()?),
            "setStrokeColor" => ("stroke", col()?),
            "setStrokeWidth" => ("stroke_width", n()?),
            "setApplyStroke" => ("stroke_width", if self.truthy(&v)? { Value::Num(self.style_raw(c, l, m, "stroke_width")?.num().max(1.)) } else { Value::Num(0.) }),
            "setTracking" => ("tracking", n()?),
            "setBaselineShift" => ("baseline", n()?),
            "setLeading" => ("leading_px", n()?),
            "setAutoLeading" => ("leading", if self.truthy(&v)? { Value::Num(120.) } else { self.style_raw(c, l, m, "leading")? }),
            "setAllCaps" => ("case", on()?),
            "setSmallCaps" => ("case", Value::Num(if self.truthy(&v)? { 3. } else { 0. })),
            "setFauxBold" => ("bold", on()?),
            "setFauxItalic" => ("italic", on()?),
            "setSuperscript" => ("script", on()?),
            "setSubscript" => ("script", Value::Num(if self.truthy(&v)? { 2. } else { 0. })),
            "setHorizontalScaling" => ("hscale", n()?),
            "setVerticalScaling" => ("vscale", n()?),
            "setLeftMargin" => ("ind_l", n()?),
            "setRightMargin" => ("ind_r", n()?),
            "setFirstLineIndent" => ("ind_f", n()?),
            "setSpaceBefore" => ("sp_b", n()?),
            "setSpaceAfter" => ("sp_a", n()?),
            "setJustification" => ("align", Value::Num(match &*self.text(&v)? { "alignLeft" => 0., "alignRight" => 2., _ => 1. })),
            _ => return Err(format!("Gaya teks tidak punya '{f}'")),
        };
        let mut m = (**m).clone();
        if f == "setAutoLeading" { m.remove("leading_px"); }
        m.insert(k.into(), v);
        Ok(V::Style(c, l, p, Rc::new(m)))
    }
    fn style_done(&self, c: u64, l: u64, _p: u64, m: &BTreeMap<String, Value>) -> R<BTreeMap<String, Value>> {
        let mut m = m.clone();
        if let Some(v) = m.remove("leading_px") { let s = self.style_raw(c, l, &m, "size")?.num().max(0.1); m.insert("leading".into(), Value::Num(v.num() / s * 100.)); }
        m.remove("text");
        Ok(m)
    }
    fn str_method(&self, s: &str, f: &str, a: &[V]) -> R<V> {
        let ch: Vec<char> = s.chars().collect();
        let n = ch.len() as f64;
        let cut = |x: f64, y: f64| st(ch.iter().skip(x.clamp(0., n) as usize).take((y.clamp(0., n) - x.clamp(0., n)).max(0.) as usize).collect::<String>());
        let neg = |x: f64| if x < 0. { n + x } else { x };
        Ok(match f {
            "toLocaleUpperCase" => st(s.to_uppercase()),
            "toLocaleLowerCase" => st(s.to_lowercase()),
            "trimStart" => st(s.trim_start()),
            "trimEnd" => st(s.trim_end()),
            "endsWith" => V::B(s.ends_with(&self.text(&self.arg(a, 0)?)?)),
            "at" => { let i = self.n(a, 0, 0.)?; let i = neg(i); if i < 0. || i >= n { V::U } else { cut(i, i + 1.) } }
            "codePointAt" => V::N(ch.get(self.n(a, 0, 0.)? as usize).map_or(f64::NAN, |c| *c as u32 as f64)),
            "concat" => st(s.to_string() + &a.iter().map(|x| self.text(x)).collect::<R<String>>()?),
            "lastIndexOf" => V::N(s.rfind(&self.text(&self.arg(a, 0)?)?).map_or(-1., |i| s[..i].chars().count() as f64)),
            "localeCompare" => V::N(match s.to_lowercase().cmp(&self.text(&self.arg(a, 0)?)?.to_lowercase()) { std::cmp::Ordering::Less => -1., std::cmp::Ordering::Equal => 0., _ => 1. }),
            "search" | "match" | "matchAll" => {
                let p = match self.arg(a, 0)? { V::Re(p) => p, v => { let V::Re(p) = self.pattern(&regex::escape(&self.text(&v)?), "")? else { return Ok(V::U) }; p } };
                match f {
                    "search" => V::N(p.re.find(s).map_or(-1., |m| s[..m.start()].chars().count() as f64)),
                    "matchAll" => arr(p.re.captures_iter(s).map(|m| caps(&m)).collect()),
                    _ if p.all => { let v: Vec<V> = p.re.find_iter(s).map(|m| st(m.as_str())).collect(); if v.is_empty() { V::U } else { arr(v) } }
                    _ => p.re.captures(s).map_or(V::U, |m| caps(&m)),
                }
            }
            "replace" | "replaceAll" if matches!(a.first(), Some(V::Re(_))) || matches!(a.get(1), Some(V::F(..))) => {
                let (re, all) = match self.arg(a, 0)? { V::Re(p) => (p.re.clone(), p.all), v => { let V::Re(p) = self.pattern(&regex::escape(&self.text(&v)?), "")? else { return Ok(V::U) }; (p.re.clone(), f == "replaceAll") } };
                let w = self.arg(a, 1)?;
                let (mut o, mut at) = (String::new(), 0);
                for m in re.captures_iter(s).take(if all { usize::MAX } else { 1 }) {
                    let g = m.get(0).map_or(0..0, |g| g.range());
                    o += &s[at..g.start];
                    at = g.end;
                    o += &if let V::F(..) = w {
                        let mut v: Vec<V> = m.iter().map(|g| g.map_or(V::U, |g| st(g.as_str()))).collect();
                        v.push(V::N(s[..g.start].chars().count() as f64));
                        self.text(&self.call(w.clone(), v)?)?
                    } else { expand(&self.text(&w)?, &m) };
                }
                st(o + &s[at..])
            }
            "split" if matches!(a.first(), Some(V::Re(_))) => { let V::Re(p) = self.arg(a, 0)? else { return Ok(V::U) }; arr(p.re.split(s).map(st).collect()) }
            "toUpperCase" => st(s.to_uppercase()),
            "toLowerCase" => st(s.to_lowercase()),
            "trim" => st(s.trim()),
            "toString" => st(s),
            "charAt" => { let i = self.n(a, 0, 0.)?; cut(i, i + 1.) }
            "charCodeAt" => V::N(ch.get(self.n(a, 0, 0.)? as usize).map_or(f64::NAN, |c| *c as u32 as f64)),
            "slice" => cut(neg(self.n(a, 0, 0.)?), neg(self.n(a, 1, n)?)),
            "substring" => { let (x, y) = (self.n(a, 0, 0.)?, self.n(a, 1, n)?); cut(x.min(y), x.max(y)) }
            "substr" => { let x = neg(self.n(a, 0, 0.)?); cut(x, x + self.n(a, 1, n)?) }
            "split" => { let d = self.text(&self.arg(a, 0)?)?; arr(if d.is_empty() { ch.iter().map(|c| st(c.to_string())).collect() } else { s.split(d.as_str()).map(st).collect() }) }
            "indexOf" => V::N(s.find(&self.text(&self.arg(a, 0)?)?).map_or(-1., |i| s[..i].chars().count() as f64)),
            "includes" => V::B(s.contains(&self.text(&self.arg(a, 0)?)?)),
            "startsWith" => V::B(s.starts_with(&self.text(&self.arg(a, 0)?)?)),
            "replace" => st(s.replacen(&self.text(&self.arg(a, 0)?)?, &self.text(&self.arg(a, 1)?)?, 1)),
            "replaceAll" => st(s.replace(&self.text(&self.arg(a, 0)?)?, &self.text(&self.arg(a, 1)?)?)),
            "repeat" => st(s.repeat(self.n(a, 0, 1.)?.clamp(0., 10_000.) as usize)),
            "padStart" | "padEnd" => {
                let w = self.n(a, 0, 0.)?.clamp(0., 10_000.) as usize;
                let p = if a.len() > 1 { self.text(&a[1])? } else { " ".into() };
                let fill: String = p.chars().cycle().take(if p.is_empty() { 0 } else { w.saturating_sub(ch.len()) }).collect();
                st(if f == "padStart" { fill + s } else { s.to_string() + &fill })
            }
            _ => return Err(format!("Teks tidak punya '{f}'")),
        })
    }
    fn arr_method(&self, v: &Rc<RefCell<Vec<V>>>, f: &str, a: &[V]) -> R<V> {
        let list = v.borrow().clone();
        let cb = |x: &V, i: usize| self.call(a.first().cloned().unwrap_or(V::U), vec![x.clone(), V::N(i as f64)]);
        Ok(match f {
            "push" => { v.borrow_mut().extend(a.iter().cloned()); V::N(v.borrow().len() as f64) }
            "shift" => if list.is_empty() { V::U } else { v.borrow_mut().remove(0) },
            "unshift" => { v.borrow_mut().splice(0..0, a.iter().cloned()); V::N(v.borrow().len() as f64) }
            "splice" => {
                let n = list.len() as f64;
                let x = self.n(a, 0, 0.)?;
                let x = (if x < 0. { n + x } else { x }).clamp(0., n) as usize;
                let k = self.n(a, 1, n)?.clamp(0., n - x as f64) as usize;
                arr(v.borrow_mut().splice(x..x + k, a.iter().skip(2).cloned()).collect())
            }
            "fill" => { let n = list.len() as f64; let (x, y) = (self.n(a, 1, 0.)?.clamp(0., n) as usize, self.n(a, 2, n)?.clamp(0., n) as usize); let w = self.arg(a, 0)?; v.borrow_mut()[x..y.max(x)].iter_mut().for_each(|q| *q = w.clone()); V::A(v.clone()) }
            "at" => { let i = self.n(a, 0, 0.)?; let i = if i < 0. { i + list.len() as f64 } else { i }; if i < 0. { V::U } else { list.get(i as usize).cloned().unwrap_or(V::U) } }
            "find" | "findIndex" | "some" | "every" | "findLast" => {
                let mut r = match f { "findIndex" => V::N(-1.), "some" => V::B(false), "every" => V::B(true), _ => V::U };
                let order: Vec<usize> = if f == "findLast" { (0..list.len()).rev().collect() } else { (0..list.len()).collect() };
                for i in order {
                    let ok = self.truthy(&cb(&list[i], i)?)?;
                    if ok != (f == "every") { r = match f { "findIndex" => V::N(i as f64), "some" => V::B(true), "every" => V::B(false), _ => list[i].clone() }; break }
                }
                r
            }
            "includes" => { let w = self.arg(a, 0)?; let mut r = false; for x in &list { if self.same(x, &w)? { r = true; break } } V::B(r) }
            "flat" => { let mut r = vec![]; for x in list { if let V::A(x) = &x { r.extend(x.borrow().iter().cloned()) } else { r.push(x) } } arr(r) }
            "flatMap" => { let mut r = vec![]; for (i, x) in list.iter().enumerate() { match cb(x, i)? { V::A(x) => r.extend(x.borrow().iter().cloned()), x => r.push(x) } } arr(r) }
            "keys" => arr((0..list.len()).map(|i| V::N(i as f64)).collect()),
            "entries" => arr(list.into_iter().enumerate().map(|(i, x)| arr(vec![V::N(i as f64), x])).collect()),
            "toString" => st(list.iter().map(|x| self.text(x)).collect::<R<Vec<_>>>()?.join(",")),
            "sort" => {
                // Sisipan biner: stabil, dan kesalahan di dalam pembanding tetap dilaporkan.
                let mut o: Vec<V> = Vec::with_capacity(list.len());
                for x in list {
                    let (mut lo, mut hi) = (0, o.len());
                    while lo < hi {
                        let m = (lo + hi) / 2;
                        let less = match a.first() { Some(f) => self.num(&self.call(f.clone(), vec![x.clone(), o[m].clone()])?)? < 0., None => self.text(&x)? < self.text(&o[m])? };
                        if less { hi = m } else { lo = m + 1 }
                    }
                    self.tick()?;
                    o.insert(lo, x);
                }
                *v.borrow_mut() = o;
                V::A(v.clone())
            }
            "pop" => v.borrow_mut().pop().unwrap_or(V::U),
            "join" => { let d = if a.is_empty() { ",".into() } else { self.text(&a[0])? }; st(list.iter().map(|x| self.text(x)).collect::<R<Vec<_>>>()?.join(&d)) }
            "slice" => { let n = list.len() as f64; let g = |x: f64| (if x < 0. { n + x } else { x }).clamp(0., n) as usize; let (x, y) = (g(self.n(a, 0, 0.)?), g(self.n(a, 1, n)?)); arr(list[x..y.max(x)].to_vec()) }
            "concat" => { let mut r = list; for x in a { match self.deref(x.clone())? { V::A(b) => r.extend(b.borrow().iter().cloned()), x => r.push(x) } } arr(r) }
            "reverse" => { v.borrow_mut().reverse(); V::A(v.clone()) }
            "map" => arr(list.iter().enumerate().map(|(i, x)| cb(x, i)).collect::<R<_>>()?),
            "forEach" => { for (i, x) in list.iter().enumerate() { cb(x, i)?; } V::U }
            "filter" => { let mut r = vec![]; for (i, x) in list.iter().enumerate() { if self.truthy(&cb(x, i)?)? { r.push(x.clone()) } } arr(r) }
            "reduce" => { let mut it = list.into_iter(); let mut acc = match a.get(1) { Some(x) => x.clone(), None => it.next().ok_or("reduce pada larik kosong")? }; for x in it { acc = self.call(a[0].clone(), vec![acc, x])?; } acc }
            "indexOf" => { let w = self.arg(a, 0)?; for (i, x) in list.iter().enumerate() { if self.truthy(&self.bin("==", x.clone(), w.clone())?)? { return Ok(V::N(i as f64)) } } V::N(-1.) }
            _ => return Err(format!("Larik tidak punya '{f}'")),
        })
    }
}

/// Fungsi yang dimiliki setiap properti dan boleh dipanggil tanpa menyebut propertinya.
/// Jalur berkas proyek yang sedang dibuka, untuk `thisProject.fullPath`.
pub static HOME: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
/// Fungsi teks yang juga boleh dipanggil pada gaya teks.
fn str_fn(k: &str) -> bool {
    matches!(k, "split" | "toUpperCase" | "toLowerCase" | "replace" | "replaceAll" | "slice" | "substring" | "substr" | "charAt" | "charCodeAt" | "indexOf" | "lastIndexOf" | "trim" | "trimStart" | "trimEnd" | "includes" | "startsWith" | "endsWith" | "padStart" | "padEnd" | "repeat" | "concat" | "match" | "search" | "at" | "codePointAt")
}
const PROP_FN: &[&str] = &["wiggle", "temporalWiggle", "smooth", "loopOut", "loopIn", "loopOutDuration", "loopInDuration", "valueAtTime", "velocityAtTime", "speedAtTime", "key", "nearestKey", "nextKey", "previousKey"];
fn int(n: f64) -> i32 {
    if n.is_finite() { n.trunc().rem_euclid(4_294_967_296.) as u32 as i32 } else { 0 }
}
fn obj<const N: usize>(v: [(&str, V); N]) -> V {
    V::O(Rc::new(RefCell::new(v.into_iter().map(|(k, v)| (k.to_string(), v)).collect())))
}
fn from_json(j: &serde_json::Value) -> V {
    use serde_json::Value as J;
    match j {
        J::Null => V::U,
        J::Bool(b) => V::B(*b),
        J::Number(n) => V::N(n.as_f64().unwrap_or(f64::NAN)),
        J::String(s) => st(s),
        J::Array(a) => arr(a.iter().map(from_json).collect()),
        J::Object(o) => V::O(Rc::new(RefCell::new(o.iter().map(|(k, v)| (k.clone(), from_json(v))).collect()))),
    }
}
fn caps(m: &regex::Captures) -> V {
    arr(m.iter().map(|g| g.map_or(V::U, |g| st(g.as_str()))).collect())
}
/// Isi `$1`, `$&`, dan `$$` pada teks pengganti.
fn expand(w: &str, m: &regex::Captures) -> String {
    let (mut o, mut it) = (String::new(), w.chars().peekable());
    while let Some(c) = it.next() {
        match (c, it.peek()) {
            ('$', Some('$')) => { it.next(); o.push('$') }
            ('$', Some('&')) => { it.next(); o += m.get(0).map_or("", |g| g.as_str()) }
            ('$', Some(d)) if d.is_ascii_digit() => { let d = d.to_digit(10).unwrap_or(0) as usize; it.next(); o += m.get(d).map_or("", |g| g.as_str()) }
            _ => o.push(c),
        }
    }
    o
}
fn radix(n: f64, r: u64) -> String {
    if !n.is_finite() { return fmt(n) }
    let (mut x, mut o) = (n.abs().trunc() as u64, vec![]);
    loop { o.push(char::from_digit((x % r) as u32, r as u32).unwrap_or('0')); x /= r; if x == 0 { break } }
    if n < 0. { o.push('-') }
    o.iter().rev().collect()
}
/// Angka dengan pemisah ribuan menurut bahasa.
fn local(n: f64, l: &str, lo: usize, hi: usize, group: bool) -> String {
    if !n.is_finite() { return fmt(n) }
    let (th, de) = match l.split(['-', '_']).next().unwrap_or("") { "id" | "de" | "es" | "it" | "nl" | "pt" | "tr" | "da" => ('.', ','), "fr" | "ru" | "pl" | "sv" | "nb" | "cs" | "uk" | "fi" => ('\u{a0}', ','), _ => (',', '.') };
    let s = format!("{:.*}", hi, n.abs());
    let (a, b) = s.split_once('.').unwrap_or((&s, ""));
    let mut b = b.to_string();
    while b.len() > lo && b.ends_with('0') { b.pop(); }
    let mut o = String::new();
    if n < 0. && s.chars().any(|c| ('1'..='9').contains(&c)) { o.push('-') }
    for (i, c) in a.chars().enumerate() { if group && i > 0 && (a.len() - i).is_multiple_of(3) { o.push(th) } o.push(c) }
    if !b.is_empty() { o.push(de); o += &b }
    o
}
/// Grup yang memuat `uid`, dari akar ke dalam: (uid grup, urutan isinya di grup itu).
fn up(g: &Group, uid: u64) -> Vec<(u64, usize)> {
    for (i, n) in g.items.iter().enumerate() {
        match n {
            Node::Prop(p) if p.uid == uid || p.split.as_ref().is_some_and(|s| s.iter().any(|p| p.uid == uid)) => return vec![(g.uid, i)],
            Node::Group(x) if x.uid == uid => return vec![(g.uid, i)],
            Node::Group(x) => { let mut v = up(x, uid); if !v.is_empty() { v.insert(0, (g.uid, i)); return v } }
            _ => {}
        }
    }
    vec![]
}

pub fn rgb_to_hsl(r: f64, g: f64, b: f64) -> [f64; 3] {
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((mx + mn) / 2., mx - mn);
    if d < 1e-12 {
        return [0., 0., l];
    }
    let s = if l > 0.5 { d / (2. - mx - mn).max(1e-9) } else { d / (mx + mn) };
    let h = if mx == r { ((g - b) / d).rem_euclid(6.) } else if mx == g { (b - r) / d + 2. } else { (r - g) / d + 4. };
    [h / 6., s, l]
}
pub fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [f64; 3] {
    let c = (1. - (2. * l - 1.).abs()) * s;
    let f = |n: f64| {
        let k = (n + h * 12.).rem_euclid(12.);
        l - c / 2. * (k - 3.).min(9. - k).clamp(-1., 1.)
    };
    [f(0.), f(8.), f(4.)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::eval::eval_prop;
    use crate::registry::new_group;
    fn setup() -> (Project, u64) {
        let mut p = Project::default();
        let mut c = Comp::new(1000, 500, 25., 10.);
        let mut a = Layer::new("A", LayerKind::Solid, 10., [100., 100.]);
        a.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.slider", [100., 100.]).with("slider", Value::Num(42.))));
        let pos = a.tr_mut("position");
        pos.set_key(0., Value::V3([0., 0., 0.]));
        pos.set_key(1., Value::V3([100., 50., 0.]));
        c.layers.push(a);
        c.layers.push(Layer::new("B", LayerKind::Text, 10., [100., 100.]));
        let id = p.add("Main", ItemKind::Comp(c), None);
        (p, id)
    }
    fn ex(layer: usize, key: &str, src: &str, t: f64) -> R<Value> {
        let (mut p, id) = setup();
        p.comp_mut(id).unwrap().layers[layer].tr_mut(key).expr = Some(src.into());
        let c = p.comp(id).unwrap();
        eval_prop_result(&p, c, &c.layers[layer], c.layers[layer].tr(key), t)
    }
    fn num(src: &str) -> f64 {
        ex(1, "rotation", src, 2.).unwrap_or_else(|e| panic!("{src}: {e}")).num()
    }
    #[test]
    fn arithmetic_and_control_flow() {
        assert_eq!(num("1 + 2 * 3 ** 2"), 19.);
        assert_eq!(num("var s = 0; for (var i = 1; i <= 10; i++) { if (i % 2) continue; s += i } s"), 30.);
        assert_eq!(num("function f(n){ return n < 2 ? 1 : n * f(n-1) } f(5)"), 120.);
        assert_eq!(num("const f = (a, b = 3) => a * b; f(4)"), 12.);
        assert_eq!(num("let a = [1,2,3].map(x => x*x); a.reduce((p,c)=>p+c, 0)"), 14.);
        assert_eq!(num("if (time > 1) { 7 } else { 8 }"), 7.);
        assert_eq!(num("Math.max(1, 5, 3) + Math.round(2.5)"), 8.);
    }
    #[test]
    fn modern_syntax() {
        for (s, v) in [
            ("let [a, , b = 7, ...c] = [1, 2, undefined, 4, 5]; a + b + c.length", 10.),
            ("const {x, y: {z = 3}, ...r} = {x: 1, y: {}, q: 9}; x + z + r.q", 13.),
            ("var a = 1, b = 2; [a, b] = [b, a]; a * 10 + b", 21.),
            ("function f(a, ...r) { return a + r.reduce((p, c) => p + c, 0) } f(...[1, 2, 3])", 6.),
            ("switch (Math.floor(time)) { case 1: 5; break; case 2: 8; break; default: 9 }", 8.),
            ("let n = 0; do { n++ } while (n < 5); n", 5.),
            ("let s = 0; for (const k in {a: 1, b: 2}) s++; for (let i of [3, 4]) s += i; s", 9.),
            ("let o = {a: {b: 2}}; (o.a?.b ?? 0) + (o.z?.b.c.d ?? 5) + (o.f?.(1) ?? 1)", 8.),
            ("try { throw new Error('a') } catch (e) { e.message == 'a' ? 4 : 0 } finally { }", 4.),
            ("try { foo.bar } catch { 6 }", 6.),
            ("(5 & 3) + (5 | 3) + (5 ^ 3) + (1 << 4) + (~0) + (-1 >>> 28)", 1. + 7. + 6. + 16. - 1. + 15.),
            ("0xff + 1_000", 1255.),
            ("[3, 1, 2].sort((a, b) => a - b).join('') * 1", 123.),
            ("[1, 2, 3, 4].findIndex(v => v > 2) + [1, [2, 3]].flat().length", 5.),
            ("Array.from({length: 4}, (_, i) => i).some(v => v == 3) ? 1 : 0", 1.),
            ("Object.entries({a: 2, b: 3}).map(([k, v]) => v).reduce((a, b) => a * b)", 6.),
            ("'a1b22'.match(/\\d+/g).length + 'x-y'.replace(/-(\\w)/, '$1').length", 4.),
            ("let m, n = 0, re = /a/g; while ((m = re.exec('banana')) != null) n++; n", 3.),
            ("10 / 2 / 5", 1.),
            ("JSON.parse('{\"v\": [1, 2.5]}').v[1]", 2.5),
            ("let a = null; a ??= 4; a &&= a + 1; a", 5.),
            ("2 in [1, 2, 3] ? 1 : 0", 1.),
        ] { assert_eq!(num(s), v, "{s}") }
        assert!(ex(1, "rotation", "do { } while (true)", 0.).unwrap_err().contains("lama"));
        assert!(ex(1, "rotation", "try { while (true) {} } catch (e) { 1 }", 0.).is_err());
        assert!(ex(1, "rotation", "throw 'stop'", 0.).unwrap_err().contains("stop"));
    }
    #[test]
    fn after_effects_functions() {
        let near = |s: &str, v: f64| { let n = num(s); assert!((n - v).abs() < 1e-6, "{s}: {n}") };
        near("posterizeTime(2); thisComp.layer('A').position.valueAtTime(time)[0] + time", 102.);
        near("thisLayer('Transform')('Opacity')", 100.);
        near("let p = createPath([[0, 0], [100, 0], [100, 100]], [], [], false); p.pointOnPath(0.75)[1]", 50.);
        near("createPath().points().length + (createPath().isClosed() ? 1 : 0)", 5.);
        near("createPath([[0, 0], [100, 0]], [], [], false).normalOnPath(0.5)[1]", -1.);
        near("fromComp(toComp([30, 40]))[0]", 30.);
        near("fromWorld(toWorld([7, 9]))[1]", 9.);
        near("hexToRgb('#ff8000')[0]", 1.);
        near("thisComp.layer('A').effect('Slider Control')('Slider').propertyIndex", 1.);
        near("thisComp.layer('A').effect('Slider Control')('Slider').propertyGroup(1).propertyIndex", 1.);
        near("thisComp.layer('A').position.speedAtTime(0.5)", 111.803398875);
        near("thisComp.layer('A').position.smooth(0.2, 5, 0.5)[0]", 50.);
        assert!(num("thisComp.layer('A').position.temporalWiggle(2, 0.1, 1, 0.5, 0.5)[0]").is_finite());
        assert!(ex(1, "rotation", "textIndex", 0.).is_err());
        assert_eq!(with_text(3, 9, 50., || num("textIndex + textTotal + selectorValue")), 62.);
    }
    fn says(src: &str) -> String {
        let (mut p, id) = setup();
        p.comp_mut(id).unwrap().layers[1].root.child_mut("text").unwrap().prop_mut("text").unwrap().expr = Some(src.into());
        let c = p.comp(id).unwrap();
        eval_prop_result(&p, c, &c.layers[1], c.layers[1].root.child("text").unwrap().prop("text").unwrap(), 2.).unwrap().text().into()
    }
    #[test]
    fn text_formatting_and_style() {
        assert_eq!(says("(1234567.891).toLocaleString()"), "1,234,567.891");
        assert_eq!(says("'Rp ' + (1234567).toLocaleString('id-ID')"), "Rp 1.234.567");
        assert_eq!(says("(12.5).toLocaleString('en-US', {minimumFractionDigits: 2})"), "12.50");
        assert_eq!(says("(255).toString(16) + 'halo dunia'.replace(/\\b\\w/g, c => c.toUpperCase())"), "ffHalo Dunia");
        assert_eq!(says("text.sourceText.style.setFontSize(40).setFillColor([1, 0, 0]).setText('Merah')"), "Merah");
        let (mut p, id) = setup();
        p.comp_mut(id).unwrap().layers[1].root.child_mut("text").unwrap().prop_mut("text").unwrap().expr = Some("style.setFontSize(time * 20).setLeading(50).setText('a')".into());
        let c = p.comp(id).unwrap();
        let q = crate::eval::Params { proj: &p, comp: c, layer: &c.layers[1], group: c.layers[1].root.child("text").unwrap(), t: 2. };
        assert_eq!((q.n("size"), q.n("leading"), q.get("text").text().to_string()), (40., 125., "a".into()));
    }
    #[test]
    fn path_result() {
        let (mut p, id) = setup();
        let c = p.comp_mut(id).unwrap();
        let mut q = Prop::new(77, "path", Value::Path(BPath::rect(0., 0., 10., 10.)));
        q.expr = Some("createPath(thisProperty.points().map(([x, y]) => [x + 5, y]), inTangents(), outTangents(), isClosed())".into());
        let l = c.layers[0].clone();
        let v = eval_prop_result(&p, p.comp(id).unwrap(), &l, &q, 0.);
        assert!(matches!(v, Ok(Value::Path(ref b)) if b.pts[0].p == [5., 0.] && b.closed), "{v:?}");
    }
    #[test]
    fn project_access() {
        assert_eq!(num("thisComp.layer('A').effect('Slider Control')('Slider')"), 42.);
        assert_eq!(num("thisComp.layer(1).transform.position[0]"), 100.);
        assert_eq!(num("thisComp.layer('A').position.valueAtTime(0.5)[1]"), 25.);
        assert_eq!(num("thisComp.width / thisComp.numLayers + index"), 502.);
        assert_eq!(num("linear(time, 0, 4, 0, 100)"), 50.);
    }
    #[test]
    fn loops_and_wiggle() {
        assert!((ex(0, "position", "loopOut('cycle')", 1.25).unwrap().v2()[0] - 25.).abs() < 1e-6);
        assert!((ex(0, "position", "loopOut('pingpong')", 1.25).unwrap().v2()[0] - 75.).abs() < 1e-6);
        assert!((ex(0, "position", "loopOut('offset')", 1.25).unwrap().v2()[0] - 125.).abs() < 1e-6);
        assert!((ex(0, "position", "loopOut('continue')", 1.5).unwrap().v2()[0] - 150.).abs() < 1e-3);
        let (a, b) = (ex(1, "position", "wiggle(2, 30)", 1.3).unwrap(), ex(1, "position", "wiggle(2, 30)", 1.3).unwrap());
        // Layer id berbeda antar setup, jadi hanya cek amplitudo wajar.
        for v in [a, b] {
            assert!((v.v2()[0] - 50.).abs() < 40.);
        }
    }
    #[test]
    fn text_result() {
        let (mut p, id) = setup();
        let c = p.comp_mut(id).unwrap();
        c.layers[1].root.child_mut("text").unwrap().prop_mut("text").unwrap().expr = Some("`${Math.floor(time)}`.padStart(3, '0') + ' ' + thisLayer.name".into());
        let c = p.comp(id).unwrap();
        let pr = c.layers[1].root.child("text").unwrap().prop("text").unwrap();
        assert_eq!(eval_prop(&p, c, &c.layers[1], pr, 2.5).text(), "002 B");
    }
    #[test]
    fn errors_do_not_crash() {
        assert!(ex(1, "rotation", "while(true){}", 0.).unwrap_err().contains("lama"));
        assert!(ex(1, "rotation", "foo + 1", 0.).unwrap_err().contains("foo"));
        assert!(ex(1, "rotation", "(1 +", 0.).is_err());
        assert!(ex(1, "rotation", "thisComp.layer('Z').position", 0.).is_err());
        assert!(ex(1, "rotation", "function f(){return f()} f()", 0.).is_err());
        assert!(ex(1, "position", "5", 0.).is_err());
        assert!(ex(1, "rotation", &"(".repeat(5000), 0.).is_err());
        for s in [")", "'abc", "a.", "{", "1 2", "var", "[1,,2]", "`${`", "é=1;é"] {
            let _ = ex(1, "rotation", s, 0.);
        }
    }
    #[test]
    fn circular_reference_is_reported() {
        let (mut p, id) = setup();
        let c = p.comp_mut(id).unwrap();
        c.layers[0].tr_mut("rotation").expr = Some("thisComp.layer('B').rotation".into());
        c.layers[1].tr_mut("rotation").expr = Some("thisComp.layer('A').rotation".into());
        let c = p.comp(id).unwrap();
        assert!(eval_prop_result(&p, c, &c.layers[0], c.layers[0].tr("rotation"), 0.).is_err());
        eval_prop(&p, c, &c.layers[0], c.layers[0].tr("rotation"), 0.);
    }
    /// Potongan acak tidak boleh menghentikan program atau berputar tanpa akhir.
    #[test]
    fn random_sources_are_safe() {
        const W: &[&str] = &["(", ")", "[", "]", "{", "}", ",", ";", ":", "?", "?.", "...", "=", "=>", "+", "-", "*", "/", "**", "==", "&&", "??", ">>>", "~", "!", "1", "0", "-3", "1e9", "'ab'", "/a+/g", "x", "value", "time", "thisLayer", "thisProperty", "position", "text", "style", "let", "const", "function", "return", "if", "else", "for", "of", "in", "while", "do", "switch", "case", "default", "try", "catch", "throw", "new", "Array", "Math", "JSON", ".length", ".map", ".sort", ".splice", ".slice", ".points", ".toFixed", ".replace", ".setFontSize", ".repeat", ".padStart", ".fill", ".propertyGroup", ".key", ".smooth", "loopOut", "createPath", "fromComp", "wiggle", "\n"];
        for i in 0..6000u64 {
            let n = 1 + hash(i) % 14;
            let s: Vec<&str> = (0..n).map(|k| W[(hash(i * 64 + k) % W.len() as u64) as usize]).collect();
            let _ = ex(1, ["position", "rotation"][i as usize % 2], &s.join(" "), 1.);
        }
    }
    #[test]
    fn hsl_roundtrip() {
        for c in [[0.2, 0.5, 0.9], [1., 0., 0.], [0.3, 0.3, 0.3]] {
            let h = rgb_to_hsl(c[0], c[1], c[2]);
            let r = hsl_to_rgb(h[0], h[1], h[2]);
            assert!(c.iter().zip(r).all(|(a, b)| (a - b).abs() < 1e-9), "{c:?} {r:?}");
        }
    }
}
#[cfg(test)]
mod v16_tests {
    use super::*;
    use crate::{new_group, Comp, ItemKind, Marker};
    #[test]
    fn fungsi_tambahan_ekspresi() {
        let mut p = Project::default();
        let mut c = Comp::new(640, 360, 25., 4.);
        (c.start, c.phase) = (50, -90.);
        c.markers.push(Marker::at(1., "m"));
        let mut l = Layer::new("teks", LayerKind::Text, 4., [640., 360.]);
        l.note = "judul".into();
        l.three_d = true;
        l.tr_mut("rotation").set_key(1., Value::Num(10.));
        l.tr_mut("rotation").set_key(2., Value::Num(20.));
        let mut k = Layer::new("K", LayerKind::Camera, 4., [640., 360.]);
        if let Some(q) = k.root.child_mut("camera").and_then(|g| g.prop_mut("zoom")) { q.value = Value::Num(777.) }
        k.tr_mut("position").value = Value::V3([320., 180., -777.]);
        c.layers = vec![l, k, Layer::new("L", LayerKind::Light, 4., [640., 360.])];
        let id = p.add("c", ItemKind::Comp(c), None);
        let c = p.comp(id).unwrap();
        let l = &c.layers[0];
        let _ = new_group("text", [1.; 2]);
        let go = |s: &str, k: &str| run(s, &Env { proj: &p, comp: c, layer: l, prop: l.root.groups().find_map(|g| g.prop(k)).unwrap(), t: 1.5 }, Value::Num(0.));
        let n = |s: &str| go(s, "rotation").unwrap_or_else(|e| panic!("{s}: {e}")).num();
        assert_eq!([n("rotation.nextKey(time).value"), n("rotation.previousKey(time).value"), n("thisComp.layerByComment('judul').index"), n("thisComp.shutterPhase"), n("thisComp.displayStartTime")], [20., 10., 1., -90., 2.]);
        assert_eq!([n("thisComp.layer('K').cameraOption.zoom"), n("thisComp.layer('L').lightOption.intensity"), n("materialOption.specularIntensity"), n("thisLayer.castsShadows"), n("eval('1+2')*2")], [777., 100., 30., 0., 6.]);
        assert_eq!([n("thisProject.linearBlending ? 1 : 2"), n("thisComp.marker.key(1).url === '' ? 3 : 4"), n("fromCompVec([10,0])[0] > 1 ? 1 : 0")], [2., 3., 1.]);
        assert!(go("text.sourceText.style.apaSaja", "rotation").is_err() && go("rotation.nextKey(3)", "rotation").is_err());
        let st = text_style("text.sourceText.style.setFauxBold(true).setFontSize(20, 0, 2).setHorizontalScaling(50)", &Env { proj: &p, comp: c, layer: l, prop: l.root.child("text").unwrap().prop("text").unwrap(), t: 0. }, Value::Text("abcd".into())).unwrap();
        assert_eq!((st["bold"].num(), st["hscale"].num()), (1., 50.));
        let r = crate::rich::parse(st["runs"].text());
        assert!(r.len() == 1 && (r[0].a, r[0].z, r[0].s.size) == (0, 2, Some(20.)));
    }
}
