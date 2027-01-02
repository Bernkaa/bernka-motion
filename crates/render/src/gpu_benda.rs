//! Pewarnaan benda 3D di GPU: bahan, tekstur, lingkungan, cahaya, bayangan, dan ambient occlusion.
//! Segitiga yang terlihat tetap ditentukan CPU, jadi tepinya sama persis di kedua jalur.
use super::*;
use crate::mesh::{Env, Model, Posed};
use crate::space::{Ao, Caster, Shape, Vis};
use glam::{DMat4, Mat3};
use std::cell::Cell;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

thread_local!(static INSIDE: Cell<bool> = const { Cell::new(false) });
/// Tandai bahwa utas ini sedang memegang giliran GPU.
pub(super) struct Turn;
impl Turn {
    pub fn start() -> Turn {
        INSIDE.with(|i| i.set(true));
        Turn
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        INSIDE.with(|i| i.set(false));
    }
}
pub(crate) fn inside() -> bool {
    INSIDE.with(|i| i.get())
}
/// 0 = belum diuji, 1 = sedang diuji, 2 = GPU, 3 = CPU.
static PICK: AtomicU32 = AtomicU32::new(0);
static TIME: AtomicU64 = AtomicU64::new(0);
/// Laporkan waktu CPU untuk gambar yang sama; yang lebih cepat dipakai selanjutnya.
pub(crate) fn judge(cpu: Duration) {
    if PICK.load(Relaxed) == 1 {
        PICK.store(if TIME.load(Relaxed) < cpu.as_micros() as u64 { 2 } else { 3 }, Relaxed);
    }
}

pub(crate) struct Job<'a> {
    pub m: &'a Arc<Model>,
    pub pose: &'a Arc<Posed>,
    pub mx: DMat4,
    pub cam: &'a bm_core::CameraView,
    pub s: f32,
    pub lights: &'a [crate::Light],
    pub casters: &'a [Caster],
    pub env: Option<&'a Env>,
    pub ao: Option<Ao>,
}
type Kept = (Vec<Weak<Posed>>, Weak<Model>, GImg, Vec<[f32; 2]>, Vec<f32>);
/// Geometri dan tekstur yang sudah diunggah.
#[derive(Default)]
pub(super) struct Scenes(Mutex<Vec<Kept>>);
impl Scenes {
    pub fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}
const TRI: usize = 7;
const MIPS: usize = 14;
/// Satu tekstur: jumlah tingkat, lalu (lebar, tinggi, letak) tiap tingkat.
const TEX: usize = 1 + MIPS * 3;

impl Gpu {
    fn scene3(&self, poses: &[Arc<Posed>], m: &Arc<Model>) -> Option<(GImg, Vec<[f32; 2]>, Vec<f32>)> {
        let mut k = self.scenes.0.lock().unwrap_or_else(|e| e.into_inner());
        let hit = |e: &Kept| e.1.upgrade().is_some_and(|x| Arc::ptr_eq(&x, m)) && e.0.len() == poses.len() && e.0.iter().zip(poses).all(|(a, b)| a.upgrade().is_some_and(|a| Arc::ptr_eq(&a, b)));
        if let Some(e) = k.iter().find(|e| hit(e)) { return Some((e.2.clone(), e.3.clone(), e.4.clone())) }
        let size: usize = poses.iter().map(|p| p.tris.len() * (TRI + 2)).sum::<usize>() + m.texs.iter().flat_map(|t| &t.mips).map(|t| t.2.len() / 2 + 1).sum::<usize>();
        if size * 16 > self.dev.limits().max_storage_buffer_binding_size as usize / 2 || poses.iter().any(|p| p.tris.len() > 2_000_000) { return None }
        let mut v: Vec<Px> = Vec::with_capacity(size);
        let mut at = vec![];
        for p in poses {
            let (nodes, order) = p.bvh.flat();
            let root = v.len();
            for (lo, hi, skip, leaf) in nodes { v.push([lo.x, lo.y, lo.z, skip]); v.push([hi.x, hi.y, hi.z, leaf]) }
            at.push([root as f32, v.len() as f32]);
            for i in order {
                let t = &p.tris[*i as usize];
                v.push([t.p[0].x, t.p[0].y, t.p[0].z, t.uv[0].x]);
                v.push([t.p[1].x, t.p[1].y, t.p[1].z, t.uv[0].y]);
                v.push([t.p[2].x, t.p[2].y, t.p[2].z, t.uv[1].x]);
                v.push([t.n[0].x, t.n[0].y, t.n[0].z, t.uv[1].y]);
                v.push([t.n[1].x, t.n[1].y, t.n[1].z, t.uv[2].x]);
                v.push([t.n[2].x, t.n[2].y, t.n[2].z, t.uv[2].y]);
                v.push([t.mat as f32, 0., 0., 0.]);
            }
        }
        let mut tab = vec![];
        for t in &m.texs {
            let n = t.mips.len().min(MIPS);
            let base = tab.len();
            tab.resize(base + TEX, 0f32);
            tab[base] = n as f32;
            for (i, (w, h, px)) in t.mips.iter().take(n).enumerate() {
                tab[base + 1 + i * 3..base + 4 + i * 3].copy_from_slice(&[*w as f32, *h as f32, v.len() as f32]);
                // Dua texel per vec4; warna 24 bit muat utuh di satu f32.
                let e = |p: &[u8; 4]| (p[0] as f32 + p[1] as f32 * 256. + p[2] as f32 * 65536., p[3] as f32);
                v.extend(px.chunks(2).map(|c| { let (a, b) = (e(&c[0]), c.get(1).map_or((0., 0.), e)); [a.0, a.1, b.0, b.1] }));
            }
        }
        if !self.fits(v.len(), 1) && v.len() * 16 > self.dev.limits().max_storage_buffer_binding_size as usize { return None }
        let img = self.data(Dim { w: v.len(), h: 1, ox: 0, oy: 0, scale: 1. }, bytes(&v));
        k.retain(|e| e.1.strong_count() > 0 && e.0.iter().all(|p| p.strong_count() > 0));
        if k.len() >= 6 { k.remove(0); }
        k.push((poses.iter().map(Arc::downgrade).collect(), Arc::downgrade(m), img.clone(), at.clone(), tab.clone()));
        Some((img, at, tab))
    }
    /// Kirim semua dan tunggu selesai, supaya waktunya bisa diukur.
    pub(super) fn settle(&self) { self.send(); self.dev.poll(wgpu::Maintain::Wait); }
    fn send(&self) {
        let mut g = self.enc.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(e) = g.0.take() { self.queue.submit([e.finish()]); }
        g.1 = 0;
    }
    /// Warnai segitiga yang terlihat. `None` = kerjakan di CPU.
    pub(crate) fn solid(&self, j: &Job, vis: &[Vis], r: [i32; 4]) -> Option<Vec<Px>> {
        let forced = MODE.load(Relaxed) == 2;
        if !forced && PICK.load(Relaxed) == 3 { return None }
        let t0 = std::time::Instant::now();
        // Gambar pertama ikut mengompilasi shader, jadi waktunya diukur pada putaran kedua.
        let fresh = !self.pipes.lock().unwrap_or_else(|e| e.into_inner()).contains_key("benda");
        let mut o = self.solid_raw(j, vis, r)?;
        if forced || PICK.load(Relaxed) == 2 { return Some(o) }
        let mut t = t0.elapsed();
        if fresh { let t0 = std::time::Instant::now(); o = self.solid_raw(j, vis, r)?; t = t0.elapsed() }
        // Bagian yang sangat kecil tidak mewakili kecepatan sebenarnya.
        if vis.len() < 60_000 { return Some(o) }
        TIME.store(t.as_micros() as u64, Relaxed);
        PICK.store(1, Relaxed);
        None
    }
    fn solid_raw(&self, j: &Job, vis: &[Vis], [x0, y0, w, h]: [i32; 4]) -> Option<Vec<Px>> {
        let (w, h) = (w as usize, h as usize);
        if !self.fits(w, h * 2) || self.dead.load(Relaxed) { return None }
        let mut poses = vec![j.pose.clone()];
        let mut cast = vec![];
        if j.lights.iter().any(|l| l.shadow.is_some()) {
            for c in j.casters {
                let Shape::Mesh(p) = &c.kind else { return None };
                let i = poses.iter().position(|q| Arc::ptr_eq(p, q)).unwrap_or_else(|| { poses.push(p.clone()); poses.len() - 1 });
                cast.push((c, i));
            }
        }
        let (scene, at, tab) = self.scene3(&poses, j.m)?;
        // Indeks segitiga mengikuti urutan baru di dalam pohon.
        let new = j.pose.bvh.rank();
        let ids: Vec<Px> = vis.iter().map(|v| v.map(|q| if q.1 == u32::MAX { -1. } else { new[q.1 as usize] as f32 })).collect();
        let vb = self.data(Dim { w, h, ox: 0, oy: 0, scale: 1. }, bytes(&ids));
        let mv = (j.cam.view * j.mx).as_mat4();
        let nrm = { let k = Mat3::from_mat4(j.mx.as_mat4()).inverse().transpose(); if k.is_finite() { k } else { Mat3::IDENTITY } };
        let zf = j.cam.zoom as f32 * j.s;
        let mut p = vec![];
        p.extend(mv.inverse().to_cols_array());
        p.extend(mv.to_cols_array());
        p.extend(j.mx.as_mat4().to_cols_array());
        p.extend(nrm.to_cols_array());
        p.resize(100, 0.);
        let e = j.cam.pos;
        let mvx = mv.x_axis.truncate().length();
        p[57..65].copy_from_slice(&[zf, j.cam.center[0] as f32 * j.s, j.cam.center[1] as f32 * j.s, x0 as f32, y0 as f32, e.x as f32, e.y as f32, e.z as f32]);
        let a = j.ao.unwrap_or(Ao { amount: 0., radius: 1., n: 4 });
        p[65] = j.lights.len() as f32;
        p[67..70].copy_from_slice(&[a.n as f32, a.radius, zf * mvx]);
        p[77] = mvx * mvx;
        p[78] = cast.len() as f32;
        p[82] = a.amount;
        p[86] = at[0][0];
        p[87] = at[0][1];
        p[70] = p.len() as f32;
        for m in &j.m.mats {
            p.extend(m.color.to_array());
            p.extend([m.metal, m.rough, m.emissive.x, m.emissive.y, m.emissive.z, m.normal_scale, m.unlit as u32 as f32]);
            p.extend(m.tex.map(|t| t.filter(|t| *t < j.m.texs.len()).map_or(-1., |t| t as f32)));
        }
        p[85] = p.len() as f32;
        p.extend(tab);
        p[71] = p.len() as f32;
        for l in j.lights {
            p.extend(light_params(l));
            let s = l.shadow.unwrap_or((0., 0.));
            p.extend([s.0, s.1]);
        }
        p[79] = p.len() as f32;
        for (c, i) in &cast {
            p.extend(c.inv.as_mat4().to_cols_array());
            p.extend([c.k as f32, c.opacity, at[*i][0], at[*i][1]]);
        }
        if let Some(e) = j.env {
            p[66] = 1.;
            p[72] = p.len() as f32;
            let (mips, rot, k, blur) = e.parts();
            p[73..77].copy_from_slice(&[mips.len() as f32, rot, k, blur]);
            // Tabel ukuran dan letak, lalu warnanya.
            let mut off = p.len() + mips.len() * 3;
            for m in mips { p.extend([m.w as f32, m.h as f32, off as f32]); off += m.px.len() * 3 }
            for m in mips { p.extend(m.px.iter().flat_map(|q| [q[0], q[1], q[2]])) }
        }
        let d = Dim { w, h, ox: 0, oy: 0, scale: 1. };
        // Dikirim per potong supaya satu kiriman tidak melewati batas waktu driver.
        let run = |name: &'static str, body: &str, a: &GImg, o: &GImg, rows: usize| {
            for y in (0..h).step_by(rows) {
                let n = rows.min(h - y);
                self.dispatch(name, body, Some(&scene), Some(a), o, &p, [w as i32, y as i32, (y + n) as i32, 0], (w, n));
                self.send();
            }
        };
        let both = self.alloc(Dim { h: h * 2, ..d });
        let ao = if a.amount > 0. {
            let raw = self.alloc(d);
            run("benda_ao", &format!("{HELP}{AO}"), &vb, &raw, (4096 / a.n).max(16).next_multiple_of(8));
            self.map("benda_rata", "let z = q.y; if (z <= 0.0) { return vec4<f32>(1.0); } let n = nor(q); var s = 0.0; var k = 0.0; for (var j = -2; j < 2; j++) { for (var i = -2; i < 2; i++) { let e = at(i32(x) + i, i32(y) + j); if (e.y > 0.0 && abs(e.y - z) < z * 0.02 && dot(nor(e), n) > 0.8) { s += e.x - select(0.0, 2.0, e.x > 1.5); k += 1.0; } } } return vec4<f32>(max(1.0 - P[0] * s / max(k, 1.0), 0.0));", &raw, None, d, &[a.amount])
        } else { self.fill(d, [1.; 4]) };
        self.dispatch("benda_gabung", "@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) { let x = i32(g.x); let y = i32(g.y); if (x >= H.s.x || y >= H.s.y) { return; } let i = y * H.s.x + x; D[i] = S[i]; D[i + H.s.x * H.s.y] = A[i]; }", Some(&vb), Some(&ao), &both, &[0.], [0; 4], (w, h));
        let o = self.alloc(d);
        run("benda", &format!("{HELP}{SHADE}"), &both, &o, if cast.is_empty() { 1024 } else { 128 });
        Some(self.download(&o)?.px)
    }
}
/// Fungsi bersama: matriks, pohon sinar, dan titik permukaan.
const HELP: &str = "
fn v3(i: i32) -> vec3<f32> { return vec3<f32>(P[i], P[i + 1], P[i + 2]); }
fn mpt(b: i32, p: vec3<f32>) -> vec3<f32> { return v3(b) * p.x + v3(b + 4) * p.y + v3(b + 8) * p.z + v3(b + 12); }
fn mvc(b: i32, p: vec3<f32>) -> vec3<f32> { return v3(b) * p.x + v3(b + 4) * p.y + v3(b + 8) * p.z; }
fn unit(v: vec3<f32>) -> vec3<f32> { let l = length(v); if (l > 1e-20) { return v / l; } return vec3<f32>(0.0); }
fn hit(root: i32, tri: i32, o: vec3<f32>, d: vec3<f32>, lo: f32) -> bool {
  let inv = 1.0 / select(d, vec3<f32>(1e-12), abs(d) < vec3<f32>(1e-12));
  var i = 0;
  for (var g = 0; g < 200000; g++) {
    if (i < 0) { return false; }
    let a = S[root + i * 2]; let b = S[root + i * 2 + 1];
    let u = (a.xyz - o) * inv; let v = (b.xyz - o) * inv; let mn = min(u, v); let mx = max(u, v);
    let s0 = max(max(mn.x, max(mn.y, mn.z)), lo); let s1 = min(min(mx.x, min(mx.y, mx.z)), 1.0);
    if (s0 > s1 * 1.00001) { i = i32(a.w); continue; }
    if (b.w >= 0.0) {
      let c = i32(b.w); let f = c / 8; let n = c - f * 8;
      for (var k = 0; k < n; k++) {
        let t = tri + (f + k) * 7; let p0 = S[t].xyz; let e1 = S[t + 1].xyz - p0; let e2 = S[t + 2].xyz - p0;
        let h = cross(d, e2); let det = dot(e1, h); if (abs(det) < 1e-12) { continue; }
        let s = o - p0; let q1 = dot(s, h) / det; let q = cross(s, e1); let q2 = dot(d, q) / det; let w = dot(e2, q) / det;
        if (q1 >= 0.0 && q2 >= 0.0 && q1 + q2 <= 1.0 && w > lo && w < 1.0) { return true; }
      }
      i = i32(a.w);
    } else { i = i + 1; }
  }
  return false;
}
struct Pt { p: vec3<f32>, b: vec3<f32>, z: f32, n: vec3<f32>, d: vec3<f32>, ok: bool }
fn point(t: i32, x: f32, y: f32) -> Pt {
  var r: Pt; r.ok = false;
  let o = v3(12); let d = mvc(0, vec3<f32>((x - P[58]) / P[57], (y - P[59]) / P[57], 1.0));
  let p0 = S[t].xyz; let e1 = S[t + 1].xyz - p0; let e2 = S[t + 2].xyz - p0; let n = cross(e1, e2); let k = dot(d, n); let nn = dot(n, n);
  if (abs(k) < 1e-12 || nn < 1e-12) { return r; }
  let q = o + d * (dot(p0 - o, n) / k) - p0;
  let b1 = sat1(dot(cross(q, e2), n) / nn); let b2 = sat1(dot(cross(e1, q), n) / nn); let f = max(b1 + b2, 1.0);
  r.b = vec3<f32>(1.0 - (b1 + b2) / f, b1 / f, b2 / f); r.p = p0 + e1 * r.b.y + e2 * r.b.z; r.z = max(mpt(16, r.p).z, 1e-3); r.n = n; r.d = d; r.ok = true;
  return r;
}
fn basis(n: vec3<f32>, k: i32) -> vec3<f32> {
  let s = select(1.0, -1.0, n.z < 0.0); let a = -1.0 / (s + n.z); let b = n.x * n.y * a;
  if (k == 0) { return vec3<f32>(1.0 + s * n.x * n.x * a, s * b, -s * n.x); } return vec3<f32>(b, s + n.y * n.y * a, -n.y);
}
";
const AO: &str = "
@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let x = i32(g.x); let y = i32(g.y) + H.e.y; if (x >= H.e.x || y >= H.e.z) { return; }
  let i = y * H.e.x + x; let v = A[i]; var id = v.x; if (id < 0.0) { id = v.y; } if (id < 0.0) { id = v.z; } if (id < 0.0) { id = v.w; }
  D[i] = vec4<f32>(0.0); if (id < 0.0) { return; }
  let root = i32(P[86]); let tri = i32(P[87]); let t = tri + i32(id) * 7; let q = point(t, f32(x) + P[60] + 0.5, f32(y) + P[61] + 0.5); if (!q.ok) { return; }
  var n = unit(S[t + 3].xyz * q.b.x + S[t + 4].xyz * q.b.y + S[t + 5].xyz * q.b.z); if (dot(n, v3(12) - q.p) < 0.0) { n = -n; }
  let k = ((x % 4 + y % 4 * 4) * 7) % 16; let u = basis(n, 0); let w = basis(n, 1); let o = q.p + n * (q.z / P[69] + 0.05); let c = i32(P[67]); var h = 0.0;
  for (var j = 0; j < c; j++) {
    let r = (f32(j) + (f32(k) + 0.5) / 16.0) / f32(c); let a = f32(k) * 0.3926991 + f32(j) * 2.399963; let l = P[68] * (0.2 + 0.8 * f32((j * 5 + k * 3) % 16) / 15.0);
    let d = (u * cos(a) + w * sin(a)) * sqrt(r) + n * sqrt(max(1.0 - r, 0.0025)); if (hit(root, tri, o, d * l, 1e-4)) { h += 1.0; }
  }
  D[i] = vec4<f32>(h / f32(c) + select(0.0, 2.0, n.z < 0.0), q.z, n.x, n.y);
}";
const SHADE: &str = "
fn lin(v: vec3<f32>) -> vec3<f32> { return select(pow((v + 0.055) / 1.055, vec3<f32>(2.4)), v / 12.92, v <= vec3<f32>(0.04045)); }
fn srgb(v: vec3<f32>) -> vec3<f32> { return select(1.055 * pow(max(v, vec3<f32>(1e-9)), vec3<f32>(1.0 / 2.4)) - 0.055, v * 12.92, v <= vec3<f32>(0.0031308)); }
fn texel(o: i32, w: i32, h: i32, x: i32, y: i32) -> vec4<f32> {
  let i = ((y % h + h) % h) * w + (x % w + w) % w; let q = S[o + i / 2]; var c = q.xy; if (i % 2 == 1) { c = q.zw; }
  let b = floor(c.x / 65536.0); let g = floor((c.x - b * 65536.0) / 256.0); return vec4<f32>(c.x - b * 65536.0 - g * 256.0, g, b, c.y) / 255.0;
}
fn tex(id: f32, uv: vec2<f32>, uva: f32, sa: f32) -> vec4<f32> {
  let b = i32(P[85]) + i32(id) * 43; let n = i32(P[b]);
  let k = max(sqrt(uva * P[b + 1] * P[b + 2] / sa), 1.0); let l = b + 1 + min(i32(floor(log2(k) + 0.5)), n - 1) * 3; let w = i32(P[l]); let h = i32(P[l + 1]); let o = i32(P[l + 2]);
  let x = (uv.x - floor(uv.x)) * f32(w) - 0.5; let y = (uv.y - floor(uv.y)) * f32(h) - 0.5; let fx = floor(x); let fy = floor(y); let i = i32(fx); let j = i32(fy);
  return mix(mix(texel(o, w, h, i, j), texel(o, w, h, i + 1, j), x - fx), mix(texel(o, w, h, i, j + 1), texel(o, w, h, i + 1, j + 1), x - fx), y - fy);
}
fn envp(l: i32, u: f32, v: f32) -> vec3<f32> {
  let t = i32(P[72]) + l * 3; let w = i32(P[t]); let h = i32(P[t + 1]); let o = i32(P[t + 2]);
  let x = u * f32(w) - 0.5; let y = clamp(v * f32(h) - 0.5, 0.0, f32(h) - 1.0); let fx = floor(x); let fy = floor(y);
  let a = (i32(fx) + w) % w; let b = (i32(fx) + 1 + w) % w; let c = i32(fy); let d = min(c + 1, h - 1);
  return mix(mix(v3(o + (c * w + a) * 3), v3(o + (c * w + b) * 3), x - fx), mix(v3(o + (d * w + a) * 3), v3(o + (d * w + b) * 3), x - fx), y - fy);
}
fn lamp(d: vec3<f32>, c: vec3<f32>, s: f32, k: f32, r: f32) -> f32 { let w = 0.06 + r * 0.8; return k * sm(s - w, s + w, dot(d, normalize(c))) / (1.0 + r * 2.2); }
fn around(d: vec3<f32>, r: f32) -> vec3<f32> {
  if (P[66] < 0.5) { return vec3<f32>(0.16 + 0.34 * sm(-0.6, 0.9, -d.y) + lamp(d, vec3<f32>(-0.55, -0.75, -0.5), 0.86, 1.9, r) + lamp(d, vec3<f32>(0.9, -0.25, -0.25), 0.9, 1.1, r)); }
  let q = at2(d.x, -d.z) / TAU + 0.5 + P[74]; let u = q - floor(q); let v = asin(clamp(d.y, -1.0, 1.0)) / PI + 0.5; let m = P[73] - 1.0;
  let l = min(sqrt(max(r, P[76])) * m, m); let i = i32(l); return mix(envp(i, u, v), envp(min(i + 1, i32(m)), u, v), l - f32(i)) * P[75];
}
fn dark(p: vec3<f32>, n: vec3<f32>, l: i32) -> f32 {
  var vis = 1.0; let nc = i32(P[78]); if (P[l + 14] <= 0.0) { return 1.0; }
  var to = v3(l + 4) - p; if (P[l] > 2.5) { to = -v3(l + 7) * 1e5; }
  for (var c = 0; c < nc; c++) {
    let b = i32(P[79]) + c * 20; let d = mvc(b, to); let nl = unit(mvc(b, n)); let o = mpt(b, p) + nl * select(-0.6, 0.6, dot(nl, d) >= 0.0);
    let root = i32(P[b + 18]); let tri = i32(P[b + 19]); var a = 0.0; let soft = P[l + 15];
    if (soft <= 0.0) { if (hit(root, tri, o, d, 1e-5)) { a = 1.0; } } else {
      let e = unit(d); let u = basis(e, 0); let w = basis(e, 1); let r = soft * P[b + 16]; let rot = uhash(bitcast<u32>(p.x * 13.0) ^ (bitcast<u32>(p.y * 17.0) * 31u) ^ (bitcast<u32>(p.z * 11.0) * 977u)) * TAU; var s = 0.0; var done = false;
      for (var j = 15; j >= 0; j--) {
        if (j == 11 && (s == 0.0 || s == 4.0)) { a = s / 4.0; done = true; break; }
        let q = sqrt((f32(j) + 0.5) / 16.0) * r; let t = f32(j) * 2.399963 + rot; if (hit(root, tri, o, d + u * (q * cos(t)) + w * (q * sin(t)), 1e-5)) { s += 1.0; }
      }
      if (!done) { a = s / 16.0; }
    }
    vis *= 1.0 - a * P[b + 17] * P[l + 14];
  }
  return vis;
}
fn color(id: f32, x: f32, y: f32, ao: f32) -> vec4<f32> {
  let t = i32(P[87]) + i32(id) * 7; let q = point(t, x, y); if (!q.ok) { return vec4<f32>(0.0); }
  let m = i32(P[70]) + i32(S[t + 6].x) * 16; let w = mpt(32, q.p); let v = unit(v3(62) - w);
  let u0 = vec2<f32>(S[t].w, S[t + 1].w); let u1 = vec2<f32>(S[t + 2].w, S[t + 3].w); let u2 = vec2<f32>(S[t + 4].w, S[t + 5].w);
  let d1 = u1 - u0; let d2 = u2 - u0; let det = d1.x * d2.y - d2.x * d1.y; let k = P[57] / q.z;
  let sa = max(length(q.n) * k * k * P[77] * max(abs(dot(normalize(q.n), unit(q.d))), 0.15), 1e-6); let uv = u0 * q.b.x + u1 * q.b.y + u2 * q.b.z; let uva = abs(det);
  var base = v3(m); var metal = P[m + 4]; var rough = P[m + 5]; var emit = v3(m + 6); var oc = 1.0;
  if (P[m + 11] >= 0.0) { base *= lin(tex(P[m + 11], uv, uva, sa).xyz); }
  if (P[m + 12] >= 0.0) { let c = tex(P[m + 12], uv, uva, sa); metal *= c.z; rough *= c.y; }
  let n0 = S[t + 3].xyz; let n1 = S[t + 4].xyz; let n2 = S[t + 5].xyz; var n = unit(n0 * q.b.x + n1 * q.b.y + n2 * q.b.z);
  if (P[m + 13] >= 0.0 && abs(det) > 1e-12) {
    let c = tex(P[m + 13], uv, uva, sa).xyz * 2.0 - 1.0; let e1 = S[t + 1].xyz - S[t].xyz; let e2 = S[t + 2].xyz - S[t].xyz;
    var g = unit((e1 * d2.y - e2 * d1.y) / det); g = unit(g - n * dot(n, g)); var b = unit((e2 * d1.x - e1 * d2.x) / det); b = unit(b - n * dot(n, b) - g * dot(g, b));
    n = unit(g * (c.x * P[m + 9]) - b * (c.y * P[m + 9]) + n * c.z);
  }
  n = unit(v3(48) * n.x + v3(51) * n.y + v3(54) * n.z); let s = n0 + n1 + n2; if (dot(v3(48) * s.x + v3(51) * s.y + v3(54) * s.z, v) < 0.0) { n = -n; }
  if (P[m + 15] >= 0.0) { emit *= lin(tex(P[m + 15], uv, uva, sa).xyz); }
  if (P[m + 14] >= 0.0) { oc = tex(P[m + 14], uv, uva, sa).x; }
  rough = clamp(rough, 0.04, 1.0); var o = base + emit;
  if (P[m + 10] < 0.5) {
    let f0 = mix(vec3<f32>(0.04), base, metal); let nv = max(dot(n, v), 1e-3); let r = unit(n * 2.0 * dot(n, v) - v); let p5 = 1.0 - nv; let g5 = p5 * p5 * p5 * p5 * p5;
    let fr = f0 + (max(vec3<f32>(1.0 - rough), f0) - f0) * g5;
    let ind = (base * (1.0 - metal) * around(n, 1.0) * 1.15 + fr * around(r, rough) * (1.0 - rough * 0.25)) * oc * ao;
    let nl = i32(P[65]); o = emit; if (nl == 0) { o += ind; } else {
      var amb = vec3<f32>(select(0.12, 1.0, P[66] > 0.5)); let a2 = max(rough * rough * rough * rough, 1e-5); let kk = (rough + 1.0) * (rough + 1.0) / 8.0;
      for (var i = 0; i < nl; i++) {
        let b = i32(P[71]) + i * 16; let ty = i32(P[b]); let col = v3(b + 1); if (ty == 0) { amb += col; continue; }
        var to = v3(b + 4) - w; if (ty == 3) { to = -v3(b + 7); } let ds = length(to); let u = unit(to); var a = 1.0;
        if (ty == 2) { a = sm(P[b + 11], P[b + 10], dot(-u, v3(b + 7))); }
        if (P[b + 12] > 0.0 && ty != 3) { let f = max(1.0 - ds / P[b + 12], 0.0); a *= f * f; }
        let l = dot(n, u); if (a <= 0.0 || l <= 0.0) { continue; }
        let h = unit(u + v); let nh = max(dot(n, h), 0.0); let vh = max(dot(v, h), 0.0); let dd = nh * nh * (a2 - 1.0) + 1.0; let ds2 = a2 / (PI * dd * dd);
        let gg = 1.0 / ((nv * (1.0 - kk) + kk) * (l * (1.0 - kk) + kk) * 4.0); let q5 = 1.0 - vh; let f = f0 + (1.0 - f0) * (q5 * q5 * q5 * q5 * q5);
        o += (base * (1.0 - metal) * (1.0 - f) + f * min(ds2 * gg * PI, 40.0)) * l * col * a * dark(w, n, b);
      }
      o += ind * amb;
    }
  }
  return vec4<f32>(srgb(clamp(o, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}
@compute @workgroup_size(8, 8) fn main(@builtin(global_invocation_id) g: vec3<u32>) {
  let x = i32(g.x); let y = i32(g.y) + H.e.y; if (x >= H.e.x || y >= H.e.z) { return; }
  let i = y * H.e.x + x; let v = A[i]; let ao = A[i + H.a.x * H.a.y / 2].x; let fx = f32(x) + P[60] + 0.5; let fy = f32(y) + P[61] + 0.5;
  var o = vec4<f32>(0.0); var c = vec4<f32>(0.0); var last = -1.0;
  for (var j = 0; j < 4; j++) { let id = select(select(v.x, v.y, j == 1), select(v.z, v.w, j == 3), j > 1); if (id < 0.0) { continue; } if (id != last) { c = color(id, fx, fy, ao); last = id; } o += c * 0.25; }
  D[i] = o;
}";
