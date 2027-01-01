//! Versi GPU efek distorsi, gaya, cahaya, dan koreksi yang sering dipakai. Rumusnya sama dengan `fx.rs` sampai `fx9.rs`.
use super::*;
use crate::buf::lerp;
use crate::fx::{curve_lut, lut3, Lut};
use bm_core::noise::{hash, rnd};
use bm_core::Value;
use std::f32::consts::TAU;

pub const MORE: &[&str] = &[
    "fx.lut", "fx.grade", "fx.halftone", "fx.colorama", "fx.clarity", "fx.lumacolor", "fx.splitblur", "fx.heat", "fx.pixstretch", "fx.bend", "fx.slice", "fx.cylinder", "fx.softshadow",
    "fx.anastreak", "fx.lens", "fx.holo", "fx.unmult", "fx.zebra", "fx.bandpass", "fx.prism", "fx.solarize", "fx.relief", "fx.specglow", "fx.darkglow", "fx.magnify", "fx.strobe",
    "fx.shutter", "fx.outline", "fx.longshadow", "fx.oil", "fx.cartoon", "fx.bilateral", "fx.energy",
];
/// Pembacaan tabel 3D: n, lo, 1/(hi-lo), lalu isinya mulai `$at`.
fn table(v: &mut Vec<f32>, l: &Lut) -> usize {
    let at = v.len();
    v.push(l.n as f32);
    v.extend(l.lo);
    v.extend(std::array::from_fn::<f32, 3, _>(|i| 1. / (l.hi[i] - l.lo[i]).max(1e-6)));
    v.extend(l.d.iter().flatten());
    at
}
const LUT3: &str = "let ln = i32(P[LAT]); let lp = clamp((v - vec3<f32>(P[LAT + 1], P[LAT + 2], P[LAT + 3])) * vec3<f32>(P[LAT + 4], P[LAT + 5], P[LAT + 6]), vec3<f32>(0.0), vec3<f32>(1.0)) * f32(ln - 1);
    let li = min(vec3<i32>(lp), vec3<i32>(ln - 2)); let lf = lp - vec3<f32>(li); var lo = vec3<f32>(0.0);
    for (var k = 0; k < 8; k++) { let q = vec3<i32>(k & 1, (k >> 1u) & 1, k >> 2u); let w3 = select(1.0 - lf, lf, q == vec3<i32>(1)); let j = LAT + 7 + 3 * ((li.x + q.x) + ln * ((li.y + q.y) + ln * (li.z + q.z))); lo += vec3<f32>(P[j], P[j + 1], P[j + 2]) * w3.x * w3.y * w3.z; }";
/// Sapuan kuas: pasangan `kuwahara` di `fx6.rs`.
fn brush(g: &Gpu, b: &GImg, r: f32, sharp: f32) -> GImg {
    if r < 0.8 { return b.clone() }
    let (off, step) = crate::fx6::brush(r);
    let src = if step > 1.4 { g.gauss(b, step * 0.4, step * 0.4, true) } else { b.clone() };
    let mut v = vec![(2. + sharp * 10.).min(9.)];
    v.extend(off.iter().map(|o| o.len() as f32));
    v.extend(off.iter().flatten().flat_map(|o| [o.0, o.1]));
    g.map("kuas", "let lc = luma(q); var o = vec4<f32>(0.0); var w = 0.0; var j = 9; for (var s = 0; s < 8; s++) { let n = i32(P[1 + s]); var m = q; var v = lc * lc;
        for (var i = 0; i < n; i++) { let t = smpc(x + P[j], y + P[j + 1]); j += 2; m += t; let l = luma(t); v += l * l; } let c = f32(n + 1); m = m / c; let lm = luma(m); let d = sqrt(max(v / c - lm * lm, 0.0)) * 60.0;
        let k = 1.0 / (1.0 + pow(max(d, 1e-9), P[0])); o += m * k; w += k; } return o / max(w, 1e-9);", &src, None, b.dim(), &v)
}
pub(super) fn apply(g: &Gpu, b: &GImg, p: &Params, cx: &Ctx) -> Option<GImg> {
    let (s, k) = (b.scale, p.group.kind.as_str());
    let lt = cx.layer.local(cx.t);
    let pc = |k: &str| p.f(k) / 100.;
    let pad_for = |v: f32| v.clamp(0., 1500.).ceil() as usize;
    let same = || Some(b.clone());
    let own = |k: &str| p.n(k) < 1.;
    macro_rules! rgb {
        ($n:literal, $b:expr, $f:expr, $v:expr) => { Some(g.map($n, &format!("if (q.w <= 0.0) {{ return q; }} let c = q.xyz / max(q.w, 1e-5); var r = c; {} return vec4<f32>(max(r, vec3<f32>(0.0)) * q.w, q.w);", $f), $b, None, $b.dim(), &$v)) };
    }
    macro_rules! hot {
        ($b:expr, $lo:expr, $hi:expr) => { g.map("panas", "return q * sm(P[0], P[1], luma(q));", $b, None, $b.dim(), &[$lo, $hi]) };
    }
    match k {
        "fx.lut" => {
            let f = p.get("file");
            let Some(l) = lut3(f.text()) else { return same() };
            let mut v = vec![pc("amount")];
            table(&mut v, &l);
            rgb!("fx.lut", b, format!("let v = c; {} r = mix(c, lo, P[0]);", LUT3.replace("LAT", "1")), v)
        }
        "fx.grade" => {
            let (t, gm) = (pc("temp"), pc("tint"));
            let wheel = |s: &str| { let c = p.c(s); let m = (c[0] + c[1] + c[2]) / 3.; let l = m - 0.5; std::array::from_fn::<f32, 3, _>(|i| (c[i] - m) * 0.6 + l * 0.6) };
            let mut v = vec![1. + t * 0.35 + gm * 0.1, 1. - gm * 0.25, 1. - t * 0.35 + gm * 0.1, 2f32.powf(p.f("exposure")), pc("contrast"), pc("highlights"), pc("shadows"), pc("whites"), pc("blacks"), pc("faded"), 1. + pc("sat"), pc("vibrance")];
            v.extend([wheel("w_shadow"), wheel("w_mid"), wheel("w_high")].concat());
            v.extend([p.f("key") / 360., (p.f("range") / 360.).max(0.002), p.f("k_hue") / 360., pc("k_sat"), pc("k_light"), pc("lut")]);
            let plain = ["rgb", "r", "g", "b"].iter().all(|s| matches!(p.get(s), Value::Curve(c) if c.len() == 2 && c[0] == [0., 0.] && c[1] == [1., 1.]));
            v.push(!plain as u32 as f32);
            let f = p.get("file");
            let l = lut3(f.text());
            v.push(l.is_some() as u32 as f32);
            debug_assert_eq!(v.len(), 29);
            for s in ["rgb", "r", "g", "b"] { v.extend(if let Value::Curve(c) = p.get(s) { curve_lut(&c) } else { curve_lut(&[]) }) }
            if let Some(l) = &l { table(&mut v, l); } else { v.extend([2., 0., 0., 0., 1., 1., 1.]); v.extend([0f32; 24]) }
            const F: &str = "var v = pow(pow(max(c, vec3<f32>(0.0)), vec3<f32>(2.2)) * P[3], vec3<f32>(1.0 / 2.2)) * vec3<f32>(P[0], P[1], P[2]);
                var y1 = clamp(lum3(v), 0.0, 1.0);
                let d = P[6] * 0.32 * (1.0 - y1) * (1.0 - y1) * max(sm(0.0, 0.25, y1), 0.25) + P[5] * 0.32 * y1 * y1 * (1.0 - sm(0.85, 1.15, y1) * 0.5) + P[7] * 0.28 * sm(0.55, 1.0, y1) + P[8] * 0.22 * (1.0 - sm(0.0, 0.4, y1));
                if (y1 > 0.02) { v = v * (max(y1 + d, 0.0) / max(y1, 1e-3)); } else { v = max(v + d, vec3<f32>(0.0)); }
                if (P[4] > 0.0) { let k1 = 1.0 + P[4] * 1.6; let e = max(v, vec3<f32>(0.0)); let a0 = 1.0 / (1.0 + exp(2.0 * k1)); let a1 = 1.0 / (1.0 + exp(-2.0 * k1)); let b0 = 1.0 / (1.0 + exp(2.0)); let b1 = 1.0 / (1.0 + exp(-2.0));
                  let z1 = (1.0 / (1.0 + exp(-(e - 0.5) * 4.0 * k1)) - a0) / (a1 - a0); let z2 = (1.0 / (1.0 + exp(-(e - 0.5) * 4.0)) - b0) / (b1 - b0); v = select(e + z1 - z2, v, v > vec3<f32>(1.0)); }
                else if (P[4] < 0.0) { v = 0.5 + (max(v, vec3<f32>(0.0)) - 0.5) * (1.0 + P[4] * 0.8); }
                y1 = clamp(lum3(v), 0.0, 1.0); let wa = 1.0 - sm(0.0, 0.55, y1); let wz = sm(0.45, 1.0, y1); let wm = max(1.0 - wa - wz, 0.0);
                v += vec3<f32>(P[12], P[13], P[14]) * wa + vec3<f32>(P[15], P[16], P[17]) * wm + vec3<f32>(P[18], P[19], P[20]) * wz;
                if (P[27] > 0.5) { let u = clamp(v, vec3<f32>(0.0), vec3<f32>(1.0)) * 1023.0; let i = min(vec3<i32>(u), vec3<i32>(1022)); let f = u - vec3<f32>(i);
                  let w = clamp(vec3<f32>(mix(P[1053 + i.x], P[1054 + i.x], f.x), mix(P[2077 + i.y], P[2078 + i.y], f.y), mix(P[3101 + i.z], P[3102 + i.z], f.z)), vec3<f32>(0.0), vec3<f32>(1.0)) * 1023.0;
                  let j = min(vec3<i32>(w), vec3<i32>(1022)); let h = w - vec3<f32>(j); v = vec3<f32>(mix(P[29 + j.x], P[30 + j.x], h.x), mix(P[29 + j.y], P[30 + j.y], h.y), mix(P[29 + j.z], P[30 + j.z], h.z)); }
                if (abs(P[23]) > 1e-5 || abs(P[24]) > 1e-4 || abs(P[25]) > 1e-4) { let h = hsvof(v); let sp = max(v.x, max(v.y, v.z)) - min(v.x, min(v.y, v.z)); let ds = hdist(h.x, P[21]); let w = (1.0 - sm(P[22] * 0.5, P[22], ds)) * sm(0.02, 0.12, sp);
                  if (w > 0.0) { let e = hsl_of(clamp(v, vec3<f32>(0.0), vec3<f32>(1.0))); v = mix(v, hslpas(vec3<f32>(wrap1(e.x + P[23]), e.y * (1.0 + P[24]), e.z * (1.0 + P[25]))), w); } }
                let y2 = lum3(v); let sp = max(v.x, max(v.y, v.z)) - min(v.x, min(v.y, v.z)); let sk = 1.0 - 0.5 * (1.0 - sm(0.03, 0.09, abs(hsvof(v).x - 0.06)));
                v = y2 + (v - y2) * (max(P[10], 0.0) * (1.0 + P[11] * (1.0 - clamp(sp, 0.0, 1.0)) * select(1.0, sk, P[11] > 0.0)));
                if (P[9] > 0.0) { v = mix(v, 0.09 + v * 0.83, P[9]); }
                if (P[28] > 0.5) { LUT3 v = mix(v, lo, P[26]); }
                r = clamp(v, vec3<f32>(0.0), vec3<f32>(1.0));";
            let mut o: GImg = rgb!("fx.grade", b, F.replace("LUT3", &LUT3.replace("LAT", "4125")), v)?;
            let (sh, vg) = (pc("sharpen"), pc("vignette"));
            if sh > 0. {
                let z = 0.9 * s.max(0.6);
                let m = g.gauss(&o, z, z, true);
                o = g.map("fx.grade2", "let m = aat(i32(x), i32(y)); return vec4<f32>(clamp(q.xyz + (q.xyz - m.xyz) * P[0] * 2.0, vec3<f32>(0.0), vec3<f32>(q.w)), q.w);", &o, Some(&m), o.dim(), &[sh]);
            }
            if vg != 0. { o = g.map("fx.grade3", "let k = 1.0 - P[0] * sm(0.55, 1.45, hyp(x / f32(H.s.x) * 2.0 - 1.0, y / f32(H.s.y) * 2.0 - 1.0)); return vec4<f32>(min(q.xyz * k, vec3<f32>(q.w)), q.w);", &o, None, o.dim(), &[vg]) }
            Some(o)
        }
        "fx.halftone" => {
            let (z, a, ink, pa) = ((p.f("size") * s).max(1.5), p.f("angle").to_radians(), p.c("ink"), p.c("paper"));
            let m = g.gauss(b, z / 4., z / 4., true);
            const D: &str = "{ let u = rot2(x, y, P[1] + OFS); let w = (floor(u / P[0]) + 0.5) * P[0]; let e = rot2(w.x, w.y, -(P[1] + OFS)); let v = unmul(asmpc(e.x, e.y)); let d = clamp(1.0 - VAL, 0.0, 1.0); OUT = clamp(sqrt(d) * P[0] * 0.72 - hyp(u.x - w.x, u.y - w.y) + 0.5, 0.0, 1.0); }";
            let d = |o: &str, v: &str, t: &str| D.replace("OFS", o).replace("VAL", v).replace("OUT", t);
            Some(g.map("fx.halftone", &format!("var c = vec3<f32>(0.0); if (P[2] > 0.5) {{ {} {} {} c = 1.0 - c; }} else {{ var k = 0.0; {} c = mix(vec3<f32>(P[6], P[7], P[8]), vec3<f32>(P[3], P[4], P[5]), k); }} return vec4<f32>(c * q.w, q.w);",
                d("0.0", "v.x", "c.x"), d("0.52", "v.y", "c.y"), d("1.05", "v.z", "c.z"), d("0.0", "luma(v)", "k")), b, Some(&m), b.dim(), &[z, a, (p.i("mode") == 1) as u32 as f32, ink[0], ink[1], ink[2], pa[0], pa[1], pa[2]]))
        }
        "fx.colorama" => {
            let set = crate::fx2::phase_colors(p);
            let mut v = vec![p.i("phase") as f32, p.f("shift") / 360., p.f("cycles"), pc("blend"), p.b("hard") as u32 as f32, set.len() as f32, (p.i("palette") != 0) as u32 as f32];
            v.extend(set.iter().flat_map(|c| [c[0], c[1], c[2]]));
            Some(g.map("fx.colorama", "if (q.w <= 0.0) { return q; } let c = unmul(q).xyz; let h = hsvof(c); let sp = max(c.x, max(c.y, c.z)) - min(c.x, min(c.y, c.z)); let t = i32(P[0]);
                var v = q.w; if (t == 0) { v = lum3(c); } else if (t == 1) { v = select(h.x, 0.0, sp < 1e-5); } else if (t == 2) { v = select(sp, 0.0, sp < 1e-5); } else if (t == 3) { v = c.x; } else if (t == 4) { v = c.y; } else if (t == 5) { v = c.z; }
                let n = i32(P[5]); let f = wrap1(clamp(v, 0.0, 1.0) * P[2] * (1.0 - 1.0 / P[5] * P[6]) + P[1]) * P[5]; let i = i32(f) % n; let j = (i + 1) % n; var e = vec3<f32>(P[7 + i * 3], P[8 + i * 3], P[9 + i * 3]);
                if (P[4] < 0.5) { e = mix(e, vec3<f32>(P[7 + j * 3], P[8 + j * 3], P[9 + j * 3]), fract(f)); } return mix(vec4<f32>(e * q.w, q.w), q, P[3]);", b, None, b.dim(), &v))
        }
        "fx.clarity" => {
            let (cl, tx, dz) = (pc("clarity"), pc("texture"), pc("dehaze"));
            if cl == 0. && tx == 0. && dz == 0. { return same() }
            let z = |r: f32| { let r = (r * s).max(0.3); g.gauss(b, r, r, true) };
            let l = |b: &GImg, n| g.map(n, "return vec4<f32>(luma(unmul(q)), 0.0, 0.0, 1.0);", b, None, b.dim(), &[]);
            let (w, f) = (l(&z(p.f("radius")), "lanjut_terang"), l(&z(2.), "lanjut_terang"));
            let two = g.map("lanjut_dua", "return vec4<f32>(q.x, aat(i32(x), i32(y)).x, 0.0, 1.0);", &w, Some(&f), b.dim(), &[]);
            let all = if dz != 0. {
                let d = g.map("fx.clarity1", "let u = unmul(q); let m = min(u.x, min(u.y, u.z)) * q.w; return vec4<f32>(m, m, m, q.w);", b, None, b.dim(), &[]);
                let d = g.gauss(&d, 25. * s, 25. * s, true);
                g.map("fx.clarity2", "return vec4<f32>(q.x, q.y, unmul(aat(i32(x), i32(y))).x, 1.0);", &two, Some(&d), b.dim(), &[])
            } else { two };
            Some(g.map("fx.clarity3", "if (q.w <= 0.0) { return q; } let e = aat(i32(x), i32(y)); let u = unmul(q); let l = luma(u); let a = 2.0 * clamp(l, 0.0, 1.0) - 1.0; let d = (l - e.x) * P[0] * 1.1 * (1.0 - a * a * a * a) + (l - e.y) * P[1] * 1.6;
                var c = u.xyz; if (P[2] != 0.0) { let t = clamp(1.0 - P[2] * 0.9 * e.z, 0.12, 2.0); c = (c - 0.97) / t + 0.97; } return vec4<f32>(max(c + d, vec3<f32>(0.0)) * q.w, q.w);", b, Some(&all), b.dim(), &[cl, tx, dz]))
        }
        "fx.lumacolor" => {
            let c = p.c("color");
            rgb!("fx.lumacolor", b, "let l = pow(clamp(lum3(c), 0.0, 1.0), 1.0 / P[4]); let e = pow(max(vec3<f32>(P[0], P[1], P[2]), vec3<f32>(0.001)), vec3<f32>(1.0 + P[3] * (1.0 - l) * 2.0)) * l * (1.0 + P[3]); let v = e + max(1.0 - e, vec3<f32>(0.0)) * sm(0.55, 1.05, l) * l; r = mix(c, clamp(v, vec3<f32>(0.0), vec3<f32>(1.0)), P[5]);",
                [c[0], c[1], c[2], pc("vibrance"), p.f("gamma").max(0.05), pc("amount")])
        }
        "fx.splitblur" => {
            let (n, am, a, jit, sd) = (p.f("count").max(1.), p.f("amount") * s, p.f("angle").to_radians(), pc("random"), p.n("seed") as u64);
            if am < 0.3 { return same() }
            let b = &g.pad(b, pad_for(am));
            let cell = (b.w as f32 - 2. * am).max(b.h as f32 - 2. * am).max(1.) / n;
            let m = ((b.w as f32).hypot(b.h as f32) / 2. / cell).ceil() as i64 + 1;
            if m > 4000 { return None }
            let mut v = vec![a.sin(), a.cos(), cell, am, (am * 1.5).clamp(6., 90.).trunc(), m as f32];
            v.extend((-m..=m).map(|i| (1. - jit * rnd(sd, (i + 5000) as u64) as f32) * if i % 2 == 0 { 1. } else { -1. }));
            Some(g.map("fx.splitblur", "let v = (-(x - f32(H.s.x) / 2.0) * P[1] - (y - f32(H.s.y) / 2.0) * P[0]) / P[2]; let l = P[3] * P[6 + i32(P[5]) + clamp(i32(floor(v)), -i32(P[5]), i32(P[5]))]; var c = vec4<f32>(0.0); let n = i32(P[4]);
                for (var j = 0; j < n; j++) { let u = (f32(j) + 0.5) / P[4] * l; c += smp(x + P[0] * u, y - P[1] * u); } return c / P[4];", b, None, b.dim(), &v))
        }
        "fx.heat" => {
            if !own("map") { return None }
            let (am, sz, rise, bl) = (p.f("amount") * s, (p.f("size") * s).max(1.), p.f("speed") * lt as f32, p.f("blur") * s);
            let soft = if bl > 0.3 { g.gauss(b, bl, bl, true) } else { b.clone() };
            Some(g.map("fx.heat", "let u = (x + P[4]) / P[1]; let v = (y + P[5]) / P[1] * 0.7 + P[2]; let sd = u32(P[6]); let dx = fbm7(u, v, P[2] * 0.4, 3, sd); let dy = fbm7(u + 19.1, v, P[2] * 0.4, 3, sd + 5u);
                let px = x + dx * P[0]; let py = y + dy * P[0] * 0.6; let a = smpc(px, py); if (P[3] < 0.5) { return a; } return mix(a, asmpc(px, py), min(abs(dx) * 2.5, 1.0));", b, Some(&soft), b.dim(), &[am, sz, rise, (bl > 0.3) as u32 as f32, b.ox as f32, b.oy as f32, p.n("seed") as u32 as f32]))
        }
        "fx.pixstretch" => {
            let (c, a, len, fan) = (b.to_px(p.v2("center")), p.f("angle").to_radians(), p.f("length") * s, p.f("fan").to_radians());
            let m = pad_for(len);
            let b = &g.pad(b, m);
            Some(g.map("fx.pixstretch", "let dx = x - P[0]; let dy = y - P[1]; let sn = P[2]; let cs = P[3]; let u = dx * cs + dy * sn; let v = -dx * sn + dy * cs; let both = P[6] > 0.5;
                if (P[5] > 1e-3) { let r = hyp(u, v); if (emod(at2(u, -v), TAU) <= P[5]) { return smp(P[0] + r * sn, P[1] - r * cs); } if (both && emod(at2(-u, v), TAU) <= P[5]) { return smp(P[0] - r * sn, P[1] + r * cs); } return smp(x, y); }
                let e = select(u, abs(u), both); if (e <= 0.0) { return smp(x, y); } if (e > P[4]) { let z = (e - P[4]) * sign(u); return smp(P[0] + z * cs - v * sn, P[1] + z * sn + v * cs); } return smp(P[0] - v * sn, P[1] + v * cs);",
                b, None, b.dim(), &[c[0] + m as f32, c[1] + m as f32, a.sin(), a.cos(), len, fan, p.b("both") as u32 as f32]))
        }
        "fx.bend" => {
            let (a, z, am) = (b.to_px(p.v2("start")), b.to_px(p.v2("end")), p.f("amount").to_radians());
            if am.abs() < 1e-3 { return same() }
            let l = (z[0] - a[0]).hypot(z[1] - a[1]).max(1.);
            let m = pad_for(b.w.max(b.h) as f32 * 0.6);
            let b = &g.pad(b, m);
            let r = l / am;
            Some(g.map("fx.bend", "let dx = x - P[0]; let dy = y - P[1]; let ex = P[2]; let ey = P[3]; let r = P[4]; let am = P[5]; let sg = P[6]; let u = dx * ex + dy * ey; let v = (-dx * ey + dy * ex) * sg; var t = at2(u, r - v); if (t < 0.0 && am > PI) { t += TAU; }
                var a = u; var w = v; if (t >= 0.0 && t <= am) { a = t * r; w = r - hyp(u, r - v); } else { let sn = sin(am); let cs = cos(am); let px = u - r * sn; let py = v - (r - r * cs); let e = px * cs + py * sn; let f = -px * sn + py * cs;
                  if (e >= 0.0 && f < r) { a = P[7] + e; w = f; } else if (!(u <= 0.0 && v < r)) { return vec4<f32>(0.0); } }
                return smp(P[0] + a * ex - w * sg * ey, P[1] + a * ey + w * sg * ex);", b, None, b.dim(), &[a[0] + m as f32, a[1] + m as f32, (z[0] - a[0]) / l, (z[1] - a[1]) / l, r.abs(), am.abs(), r.signum(), l]))
        }
        "fx.slice" => {
            let (n, a, off, gap, jit, sd) = (p.f("count").max(1.), p.f("angle").to_radians(), p.f("shift") * s, p.f("gap") * s, pc("random"), p.n("seed") as u64);
            if n > 5000. { return None }
            let (sn, cs) = a.sin_cos();
            let ext = (b.w as f32 * sn).abs() + (b.h as f32 * cs).abs();
            let m = pad_for(off.abs() + gap * n / 2.);
            let c = [b.w as f32 / 2. + m as f32, b.h as f32 / 2. + m as f32];
            let b = &g.pad(b, m);
            let mut v = vec![c[0], c[1], sn, cs, ext, gap, n, (ext / n).max(1.)];
            v.extend((0..n.ceil() as i64).map(|i| off * lerp(if i % 2 == 0 { 1. } else { -1. }, rnd(sd, i as u64) as f32 * 2. - 1., jit)));
            Some(g.map("fx.slice", "let dx = x - P[0]; let dy = y - P[1]; let u = dx * P[3] + dy * P[2]; let v = -dx * P[2] + dy * P[3]; let h = (P[4] + P[5] * P[6]) / 2.0; let st = P[7] + P[5]; let i = floor((v + h) / st); if (i < 0.0 || i >= P[6]) { return vec4<f32>(0.0); }
                let v0 = v + h - i * st; var k = clamp(P[7] - v0 + 0.5, 0.0, 1.0); if (P[5] > 0.0) { k *= clamp(v0 + 0.5, 0.0, 1.0); } if (k <= 0.0) { return vec4<f32>(0.0); }
                let a = u - P[8 + i32(i)]; let w = v0 + i * P[7] - P[4] / 2.0; return smp(P[0] + a * P[3] - w * P[2], P[1] + a * P[2] + w * P[3]) * select(1.0, k, P[5] > 0.0);", b, None, b.dim(), &v))
        }
        "fx.cylinder" => {
            let r = pc("radius") * cx.size[0] as f32 * s;
            if r < 1. { return same() }
            let (z0, z1) = (b.to_px([0., 0.]), b.to_px(cx.size));
            let (w, h, t) = (z1[0] - z0[0], z1[1] - z0[1], p.f("tilt").to_radians());
            Some(g.map("fx.cylinder", "let f = P[0]; let dx = (x - P[1]) / f; let dy = (y - P[2]) / f; let st = P[3]; let ct = P[4]; let r = P[5]; let d = vec3<f32>(dx, dy * ct - st, dy * st + ct); let o = vec3<f32>(0.0, f * st, -f * ct);
                let a = d.x * d.x + d.z * d.z; let bb = o.z * d.z; let q0 = bb * bb - a * (o.z * o.z - r * r); if (q0 <= 0.0 || a < 1e-9) { return vec4<f32>(0.0); } var hit: array<vec4<f32>, 2>;
                for (var i = 0; i < 2; i++) { let t = (-bb + select(-1.0, 1.0, i == 1) * sqrt(q0)) / a; let e = vec3<f32>(d.x * t, o.y + d.y * t, o.z + d.z * t); let u = wrap1((at2(e.x, -e.z) + P[6]) / TAU + 0.5) * P[7]; let c = smp(P[8] + wrap1(u) * P[10], P[9] + e.y + P[11] / 2.0);
                  let k = 1.0 - P[12] * (1.0 - abs(clamp(-e.z / r, -1.0, 1.0))); hit[i] = vec4<f32>(c.xyz * k, c.w); }
                if (P[13] < 0.5) { return over(hit[0], hit[1]); } if (P[13] < 1.5) { return hit[0]; } return hit[1];", b, None, b.dim(),
                &[w * 1.8, (z0[0] + z1[0]) / 2., (z0[1] + z1[1]) / 2., t.sin(), t.cos(), r, p.f("rotate").to_radians(), p.f("repeat").max(0.1), z0[0], z0[1], w, h, pc("shade"), p.i("side") as f32]))
        }
        "fx.softshadow" => {
            let (len, soft, op, c) = (p.f("length") * s, pc("soft"), pc("opacity"), p.c("color"));
            let (sn, cs) = p.f("angle").to_radians().sin_cos();
            if op <= 0. { return same() }
            let b = &g.pad(b, pad_for(len * (1. + soft) + 2.));
            let mut sh = g.fill(b.dim(), [0.; 4]);
            for i in 0..14 {
                let u = i as f32 / 13.;
                let (d, z) = (len * u, len * soft * u * 0.35 + 0.01);
                let m = if z > 0.4 { g.gauss(b, z, z, false) } else { b.clone() };
                sh = g.map("fx.softshadow1", "return max(q, asmp(x - P[0], y - P[1]) * P[2]);", &sh, Some(&m), b.dim(), &[sn * d, -cs * d, (1. - u).powf(1.3) * 0.9 + 0.1 * (1. - u)]);
            }
            Some(g.map("fx.softshadow2", "let k = aat(i32(x), i32(y)).w * P[3]; return over(q, vec4<f32>(P[0] * k, P[1] * k, P[2] * k, k));", b, Some(&sh), b.dim(), &[c[0], c[1], c[2], op]))
        }
        "fx.anastreak" => {
            let (th, len, kk, c) = (pc("threshold"), p.f("length") * s, p.f("intensity"), p.c("color"));
            if kk <= 0. || len < 1. { return same() }
            let (a, thick) = (p.f("angle").to_radians(), (p.f("thick") * s / 2.).max(0.3));
            let b = &g.pad(b, pad_for(len * 0.5));
            let h = hot!(b, th - 0.1, (th + 0.08).min(1.));
            let src = if thick > 0.6 { g.gauss(&h, thick, thick, true) } else { h };
            let (sn, cs) = a.sin_cos();
            let pass = (len.max(4.).log(4.).ceil() as i32).clamp(2, 7);
            let decay = (-4.5f32 / len).exp();
            let run = |sg: f32| { let mut q = src.clone(); for m in 0..pass { let st = 4f32.powi(m); q = g.map("fx.anastreak1", "var s = q; for (var j = 1; j < 4; j++) { let d = f32(j) * P[2]; let w = pow(P[3], d); if (w > 1e-3) { s += smp(x - P[0] * d, y - P[1] * d) * w; } } return s;", &q, None, q.dim(), &[cs * sg, sn * sg, st, decay]) } q };
            let (f, r) = (run(1.), run(-1.));
            let q = g.map("fx.anastreak2", "return (q + aat(i32(x), i32(y))) * P[0];", &f, Some(&r), b.dim(), &[kk * (1. - decay) * 1.6]);
            Some(g.map("fx.anastreak3", "var d = q; if (P[3] > 0.5) { d = vec4<f32>(0.0); } let v = aat(i32(x), i32(y)); let l = luma(v); return tambah(d, 1.0 - exp(-mix(vec3<f32>(l), v.xyz, 0.25) * vec3<f32>(P[0], P[1], P[2]) * 1.6));", b, Some(&q), b.dim(), &[c[0], c[1], c[2], p.b("only") as u32 as f32]))
        }
        "fx.lens" => {
            if !own("depth") { return None }
            let r = (p.f("radius") * s).min(90.);
            if r < 0.5 { return same() }
            let (bl, rot, ring) = (p.f("blades").round(), p.f("rotate").to_radians(), pc("ring"));
            let b = &g.pad(b, pad_for(r) + 1);
            let cnt = ((r * r * 0.8) as usize).clamp(40, 360);
            let mut v = vec![p.f("bright"), pc("threshold"), cnt as f32];
            for i in 0..cnt {
                let (d, a) = (((i as f32 + 0.5) / cnt as f32).sqrt(), i as f32 * 2.399_963);
                let k = if bl >= 3. { let w = TAU / bl; (w / 2.).cos() / ((a - rot).rem_euclid(w) - w / 2.).cos() } else { 1. };
                v.extend([a.cos() * d * k * r, a.sin() * d * k * r, lerp(1., 0.15 + 2.6 * d.powi(6), ring)]);
            }
            Some(g.map("fx.lens", "var a = vec4<f32>(0.0); var k = 0.0; let n = i32(P[2]); for (var i = 0; i < n; i++) { let w = P[5 + i * 3]; let sx = bulat(x - 0.5 + P[3 + i * 3]); let sy = bulat(y - 0.5 + P[4 + i * 3]);
                if (sx < 0 || sy < 0 || sx >= H.s.x || sy >= H.s.y) { k += w; continue; } let c = S[sy * H.s.x + sx]; let e = 1.0 + P[0] * sm(P[1], 1.0, luma(c)); a += c * e * w; k += w * e; } if (k <= 1e-9) { return q; } return a / k;", b, None, b.dim(), &v))
        }
        "fx.holo" => {
            let col = p.c("color");
            let (sp, gl, sh, li, sd) = ((p.f("lines") * s).max(1.5), p.f("glitch") * s, p.f("split") * s, pc("line_amt"), p.n("seed") as u64);
            let step = (lt * 18.).floor() as u64;
            let b = &g.pad(b, (gl.abs() + sh.abs()).ceil().min(4000.) as usize + 1);
            let i0 = ((0.5 + b.oy as f32) / (sp * 5.)).floor() as i64;
            let n = (b.h as f32 / (sp * 5.)).ceil() as i64 + 2;
            let mut v = vec![col[0], col[1], col[2], pc("tint"), sp, gl, sh, li, 1. - pc("flicker") * rnd(hash(sd ^ step), 2) as f32, pc("edge"), pc("opacity"), lt as f32, lt as f32 * p.f("speed") * s, b.oy as f32, i0 as f32, s];
            v.extend((0..n).map(|i| { let r = hash(sd ^ step.wrapping_mul(31) ^ ((i0 + i) as u64).wrapping_mul(0x9E37_79B9)); if rnd(r, 1) < 0.14 { (rnd(r, 2) as f32 - 0.5) * 2. * gl } else { 0. } }));
            let mut o = g.map("fx.holo1", "let s = P[15]; let sh = P[6]; let col = vec3<f32>(P[0], P[1], P[2]); let dx = P[16 + i32(floor((y + P[13]) / (P[4] * 5.0)) - P[14])] + sin(y * 0.02 / s + P[11] * 3.0) * P[5] * 0.04; let u = x - dx;
                let l = smpc(u + sh, y); let c = smpc(u, y); let r = smpc(u - sh, y); let v = (y + P[13] + P[12]) / P[4]; let ln = 1.0 - P[7] * (0.5 + 0.5 * cos(v * TAU)); let w = wrap1(v / 40.0) - 0.5; let sw = exp(-w * w * 160.0) * 0.35 * P[7];
                let e = abs(smpc(u - 1.5 * s, y).w - smpc(u + 1.5 * s, y).w) + abs(smpc(u, y - 1.5 * s).w - smpc(u, y + 1.5 * s).w) + min(abs(luma(smpc(u - s, y)) - luma(smpc(u + s, y))) * 2.0, 1.0);
                let a = max(c.w, max(l.w * 0.6, r.w * 0.6)); if (a <= 0.0) { return vec4<f32>(0.0); } let z = vec3<f32>(l.x, c.y, r.z); let lu = lum3(z); let k = (ln + sw) * P[8];
                return vec4<f32>((mix(z, (lu * 1.25 + 0.08 * a) * col + lu * lu * lu * 0.35, P[3]) + min(e, 1.0) * P[9] * col * a) * k * P[10], a * P[10] * mix(1.0, min(k, 1.0), 0.7));", b, None, b.dim(), &v);
            let gw = pc("glow");
            if gw > 0. { let h = g.gauss(&o, 14. * s, 14. * s, false); o = g.map("fx.holo2", "return tambah(q, aat(i32(x), i32(y)).xyz * P[0]);", &o, Some(&h), o.dim(), &[gw]) }
            Some(o)
        }
        "fx.unmult" => Some(g.map("fx.unmult", "var m = max(q.x, max(q.y, q.z)); if (P[1] > 0.5) { m = luma(q); } let e = (m - P[0] * q.w) / max(1.0 - P[0], 1e-3); let a = min(clamp(e * P[2], 0.0, 1.0), q.w); if (a <= 1e-4) { return vec4<f32>(0.0); } var f = 0.0; if (m > 1e-5) { f = max(e / m, 0.0); } return vec4<f32>(q.xyz * f, a);",
            b, None, b.dim(), &[pc("black"), p.i("by") as f32, pc("boost")])),
        "fx.zebra" => {
            let (c1, c2, r, sh) = (p.c("c1"), p.c("c2"), p.f("smooth") * s, pc("sharp"));
            let m = if r > 0.3 { g.gauss(b, r, r, true) } else { b.clone() };
            Some(g.map("fx.zebra", "if (q.w <= 0.0) { return q; } let e = aat(i32(x), i32(y)); var l = 0.0; if (e.w > 0.0) { l = clamp(luma(e) / e.w, 0.0, 1.0); } let t = l * P[0] + P[1]; let k = sm(P[2], P[3], 0.5 - 0.5 * cos(t * TAU)); let u = unmul(q).xyz; var c = mix(vec3<f32>(P[5], P[6], P[7]), vec3<f32>(P[8], P[9], P[10]), k);
                if (P[4] == 1.0) { c = mix(u, 1.0 - u, k); } else if (P[4] > 1.0) { let v = roda(wrap1(t)); c = mix(v, v * k, 0.6); } return vec4<f32>(c * q.w, q.w);", b, Some(&m), b.dim(),
                &[p.f("bands"), p.f("phase") / 360., 0.5 - 0.5 * (1. - sh * 0.95), 0.5 + 0.5 * (1. - sh * 0.95), p.i("color") as f32, c1[0], c1[1], c1[2], c2[0], c2[1], c2[2]]))
        }
        "fx.bandpass" => {
            let (lo, hi) = (p.f("small") * s, (p.f("large") * s).max(p.f("small") * s + 0.3));
            let (a, z) = (if lo > 0.2 { g.gauss(b, lo, lo, true) } else { b.clone() }, g.gauss(b, hi, hi, true));
            let d = g.map("lanjut_selisih", "return (q - aat(i32(x), i32(y))) * P[0];", &a, Some(&z), b.dim(), &[p.f("gain")]);
            Some(g.map("fx.bandpass", "let d = aat(i32(x), i32(y)).xyz; var v = abs(d); if (P[0] < 0.5) { v = d + 0.5 * q.w; } else if (P[0] < 1.5) { v = q.xyz + d; } return vec4<f32>(clamp(v, vec3<f32>(0.0), vec3<f32>(q.w)), q.w);", b, Some(&d), b.dim(), &[p.i("mode") as f32]))
        }
        "fx.prism" => {
            let (n, of, c, bl) = (p.i("count").clamp(1, 16), p.f("offset") * s, b.to_px(p.v2("center")), p.f("blur") * s);
            let m = if bl > 0.3 { g.gauss(b, bl, bl, true) } else { b.clone() };
            const GET: &str = "{ let r = P[2] + (IDX + 0.5) * TAU / P[0]; let sn = sin(r); let cs = cos(r); let m = asmpc(x - cs * P[1], y - sn * P[1]); OUT = vec4<f32>(asmpc(x - cs * (P[1] + P[7]), y - sn * (P[1] + P[7])).x, m.y, asmpc(x - cs * (P[1] - P[7]), y - sn * (P[1] - P[7])).z, m.w); }";
            Some(g.map("fx.prism", &format!("let dx = x - P[3]; let dy = y - P[4]; let k = sm(P[5], P[6], hyp(dx, dy)) * P[8]; if (k <= 0.0) {{ return q; }} let t = emod(at2(dy, dx) - P[2], TAU) / TAU * P[0]; let i = floor(t); let f = t - i; var a: vec4<f32>; var e: vec4<f32>; let j = emod(i + select(-1.0, 1.0, f > 0.5), P[0]); {} {}
                let v = mix(a, e, sm(0.44, 0.5, abs(f - 0.5)) * 0.5); return mix(q, mix(v, vec4<f32>(max(q.xyz, v.xyz * 0.95), q.w), 0.45), k);", GET.replace("IDX", "i").replace("OUT", "a"), GET.replace("IDX", "j").replace("OUT", "e")), b, Some(&m), b.dim(), &{
                let cl = pc("clear") * b.w.min(b.h) as f32 / 2.;
                [n as f32, of, p.f("angle").to_radians(), c[0], c[1], cl, cl * 1.6 + 40. * s, pc("chroma") * of * 0.12, pc("opacity")]
            }))
        }
        "fx.solarize" => { let (t, so) = (pc("threshold"), pc("soft") * 0.5 + 0.01); rgb!("fx.solarize", b, "var e = c; if (P[3] > 0.5) { e = vec3<f32>(lum3(c)); } e = clamp(e, vec3<f32>(0.0), vec3<f32>(1.0)); let k = vec3<f32>(sm(P[0], P[1], e.x), sm(P[0], P[1], e.y), sm(P[0], P[1], e.z)); r = mix(c, mix(e, 1.0 - e, k), P[2]);", [t - so, t + so, pc("amount"), p.b("mono") as u32 as f32]) }
        "fx.relief" => {
            if !own("map") { return None }
            let (r, a) = (p.f("smooth") * s, p.f("angle").to_radians());
            let m = g.map("lanjut_terang2", "let l = luma(q); return vec4<f32>(l, l, l, 1.0);", b, None, b.dim(), &[]);
            let m = g.gauss(&m, r.max(0.5), r.max(0.5), true);
            Some(g.map("fx.relief", "let i = i32(x); let j = i32(y); let gx = (acl(i + 1, j).x - acl(i - 1, j).x) * P[0]; let gy = (acl(i, j + 1).x - acl(i, j - 1).x) * P[0]; let o = vec3<f32>(1.0 + P[5] * 0.25, 1.0, 1.0 - P[5] * 0.25) * P[1]; var c = smpc(x + gx * o.y, y + gy * o.y);
                if (P[5] > 0.0) { c = vec4<f32>(smpc(x + gx * o.x, y + gy * o.x).x, c.y, smpc(x + gx * o.z, y + gy * o.z).z, c.w); } let d = (gx * P[3] + gy * P[4]) * 3.0; let e = max(d, 0.0); let sp = min(e * e * 2.5, 1.0) * P[2];
                let v = tambah(vec4<f32>(c.xyz * max(1.0 + min(d, 0.0) * P[2] * 0.6, 0.0), c.w), vec3<f32>(sp * c.w)); return vec4<f32>(v.xyz, c.w);", b, Some(&m), b.dim(), &[r.clamp(1., 12.), p.f("height") * s, pc("light"), a.cos(), a.sin(), pc("chroma")]))
        }
        "fx.specglow" => {
            let (th, r) = (pc("threshold"), p.f("radius") * s);
            let b = &g.pad(b, pad_for(r * 1.5));
            let h = hot!(b, th - 0.1, (th + 0.1).min(1.));
            let m = g.map("fx.specglow1", "return vec4<f32>(min(luma(q) * 0.5 + luma(aat(i32(x), i32(y))) * 0.9, 1.0));", &g.gauss(&h, r * 0.45, r * 0.45, false), Some(&g.gauss(&h, r, r, false)), b.dim(), &[]);
            Some(g.map("fx.specglow2", "let v = aat(i32(x), i32(y)).x; if (v < 2e-3) { return q; } let d = -log(v + 1e-4) * 0.32; let c = mix(vec3<f32>(1.0), roda(wrap1(d * P[0] + P[3])), P[2]); let k = pow(v, 0.65) * P[1] * (0.55 + 0.45 * cos(d * P[0] * TAU)); return tambah(q, 1.0 - exp(-c * k * 1.3));", b, Some(&m), b.dim(), &[p.f("rings"), pc("amount"), pc("sat"), p.f("phase") / 360.]))
        }
        "fx.darkglow" => {
            let (th, r, c) = (pc("threshold"), p.f("radius") * s, p.c("color"));
            let m = g.map("fx.darkglow1", "var l = 1.0; if (q.w > 0.0) { l = luma(q) / q.w; } return vec4<f32>((1.0 - sm(P[0], P[1], l)) * q.w);", b, None, b.dim(), &[th - 0.15, th + 0.1]);
            Some(g.map("fx.darkglow2", "let k = min(aat(i32(x), i32(y)).x * P[0], 1.0); return vec4<f32>(mix(q.xyz, q.xyz * vec3<f32>(P[1], P[2], P[3]), k), q.w);", b, Some(&g.gauss(&m, r, r, true)), b.dim(), &[pc("amount"), c[0], c[1], c[2]]))
        }
        "fx.magnify" => {
            let (c, r, z, rc) = (b.to_px(p.v2("center")), (p.f("radius") * s).max(1.), pc("zoom").max(0.1), p.c("rim_color"));
            Some(g.map("fx.magnify", "let dx = x - P[0]; let dy = y - P[1]; let r = P[2]; let d = hyp(dx, dy); let e = min(d / r, 1.0); let m = mix(1.0 / P[3], 1.0, P[4] * e * e * e); let rim = P[5]; var v = smpc(P[0] + dx * m, P[1] + dy * m); let k = P[7] * e * e * 0.05;
                if (k > 0.0) { v = vec4<f32>(smpc(P[0] + dx * m * (1.0 - k), P[1] + dy * m * (1.0 - k)).x, v.y, smpc(P[0] + dx * m * (1.0 + k), P[1] + dy * m * (1.0 + k)).z, v.w); }
                let w = clamp(1.0 - max(hyp(dx - r * 0.06, dy - r * 0.1) - r - rim, 0.0) / (r * 0.22 + 1.0), 0.0, 1.0); let t = 1.0 - P[6] * w * w; let o = mix(vec4<f32>(q.xyz * t, max(q.w, (1.0 - t) * 0.999)), v, sm(r + 0.7, r - 0.7, d));
                if (rim > 0.2) { let a = sm(rim / 2.0 + 0.7, rim / 2.0 - 0.7, abs(d - r - rim / 2.0)); let l = 0.62 + 0.38 * ((-dx - dy * 1.4) / max(d, 1.0) * 0.58) + 0.25 * (1.0 - abs((d - r - rim / 2.0) / rim * 2.0)); return mix(o, vec4<f32>(vec3<f32>(P[8], P[9], P[10]) * l, 1.0), a); } return o;",
                b, None, b.dim(), &[c[0], c[1], r, z, pc("curve"), p.f("rim") * s, pc("shadow"), pc("chroma"), rc[0], rc[1], rc[2]]))
        }
        "fx.strobe" => {
            let (d, pe, m, c) = (p.n("duration"), p.n("period").max(0.02), p.i("mode"), p.c("color"));
            let i = (lt / pe).floor();
            if !(lt - i * pe < d && (rnd(hash(p.n("seed") as u64 ^ i as i64 as u64), 0) as f32) >= pc("random")) { return same() }
            let k = 1. - pc("mix");
            match m {
                2 => Some(g.map("lanjut_kali", "return q * P[0];", b, None, b.dim(), &[1. - k])),
                1 => rgb!("fx.strobe", b, "r = mix(c, max(1.0 - c, vec3<f32>(0.0)), P[0]);", [k]),
                _ => None.or_else(|| rgb!("fx.strobe2", b, "r = mix(c, vec3<f32>(P[1], P[2], P[3]), P[0]);", [k, c[0], c[1], c[2]])),
            }
        }
        "fx.shutter" => {
            let (len, kk, c, dir) = (p.f("length") * s, p.f("intensity"), p.c("color"), p.i("dir"));
            if kk <= 0. || len < 1. { return same() }
            let b = &g.pad(b, pad_for(len * 0.5));
            let th = pc("threshold");
            let h = hot!(b, th - 0.1, (th + 0.08).min(1.));
            let src = if 0.4 * s > 0.6 { g.gauss(&h, 0.4 * s, 0.4 * s, true) } else { h };
            let pass = (len.max(4.).log(4.).ceil() as i32).clamp(2, 7);
            let decay = (-4.5f32 / len).exp();
            let run = |sg: f32| { let mut q = src.clone(); for m in 0..pass { let st = 4f32.powi(m); q = g.map("fx.shutter1", "var s = q; for (var j = 1; j < 4; j++) { let d = f32(j) * P[1]; let w = pow(P[2], d); if (w > 1e-3) { s += at(i32(x), i32(y) - i32(d * P[0])) * w; } } return s;", &q, None, q.dim(), &[sg, st, decay]) } q };
            let n = kk * (1. - decay) * 1.6;
            let q = match dir {
                1 => g.map("lanjut_kali", "return q * P[0];", &run(-1.), None, b.dim(), &[n * 2.]),
                2 => g.map("lanjut_kali", "return q * P[0];", &run(1.), None, b.dim(), &[n * 2.]),
                _ => g.map("fx.anastreak2", "return (q + aat(i32(x), i32(y))) * P[0];", &run(1.), Some(&run(-1.)), b.dim(), &[n]),
            };
            Some(g.map("fx.anastreak3", "var d = q; if (P[3] > 0.5) { d = vec4<f32>(0.0); } let v = aat(i32(x), i32(y)); let l = luma(v); return tambah(d, 1.0 - exp(-mix(vec3<f32>(l), v.xyz, 0.25) * vec3<f32>(P[0], P[1], P[2]) * 1.6));", b, Some(&q), b.dim(), &[c[0], c[1], c[2], 0.]))
        }
        "fx.outline" => {
            let (c, w, o, ins) = (p.c("color"), p.f("width") * s, pc("opacity"), p.i("pos") == 1);
            if w < 0.05 { return same() }
            let b = &if ins { b.clone() } else { g.pad(b, pad_for(w) + 1) };
            let (mut m, mut left) = (b.clone(), w);
            while left > 0.01 {
                let z = left.min(1.);
                let f = |n: &'static str, op: &str, src: &GImg| g.map(n, &format!("let s = P[0]; let d = s * 0.70710678; var a = q.w; a = {op}(a, smp(x + s, y).w); a = {op}(a, smp(x - s, y).w); a = {op}(a, smp(x, y + s).w); a = {op}(a, smp(x, y - s).w); a = {op}(a, smp(x + d, y + d).w); a = {op}(a, smp(x - d, y + d).w); a = {op}(a, smp(x + d, y - d).w); a = {op}(a, smp(x - d, y - d).w); return vec4<f32>(a);"), src, None, b.dim(), &[z]);
                m = if ins { f("fx.outline_susut", "min", &m) } else { f("fx.outline_tumbuh", "max", &m) };
                left -= z;
            }
            Some(g.map("fx.outline", "let k = aat(i32(x), i32(y)).w; let c = pc(0); if (P[5] > 0.5) { return over(premul(c, max(q.w - k, 0.0) * P[4]), q); } return over(q, premul(c, k * P[4]));", b, Some(&m), b.dim(), &[c[0], c[1], c[2], c[3], o, ins as u32 as f32]))
        }
        "fx.longshadow" => {
            let (a, len, c) = (p.f("angle").to_radians(), p.f("length") * s, p.c("color"));
            if len < 1. { return same() }
            let b = &g.pad(b, pad_for(len));
            Some(g.map("fx.longshadow", "if (q.w >= 1.0) { return q; } let n = i32(P[6]); var m = 0.0; for (var i = 1; i <= n; i++) { let f = f32(i); let a = at(bulat(x - 0.5 - P[0] * f), bulat(y - 0.5 - P[1] * f)).w; if (a > 0.0) { m = max(m, a * (1.0 - P[7] * f / P[6])); if (a > 0.99) { break; } } } return over(q, premul(pc(2), m * P[8]));",
                b, None, b.dim(), &[a.sin(), -a.cos(), c[0], c[1], c[2], c[3], (len as usize).clamp(1, 2000) as f32, pc("fade"), pc("opacity")]))
        }
        "fx.oil" => {
            let (r, sh, a) = (p.f("size") * s, pc("sharp"), p.f("light").to_radians());
            let q = brush(g, &brush(g, b, r, sh), r * 0.6, sh);
            let h = g.map("fx.oil1", "let i = i32(x); let j = i32(y); let gx = nada(cl(i + 2, j)) - nada(cl(i - 2, j)); let gy = nada(cl(i, j + 2)) - nada(cl(i, j - 2)); let t = at2(-gx, gy + 1e-5) * sm(0.005, 0.05, hyp(gx, gy)); let u = rot2(x - 0.5, y - 0.5, -t); return vec4<f32>(noise3(u.x / P[0], u.y / P[1], 0.0, 7u) * 0.6 + nada(q) * 0.8);", &q, None, b.dim(), &[(r * 2.2).max(2.), (r * 0.32).max(0.9)]);
            Some(g.map("fx.oil2", "if (q.w <= 0.0) { return q; } let i = i32(x); let j = i32(y); let k = ((acl(i + 1, j).x - acl(i - 1, j).x) * P[0] + (acl(i, j + 1).x - acl(i, j - 1).x) * P[1]) * P[2] * 0.5; let v = clamp(sat3(unmul(q).xyz, P[3]) * (1.0 - clamp(k, -0.5, 0.5)), vec3<f32>(0.0), vec3<f32>(1.0)); return vec4<f32>(v * q.w, q.w);", &q, Some(&h), b.dim(), &[a.cos(), a.sin(), pc("relief").max(0.), pc("sat")]))
        }
        "fx.cartoon" => {
            let (ew, i) = ((p.f("width") * s).max(0.4), p.c("ink"));
            let q = brush(g, b, p.f("smooth") * s, 0.5);
            let t = g.map("fx.cartoon1", "var l = 1.0; if (q.w > 0.0) { l = luma(q) / q.w; } return vec4<f32>(l, l, l, 1.0);", b, None, b.dim(), &[]);
            let d = g.map("fx.cartoon2", "return q - aat(i32(x), i32(y)) * 0.985;", &g.gauss(&t, ew, ew, true), Some(&g.gauss(&t, ew * 1.6, ew * 1.6, true)), b.dim(), &[]);
            Some(g.map("fx.cartoon3", "if (q.w <= 0.0) { return q; } let u = unmul(q).xyz; let l = clamp(lum3(u), 1e-3, 1.0); let t = l * P[0]; let f = floor(t) + sm(0.5 - P[1] * 0.5 - 0.02, 0.5 + P[1] * 0.5 + 0.02, fract(t)); let k = clamp(f / P[0], 0.0, 1.0) / l; let v = sat3(min(u * k, vec3<f32>(1.0)), P[3]); let e = min(sm(0.004, -0.028, aat(i32(x), i32(y)).x) * P[2], 1.0); return vec4<f32>(clamp(mix(v, vec3<f32>(P[4], P[5], P[6]), e), vec3<f32>(0.0), vec3<f32>(1.0)) * q.w, q.w);",
                &q, Some(&d), b.dim(), &[p.f("levels").round().max(2.), pc("soft"), pc("edge"), pc("sat"), i[0], i[1], i[2]]))
        }
        "fx.bilateral" => {
            let (r, th) = ((p.f("radius") * s).clamp(1., 40.), pc("threshold"));
            Some(g.map("fx.bilateral", "var a = vec4<f32>(0.0); var w = 0.0; for (var j = -5; j <= 5; j++) { for (var i = -5; i <= 5; i++) { let t = cl(i32(x + f32(i) * P[0]), i32(y + f32(j) * P[0])); let e = t.xyz - q.xyz; let k = exp(-f32(i * i + j * j) / 14.0 - dot(e, e) / P[1]); a += t * k; w += k; } } return a / w;", b, None, b.dim(), &[(r / 5.).max(1.), th * th]))
        }
        "fx.energy" => {
            // Garis dari mask digambar CPU.
            if p.i("source") == 1 && cx.layer.masks().any(|g| g.enabled) { return None }
            let (core, glow, kk) = (p.f("core") * s, p.f("glow") * s, p.f("intensity"));
            let fl = 1. - pc("flicker") * (0.5 + 0.5 * bm_core::noise::noise1(lt * p.n("speed") * 8., 91) as f32).clamp(0., 1.);
            let (dist, dsz, ev) = (p.f("distort") * s, (p.f("dsize") * s).max(1.), (lt * p.n("speed")) as f32);
            let b = &g.pad(b, pad_for(core + glow * 2. + dist));
            let r = core.max(1.) * 0.5;
            let line = g.map("fx.energy1", "return vec4<f32>(pow(max(1.0 - abs(q.w * 2.0 - 1.0), 0.0), 1.5));", &g.gauss(b, r, r, false), None, b.dim(), &[]);
            let m = if dist < 0.05 { line } else {
                g.map("fx.energy2", "let u = (x + P[2]) / P[0]; let v = (y + P[3]) / P[0]; let sd = u32(P[5]); return smp(x + fbm7(u, v, P[4], 3, sd) * P[1], y + fbm7(u + 31.7, v, P[4], 3, sd + 9u) * P[1]);", &line, None, b.dim(), &[dsz, dist, b.ox as f32, b.oy as f32, ev, p.n("seed") as u32 as f32])
            };
            let gl = |k: f32| { let r = (glow * k * 0.5).max(0.01); g.gauss(&m, r, r, false) };
            let h = g.map("fx.energy3", "return vec4<f32>(q.x * P[0] + aat(i32(x), i32(y)).x * P[1]);", &gl(0.12), Some(&gl(0.35)), b.dim(), &[2.2, 3.2]);
            let h = g.map("fx.energy3", "return vec4<f32>(q.x * P[0] + aat(i32(x), i32(y)).x * P[1]);", &h, Some(&gl(1.)), b.dim(), &[1., 6.]);
            let h = g.map("fx.energy4", "return vec4<f32>(q.x * P[0], aat(i32(x), i32(y)).x * P[1], 0.0, 0.0);", &h, Some(&m), b.dim(), &[kk * fl, fl.max(0.4)]);
            let (c, w) = (p.c("color"), p.c("core_color"));
            Some(g.map("fx.energy5", "let v = aat(i32(x), i32(y)); var d = q; if (P[6] > 0.5) { d = vec4<f32>(0.0); } return tambah(d, 1.0 - exp(-pow(vec3<f32>(P[0], P[1], P[2]), vec3<f32>(1.6)) * v.x * 1.5) * (1.0 - min(vec3<f32>(P[3], P[4], P[5]) * v.y, vec3<f32>(1.0))));", b, Some(&h), b.dim(), &[c[0], c[1], c[2], w[0], w[1], w[2], p.b("only") as u32 as f32]))
        }
        _ => None,
    }
}
