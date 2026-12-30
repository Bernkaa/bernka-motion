//! Versi GPU alat Look Designer. Rumusnya sama dengan `fx5.rs` dan `fx8.rs`.
use super::*;

pub const LOOKS: &[&str] = &[
    "fx.gradexp", "fx.spotexp", "fx.shadhigh", "fx.diffusion", "fx.edgesoft", "fx.tiltshift", "fx.haze", "fx.twotone", "fx.wheels", "fx.duotone", "fx.scurve", "fx.photofilter",
    "fx.halation", "fx.bleach", "fx.strip", "fx.net", "fx.selective", "fx.input",
];
pub(super) fn apply(g: &Gpu, b: &GImg, p: &Params, cx: &Ctx) -> Option<GImg> {
    let (s, k) = (b.scale, p.group.kind.as_str());
    let pc = |k: &str| p.f(k) / 100.;
    let same = || Some(b.clone());
    let hot = |lo: f32, hi: f32| g.map("panas", "return q * sm(P[0], P[1], luma(q));", b, None, b.dim(), &[lo, hi]);
    macro_rules! rgb {
        ($n:literal, $f:literal, $v:expr) => { Some(g.map($n, concat!("if (q.w <= 0.0) { return q; } let c = q.xyz / max(q.w, 1e-5); var r = c; ", $f, " return vec4<f32>(max(r, vec3<f32>(0.0)) * q.w, q.w);"), b, None, b.dim(), &$v)) };
    }
    match k {
        "fx.gradexp" => {
            let (a, z, c) = (b.to_px(p.v2("p1")), b.to_px(p.v2("p2")), p.c("color"));
            let (dx, dy) = (z[0] - a[0], z[1] - a[1]);
            rgb!("fx.gradexp", "let t = ((x - P[0]) * P[2] + (y - P[1]) * P[3]) / P[4]; let k = 1.0 - sm(0.0, 1.0, select(t, abs(t), P[5] > 0.5)); if (k <= 0.0) { return q; }
                let d = stops(c, pow(2.0, P[6] * k)); let m = d * vec3<f32>(P[7], P[8], P[9]); let e = min(mix(1.0, lum3(d) / max(lum3(m), 1e-3), 0.7), 3.0); r = sat3(mix(d, m * e, P[10] * k), mix(1.0, P[11], k));",
                [a[0], a[1], dx, dy, (dx * dx + dy * dy).max(1e-3), (p.i("shape") == 1) as u32 as f32, p.f("exposure"), c[0], c[1], c[2], pc("tint"), pc("sat")])
        }
        "fx.spotexp" => {
            let (c, z) = (b.to_px(p.v2("center")), p.v2("size").map(|v| (v as f32 * s / 2.).max(0.5)));
            rgb!("fx.spotexp", "let u = rot2(x - P[0], y - P[1], -P[4]); let k = 1.0 - sm(1.0 - P[5], 1.0 + P[5] * 0.6 + 1e-3, hyp(u.x / P[2], u.y / P[3]));
                let d = stops(c, pow(2.0, mix(P[7], P[6], k))) * vec3<f32>(1.0 + P[9] * 0.25 * k, 1.0, 1.0 - P[9] * 0.25 * k); r = sat3(d, mix(P[8], 1.0, k));",
                [c[0], c[1], z[0], z[1], p.f("angle").to_radians(), pc("feather"), p.f("exposure"), p.f("outside"), pc("sat"), pc("temp")])
        }
        "fx.shadhigh" => {
            let r = p.f("radius") * s;
            let m = g.map("fx.shadhigh1", "var l = 0.0; if (q.w > 0.0) { l = luma(q) / q.w; } return vec4<f32>(l * q.w, 0.0, 0.0, q.w);", b, None, b.dim(), &[]);
            let m = g.gauss(&m, r, r, true);
            Some(g.map("fx.shadhigh2", "if (q.w <= 0.0) { return q; } let c = q.xyz / max(q.w, 1e-5); let e = aat(i32(x), i32(y)); var l = lum3(c); if (e.w > 1e-4) { l = clamp(e.x / e.w, 0.0, 1.0); }
                let ds = (1.0 - sm(0.0, P[2], l)) * P[0]; let dh = sm(1.0 - P[2], 1.0, l) * P[1]; let o = sat3(stops(c, pow(2.0, ds * 2.2 - dh * 1.8)), 1.0 + P[3] * (abs(ds) + abs(dh)));
                let r = (o - 0.5) * (1.0 + P[4] * (1.0 - abs(2.0 * l - 1.0))) + 0.5; return vec4<f32>(max(r, vec3<f32>(0.0)) * q.w, q.w);", b, Some(&m), b.dim(), &[pc("shadows"), pc("highlights"), 0.15 + 0.7 * pc("width"), pc("color"), pc("mid")]))
        }
        "fx.diffusion" => {
            let (r, th, c, from) = (p.f("size") * s, pc("threshold"), p.c("color"), p.i("from"));
            let src = match from { 0 => b.clone(), 1 => hot(th - 0.2, th + 0.3), _ => g.map("dingin", "return q * (1.0 - sm(P[0], P[1], luma(q)));", b, None, b.dim(), &[th - 0.3, th + 0.2]) };
            let (n, f) = (g.gauss(&src, r * 0.35, r * 0.35, true), g.gauss(&src, r, r, true));
            let sf = g.gauss(b, r * 0.12 + 0.3, r * 0.12 + 0.3, true);
            let mx = g.map("campur", "return mix(q, aat(i32(x), i32(y)), P[0]);", &n, Some(&f), b.dim(), &[if from == 2 { 0.6 } else { 0.65 }]);
            let q = g.map("campur", "return mix(q, aat(i32(x), i32(y)), P[0]);", b, Some(&sf), b.dim(), &[pc("soft")]);
            Some(g.map("fx.diffusion", "let m = aat(i32(x), i32(y)); if (P[4] > 0.5) { return mix(q, m, min(P[0] * 0.8, 1.0) * clamp(1.0 - luma(q), 0.0, 1.0)); }
                let v = tambah(q, m.xyz * P[0] * vec3<f32>(P[1], P[2], P[3])); return vec4<f32>(v.xyz, max(q.w, v.w * min(q.w, 1.0)));", &q, Some(&mx), b.dim(), &[pc("glow"), c[0], c[1], c[2], (from == 2) as u32 as f32]))
        }
        "fx.edgesoft" => {
            let (r, c) = (p.f("blur") * s, b.to_px(p.v2("center")));
            let h = cx.size.map(|v| v as f32 * s / 2.);
            let v = [c[0], c[1], h[0].hypot(h[1]).max(1.), pc("start"), (pc("start") + 0.7).max(pc("start") + 0.05), pc("chroma") * 14. * s];
            let (a, z) = (g.gauss(b, r * 0.4, r * 0.4, true), g.gauss(b, r, r, true));
            const HEAD: &str = "let dx = (x - P[0]) / P[2]; let dy = (y - P[1]) / P[2]; let k = sm(P[3], P[4], hyp(dx, dy)); if (k <= 0.0) { return q; } var e = P[5] * k; if (e < 0.05) { e = 0.0; } let hx = max(f32(H.s.x) - 0.5, 0.5); let hy = max(f32(H.s.y) - 0.5, 0.5);
                let u = vec3<f32>(clamp(x + dx * e, 0.5, hx), clamp(x, 0.5, hx), clamp(x - dx * e, 0.5, hx)); let w = vec3<f32>(clamp(y + dy * e, 0.5, hy), clamp(y, 0.5, hy), clamp(y - dy * e, 0.5, hy));
                let a1 = asmp(u.x, w.x); let a2 = asmp(u.y, w.y); let a3 = asmp(u.z, w.z); let m = vec4<f32>(a1.x, a2.y, a3.z, a2.w);";
            let o = g.map("fx.edgesoft1", &format!("{HEAD} let n1 = smp(u.x, w.x); let n2 = smp(u.y, w.y); let n3 = smp(u.z, w.z); return mix(vec4<f32>(n1.x, n2.y, n3.z, n2.w), m, sat1(k * 2.0));"), b, Some(&a), b.dim(), &v);
            Some(g.map("fx.edgesoft2", &format!("{HEAD} return mix(q, m, sat1(k * 2.0 - 1.0));"), &o, Some(&z), b.dim(), &v))
        }
        "fx.tiltshift" => {
            let (c, r) = (b.to_px(p.v2("center")), p.f("blur") * s);
            let mut o = b.clone();
            for (i, m) in [0.25f32, 0.55, 1.].into_iter().enumerate() {
                let l = g.gauss(b, r * m, r * m, true);
                o = g.map("fx.tiltshift", "let v = rot2(x - P[0], y - P[1], -P[2]).y; let k = sm(0.0, 1.0, (abs(v) - P[3]) / P[4]) * 3.0; return mix(q, aat(i32(x), i32(y)), sat1(k - P[5]));", &o, Some(&l), b.dim(), &[c[0], c[1], p.f("angle").to_radians(), p.f("width") * s / 2., (p.f("feather") * s).max(1.), i as f32]);
            }
            let st = pc("sat");
            if st == 1. { return Some(o) }
            Some(g.map("jenuh", "if (q.w <= 0.0) { return q; } let r = sat3(q.xyz / max(q.w, 1e-5), P[0]); return vec4<f32>(r * q.w, q.w);", &o, None, b.dim(), &[st]))
        }
        "fx.haze" => {
            let (c, o) = (b.to_px(p.v2("source")), p.c("color"));
            let d = (cx.size[0].hypot(cx.size[1]) as f32 * s * pc("spread")).max(1.);
            Some(g.map("fx.haze", "let e = hyp(x - P[0], y - P[1]) / P[2]; let k = exp(-e * e * 2.2) * P[3]; let co = vec3<f32>(P[5], P[6], P[7]); let l = tambah(vec4<f32>(q.xyz, 1.0), min(co * k, vec3<f32>(1.0)) * q.w); let v = P[4] * P[3] * 0.35 * q.w; return vec4<f32>(mix(l.xyz, co * q.w, v), q.w);",
                b, None, b.dim(), &[c[0], c[1], d, pc("amount"), pc("lift"), o[0], o[1], o[2]]))
        }
        "fx.twotone" => {
            let c = p.c("color");
            let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            rgb!("fx.twotone", "let h = hsvof(c); let l = clamp(lum3(c), 0.0, 1.0); let sk = (1.0 - sm(0.04, 0.14, hdist(h.x, 0.066))) * sm(0.08, 0.25, h.y) * sm(0.1, 0.35, h.z);
                var v = hsl_of(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0))); let hh = v.x; var n = hh; if (sk > 0.0) { n = wrap1(hh + (wrap1(0.066 - hh + 0.5) - 0.5) * P[6] * sk * 0.7); }
                let cool = 1.0 - sm(0.1, 0.24, hdist(hh, 0.56)); v.x = wrap1(n + (wrap1(P[9] - hh + 0.5) - 0.5) * P[5] * cool * 0.8); r = hslpas(v);
                let sh = (1.0 - sm(0.05, 0.95, l)) * (1.0 - sk * 0.85); r += (vec3<f32>(P[10], P[11], P[12]) - P[13]) * P[1] * sh * 1.1;
                let w = clamp(r, vec3<f32>(0.0), vec3<f32>(1.0)); r = sat3(mix(w, lengkung(w), P[2]), (1.0 - P[3] * 0.6) * (1.0 + P[2] * 0.15)); r = mix(r, pow(min(r * 1.1, vec3<f32>(1.0)), vec3<f32>(1.1)), P[3] * 0.4);
                r *= vec3<f32>(1.0 + P[7] * 0.18 + P[8] * 0.08, 1.0 - P[8] * 0.14, 1.0 - P[7] * 0.18 + P[8] * 0.08); r = mix(c, r * (1.0 - P[4] * 0.25) + P[4] * 0.12, P[0]);",
                [pc("amount"), pc("tint"), pc("punch"), pc("bleach"), pc("fade"), pc("squeeze"), pc("skin"), pc("warm"), pc("magenta"), crate::fx5::hsv([c[0], c[1], c[2]])[0], c[0], c[1], c[2], l])
        }
        "fx.wheels" => {
            let w = |s: &str| { let c = p.c(s); let m = (c[0] + c[1] + c[2]) / 3.; [0, 1, 2].map(|i| (c[i] - m) * 1.1) };
            let mut v = [w("shadow"), w("mid"), w("high"), w("master")].concat();
            v.extend([pc("l_shadow"), pc("l_mid"), pc("l_high"), pc("sat"), (pc("range") * 2.).min(1.), (pc("range2") * 2. - 1.).max(0.)]);
            rgb!("fx.wheels", "let l = clamp(lum3(c), 0.0, 1.0); let ks = 1.0 - sm(0.0, P[16], l); let kh = sm(P[17], 1.0, l); let km = max(1.0 - ks - kh, 0.0); let e = P[12] * 0.35 * ks + P[13] * 0.5 * km + P[14] * 0.5 * kh;
                let v = c * (1.0 + vec3<f32>(P[9], P[10], P[11]) * 0.8) + vec3<f32>(P[0], P[1], P[2]) * 0.45 * ks + vec3<f32>(P[3], P[4], P[5]) * 0.5 * km + vec3<f32>(P[6], P[7], P[8]) * 0.5 * kh; r = sat3(v * pow(2.0, e * 2.0) + min(e, 0.0) * 0.02, P[15]);", v)
        }
        "fx.duotone" => {
            let (d, l) = (p.c("dark"), p.c("light"));
            let e = (0.5f32).ln() / (1. - pc("balance")).clamp(0.02, 0.98).ln();
            rgb!("fx.duotone", "let a = pow(clamp(lum3(c), 0.0, 1.0), P[6]); let v = mix(a, a * a * (3.0 - 2.0 * a), P[7]); r = mix(c, mix(vec3<f32>(P[0], P[1], P[2]), vec3<f32>(P[3], P[4], P[5]), v), P[8]);", [d[0], d[1], d[2], l[0], l[1], l[2], e, pc("contrast"), pc("amount")])
        }
        "fx.scurve" => rgb!("fx.scurve", "let u = min(clamp(c, vec3<f32>(0.0), vec3<f32>(2.0)) * 512.0, vec3<f32>(1023.0)); let i = vec3<i32>(u); let f = u - vec3<f32>(i); r = vec3<f32>(mix(P[i.x], P[i.x + 1], f.x), mix(P[i.y], P[i.y + 1], f.y), mix(P[i.z], P[i.z + 1], f.z));", crate::fx5::scurve_lut(p)),
        "fx.photofilter" => {
            let c = crate::fx5::filter_color(p);
            rgb!("fx.photofilter", "let m = mix(c, c * vec3<f32>(P[0], P[1], P[2]), P[3]); r = m; if (P[4] > 0.5) { r = m + (lum3(c) - lum3(m)); }", [c[0], c[1], c[2], pc("density"), p.b("keep") as u32 as f32])
        }
        "fx.halation" => {
            let (th, r, an, a, z) = (pc("threshold"), p.f("size") * s, pc("aniso"), p.c("inner"), p.c("outer"));
            let h = hot(th - 0.15, (th + 0.2).min(1.));
            let (n, f) = (g.gauss(&h, r * 0.3 * (1. + an * 2.), r * 0.3, true), g.gauss(&h, r * (1. + an * 3.), r, true));
            let m = g.map("fx.halation1", "return vec4<f32>(luma(q) * 0.9, luma(aat(i32(x), i32(y))), 0.0, 1.0) * P[0];", &n, Some(&f), b.dim(), &[pc("amount")]);
            Some(g.map("fx.halation2", "let m = aat(i32(x), i32(y)); let l = (vec3<f32>(P[0], P[1], P[2]) * m.x + vec3<f32>(P[3], P[4], P[5]) * m.y) * clamp(1.0 - luma(q) * 0.85, 0.0, 1.0); if (P[6] > 0.5) { return vec4<f32>(min(l, vec3<f32>(1.0)), q.w); } return vec4<f32>(tambah(q, l).xyz, q.w);",
                b, Some(&m), b.dim(), &[a[0], a[1], a[2], z[0], z[1], z[2], p.b("only") as u32 as f32]))
        }
        "fx.bleach" => rgb!("fx.bleach", "let l = clamp(lum3(c), 0.0, 1.0); let v = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)); var o = 1.0 - 2.0 * (1.0 - v) * (1.0 - l); if (l < 0.5) { o = 2.0 * v * l; } r = mix(c, sat3(o, P[1]), P[0]) * P[2];", [pc("amount"), pc("sat"), 2f32.powf(pc("bright"))]),
        "fx.strip" => rgb!("fx.strip", "let l = lum3(c); let t = i32(P[0]); var o: vec3<f32>;
            if (t == 0) { let e = clamp(c.y * 0.6 + c.z * 0.4, 0.0, 1.0); o = vec3<f32>(lengkung(vec3<f32>(mix(c.x, l, 0.05))).x * 0.95 + 0.03, e * 0.92 + c.x * 0.06, mix(e, l, 0.12) * 0.9 + 0.04); }
            else if (t == 1) { let v = (c - (vec3<f32>(c.x + c.y + c.z) - c) * 0.13) * 1.35; o = mix(v, lengkung(v), 0.45); }
            else if (t == 2) { let e = lengkung(c); o = vec3<f32>(e.x * 1.05, mix(c.y, e.y, 0.6) + 0.02, 0.18 + c.z * 0.62); }
            else if (t == 3) { let e = lengkung(vec3<f32>(clamp(c.z * 0.75 + c.y * 0.25, 0.0, 1.0))).x * 0.92 + 0.02; o = vec3<f32>(1.02, 0.97, 0.9) * e; }
            else if (t == 4) { o = sat3(c, 0.62) * vec3<f32>(0.82, 0.76, 0.66) + vec3<f32>(0.16, 0.12, 0.14); }
            else { let v = sat3(c, 0.88); let e = lengkung(v); o = vec3<f32>(e.x * 0.86 + 0.1, mix(v.y, e.y, 0.5) * 0.88 + 0.08, v.z * 0.74 + 0.13); }
            r = mix(c, o, P[1]);", [p.i("type") as f32, pc("amount")]),
        "fx.net" => {
            let (r, c) = (p.f("size") * s, p.c("color"));
            let m = g.gauss(b, r, r, true);
            Some(g.map("fx.net", "let l = luma(q); var k = P[0]; if (P[1] == 1.0) { k *= sm(0.35, 0.9, l); } if (P[1] == 2.0) { k *= 1.0 - sm(0.1, 0.6, l); } return mix(q, aat(i32(x), i32(y)) * vec4<f32>(P[2], P[3], P[4], 1.0), k * 0.75);", b, Some(&m), b.dim(), &[pc("amount"), p.i("on") as f32, c[0], c[1], c[2]]))
        }
        "fx.selective" => {
            let mut v = vec![0.085 + 0.08 * pc("soft")];
            for i in 0..6 { v.extend([p.f(&format!("h{i}")) / 360., pc(&format!("s{i}")), pc(&format!("l{i}"))]) }
            if v[1..].iter().all(|v| v.abs() < 1e-4) { return same() }
            rgb!("fx.selective", "let h = hsvof(c); var d = vec3<f32>(0.0); var n = 0.0; for (var i = 0; i < 6; i++) { let k = 1.0 - sm(0.0, P[0], hdist(h.x, f32(i) / 6.0)); n += k; d += vec3<f32>(P[1 + i * 3], P[2 + i * 3], P[3 + i * 3]) * k; } if (n <= 0.0) { return q; }
                d *= sm(0.02, 0.14, h.y) / max(n, 1.0); let v = hsl_of(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0))); r = hslpas(vec3<f32>(wrap1(v.x + d.x), v.y * (1.0 + d.y), v.z)) * pow(2.0, d.z * 1.5);", v)
        }
        "fx.input" => {
            let q = crate::fx8::input(p);
            let mut v = q.m.to_vec();
            v.extend([q.tone as f32, q.sat, q.amount]);
            v.extend(&q.lut);
            rgb!("fx.input", "let u = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)) * 1024.0; let i = min(vec3<i32>(u), vec3<i32>(1023)); let f = u - vec3<f32>(i); let d = vec3<f32>(mix(P[12 + i.x], P[13 + i.x], f.x), mix(P[12 + i.y], P[13 + i.y], f.y), mix(P[12 + i.z], P[13 + i.z], f.z));
                var v = vec3<f32>(dot(vec3<f32>(P[0], P[1], P[2]), d), dot(vec3<f32>(P[3], P[4], P[5]), d), dot(vec3<f32>(P[6], P[7], P[8]), d));
                if (P[9] < 0.5) { let e = v * 1.8; let a = max(vec3<f32>(dot(vec3<f32>(0.59719, 0.35458, 0.04823), e), dot(vec3<f32>(0.07600, 0.90834, 0.01566), e), dot(vec3<f32>(0.02840, 0.13383, 0.83777), e)), vec3<f32>(0.0));
                  let k = (a * (a + 0.0245786) - 0.000090537) / (a * (0.983729 * a + 0.4329510) + 0.238081); v = vec3<f32>(dot(vec3<f32>(1.60475, -0.53108, -0.07367), k), dot(vec3<f32>(-0.10208, 1.10813, -0.00605), k), dot(vec3<f32>(-0.00327, -0.07276, 1.07602), k)); }
                else if (P[9] < 1.5) { let e = max(v, vec3<f32>(0.0)); v = select(0.6 + 0.4 * (1.0 - exp(-(e - 0.6) / 0.4)), e, e < vec3<f32>(0.6)); }
                let l = lum3(v); v = clamp(l + (v - l) * P[10], vec3<f32>(0.0), vec3<f32>(1.0)); let o = select(1.055 * pow(max(v, vec3<f32>(1e-9)), vec3<f32>(1.0 / 2.4)) - 0.055, v * 12.92, v <= vec3<f32>(0.0031308)); r = mix(c, o, P[11]);", v)
        }
        _ => None,
    }
}
