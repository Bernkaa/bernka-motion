struct Head { d: vec4<i32>, s: vec4<i32>, a: vec4<i32>, e: vec4<i32> }
@group(0) @binding(0) var<storage, read> S: array<vec4<f32>>;
@group(0) @binding(1) var<storage, read> A: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> D: array<DTYPE>;
@group(0) @binding(3) var<storage, read> P: array<f32>;
@group(0) @binding(4) var<uniform> H: Head;
const PI = 3.14159265358979;
const TAU = 6.28318530717959;

fn at(x: i32, y: i32) -> vec4<f32> {
  if (x < 0 || y < 0 || x >= H.s.x || y >= H.s.y) { return vec4<f32>(0.0); }
  return S[y * H.s.x + x];
}
fn cl(x: i32, y: i32) -> vec4<f32> { return S[clamp(y, 0, H.s.y - 1) * H.s.x + clamp(x, 0, H.s.x - 1)]; }
fn smp(x0: f32, y0: f32) -> vec4<f32> {
  let x = x0 - 0.5; let y = y0 - 0.5;
  if (!(x > -1.0 && y > -1.0 && x < f32(H.s.x) && y < f32(H.s.y))) { return vec4<f32>(0.0); }
  let f = floor(vec2<f32>(x, y)); let i = vec2<i32>(f);
  let u = x - f.x; let v = y - f.y;
  return mix(mix(at(i.x, i.y), at(i.x + 1, i.y), u), mix(at(i.x, i.y + 1), at(i.x + 1, i.y + 1), u), v);
}
fn smpc(x: f32, y: f32) -> vec4<f32> { return smp(clamp(x, 0.5, max(f32(H.s.x) - 0.5, 0.5)), clamp(y, 0.5, max(f32(H.s.y) - 0.5, 0.5))); }
fn aat(x: i32, y: i32) -> vec4<f32> {
  if (x < 0 || y < 0 || x >= H.a.x || y >= H.a.y) { return vec4<f32>(0.0); }
  return A[y * H.a.x + x];
}
fn asmp(x0: f32, y0: f32) -> vec4<f32> {
  let x = x0 - 0.5; let y = y0 - 0.5;
  if (!(x > -1.0 && y > -1.0 && x < f32(H.a.x) && y < f32(H.a.y))) { return vec4<f32>(0.0); }
  let f = floor(vec2<f32>(x, y)); let i = vec2<i32>(f);
  return mix(mix(aat(i.x, i.y), aat(i.x + 1, i.y), x - f.x), mix(aat(i.x, i.y + 1), aat(i.x + 1, i.y + 1), x - f.x), y - f.y);
}
fn asmpc(x: f32, y: f32) -> vec4<f32> { return asmp(clamp(x, 0.5, max(f32(H.a.x) - 0.5, 0.5)), clamp(y, 0.5, max(f32(H.a.y) - 0.5, 0.5))); }
fn acl(x: i32, y: i32) -> vec4<f32> { return A[clamp(y, 0, H.a.y - 1) * H.a.x + clamp(x, 0, H.a.x - 1)]; }
// Pembulatan setengah menjauhi nol, seperti f32::round di Rust.
fn bulat(v: f32) -> i32 { return i32(sign(v) * floor(abs(v) + 0.5)); }
fn roda(h: f32) -> vec3<f32> { let v = (vec3<f32>(h) + vec3<f32>(0.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0; let m = v - 6.0 * floor(v / 6.0); return clamp(abs(m - 3.0) - 1.0, vec3<f32>(0.0), vec3<f32>(1.0)); }
fn luma(p: vec4<f32>) -> f32 { return dot(p.xyz, vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn nada(q: vec4<f32>) -> f32 { if (q.w > 1e-3) { return luma(q) / q.w; } return 1.0; }
fn lum3(p: vec3<f32>) -> f32 { return dot(p, vec3<f32>(0.2126, 0.7152, 0.0722)); }
fn premul(c: vec4<f32>, a: f32) -> vec4<f32> { let k = c.w * a; return vec4<f32>(c.xyz * k, k); }
fn unmul(p: vec4<f32>) -> vec4<f32> { if (p.w > 1e-5) { return vec4<f32>(p.xyz / p.w, p.w); } return vec4<f32>(0.0); }
fn over(s: vec4<f32>, d: vec4<f32>) -> vec4<f32> { return s + d * (1.0 - s.w); }
fn sm(a: f32, b: f32, x: f32) -> f32 {
  if (abs(b - a) < 1e-9) { return select(1.0, 0.0, x < a); }
  let t = clamp((x - a) / (b - a), 0.0, 1.0); return t * t * (3.0 - 2.0 * t);
}
// Tambahkan cahaya tanpa melewati putih; sama dengan `fx3::light`.
fn tambah(q: vec4<f32>, l: vec3<f32>) -> vec4<f32> {
  let a = max(q.xyz, vec3<f32>(0.0)); let b = max(l, vec3<f32>(0.0)); let r = select(a, a + b - a * min(b, vec3<f32>(1.0)), a < vec3<f32>(1.0));
  return vec4<f32>(r, max(q.w, min(max(r.x, max(r.y, r.z)), 1.0)));
}
// Normal yang disimpan ringkas oleh kernel ambient occlusion.
fn nor(q: vec4<f32>) -> vec3<f32> { return vec3<f32>(q.z, q.w, sqrt(max(1.0 - q.z * q.z - q.w * q.w, 0.0)) * select(1.0, -1.0, q.x > 1.5)); }
fn sat1(x: f32) -> f32 { return clamp(x, 0.0, 1.0); }
fn emod(x: f32, n: f32) -> f32 { return x - n * floor(x / n); }
fn rot2(x: f32, y: f32, a: f32) -> vec2<f32> { let s = sin(a); let c = cos(a); return vec2<f32>(x * c - y * s, x * s + y * c); }
fn hyp(x: f32, y: f32) -> f32 { return sqrt(x * x + y * y); }
// atan2 WGSL tidak tentu di (0,0).
fn at2(y: f32, x: f32) -> f32 { if (x == 0.0 && y == 0.0) { return 0.0; } return atan2(y, x); }
fn pc(i: i32) -> vec4<f32> { return vec4<f32>(P[i], P[i + 1], P[i + 2], P[i + 3]); }
fn uhash(n: u32) -> f32 {
  var x = n; x = (x ^ (x >> 16u)) * 0x45d9f3bu; x = (x ^ (x >> 16u)) * 0x45d9f3bu; x = x ^ (x >> 16u);
  return f32(x & 0xffffffu) / 16777216.0;
}
fn lat(x: i32, y: i32, z: i32, seed: u32) -> f32 {
  var h = (bitcast<u32>(x) * 0x8da6b343u) ^ (bitcast<u32>(y) * 0xd8163841u) ^ (bitcast<u32>(z) * 0xcb1ab31fu) ^ (seed * 0x9E3779B9u);
  h = (h ^ (h >> 13u)) * 0x5bd1e995u; h = (h ^ (h >> 15u)) * 0x27d4eb2du;
  return f32((h ^ (h >> 14u)) & 0xffffffu) / 8388607.5 - 1.0;
}
fn noise3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
  let f = floor(vec3<f32>(x, y, z)); let i = vec3<i32>(f); let t = vec3<f32>(x, y, z) - f;
  let u = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
  let a = mix(mix(lat(i.x, i.y, i.z, seed), lat(i.x + 1, i.y, i.z, seed), u.x), mix(lat(i.x, i.y + 1, i.z, seed), lat(i.x + 1, i.y + 1, i.z, seed), u.x), u.y);
  if (u.z == 0.0) { return a; }
  let b = mix(mix(lat(i.x, i.y, i.z + 1, seed), lat(i.x + 1, i.y, i.z + 1, seed), u.x), mix(lat(i.x, i.y + 1, i.z + 1, seed), lat(i.x + 1, i.y + 1, i.z + 1, seed), u.x), u.y);
  return mix(a, b, u.z);
}
fn fbm(x: f32, y: f32, z: f32, oct: f32, sub: f32, seed: u32, ty: i32) -> f32 {
  var s = 0.0; var a = 1.0; var f = 1.0; var w = 0.0;
  let n = clamp(oct, 1.0, 12.0); let m = i32(ceil(n));
  for (var i = 0; i < m; i++) {
    let k = min(n - f32(i), 1.0) * a;
    let v = noise3(x * f, y * f, z + f32(i) * 5.3, seed + u32(i) * 1013u);
    var r = v;
    if (ty == 1) { r = abs(v) * 2.0 - 0.6; } else if (ty == 2) { r = 1.0 - abs(v) * 2.2; }
    s += k * r; w += k; a *= sub; f *= 2.03;
  }
  return s / w;
}
// Derau bertumpuk versi fx3.rs.
fn fbm7(x: f32, y: f32, z: f32, n: i32, seed: u32) -> f32 {
  var s = 0.0; var a = 1.0; var f = 1.0; var w = 0.0;
  for (var i = 0; i < n; i++) { s += noise3(x * f, y * f, z + f32(i) * 7.3, seed + u32(i)) * a; w += a; a *= 0.5; f *= 2.03; }
  return s / w;
}
fn hsl_of(c: vec3<f32>) -> vec3<f32> {
  let mx = max(c.x, max(c.y, c.z)); let mn = min(c.x, min(c.y, c.z)); let l = (mx + mn) / 2.0; let d = mx - mn;
  if (d < 1e-9) { return vec3<f32>(0.0, 0.0, l); }
  let s = select(d / (mx + mn), d / (2.0 - mx - mn), l > 0.5);
  var h = 0.0;
  if (mx == c.x) { h = (c.y - c.z) / d; if (c.y < c.z) { h += 6.0; } } else if (mx == c.y) { h = (c.z - c.x) / d + 2.0; } else { h = (c.x - c.y) / d + 4.0; }
  return vec3<f32>(h / 6.0, s, l);
}
fn huec(p: f32, q: f32, t0: f32) -> f32 {
  let t = t0 - floor(t0);
  if (t < 1.0 / 6.0) { return p + (q - p) * 6.0 * t; }
  if (t < 0.5) { return q; }
  if (t < 2.0 / 3.0) { return p + (q - p) * (2.0 / 3.0 - t) * 6.0; }
  return p;
}
fn hsl_to(h: vec3<f32>) -> vec3<f32> {
  if (h.y <= 0.0) { return vec3<f32>(h.z); }
  let q = select(h.z + h.y - h.z * h.y, h.z * (1.0 + h.y), h.z < 0.5); let p = 2.0 * h.z - q;
  return vec3<f32>(huec(p, q, h.x + 1.0 / 3.0), huec(p, q, h.x), huec(p, q, h.x - 1.0 / 3.0));
}
fn blum(c: vec3<f32>) -> f32 { return dot(c, vec3<f32>(0.3, 0.59, 0.11)); }
fn set_lum(c0: vec3<f32>, l0: f32) -> vec3<f32> {
  let c = c0 + (l0 - blum(c0)); let l = blum(c); let n = min(c.x, min(c.y, c.z)); let x = max(c.x, max(c.y, c.z));
  if (n < 0.0) { return l + (c - l) * l / max(l - n, 1e-6); }
  if (x > 1.0) { return l + (c - l) * (1.0 - l) / max(x - l, 1e-6); }
  return c;
}
fn csat(c: vec3<f32>) -> f32 { return max(c.x, max(c.y, c.z)) - min(c.x, min(c.y, c.z)); }
fn set_sat(c: vec3<f32>, s: f32) -> vec3<f32> { let d = csat(c); if (d < 1e-6) { return vec3<f32>(0.0); } return (c - min(c.x, min(c.y, c.z))) * s / d; }
fn burn(b: f32, s: f32) -> f32 { if (b >= 1.0) { return 1.0; } if (s <= 0.0) { return 0.0; } return 1.0 - min((1.0 - b) / s, 1.0); }
fn dodge(b: f32, s: f32) -> f32 { if (b <= 0.0) { return 0.0; } if (s >= 1.0) { return 1.0; } return min(b / (1.0 - s), 1.0); }
fn hard(b: f32, s: f32) -> f32 { if (s <= 0.5) { return 2.0 * b * s; } return 1.0 - 2.0 * (1.0 - b) * (1.0 - s); }
fn sep(m: i32, b: f32, s: f32) -> f32 {
  switch (m) {
    case 2: { return min(b, s); }
    case 3: { return b * s; }
    case 4: { return burn(b, s); }
    case 5: { return max(b + s - 1.0, 0.0); }
    case 7: { return min(b + s, 1.0); }
    case 8: { return max(b, s); }
    case 9: { return b + s - b * s; }
    case 10: { return dodge(b, s); }
    case 12: { return hard(s, b); }
    case 13: {
      if (s <= 0.5) { return b - (1.0 - 2.0 * s) * b * (1.0 - b); }
      var d = sqrt(b); if (b <= 0.25) { d = ((16.0 * b - 12.0) * b + 4.0) * b; }
      return b + (2.0 * s - 1.0) * (d - b);
    }
    case 14: { return hard(b, s); }
    case 15: { return sat1(b + 2.0 * s - 1.0); }
    case 16: { if (s <= 0.5) { return burn(b, 2.0 * s); } return dodge(b, 2.0 * s - 1.0); }
    case 17: { if (s <= 0.5) { return min(b, 2.0 * s); } return max(b, 2.0 * s - 1.0); }
    case 18: { return select(0.0, 1.0, b + s >= 1.0); }
    case 19: { return abs(b - s); }
    case 20: { return b + s - 2.0 * b * s; }
    case 21: { return max(b - s, 0.0); }
    case 22: { if (s <= 0.0) { return 1.0; } return min(b / s, 1.0); }
    default: { return s; }
  }
}
fn blend(m: i32, d: vec4<f32>, s: vec4<f32>, r: f32) -> vec4<f32> {
  switch (m) {
    case 0: { return over(s, d); }
    case 1: { if (s.w > r) { return vec4<f32>(s.xyz / s.w, 1.0); } return d; }
    case 27: { return d * s.w; }
    case 28: { return d * min(luma(s), 1.0); }
    case 29: { return d * (1.0 - s.w); }
    case 30: { return d * (1.0 - min(luma(s), 1.0)); }
    default: {}
  }
  if (s.w <= 0.0) { return d; }
  if (d.w <= 0.0) { return s; }
  let cb = clamp(d.xyz / d.w, vec3<f32>(0.0), vec3<f32>(1.0)); let cs = clamp(s.xyz / s.w, vec3<f32>(0.0), vec3<f32>(1.0));
  var c: vec3<f32>;
  switch (m) {
    case 23: { c = set_lum(set_sat(cs, csat(cb)), blum(cb)); }
    case 24: { c = set_lum(set_sat(cb, csat(cs)), blum(cb)); }
    case 25: { c = set_lum(cs, blum(cb)); }
    case 26: { c = set_lum(cb, blum(cs)); }
    case 6: { c = select(cb, cs, blum(cs) < blum(cb)); }
    case 11: { c = select(cb, cs, blum(cs) > blum(cb)); }
    default: { c = vec3<f32>(sep(m, cb.x, cs.x), sep(m, cb.y, cs.y), sep(m, cb.z, cs.z)); }
  }
  let a = s.w; let b = d.w;
  return vec4<f32>(s.xyz * (1.0 - b) + d.xyz * (1.0 - a) + a * b * c, a + b - a * b);
}
// Alat look, mengikuti fx5.rs.
fn stops(c: vec3<f32>, k: f32) -> vec3<f32> { return pow(pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2)) * k, vec3<f32>(1.0 / 2.2)); }
fn sat3(c: vec3<f32>, k: f32) -> vec3<f32> { let l = lum3(c); return max(l + (c - l) * k, vec3<f32>(0.0)); }
fn wrap1(v: f32) -> f32 { return v - floor(v); }
fn hdist(h: f32, c: f32) -> f32 { return abs(wrap1(h - c + 0.5) - 0.5); }
fn hsvof(c: vec3<f32>) -> vec3<f32> {
  let a = min(c.x, min(c.y, c.z)); let z = max(c.x, max(c.y, c.z)); let d = z - a;
  if (d < 1e-6) { return vec3<f32>(0.0, 0.0, z); }
  var h = 0.0;
  if (z == c.x) { h = (c.y - c.z) / d; if (h < 0.0) { h += 6.0; } } else if (z == c.y) { h = (c.z - c.x) / d + 2.0; } else { h = (c.x - c.y) / d + 4.0; }
  return vec3<f32>(h / 6.0, d / max(z, 1e-6), z);
}
fn lengkung(v: vec3<f32>) -> vec3<f32> { let q = clamp(v, vec3<f32>(0.0), vec3<f32>(1.0)); return q * q * (3.0 - 2.0 * q); }
fn hslpas(h: vec3<f32>) -> vec3<f32> { return hsl_to(vec3<f32>(h.x, sat1(h.y), sat1(h.z))); }
