//! Plugin OpenFX kecil untuk uji otomatis, ditulis langsung memakai API C.
//! `uji.gain` mengalikan warna dan bisa rusak atau macet sesuai permintaan; `uji.echo` membaca frame lain.
#![allow(clippy::missing_safety_doc)]
use std::ffi::{c_char, c_int, c_void, CStr};
use std::sync::atomic::{AtomicPtr, Ordering::Relaxed};

type H = *const c_void;
#[repr(C)]
struct Host { host: H, fetch: unsafe extern "C" fn(H, *const c_char, c_int) -> *const c_void }
#[repr(C)]
pub struct Plugin {
    api: *const c_char,
    api_version: c_int,
    id: *const c_char,
    major: u32,
    minor: u32,
    set_host: unsafe extern "C" fn(*const c_void),
    main: unsafe extern "C" fn(*const c_char, H, H, H) -> c_int,
}
unsafe impl Sync for Plugin {}
static HOST: AtomicPtr<Host> = AtomicPtr::new(std::ptr::null_mut());
unsafe extern "C" fn set_host(h: *const c_void) {
    HOST.store(h as *mut Host, Relaxed);
}
/// Fungsi ke-`i` dari sebuah suite.
unsafe fn f<T: Copy>(suite: &CStr, i: usize) -> T {
    let h = &*HOST.load(Relaxed);
    let s = (h.fetch)(h.host, suite.as_ptr(), 1).cast::<usize>();
    assert!(!s.is_null());
    std::mem::transmute_copy(&*s.add(i))
}
const PROP: &CStr = c"OfxPropertySuite";
const FX: &CStr = c"OfxImageEffectSuite";
const PAR: &CStr = c"OfxParameterSuite";
unsafe fn set_s(p: H, k: &CStr, i: c_int, v: &CStr) { f::<unsafe extern "C" fn(H, *const c_char, c_int, *const c_char) -> c_int>(PROP, 1)(p, k.as_ptr(), i, v.as_ptr()); }
unsafe fn set_d(p: H, k: &CStr, i: c_int, v: f64) { f::<unsafe extern "C" fn(H, *const c_char, c_int, f64) -> c_int>(PROP, 2)(p, k.as_ptr(), i, v); }
unsafe fn set_i(p: H, k: &CStr, i: c_int, v: c_int) { f::<unsafe extern "C" fn(H, *const c_char, c_int, c_int) -> c_int>(PROP, 3)(p, k.as_ptr(), i, v); }
unsafe fn get_p(p: H, k: &CStr) -> *mut c_void { let mut o = std::ptr::null_mut(); f::<unsafe extern "C" fn(H, *const c_char, c_int, *mut *mut c_void) -> c_int>(PROP, 8)(p, k.as_ptr(), 0, &mut o); o }
unsafe fn get_s(p: H, k: &CStr) -> String { let mut o: *mut c_char = std::ptr::null_mut(); f::<unsafe extern "C" fn(H, *const c_char, c_int, *mut *mut c_char) -> c_int>(PROP, 9)(p, k.as_ptr(), 0, &mut o); if o.is_null() { String::new() } else { CStr::from_ptr(o).to_string_lossy().into() } }
unsafe fn get_d(p: H, k: &CStr) -> f64 { let mut o = 0.; f::<unsafe extern "C" fn(H, *const c_char, c_int, *mut f64) -> c_int>(PROP, 10)(p, k.as_ptr(), 0, &mut o); o }
unsafe fn get_i(p: H, k: &CStr, i: c_int) -> c_int { let mut o = 0; f::<unsafe extern "C" fn(H, *const c_char, c_int, *mut c_int) -> c_int>(PROP, 11)(p, k.as_ptr(), i, &mut o); o }
unsafe fn props(e: H) -> H { let mut o = std::ptr::null(); f::<unsafe extern "C" fn(H, *mut H) -> c_int>(FX, 0)(e, &mut o); o }
unsafe fn pset(e: H) -> H { let mut o = std::ptr::null(); f::<unsafe extern "C" fn(H, *mut H) -> c_int>(FX, 1)(e, &mut o); o }
unsafe fn define_clip(e: H, n: &CStr) { let mut o = std::ptr::null(); f::<unsafe extern "C" fn(H, *const c_char, *mut H) -> c_int>(FX, 2)(e, n.as_ptr(), &mut o); set_s(o, c"OfxImageEffectPropSupportedComponents", 0, c"OfxImageComponentRGBA"); set_i(o, c"OfxImageEffectPropTemporalClipAccess", 0, 1) }
unsafe fn define(e: H, ty: &CStr, n: &CStr) -> H { let mut o = std::ptr::null(); f::<unsafe extern "C" fn(H, *const c_char, *const c_char, *mut H) -> c_int>(PAR, 0)(pset(e), ty.as_ptr(), n.as_ptr(), &mut o); o }
unsafe fn param(e: H, n: &CStr) -> H { let mut o = std::ptr::null(); f::<unsafe extern "C" fn(H, *const c_char, *mut H, *mut H) -> c_int>(PAR, 1)(pset(e), n.as_ptr(), &mut o, std::ptr::null_mut()); o }
unsafe fn num(e: H, n: &CStr, t: f64) -> f64 { let mut o = 0f64; f::<unsafe extern "C" fn(H, f64, ...) -> c_int>(PAR, 5)(param(e, n), t, &mut o as *mut f64); o }
unsafe fn int(e: H, n: &CStr) -> c_int { let mut o: c_int = 0; f::<unsafe extern "C" fn(H, ...) -> c_int>(PAR, 4)(param(e, n), &mut o as *mut c_int); o }

struct Img { props: H, b: [i32; 4], row: isize, px: *mut u8 }
impl Img {
    unsafe fn get(e: H, clip: &CStr, t: f64) -> Option<Img> {
        let mut c = std::ptr::null();
        f::<unsafe extern "C" fn(H, *const c_char, *mut H, *mut H) -> c_int>(FX, 3)(e, clip.as_ptr(), &mut c, std::ptr::null_mut());
        let mut i = std::ptr::null();
        if f::<unsafe extern "C" fn(H, f64, H, *mut H) -> c_int>(FX, 5)(c, t, std::ptr::null(), &mut i) != 0 { return None }
        assert_eq!(get_s(i, c"OfxImageEffectPropPixelDepth"), "OfxBitDepthFloat");
        Some(Img { props: i, b: std::array::from_fn(|k| get_i(i, c"OfxImagePropBounds", k as c_int)), row: get_i(i, c"OfxImagePropRowBytes", 0) as isize, px: get_p(i, c"OfxImagePropData").cast() })
    }
    unsafe fn at(&self, x: i32, y: i32) -> Option<*mut [f32; 4]> {
        (x >= self.b[0] && y >= self.b[1] && x < self.b[2] && y < self.b[3]).then(|| self.px.offset((y - self.b[1]) as isize * self.row).cast::<[f32; 4]>().add((x - self.b[0]) as usize))
    }
}
impl Drop for Img {
    fn drop(&mut self) { unsafe { f::<unsafe extern "C" fn(H) -> c_int>(FX, 6)(self.props); } }
}
unsafe fn describe(e: H, name: &CStr) -> c_int {
    let p = props(e);
    set_s(p, c"OfxPropLabel", 0, name);
    set_s(p, c"OfxImageEffectPluginPropGrouping", 0, c"Uji");
    set_s(p, c"OfxImageEffectPropSupportedContexts", 0, c"OfxImageEffectContextFilter");
    set_s(p, c"OfxImageEffectPropSupportedPixelDepths", 0, c"OfxBitDepthFloat");
    set_i(p, c"OfxImageEffectPropTemporalClipAccess", 0, 1);
    0
}
unsafe extern "C" fn gain(a: *const c_char, e: H, i: H, _: H) -> c_int {
    match CStr::from_ptr(a).to_str().unwrap_or("") {
        "OfxActionDescribe" => describe(e, c"Uji Gain"),
        "OfxImageEffectActionDescribeInContext" => {
            // Mencetak ke stdout tidak boleh merusak saluran ke aplikasi.
            println!("halo dari plugin");
            define_clip(e, c"Source");
            define_clip(e, c"Output");
            let q = define(e, c"OfxParamTypeDouble", c"gain");
            set_s(q, c"OfxPropLabel", 0, c"Gain");
            set_d(q, c"OfxParamPropDefault", 0, 0.5);
            set_d(q, c"OfxParamPropMin", 0, 0.);
            set_d(q, c"OfxParamPropMax", 0, 10.);
            let q = define(e, c"OfxParamTypeDouble2D", c"titik");
            set_s(q, c"OfxParamPropDoubleType", 0, c"OfxParamDoubleTypeXYAbsolute");
            set_s(q, c"OfxParamPropDefaultCoordinateSystem", 0, c"OfxParamCoordinatesNormalised");
            set_d(q, c"OfxParamPropDefault", 0, 0.25);
            set_d(q, c"OfxParamPropDefault", 1, 0.75);
            let q = define(e, c"OfxParamTypeChoice", c"mode");
            for (k, n) in [c"Biasa", c"Rusak", c"Gagal", c"Preset"].iter().enumerate() { set_s(q, c"OfxParamPropChoiceOption", k as c_int, n) }
            define(e, c"OfxParamTypePushButton", c"tombol");
            0
        }
        "OfxActionInstanceChanged" => {
            if get_s(i, c"OfxPropName") == "tombol" { f::<unsafe extern "C" fn(H, ...) -> c_int>(PAR, 8)(param(e, c"gain"), 0.125f64); }
            0
        }
        "OfxImageEffectActionRender" => {
            let t = get_d(i, c"OfxPropTime");
            match int(e, c"mode") { 1 => std::process::abort(), 2 => return 1, _ => {} }
            let (Some(s), Some(o)) = (Img::get(e, c"Source", t), Img::get(e, c"Output", t)) else { return 1 };
            let g = num(e, c"gain", t) as f32;
            let mut q = [0f64; 2];
            f::<unsafe extern "C" fn(H, ...) -> c_int>(PAR, 4)(param(e, c"titik"), &mut q[0] as *mut f64, &mut q[1] as *mut f64);
            let k = get_d(i, c"OfxImageEffectPropRenderScale");
            let w: [i32; 4] = std::array::from_fn(|k| get_i(i, c"OfxImageEffectPropRenderWindow", k as c_int));
            for y in w[1]..w[3] { for x in w[0]..w[2] {
                let (Some(d), v) = (o.at(x, y), s.at(x, y).map_or([0.; 4], |p| *p)) else { return 1 };
                // Titik ditandai putih untuk memeriksa arah sumbu.
                *d = if (x as f64 + 0.5 - q[0] * k).abs() < 2. && (y as f64 + 0.5 - q[1] * k).abs() < 2. { [1.; 4] } else { [v[0] * g, v[1] * g, v[2] * g, v[3]] };
            } }
            0
        }
        _ => 14,
    }
}
unsafe extern "C" fn echo(a: *const c_char, e: H, i: H, _: H) -> c_int {
    match CStr::from_ptr(a).to_str().unwrap_or("") {
        "OfxActionDescribe" => describe(e, c"Uji Echo"),
        "OfxImageEffectActionDescribeInContext" => { define_clip(e, c"Source"); define_clip(e, c"Output"); let q = define(e, c"OfxParamTypeDouble", c"kuat"); set_d(q, c"OfxParamPropDefault", 0, 1.); 0 }
        "OfxImageEffectActionRender" => {
            // Hasil = frame 5 ke depan dikali nilai parameter pada waktu itu.
            let t = get_d(i, c"OfxPropTime");
            let (Some(s), Some(o)) = (Img::get(e, c"Source", t + 5.), Img::get(e, c"Output", t)) else { return 1 };
            let g = num(e, c"kuat", t + 5.) as f32;
            for y in o.b[1]..o.b[3] { for x in o.b[0]..o.b[2] { if let Some(d) = o.at(x, y) { *d = s.at(x, y).map_or([0.; 4], |p| (*p).map(|v| v * g)) } } }
            0
        }
        _ => 14,
    }
}
static GAIN: Plugin = Plugin { api: c"OfxImageEffectPluginAPI".as_ptr(), api_version: 1, id: c"id.bernka.uji.gain".as_ptr(), major: 1, minor: 0, set_host, main: gain };
static ECHO: Plugin = Plugin { api: c"OfxImageEffectPluginAPI".as_ptr(), api_version: 1, id: c"id.bernka.uji.echo".as_ptr(), major: 1, minor: 0, set_host, main: echo };
#[no_mangle]
pub extern "C" fn OfxGetNumberOfPlugins() -> c_int { 2 }
#[no_mangle]
pub extern "C" fn OfxGetPlugin(i: c_int) -> *const Plugin { if i == 0 { &GAIN } else { &ECHO } }
