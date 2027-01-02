//! Jalur render GPU (compute shader lewat wgpu). Rumusnya sama dengan jalur CPU, yang tetap menjadi acuan:
//! efek tanpa versi GPU dikerjakan CPU di tengah rantai, dan kegagalan apa pun mengembalikan seluruh frame ke CPU.
use crate::buf::{Buf, Px};
use crate::fx::{self, Ctx};
use crate::{light_params, Dim, Img, Plan, Renderer, Scene, MAX_DEPTH};
use bm_core::eval::Params;
use bm_core::{Blend, Comp, ItemKind, Layer, LayerKind, MatteMode, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, Weak};

// Shader juga harus lolos FXC (DirectX): jangan menulis komponen vektor dengan indeks dinamis, pakai `select`.
const LIB: &str = include_str!("gpu.wgsl");

#[path = "gpu_look.rs"]
mod look;
#[path = "gpu_lanjut.rs"]
mod lanjut;
#[path = "gpu_kreatif.rs"]
mod kreatif;
#[path = "gpu_benda.rs"]
pub(crate) mod benda;

type Free = Mutex<HashMap<u64, Vec<wgpu::Buffer>>>;
struct Mem {
    b: Option<wgpu::Buffer>,
    /// Kolam asal; `None` untuk unggahan yang tidak boleh ditimpa.
    home: Option<Weak<Free>>,
}
impl Drop for Mem {
    fn drop(&mut self) {
        if let (Some(b), Some(h)) = (self.b.take(), self.home.as_ref().and_then(|h| h.upgrade())) {
            let mut f = h.lock().unwrap_or_else(|e| e.into_inner());
            let v = f.entry(b.size()).or_default();
            if v.len() < 6 {
                v.push(b);
            }
        }
    }
}
/// Gambar di memori GPU, ditata sama seperti [`Buf`].
#[derive(Clone)]
pub struct GImg {
    pub w: usize,
    pub h: usize,
    pub ox: i32,
    pub oy: i32,
    pub scale: f32,
    mem: Arc<Mem>,
}
impl GImg {
    fn dim(&self) -> Dim {
        Dim { w: self.w, h: self.h, ox: self.ox, oy: self.oy, scale: self.scale }
    }
    fn to_px(&self, p: [f64; 2]) -> [f32; 2] {
        [p[0] as f32 * self.scale - self.ox as f32, p[1] as f32 * self.scale - self.oy as f32]
    }
}
/// Hasil layer: masih di CPU atau sudah di GPU, supaya tidak bolak-balik tanpa perlu.
#[derive(Clone)]
enum Side {
    C(Arc<Buf>),
    G(GImg),
}

pub struct Gpu {
    dev: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    pl: wgpu::PipelineLayout,
    pipes: Mutex<HashMap<&'static str, Arc<wgpu::ComputePipeline>>>,
    enc: Mutex<(Option<wgpu::CommandEncoder>, u32)>,
    free: Arc<Free>,
    up: Mutex<HashMap<usize, (Weak<Buf>, GImg, u64)>>,
    cache: Mutex<(HashMap<u64, (GImg, u64)>, u64, usize)>,
    zero: wgpu::Buffer,
    limit: usize,
    pub name: String,
    dead: Arc<AtomicBool>,
    /// Diagnosa: `BERNKA_GPU_JEJAK=1`.
    trace: bool,
    /// Satu frame dalam satu waktu: DirectX 12 bisa memutus perangkat bila pratinjau dan ekspor memakainya bersamaan.
    turn: Mutex<()>,
    scenes: benda::Scenes,
}

/// 0 = otomatis, 1 = mati, 2 = paksa (termasuk adaptor perangkat lunak, untuk pengujian).
static MODE: AtomicU32 = AtomicU32::new(0);
static STATE: OnceLock<Result<Gpu, String>> = OnceLock::new();
pub fn set_enabled(on: bool) {
    if MODE.load(Relaxed) != 2 {
        MODE.store(!on as u32, Relaxed);
    }
}
pub fn force() {
    MODE.store(2, Relaxed);
}
/// GPU bersama bila tersedia, lolos pemeriksaan, dan tidak dimatikan.
pub fn shared() -> Option<&'static Gpu> {
    if MODE.load(Relaxed) == 1 || std::env::var_os("BERNKA_GPU").is_some_and(|v| v == "0") {
        return None;
    }
    STATE.get_or_init(|| {
        let force = MODE.load(Relaxed) == 2 || std::env::var_os("BERNKA_GPU").is_some_and(|v| v == "2");
        let r = std::panic::catch_unwind(|| Gpu::open(force)).unwrap_or_else(|_| Err("driver grafis berhenti mendadak".into()))?;
        if !force {
            check(&r)?;
        }
        Ok(r)
    }).as_ref().ok().filter(|g| !g.dead.load(Relaxed))
}
/// Keterangan untuk dialog pengaturan. Tidak memicu inisialisasi.
pub fn status() -> String {
    if MODE.load(Relaxed) == 1 {
        return "CPU (GPU dimatikan)".into();
    }
    match STATE.get() {
        None => "belum diperiksa".into(),
        Some(Ok(g)) if g.dead.load(Relaxed) => format!("CPU ({} bermasalah, dimatikan sampai aplikasi dibuka lagi)", g.name),
        Some(Ok(g)) => g.name.clone(),
        Some(Err(e)) => format!("CPU ({e})"),
    }
}

/// Bandingkan hasil dan kecepatan GPU dengan CPU di mesin ini sebelum dipercaya.
fn check(g: &Gpu) -> Result<(), String> {
    use bm_core::registry::new_group;
    use bm_core::{Node, Project};
    let mut p = Project::default();
    let mut c = Comp::new(960, 540, 25., 1.);
    let z = [960., 540.];
    let mut a = Layer::new("a", LayerKind::Solid, 1., z);
    if let Some(e) = a.root.child_mut("effects") {
        e.items = ["fx.four", "fx.fractal", "fx.glow", "fx.vignette"].map(|k| Node::Group(new_group(k, z))).to_vec();
    }
    if let Some(s) = a.root.child_mut("source").and_then(|g| g.prop_mut("size")) {
        s.value = Value::V2(z);
    }
    let mut b = a.clone();
    b.id += 1;
    b.blend = Blend::Overlay;
    b.tr_mut("rotation").value = Value::Num(17.);
    b.tr_mut("opacity").value = Value::Num(70.);
    for l in [&mut a, &mut b] {
        l.tr_mut("anchor").value = Value::V3([480., 270., 0.]);
    }
    c.layers = vec![b, a];
    let id = p.add("cek", ItemKind::Comp(c), None);
    let cc = crate::ContentCache::default();
    let mut r = Renderer::new(&p, &crate::NoMedia, &cc);
    r.gpu = None;
    let t = std::time::Instant::now();
    let want = r.frame(id, 0., 1., true).to_rgba8();
    let cpu = t.elapsed();
    r.gpu = Some(g);
    // Putaran pertama ikut mengompilasi shader, jadi tidak dihitung.
    let _ = r.gpu_frame(g, id, 0., 1., true, false);
    g.forget();
    let t = std::time::Instant::now();
    let got = r.gpu_frame(g, id, 0., 1., true, false).ok_or("GPU gagal merender")?.2;
    let gpu = t.elapsed();
    let bad = want.iter().zip(&got).filter(|(a, b)| a.abs_diff(**b) > 6).count();
    if bad * 200 > want.len() {
        return Err(format!("hasil {} berbeda dari acuan", g.name));
    }
    if gpu > cpu {
        return Err(format!("{} lebih lambat daripada CPU ini", g.name));
    }
    Ok(())
}

fn head(d: Dim, s: Dim, a: Dim, e: [i32; 4]) -> [i32; 16] {
    [d.w as i32, d.h as i32, d.ox, d.oy, s.w as i32, s.h as i32, s.ox, s.oy, a.w as i32, a.h as i32, a.ox, a.oy, e[0], e[1], e[2], e[3]]
}
fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: hanya dipakai untuk f32, i32, dan [f32; 4] yang tidak punya padding.
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

impl Gpu {
    fn open(soft: bool) -> Result<Gpu, String> {
        let backends = if cfg!(windows) { wgpu::Backends::DX12 } else { wgpu::Backends::PRIMARY };
        let inst = wgpu::Instance::new(wgpu::InstanceDescriptor { backends, flags: wgpu::InstanceFlags::from_build_config().with_env(), ..Default::default() });
        let score = |a: &wgpu::Adapter| match a.get_info().device_type {
            wgpu::DeviceType::DiscreteGpu => 3,
            wgpu::DeviceType::IntegratedGpu => 2,
            wgpu::DeviceType::VirtualGpu | wgpu::DeviceType::Other => 1,
            wgpu::DeviceType::Cpu => 0,
        };
        let ad = inst.enumerate_adapters(backends).into_iter().filter(|a| soft || score(a) > 0).max_by_key(score).ok_or("tidak ada GPU yang cocok")?;
        let (info, lim) = (ad.get_info(), ad.limits());
        let need = 1920 * 1080 * 16 * 2;
        if (lim.max_storage_buffer_binding_size as usize) < need {
            return Err(format!("memori {} terlalu terbatas", info.name));
        }
        let limits = wgpu::Limits { max_storage_buffer_binding_size: lim.max_storage_buffer_binding_size, max_buffer_size: lim.max_buffer_size, ..wgpu::Limits::downlevel_defaults() };
        let (dev, queue) = pollster::block_on(ad.request_device(&wgpu::DeviceDescriptor { label: None, required_features: wgpu::Features::empty(), required_limits: limits, memory_hints: wgpu::MemoryHints::Performance }, None)).map_err(|e| e.to_string())?;
        let dead = Arc::new(AtomicBool::new(false));
        let d = dead.clone();
        dev.on_uncaptured_error(Box::new(move |e| {
            if !d.swap(true, Relaxed) {
                eprintln!("GPU: {e}");
            }
        }));
        let d = dead.clone();
        dev.set_device_lost_callback(move |r, m| {
            if r != wgpu::DeviceLostReason::Dropped && !d.swap(true, Relaxed) {
                eprintln!("GPU hilang: {r:?} {m}");
            }
        });
        let st = |b: u32, ro: bool| wgpu::BindGroupLayoutEntry { binding: b, visibility: wgpu::ShaderStages::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: ro }, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[st(0, true), st(1, true), st(2, false), st(3, true), wgpu::BindGroupLayoutEntry { ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }, ..st(4, true) }] });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[&layout], push_constant_ranges: &[] });
        let zero = dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: 256, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        Ok(Gpu { dev, queue, layout, pl, pipes: Mutex::default(), enc: Mutex::default(), free: Arc::default(), up: Mutex::default(), cache: Mutex::default(), zero, limit: 1 << 30, name: format!("{} ({:?})", info.name, info.backend), dead, trace: std::env::var_os("BERNKA_GPU_JEJAK").is_some(), turn: Mutex::default(), scenes: Default::default() })
    }
    /// Matikan perangkat secara paksa, untuk menguji jalur cadangan.
    #[doc(hidden)]
    pub fn lose(&self) {
        self.dev.destroy();
    }
    /// Kosongkan semua cache GPU.
    pub fn forget(&self) {
        self.up.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Default::default();
        self.scenes.clear();
        self.free.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
    fn fits(&self, w: usize, h: usize) -> bool {
        (w * h * 16) as u64 <= self.dev.limits().max_storage_buffer_binding_size as u64 && w.div_ceil(8) < 65_535 && h.div_ceil(8) < 65_535
    }
    fn alloc(&self, d: Dim) -> GImg {
        // Dibulatkan ke 256 KB supaya buffer yang hampir sama besar bisa dipakai bergantian.
        let sz = ((d.w * d.h * 16).max(16) as u64).next_multiple_of(1 << 18).min(self.dev.limits().max_storage_buffer_binding_size as u64 & !15);
        let b = self.free.lock().unwrap_or_else(|e| e.into_inner()).get_mut(&sz).and_then(|v| v.pop()).unwrap_or_else(|| self.dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: sz, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }));
        GImg { w: d.w, h: d.h, ox: d.ox, oy: d.oy, scale: d.scale, mem: Arc::new(Mem { b: Some(b), home: Some(Arc::downgrade(&self.free)) }) }
    }
    /// Buffer baru berisi `v`. Lewat antrean, bukan pemetaan: pemetaan panik bila perangkat hilang.
    fn filled(&self, v: &[u8], usage: wgpu::BufferUsages) -> wgpu::Buffer {
        let v = if v.is_empty() { &[0; 16] } else { v };
        let b = self.dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: v.len() as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        if !self.dead.load(Relaxed) {
            self.queue.write_buffer(&b, 0, v);
        }
        b
    }
    fn data(&self, d: Dim, v: &[u8]) -> GImg {
        let b = self.filled(v, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        GImg { w: d.w, h: d.h, ox: d.ox, oy: d.oy, scale: d.scale, mem: Arc::new(Mem { b: Some(b), home: None }) }
    }
    /// Unggah sekali; dipakai lagi selama `b` masih hidup di cache CPU.
    fn upload(&self, b: &Arc<Buf>) -> GImg {
        let k = Arc::as_ptr(b) as usize;
        let mut m = self.up.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((w, g, _)) = m.get(&k) {
            if w.upgrade().is_some_and(|x| Arc::ptr_eq(&x, b)) {
                return GImg { ox: b.ox, oy: b.oy, ..g.clone() };
            }
        }
        let g = self.data(Dim::of(b), bytes(&b.px));
        m.retain(|_, v| v.0.strong_count() > 0);
        let n = m.values().map(|v| v.2).max().unwrap_or(0) + 1;
        m.insert(k, (Arc::downgrade(b), g.clone(), n));
        while m.values().map(|v| v.1.w * v.1.h * 16).sum::<usize>() > self.limit / 2 && m.len() > 1 {
            let Some(o) = m.iter().min_by_key(|e| e.1 .2).map(|e| *e.0) else { break };
            m.remove(&o);
        }
        g
    }
    fn pipe(&self, name: &'static str, body: &str) -> Arc<wgpu::ComputePipeline> {
        if let Some(p) = self.pipes.lock().unwrap_or_else(|e| e.into_inner()).get(name) {
            return p.clone();
        }
        let src = LIB.replace("DTYPE", if name == "pack" { "u32" } else { "vec4<f32>" }) + body;
        let m = self.dev.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(src.into()) });
        let p = Arc::new(self.dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(name), layout: Some(&self.pl), module: &m, entry_point: "main", compilation_options: Default::default(), cache: None }));
        self.pipes.lock().unwrap_or_else(|e| e.into_inner()).insert(name, p.clone());
        p
    }
    #[allow(clippy::too_many_arguments)]
    fn dispatch(&self, name: &'static str, body: &str, s: Option<&GImg>, a: Option<&GImg>, d: &GImg, p: &[f32], e: [i32; 4], area: (usize, usize)) {
        if self.dead.load(Relaxed) || area.0 == 0 || area.1 == 0 {
            return;
        }
        let pipe = self.pipe(name, body);
        let none = Dim { w: 0, h: 0, ox: 0, oy: 0, scale: 1. };
        let h = head(d.dim(), s.map_or(none, |s| s.dim()), a.map_or(none, |a| a.dim()), e);
        let hb = self.filled(bytes(&h), wgpu::BufferUsages::UNIFORM);
        let pb = self.filled(bytes(p), wgpu::BufferUsages::STORAGE);
        fn buf<'a>(g: Option<&'a GImg>, z: &'a wgpu::Buffer) -> &'a wgpu::Buffer {
            g.and_then(|g| g.mem.b.as_ref()).unwrap_or(z)
        }
        let bg = self.dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: buf(s, &self.zero).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: buf(a, &self.zero).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: buf(Some(d), &self.zero).as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: pb.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: hb.as_entire_binding() },
            ],
        });
        let mut g = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        let enc = g.0.get_or_insert_with(|| self.dev.create_command_encoder(&Default::default()));
        {
            let mut ps = enc.begin_compute_pass(&Default::default());
            ps.set_pipeline(&pipe);
            ps.set_bind_group(0, &bg, &[]);
            ps.dispatch_workgroups(area.0.div_ceil(8) as u32, area.1.div_ceil(8) as u32, 1);
        }
        g.1 += 1;
        if self.trace {
            // Satu kernel per kiriman, supaya yang mematikan perangkat ketahuan namanya.
            if let Some(e) = g.0.take() {
                self.queue.submit([e.finish()]);
            }
            g.1 = 0;
            self.dev.poll(wgpu::Maintain::Wait);
            self.filled(&[1; 16], wgpu::BufferUsages::STORAGE);
            eprintln!("jejak {name} {area:?} sumber {:?} hidup {}", s.map(|s| (s.w, s.h)), !self.dead.load(Relaxed));
        }
        // Dikirim bertahap supaya satu kiriman tidak melewati batas waktu driver.
        if g.1 >= 12 {
            if let Some(e) = g.0.take() {
                self.queue.submit([e.finish()]);
            }
            g.1 = 0;
        }
    }
    /// Kernel satu piksel → satu piksel. `f` mengisi badan `fn px(x, y, q)`.
    fn map(&self, name: &'static str, f: &str, s: &GImg, a: Option<&GImg>, d: Dim, p: &[f32]) -> GImg {
        let o = self.alloc(d);
        // q = piksel sumber di indeks yang sama (0 bila di luar).
        let body = if self.pipes.lock().unwrap_or_else(|e| e.into_inner()).contains_key(name) { String::new() } else { format!("fn px(x: f32, y: f32, q: vec4<f32>) -> vec4<f32> {{ {f} }}\n@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) {{ let x = i32(g.x); let y = i32(g.y); if (x >= H.d.x || y >= H.d.y) {{ return; }} D[y * H.d.x + x] = px(f32(x) + 0.5, f32(y) + 0.5, at(x, y)); }}") };
        self.dispatch(name, &body, Some(s), a, &o, p, [0; 4], (d.w, d.h));
        o
    }
    fn fill(&self, d: Dim, c: Px) -> GImg {
        let o = self.alloc(d);
        self.dispatch("isi", "@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) { if (i32(g.x) < H.d.x && i32(g.y) < H.d.y) { D[i32(g.y) * H.d.x + i32(g.x)] = pc(0); } }", None, None, &o, &c, [0; 4], (d.w, d.h));
        o
    }
    /// Jendela baru pada gambar yang sama, misalnya ruang tambahan untuk blur.
    fn window(&self, s: &GImg, d: Dim) -> GImg {
        if d.w == s.w && d.h == s.h && d.ox == s.ox && d.oy == s.oy {
            return s.clone();
        }
        self.map("jendela", "return at(i32(x) + H.d.z - H.s.z, i32(y) + H.d.w - H.s.w);", s, None, d, &[])
    }
    fn pad(&self, s: &GImg, m: usize) -> GImg {
        let k = m as i32;
        self.window(s, Dim { w: s.w + 2 * m, h: s.h + 2 * m, ox: s.ox - k, oy: s.oy - k, scale: s.scale })
    }
    /// Gaussian terpisah; radius besar dikerjakan di resolusi kecil.
    fn gauss(&self, s: &GImg, sx: f32, sy: f32, edge: bool) -> GImg {
        let m = sx.min(sy);
        if m >= 6. && s.w.min(s.h) >= 32 {
            let mut k = 2usize;
            while m / k as f32 >= 6. && k < 64 && s.w.min(s.h) / k >= 16 {
                k *= 2;
            }
            let own = (k * k) as f32 / 4. - 1. / 12.;
            let f = |v: f32| (v * v - own).max(0.25).sqrt() / k as f32;
            let d = Dim { w: s.w.div_ceil(k), h: s.h.div_ceil(k), ox: 0, oy: 0, scale: s.scale / k as f32 };
            let sm = self.map("perkecil", "let k = i32(P[0]); let e = P[1] > 0.5; var a = vec4<f32>(0.0); let bx = i32(x) * k; let by = i32(y) * k;
                for (var j = 0; j < k; j++) { for (var i = 0; i < k; i++) { if (e) { a += cl(bx + i, by + j); } else { a += at(bx + i, by + j); } } } return a / f32(k * k);", s, None, d, &[k as f32, edge as u32 as f32]);
            let bl = self.taps(&self.taps(&sm, f(sx), 0, edge), f(sy), 1, edge);
            return self.map("perbesar", "return smpc(x / P[0], y / P[0]);", &bl, None, s.dim(), &[k as f32]);
        }
        let a = if sx > 0.01 { self.taps(s, sx, 0, edge) } else { s.clone() };
        if sy > 0.01 { self.taps(&a, sy, 1, edge) } else { a }
    }
    fn taps(&self, s: &GImg, sg: f32, axis: i32, edge: bool) -> GImg {
        let sg = sg.max(0.05);
        let r = (sg * 3.2).ceil().min(400.);
        self.map("gauss", "let r = i32(P[0]); let k = P[1]; let v = P[2] > 0.5; let e = P[3] > 0.5; var a = vec4<f32>(0.0); var w = 0.0; let ix = i32(x); let iy = i32(y);
            for (var i = -r; i <= r; i++) { let g = exp(-f32(i * i) * k); let u = select(ix + i, ix, v); let t = select(iy, iy + i, v); if (e) { a += cl(u, t) * g; } else { a += at(u, t) * g; } w += g; } return a / w;", s, None, s.dim(), &[r, 0.5 / (sg * sg), axis as f32, edge as u32 as f32])
    }
    fn get(&self, k: u64) -> Option<GImg> {
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        c.1 += 1;
        let n = c.1;
        c.0.get_mut(&k).map(|e| {
            e.1 = n;
            e.0.clone()
        })
    }
    fn put(&self, k: u64, g: GImg) {
        let sz = |g: &GImg| g.w * g.h * 16;
        let mut c = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        c.1 += 1;
        let n = c.1;
        c.2 += sz(&g);
        if let Some(o) = c.0.insert(k, (g, n)) {
            c.2 -= sz(&o.0);
        }
        while c.2 > self.limit / 2 && c.0.len() > 1 {
            let Some(o) = c.0.iter().min_by_key(|e| e.1 .1).map(|e| *e.0) else { break };
            if let Some(x) = c.0.remove(&o) {
                c.2 -= sz(&x.0);
            }
        }
    }
    /// Unduh `n` byte dari buffer.
    fn read(&self, b: &wgpu::Buffer, n: usize) -> Option<Vec<u8>> {
        let st = self.dev.create_buffer(&wgpu::BufferDescriptor { label: None, size: n as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = {
            let mut g = self.enc.lock().unwrap_or_else(|e| e.into_inner());
            g.1 = 0;
            g.0.take().unwrap_or_else(|| self.dev.create_command_encoder(&Default::default()))
        };
        enc.copy_buffer_to_buffer(b, 0, &st, 0, n as u64);
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        st.slice(..).map_async(wgpu::MapMode::Read, move |r| { let _ = tx.send(r.is_ok()); });
        self.dev.poll(wgpu::Maintain::Wait);
        if !rx.recv().unwrap_or(false) || self.dead.load(Relaxed) {
            self.dead.store(true, Relaxed);
            return None;
        }
        let v = st.slice(..).get_mapped_range().to_vec();
        Some(v)
    }
    fn download(&self, g: &GImg) -> Option<Buf> {
        let v = self.read(g.mem.b.as_ref()?, g.w * g.h * 16)?;
        let mut b = Buf::at(g.w, g.h, g.ox, g.oy, g.scale);
        use rayon::prelude::*;
        b.px.par_iter_mut().zip(v.par_chunks_exact(16)).for_each(|(p, c)| for i in 0..4 { p[i] = f32::from_le_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]]) });
        Some(b)
    }
}
impl Img for (GImg, &Gpu) {
    fn dim(&self) -> Dim {
        self.0.dim()
    }
    fn half(&self, _: &Renderer) -> Self {
        let s = &self.0;
        let (nx, ny) = (s.ox.div_euclid(2), s.oy.div_euclid(2));
        let (rx, ry) = (s.ox.rem_euclid(2), s.oy.rem_euclid(2));
        let d = Dim { w: (s.w + rx as usize).div_ceil(2), h: (s.h + ry as usize).div_ceil(2), ox: nx, oy: ny, scale: s.scale / 2. };
        (self.1.map("separuh", "let i = i32(x) * 2 - i32(P[0]); let j = i32(y) * 2 - i32(P[1]); return (at(i, j) + at(i + 1, j) + at(i, j + 1) + at(i + 1, j + 1)) * 0.25;", s, None, d, &[rx as f32, ry as f32]), self.1)
    }
    fn defocus(&self, k: f32, _: Option<[f32; 8]>) -> Self {
        (self.1.gauss(&self.1.pad(&self.0, (k * 1.5) as usize + 1), k / 2., k / 2., false), self.1)
    }
}

/// Gambar layer langsung ke kanvas: homografi, sampel gerak, cahaya, lalu blend.
const DRAW: &str = "
fn shade(q: vec4<f32>, w: vec3<f32>, n0: vec3<f32>) -> vec4<f32> {
  let eye = vec3<f32>(P[10], P[11], P[12]); let v = normalize(eye - w); var n = n0; if (dot(n, v) < 0.0) { n = -n; }
  var d = vec3<f32>(0.0); var sp = vec3<f32>(0.0); let c = i32(P[13]);
  for (var i = 0; i < c; i++) {
    let b = 20 + i * 14; let col = vec3<f32>(P[b + 1], P[b + 2], P[b + 3]); let ty = i32(P[b]);
    if (ty == 0) { d += col * P[6]; continue; }
    let dir = vec3<f32>(P[b + 7], P[b + 8], P[b + 9]);
    var to = vec3<f32>(P[b + 4], P[b + 5], P[b + 6]) - w; if (ty == 3) { to = -dir; }
    let ds = length(to); if (ds < 1e-6) { continue; } let u = to / ds; var k = 1.0;
    if (ty == 2) { k = sm(P[b + 11], P[b + 10], dot(-u, dir)); }
    if (P[b + 12] > 0.0 && ty != 3) { let f = max(1.0 - ds / P[b + 12], 0.0); k *= f * f; }
    d += col * (max(dot(u, n), 0.0) * P[7] * k);
    if (P[8] > 0.0) { let hv = u + v; let hl = length(hv); if (hl > 1e-6) { sp += col * (pow(max(dot(hv / hl, n), 0.0), P[9] * 2.0) * P[8] * k); } }
  }
  let m = vec3<f32>(max(q.w, 1.0));
  return vec4<f32>(clamp(q.xyz * d + sp * q.w, vec3<f32>(0.0), m), q.w);
}
@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let lx = i32(g.x); let ly = i32(g.y); if (lx >= H.e.z || ly >= H.e.w) { return; }
  let cx = lx + H.e.x; let cy = ly + H.e.y;
  let mode = i32(P[1]); let n = i32(P[2]); var acc = vec4<f32>(0.0);
  if (P[3] > 0.5) { acc = at(cx + i32(P[4]), cy + i32(P[5])); } else {
    let o = 20 + i32(P[13]) * 14; let X = f32(cx) + 0.5; let Y = f32(cy) + 0.5;
    for (var i = 0; i < n; i++) {
      let b = o + i * 24;
      let v = vec3<f32>(P[b] * X + P[b + 3] * Y + P[b + 6], P[b + 1] * X + P[b + 4] * Y + P[b + 7], P[b + 2] * X + P[b + 5] * Y + P[b + 8]);
      if (abs(v.z) < 1e-12) { continue; }
      let u = v.x / v.z; let w = v.y / v.z;
      if (P[b + 9] * u + P[b + 10] * w + P[b + 11] <= 1e-6) { continue; }
      var q = smp(u * P[14] - f32(H.s.z), w * P[14] - f32(H.s.w));
      if (P[15] > 0.5 && q.w > 0.0) {
        q = shade(q, vec3<f32>(P[b + 12] * u + P[b + 15] * w + P[b + 18], P[b + 13] * u + P[b + 16] * w + P[b + 19], P[b + 14] * u + P[b + 17] * w + P[b + 20]), vec3<f32>(P[b + 21], P[b + 22], P[b + 23]));
      }
      acc += q;
    }
    acc = acc / P[16];
  }
  if (mode < 0) { D[ly * H.d.x + lx] = acc; return; }
  let i = cy * H.d.x + cx; let q = acc * P[0];
  if (q.w <= 0.0 && q.x <= 0.0) { return; }
  // Mode Normal dipisah: lebih ringan, dan WARP lama (Windows 10) berhenti bila semua mode disatukan di sini.
  var o = over(q, D[i]); if (mode != 0) { o = blend(mode, D[i], q, uhash(u32(i) ^ (u32(P[17]) * 2654435761u))); }
  D[i] = o;
}";

/// Penggabungan menurut pengaturan warna proyek, sama dengan `view::lay`. Dipasang hanya bila dipakai.
const LAY: &str = "fn lin1(v: f32) -> f32 { let a = abs(v); return sign(v) * select(pow((a + 0.055) / 1.055, 2.4), a / 12.92, a <= 0.04045); }
fn enc1(v: f32) -> f32 { let a = abs(v); return sign(v) * select(1.055 * pow(max(a, 1e-9), 1.0 / 2.4) - 0.055, a * 12.92, a <= 0.0031308); }
fn dec4(p: vec4<f32>) -> vec4<f32> { let u = unmul(p); return vec4<f32>(vec3<f32>(lin1(u.x), lin1(u.y), lin1(u.z)) * p.w, p.w); }
fn cod4(p: vec4<f32>) -> vec4<f32> { let u = unmul(p); return vec4<f32>(vec3<f32>(enc1(u.x), enc1(u.y), enc1(u.z)) * p.w, p.w); }
fn lay(m: i32, d: vec4<f32>, s: vec4<f32>, r: f32) -> vec4<f32> {
  if (s.w <= 0.0 || d.w <= 0.0 || (m == 0 && s.w >= 1.0)) { if (m == 0) { return over(s, d); } return blend(m, d, s, r); }
  var a = d; var b = s; if (LINEAR) { a = dec4(d); b = dec4(s); }
  var o: vec4<f32>; if (m == 0) { o = over(b, a); } else if (m == 7 && HDR) { o = vec4<f32>(a.xyz + b.xyz, a.w + b.w - a.w * b.w); } else { o = blend(m, a, b, r); }
  if (LINEAR) { return cod4(o); } return o;
}
";
impl<'r> Renderer<'r> {
    /// Varian kernel penggabung untuk pengaturan warna proyek: nama pipeline dan isinya.
    fn mixer(&self, plain: &'static str, names: [&'static str; 3], body: &str) -> (&'static str, String) {
        let c = &self.proj.color;
        if !c.linear && !c.hdr { return (plain, body.into()) }
        let n = names[if c.linear && c.hdr { 2 } else { c.hdr as usize }];
        let b = body.replace("var o = over(q, D[i]); if (mode != 0) { o = blend(mode,", "var o = q; { o = lay(mode,").replace("= blend(i32(P[1]),", "= lay(i32(P[1]),");
        debug_assert!(b.contains("lay("));
        (n, format!("{}{b}", LAY.replace("LINEAR", if c.linear { "true" } else { "false" }).replace("HDR", if c.hdr { "true" } else { "false" })))
    }
    /// Frame RGBA8 dari GPU; `None` bila ada bagian yang gagal sehingga harus diulang di CPU.
    ///
    /// Pustaka GPU panik bila perangkat hilang di tengah kerja (driver diperbarui, dimuat ulang, atau rusak).
    /// Panik itu ditangkap di sini dan GPU tidak dipakai lagi sampai aplikasi dibuka ulang.
    pub(crate) fn gpu_frame(&self, g: &'r Gpu, cid: u64, t: f64, scale: f32, bg: bool, premul: bool) -> Option<(usize, usize, Vec<u8>)> {
        let _turn = g.turn.lock().unwrap_or_else(|e| e.into_inner());
        if g.dead.load(Relaxed) {
            return None;
        }
        let _inside = benda::Turn::start();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.gpu_frame_raw(g, cid, t, scale, bg, premul))).unwrap_or_else(|_| {
            g.dead.store(true, Relaxed);
            None
        })
    }
    /// Frame premultiplied titik mengambang, untuk view transform dan ekspor lebih dari 8 bit.
    pub(crate) fn gpu_float(&self, g: &'r Gpu, cid: u64, t: f64, scale: f32) -> Option<Buf> {
        let _turn = g.turn.lock().unwrap_or_else(|e| e.into_inner());
        if g.dead.load(Relaxed) {
            return None;
        }
        let _inside = benda::Turn::start();
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { let c = self.proj.comp(cid)?; let b = self.gcomp(g, c, t, scale, 0)?; g.download(&b) })).unwrap_or_else(|_| {
            g.dead.store(true, Relaxed);
            None
        })
    }
    fn gpu_frame_raw(&self, g: &'r Gpu, cid: u64, t: f64, scale: f32, bg: bool, premul: bool) -> Option<(usize, usize, Vec<u8>)> {
        let c = self.proj.comp(cid)?;
        let b = self.gcomp(g, c, t, scale, 0)?;
        let k = [c.bg[0] as f32, c.bg[1] as f32, c.bg[2] as f32, bg as u32 as f32, premul as u32 as f32];
        let n = b.w * b.h;
        let o = g.alloc(Dim { w: n.div_ceil(4).max(1), h: 1, ox: 0, oy: 0, scale: 1. });
        g.dispatch("pack", "@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) { let x = i32(g.x); let y = i32(g.y); if (x >= H.s.x || y >= H.s.y) { return; }
            var q = S[y * H.s.x + x]; if (P[3] > 0.5) { q = over(q, vec4<f32>(P[0], P[1], P[2], 1.0)); } if (P[4] < 0.5) { q = unmul(q); }
            let v = vec4<u32>(clamp(q, vec4<f32>(0.0), vec4<f32>(1.0)) * 255.0 + 0.5); D[y * H.s.x + x] = v.x | (v.y << 8u) | (v.z << 16u) | (v.w << 24u); }", Some(&b), None, &o, &k, [0; 4], (b.w, b.h));
        let v = g.read(o.mem.b.as_ref()?, n * 4)?;
        Some((b.w, b.h, v))
    }
    fn gcomp(&self, g: &'r Gpu, c: &Comp, t: f64, s: f32, depth: u32) -> Option<GImg> {
        // Pilihan ini hanya dikenal jalur CPU.
        if c.layers.iter().any(|l| l.quality != 0 || l.bicubic || l.keep) { return None }
        // Bentuk iris dan Falloff dihitung di CPU.
        if c.layers.iter().any(|l| { let on = |g: &str, k: &str| l.root.child(g).and_then(|g| g.prop(k)).is_some_and(|p| p.animated() || p.expr.is_some() || p.value.num() != 0.); l.kind == LayerKind::Camera && on("camera", "iris") || l.kind == LayerKind::Light && on("light", "falloff") }) { return None }
        let (w, h) = Self::comp_size(c, s);
        if !g.fits(w, h) || g.dead.load(Relaxed) {
            return None;
        }
        let mut cv = g.fill(Dim { w, h, ox: 0, oy: 0, scale: s }, [0.; 4]);
        if depth > MAX_DEPTH {
            return Some(cv);
        }
        if let Some(f) = bm_core::flat::flatten(self.proj, c, t) {
            return self.gcomp(g, &f, t, s, depth);
        }
        let sc = self.scene(c, t, s, depth);
        for r in self.order(c, t, s, &sc, depth) {
            // Model, layer berpotongan, dan bayangan dihitung CPU di atas kanvas yang sudah ada.
            if r.deep || sc.cast.is_some() && r.layers.iter().any(|l| l.three_d) {
                let mut b = g.download(&cv)?;
                if r.deep {
                    self.space(&mut b, c, &r.layers, t, &sc, depth);
                } else {
                    r.layers.iter().for_each(|l| self.draw(&mut b, c, l, t, &sc, depth));
                }
                cv = g.data(Dim::of(&b), bytes(&b.px));
                continue;
            }
            for l in r.layers {
                self.gdraw(g, &mut cv, c, l, t, &sc, depth)?;
            }
        }
        Some(cv)
    }
    #[allow(clippy::too_many_arguments)]
    fn gplaced(&self, g: &'r Gpu, c: &Comp, l: &Layer, t: f64, sc: &Scene, depth: u32, cv: &GImg) -> Option<Option<GImg>> {
        if self.solid3(c, l, t) {
            return Some(self.placed(c, l, t, cv.scale, sc, depth, (cv.w, cv.h)).map(|b| g.data(Dim::of(&b), bytes(&b.px))));
        }
        let mut fail = false;
        let plan = self.plan(c, l, t, cv.scale, sc, (cv.w, cv.h), |k| self.gsrc(g, c, l, t, k, depth, &mut fail));
        if fail {
            return None;
        }
        let Some(p) = plan else { return Some(None) };
        let o = g.alloc(Dim { w: p.w, h: p.h, ox: p.x, oy: p.y, scale: cv.scale });
        self.gplan(g, &p, &o, 1., -1., 0);
        Some(Some(o))
    }
    /// Sumber layer sebagai gambar GPU. `fail` = kesalahan, `None` biasa = layer kosong.
    #[allow(clippy::too_many_arguments)]
    fn gsrc(&self, g: &'r Gpu, c: &Comp, l: &Layer, t: f64, s: f32, depth: u32, fail: &mut bool) -> Option<(GImg, &'r Gpu)> {
        match self.gcontent(g, c, l, t, s, depth) {
            Err(()) => {
                *fail = true;
                None
            }
            Ok(None) => None,
            Ok(Some(Side::G(i))) => Some((i, g)),
            Ok(Some(Side::C(b))) => {
                *fail = !g.fits(b.w, b.h);
                (!*fail && b.w > 0 && b.h > 0).then(|| (g.upload(&b), g))
            }
        }
    }
    fn gplan(&self, g: &Gpu, p: &Plan<(GImg, &'r Gpu)>, d: &GImg, op: f32, mode: f32, seed: u64) {
        let st = &p.steps[p.steps.len() / 2];
        let src = &p.mips[st.lv].0;
        let ex = if p.steps.len() == 1 { p.exact() } else { None };
        let (dx, dy) = ex.unwrap_or((0, 0));
        let mt = p.shade.as_ref();
        let eye = p.scene.cam.pos;
        let ls = &p.scene.lights;
        // exact() memberi geseran terhadap sudut rencana; kernel memakai koordinat kanvas.
        let mut v = vec![op, mode, p.steps.len() as f32, ex.is_some() as u32 as f32, (dx - p.x) as f32, (dy - p.y) as f32];
        v.extend(mt.map_or([0.; 4], |m| [m.amb, m.dif, m.spec, m.shin]));
        v.extend([eye.x as f32, eye.y as f32, eye.z as f32, if mt.is_some() { ls.len() as f32 } else { 0. }, src.scale, mt.is_some() as u32 as f32, p.steps.len() as f32, (seed % 65_521) as f32, 0., 0.]);
        if mt.is_some() {
            v.extend(ls.iter().flat_map(light_params));
        }
        for s in &p.steps {
            // Skala bebas pada homografi: normalkan supaya f32 cukup.
            let k = 1. / s.inv.to_cols_array().iter().fold(0f64, |a, b| a.max(b.abs())).max(1e-300);
            v.extend(s.inv.to_cols_array().map(|x| (x * k) as f32));
            v.extend(s.front.to_array().map(|x| x as f32));
            for c in [s.m.x_axis, s.m.y_axis, s.m.w_axis] {
                v.extend([c.x as f32, c.y as f32, c.z as f32]);
            }
            v.extend(s.nrm.to_array().map(|x| x as f32));
        }
        let (n, body) = self.mixer("gambar", ["gambar_l", "gambar_h", "gambar_lh"], DRAW);
        g.dispatch(n, &body, Some(src), None, d, &v, [p.x, p.y, p.w as i32, p.h as i32], (p.w, p.h));
    }
    #[allow(clippy::too_many_arguments)]
    fn gdraw(&self, g: &'r Gpu, cv: &mut GImg, c: &Comp, l: &Layer, t: f64, sc: &Scene, depth: u32) -> Option<()> {
        let op = self.params(c, l, l.transform(), t).f("opacity") / 100.;
        let full = matches!(l.blend, Blend::StencilAlpha | Blend::StencilLuma);
        if op <= 0. && !full {
            return Some(());
        }
        let mode = l.blend as i32;
        if l.adjustment {
            if !l.fx_on || !l.effects().any(|e| e.enabled) {
                return Some(());
            }
            let Some(mut cov) = self.gplaced(g, c, l, t, sc, depth, cv)? else { return Some(()) };
            if let Some(m) = l.matte {
                cov = self.gmatte(g, &cov, c, m, t, sc, depth, cv)?;
            }
            let Side::G(fxd) = self.geffects(g, Side::G(self.gcopy(g, cv)), c, l, t, depth, 0..usize::MAX)? else { return None };
            let (n, body) = self.mixer("penyesuaian", ["penyesuaian_l", "penyesuaian_h", "penyesuaian_lh"], "@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) { let x = i32(g.x); let y = i32(g.y); if (x >= H.d.x || y >= H.d.y) { return; }
                let k = aat(x - H.a.z, y - H.a.w).w * P[0]; if (k <= 0.0) { return; } let i = y * H.d.x + x; let d = D[i]; var q = at(x - H.s.z, y - H.s.w); if (P[1] > 0.5) { q = blend(i32(P[1]), d, q, 0.0); } D[i] = mix(d, q, k); }");
            g.dispatch(n, &body, Some(&fxd), Some(&cov), cv, &[op, mode as f32], [0; 4], (cv.w, cv.h));
            return Some(());
        }
        if l.matte.is_none() && !full {
            let mut fail = false;
            let plan = self.plan(c, l, t, cv.scale, sc, (cv.w, cv.h), |k| self.gsrc(g, c, l, t, k, depth, &mut fail));
            if fail {
                return None;
            }
            if let Some(p) = plan {
                self.gplan(g, &p, cv, op, mode as f32, l.id);
            }
            return Some(());
        }
        let Some(mut img) = self.gplaced(g, c, l, t, sc, depth, cv)? else { return Some(()) };
        if let Some(m) = l.matte {
            img = self.gmatte(g, &img, c, m, t, sc, depth, cv)?;
        }
        let (n, body) = self.mixer("tumpuk", ["tumpuk_l", "tumpuk_h", "tumpuk_lh"], "@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) { let x = i32(g.x); let y = i32(g.y); if (x >= H.d.x || y >= H.d.y) { return; }
            let q = at(x - H.s.z, y - H.s.w) * P[0]; let i = y * H.d.x + x; if (P[2] < 0.5 && q.w <= 0.0 && q.x <= 0.0) { return; } D[i] = blend(i32(P[1]), D[i], q, uhash(u32(i) ^ (u32(P[3]) * 2654435761u))); }");
            g.dispatch(n, &body, Some(&img), None, cv, &[op, mode as f32, full as u32 as f32, (l.id % 65_521) as f32], [0; 4], (cv.w, cv.h));
        Some(())
    }
    fn gcopy(&self, g: &Gpu, s: &GImg) -> GImg {
        g.map("salin", "return q;", s, None, s.dim(), &[])
    }
    #[allow(clippy::too_many_arguments)]
    fn gmatte(&self, g: &'r Gpu, img: &GImg, c: &Comp, m: bm_core::Matte, t: f64, sc: &Scene, depth: u32, cv: &GImg) -> Option<GImg> {
        let (mut a, mut o) = (None, 0.);
        if let Some(x) = c.layer(m.layer).filter(|x| x.active(t)) {
            a = self.gplaced(g, c, x, t, sc, depth, cv)?;
            o = self.params(c, x, x.transform(), t).f("opacity") / 100.;
        }
        let md = match m.mode { MatteMode::Alpha => 0., MatteMode::AlphaInv => 1., MatteMode::Luma => 2., MatteMode::LumaInv => 3. };
        Some(g.map("matte", "let k = aat(i32(x) + H.s.z - H.a.z, i32(y) + H.s.w - H.a.w) * P[1]; var v = k.w; if (P[0] > 1.5) { v = min(luma(k), 1.0); } if (P[0] == 1.0 || P[0] == 3.0) { v = 1.0 - v; } return q * v;", img, a.as_ref(), img.dim(), &[md, o]))
    }

    /// Isi layer; `Err` = GPU gagal, `Ok(None)` = tidak ada gambar.
    fn gcontent(&self, g: &'r Gpu, c: &Comp, l: &Layer, mut t: f64, s: f32, depth: u32) -> Result<Option<Side>, ()> {
        if depth > MAX_DEPTH {
            return Ok(None);
        }
        t = self.posterized(c, l, t);
        let (all, fx_on) = (l.effects().count(), l.fx_on && !l.adjustment && l.effects().any(|e| e.enabled && !e.kind.ends_with("ctl")));
        let on_gpu = fx_on && l.effects().any(|e| e.enabled && (supported(&e.kind) || e.kind == "fx.stack"));
        let sub = if let LayerKind::Item(i) = l.kind { self.proj.comp(i) } else { None };
        let solid = l.kind == LayerKind::Solid && !l.masks().any(|m| m.enabled);
        if !on_gpu && sub.is_none() && !solid {
            // Isi yang tetap di CPU memakai cache CPU lalu cukup diunggah.
            return Ok(self.layer_content(c, l, t, s, depth, None).map(Side::C));
        }
        let key = self.fingerprint(c, l, t, s, all);
        if let Some(b) = key.and_then(|k| g.get(k)) {
            return Ok(Some(Side::G(b)));
        }
        let head = if key.is_none() && fx_on { l.effects().position(|e| e.enabled && fx::time_dependent(&e.kind)).unwrap_or(0) } else { 0 };
        let hkey = if head > 0 { self.fingerprint(c, l, t, s, head) } else { None };
        if let Some(b) = hkey.and_then(|k| g.get(k)) {
            return self.geffects(g, Side::G(b), c, l, t, depth, head..all).map(Some).ok_or(());
        }
        let clock = crate::timing::start();
        let mut b = if let Some(x) = sub {
            let own = bm_core::essential::apply(self.proj, c, l, x, t);
            let x = own.as_ref().unwrap_or(x);
            let Some(st) = self.nested_time(c, l, x, t) else { return Ok(None) };
            Side::G(self.gcomp(g, x, st, s, depth + 1).ok_or(())?)
        } else if solid {
            let Some(p) = l.root.child("source").map(|q| self.params(c, l, q, t)) else { return Ok(None) };
            let (z, k) = (p.v2("size"), if l.adjustment { [1.; 4] } else { p.c("color") });
            let d = Dim { w: (z[0] as f32 * s).round().clamp(1., 16_000.) as usize, h: (z[1] as f32 * s).round().clamp(1., 16_000.) as usize, ox: 0, oy: 0, scale: s };
            if !g.fits(d.w, d.h) {
                return Err(());
            }
            Side::G(g.fill(d, crate::buf::premul(k, 1.)))
        } else {
            match self.source(c, l, t, s, depth) {
                Some(b) if b.w > 0 && b.h > 0 => Side::C(b),
                _ => return Ok(None),
            }
        };
        if l.masks().any(|m| m.enabled) {
            b = match b {
                Side::C(b) => Side::C(Arc::new(self.masks((*b).clone(), c, l, t))),
                Side::G(i) => match self.mask_alpha(i.dim(), c, l, t) {
                    Some(mut a) => {
                        a.resize(a.len().next_multiple_of(4), 0.);
                        let m = g.data(Dim { w: a.len() / 4, h: 1, ox: 0, oy: 0, scale: 1. }, bytes(&a));
                        Side::G(g.map("mask", "let i = i32(y) * H.s.x + i32(x); return q * A[i / 4][i % 4];", &i, Some(&m), i.dim(), &[]))
                    }
                    None => Side::G(i),
                },
            };
        }
        if fx_on {
            if let Some(k) = hkey {
                b = self.geffects(g, b, c, l, t, depth, 0..head).ok_or(())?;
                if let Side::G(i) = &b {
                    g.put(k, i.clone());
                }
                b = self.geffects(g, b, c, l, t, depth, head..all).ok_or(())?;
            } else {
                b = self.geffects(g, b, c, l, t, depth, 0..all).ok_or(())?;
            }
        }
        if clock.is_some() { g.settle() }
        crate::timing::stop(clock, l.id, None);
        if let (Some(k), Side::G(i)) = (key, &b) {
            g.put(k, i.clone());
        }
        Ok(Some(b))
    }
    #[allow(clippy::too_many_arguments)]
    fn geffects(&self, g: &'r Gpu, mut b: Side, c: &Comp, l: &Layer, t: f64, depth: u32, which: std::ops::Range<usize>) -> Option<Side> {
        let size = self.proj.layer_size(c, l);
        let scale = match &b { Side::C(b) => b.scale, Side::G(b) => b.scale };
        let off = if matches!(l.kind, LayerKind::Shape | LayerKind::Text) { [size[0] / 2., size[1] / 2.].map(|v| (v as f32 * scale).round() as i32) } else { [0; 2] };
        let shift = |b: Side, k: i32| match b {
            Side::G(i) => Side::G(GImg { ox: i.ox + off[0] * k, oy: i.oy + off[1] * k, ..i }),
            Side::C(b) if off != [0; 2] => {
                let mut b = Arc::unwrap_or_clone(b);
                (b.ox, b.oy) = (b.ox + off[0] * k, b.oy + off[1] * k);
                Side::C(Arc::new(b))
            }
            b => b,
        };
        // Isi CPU yang langsung masuk GPU diunggah lewat cache, tanpa disalin dulu.
        if let (Side::C(x), Some(_)) = (&b, l.effects().enumerate().find(|(i, e)| which.contains(i) && e.enabled).filter(|e| supported(&e.1.kind))) {
            b = Side::G(g.fits(x.w, x.h).then(|| g.upload(x))?);
        }
        b = shift(b, 1);
        // Effect Stack penuh sama dengan efek-efek di dalamnya yang dipasang berurutan.
        let mut list: Vec<(usize, &bm_core::Group)> = vec![];
        for (i, e) in l.effects().enumerate().filter(|(i, e)| which.contains(i) && e.enabled) {
            if e.kind == "fx.stack" && self.params(c, l, e, t).f("mix") >= 100. { list.extend(e.groups().filter(|g| g.enabled && g.kind.starts_with("fx.")).map(|g| (i, g))) } else { list.push((i, e)) }
        }
        for (i, e) in list {
            if e.kind.ends_with("ctl") || fx::inert(&e.kind) {
                continue;
            }
            let (p, cx) = (self.params(c, l, e, t), Ctx { r: self, comp: c, layer: l, t, size, depth, index: i });
            let clock = crate::timing::start();
            if supported(&e.kind) && crate::fx8::options(e).is_none() {
                let x = match b {
                    Side::G(x) => x,
                    Side::C(x) => g.fits(x.w, x.h).then(|| g.upload(&x))?,
                };
                match apply(g, &x, &p, &cx) {
                    Some(o) => {
                        b = Side::G(o);
                        if clock.is_some() { g.settle() }
                        crate::timing::stop(clock, l.id, Some(e.uid));
                        continue;
                    }
                    None => b = Side::G(x),
                }
            }
            let x = match b {
                Side::G(x) => g.download(&x)?,
                Side::C(x) => Arc::unwrap_or_clone(x),
            };
            b = Side::C(Arc::new(fx::apply(x, &p, &cx)));
            crate::timing::stop(clock, l.id, Some(e.uid));
        }
        // Layer penyesuaian selalu butuh hasil di GPU.
        if l.adjustment {
            if let Side::C(x) = &b {
                b = Side::G(g.fits(x.w, x.h).then(|| g.upload(x))?);
            }
        }
        Some(shift(b, -1))
    }
}

/// Efek yang punya versi GPU.
pub fn supported(k: &str) -> bool {
    SUPPORTED.contains(&k) || LOOKS.contains(&k) || MORE.contains(&k)
}
pub use lanjut::MORE;
pub use look::LOOKS;
pub const SUPPORTED: &[&str] = &[
    "fx.gaussian", "fx.box", "fx.directional", "fx.radial", "fx.sharpen", "fx.unsharp", "fx.bokeh", "fx.levels", "fx.curves", "fx.brightness", "fx.hue", "fx.balance",
    "fx.exposure", "fx.vibrance", "fx.temperature", "fx.tint", "fx.tritone", "fx.bw", "fx.mixer", "fx.invert", "fx.threshold", "fx.posterize", "fx.transform", "fx.corner",
    "fx.wave", "fx.twirl", "fx.bulge", "fx.ripple", "fx.turbulent", "fx.mirror", "fx.polar", "fx.offset", "fx.tile", "fx.optics", "fx.kaleido", "fx.shake", "fx.fill",
    "fx.ramp", "fx.four", "fx.checker", "fx.grid", "fx.circle", "fx.chroma", "fx.luma", "fx.spill", "fx.fractal", "fx.grain", "fx.glow", "fx.rgbsplit", "fx.shadow",
    "fx.mosaic", "fx.edges", "fx.emboss", "fx.vignette", "fx.linwipe", "fx.radwipe", "fx.iris", "fx.blinds", "fx.bevel", "fx.scan",
    "fx.flares", "fx.emitter", "fx.swarm", "fx.starglow", "fx.edgerays", "fx.spectral", "fx.leak", "fx.lighttrans", "fx.film", "fx.deepglow", "fx.twitch",
];

/// Versi GPU satu efek; `None` bila kombinasi parameternya dikerjakan CPU.
/// Setiap cabang mengikuti cabang bernama sama di `fx.rs`.
fn apply(g: &Gpu, b: &GImg, p: &Params, cx: &Ctx) -> Option<GImg> {
    use std::f32::consts::{PI, TAU};
    if bm_core::registry::wide(p.group) { return None }
    let (s, k) = (b.scale, p.group.kind.as_str());
    let lt = cx.layer.local(cx.t);
    let pad_for = |v: f32| v.clamp(0., 1500.).ceil() as usize;
    let compass = |d: f32| { let a = d.to_radians(); (a.sin(), -a.cos()) };
    let same = || Some(b.clone());
    let pc = |k: &str| p.f(k) / 100.;
    let big = cx.size[0].max(cx.size[1]) as f32 * s;
    let (z0, z1) = (b.to_px([0., 0.]), b.to_px(cx.size));
    macro_rules! map {
        ($b:expr, $n:literal, $f:expr, $($v:expr),* $(,)?) => { Some(g.map($n, $f, $b, None, $b.dim(), &[$($v as f32),*])) };
    }
    // Koreksi warna: `c` = warna lurus, isi `r`.
    macro_rules! rgb {
        ($n:literal, $f:literal, $v:expr) => { Some(g.map($n, concat!("if (q.w <= 0.0) { return q; } let c = q.xyz / max(q.w, 1e-5); var r = c; ", $f, " return vec4<f32>(max(r, vec3<f32>(0.0)) * q.w, q.w);"), b, None, b.dim(), &$v)) };
    }
    match k {
        "fx.gaussian" | "fx.box" => {
            let r = p.f("radius").max(0.) * s;
            let (dir, edge) = (p.i("dir"), p.b("edge"));
            if r < 0.05 { return same() }
            let (x, y) = (if dir == 2 { 0. } else { r }, if dir == 1 { 0. } else { r });
            if k == "fx.gaussian" {
                let b = if edge { b.clone() } else { g.pad(b, pad_for(r * 1.5 + 1.)) };
                return Some(g.gauss(&b, x / 2., y / 2., edge));
            }
            let it = p.i("iter").clamp(1, 10);
            if it < 3 { return None }
            let b = if edge { b.clone() } else { g.pad(b, pad_for(r * it as f32 + 1.)) };
            let f = |r: f32| if r > 0. { (((2. * r + 1.).powi(2) - 1.) / 12. * it as f32).sqrt() } else { 0. };
            Some(g.gauss(&b, f(x), f(y), edge))
        }
        "fx.directional" => {
            let l = p.f("length") * s;
            if l < 0.3 { return same() }
            let (dx, dy) = compass(p.f("angle"));
            let b = &g.pad(b, pad_for(l));
            map!(b, "fx.directional", "let n = i32(P[3]); var a = vec4<f32>(0.0); for (var i = 0; i < n; i++) { let k = (f32(i) / f32(n - 1) * 2.0 - 1.0) * P[2]; a += smp(x + P[0] * k, y + P[1] * k); } return a / f32(n);", dx, dy, l, ((l * 2.) as i32).clamp(3, 160))
        }
        "fx.radial" => {
            let (c, am) = (b.to_px(p.v2("center")), p.f("amount"));
            if am < 0.05 { return same() }
            map!(b, "fx.radial", "let dx = x - P[0]; let dy = y - P[1]; var a = vec4<f32>(0.0); for (var i = 0; i < 48; i++) { let k = f32(i) / 47.0 - 0.5; var u: vec2<f32>; if (P[3] > 0.5) { u = rot2(dx, dy, k * P[2] * PI / 180.0); } else { let z = 1.0 + k * P[2] / 100.0; u = vec2<f32>(dx * z, dy * z); } a += smp(P[0] + u.x, P[1] + u.y); } return a / 48.0;", c[0], c[1], am, (p.i("type") == 0) as u32)
        }
        "fx.sharpen" | "fx.unsharp" => {
            let un = k == "fx.unsharp";
            let (r, th) = (if un { p.f("radius") * s } else { 0.8 }, if un { p.f("threshold") / 255. } else { 0. });
            let m = g.gauss(b, r, r, true);
            Some(g.map("fx.unsharp", "let d = q.xyz - aat(i32(x), i32(y)).xyz; let r = min(max(q.xyz + d * P[0], vec3<f32>(0.0)), max(vec3<f32>(q.w), q.xyz)); return vec4<f32>(select(r, q.xyz, abs(d) < vec3<f32>(P[1])), q.w);", b, Some(&m), b.dim(), &[pc("amount"), th]))
        }
        "fx.bokeh" => {
            let r = (p.f("radius") * s).min(80.);
            if r < 0.5 { return same() }
            let n = p.f("blades").round();
            let b = &g.pad(b, pad_for(r) + 1);
            let cnt = ((r * r * 0.9) as usize).clamp(48, 420);
            let mut v = vec![cnt as f32, p.f("bright"), pc("threshold")];
            for i in 0..cnt {
                let (d, a) = (((i as f32 + 0.5) / cnt as f32).sqrt(), i as f32 * 2.399_963);
                let k = if n >= 3. { let w = TAU / n; (w / 2.).cos() / ((a.rem_euclid(w)) - w / 2.).cos() } else { 1. };
                v.extend([a.cos() * d * r * k, a.sin() * d * r * k]);
            }
            Some(g.map("fx.bokeh", "let n = i32(P[0]); var a = vec4<f32>(0.0); var k = 0.0; for (var i = 0; i < n; i++) { let t = at(i32(round(x - 0.5 + P[3 + i * 2])), i32(round(y - 0.5 + P[4 + i * 2]))); let e = 1.0 + P[1] * sm(P[2], 1.0, luma(t)); a += t * e; k += e; } return a / k;", b, None, b.dim(), &v))
        }
        "fx.levels" => map!(b, "fx.levels", "let c = unmul(q); let ch = i32(P[0]); let d = max(abs(P[2] - P[1]), 1e-4) * sign(P[2] - P[1] + 1e-9);
            if (ch == 4) { let a = mix(P[4], P[5], pow(sat1((q.w - P[1]) / d), P[3])); return vec4<f32>(c.xyz * a, a); }
            if (q.w <= 0.0) { return q; } let f = mix(vec3<f32>(P[4]), vec3<f32>(P[5]), pow(clamp((c.xyz - P[1]) / d, vec3<f32>(0.0), vec3<f32>(1.0)), vec3<f32>(P[3])));
            var r = c.xyz; if (ch == 0) { r = f; } if (ch == 1) { r.x = f.x; } if (ch == 2) { r.y = f.y; } if (ch == 3) { r.z = f.z; } return vec4<f32>(max(r, vec3<f32>(0.0)) * q.w, q.w);",
            p.i("channel"), p.f("in_black") / 255., p.f("in_white") / 255., 1. / p.f("gamma").max(0.01), p.f("out_black") / 255., p.f("out_white") / 255.),
        "fx.curves" => {
            let l = |k: &str| if let Value::Curve(c) = p.get(k) { fx::curve_lut(&c) } else { fx::curve_lut(&[]) };
            let v: Vec<f32> = ["rgb", "r", "g", "b"].iter().flat_map(|k| l(k)).collect();
            Some(g.map("fx.curves", "if (q.w <= 0.0) { return q; } let c = clamp(q.xyz / max(q.w, 1e-5), vec3<f32>(0.0), vec3<f32>(1.0)); var r: vec3<f32>;
                for (var i = 0; i < 3; i++) { let f = c[i] * 1023.0; let j = min(i32(f), 1022); let b = (i + 1) * 1024; let u = sat1(mix(P[b + j], P[b + j + 1], f - f32(j))) * 1023.0; let m = min(i32(u), 1022); r = select(r, vec3<f32>(mix(P[m], P[m + 1], u - f32(m))), vec3<i32>(0, 1, 2) == vec3<i32>(i)); }
                return vec4<f32>(max(r, vec3<f32>(0.0)) * q.w, q.w);", b, None, b.dim(), &v))
        }
        "fx.brightness" => {
            let c = pc("contrast");
            rgb!("fx.brightness", "r = clamp((c + P[0] - 0.5) * P[1] + 0.5, vec3<f32>(0.0), vec3<f32>(1.0));", [p.f("brightness") / 255., if c >= 0. { 1. / (1. - c * 0.99) } else { 1. + c }])
        }
        "fx.hue" => rgb!("fx.hue", "var v = hsl_of(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0))); if (P[3] > 0.5) { v.x = fract(P[0]); v.y = (P[1] + 1.0) / 2.0; } else { v.x = fract(v.x + P[0]); v.y *= select(1.0 + P[1], 1.0 + P[1] * 3.0, P[1] > 0.0); }
            v.z = select(v.z * (1.0 + P[2]), v.z + (1.0 - v.z) * P[2], P[2] > 0.0); r = hsl_to(vec3<f32>(v.x, sat1(v.y), sat1(v.z)));", [p.f("hue") / 360., pc("sat"), pc("light"), p.b("colorize") as u32 as f32]),
        "fx.balance" => {
            let v: Vec<f32> = ["s", "m", "h"].iter().flat_map(|a| ["r", "g", "b"].map(|c| p.f(&format!("{a}{c}")) / 100. * 0.5)).collect();
            rgb!("fx.balance", "let y1 = lum3(c); let ws = 1.0 - sm(0.0, 0.5, y1); let wh = sm(0.5, 1.0, y1); let wm = 1.0 - ws - wh; r = clamp(c + vec3<f32>(P[0], P[1], P[2]) * ws * 0.6 + vec3<f32>(P[3], P[4], P[5]) * wm * 0.8 + vec3<f32>(P[6], P[7], P[8]) * wh * 0.6, vec3<f32>(0.0), vec3<f32>(1.0));", v)
        }
        "fx.exposure" => rgb!("fx.exposure", "r = min(pow(max(pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2)) * P[0] + P[1], vec3<f32>(0.0)), vec3<f32>(P[2] / 2.2)), vec3<f32>(16.0));", [2f32.powf(p.f("exposure")), p.f("offset"), 1. / p.f("gamma").max(0.01)]),
        "fx.vibrance" => rgb!("fx.vibrance", "let l = lum3(c); let k = (1.0 + P[0] * (1.0 - min(csat(c), 1.0))) * P[1]; r = clamp(l + (c - l) * k, vec3<f32>(0.0), vec3<f32>(1.0));", [pc("vibrance"), 1. + pc("sat")]),
        "fx.temperature" => {
            let (t, i) = (pc("temp"), pc("tint"));
            rgb!("fx.temperature", "r = min(c * vec3<f32>(P[0], P[1], P[2]), vec3<f32>(1.0));", [1. + t * 0.35 + i * 0.1, 1. - i * 0.25, 1. - t * 0.35 + i * 0.1])
        }
        "fx.tint" => {
            let (k, w) = (p.c("black"), p.c("white"));
            rgb!("fx.tint", "r = mix(c, mix(vec3<f32>(P[0], P[1], P[2]), vec3<f32>(P[3], P[4], P[5]), lum3(c)), P[6]);", [k[0], k[1], k[2], w[0], w[1], w[2], pc("amount")])
        }
        "fx.tritone" => {
            let (h, m, l) = (p.c("high"), p.c("mid"), p.c("low"));
            rgb!("fx.tritone", "let l = min(lum3(c), 1.0); let m = vec3<f32>(P[3], P[4], P[5]); if (l < 0.5) { r = mix(vec3<f32>(P[0], P[1], P[2]), m, l * 2.0); } else { r = mix(m, vec3<f32>(P[6], P[7], P[8]), l * 2.0 - 1.0); } r = mix(r, c, P[9]);", [l[0], l[1], l[2], m[0], m[1], m[2], h[0], h[1], h[2], pc("blend")])
        }
        "fx.bw" => rgb!("fx.bw", "r = vec3<f32>(sat1(dot(c, vec3<f32>(P[0], P[1], P[2]))));", [pc("r"), pc("g"), pc("b")]),
        "fx.mixer" => {
            let v: Vec<f32> = ["r", "g", "b"].iter().flat_map(|a| ["r", "g", "b"].map(|c| p.f(&format!("{a}{c}")) / 100.)).collect();
            rgb!("fx.mixer", "r = clamp(vec3<f32>(dot(c, vec3<f32>(P[0], P[1], P[2])), dot(c, vec3<f32>(P[3], P[4], P[5])), dot(c, vec3<f32>(P[6], P[7], P[8]))), vec3<f32>(0.0), vec3<f32>(1.0));", v)
        }
        "fx.invert" => map!(b, "fx.invert", "let c = unmul(q); if (P[0] > 0.5) { let a = mix(1.0 - q.w, q.w, P[1]); return vec4<f32>(c.xyz * a, a); } if (q.w <= 0.0) { return q; } return vec4<f32>(max(mix(1.0 - c.xyz, c.xyz, P[1]), vec3<f32>(0.0)) * q.w, q.w);", p.i("channel"), pc("blend")),
        "fx.threshold" => rgb!("fx.threshold", "r = vec3<f32>(select(0.0, 1.0, lum3(c) >= P[0]));", [p.f("level") / 255.]),
        "fx.posterize" => rgb!("fx.posterize", "r = min(floor(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)) * P[0] * 0.99609375) / (P[0] - 1.0), vec3<f32>(1.0));", [p.f("levels").round().max(2.)]),
        "fx.transform" => {
            let sc = p.v2("scale");
            let (sx, sy) = (sc[0] as f32 / 100., sc[1] as f32 / 100.);
            if sx.abs() < 1e-5 || sy.abs() < 1e-5 { return None }
            let (sk, r) = (p.f("skew").to_radians().tan(), p.f("rotation").to_radians());
            let (a, o) = (b.to_px(p.v2("anchor")), b.to_px(p.v2("position")));
            let fw = |x: f32, y: f32| { let (x, y) = ((x - a[0]) * sx, (y - a[1]) * sy); let (x, y) = fx::rot2(x + y * sk, y, r); [x + o[0], y + o[1]] };
            let (w, h) = (b.w as f32, b.h as f32);
            let d = fx::fit(b.dim(), &[fw(0., 0.), fw(w, 0.), fw(0., h), fw(w, h)]);
            if !g.fits(d.w, d.h) { return None }
            Some(g.map("fx.transform", "let v = rot2(x + P[0] - P[4], y + P[1] - P[5], -P[6]); return smp((v.x - v.y * P[7]) / P[8] + P[2], v.y / P[9] + P[3]) * P[10];", b, None, d, &[(d.ox - b.ox) as f32, (d.oy - b.oy) as f32, a[0], a[1], o[0], o[1], r, sk, sx, sy, pc("opacity")]))
        }
        "fx.corner" => {
            let q = ["tl", "tr", "br", "bl"].map(|k| b.to_px(p.v2(k)));
            let h = fx::quad_homography(q, [z0[0], z0[1], z1[0], z1[1]])?;
            let d = fx::fit(b.dim(), &q);
            if !g.fits(d.w, d.h) { return None }
            let mut v = vec![(d.ox - b.ox) as f32, (d.oy - b.oy) as f32];
            v.extend(h);
            Some(g.map("fx.corner", "let u = x + P[0]; let t = y + P[1]; let w = P[8] * u + P[9] * t + P[10]; if (w <= 1e-9) { return vec4<f32>(0.0); } return smp((P[2] * u + P[3] * t + P[4]) / w, (P[5] * u + P[6] * t + P[7]) / w);", b, None, d, &v))
        }
        "fx.wave" => {
            let (h, w) = (p.f("height") * s, (p.f("width") * s).max(1.));
            let ((dx, dy), ph) = (compass(p.f("dir")), p.n("phase") / 360. + lt * p.n("speed"));
            let ty = p.i("type");
            // Fase dilipat supaya presisi f32 tidak habis; Noise butuh fase utuh.
            let ph = if ty == 4 { ph } else { ph.rem_euclid(1.) };
            let b = &g.pad(b, pad_for(h.abs()));
            map!(b, "fx.wave", "let u = ((x + f32(H.s.z)) * P[2] + (y + f32(H.s.w)) * P[3]) / P[1] - P[4]; let f = fract(u); var k = 0.0; let t = i32(P[5]);
                if (t == 0) { k = sin(u * TAU); } else if (t == 1) { k = select(-1.0, 1.0, f < 0.5); } else if (t == 2) { k = 1.0 - 4.0 * abs(f - 0.5); } else if (t == 3) { k = 2.0 * f - 1.0; } else { k = noise3(u * 2.0, 0.0, 0.0, 3u); }
                k *= P[0]; return smp(x - P[3] * k, y + P[2] * k);", h, w, dx, dy, ph, ty)
        }
        "fx.twirl" => {
            let c = b.to_px(p.v2("center"));
            map!(b, "fx.twirl", "let dx = x - P[0]; let dy = y - P[1]; let k = 1.0 - min(hyp(dx, dy) / max(P[3], 1e-3), 1.0); let v = rot2(dx, dy, -P[2] * k * k); return smp(P[0] + v.x, P[1] + v.y);", c[0], c[1], p.f("angle").to_radians(), pc("radius") * big)
        }
        "fx.bulge" => {
            let c = b.to_px(p.v2("center"));
            map!(b, "fx.bulge", "let dx = x - P[0]; let dy = y - P[1]; let d = hyp(dx / P[2], dy / P[3]); if (d >= 1.0) { return smp(x, y); } let k = 1.0 - P[4] * 0.5 * (1.0 - d) * (1.0 - d) * min(1.0 + d, 1.6); return smp(P[0] + dx * k, P[1] + dy * k);", c[0], c[1], p.f("rx") * s, p.f("ry") * s, p.f("height"))
        }
        "fx.ripple" => {
            let c = b.to_px(p.v2("center"));
            map!(b, "fx.ripple", "let dx = x - P[0]; let dy = y - P[1]; let d = hyp(dx, dy); if (d < 1e-3 || d > P[2]) { return smp(x, y); } let k = sin((d / P[3] - P[5]) * TAU) * P[4] * (1.0 - d / P[2]); return smp(x + dx / d * k, y + dy / d * k);", c[0], c[1], pc("radius") * big, (p.f("width") * s).max(1.), p.f("height") * s, (lt * p.n("speed")).rem_euclid(1.))
        }
        "fx.turbulent" => {
            let (a, o) = (p.f("amount") * s, p.v2("offset"));
            let b = &g.pad(b, pad_for(a.abs()));
            map!(b, "fx.turbulent", "let u = (x + P[2]) / P[1]; let v = (y + P[3]) / P[1]; let sd = u32(P[6]); return smp(x + fbm(u, v, P[4], P[5], 0.5, sd, 0) * P[0], y + fbm(u + 31.7, v + 11.3, P[4], P[5], 0.5, sd ^ 0xabcu, 0) * P[0]);", a, (p.f("size") * s).max(1.), b.ox as f32 - o[0] as f32 * s, b.oy as f32 - o[1] as f32 * s, p.f("evolution") / 90., p.f("complexity"), p.f("seed"))
        }
        "fx.mirror" => {
            let (c, (sn, cs)) = (b.to_px(p.v2("center")), p.f("angle").to_radians().sin_cos());
            map!(b, "fx.mirror", "let d = (x - P[0]) * P[2] + (y - P[1]) * P[3]; if (d > 0.0) { return smp(x - 2.0 * d * P[2], y - 2.0 * d * P[3]); } return smp(x, y);", c[0], c[1], cs, sn)
        }
        "fx.polar" => map!(b, "fx.polar", "let w = P[2]; let h = P[3]; let x1 = x - P[0]; let y1 = y - P[1]; var u: f32; var v: f32;
            if (P[5] > 0.5) { let a = x1 / w * TAU; let r = y1 / h * h / 2.0; u = w / 2.0 + sin(a) * r; v = h / 2.0 - cos(a) * r; } else { let dx = x1 - w / 2.0; let dy = y1 - h / 2.0; u = emod(at2(dx, -dy), TAU) / TAU * w; v = hyp(dx, dy) / (h / 2.0) * h; }
            return smp(mix(x1, u, P[4]) + P[0], mix(y1, v, P[4]) + P[1]);", z0[0], z0[1], z1[0] - z0[0], z1[1] - z0[1], pc("amount"), p.i("type")),
        "fx.offset" => {
            let v = p.v2("shift");
            map!(b, "fx.offset", "return smpc(emod(x - P[0], f32(H.s.x)), emod(y - P[1], f32(H.s.y)));", (v[0] - cx.size[0] / 2.) as f32 * s, (v[1] - cx.size[1] / 2.) as f32 * s)
        }
        "fx.tile" => {
            let c = b.to_px(p.v2("center"));
            let (w, h) = (z1[0] - z0[0], z1[1] - z0[1]);
            let (ow, oh) = ((w * pc("ow")).min(16000.), (h * pc("oh")).min(16000.));
            let d = Dim { w: ow.max(1.) as usize, h: oh.max(1.) as usize, ox: b.ox + (z0[0] + w / 2. - ow / 2.) as i32, oy: b.oy + (z0[1] + h / 2. - oh / 2.) as i32, scale: s };
            if !g.fits(d.w, d.h) { return None }
            Some(g.map("fx.tile", "var u = (x + P[0] - P[2]) / P[4] + 0.5; var v = (y + P[1] - P[3]) / P[5] + 0.5; let iu = floor(u); let iv = floor(v); u -= iu; v -= iv; if (P[6] > 0.5) { if (emod(iu, 2.0) == 1.0) { u = 1.0 - u; } if (emod(iv, 2.0) == 1.0) { v = 1.0 - v; } } return smpc(P[7] + u * P[9], P[8] + v * P[10]);", b, None, d,
                &[(d.ox - b.ox) as f32, (d.oy - b.oy) as f32, c[0], c[1], (w * pc("tw")).max(1.), (h * pc("th")).max(1.), p.b("mirror") as u32 as f32, z0[0], z0[1], w, h]))
        }
        "fx.optics" => {
            let c = b.to_px(p.v2("center"));
            map!(b, "fx.optics", "let dx = (x - P[0]) / P[2]; let dy = (y - P[1]) / P[2]; let k = 1.0 + P[3] * (dx * dx + dy * dy); return smp(P[0] + dx * k * P[2], P[1] + dy * k * P[2]);", c[0], c[1], (cx.size[0].hypot(cx.size[1]) / 2.) as f32 * s, pc("amount"))
        }
        "fx.kaleido" => {
            let c = b.to_px(p.v2("center"));
            map!(b, "fx.kaleido", "let dx = x - P[0]; let dy = y - P[1]; let d = hyp(dx, dy); var a = emod(at2(dy, dx) - P[3], P[2]); a = min(a, P[2] - a) + P[3]; let w = f32(H.s.x); let h = f32(H.s.y);
                var u = emod(P[0] + cos(a) * d, 2.0 * w); if (u > w) { u = 2.0 * w - u; } var v = emod(P[1] + sin(a) * d, 2.0 * h); if (v > h) { v = 2.0 * h - v; } return smpc(u, v);", c[0], c[1], TAU / p.f("seg").round().max(2.), p.f("rotation").to_radians())
        }
        "fx.shake" => {
            let (a, f, r, sd) = (p.f("amp") * s, p.n("freq"), p.f("rot").to_radians(), p.n("seed") as u64);
            let n = |k: u64| bm_core::noise::noise1(lt * f, bm_core::noise::hash(sd ^ (k * 977))) as f32;
            let b = &g.pad(b, pad_for(a + r * 0.5 * b.w.max(b.h) as f32).min(400));
            let c = b.to_px([cx.size[0] / 2., cx.size[1] / 2.]);
            map!(b, "fx.shake", "let v = rot2(x - P[0] - P[2], y - P[1] - P[3], -P[4]); return smp(P[0] + v.x, P[1] + v.y);", c[0], c[1], n(1) * a, n(2) * a, n(3) * r)
        }
        "fx.fill" => {
            let c = p.c("color");
            map!(b, "fx.fill", "return mix(q, premul(pc(0), q.w), P[4]);", c[0], c[1], c[2], c[3], pc("opacity"))
        }
        "fx.ramp" => {
            let (a, e, c1, c2) = (b.to_px(p.v2("start")), b.to_px(p.v2("end")), p.c("c1"), p.c("c2"));
            map!(b, "fx.ramp", "let u = x - P[0]; let v = y - P[1]; let l2 = max(P[2] * P[2] + P[3] * P[3], 1e-6); var f = (u * P[2] + v * P[3]) / l2; if (P[4] > 0.5) { f = hyp(u, v) / sqrt(l2); } if (P[5] > 0.0) { f += (uhash(u32(i32(y) * H.d.x + i32(x))) - 0.5) * P[5]; } return mix(premul(mix(pc(7), pc(11), sat1(f)), q.w), q, P[6]);",
                a[0], a[1], e[0] - a[0], e[1] - a[1], (p.i("shape") == 1) as u32, p.f("scatter") / 255., pc("blend"), c1[0], c1[1], c1[2], c1[3], c2[0], c2[1], c2[2], c2[3])
        }
        "fx.four" => {
            let mut v = vec![2.2 * 100. / p.f("smooth").max(1.), pc("opacity")];
            for i in 1..5 {
                v.extend(b.to_px(p.v2(&format!("p{i}"))));
                v.extend(p.c(&format!("c{i}")));
            }
            Some(g.map("fx.four", "var c = vec4<f32>(0.0); var w = 0.0; for (var i = 0; i < 4; i++) { let b = 2 + i * 6; let d = 1.0 / pow(hyp(x - P[b], y - P[b + 1]) + 1.0, P[0]); c += pc(b + 2) * d; w += d; } return mix(q, premul(c / w, q.w), P[1]);", b, None, b.dim(), &v))
        }
        "fx.checker" | "fx.grid" => {
            let (a, z, c, gr) = (b.to_px(p.v2("anchor")), p.v2("size"), p.c("color"), k == "fx.grid");
            map!(b, "fx.grid", "let u = x - P[0]; let v = y - P[1]; let w = P[2]; let h = P[3]; var k: f32;
                if (P[4] > 0.5) { let a = emod(u, w); let b = emod(v, h); k = max(sat1(P[5] - min(a, w - a) + 0.5), sat1(P[5] - min(b, h - b) + 0.5)); }
                else { let a = emod(u / w, 2.0); let b = emod(v / h, 2.0); let p1 = sat1(select(-min(a - 1.0, 2.0 - a), min(a, 1.0 - a), a < 1.0) * w + 0.5); let q1 = sat1(select(-min(b - 1.0, 2.0 - b), min(b, 1.0 - b), b < 1.0) * h + 0.5); k = p1 * q1 + (1.0 - p1) * (1.0 - q1); }
                let o = premul(pc(8), k * P[6]); if (P[7] > 0.5) { return over(o, q); } return o;", a[0], a[1], (z[0] as f32 * s).max(0.5), (z[1] as f32 * s).max(0.5), gr as u32, if gr { p.f("border") * s / 2. } else { 0. }, pc("opacity"), p.b("over") as u32, c[0], c[1], c[2], c[3])
        }
        "fx.circle" => {
            let (a, c) = (b.to_px(p.v2("center")), p.c("color"));
            map!(b, "fx.circle", "let d = hyp(x - P[0], y - P[1]); var k = sat1((P[2] - d) / P[4] + 0.5); if (P[3] > 0.0) { k *= sat1((d - P[2] + P[3]) / P[4] + 0.5); } let o = premul(pc(7), k * P[5]); if (P[6] > 0.5) { return over(o, q); } return o;", a[0], a[1], p.f("radius") * s, p.f("thickness") * s, (p.f("feather") * s).max(1.), pc("opacity"), p.b("over") as u32, c[0], c[1], c[2], c[3])
        }
        "fx.chroma" => {
            let c = p.c("color");
            let mc = if c[1] >= c[2] && c[1] >= c[0] { 1 } else if c[2] >= c[0] { 2 } else { 0 };
            map!(b, "fx.chroma", "if (q.w <= 0.0) { return q; } var c = unmul(q); let w = vec3<f32>(0.299, 0.587, 0.114); let ky = dot(vec3<f32>(P[0], P[1], P[2]), w); let k = vec2<f32>((P[2] - ky) * 0.565, (P[0] - ky) * 0.713); let kl = max(length(k), 1e-4);
                let l = dot(c.xyz, w); let u = vec2<f32>((c.z - l) * 0.565, (c.x - l) * 0.713); let m = sm(P[3] * 0.6, P[3] * 0.6 + P[4], length(u - k)); if (P[6] > 0.5) { return vec4<f32>(m, m, m, 1.0); }
                let al = max(dot(u, k) / kl, 0.0) / kl; let mc = i32(P[7]); var lim = 0.0; for (var i = 0; i < 3; i++) { if (i != mc) { lim = max(lim, c[i]); } } var o = c.xyz; if (c[mc] > lim) { o = select(o, vec3<f32>(mix(c[mc], lim, min(P[5] * (0.4 + al), 1.0))), vec3<i32>(0, 1, 2) == vec3<i32>(mc)); } let a = q.w * m; return vec4<f32>(o * a, a);",
                c[0], c[1], c[2], pc("tol"), pc("soft").max(0.002), pc("spill"), p.i("view"), mc)
        }
        "fx.luma" => {
            let (th, so) = (p.f("threshold") / 255., (p.f("soft") / 255.).max(0.002));
            map!(b, "fx.luma", "let m = sm(P[1], P[2], luma(unmul(q))); return q * select(1.0 - m, m, P[0] < 0.5);", p.i("type"), th - so / 2., th + so / 2.)
        }
        "fx.spill" => rgb!("fx.spill", "if (P[0] < 0.5) { let l = (c.x + c.z) / 2.0; if (c.y > l) { r.y = max(c.y - (c.y - l) * P[1], 0.0); } } else { let l = (c.x + c.y) / 2.0; if (c.z > l) { r.z = max(c.z - (c.z - l) * P[1], 0.0); } }", [p.i("color") as f32, pc("amount")]),
        "fx.fractal" => {
            let (z, st, of) = (p.f("size").max(0.1) * s, p.v2("stretch"), p.v2("offset"));
            let (sx, sy) = (z * (st[0] as f32 / 100.).max(0.001), z * (st[1] as f32 / 100.).max(0.001));
            let n = p.f("complexity").min((sx.min(sy).max(1.)).log2() + 1.5).max(1.);
            map!(b, "fx.fractal", "let v = rot2(x - 0.5 + P[0], y - 0.5 + P[1], P[2]); var f = fbm(v.x / P[3], v.y / P[4], P[5], P[6], P[7], u32(P[8]), i32(P[9])) * 0.9 * P[10] + 0.5 + P[11]; if (P[12] > 0.5) { f = 1.0 - f; } f = sat1(f) * q.w; return mix(q, vec4<f32>(f, f, f, q.w), P[13]);",
                b.ox as f32 - of[0] as f32 * s, b.oy as f32 - of[1] as f32 * s, -p.f("rotation").to_radians(), sx, sy, p.f("evolution") / 90., n, pc("sub"), p.f("seed"), p.i("type"), pc("contrast"), pc("bright"), p.b("invert") as u32, pc("opacity"))
        }
        "fx.grain" => {
            let sd = bm_core::noise::hash(cx.comp.frame_of(cx.t) as u64 ^ cx.layer.id << 20) as u32;
            // Benih 32 bit dipecah dua supaya utuh melewati f32.
            map!(b, "fx.grain", "let u = unmul(q); let l = 2.0 * luma(u) - 1.0; let k = noise3((x - 0.5) / P[1], (y - 0.5) / P[1], 0.5, u32(P[2]) | (u32(P[3]) << 16u)) * P[0] * 0.45 * (1.0 - l * l * 0.6); return vec4<f32>(clamp(u.xyz + k, vec3<f32>(0.0), vec3<f32>(1.0)) * q.w, q.w);", pc("amount"), (p.f("size") * s).max(0.5), sd & 0xffff, sd >> 16)
        }
        "fx.glow" => {
            let (th, r) = (pc("threshold"), p.f("radius") * s);
            let c = if p.b("tint") { p.c("color") } else { [-1., 0., 0., 0.] };
            let b = g.pad(b, pad_for(r * 2.));
            let h = g.map("fx.glow1", "let l = max(luma(q), max(q.x, max(q.y, q.z)) * 0.8); var m = 1.0; if (P[0] > 0.0) { m = sm(P[0] * 0.75, max(P[0] * 1.05, P[0] * 0.75 + 0.01), l); } let v = q * m; if (P[1] >= 0.0) { return vec4<f32>(vec3<f32>(P[1], P[2], P[3]) * max(v.x, max(v.y, v.z)), v.w); } return v;", &b, None, b.dim(), &[th, c[0], c[1], c[2]]);
            let (g1, g2) = (g.gauss(&h, r * 0.25, r * 0.25, false), g.gauss(&h, r * 0.8, r * 0.8, false));
            let e = g.map("fx.glow2", "return q * 0.6 + aat(i32(x), i32(y)) * 0.7;", &g1, Some(&g2), b.dim(), &[]);
            Some(g.map("fx.glow3", "let e = aat(i32(x), i32(y)) * P[0]; return vec4<f32>(min(q.xyz + e.xyz, vec3<f32>(1.0)), q.w + (1.0 - q.w) * min(e.w, 1.0));", &b, Some(&e), b.dim(), &[p.f("intensity")]))
        }
        "fx.shadow" => {
            let (c, d, so, (ux, uy)) = (p.c("color"), p.f("dist") * s, p.f("soft") * s, compass(p.f("dir")));
            let b = g.pad(b, pad_for(d.abs() + so * 1.5 + 2.));
            let m = if so > 0.05 { g.gauss(&b, so / 2., so / 2., false) } else { b.clone() };
            Some(g.map("fx.shadow", "let h = premul(pc(0), asmp(x - P[4], y - P[5]).w * P[6]); if (P[7] > 0.5) { return h; } return over(q, h);", &b, Some(&m), b.dim(), &[c[0], c[1], c[2], c[3], ux * d, uy * d, pc("opacity"), p.b("only") as u32 as f32]))
        }
        "fx.bevel" => {
            let (z, (dx, dy)) = (p.f("size") * s, compass(p.f("angle")));
            let m = g.gauss(b, z / 2. + 0.3, z / 2. + 0.3, false);
            Some(g.map("fx.bevel", "let e = (asmp(x - P[0], y - P[1]).w - asmp(x + P[0], y + P[1]).w) * P[2]; let t = select(0.0, q.w, e > 0.0); return vec4<f32>(mix(q.xyz, vec3<f32>(t), min(abs(e), 1.0)), q.w);", b, Some(&m), b.dim(), &[dx * z * 0.7, dy * z * 0.7, p.f("intensity")]))
        }
        "fx.rgbsplit" => {
            let a = p.f("amount") * s;
            let r = p.f("angle").to_radians();
            let b = &g.pad(b, pad_for(a.abs()));
            let c = b.to_px([cx.size[0] / 2., cx.size[1] / 2.]);
            map!(b, "fx.rgbsplit", "var u = vec2<f32>(P[4], P[5]) * P[3]; if (P[6] > 0.5) { u = vec2<f32>(x - P[0], y - P[1]) / P[2] * P[3]; } let a = smp(x - u.x, y - u.y); let m = smp(x, y); let n = smp(x + u.x, y + u.y); return vec4<f32>(a.x, m.y, n.z, max(a.w, max(m.w, n.w)));", c[0], c[1], (cx.size[0].hypot(cx.size[1]) / 2.) as f32 * s, a, r.cos(), r.sin(), p.b("radial") as u32)
        }
        "fx.mosaic" => {
            let (w, h) = (((z1[0] - z0[0]) / p.f("h").round().max(1.)).max(1.), ((z1[1] - z0[1]) / p.f("v").round().max(1.)).max(1.));
            map!(b, "fx.mosaic", "let i = floor((x - P[0]) / P[2]) * P[2] + P[0]; let j = floor((y - P[1]) / P[3]) * P[3] + P[1]; var a = vec4<f32>(0.0); for (var k = 0; k < 16; k++) { a += smp(i + P[2] * (f32(k % 4) + 0.5) / 4.0, j + P[3] * (f32(k / 4) + 0.5) / 4.0); } return a / 16.0;", z0[0], z0[1], w, h)
        }
        "fx.edges" => map!(b, "fx.edges", "let i = i32(x); let j = i32(y); let a = cl(i - 1, j - 1); let c = cl(i + 1, j - 1); let d = cl(i - 1, j + 1); let e = cl(i + 1, j + 1);
            let gx = c + 2.0 * cl(i + 1, j) + e - a - 2.0 * cl(i - 1, j) - d; let gy = d + 2.0 * cl(i, j + 1) + e - a - 2.0 * cl(i, j - 1) - c; let m = min(sqrt(gx * gx + gy * gy), vec4<f32>(1.0)); var r = (1.0 - m) * q.w; if (P[0] > 0.5) { r = m * q.w; } return vec4<f32>(mix(r.xyz, q.xyz, P[1]), q.w);", p.b("invert") as u32, pc("blend")),
        "fx.emboss" => {
            let ((dx, dy), r) = (compass(p.f("dir")), p.f("relief") * s);
            map!(b, "fx.emboss", "let e = (luma(smpc(x - P[0], y - P[1])) - luma(smpc(x + P[0], y + P[1]))) * P[2]; let u = unmul(q); var c = vec3<f32>(0.5); if (P[3] > 0.5) { c = u.xyz; } return vec4<f32>(clamp(c + e, vec3<f32>(0.0), vec3<f32>(1.0)) * q.w, q.w);", dx * r, dy * r, pc("contrast"), p.b("color") as u32)
        }
        "fx.scan" => {
            let ph = (lt as f32 * p.f("roll") * s * 4.) as f64;
            let z = (p.f("size") * s).max(1.);
            map!(b, "fx.scan", "let u = (x - P[0]) / P[2] * 2.0 - 1.0; let v = (y - P[1]) / P[3] * 2.0 - 1.0; let u1 = u * (1.0 + P[4] * v * v); let v1 = v * (1.0 + P[4] * u1 * u1); let a = smp((u1 + 1.0) / 2.0 * P[2] + P[0], (v1 + 1.0) / 2.0 * P[3] + P[1]); let k = 1.0 - P[5] * (0.5 + 0.5 * sin((y / P[6] + P[7]) * TAU)); return vec4<f32>(a.xyz * k, a.w);", z0[0], z0[1], z1[0] - z0[0], z1[1] - z0[1], pc("curve") * 0.25, pc("strength"), z, (ph / z as f64).rem_euclid(1.))
        }
        "fx.vignette" => {
            let (z, f, r) = (pc("size"), pc("feather"), pc("round"));
            let (c, e) = (b.to_px([cx.size[0] / 2., cx.size[1] / 2.]), [cx.size[0] as f32 * s / 2., cx.size[1] as f32 * s / 2.]);
            let m = e[0].min(e[1]);
            map!(b, "fx.vignette", "let k = sm(P[4], P[5], hyp((x - P[0]) / P[2], (y - P[1]) / P[3])) * P[6]; if (k >= 0.0) { return vec4<f32>(q.xyz * (1.0 - k), q.w); } return vec4<f32>(mix(q.xyz, vec3<f32>(q.w), -k), q.w);", c[0], c[1], e[0] + (m - e[0]) * r, e[1] + (m - e[1]) * r, z, z + f, pc("amount"))
        }
        "fx.linwipe" => {
            let (d, f, (ux, uy)) = (pc("done"), (p.f("feather") * s).max(1.), compass(p.f("angle")));
            let vector = matches!(cx.layer.kind, LayerKind::Shape | LayerKind::Text);
            let (c, h) = if vector { ([b.w as f32 / 2., b.h as f32 / 2.], (b.w as f32 * ux.abs() + b.h as f32 * uy.abs()) / 2.) } else { (b.to_px([cx.size[0] / 2., cx.size[1] / 2.]), (cx.size[0] as f32 * ux.abs() + cx.size[1] as f32 * uy.abs()) * s / 2.) };
            let e = -h - f / 2. + (2. * h + f) * d;
            map!(b, "fx.linwipe", "return q * sat1(((x - P[0]) * P[2] + (y - P[1]) * P[3] - P[4]) / P[5] + 0.5);", c[0], c[1], ux, uy, e, f)
        }
        "fx.radwipe" => {
            let (d, c) = (pc("done"), b.to_px(p.v2("center")));
            if d <= 0. { return same() }
            if d >= 1. { return Some(g.fill(b.dim(), [0.; 4])) }
            map!(b, "fx.radwipe", "let dx = x - P[0]; let dy = y - P[1]; var g = emod(at2(dx, -dy) - P[3], TAU); if (P[4] == 1.0) { g = TAU - g; } let r = hyp(dx, dy); var k: f32; if (P[4] == 2.0) { k = (min(g, TAU - g) - P[2] * PI) * r / P[5] + 0.5; } else { k = min((g - P[2] * TAU) * r / P[5] + 0.5, (TAU - g) * r / P[5] + 0.5); } return q * sat1(k);", c[0], c[1], d, p.f("angle").to_radians(), p.i("dir"), (p.f("feather") * s).max(1.))
        }
        "fx.iris" => {
            let (c, n, d) = (b.to_px(p.v2("center")), p.f("points").round(), pc("done"));
            let e = z1;
            let m = [[0., 0.], [e[0], 0.], [0., e[1]], e].iter().map(|q| (q[0] - c[0]).hypot(q[1] - c[1])).fold(0., f32::max) * if n >= 3. { 1. / (PI / n).cos() } else { 1. };
            if d >= 1. { return Some(g.fill(b.dim(), [0.; 4])) }
            map!(b, "fx.iris", "let dx = x - P[0]; let dy = y - P[1]; var l = hyp(dx, dy); if (P[2] >= 3.0) { let w = TAU / P[2]; let g = emod(at2(dx, -dy) - P[4], w) - w / 2.0; l *= cos(g) / cos(w / 2.0); } return q * sat1((l - P[3]) / P[5] + 0.5);", c[0], c[1], n, m * d, p.f("rotation").to_radians(), (p.f("feather") * s).max(1.))
        }
        "fx.blinds" => {
            let (d, (ux, uy)) = (pc("done"), compass(p.f("angle") + 90.));
            if d <= 0. { return same() }
            if d >= 1. { return Some(g.fill(b.dim(), [0.; 4])) }
            map!(b, "fx.blinds", "let g = emod((x + f32(H.s.z)) * P[0] + (y + f32(H.s.w)) * P[1], P[2]); return q * sat1((g - P[3] * P[2]) / P[4] + 0.5);", ux, uy, (p.f("width") * s).max(1.), d, (p.f("feather") * s).max(1.))
        }
        _ if LOOKS.contains(&k) => look::apply(g, b, p, cx),
        _ if MORE.contains(&k) => lanjut::apply(g, b, p, cx),
        _ => kreatif::apply(g, b, p, cx),
    }
}
