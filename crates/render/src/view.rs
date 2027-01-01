//! Manajemen warna: penggabungan linear, rentang di atas putih, dan view transform untuk layar dan berkas.
//! Buffer selalu menyimpan nilai berkode sRGB (boleh melebihi 1) dengan alfa premultiplied.
use crate::buf::{over, unmul, Buf, Px};
use crate::{blend, fx8, ocio};
use bm_core::{Blend, ColorSettings};
use glam::Vec3;
use std::sync::{Arc, LazyLock};

const N: usize = 4096;
static LIN: LazyLock<Vec<f32>> = LazyLock::new(|| (0..=N).map(|i| lin_exact(i as f32 / N as f32)).collect());
fn lin_exact(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
/// Kode sRGB ke cahaya linear, dilanjutkan di atas 1 dan dicerminkan di bawah 0.
#[inline]
pub fn lin(v: f32) -> f32 {
    if v < 0. { return -lin(-v) }
    if v >= 1. { return lin_exact(v) }
    let q = v * N as f32;
    let i = q as usize;
    LIN[i] + (LIN[i + 1] - LIN[i]) * (q - i as f32)
}
#[inline]
pub fn enc(v: f32) -> f32 {
    if v < 0. { -enc(-v) } else if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }
}
fn dec(p: Px) -> Px {
    let u = unmul(p);
    [lin(u[0]) * p[3], lin(u[1]) * p[3], lin(u[2]) * p[3], p[3]]
}
fn cod(p: Px) -> Px {
    let u = unmul(p);
    [enc(u[0]) * p[3], enc(u[1]) * p[3], enc(u[2]) * p[3], p[3]]
}
/// Menumpuk `s` di atas `d` menurut pengaturan warna proyek.
#[inline]
pub fn lay(k: &ColorSettings, m: Blend, d: Px, s: Px, r: f32) -> Px {
    if !k.linear && !k.hdr { return if m == Blend::Normal { over(s, d) } else { blend::blend(m, d, s, r) } }
    // Cahaya tanpa alfa (flare, glow) tidak bisa dibagi alfanya; dijumlahkan apa adanya.
    if s[3] <= 0. || d[3] <= 0. || m == Blend::Normal && s[3] >= 1. { return if m == Blend::Normal { over(s, d) } else { blend::blend(m, d, s, r) } }
    let (a, b) = if k.linear { (dec(d), dec(s)) } else { (d, s) };
    let o = match m {
        Blend::Normal => over(b, a),
        Blend::Add if k.hdr => [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3] - a[3] * b[3]],
        _ => blend::blend(m, a, b, r),
    };
    if k.linear { cod(o) } else { o }
}
fn show(k: &ColorSettings, gain: f32, p: Px) -> Px {
    if p[3] <= 0. { return p }
    let u = unmul(p);
    let v = Vec3::new(lin(u[0]), lin(u[1]), lin(u[2])) * gain;
    let v = match k.view {
        1 => fx8::filmic(v * 1.8),
        // Di bawah lutut tidak berubah; di atasnya melengkung halus menuju putih.
        2 => Vec3::from(v.to_array().map(|x| { let k = 0.6; if x < k { x } else { k + (1. - k) * (1. - (-(x - k) / (1. - k)).exp()) } })),
        _ => v,
    };
    [enc(v.x) * p[3], enc(v.y) * p[3], enc(v.z) * p[3], p[3]]
}
/// Terapkan tampilan proyek pada frame jadi. Komposisi di dalam komposisi tidak melewati ini.
pub fn apply(k: &ColorSettings, b: &mut Buf) {
    if k.has_view() {
        let g = 2f32.powf(k.exposure as f32);
        // Tampilan resmi memberi kode layar langsung.
        let p = match k.view { 3 => Some(Arc::new(ocio::aces_view(false).clone())), 4 => Some(Arc::new(ocio::aces_view(true).clone())), 5 => ocio::Config::open(&k.ocio).and_then(|c| c.view(&k.ocio_display, &k.ocio_view)).ok(), _ => None };
        if let Some(q) = p {
            return b.map(|_, _, p| {
                if p[3] <= 0. { return p }
                let u = unmul(p);
                let o = q.run([lin(u[0]) * g, lin(u[1]) * g, lin(u[2]) * g]);
                [o[0] * p[3], o[1] * p[3], o[2] * p[3], p[3]]
            });
        }
        b.map(|_, _, p| show(k, g, p));
    }
}
