//! Mesin ekspresi: subset JavaScript yang ditulis sendiri, dengan API animasi
//! (`wiggle`, `loopOut`, `thisComp.layer(...)`, `linear`, `ease`, ...).
use crate::anim::Prop;
use crate::eval::{eval_prop_result, layer_matrix, layer_to_comp};
use crate::model::*;
use crate::noise::{hash, noise1, rnd};
use crate::registry::{group_spec, prop_spec};
use crate::value::Value;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::rc::Rc;

// ---------- Leksikal ----------
#[derive(Clone, Debug, PartialEq)]
enum T {
    Num(f64),
    Str(String),
    Tpl(Vec<(String, Option<String>)>),
    Id(String),
    P(&'static str),
    Eof,
}
struct Tok {
    t: T,
    nl: bool,
    line: usize,
}
const PUNCT: &[&str] = &[
    "===", "!==", "**=", "...", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "++", "--", "+=", "-=", "*=", "/=", "%=", "**", "+", "-", "*", "/", "%", "=", "<", ">", "!",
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
        let t = if c.is_ascii_digit() || (c == '.' && s.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let b = i;
            while i < s.len() && (s[i].is_ascii_digit() || s[i] == '.' || matches!(s[i], 'e' | 'E') || (matches!(s[i], '+' | '-') && matches!(s[i - 1], 'e' | 'E'))) {
                i += 1;
            }
            let x: String = s[b..i].iter().collect();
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
                        cur.push(match s.get(i) { Some('n') | Some('r') => '\n', Some('t') => '\t', Some(&x) => x, None => return Err("teks tidak ditutup".into()) });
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
            let p = PUNCT.iter().find(|p| p.chars().enumerate().all(|(k, x)| s.get(i + k) == Some(&x)));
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
}
#[derive(Debug)]
struct Fun {
    params: Vec<(String, Option<E>)>,
    body: Vec<S>,
}
#[derive(Debug)]
enum S {
    Ex(E),
    Let(Vec<(String, Option<E>)>),
    If(E, Vec<S>, Vec<S>),
    For(Option<Box<S>>, Option<E>, Option<E>, Vec<S>),
    ForOf(String, E, Vec<S>),
    While(E, Vec<S>),
    Ret(Option<E>),
    Break,
    Continue,
    Block(Vec<S>),
    Fun(String, Rc<Fun>),
    Try(Vec<S>, Vec<S>),
}
struct Parser {
    t: Vec<Tok>,
    i: usize,
    depth: u32,
}
fn parse(src: &str) -> R<Vec<S>> {
    let mut p = Parser { t: lex(src)?, i: 0, depth: 0 };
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
            let n = self.id()?;
            let e = if self.eat("=") { Some(self.assign()?) } else { None };
            v.push((n, e));
            if !self.eat(",") {
                return Ok(S::Let(v));
            }
        }
    }
    fn stmt(&mut self) -> R<S> {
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
            "for" => {
                self.next();
                self.want("(")?;
                let mut init = None;
                if !self.is(";") {
                    let d = self.eat("var") || self.eat("let") || self.eat("const");
                    if d && matches!(&self.t[self.i + 1].t, T::Id(s) if s == "of") {
                        let n = self.id()?;
                        self.next();
                        let e = self.expr()?;
                        self.want(")")?;
                        return Ok(S::ForOf(n, e, self.body()?));
                    }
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
                self.want("catch")?;
                if self.eat("(") {
                    self.id()?;
                    self.want(")")?;
                }
                Ok(S::Try(a, self.block()?))
            }
            _ => {
                let e = self.expr()?;
                self.end()?;
                Ok(S::Ex(e))
            }
        }
    }
    fn params(&mut self) -> R<Vec<(String, Option<E>)>> {
        self.want("(")?;
        let mut v = vec![];
        while !self.eat(")") {
            let n = self.id()?;
            let d = if self.eat("=") { Some(self.assign()?) } else { None };
            v.push((n, d));
            if !self.is(")") {
                self.want(",")?;
            }
        }
        Ok(v)
    }
    fn fun(&mut self) -> R<Rc<Fun>> {
        let params = self.params()?;
        Ok(Rc::new(Fun { params, body: self.block()? }))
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
            let params = if self.is("(") { self.params()? } else { vec![(self.id()?, None)] };
            self.want("=>")?;
            let body = if self.is("{") { self.block()? } else { vec![S::Ret(Some(self.assign()?))] };
            return Ok(E::Fun(Rc::new(Fun { params, body })));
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
            _ => return Ok(l),
        };
        if !matches!(l, E::Var(_) | E::Idx(..) | E::Mem(..)) {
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
                    "??" => ("??", 1), "||" => ("||", 2), "&&" => ("&&", 3),
                    "==" | "===" => ("==", 4), "!=" | "!==" => ("!=", 4),
                    "<" => ("<", 5), ">" => (">", 5), "<=" => ("<=", 5), ">=" => (">=", 5),
                    "+" => ("+", 6), "-" => ("-", 6), "*" => ("*", 7), "/" => ("/", 7), "%" => ("%", 7), "**" => ("**", 8),
                    _ => break,
                },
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
        for op in ["-", "+", "!"] {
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
        let mut e = self.primary()?;
        loop {
            if self.eat(".") {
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
            v.push(self.assign()?);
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
            T::Tpl(p) => {
                let mut v = vec![];
                for (s, e) in p {
                    let e = match e {
                        Some(x) => Some(Parser { t: lex(&x)?, i: 0, depth: 0 }.expr()?),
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
                    let k = match self.next() { T::Id(s) | T::Str(s) => s, T::Num(n) => fmt(n), _ => return self.err("kunci objek tidak valid") };
                    let e = if self.eat(":") { self.assign()? } else { E::Var(k.clone()) };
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
    base: Value,
    steps: Cell<u32>,
    seed: Cell<u64>,
    calls: Cell<u64>,
    cid: u64,
}

/// Pembaca piksel layer untuk `sampleImage`: (proyek, comp, layer, titik, radius, sesudah efek, waktu).
pub type Sampler = Box<dyn Fn(&Project, u64, u64, [f64; 2], [f64; 2], bool, f64) -> [f64; 4] + Send + Sync>;
pub static SAMPLER: std::sync::OnceLock<Sampler> = std::sync::OnceLock::new();
thread_local! {
    static SAMPLING: Cell<bool> = const { Cell::new(false) };
    static CACHE: RefCell<HashMap<String, Rc<Vec<S>>>> = RefCell::new(HashMap::new());
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}
const MAX_STEPS: u32 = 400_000;
/// Batas gabungan rekursi fungsi dan referensi antar properti; menjaga stack thread.
const MAX_DEPTH: u32 = 72;

/// Periksa sintaks tanpa menjalankan.
pub fn check(src: &str) -> R<()> {
    parse(src).map(|_| ())
}

pub fn run(src: &str, e: &Env, base: Value) -> R<Value> {
    let ast = CACHE.with(|c| -> R<_> {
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
    })?;
    if DEPTH.get() > MAX_DEPTH {
        return Err("Referensi ekspresi melingkar".into());
    }
    DEPTH.set(DEPTH.get() + 6);
    let cid = e.proj.comps().find(|c| std::ptr::eq(c.2, e.comp)).map_or(0, |c| c.0);
    let seed = hash(e.layer.id) ^ e.prop.key.bytes().fold(7, |a, b| hash(a ^ b as u64));
    let vm = Vm { e, base, steps: Cell::new(0), seed: Cell::new(seed), calls: Cell::new(0), cid };
    let r = vm.program(&ast);
    let r = r.and_then(|v| vm.output(v));
    DEPTH.set(DEPTH.get() - 6);
    r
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
        Ok(match (&self.base, &v) {
            (_, V::U) => return Err("Ekspresi tidak menghasilkan nilai".into()),
            (Value::Text(_), v) => Value::Text(self.text(v)?),
            (Value::Path(_) | Value::Curve(_) | Value::Data(_), _) => self.base.clone(),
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
        self.steps.set(self.steps.get() + 1);
        if self.steps.get() > MAX_STEPS { Err("Ekspresi terlalu lama (loop tak berujung?)".into()) } else { Ok(()) }
    }
    fn hoist(&self, b: &[S], sc: &Rc<Scope>) {
        for s in b {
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
                    sc.vars.borrow_mut().insert(n.clone(), x);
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
            S::ForOf(n, e, b) => {
                let list = match self.deref(self.ev(e, sc)?)? {
                    V::A(a) => a.borrow().clone(),
                    V::S(s) => s.chars().map(|c| st(c.to_string())).collect(),
                    _ => return Err("for..of butuh larik".into()),
                };
                for x in list {
                    sc.vars.borrow_mut().insert(n.clone(), x);
                    body!(b);
                }
            }
            S::Ret(e) => return Ok(Flow::Ret(match e { Some(e) => self.ev(e, sc)?, None => V::U })),
            S::Break => return Ok(Flow::Break),
            S::Continue => return Ok(Flow::Cont),
            S::Block(b) => return self.block(b, sc, last),
            S::Fun(..) => {}
            S::Try(a, b) => return self.block(a, sc, last).or_else(|_| self.block(b, sc, last)),
        }
        Ok(Flow::Next)
    }
    fn truthy(&self, v: &V) -> R<bool> {
        Ok(match self.deref(v.clone())? { V::U => false, V::B(b) => b, V::N(n) => n != 0. && !n.is_nan(), V::S(s) => !s.is_empty(), _ => true })
    }
    /// Referensi properti → nilainya.
    fn deref(&self, v: V) -> R<V> {
        if let V::Prop(c, l, p) = v { self.prop_value(c, l, p, self.e.t) } else { Ok(v) }
    }
    fn num(&self, v: &V) -> R<f64> {
        match self.deref(v.clone())? {
            V::N(n) => Ok(n),
            V::B(b) => Ok(b as u8 as f64),
            V::S(s) => Ok(s.trim().parse().unwrap_or(f64::NAN)),
            V::A(a) => a.borrow().first().map_or(Ok(0.), |x| self.num(x)),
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
            E::Var(n) => match sc.get(n) { Some(v) => v, None => self.global(n)? },
            E::Arr(v) => arr(v.iter().map(|x| self.ev(x, sc).and_then(|v| self.deref(v))).collect::<R<_>>()?),
            E::Obj(v) => V::O(Rc::new(RefCell::new(v.iter().map(|(k, e)| Ok((k.clone(), self.ev(e, sc)?))).collect::<R<_>>()?))),
            E::Un(op, x) => {
                let v = self.ev(x, sc)?;
                match *op {
                    "!" => V::B(!self.truthy(&v)?),
                    "typeof" => st(match self.deref(v)? { V::N(_) => "number", V::S(_) => "string", V::B(_) => "boolean", V::U => "undefined", V::F(..) | V::Nat(..) => "function", _ => "object" }),
                    "-" => self.bin("*", v, V::N(-1.))?,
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
                    _ => self.member(o, &self.text(&i)?)?,
                }
            }
            E::Call(f, a) => {
                let f = self.ev(f, sc)?;
                let a = a.iter().map(|x| self.ev(x, sc)).collect::<R<Vec<_>>>()?;
                self.call(f, a)?
            }
            E::Fun(f) => V::F(f.clone(), sc.clone()),
        })
    }
    fn store(&self, l: &E, v: V, sc: &Rc<Scope>) -> R<()> {
        match l {
            E::Var(n) => {
                if !sc.set(n, v.clone()) {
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
                _ => Err("Tidak bisa menugaskan ke nilai ini".into()),
            },
            E::Mem(o, k) => match self.ev(o, sc)? {
                V::O(o) => {
                    o.borrow_mut().insert(k.clone(), v);
                    Ok(())
                }
                _ => Err(format!("Properti '{k}' hanya bisa dibaca")),
            },
            _ => Err("Sasaran penugasan tidak valid".into()),
        }
    }
    fn bin(&self, op: &str, a: V, b: V) -> R<V> {
        let (a, b) = (self.deref(a)?, self.deref(b)?);
        let f = |x: f64, y: f64| match op { "+" => x + y, "-" => x - y, "*" => x * y, "/" => x / y, "%" => x % y, _ => x.powf(y) };
        Ok(match op {
            "==" | "!=" => {
                let eq = match (&a, &b) {
                    (V::U, V::U) => true,
                    (V::U, _) | (_, V::U) => false,
                    (V::S(x), V::S(y)) => x == y,
                    (V::Layer(_, x), V::Layer(_, y)) => x == y,
                    (V::A(x), V::A(y)) => Rc::ptr_eq(x, y),
                    _ => self.num(&a)? == self.num(&b)?,
                };
                V::B(eq == (op == "=="))
            }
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
            "time" => V::N(self.e.t),
            "value" => self.from_value(self.base.clone(), self.e.layer, &self.e.prop.key),
            "thisComp" => V::Comp(c),
            "thisLayer" => V::Layer(c, l),
            "thisProperty" => V::Prop(c, l, self.e.prop.uid),
            "Math" => V::Math,
            "NaN" => V::N(f64::NAN),
            "Infinity" => V::N(f64::INFINITY),
            "wiggle" | "loopOut" | "loopIn" | "valueAtTime" | "velocityAtTime" | "key" | "nearestKey" => V::Nat(n.into(), Some(Box::new(V::Prop(c, l, self.e.prop.uid)))),
            "numKeys" | "velocity" | "speed" => return self.member(V::Prop(c, l, self.e.prop.uid), n),
            "linear" | "ease" | "easeIn" | "easeOut" | "clamp" | "random" | "gaussRandom" | "seedRandom" | "noise" | "length" | "add" | "sub" | "mul" | "div" | "normalize" | "dot"
            | "cross" | "lookAt" | "degreesToRadians" | "radiansToDegrees" | "timeToFrames" | "framesToTime" | "timeToTimecode" | "posterizeTime" | "comp" | "parseInt" | "parseFloat"
            | "Number" | "String" | "isNaN" | "hslToRgb" | "rgbToHsl" => V::Nat(n.into(), None),
            _ => return self.member(V::Layer(c, l), n).map_err(|_| format!("'{n}' tidak dikenal")),
        })
    }
    fn find_in(&self, c: u64, l: u64, g: &'a Group, name: &str) -> Option<V> {
        let k = norm(name);
        let k = match k.as_str() {
            "anchorpoint" => "anchor", "rotationz" | "zrotation" => "rotation", "rotationx" => "rotationx", "sourcetext" => "text", "pointofinterest" => "target",
            "maskpath" => "path", "maskopacity" => "opacity", "maskfeather" => "feather", "maskexpansion" => "expansion", "audiolevels" => "level", "content" => "contents", x => x,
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
                    "bgColor" => nums(&[m.bg[0], m.bg[1], m.bg[2], 1.]),
                    "name" => st(self.e.proj.item(*c).map_or("", |i| &i.name)),
                    "marker" => V::Marks(*c, 0),
                    "activeCamera" => m.layers.iter().find(|l| l.kind == LayerKind::Camera).map_or(V::U, |l| V::Layer(*c, l.id)),
                    "layer" => V::Nat(k.into(), Some(Box::new(o))),
                    _ => return bad("Komposisi"),
                })
            }
            V::Layer(c, l) => {
                let (cm, y) = (self.comp(*c)?, self.layer(*c, *l)?);
                let sz = self.e.proj.layer_size(cm, y);
                Ok(match k {
                    "index" => V::N(cm.index_of(*l).map_or(0., |i| i as f64 + 1.)),
                    "name" => st(&y.name),
                    "inPoint" => V::N(y.tin),
                    "outPoint" => V::N(y.tout),
                    "startTime" => V::N(y.start),
                    "width" => V::N(sz[0]),
                    "height" => V::N(sz[1]),
                    "active" => V::B(y.visible && y.active(self.e.t)),
                    "enabled" => V::B(y.visible),
                    "hasParent" => V::B(y.parent.is_some()),
                    "parent" => y.parent.map_or(V::U, |p| V::Layer(*c, p)),
                    "marker" => V::Marks(*c, *l),
                    "source" => match y.kind { LayerKind::Item(i) if self.e.proj.comp(i).is_some() => V::Comp(i), _ => V::U },
                    "effect" | "mask" | "content" | "toComp" | "toWorld" | "sourceRectAtTime" | "sampleImage" => V::Nat(k.into(), Some(Box::new(o))),
                    "timeRemap" => y.root.child("remap").and_then(|g| g.prop("time")).map_or(V::U, |p| V::Prop(*c, *l, p.uid)),
                    _ => match self.find_in(*c, *l, &y.root, k).or_else(|| y.root.groups().filter(|g| matches!(g.kind.as_str(), "transform" | "camera" | "light" | "audio")).find_map(|g| self.find_in(*c, *l, g, k))) {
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
                    _ => match self.find_in(*c, *l, g, k) { Some(v) => v, None => return bad(&g.name) },
                })
            }
            V::Prop(c, l, p) => {
                let (y, pr) = (self.layer(*c, *l)?, self.prop(*c, *l, *p)?);
                Ok(match k {
                    "value" => self.deref(o)?,
                    "numKeys" => V::N(pr.keys.len() as f64),
                    "name" => st(&pr.key),
                    "velocity" => return self.velocity(*c, *l, *p, self.e.t),
                    "speed" => V::N(self.vec(&self.velocity(*c, *l, *p, self.e.t)?)?.iter().map(|x| x * x).sum::<f64>().sqrt()),
                    "wiggle" | "loopOut" | "loopIn" | "valueAtTime" | "velocityAtTime" | "key" | "nearestKey" => V::Nat(k.into(), Some(Box::new(o))),
                    _ => {
                        let _ = y;
                        return self.member(self.deref(o)?, k);
                    }
                })
            }
            V::Marks(c, l) => match k {
                "numKeys" => Ok(V::N(self.marks(*c, *l)?.len() as f64)),
                "key" | "nearestKey" => Ok(V::Nat(k.into(), Some(Box::new(o)))),
                _ => bad("Marker"),
            },
            V::O(m) => Ok(m.borrow().get(k).cloned().unwrap_or(V::U)),
            V::S(s) if k == "length" => Ok(V::N(s.chars().count() as f64)),
            V::A(a) if k == "length" => Ok(V::N(a.borrow().len() as f64)),
            V::S(_) | V::A(_) | V::N(_) => Ok(V::Nat(k.into(), Some(Box::new(o)))),
            _ => bad("Nilai ini"),
        }
    }
    fn marks(&self, c: u64, l: u64) -> R<Vec<(f64, String)>> {
        Ok(if l == 0 {
            self.comp(c)?.markers.iter().map(|m| (m.t, m.text.clone())).collect()
        } else {
            let y = self.layer(c, l)?;
            y.markers.iter().map(|m| (y.to_comp(m.t), m.text.clone())).collect()
        })
    }
    fn velocity(&self, c: u64, l: u64, p: u64, t: f64) -> R<V> {
        let h = 0.001;
        let d = self.bin("-", self.prop_value(c, l, p, t + h)?, self.prop_value(c, l, p, t - h)?)?;
        self.bin("/", d, V::N(2. * h))
    }
    fn call(&self, f: V, a: Vec<V>) -> R<V> {
        match f {
            V::F(f, up) => {
                if DEPTH.get() > MAX_DEPTH {
                    return Err("Rekursi terlalu dalam".into());
                }
                let sc = Rc::new(Scope { vars: Default::default(), up: Some(up) });
                for (i, (n, d)) in f.params.iter().enumerate() {
                    let v = match (a.get(i), d) { (Some(v), _) if !matches!(v, V::U) => v.clone(), (_, Some(d)) => self.ev(d, &sc)?, _ => V::U };
                    sc.vars.borrow_mut().insert(n.clone(), v);
                }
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
                self.seed.set(if tl { s } else { s ^ hash(self.e.t.to_bits()) });
                self.calls.set(if tl { 0 } else { 1 << 32 });
                V::U
            }
            "random" | "gaussRandom" => {
                if self.calls.get() == 0 && self.seed.get() == (hash(self.e.layer.id) ^ self.e.prop.key.bytes().fold(7, |a, b| hash(a ^ b as u64))) {
                    self.seed.set(self.seed.get() ^ hash(self.e.t.to_bits()));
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
            "timeToFrames" => V::N((self.n(a, 0, self.e.t)? * self.n(a, 1, fps)? + 1e-6).floor()),
            "framesToTime" => V::N(self.n(a, 0, 0.)? / self.n(a, 1, fps)?),
            "timeToTimecode" => st(self.e.comp.timecode(self.n(a, 0, self.e.t)?)),
            // Hanya memengaruhi pembacaan nilai properti ini pada waktu yang dibulatkan.
            "posterizeTime" => V::N((self.e.t * self.n(a, 0, fps)?).floor() / self.n(a, 0, fps)?),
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
                    v => { let s = self.text(&v)?; m.layers.iter().find(|l| l.name == s) }
                };
                l.map(|l| V::Layer(*c, l.id)).ok_or(format!("Layer '{}' tidak ada", self.text(&self.arg(a, 0)?)?))
            }
            V::Layer(c, l) => {
                let (cm, y) = (self.comp(*c)?, self.layer(*c, *l)?);
                let grp = |k: &str| y.root.child(k).ok_or(format!("Layer tidak punya {k}"));
                match f {
                    "effect" => self.child(*c, *l, grp("effects")?, &self.arg(a, 0)?, "Efek"),
                    "mask" => self.child(*c, *l, grp("masks")?, &self.arg(a, 0)?, "Mask"),
                    "content" => self.child(*c, *l, grp("contents")?, &self.arg(a, 0)?, "Isi"),
                    "sampleImage" => {
                        let p = self.vec(&self.arg(a, 0)?)?;
                        let r = match a.get(1) { Some(v) => self.vec(v)?, None => vec![0.5, 0.5] };
                        let post = a.get(2).is_none_or(|v| !matches!(v, V::B(false)));
                        let t = self.n(a, 3, self.e.t)?;
                        let f = SAMPLER.get().ok_or("sampleImage belum tersedia di sini")?;
                        // Layer yang membaca dirinya sendiri tidak boleh berputar tanpa akhir.
                        if SAMPLING.with(|s| s.replace(true)) { return Ok(nums(&[0.; 4])) }
                        struct Off;
                        impl Drop for Off { fn drop(&mut self) { SAMPLING.with(|s| s.set(false)) } }
                        let _off = Off;
                        Ok(nums(&f(self.e.proj, *c, *l, [p.first().copied().unwrap_or(0.), p.get(1).copied().unwrap_or(0.)], [r.first().copied().unwrap_or(0.5), r.get(1).copied().unwrap_or(0.5)], post, t)))
                    }
                    "sourceRectAtTime" => {
                        let s = self.e.proj.layer_size(cm, y);
                        Ok(V::O(Rc::new(RefCell::new([("top", 0.), ("left", 0.), ("width", s[0]), ("height", s[1])].into_iter().map(|(k, v)| (k.to_string(), V::N(v))).collect()))))
                    }
                    _ => {
                        let mut p = self.vec(&self.arg(a, 0)?)?;
                        p.resize(3, 0.);
                        let (p, t) = ([p[0], p[1], p[2]], self.n(a, 1, self.e.t)?);
                        if f == "toWorld" {
                            return Ok(nums(&layer_matrix(self.e.proj, cm, y, t).transform_point3(p.into()).to_array()));
                        }
                        layer_to_comp(self.e.proj, cm, y, t, p).map(|v| nums(&v)).ok_or("Titik di belakang kamera".into())
                    }
                }
            }
            V::Group(..) => self.call(o, a.to_vec()),
            V::Prop(c, l, p) => self.prop_method((*c, *l, *p), f, a),
            V::Marks(c, l) => {
                let m = self.marks(*c, *l)?;
                let i = if f == "key" { self.n(a, 0, 1.)? as usize } else { let t = self.n(a, 0, self.e.t)?; 1 + (0..m.len()).min_by(|x, y| (m[*x].0 - t).abs().total_cmp(&(m[*y].0 - t).abs())).unwrap_or(0) };
                let k = m.get(i.wrapping_sub(1)).ok_or("Marker tidak ada")?;
                Ok(V::O(Rc::new(RefCell::new([("time".to_string(), V::N(k.0)), ("comment".into(), st(&k.1)), ("index".into(), V::N(i as f64))].into_iter().collect()))))
            }
            V::N(n) => match f {
                "toFixed" => Ok(st(format!("{:.*}", self.n(a, 0, 0.)?.clamp(0., 20.) as usize, n))),
                "toString" => Ok(st(fmt(*n))),
                _ => Err(format!("Angka tidak punya '{f}'")),
            },
            V::S(s) => self.str_method(s, f, a),
            V::A(v) => self.arr_method(v, f, a),
            _ => Err(format!("'{f}' bukan fungsi")),
        }
    }
    fn prop_method(&self, (c, l, p): (u64, u64, u64), f: &str, a: &[V]) -> R<V> {
        let (cm, y, pr) = (self.comp(c)?, self.layer(c, l)?, self.prop(c, l, p)?);
        let t = self.e.t;
        let val = |lt: f64| self.from_value(pr.at(lt), y, &pr.key);
        match f {
            "valueAtTime" => self.prop_value(c, l, p, self.n(a, 0, t)?),
            "velocityAtTime" => self.velocity(c, l, p, self.n(a, 0, t)?),
            "key" | "nearestKey" => {
                let i = if f == "key" { self.n(a, 0, 1.)? as usize } else { let x = y.local(self.n(a, 0, t)?); 1 + (0..pr.keys.len()).min_by(|i, j| (pr.keys[*i].t - x).abs().total_cmp(&(pr.keys[*j].t - x).abs())).unwrap_or(0) };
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
            _ => {
                let _ = cm;
                Err(format!("Properti tidak punya '{f}'"))
            }
        }
    }
    fn str_method(&self, s: &str, f: &str, a: &[V]) -> R<V> {
        let ch: Vec<char> = s.chars().collect();
        let n = ch.len() as f64;
        let cut = |x: f64, y: f64| st(ch.iter().skip(x.clamp(0., n) as usize).take((y.clamp(0., n) - x.clamp(0., n)).max(0.) as usize).collect::<String>());
        let neg = |x: f64| if x < 0. { n + x } else { x };
        Ok(match f {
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
    #[test]
    fn hsl_roundtrip() {
        for c in [[0.2, 0.5, 0.9], [1., 0., 0.], [0.3, 0.3, 0.3]] {
            let h = rgb_to_hsl(c[0], c[1], c[2]);
            let r = hsl_to_rgb(h[0], h[1], h[2]);
            assert!(c.iter().zip(r).all(|(a, b)| (a - b).abs() < 1e-9), "{c:?} {r:?}");
        }
    }
}
