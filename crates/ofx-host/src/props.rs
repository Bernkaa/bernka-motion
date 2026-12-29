//! Property set OpenFX.
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::Mutex;

pub type Status = c_int;
pub const OK: Status = 0;
pub const FAILED: Status = 1;
pub const UNKNOWN: Status = 3;
pub const UNSUPPORTED: Status = 5;
pub const MEMORY: Status = 8;
pub const BAD_HANDLE: Status = 9;
pub const BAD_INDEX: Status = 10;
pub const YES: Status = 12;
pub const DEFAULT: Status = 14;

/// Pointer milik plugin disimpan sebagai angka supaya set boleh dipakai lintas thread.
#[derive(Clone, Debug)]
pub enum V {
    P(Vec<usize>),
    S(Vec<CString>),
    D(Vec<f64>),
    I(Vec<i32>),
}
impl V {
    fn len(&self) -> usize {
        match self { V::P(v) => v.len(), V::S(v) => v.len(), V::D(v) => v.len(), V::I(v) => v.len() }
    }
}
#[derive(Default)]
pub struct Props(Mutex<HashMap<String, (V, V)>>);
impl Clone for Props {
    fn clone(&self) -> Self {
        Props(Mutex::new(self.0.lock().unwrap().clone()))
    }
}
pub fn cs(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}
/// # Safety
/// `p` nol atau string C yang sah.
pub unsafe fn text(p: *const c_char) -> String {
    if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() }
}
impl Props {
    pub fn put(&self, k: &str, v: V) {
        self.0.lock().unwrap().insert(k.into(), (v.clone(), v));
    }
    /// Ganti nilai tanpa memindahkan string yang isinya sama; plugin boleh masih memegang pointernya.
    pub fn set(&self, k: &str, v: V) {
        let mut m = self.0.lock().unwrap();
        match m.get_mut(k) {
            Some((V::S(a), _)) if matches!(&v, V::S(b) if *a == *b) => {}
            Some(x) => x.0 = v,
            None => { m.insert(k.into(), (v.clone(), v)); }
        }
    }
    pub fn s(&self, k: &str, v: &str) { self.set(k, V::S(vec![cs(v)])) }
    pub fn ss(&self, k: &str, v: &[&str]) { self.set(k, V::S(v.iter().map(|s| cs(s)).collect())) }
    pub fn i(&self, k: &str, v: i32) { self.set(k, V::I(vec![v])) }
    pub fn is(&self, k: &str, v: &[i32]) { self.set(k, V::I(v.to_vec())) }
    pub fn d(&self, k: &str, v: f64) { self.set(k, V::D(vec![v])) }
    pub fn ds(&self, k: &str, v: &[f64]) { self.set(k, V::D(v.to_vec())) }
    pub fn p(&self, k: &str, v: *const c_void) { self.set(k, V::P(vec![v as usize])) }
    pub fn strs(&self, k: &str) -> Vec<String> {
        match self.0.lock().unwrap().get(k) { Some((V::S(v), _)) => v.iter().map(|s| s.to_string_lossy().into_owned()).collect(), _ => vec![] }
    }
    pub fn str(&self, k: &str) -> String {
        self.strs(k).into_iter().next().unwrap_or_default()
    }
    pub fn nums(&self, k: &str) -> Vec<f64> {
        match self.0.lock().unwrap().get(k) { Some((V::D(v), _)) => v.clone(), Some((V::I(v), _)) => v.iter().map(|v| *v as f64).collect(), _ => vec![] }
    }
    pub fn num(&self, k: &str) -> f64 {
        self.nums(k).first().copied().unwrap_or(0.)
    }
}

type H = *const Props;
/// Isi `n` nilai mulai dari `at`.
unsafe fn write<T: Clone>(h: H, k: *const c_char, at: c_int, n: c_int, whole: bool, new: impl Fn(usize) -> T, fill: T, pick: fn(&mut V) -> Option<&mut Vec<T>>, wrap: fn(Vec<T>) -> V) -> Status {
    let Some(h) = h.as_ref() else { return BAD_HANDLE };
    if at < 0 || n < 0 || at as i64 + n as i64 > 1 << 20 { return BAD_INDEX }
    let k = text(k);
    let mut m = h.0.lock().unwrap();
    let e = m.entry(k).or_insert_with(|| (wrap(vec![]), wrap(vec![])));
    if pick(&mut e.0).is_none() {
        // Jenis yang tidak cocok mengganti isinya; host lain juga longgar di sini.
        if e.0.len() > 0 && !whole { return UNKNOWN }
        e.0 = wrap(vec![]);
    }
    let Some(v) = pick(&mut e.0) else { return UNKNOWN };
    if whole { v.truncate(n as usize) }
    if v.len() < (at + n) as usize { v.resize((at + n) as usize, fill) }
    for i in 0..n as usize { v[at as usize + i] = new(i) }
    OK
}
unsafe fn read<T>(h: H, k: *const c_char, at: c_int, n: c_int, mut out: impl FnMut(usize, T), get: impl Fn(&V, usize) -> Option<T>) -> Status {
    let Some(h) = h.as_ref() else { return BAD_HANDLE };
    if at < 0 || n < 0 { return BAD_INDEX }
    let k = text(k);
    let m = h.0.lock().unwrap();
    let Some((v, _)) = m.get(&k) else {
        if std::env::var_os("BERNKA_OFX_JEJAK").is_some() { eprintln!("properti tidak ada: {k}") }
        return UNKNOWN;
    };
    for i in 0..n as usize {
        if at as usize + i >= v.len() { return BAD_INDEX }
        match get(v, at as usize + i) { Some(x) => out(i, x), None => return UNKNOWN }
    }
    OK
}
fn as_d(v: &V, i: usize) -> Option<f64> {
    match v { V::D(v) => v.get(i).copied(), V::I(v) => v.get(i).map(|v| *v as f64), _ => None }
}
fn as_i(v: &V, i: usize) -> Option<i32> {
    match v { V::I(v) => v.get(i).copied(), V::D(v) => v.get(i).map(|v| *v as i32), _ => None }
}
fn as_p(v: &V, i: usize) -> Option<*mut c_void> {
    if let V::P(v) = v { v.get(i).map(|v| *v as *mut c_void) } else { None }
}
/// Pointer ini berlaku sampai propertinya diganti atau setnya dibuang, sesuai aturan OpenFX.
fn as_s(v: &V, i: usize) -> Option<*mut c_char> {
    if let V::S(v) = v { v.get(i).map(|v| v.as_ptr() as *mut c_char) } else { None }
}
macro_rules! setters { ($($one:ident $many:ident $c:ty, $t:ty, $v:ident, $conv:expr, $fill:expr;)*) => { $(
    unsafe extern "C" fn $one(h: H, k: *const c_char, i: c_int, x: $c) -> Status {
        let f: unsafe fn($c) -> $t = $conv;
        let x = f(x);
        write(h, k, i, 1, false, |_| x.clone(), $fill, |v| if let V::$v(v) = v { Some(v) } else { None }, V::$v)
    }
    unsafe extern "C" fn $many(h: H, k: *const c_char, n: c_int, x: *const $c) -> Status {
        if x.is_null() && n > 0 { return FAILED }
        let f: unsafe fn($c) -> $t = $conv;
        write(h, k, 0, n, true, |i| f(*x.add(i)), $fill, |v| if let V::$v(v) = v { Some(v) } else { None }, V::$v)
    }
)* } }
setters! {
    set_p set_pn *mut c_void, usize, P, |p| p as usize, 0;
    set_s set_sn *const c_char, CString, S, |p| cs(&text(p)), CString::default();
    set_d set_dn f64, f64, D, |v| v, 0.;
    set_i set_in c_int, i32, I, |v| v, 0;
}
macro_rules! getters { ($($one:ident $many:ident $t:ty, $f:ident;)*) => { $(
    unsafe extern "C" fn $one(h: H, k: *const c_char, i: c_int, o: *mut $t) -> Status {
        if o.is_null() { return FAILED }
        read(h, k, i, 1, |_, v| *o = v, $f)
    }
    unsafe extern "C" fn $many(h: H, k: *const c_char, n: c_int, o: *mut $t) -> Status {
        if o.is_null() { return FAILED }
        read(h, k, 0, n, |i, v| *o.add(i) = v, $f)
    }
)* } }
getters! {
    get_p get_pn *mut c_void, as_p;
    get_s get_sn *mut c_char, as_s;
    get_d get_dn f64, as_d;
    get_i get_in c_int, as_i;
}
unsafe extern "C" fn reset(h: H, k: *const c_char) -> Status {
    let Some(h) = h.as_ref() else { return BAD_HANDLE };
    match h.0.lock().unwrap().get_mut(&text(k)) { Some(v) => { v.0 = v.1.clone(); OK } None => UNKNOWN }
}
unsafe extern "C" fn dimension(h: H, k: *const c_char, n: *mut c_int) -> Status {
    let Some(h) = h.as_ref() else { return BAD_HANDLE };
    match h.0.lock().unwrap().get(&text(k)) { Some(v) if !n.is_null() => { *n = v.0.len() as c_int; OK } _ => UNKNOWN }
}
/// Susunan fungsi persis seperti `OfxPropertySuiteV1`.
#[repr(transparent)]
pub struct Table(pub [*const c_void; 18]);
unsafe impl Sync for Table {}
pub static SUITE: Table = Table([
    set_p as *const c_void, set_s as *const c_void, set_d as *const c_void, set_i as *const c_void,
    set_pn as *const c_void, set_sn as *const c_void, set_dn as *const c_void, set_in as *const c_void,
    get_p as *const c_void, get_s as *const c_void, get_d as *const c_void, get_i as *const c_void,
    get_pn as *const c_void, get_sn as *const c_void, get_dn as *const c_void, get_in as *const c_void,
    reset as *const c_void, dimension as *const c_void,
]);
