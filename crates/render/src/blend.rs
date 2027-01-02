use crate::buf::{luma, mul, Px};
use bm_core::Blend;

fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}
pub(crate) fn set_lum(c: [f32; 3], l: f32) -> [f32; 3] {
    let d = l - lum(c);
    let c = c.map(|v| v + d);
    let (l, n, x) = (lum(c), c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    if n < 0. {
        return c.map(|v| l + (v - l) * l / (l - n).max(1e-6));
    }
    if x > 1. {
        return c.map(|v| l + (v - l) * (1. - l) / (x - l).max(1e-6));
    }
    c
}
fn sat(c: [f32; 3]) -> f32 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}
fn set_sat(c: [f32; 3], s: f32) -> [f32; 3] {
    let (n, x) = (c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    if x - n < 1e-6 { [0.; 3] } else { c.map(|v| (v - n) * s / (x - n)) }
}
/// B(dasar, sumber) pada warna non-premultiplied.
fn sep(m: Blend, b: f32, s: f32) -> f32 {
    use Blend::*;
    match m {
        Darken => b.min(s),
        Multiply => b * s,
        ColorBurn => if b >= 1. { 1. } else if s <= 0. { 0. } else { 1. - ((1. - b) / s).min(1.) },
        LinearBurn => (b + s - 1.).max(0.),
        Add => (b + s).min(1.),
        Lighten => b.max(s),
        Screen => b + s - b * s,
        ColorDodge => if b <= 0. { 0. } else if s >= 1. { 1. } else { (b / (1. - s)).min(1.) },
        Overlay => sep(HardLight, s, b),
        HardLight => if s <= 0.5 { 2. * b * s } else { 1. - 2. * (1. - b) * (1. - s) },
        SoftLight => if s <= 0.5 { b - (1. - 2. * s) * b * (1. - b) } else { let d = if b <= 0.25 { ((16. * b - 12.) * b + 4.) * b } else { b.sqrt() }; b + (2. * s - 1.) * (d - b) },
        LinearLight => (b + 2. * s - 1.).clamp(0., 1.),
        VividLight => if s <= 0.5 { sep(ColorBurn, b, 2. * s) } else { sep(ColorDodge, b, 2. * s - 1.) },
        PinLight => if s <= 0.5 { b.min(2. * s) } else { b.max(2. * s - 1.) },
        HardMix => if b + s >= 1. { 1. } else { 0. },
        Difference => (b - s).abs(),
        Exclusion => b + s - 2. * b * s,
        Subtract => (b - s).max(0.),
        Divide => if s <= 0. { 1. } else { (b / s).min(1.) },
        _ => s,
    }
}
/// Gabungkan sumber `s` di atas dasar `d`; keduanya premultiplied. `r` = acak 0..1 untuk Dissolve.
#[inline]
pub fn blend(m: Blend, d: Px, s: Px, r: f32) -> Px {
    use Blend::*;
    match m {
        Normal => return crate::buf::over(s, d),
        Dissolve => return if s[3] > r { let k = 1. / s[3]; [s[0] * k, s[1] * k, s[2] * k, 1.] } else { d },
        StencilAlpha => return mul(d, s[3]),
        SilhouetteAlpha => return mul(d, 1. - s[3]),
        StencilLuma => return mul(d, luma(s).min(1.)),
        SilhouetteLuma => return mul(d, 1. - luma(s).min(1.)),
        _ => {}
    }
    if s[3] <= 0. {
        return d;
    }
    if d[3] <= 0. {
        return s;
    }
    let cb: [f32; 3] = std::array::from_fn(|i| (d[i] / d[3]).clamp(0., 1.));
    let cs: [f32; 3] = std::array::from_fn(|i| (s[i] / s[3]).clamp(0., 1.));
    let c = match m {
        Hue => set_lum(set_sat(cs, sat(cb)), lum(cb)),
        Saturation => set_lum(set_sat(cb, sat(cs)), lum(cb)),
        Color => set_lum(cs, lum(cb)),
        Luminosity => set_lum(cb, lum(cs)),
        DarkerColor => if lum(cs) < lum(cb) { cs } else { cb },
        LighterColor => if lum(cs) > lum(cb) { cs } else { cb },
        _ => std::array::from_fn(|i| sep(m, cb[i], cs[i])),
    };
    let (a, b) = (s[3], d[3]);
    let f = |i: usize| s[i] * (1. - b) + d[i] * (1. - a) + a * b * c[i];
    [f(0), f(1), f(2), a + b - a * b]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_modes_stay_in_range() {
        for (m, n) in Blend::ALL {
            for i in 0..625 {
                let v = |k: u32| (i / 5u32.pow(k) % 5) as f32 / 4.;
                for (sa, da) in [(1., 1.), (0.5, 1.), (0.3, 0.7), (0., 1.), (1., 0.)] {
                    let s = [v(0) * sa, v(1) * sa, v(2) * sa, sa];
                    let d = [v(3) * da, v(1) * da, v(0) * da, da];
                    let o = blend(*m, d, s, 0.5);
                    assert!(o.iter().all(|x| x.is_finite() && *x >= -1e-4 && *x <= 1.0001), "{n}: {d:?} {s:?} → {o:?}");
                }
            }
        }
    }
    #[test]
    fn known_values() {
        let (d, s) = ([0.5, 0.5, 0.5, 1.], [0.5, 0.25, 1., 1.]);
        assert_eq!(blend(Blend::Multiply, d, s, 0.), [0.25, 0.125, 0.5, 1.]);
        assert_eq!(blend(Blend::Screen, d, s, 0.), [0.75, 0.625, 1., 1.]);
        assert_eq!(blend(Blend::SilhouetteAlpha, d, s, 0.), [0.; 4]);
    }
}
