//! Suite yang diberikan ke plugin, pemuatan berkas, dan urutan aksi render.
use crate::effect::*;
use crate::props::*;
use bm_ofx_host::*;
use std::ffi::{c_char, c_int, c_uint, c_void};
use std::fs::File;
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Condvar, Mutex, OnceLock};

type Entry = unsafe extern "C" fn(*const c_char, *const c_void, *const Props, *const Props) -> Status;
#[repr(C)]
struct OfxHost {
    host: *const Props,
    fetch: unsafe extern "C" fn(*const Props, *const c_char, c_int) -> *const c_void,
}
#[repr(C)]
struct OfxPlugin {
    api: *const c_char,
    api_version: c_int,
    id: *const c_char,
    major: c_uint,
    minor: c_uint,
    set_host: Option<unsafe extern "C" fn(*const OfxHost)>,
    main: Option<Entry>,
}
struct Shared<T>(T);
unsafe impl<T> Sync for Shared<T> {}
unsafe impl<T> Send for Shared<T> {}

const RGBA: &str = "OfxImageComponentRGBA";
const RGB: &str = "OfxImageComponentRGB";
const ALPHA: &str = "OfxImageComponentAlpha";
fn parts(c: &str) -> usize {
    match c { RGB => 3, ALPHA => 1, _ => 4 }
}
fn depth_bytes(d: &str) -> usize {
    match d { "OfxBitDepthByte" => 1, "OfxBitDepthShort" => 2, _ => 4 }
}

fn host() -> &'static OfxHost {
    static H: OnceLock<Shared<OfxHost>> = OnceLock::new();
    &H.get_or_init(|| {
        let p = Props::default();
        p.is("OfxPropAPIVersion", &[1, 4]);
        p.s("OfxPropType", "OfxTypeImageEffectHost");
        p.s("OfxPropName", "id.bernka.motion");
        p.s("OfxPropLabel", "Bernka Motion");
        p.is("OfxPropVersion", &[1, 0, 0]);
        p.s("OfxPropVersionLabel", env!("CARGO_PKG_VERSION"));
        p.i("OfxImageEffectHostPropIsBackground", 0);
        for (k, v) in [("OfxImageEffectPropSupportsOverlays", 0), ("OfxImageEffectPropSupportsMultiResolution", 1), ("OfxImageEffectPropSupportsTiles", 1), ("OfxImageEffectPropTemporalClipAccess", 1), ("OfxImageEffectPropMultipleClipDepths", 0), ("OfxImageEffectPropSupportsMultipleClipPARs", 0), ("OfxImageEffectPropSetableFrameRate", 0), ("OfxImageEffectPropSetableFielding", 0), ("OfxImageEffectInstancePropSequentialRender", 0), ("OfxImageEffectPropRenderQualityDraft", 1), ("OfxParamHostPropSupportsCustomInteract", 0), ("OfxParamHostPropSupportsStringAnimation", 0), ("OfxParamHostPropSupportsChoiceAnimation", 1), ("OfxParamHostPropSupportsStrChoiceAnimation", 0), ("OfxParamHostPropSupportsStrChoice", 0), ("OfxParamHostPropSupportsBooleanAnimation", 1), ("OfxParamHostPropSupportsCustomAnimation", 0), ("OfxParamHostPropSupportsParametricAnimation", 0), ("OfxParamHostPropMaxParameters", -1), ("OfxParamHostPropMaxPages", 0)] { p.i(k, v) }
        p.is("OfxParamHostPropPageRowColumnCount", &[0, 0]);
        p.ss("OfxImageEffectPropSupportedComponents", &[RGBA, RGB, ALPHA]);
        p.ss("OfxImageEffectPropSupportedContexts", &["OfxImageEffectContextFilter", "OfxImageEffectContextGeneral", "OfxImageEffectContextGenerator", "OfxImageEffectContextTransition"]);
        p.ss("OfxImageEffectPropSupportedPixelDepths", &["OfxBitDepthFloat", "OfxBitDepthShort", "OfxBitDepthByte"]);
        for k in ["OfxImageEffectPropOpenGLRenderSupported", "OfxImageEffectPropCudaRenderSupported", "OfxImageEffectPropCudaStreamSupported", "OfxImageEffectPropMetalRenderSupported", "OfxImageEffectPropMetalTextureSupported", "OfxImageEffectPropOpenCLRenderSupported", "OfxImageEffectPropOpenCLSupported"] { p.s(k, "false") }
        p.s("OfxImageEffectPropCPURenderSupported", "true");
        p.s("OfxImageEffectPropColourManagementStyle", "OfxImageEffectColourManagementNone");
        p.s("OfxImageEffectHostPropNativeOrigin", "kOfxImageEffectHostPropNativeOriginTopLeft");
        p.p("OfxPropHostOSHandle", std::ptr::null());
        Shared(OfxHost { host: Box::leak(Box::new(p)), fetch })
    }).0
}
unsafe extern "C" fn fetch(_: *const Props, name: *const c_char, v: c_int) -> *const c_void {
    let n = text(name);
    match (n.as_str(), v) {
        ("OfxPropertySuite", 1) => SUITE.0.as_ptr().cast(),
        ("OfxImageEffectSuite", 1) => EFFECT.0.as_ptr().cast(),
        ("OfxParameterSuite", 1) => PARAM.0.as_ptr().cast(),
        ("OfxMemorySuite", 1) => MEM.0.as_ptr().cast(),
        ("OfxMultiThreadSuite", 1) => THREAD.0.as_ptr().cast(),
        // Versi 2 hanya menambah fungsi di belakang versi 1.
        ("OfxMessageSuite", 1 | 2) => MSG.0.as_ptr().cast(),
        ("OfxProgressSuite", 1 | 2) => PROGRESS.0.as_ptr().cast(),
        ("OfxTimeLineSuite", 1) => TIMELINE.0.as_ptr().cast(),
        ("OfxParametricParameterSuite", 1) => CURVES.0.as_ptr().cast(),
        _ => std::ptr::null(),
    }
}
struct Fns<const N: usize>([*const c_void; N]);
unsafe impl<const N: usize> Sync for Fns<N> {}
macro_rules! fns { ($($f:ident),* $(,)?) => { Fns([$($f as *const c_void),*]) } }

// ---------- Saluran ke aplikasi ----------
static IO: Mutex<Option<(File, File)>> = Mutex::new(None);
pub fn attach(i: File, o: File) {
    *IO.lock().unwrap() = Some((i, o));
}
fn ask(r: &Reply) -> Option<(Ask, Vec<f32>)> {
    let mut g = IO.lock().unwrap();
    let (i, o) = g.as_mut()?;
    let a = send(o, r, &[]).and_then(|_| recv(i));
    // Aplikasi sudah tutup: tidak ada gunanya meneruskan render.
    if a.is_err() { std::process::exit(0) }
    a.ok()
}

// ---------- Image effect ----------
/// Piksel milik satu gambar; `f32` supaya selalu rata 4 byte.
pub struct Pixels {
    pub rect: Rect,
    pub comps: &'static str,
    pub depth: String,
    pub data: std::cell::UnsafeCell<Vec<f32>>,
}
unsafe impl Sync for Pixels {}
unsafe impl Send for Pixels {}
impl Pixels {
    fn new(rect: Rect, comps: &'static str, depth: &str) -> Pixels {
        let n = (rect[2] - rect[0]).max(0) as usize * (rect[3] - rect[1]).max(0) as usize * parts(comps) * depth_bytes(depth);
        Pixels { rect, comps, depth: depth.into(), data: vec![0f32; n.div_ceil(4)].into() }
    }
    fn row(&self) -> usize {
        (self.rect[2] - self.rect[0]).max(0) as usize * parts(self.comps) * depth_bytes(&self.depth)
    }
    /// Dari RGBA f32 ke susunan yang diminta plugin.
    fn from_rgba(rect: Rect, px: Vec<f32>, comps: &'static str, depth: &str) -> Pixels {
        if comps == RGBA && depth_bytes(depth) == 4 {
            return Pixels { rect, comps, depth: depth.into(), data: px.into() };
        }
        let p = Pixels::new(rect, comps, depth);
        let n = parts(comps);
        let get = |i: usize| px[i / n * 4 + if comps == ALPHA { 3 } else { i % n }];
        let len = px.len() / 4 * n;
        // SAFETY: gambar baru ini belum dibagikan ke siapa pun.
        unsafe {
            let d: *mut u8 = (*p.data.get()).as_mut_ptr().cast();
            match depth_bytes(depth) {
                1 => for i in 0..len { *d.add(i) = (get(i).clamp(0., 1.) * 255. + 0.5) as u8 },
                2 => for i in 0..len { *d.cast::<u16>().add(i) = (get(i).clamp(0., 1.) * 65535. + 0.5) as u16 },
                _ => for i in 0..len { *d.cast::<f32>().add(i) = get(i) },
            }
        }
        p
    }
    fn to_rgba(&self, pre: &str) -> Vec<f32> {
        let n = parts(self.comps);
        let len = (self.rect[2] - self.rect[0]).max(0) as usize * (self.rect[3] - self.rect[1]).max(0) as usize;
        let mut o = vec![0f32; len * 4];
        // SAFETY: render sudah selesai, plugin tidak lagi menulis.
        unsafe {
            let d: *const u8 = (*self.data.get()).as_ptr().cast();
            let get = |i: usize| -> f32 { match depth_bytes(&self.depth) { 1 => *d.add(i) as f32 / 255., 2 => *d.cast::<u16>().add(i) as f32 / 65535., _ => { let v = *d.cast::<f32>().add(i); if v.is_finite() { v } else { 0. } } } };
            for (i, q) in o.chunks_exact_mut(4).enumerate() {
                match n {
                    1 => { let a = get(i); q.copy_from_slice(&[a, a, a, a]) }
                    3 => q.copy_from_slice(&[get(i * 3), get(i * 3 + 1), get(i * 3 + 2), 1.]),
                    _ => {
                        for (c, q) in q.iter_mut().enumerate() { *q = get(i * 4 + c) }
                        if pre == "OfxImageOpaque" { q[3] = 1. }
                        if pre == "OfxImageAlphaUnPremultiplied" { let a = q[3]; q[..3].iter_mut().for_each(|v| *v *= a) }
                    }
                }
            }
        }
        o
    }
}
/// Gambar yang sedang dipegang plugin; property set harus menjadi isian pertama.
#[repr(C)]
struct Image {
    props: Props,
    px: Arc<Pixels>,
}
macro_rules! some { ($p:expr) => { match $p.as_ref() { Some(v) => v, None => return BAD_HANDLE } } }

unsafe extern "C" fn e_props(e: *const Effect, o: *mut *const Props) -> Status {
    *o = &*some!(e).props;
    OK
}
unsafe extern "C" fn e_params(e: *const Effect, o: *mut *const Effect) -> Status {
    *o = some!(e);
    OK
}
unsafe extern "C" fn clip_define(e: *const Effect, n: *const c_char, o: *mut *const Props) -> Status {
    let f = some!(e);
    let n = text(n);
    if f.clip(&n).is_null() { f.clips.lock().unwrap().push(Box::new(Clip::new(&n, e))) }
    if !o.is_null() { *o = &*(*f.clip(&n)).props }
    OK
}
unsafe extern "C" fn clip_handle(e: *const Effect, n: *const c_char, o: *mut *const Clip, p: *mut *const Props) -> Status {
    let c = some!(e).clip(&text(n));
    if c.is_null() { return UNKNOWN }
    if !o.is_null() { *o = c }
    if !p.is_null() { *p = &*(*c).props }
    OK
}
unsafe extern "C" fn clip_props(c: *const Clip, o: *mut *const Props) -> Status {
    *o = &*some!(c).props;
    OK
}
fn whole(j: &Job) -> Rect {
    [0, 0, (j.size[0] * j.scale).ceil() as i32, (j.size[1] * j.scale).ceil() as i32]
}
/// Pindahkan piksel RGBA dari kotak `a` ke kotak `b`.
fn window(a: Rect, px: &[f32], b: Rect) -> Vec<f32> {
    let (aw, bw) = ((a[2] - a[0]).max(0), (b[2] - b[0]).max(0));
    let mut o = vec![0f32; (bw * (b[3] - b[1]).max(0)) as usize * 4];
    let (x0, x1) = (a[0].max(b[0]), a[2].min(b[2]));
    if x1 <= x0 { return o }
    for y in a[1].max(b[1])..a[3].min(b[3]) {
        let (s, d) = ((((y - a[1]) * aw + x0 - a[0]) * 4) as usize, (((y - b[1]) * bw + x0 - b[0]) * 4) as usize);
        let n = ((x1 - x0) * 4) as usize;
        o[d..d + n].copy_from_slice(&px[s..s + n]);
    }
    o
}
/// Gambar clip pada waktu tertentu, diminta ke aplikasi sekali saja per render.
fn picture(e: &Effect, c: &Clip, t: f64) -> Option<Arc<Pixels>> {
    let mut v = e.images.lock().unwrap();
    if let Some(i) = v.iter().find(|i| i.0 == c.name && i.1 == t.to_bits()) { return i.2.clone() }
    let r = match ask(&Reply::Image { clip: c.name.clone(), time: t })? { (Ask::Image(r), px) => r.map(|r| (r, px)), _ => None };
    let fit = (e.props.num("OfxImageEffectPropSupportsMultiResolution") == 0.).then(|| whole(&e.job.lock().unwrap()));
    let r = r.map(|(r, px)| match fit { Some(f) if f != r => (f, window(r, &px, f)), _ => (r, px) });
    let comps = match c.props.str("OfxImageEffectPropComponents").as_str() { RGB => RGB, ALPHA => ALPHA, _ => RGBA };
    let p = r.map(|(r, px)| Arc::new(Pixels::from_rgba(r, px, comps, &c.props.str("OfxImageEffectPropPixelDepth"))));
    v.push((c.name.clone(), t.to_bits(), p.clone()));
    p
}
unsafe extern "C" fn clip_image(c: *const Clip, t: f64, _: *const [f64; 4], o: *mut *const Props) -> Status {
    let c = some!(c);
    let e = some!(c.effect);
    *o = std::ptr::null();
    let px = if c.name == "Output" { e.output.lock().unwrap().clone() } else if c.props.num("OfxImageClipPropConnected") == 0. { None } else { picture(e, c, t) };
    let Some(px) = px else { return FAILED };
    let s = e.job.lock().unwrap().scale;
    let p = Props::default();
    p.s("OfxPropType", "OfxTypeImage");
    p.s("OfxImageEffectPropPixelDepth", &px.depth);
    p.s("OfxImageEffectPropComponents", px.comps);
    p.s("OfxImageEffectPropPreMultiplication", &c.props.str("OfxImageEffectPropPreMultiplication"));
    p.ds("OfxImageEffectPropRenderScale", &[s, s]);
    p.d("OfxImagePropPixelAspectRatio", 1.);
    p.is("OfxImagePropBounds", &px.rect);
    p.is("OfxImagePropRegionOfDefinition", &px.rect);
    p.i("OfxImagePropRowBytes", px.row() as i32);
    p.s("OfxImagePropField", "OfxFieldNone");
    p.s("OfxImagePropUniqueIdentifier", &format!("{}-{t}-{:p}", c.name, Arc::as_ptr(&px)));
    p.p("OfxImagePropData", (*px.data.get()).as_ptr().cast());
    *o = Box::into_raw(Box::new(Image { props: p, px })).cast();
    OK
}
unsafe extern "C" fn clip_release(i: *const Props) -> Status {
    if i.is_null() { return BAD_HANDLE }
    let i = Box::from_raw(i as *mut Image);
    drop(i.px);
    OK
}
unsafe extern "C" fn clip_rod(c: *const Clip, t: f64, o: *mut [f64; 4]) -> Status {
    let c = some!(c);
    let e = some!(c.effect);
    let (r, s, size) = {
        let j = e.job.lock().unwrap();
        // Kotak waktu ini sudah diketahui; waktu lain perlu gambarnya.
        (if t == j.time { j.clips.iter().find(|x| x.0 == c.name).map(|x| x.1) } else { None }, j.scale, j.size)
    };
    let r = match r {
        Some(r) => Some(r),
        None if c.name == "Output" => e.output.lock().unwrap().as_ref().map(|p| p.rect),
        None if c.props.num("OfxImageClipPropConnected") != 0. => picture(e, c, t).map(|p| p.rect),
        None => return FAILED,
    };
    *o = r.map_or([0., 0., size[0], size[1]], |r| r.map(|v| v as f64 / s));
    OK
}
unsafe extern "C" fn abort(e: *const Effect) -> c_int {
    e.as_ref().is_some_and(|e| e.stop.load(Relaxed)) as c_int
}
unsafe extern "C" fn im_alloc(_: *const Effect, n: usize, o: *mut *mut c_void) -> Status {
    let mut p = std::ptr::null_mut();
    let s = alloc(std::ptr::null_mut(), n, &mut p);
    if s == OK { *o = Box::into_raw(Box::new(p)).cast() }
    s
}
unsafe extern "C" fn im_free(h: *mut *mut c_void) -> Status {
    if h.is_null() { return BAD_HANDLE }
    free(*Box::from_raw(h))
}
unsafe extern "C" fn im_lock(h: *mut *mut c_void, o: *mut *mut c_void) -> Status {
    if h.is_null() { return BAD_HANDLE }
    *o = *h;
    OK
}
unsafe extern "C" fn im_unlock(_: *mut c_void) -> Status {
    OK
}
static EFFECT: Fns<13> = fns![e_props, e_params, clip_define, clip_handle, clip_props, clip_image, clip_release, clip_rod, abort, im_alloc, im_free, im_lock, im_unlock];

// ---------- Memori ----------
/// Ukuran disimpan di 16 byte pertama; alamat yang diberikan tetap rata 16 byte.
unsafe extern "C" fn alloc(_: *mut c_void, n: usize, o: *mut *mut c_void) -> Status {
    let Some(l) = n.checked_add(16).and_then(|n| std::alloc::Layout::from_size_align(n, 16).ok()) else { return MEMORY };
    let p = std::alloc::alloc(l);
    if p.is_null() || o.is_null() { return MEMORY }
    p.cast::<usize>().write(n);
    *o = p.add(16).cast();
    OK
}
unsafe extern "C" fn free(p: *mut c_void) -> Status {
    if p.is_null() { return OK }
    let p = p.cast::<u8>().sub(16);
    let n = p.cast::<usize>().read();
    std::alloc::dealloc(p, std::alloc::Layout::from_size_align_unchecked(n + 16, 16));
    OK
}
static MEM: Fns<2> = fns![alloc, free];

// ---------- Thread ----------
thread_local! { static INDEX: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) }; }
fn cpus() -> u32 {
    std::thread::available_parallelism().map_or(1, |n| n.get() as u32)
}
type Work = unsafe extern "C" fn(c_uint, c_uint, *mut c_void);
/// Jalankan `f` untuk 0..n memakai paling banyak `cpus()` thread sekaligus.
fn spread(n: u32, f: impl Fn(u32) + Sync) {
    let next = std::sync::atomic::AtomicU32::new(0);
    let f = &f;
    std::thread::scope(|s| for _ in 0..n.min(cpus().max(2)) {
        // Plugin kadang memakai larik besar di stack.
        let _ = std::thread::Builder::new().stack_size(16 << 20).spawn_scoped(s, || loop {
            let i = next.fetch_add(1, Relaxed);
            if i >= n { break }
            INDEX.set(Some(i));
            f(i);
        });
    });
}
unsafe extern "C" fn threads(f: Option<Work>, n: c_uint, a: *mut c_void) -> Status {
    let Some(f) = f else { return FAILED };
    if INDEX.get().is_some() && n > 1 {
        // Pemanggilan bersarang dijalankan berurutan.
        let old = INDEX.get();
        for i in 0..n { INDEX.set(Some(i)); f(i, n, a) }
        INDEX.set(old);
        return OK;
    }
    let n = if n == 0 { cpus() } else { n.min(4096) };
    if n == 1 { f(0, 1, a); return OK }
    let a = a as usize;
    spread(n, |i| f(i, n, a as *mut c_void));
    OK
}
unsafe extern "C" fn ncpu(o: *mut c_uint) -> Status {
    // Di dalam render berpita, tiap pita cukup memakai satu thread.
    *o = if INDEX.get().is_some() { 1 } else { cpus() };
    OK
}
unsafe extern "C" fn index(o: *mut c_uint) -> Status {
    *o = INDEX.get().unwrap_or(0);
    OK
}
unsafe extern "C" fn spawned() -> c_int {
    INDEX.get().is_some() as c_int
}
/// Mutex yang boleh dikunci berulang oleh thread yang sama.
struct Lock(Mutex<(Option<std::thread::ThreadId>, u32)>, Condvar);
impl Lock {
    fn take(&self, wait: bool) -> bool {
        let me = std::thread::current().id();
        let mut g = self.0.lock().unwrap();
        while g.0.is_some_and(|o| o != me) {
            if !wait { return false }
            g = self.1.wait(g).unwrap();
        }
        *g = (Some(me), g.1 + 1);
        true
    }
    fn give(&self) {
        let mut g = self.0.lock().unwrap();
        g.1 = g.1.saturating_sub(1);
        if g.1 == 0 { g.0 = None; self.1.notify_one() }
    }
}
unsafe extern "C" fn m_new(o: *mut *const Lock, n: c_int) -> Status {
    let l = Lock(Mutex::new((None, 0)), Condvar::new());
    for _ in 0..n { l.take(true); }
    *o = Box::into_raw(Box::new(l));
    OK
}
unsafe extern "C" fn m_del(m: *mut Lock) -> Status {
    if m.is_null() { return BAD_HANDLE }
    drop(Box::from_raw(m));
    OK
}
unsafe extern "C" fn m_lock(m: *const Lock) -> Status {
    some!(m).take(true);
    OK
}
unsafe extern "C" fn m_unlock(m: *const Lock) -> Status {
    some!(m).give();
    OK
}
unsafe extern "C" fn m_try(m: *const Lock) -> Status {
    if some!(m).take(false) { OK } else { FAILED }
}
static THREAD: Fns<9> = fns![threads, ncpu, index, spawned, m_new, m_del, m_lock, m_unlock, m_try];

// ---------- Pesan, kemajuan, timeline ----------
extern "C" {
    fn bm_ofx_param_get();
    fn bm_ofx_param_get_at();
    fn bm_ofx_param_set();
    fn bm_ofx_param_set_at();
    fn bm_ofx_param_derivative();
    fn bm_ofx_param_integral();
    fn bm_ofx_message();
    fn bm_ofx_message_keep();
}
/// Pesan terakhir dari plugin pada tahap yang belum punya instance.
static SAID: Mutex<String> = Mutex::new(String::new());
#[no_mangle]
unsafe extern "C" fn bm_ofx_say(_: *const c_void, ty: *const c_char, t: *const c_char, _: c_int) -> Status {
    let (ty, t) = (text(ty), text(t));
    if ty == "OfxMessageError" || ty == "OfxMessageFatal" || ty == "OfxMessageWarning" { *SAID.lock().unwrap() = t.clone() }
    eprintln!("[plugin] {t}");
    // Pertanyaan dijawab ya karena tidak ada jendela di proses ini.
    if ty == "OfxMessageQuestion" { YES } else { OK }
}
unsafe extern "C" fn clear(_: *const c_void) -> Status {
    SAID.lock().unwrap().clear();
    OK
}
static MSG: Fns<3> = fns![bm_ofx_message, bm_ofx_message_keep, clear];
unsafe extern "C" fn p_start(_: *const Effect, _: *const c_char, _: *const c_char) -> Status { OK }
unsafe extern "C" fn p_update(_: *const Effect, _: f64) -> Status { OK }
unsafe extern "C" fn p_end(_: *const Effect) -> Status { OK }
static PROGRESS: Fns<3> = fns![p_start, p_update, p_end];
unsafe extern "C" fn t_get(e: *const Effect, o: *mut f64) -> Status {
    *o = some!(e).job.lock().unwrap().time;
    OK
}
unsafe extern "C" fn t_go(_: *const Effect, _: f64) -> Status { OK }
unsafe extern "C" fn t_bounds(e: *const Effect, a: *mut f64, b: *mut f64) -> Status {
    let d = some!(e).job.lock().unwrap().dur;
    *a = 0.;
    *b = (d - 1.).max(0.);
    OK
}
static TIMELINE: Fns<3> = fns![t_get, t_go, t_bounds];

// ---------- Parameter ----------
unsafe extern "C" fn p_define(e: *const Effect, ty: *const c_char, n: *const c_char, o: *mut *const Props) -> Status {
    let f = some!(e);
    let (ty, n) = (text(ty), text(n));
    let Some(k) = kind(&ty) else { return UNSUPPORTED };
    if !f.param(&n).is_null() { return 6 }
    f.params.lock().unwrap().push(Box::new(Param::new(&ty, &n, k, e)));
    if !o.is_null() { *o = &*(*f.param(&n)).props }
    OK
}
unsafe extern "C" fn p_handle(e: *const Effect, n: *const c_char, o: *mut *const Param, q: *mut *const Props) -> Status {
    let p = some!(e).param(&text(n));
    if p.is_null() { return UNKNOWN }
    if !o.is_null() { *o = p }
    if !q.is_null() { *q = &*(*p).props }
    OK
}
unsafe extern "C" fn p_set_props(e: *const Effect, o: *mut *const Props) -> Status {
    *o = &*some!(e).set;
    OK
}
unsafe extern "C" fn p_props(p: *const Param, o: *mut *const Props) -> Status {
    *o = &*some!(p).props;
    OK
}
#[no_mangle]
unsafe extern "C" fn bm_ofx_kind(p: *const Param, dim: *mut c_int) -> c_int {
    let Some(p) = p.as_ref() else { return 0 };
    let (k, d) = match p.kind { Kind::Int(n) => (1, n), Kind::Double(n) => (2, n), Kind::Str => (3, 1), _ => (0, 0) };
    *dim = d as c_int;
    k
}
/// Nilai parameter pada waktu `t`; hanya yang beranimasi yang ditanyakan lagi ke aplikasi.
fn value(p: &Param, t: Option<f64>) -> Val {
    let now = p.val.lock().unwrap().clone();
    // SAFETY: efek hidup lebih lama daripada parameternya.
    let (Some(t), Some(e)) = (t, unsafe { p.effect.as_ref() }) else { return now };
    {
        let j = e.job.lock().unwrap();
        if t == j.time || !j.moving.contains(&p.name) { return now }
    }
    let mut c = e.times.lock().unwrap();
    if !c.iter().any(|c| c.0 == t.to_bits()) {
        let Some((Ask::Params(v), _)) = ask(&Reply::Params { time: t }) else { return now };
        c.push((t.to_bits(), v));
    }
    c.iter().find(|c| c.0 == t.to_bits()).and_then(|c| c.1.get(&p.name)).cloned().unwrap_or(now)
}
#[no_mangle]
unsafe extern "C" fn bm_ofx_get(p: *const Param, has: c_int, t: f64, o: *const *mut c_void) -> Status {
    let p = some!(p);
    match value(p, (has != 0).then_some(t)) {
        Val::N(v) => for (i, v) in v.iter().take(4).enumerate() {
            let q = *o.add(i);
            if q.is_null() { continue }
            match p.kind { Kind::Int(_) => *q.cast::<c_int>() = v.round() as c_int, _ => *q.cast::<f64>() = *v }
        },
        Val::S(s) => {
            let s = cs(&s);
            let mut h = p.held.lock().unwrap();
            // Pointer lama tetap sah: OpenFX hanya menjanjikan sampai panggilan berikutnya, tetapi banyak plugin lebih lama.
            let i = h.iter().position(|x| *x == s).unwrap_or_else(|| { h.push(s); h.len() - 1 });
            if !(*o).is_null() { *(*o).cast::<*const c_char>() = h[i].as_ptr() }
        }
        Val::C(_) => return UNSUPPORTED,
    }
    OK
}
#[no_mangle]
unsafe extern "C" fn bm_ofx_set(p: *const Param, n: *const f64, s: *const c_char) -> Status {
    let p = some!(p);
    *p.val.lock().unwrap() = match p.kind { Kind::Int(d) | Kind::Double(d) => Val::N((0..d).map(|i| *n.add(i)).collect()), _ => Val::S(text(s)) };
    OK
}
/// Turunan (selisih a dan b) atau integral parameter pecahan, dihitung dari sampel tiap frame.
#[no_mangle]
unsafe extern "C" fn bm_ofx_slope(p: *const Param, a: f64, b: f64, area: c_int, o: *const *mut c_void) -> Status {
    let p = some!(p);
    let at = |t: f64| if let Val::N(v) = value(p, Some(t)) { v } else { vec![] };
    let moving = p.effect.as_ref().is_some_and(|e| e.job.lock().unwrap().moving.contains(&p.name));
    let r: Vec<f64> = if area == 0 { at(b).iter().zip(at(a)).map(|(b, a)| b - a).collect() } else {
        // Trapesium per frame; nilai yang tidak berubah cukup satu langkah.
        let n = if moving { (b - a).abs().ceil().clamp(1., 2000.) as usize } else { 1 };
        let h = (b - a) / n as f64;
        let mut s = vec![0.; 4];
        for i in 0..=n { let w = if i == 0 || i == n { h / 2. } else { h }; for (s, v) in s.iter_mut().zip(at(a + h * i as f64)) { *s += v * w } }
        s
    };
    for (i, v) in r.iter().take(4).enumerate() { let q = *o.add(i); if !q.is_null() { *q.cast::<f64>() = *v } }
    OK
}
unsafe extern "C" fn k_count(p: *const Param, o: *mut c_uint) -> Status {
    some!(p);
    *o = 0;
    OK
}
unsafe extern "C" fn k_time(_: *const Param, _: c_uint, _: *mut f64) -> Status { BAD_INDEX }
unsafe extern "C" fn k_index(_: *const Param, _: f64, _: c_int, _: *mut c_int) -> Status { FAILED }
unsafe extern "C" fn k_del(_: *const Param, _: f64) -> Status { BAD_INDEX }
unsafe extern "C" fn k_clear(_: *const Param) -> Status { OK }
unsafe extern "C" fn p_copy(a: *const Param, b: *const Param, _: f64, _: *const [f64; 2]) -> Status {
    let v = some!(b).val.lock().unwrap().clone();
    *some!(a).val.lock().unwrap() = v;
    OK
}
unsafe extern "C" fn p_begin(_: *const Effect, _: *const c_char) -> Status { OK }
unsafe extern "C" fn p_done(_: *const Effect) -> Status { OK }
static PARAM: Fns<18> = fns![p_define, p_handle, p_set_props, p_props, bm_ofx_param_get, bm_ofx_param_get_at, bm_ofx_param_derivative, bm_ofx_param_integral, bm_ofx_param_set, bm_ofx_param_set_at, k_count, k_time, k_index, k_del, k_clear, p_copy, p_begin, p_done];

// ---------- Kurva ----------
/// Hermite monoton (Fritsch-Carlson): tidak melewati titiknya.
fn curve(v: &[[f64; 2]], x: f64) -> f64 {
    let Some(i) = v.iter().rposition(|p| p[0] <= x) else { return v.first().map_or(x, |p| p[1]) };
    if i + 1 >= v.len() { return v[i][1] }
    let d = |i: usize| (v[i + 1][1] - v[i][1]) / (v[i + 1][0] - v[i][0]).max(1e-12);
    let m = |i: usize| if i == 0 { d(0) } else if i + 1 == v.len() { d(i - 1) } else { let (a, b) = (d(i - 1), d(i)); if a * b <= 0. { 0. } else { 2. * a * b / (a + b) } };
    let h = v[i + 1][0] - v[i][0];
    let t = (x - v[i][0]) / h.max(1e-12);
    let (t2, t3) = (t * t, t * t * t);
    (2. * t3 - 3. * t2 + 1.) * v[i][1] + (t3 - 2. * t2 + t) * h * m(i) + (3. * t2 - 2. * t3) * v[i + 1][1] + (t3 - t2) * h * m(i + 1)
}
unsafe fn with<R>(p: *const Param, i: c_int, f: impl FnOnce(&mut Vec<[f64; 2]>) -> R) -> Option<R> {
    let p = p.as_ref()?;
    if p.kind != Kind::Curve || !(0..64).contains(&i) { return None }
    let mut g = p.val.lock().unwrap();
    let Val::C(c) = &mut *g else { return None };
    if c.len() <= i as usize { c.resize(i as usize + 1, vec![]) }
    Some(f(&mut c[i as usize]))
}
unsafe extern "C" fn c_value(p: *const Param, i: c_int, _: f64, x: f64, o: *mut f64) -> Status {
    with(p, i, |v| *o = curve(v, x)).map_or(BAD_HANDLE, |_| OK)
}
unsafe extern "C" fn c_count(p: *const Param, i: c_int, _: f64, o: *mut c_int) -> Status {
    with(p, i, |v| *o = v.len() as c_int).map_or(BAD_HANDLE, |_| OK)
}
unsafe extern "C" fn c_nth(p: *const Param, i: c_int, _: f64, n: c_int, k: *mut f64, o: *mut f64) -> Status {
    with(p, i, |v| v.get(n as usize).map(|q| { *k = q[0]; *o = q[1] })).map_or(BAD_HANDLE, |r| r.map_or(BAD_INDEX, |_| OK))
}
fn add(v: &mut Vec<[f64; 2]>, k: f64, x: f64) {
    v.retain(|p| p[0] != k);
    let i = v.partition_point(|p| p[0] < k);
    v.insert(i, [k, x]);
}
unsafe extern "C" fn c_set(p: *const Param, i: c_int, _: f64, n: c_int, k: f64, x: f64, _: bool) -> Status {
    with(p, i, |v| if (n as usize) < v.len() { v.remove(n as usize); add(v, k, x); OK } else { BAD_INDEX }).unwrap_or(BAD_HANDLE)
}
unsafe extern "C" fn c_add(p: *const Param, i: c_int, _: f64, k: f64, x: f64, _: bool) -> Status {
    with(p, i, |v| add(v, k, x)).map_or(BAD_HANDLE, |_| OK)
}
unsafe extern "C" fn c_del(p: *const Param, i: c_int, n: c_int) -> Status {
    with(p, i, |v| if (n as usize) < v.len() { v.remove(n as usize); OK } else { BAD_INDEX }).unwrap_or(BAD_HANDLE)
}
unsafe extern "C" fn c_clear(p: *const Param, i: c_int) -> Status {
    with(p, i, |v| v.clear()).map_or(BAD_HANDLE, |_| OK)
}
static CURVES: Fns<7> = fns![c_value, c_count, c_nth, c_set, c_add, c_del, c_clear];

// ---------- Pemuatan dan render ----------
struct Plug {
    id: String,
    version: [u32; 2],
    raw: *const OfxPlugin,
    main: Entry,
    loaded: bool,
    /// Deskripsi dalam konteks terpilih.
    desc: Option<(String, Box<Effect>)>,
}
pub struct Lib {
    file: String,
    plugs: Vec<Plug>,
    /// Instance per (plugin, efek), yang terakhir dipakai di belakang.
    live: Vec<(usize, u64, Box<Effect>)>,
}
pub fn load(f: &Path) -> Result<Lib, String> {
    // SAFETY: memuat kode plugin memang tujuan proses ini.
    unsafe {
        #[cfg(windows)]
        let l: libloading::Library = libloading::os::windows::Library::load_with_flags(f, 0x8).map_err(|e| format!("tidak bisa dimuat: {e}"))?.into();
        #[cfg(not(windows))]
        let l = libloading::Library::new(f).map_err(|e| format!("tidak bisa dimuat: {e}"))?;
        let l: &'static libloading::Library = Box::leak(Box::new(l));
        if let Ok(s) = l.get::<unsafe extern "C" fn(*const OfxHost) -> Status>(b"OfxSetHost\0") { s(host()); }
        let n = l.get::<unsafe extern "C" fn() -> c_int>(b"OfxGetNumberOfPlugins\0").map_err(|_| "bukan plugin OpenFX")?;
        let g = l.get::<unsafe extern "C" fn(c_int) -> *const OfxPlugin>(b"OfxGetPlugin\0").map_err(|_| "bukan plugin OpenFX")?;
        let mut plugs: Vec<Plug> = vec![];
        for i in 0..n().clamp(0, 10_000) {
            let Some(p) = g(i).as_ref() else { continue };
            let Some(main) = p.main else { continue };
            if text(p.api) != "OfxImageEffectPluginAPI" || p.api_version != 1 { continue }
            let (id, version) = (text(p.id), [p.major, p.minor]);
            // Versi terbaru menang bila satu berkas memuat beberapa versi.
            if let Some(q) = plugs.iter_mut().find(|q| q.id == id) {
                if q.version < version { *q = Plug { id, version, raw: p, main, loaded: false, desc: None } }
                continue;
            }
            plugs.push(Plug { id, version, raw: p, main, loaded: false, desc: None });
        }
        let b = f.ancestors().find(|p| p.extension().is_some_and(|e| e == "bundle")).unwrap_or(f);
        Ok(Lib { file: b.to_string_lossy().into(), plugs, live: vec![] })
    }
}
fn act(m: Entry, a: &str, h: *const c_void, i: Option<&Props>, o: Option<&Props>) -> Status {
    let a = cs(a);
    let q = |p: Option<&Props>| p.map_or(std::ptr::null(), |p| p as *const Props);
    // SAFETY: semua handle dibuat oleh proses ini dan masih hidup.
    unsafe { m(a.as_ptr(), h, q(i), q(o)) }
}
fn why(s: Status) -> String {
    let m = std::mem::take(&mut *SAID.lock().unwrap());
    if !m.is_empty() { return m }
    match s { 4 => "membutuhkan fitur yang tidak ada di aplikasi ini".into(), 5 => "tidak mendukung format gambar ini".into(), 8 | 1001 => "kehabisan memori".into(), 15 => "lisensinya tidak ditemukan".into(), 1002 => "gagal merender di GPU".into(), s => format!("melapor gagal (kode {s})") }
}
const CTX: &str = "OfxImageEffectContext";
impl Plug {
    fn describe(&mut self, file: &str) -> Result<(), String> {
        if self.desc.is_some() { return Ok(()) }
        SAID.lock().unwrap().clear();
        // SAFETY: struktur ini milik berkas plugin yang tidak pernah dibongkar.
        unsafe {
            if !self.loaded {
                if let Some(f) = (*self.raw).set_host { f(host()) }
                let s = act(self.main, "OfxActionLoad", std::ptr::null(), None, None);
                if s != OK && s != DEFAULT { return Err(why(s)) }
                self.loaded = true;
            }
        }
        let d = Effect::descriptor(file);
        let s = act(self.main, "OfxActionDescribe", (&*d as *const Effect).cast(), None, None);
        if s != OK && s != DEFAULT { return Err(why(s)) }
        if d.props.str("OfxImageEffectPropCPURenderSupported") == "false" { return Err("hanya berjalan di GPU".into()) }
        let have = d.props.strs("OfxImageEffectPropSupportedContexts");
        let Some(c) = ["Filter", "General", "Transition", "Generator"].iter().map(|c| format!("{CTX}{c}")).find(|c| have.contains(c)) else { return Err("hanya untuk konteks yang tidak didukung".into()) };
        let e = Effect::descriptor(file);
        // Properti dari tahap pertama ikut dibawa.
        let mut e = e;
        *e.props = (*d.props).clone();
        e.props.s("OfxImageEffectPropContext", &c);
        let i = Props::default();
        i.s("OfxImageEffectPropContext", &c);
        let s = act(self.main, "OfxImageEffectActionDescribeInContext", (&*e as *const Effect).cast(), Some(&i), None);
        if s != OK && s != DEFAULT { return Err(why(s)) }
        self.desc = Some((c, e));
        Ok(())
    }
}
impl Lib {
    pub fn scan(mut self) -> Scan {
        let mut o = Scan::default();
        for p in &mut self.plugs {
            if let Err(e) = p.describe(&self.file) { o.skipped.push((p.id.clone(), e)); continue }
            let Some((c, d)) = &p.desc else { continue };
            let name = [d.props.str("OfxPropLabel"), d.props.str("OfxPropLongLabel"), p.id.clone()].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            if d.props.num("OfxImageEffectPluginPropObsolete") != 0. { continue }
            o.plugins.push(PluginDesc {
                id: p.id.clone(), label: name, group: d.props.str("OfxImageEffectPluginPropGrouping"), note: d.props.str("OfxPropPluginDescription"), version: p.version,
                context: c.trim_start_matches(CTX).into(), temporal: d.props.num("OfxImageEffectPropTemporalClipAccess") != 0.,
                params: d.params.lock().unwrap().iter().map(|p| p.describe()).collect(),
                clips: d.clips.lock().unwrap().iter().filter(|c| c.name != "Output").map(|c| ClipDesc { name: c.name.clone(), label: c.props.str("OfxPropLabel"), optional: c.props.num("OfxImageClipPropOptional") != 0., mask: c.props.num("OfxImageClipPropIsMask") != 0. }).collect(),
            });
        }
        o
    }
    /// Siapkan instance dengan nilai untuk pekerjaan ini.
    fn ready(&mut self, j: Job) -> Result<(Entry, usize), String> {
        let k = self.plugs.iter().position(|p| p.id == j.plugin).ok_or("plugin tidak ada di berkas ini")?;
        self.plugs[k].describe(&self.file)?;
        let (main, raw) = (self.plugs[k].main, self.plugs[k].raw);
        let at = self.live.iter().position(|l| l.0 == k && l.1 == j.uid);
        let fresh = at.is_none();
        let e = match at {
            Some(i) => self.live.remove(i).2,
            None => {
                if self.live.len() >= 24 { let (o, _, e) = self.live.remove(0); act(self.plugs[o].main, "OfxActionDestroyInstance", (&*e as *const Effect).cast(), None, None); }
                let (c, d) = self.plugs[k].desc.as_ref().ok_or("plugin belum siap")?;
                d.instance(c, raw.cast())
            }
        };
        e.props.ds("OfxImageEffectPropProjectSize", &j.size);
        e.props.ds("OfxImageEffectPropProjectExtent", &j.size);
        e.props.d("OfxImageEffectInstancePropEffectDuration", j.dur);
        e.props.d("OfxImageEffectPropFrameRate", j.fps);
        for p in e.params.lock().unwrap().iter() {
            let v = match j.params.get(&p.name) { Some(v) => v.clone(), None if fresh => p.default(j.size), None => continue };
            p.props.i("OfxParamPropIsAnimating", j.moving.contains(&p.name) as i32);
            *p.val.lock().unwrap() = v;
        }
        let depths = e.props.strs("OfxImageEffectPropSupportedPixelDepths");
        let depth = ["OfxBitDepthFloat", "OfxBitDepthShort", "OfxBitDepthByte"].into_iter().find(|d| depths.iter().any(|x| x == d)).unwrap_or("OfxBitDepthFloat");
        for c in e.clips.lock().unwrap().iter() {
            let on = c.name == "Output" || j.clips.iter().any(|x| x.0 == c.name);
            let have = c.props.strs("OfxImageEffectPropSupportedComponents");
            let mask = c.props.num("OfxImageClipPropIsMask") != 0.;
            let comps = if mask { [ALPHA, RGBA, RGB] } else { [RGBA, RGB, ALPHA] }.into_iter().find(|x| have.iter().any(|h| h == x)).unwrap_or(RGBA);
            let p = &c.props;
            p.i("OfxImageClipPropConnected", on as i32);
            for k in ["OfxImageEffectPropPixelDepth", "OfxImageClipPropUnmappedPixelDepth"] { p.s(k, if on { depth } else { "OfxBitDepthNone" }) }
            for k in ["OfxImageEffectPropComponents", "OfxImageClipPropUnmappedComponents"] { p.s(k, if on { comps } else { "OfxImageComponentNone" }) }
            p.s("OfxImageEffectPropPreMultiplication", if comps == RGB { "OfxImageOpaque" } else { "OfxImageAlphaPremultiplied" });
            p.d("OfxImagePropPixelAspectRatio", 1.);
            for k in ["OfxImageEffectPropFrameRate", "OfxImageEffectPropUnmappedFrameRate"] { p.d(k, j.fps) }
            for k in ["OfxImageEffectPropFrameRange", "OfxImageEffectPropUnmappedFrameRange"] { p.ds(k, &[0., (j.dur - 1.).max(0.)]) }
            p.s("OfxImageClipPropFieldOrder", "OfxFieldNone");
            p.i("OfxImageClipPropContinuousSamples", 0);
            // Beberapa plugin (gaya Natron) membaca ukuran asli sumbernya.
            p.is("OfxImageClipPropFormat", &[0, 0, j.size[0] as i32, j.size[1] as i32]);
        }
        let mut j = j;
        if e.props.num("OfxImageEffectPropSupportsMultiResolution") == 0. {
            // Plugin ini menuntut semua gambar seukuran proyek dan mulai dari titik nol.
            let r = whole(&j);
            j.clips.iter_mut().for_each(|c| c.1 = r);
        }
        *e.job.lock().unwrap() = j.clone();
        e.times.lock().unwrap().clear();
        e.images.lock().unwrap().clear();
        *e.output.lock().unwrap() = None;
        if fresh {
            let s = act(main, "OfxActionCreateInstance", (&*e as *const Effect).cast(), None, None);
            if s != OK && s != DEFAULT { return Err(why(s)) }
            // Nilai dari proyek menang atas yang ditulis plugin saat dibuat.
            for p in e.params.lock().unwrap().iter() { if let Some(v) = j.params.get(&p.name) { *p.val.lock().unwrap() = v.clone() } }
        }
        self.live.push((k, j.uid, e));
        Ok((main, self.live.len() - 1))
    }
    pub fn render(&mut self, j: Job) -> (Reply, Vec<f32>) {
        SAID.lock().unwrap().clear();
        match self.draw(j) { Ok(r) => r, Err(e) => (Reply::Fail(e), vec![]) }
    }
    fn draw(&mut self, j: Job) -> Result<(Reply, Vec<f32>), String> {
        let (t, s, size) = (j.time, j.scale, j.size);
        let (main, at) = self.ready(j)?;
        let e = &*self.live[at].2;
        let j = e.job.lock().unwrap().clone();
        let h: *const c_void = (e as *const Effect).cast();
        // Preferensi clip: plugin boleh meminta komponen dan bentuk alpha tertentu.
        let o = Props::default();
        let names: Vec<String> = e.clips.lock().unwrap().iter().map(|c| c.name.clone()).collect();
        for n in &names {
            // SAFETY: clip hidup selama instance hidup.
            let p = unsafe { &(*e.clip(n)).props };
            o.s(&format!("OfxImageClipPropComponents_{n}"), &p.str("OfxImageEffectPropComponents"));
            o.s(&format!("OfxImageClipPropDepth_{n}"), &p.str("OfxImageEffectPropPixelDepth"));
            o.d(&format!("OfxImageClipPropPAR_{n}"), 1.);
        }
        o.d("OfxImageEffectPropFrameRate", j.fps);
        o.s("OfxImageClipPropFieldOrder", "OfxFieldNone");
        // Hasil dianggap tembus kecuali plugin mengatakan lain.
        o.s("OfxImageEffectPropPreMultiplication", "OfxImageAlphaPremultiplied");
        for k in ["OfxImageClipPropContinuousSamples", "OfxImageEffectFrameVarying"] { o.i(k, 0) }
        o.is("OfxImageClipPropFormat", &[0, 0, size[0] as i32, size[1] as i32]);
        if act(main, "OfxImageEffectActionGetClipPreferences", h, None, Some(&o)) == OK {
            for n in &names {
                let p = unsafe { &(*e.clip(n)).props };
                if p.num("OfxImageClipPropConnected") == 0. { continue }
                for (a, b) in [("Components", "Components"), ("Depth", "PixelDepth")] {
                    let v = o.str(&format!("OfxImageClipProp{a}_{n}"));
                    if [RGBA, RGB, ALPHA, "OfxBitDepthFloat", "OfxBitDepthShort", "OfxBitDepthByte"].contains(&v.as_str()) { p.s(&format!("OfxImageEffectProp{b}"), &v) }
                }
            }
        }
        let pre = o.str("OfxImageEffectPropPreMultiplication");
        // Luas hasil.
        let i = Props::default();
        i.d("OfxPropTime", t);
        i.ds("OfxImageEffectPropRenderScale", &[s, s]);
        let main_clip = ["Source", "SourceFrom"].into_iter().map(String::from).chain(names.iter().filter(|n| *n != "Output").cloned()).find_map(|n| j.clips.iter().find(|c| c.0 == n)).map(|c| c.1);
        let full = [0., 0., size[0], size[1]];
        let gen = self.plugs[self.live[at].0].desc.as_ref().is_some_and(|d| d.0.ends_with("Generator"));
        let base = if gen { full } else { main_clip.map_or(full, |r| r.map(|v| v as f64 / s)) };
        let o = Props::default();
        o.ds("OfxImageEffectPropRegionOfDefinition", &base);
        let mut rod = base;
        if act(main, "OfxImageEffectActionGetRegionOfDefinition", h, Some(&i), Some(&o)) == OK {
            let v = o.nums("OfxImageEffectPropRegionOfDefinition");
            if v.len() == 4 && v.iter().all(|v| v.is_finite()) { rod = [v[0], v[1], v[2], v[3]] }
        }
        // Bidang tak hingga dipotong ke proyek; sisanya boleh melebar sampai setengah proyek.
        let inf = rod[0] <= -2e9 || rod[2] >= 2e9;
        let lim = if inf { full } else { [base[0].min(-size[0] / 2.), base[1].min(-size[1] / 2.), base[2].max(size[0] * 1.5), base[3].max(size[1] * 1.5)] };
        let r: Rect = [(rod[0].max(lim[0]) * s + 1e-6).floor() as i32, (rod[1].max(lim[1]) * s + 1e-6).floor() as i32, (rod[2].min(lim[2]) * s - 1e-6).ceil() as i32, (rod[3].min(lim[3]) * s - 1e-6).ceil() as i32];
        if r[2] <= r[0] || r[3] <= r[1] { return Ok((Reply::Done([0; 4]), vec![])) }
        // Identitas.
        let i = Props::default();
        i.d("OfxPropTime", t);
        i.s("OfxImageEffectPropFieldToRender", "OfxFieldNone");
        i.is("OfxImageEffectPropRenderWindow", &r);
        i.ds("OfxImageEffectPropRenderScale", &[s, s]);
        let o = Props::default();
        o.s("OfxPropName", "");
        o.d("OfxPropTime", t);
        if act(main, "OfxImageEffectActionIsIdentity", h, Some(&i), Some(&o)) == OK {
            let c = o.str("OfxPropName");
            if !c.is_empty() && c != "Output" { return Ok((Reply::Same { clip: c, time: o.num("OfxPropTime") }, vec![])) }
        }
        let out = unsafe { &(*e.clip("Output")).props };
        let comps = match out.str("OfxImageEffectPropComponents").as_str() { RGB => RGB, ALPHA => ALPHA, _ => RGBA };
        let px = Arc::new(Pixels::new(r, comps, &out.str("OfxImageEffectPropPixelDepth")));
        out.s("OfxImageEffectPropPreMultiplication", &pre);
        *e.output.lock().unwrap() = Some(px.clone());
        let q = Props::default();
        q.ds("OfxImageEffectPropFrameRange", &[t, t]);
        q.d("OfxImageEffectPropFrameStep", 1.);
        q.i("OfxPropIsInteractive", 0);
        q.ds("OfxImageEffectPropRenderScale", &[s, s]);
        for p in [&q, &i] {
            for k in ["OfxImageEffectPropSequentialRenderStatus", "OfxImageEffectPropInteractiveRenderStatus", "OfxImageEffectPropRenderQualityDraft", "OfxImageEffectPropOpenGLEnabled", "OfxImageEffectPropCudaEnabled", "OfxImageEffectPropMetalEnabled", "OfxImageEffectPropOpenCLEnabled"] { p.i(k, 0) }
        }
        act(main, "OfxImageEffectActionBeginSequenceRender", h, Some(&q), None);
        // Plugin yang aman dipanggil bersamaan dirender per pita di beberapa thread.
        let rows = (r[3] - r[1]) as u32;
        let split = e.props.num("OfxImageEffectPluginPropHostFrameThreading") != 0. && e.props.str("OfxImageEffectPluginRenderThreadSafety") == "OfxImageEffectRenderFullySafe" && e.props.num("OfxImageEffectPropSupportsTiles") != 0.;
        let n = if split { cpus().min(rows / 32).max(1) } else { 1 };
        let st = if n == 1 { act(main, "OfxImageEffectActionRender", h, Some(&i), None) } else {
            let (bad, h) = (Mutex::new(OK), h as usize);
            spread(n, |k| {
                let w = i.clone();
                w.is("OfxImageEffectPropRenderWindow", &[r[0], r[1] + (rows * k / n) as i32, r[2], r[1] + (rows * (k + 1) / n) as i32]);
                let s = act(main, "OfxImageEffectActionRender", h as *const c_void, Some(&w), None);
                if s != OK && s != DEFAULT { *bad.lock().unwrap() = s }
            });
            bad.into_inner().unwrap()
        };
        act(main, "OfxImageEffectActionEndSequenceRender", h, Some(&q), None);
        *e.output.lock().unwrap() = None;
        e.images.lock().unwrap().clear();
        if st != OK && st != DEFAULT { return Err(why(st)) }
        Ok((Reply::Done(r), px.to_rgba(&pre)))
    }
    pub fn changed(&mut self, j: Job, name: &str) -> Result<Vals, String> {
        SAID.lock().unwrap().clear();
        let (t, s) = (j.time, j.scale);
        let (main, at) = self.ready(j)?;
        let e = &*self.live[at].2;
        let h: *const c_void = (e as *const Effect).cast();
        let before: Vals = e.params.lock().unwrap().iter().map(|p| (p.name.clone(), p.val.lock().unwrap().clone())).collect();
        let i = Props::default();
        i.s("OfxPropType", "OfxTypeParameter");
        i.s("OfxPropName", name);
        i.s("OfxPropChangeReason", "OfxChangeUserEdited");
        i.d("OfxPropTime", t);
        i.ds("OfxImageEffectPropRenderScale", &[s, s]);
        let w = Props::default();
        w.s("OfxPropChangeReason", "OfxChangeUserEdited");
        act(main, "OfxActionBeginInstanceChanged", h, Some(&w), None);
        let st = act(main, "OfxActionInstanceChanged", h, Some(&i), None);
        act(main, "OfxActionEndInstanceChanged", h, Some(&w), None);
        if st != OK && st != DEFAULT { return Err(why(st)) }
        Ok(e.params.lock().unwrap().iter().filter_map(|p| { let v = p.val.lock().unwrap().clone(); (before.get(&p.name) != Some(&v)).then_some((p.name.clone(), v)) }).collect())
    }
}
