//! Noise deterministik: hasil sama di semua mesin dan thread.
pub fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}
/// Acak 0..1.
pub fn rnd(seed: u64, n: u64) -> f64 {
    (hash(seed ^ hash(n)) >> 11) as f64 / (1u64 << 53) as f64
}
fn lat(x: i32, y: i32, z: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ (z as u32).wrapping_mul(0xcb1a_b31f) ^ seed.wrapping_mul(0x9E37_79B9);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1_e995);
    h = (h ^ (h >> 15)).wrapping_mul(0x27d4_eb2d);
    ((h ^ (h >> 14)) & 0xff_ffff) as f32 / 8_388_607.5 - 1.
}
/// Value noise 3D halus, kira-kira -1..1.
pub fn noise3(x: f32, y: f32, z: f32, seed: u32) -> f32 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let s = |t: f32| t * t * t * (t * (t * 6. - 15.) + 10.);
    let (u, v, w) = (s(x - fx), s(y - fy), s(z - fz));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let p = |dz: i32| {
        l(
            l(lat(ix, iy, iz + dz, seed), lat(ix + 1, iy, iz + dz, seed), u),
            l(lat(ix, iy + 1, iz + dz, seed), lat(ix + 1, iy + 1, iz + dz, seed), u),
            v,
        )
    };
    if w == 0. { p(0) } else { l(p(0), p(1), w) }
}
/// Seperti `noise3` dengan pilihan kehalusan: 0 kotak, 1 lurus, 2 lembut, 3 paling halus.
pub fn noise3k(x: f32, y: f32, z: f32, seed: u32, kind: usize) -> f32 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let s = |t: f32| t * t * t * (t * (t * 6. - 15.) + 10.);
    let g = |t: f32| match kind { 0 => 0., 1 => t, 2 => t * t * (3. - 2. * t), _ => s(t) };
    let (u, v, w) = (g(x - fx), g(y - fy), s(z - fz));
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let p = |dz: i32| {
        l(
            l(lat(ix, iy, iz + dz, seed), lat(ix + 1, iy, iz + dz, seed), u),
            l(lat(ix, iy + 1, iz + dz, seed), lat(ix + 1, iy + 1, iz + dz, seed), u),
            v,
        )
    };
    if w == 0. { p(0) } else { l(p(0), p(1), w) }
}
pub fn noise1(t: f64, seed: u64) -> f64 {
    let f = t.floor();
    let i = f as i64;
    let g = |k: i64| rnd(seed, k as u64) * 2. - 1.;
    // Interpolasi Catmull-Rom supaya kecepatan wiggle kontinu.
    let (a, b, c, d) = (g(i - 1), g(i), g(i + 1), g(i + 2));
    let x = t - f;
    b + 0.5 * x * (c - a + x * (2. * a - 5. * b + 4. * c - d + x * (3. * (b - c) + d - a)))
}
