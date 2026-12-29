//! Versi GPU efek unggulan. Rumusnya sama dengan `fx3.rs`, `fx4.rs`, dan `flare.rs`.
use super::*;
use crate::{flare, fx3, fx4};
use bm_core::noise::{hash, rnd};

/// Badan kernel yang menghitung cahaya `l` lalu menambahkannya ke sumber.
fn lit(s: &str) -> String {
    format!("{s} return tambah(q, l);")
}
fn canvas(g: &Gpu, b: &GImg, cx: &Ctx) -> GImg {
    let (w, h) = ((cx.size[0] as f32 * b.scale).round() as i32, (cx.size[1] as f32 * b.scale).round() as i32);
    let (x0, y0, x1, y1) = (b.ox.min(0), b.oy.min(0), (b.ox + b.w as i32).max(w), (b.oy + b.h as i32).max(h));
    g.window(b, Dim { w: (x1 - x0) as usize, h: (y1 - y0) as usize, ox: x0, oy: y0, scale: b.scale })
}
fn half(g: &Gpu, s: &GImg) -> GImg {
    let d = Dim { w: (s.w / 2).max(1), h: (s.h / 2).max(1), ox: 0, oy: 0, scale: s.scale / 2. };
    g.map("paruh", "let i = i32(x) * 2; let j = i32(y) * 2; return (at(i, j) + at(i + 1, j) + at(i, j + 1) + at(i + 1, j + 1)) * 0.25;", s, None, d, &[])
}
/// Bagian terang dalam ruang linear.
fn bright(g: &Gpu, b: &GImg, lo: f32, hi: f32) -> GImg {
    g.map("terang", "let k = sm(P[0], P[1], luma(q)); return vec4<f32>(pow(max(q.xyz, vec3<f32>(0.0)), vec3<f32>(2.2)) * k, q.w * k);", b, None, b.dim(), &[lo, hi])
}
fn black(g: &Gpu, b: &GImg) -> GImg {
    g.fill(b.dim(), [0.; 4])
}
pub(super) fn apply(g: &Gpu, b: &GImg, p: &Params, cx: &Ctx) -> Option<GImg> {
    let (s, k) = (b.scale, p.group.kind.as_str());
    let lt = cx.layer.local(cx.t);
    let pad_for = |v: f32| v.clamp(0., 1500.).ceil() as usize;
    let pc = |k: &str| p.f(k) / 100.;
    let same = || Some(b.clone());
    match k {
        "fx.flares" => {
            let b = canvas(g, b, cx);
            let (rec, dirt) = flare::kernel(p, cx, lt, s)?;
            let base = if p.b("only") { black(g, &b) } else { b.clone() };
            if rec[0] < 1. { return Some(base) }
            // Terlalu banyak sumber atau elemen: biarkan CPU supaya driver tidak kehabisan waktu.
            if rec[0] * rec[1] > 600. { return None }
            let u = rec[2];
            let mut v = vec![s, b.ox as f32, b.oy as f32];
            v.extend(rec);
            let mut f = g.map("fx.flares", flare::FIELD, &b, None, b.dim(), &v);
            if dirt > 0. {
                let r = b.w as f32 * 0.06;
                let h = g.gauss(&f, r, r, true);
                f = g.map("fx.flares2", flare::DIRT, &f, Some(&h), b.dim(), &[s, b.ox as f32, b.oy as f32, u, p.f("seed"), dirt]);
            }
            Some(g.map("fx.flares3", &lit("let l = 1.0 - exp(-aat(i32(x), i32(y)).xyz * 1.25);"), &base, Some(&f), b.dim(), &[]))
        }
        "fx.spectral" => {
            let (am, n) = (pc("amount"), p.i("samples").clamp(3, 48));
            if am == 0. { return same() }
            let c = b.to_px(p.v2("center"));
            Some(g.map("fx.spectral", "let dx = x - P[0]; let dy = y - P[1]; let u = P[2]; let n = i32(P[3]); let ty = i32(P[5]); var o = vec3<f32>(0.0); var s = vec3<f32>(0.0); var al = 0.0;
                for (var i = 0; i < n; i++) { let e = f32(i) / f32(n - 1); let t = (e - 0.5) * P[4] * 0.2; let z = (e - vec3<f32>(0.08, 0.5, 0.92)) / vec3<f32>(0.3, 0.26, 0.3); let w = exp(-z * z); var v = vec2<f32>(x, y);
                    if (ty == 0) { let h = hyp(dx, dy) / u * 2.0; let k = 1.0 + t * h * h * 2.0; v = vec2<f32>(P[0] + dx * k, P[1] + dy * k); } else if (ty == 1) { v = vec2<f32>(P[0] + dx * (1.0 + t), P[1] + dy * (1.0 + t)); }
                    else if (ty == 2) { v = vec2<f32>(x + sin(P[6]) * t * u * 0.35, y - cos(P[6]) * t * u * 0.35); } else { v = vec2<f32>(P[0], P[1]) + rot2(dx, dy, t * 1.5); }
                    let q2 = smpc(v.x, v.y); o += q2.xyz * w; s += w; al += q2.w; }
                let r = o / s; return vec4<f32>(r, min(max(al / f32(n), min(max(r.x, max(r.y, r.z)), 1.0)), 1.0));", b, None, b.dim(), &[c[0], c[1], b.w.max(b.h) as f32, n as f32, am, p.f("type").round(), p.f("angle").to_radians()]))
        }
        "fx.starglow" => {
            let (n, len, k, th) = (p.i("points").clamp(2, 16), p.f("length") * s, p.f("intensity"), pc("threshold"));
            if len < 1. || k <= 0. { return same() }
            let (rot, c1, c2) = (p.f("angle").to_radians(), p.c("color1"), p.c("color2"));
            let b = g.pad(b, pad_for(len));
            let mut src = bright(g, &b, th - 0.08, th + 0.12);
            let mut down = 1.;
            while src.w > 800 { src = half(g, &src); down *= 2.; }
            let len = len / down;
            let pass = ((len * 1.2).max(4.).log(4.).ceil() as i32).clamp(1, 6);
            let decay = (-4.2f32 / len).exp();
            let norm = k * 1.7 * (1. - decay) / (n as f32).sqrt();
            let mut acc = black(g, &src);
            for i in 0..n {
                let a = rot + i as f32 * std::f32::consts::TAU / n as f32;
                let (dx, dy) = (a.sin(), -a.cos());
                let mut q = src.clone();
                for m in 0..pass {
                    q = g.map("fx.starglow1", "var a = vec4<f32>(0.0); for (var j = 0; j < 4; j++) { let d = f32(j) * P[2]; let w = pow(P[3], d); if (w < 1e-3) { continue; } if (P[2] < 1.5) { a += smp(x - P[0] * d, y - P[1] * d) * w; } else { a += at(i32(x) - i32(round(P[0] * d)), i32(y) - i32(round(P[1] * d))) * w; } } return a;", &q, None, q.dim(), &[dx, dy, 4f32.powi(m), decay]);
                }
                acc = g.map("fx.starglow2", "let v = aat(i32(x), i32(y)).xyz; let m = (v.x + v.y + v.z) / 3.0 * P[0]; let t = exp(-m * 5.0); return vec4<f32>(q.xyz + mix(v * P[0], m * mix(vec3<f32>(P[2], P[3], P[4]), vec3<f32>(P[5], P[6], P[7]), t) * 1.6, vec3<f32>(P[1])), 0.0);", &acc, Some(&q), acc.dim(), &[norm, pc("colorize"), c1[0], c1[1], c1[2], c2[0], c2[1], c2[2]]);
            }
            let base = if p.b("only") { black(g, &b) } else { b.clone() };
            Some(g.map("fx.starglow3", &lit("let l = pow(max(1.0 - exp(-asmp(x / P[0], y / P[0]).xyz), vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));"), &base, Some(&acc), b.dim(), &[down]))
        }
        "fx.edgerays" => {
            let (len, k, src, th) = (pc("length"), p.f("intensity"), p.i("from"), pc("threshold"));
            if len <= 0. || k <= 0. { return same() }
            let mut e = g.map("fx.edgerays1", "let i = i32(x); let j = i32(y); var m = q.w; var u = q.xyz;
                if (P[0] < 0.5) { let a = abs(cl(i + 1, j) - cl(i - 1, j)); let c = abs(cl(i, j + 1) - cl(i, j - 1)); m = sm(P[1] * 0.5, P[1] * 0.5 + 0.25, hyp(max(max(a.x, a.y), max(a.z, a.w)), max(max(c.x, c.y), max(c.z, c.w)))); u = max(unmul(q).xyz, vec3<f32>(0.15)); }
                else if (P[0] < 1.5) { m = sm(P[1], P[1] + 0.2, luma(q)); } return vec4<f32>(u * m, m);", b, None, b.dim(), &[src as f32, th]);
            let c = b.to_px(p.v2("center"));
            let mut down = 1.;
            while e.w > 1100 { e = half(g, &e); down *= 2.; }
            let c = c.map(|v| v / down);
            let mut st = (1. - len * 0.9).max(0.02).powf(1. / 128.);
            for _ in 0..7 {
                e = g.map("fx.edgerays2", "return (smp(x, y) + smp(P[0] + (x - P[0]) * P[2], P[1] + (y - P[1]) * P[2]) * 0.985) * 0.5;", &e, None, e.dim(), &[c[0], c[1], st]);
                st *= st;
            }
            let t = if p.b("tint") { p.c("color") } else { [-1.; 4] };
            Some(g.map("fx.edgerays3", &lit("let u = x / P[0]; let v = y / P[0]; var l = asmp(u, v).xyz; if (P[3] > 0.0) { let t = at2(v - P[2], u - P[1]); l *= max(1.0 + P[3] * 1.6 * noise3(cos(t) * 14.0, sin(t) * 14.0, P[4], 71u), 0.0); }
                l *= P[5]; if (P[6] >= 0.0) { l = vec3<f32>(P[6], P[7], P[8]) * ((l.x + l.y + l.z) / 3.0); } l = 1.0 - exp(-l);"), b, Some(&e), b.dim(), &[down, c[0], c[1], pc("shimmer"), lt as f32 * p.f("speed"), k * if src == 0 { 3. } else { 1. }, t[0], t[1], t[2]]))
        }
        "fx.leak" => {
            let b = canvas(g, b, cx);
            let m = fx4::leak_map((lt * p.n("speed")) as f32, p.n("seed") as u32, &[p.c("color1"), p.c("color2"), p.c("color3")]).0;
            let m = g.data(Dim::of(&m), bytes(&m.px));
            let (z0, z1) = (b.to_px([0., 0.]), b.to_px(cx.size));
            let base = if p.b("over") { b.clone() } else { black(g, &b) };
            Some(g.map("fx.leak", &lit("let u = clamp((x - P[0]) / P[2] * 160.0 + 1.5, 0.5, 162.5); let v = clamp((y - P[1]) / P[3] * 90.0 + 1.5, 0.5, 92.5); let l = pow(max(1.0 - exp(-asmp(u, v).xyz * P[4] * 1.6), vec3<f32>(0.0)), vec3<f32>(0.7));"), &base, Some(&m), b.dim(), &[z0[0], z0[1], (z1[0] - z0[0]).max(1.), (z1[1] - z0[1]).max(1.), pc("intensity")]))
        }
        "fx.lighttrans" => {
            let (t, k, c, ty) = (pc("done").clamp(0., 1.), pc("intensity"), p.c("color"), p.i("type"));
            if t <= 0. { return same() }
            if t >= 1. { return Some(black(g, b)) }
            let bell = (t * std::f32::consts::PI).sin();
            let m = (ty == 1).then(|| { let r = (40. * s * bell).max(0.3); let th = 0.8 - t * 0.9; g.gauss(&bright(g, b, th - 0.08, th + 0.12), r, r, true) });
            Some(g.map("fx.lighttrans", "let ty = i32(P[0]); let t = P[1]; let k = P[2]; let c = vec3<f32>(P[3], P[4], P[5]); let u = x / f32(H.s.x); let v = y / f32(H.s.y); var a = 1.0; var l = vec3<f32>(0.0);
                if (ty == 0) { a = 1.0 - sm(0.3, 0.45, t); l = min(c * pow(sm(0.0, 0.35, t) * (1.0 - sm(0.45, 1.0, t)), 0.8) * 1.6 * k, vec3<f32>(1.0)); }
                else if (ty == 1) { a = 1.0 - sm(0.45, 1.0, t); l = pow(max(1.0 - exp(-aat(i32(x), i32(y)).xyz * 3.0 * P[6] * k), vec3<f32>(0.0)), vec3<f32>(0.6)) * sqrt(a); }
                else if (ty == 2) { var n = 0.0; var w = 0.0; var h = 1.0; var f = 1.0; for (var i = 0; i < 5; i++) { n += noise3(u * 3.2 * f32(H.s.x) / f32(H.s.y) * f, v * 3.2 * f, P[7] + f32(i) * 7.3, u32(P[8]) + u32(i)) * h; w += h; h *= 0.5; f *= 2.03; }
                    let d = n / w * 0.5 + 0.5 - (t * 1.25 - 0.12); a = sm(-0.005, 0.012, d); let e = exp(-max(d - 0.02, 0.0) * 20.0) * sm(-0.1, 0.0, d) * k * sm(0.0, 0.08, t); l = min(c * vec3<f32>(e * 1.6, e * e * 1.5, e * e * e * 1.4), vec3<f32>(1.0)); }
                else { let d = u * 0.85 + v * 0.15 - (t * 1.5 - 0.25); a = sm(-0.02, 0.02, d); let z = min(abs(d) / 0.09, 30.0); l = min(c * (exp(-z * z) * k + exp(-abs(d) * 7.0) * 0.4 * k), vec3<f32>(1.0)); }
                return tambah(q * a, l);", b, m.as_ref(), b.dim(), &[ty as f32, t, k, c[0], c[1], c[2], bell, lt as f32 * 0.5, p.f("seed")]))
        }
        "fx.deepglow" => {
            let (r, k, th, fall) = (p.f("radius") * s, p.f("intensity"), pc("threshold"), p.f("falloff").max(0.05));
            if k <= 0. || r < 0.5 { return same() }
            let ch = pc("chroma");
            let b = g.pad(b, pad_for(r * 1.6));
            let src = bright(g, &b, th - 0.12, th + 0.12);
            let (mut acc, mut w) = (black(g, &b), 0.);
            for i in 0..7 {
                let u = i as f32 / 6.;
                let sg = r * 0.5f32.powi(6 - i) * 0.5;
                let wt = (0.03 + 1. - u).powf(fall * 1.6);
                w += wt;
                let f = [1. + ch * (u - 0.35), 1., 1. - ch * (u - 0.35)].map(|v| v.max(0.) * wt);
                let h = if sg > 0.3 { g.gauss(&src, sg, sg, false) } else { src.clone() };
                acc = g.map("fx.deepglow1", "return vec4<f32>(q.xyz + aat(i32(x), i32(y)).xyz * vec3<f32>(P[0], P[1], P[2]), 0.0);", &acc, Some(&h), b.dim(), &f);
            }
            let c = if p.b("tint") { p.c("color") } else { [-1.; 4] };
            Some(g.map("fx.deepglow2", &lit("var l = aat(i32(x), i32(y)).xyz * P[0]; if (P[1] >= 0.0) { l = vec3<f32>(P[1], P[2], P[3]) * lum3(l); } l = pow(max(1.0 - exp(-l), vec3<f32>(0.0)), vec3<f32>(1.0 / 2.2));"), &b, Some(&acc), b.dim(), &[k * 3. / w, c[0], c[1], c[2]]))
        }
        "fx.twitch" => {
            let (sp, sd) = (p.n("speed").max(0.01), p.n("seed") as u64);
            let (i, u) = if p.i("trigger") == 1 { let Some((i, d)) = fx4::beat(cx) else { return same() }; (i as i64, (d * sp) as f32) } else { let i = (lt * sp).floor() as i64; (i, (lt * sp - i as f64) as f32) };
            let id = hash(sd ^ (i as u64).wrapping_mul(0x1234_5677));
            let e = if (rnd(id, 0) as f32) < pc("chance") { (1. - u / p.f("decay").clamp(0.05, 1.)).max(0.).powi(2) * pc("amount") } else { 0. };
            if e <= 1e-3 { return same() }
            if p.n("slip") > 0. && e > 0.05 { return None }
            let r = |k: u64| rnd(id, k) as f32 * 2. - 1.;
            let (ax, tint) = (p.i("axis"), pc("tint") * e);
            let tc: [f32; 3] = std::array::from_fn(|k| 1. + tint * (rnd(id, 9 + k as u64) as f32 * 1.6 - 0.8));
            let (dx, dy, z, a) = (if ax == 2 { 0. } else { r(1) * p.f("slide") * s * e }, if ax == 1 { 0. } else { r(2) * p.f("slide") * s * e }, 1. + rnd(id, 3) as f32 * pc("zoom") * e, r(4) * p.f("rotate").to_radians() * e);
            let (bl, li, ca) = (p.f("blur") * s * e * rnd(id, 5) as f32, 1. + r(6) * pc("light") * e, r(7) * p.f("split") * s * e);
            let m = pad_for(dx.abs().max(dy.abs()) + ca.abs() + (z - 1.) * b.w.max(b.h) as f32 * 0.5 + bl);
            let c = [b.w as f32 / 2. + m as f32, b.h as f32 / 2. + m as f32];
            let mut b = g.pad(b, m);
            if bl > 0.3 { b = g.gauss(&b, bl, bl * 0.3, false) }
            Some(g.map("fx.twitch", "let w = rot2(x - P[0] - P[2], y - P[1] - P[3], -P[5]) / P[4]; let r = smp(P[0] + w.x + P[6], P[1] + w.y); let c = smp(P[0] + w.x, P[1] + w.y); let l = smp(P[0] + w.x - P[6], P[1] + w.y); let a = max(r.w, max(c.w, l.w));
                return vec4<f32>(clamp(vec3<f32>(r.x, c.y, l.z) * P[7] * vec3<f32>(P[8], P[9], P[10]), vec3<f32>(0.0), vec3<f32>(a)), a);", &b, None, b.dim(), &[c[0], c[1], dx, dy, z, a, ca, li, tc[0], tc[1], tc[2]]))
        }
        "fx.film" => film(g, b, p, lt),
        "fx.emitter" => {
            let b = canvas(g, b, cx);
            let d = fx4::emit(p, cx, s, [b.ox, b.oy]);
            let base = if p.b("over") { b.clone() } else { black(g, &b) };
            particles(g, &base, &d)
        }
        _ => None,
    }
}
fn film(g: &Gpu, b: &GImg, p: &Params, lt: f64) -> Option<GImg> {
    let pc = |k: &str| p.f(k) / 100.;
    let s = b.scale;
    let (con, sat, sh, hi, fade) = fx3::LOOKS[p.i("look").min(fx3::LOOKS.len() - 1)];
    let (hal, ca, eb, dif, stk, lk) = (pc("halation"), pc("chroma"), pc("edge"), pc("diffusion"), pc("streak"), pc("leak"));
    // Bagian terang dengan ambang tertentu, tetap dalam warna aslinya.
    let hot = |b: &GImg, lo: f32, hi: f32, base: f32| g.map("fx.film0", "return q * (P[2] + (1.0 - P[2]) * sm(P[0], P[1], luma(q)));", b, None, b.dim(), &[lo, hi, base]);
    let halo = (hal > 0.).then(|| g.gauss(&hot(b, 0.7, 1., 0.), 9. * s, 9. * s, true));
    let mut o = if ca > 0. { g.map("fx.film1", "let c = vec2<f32>(f32(H.s.x), f32(H.s.y)) / 2.0; let d = (vec2<f32>(x, y) - c) * P[0] * 0.02; return vec4<f32>(smpc(x + d.x, y + d.y).x, q.y, smpc(x - d.x, y - d.y).z, q.w);", b, None, b.dim(), &[ca]) } else { b.clone() };
    let soft = (eb > 0.).then(|| g.gauss(&o, 9. * s * eb + 0.3, 9. * s * eb + 0.3, true));
    let mist = (dif > 0.).then(|| g.gauss(&hot(&o, 0.3, 0.95, 0.25), 26. * s, 26. * s, true));
    let anam = (stk > 0.).then(|| g.gauss(&hot(&o, 0.8, 1., 0.), 170. * s, 1.6 * s, true));
    // Setiap langkah bekerja pada warna lurus, alpha tidak berubah.
    const HEAD: &str = "if (q.w <= 0.0) { return q; } var c = q.xyz / q.w; let n = vec2<f32>(x / f32(H.s.x), y / f32(H.s.y)) * 2.0 - 1.0; ";
    const TAIL: &str = " return vec4<f32>(c * q.w, q.w);";
    let run = |n: &'static str, f: &str, o: &GImg, a: Option<&GImg>, v: &[f32]| g.map(n, &format!("{HEAD}{f}{TAIL}"), o, a, o.dim(), v);
    if let Some(h) = &soft { o = run("fx.film2", "c = mix(c, unmul(aat(i32(x), i32(y))).xyz, sm(0.45, 1.3, hyp(n.x, n.y)));", &o, Some(h), &[]) }
    o = run("fx.film3", "c = pow(max(c * P[0], vec3<f32>(0.0)) / 0.435, vec3<f32>(P[1])) * 0.435; if (P[2] != 1.0) { let l = lum3(c); c = max(l + (c - l) * P[2], vec3<f32>(0.0)); }", &o, None, &[2f32.powf(p.f("exposure")), 1. + pc("contrast"), 1. + pc("saturation")]);
    const ADD: &str = "c = c + v - min(c, vec3<f32>(1.0)) * v;";
    if let Some(h) = &mist { o = run("fx.film4", &format!("let v = aat(i32(x), i32(y)).xyz * P[0] * 0.75; {ADD}"), &o, Some(h), &[dif]) }
    if let Some(h) = &anam { o = run("fx.film5", &format!("let h = aat(i32(x), i32(y)); let v = 1.0 - exp(-(h.x + h.y + h.z) * P[0] * 1.4 * vec3<f32>(0.35, 0.6, 1.0)); {ADD}"), &o, Some(h), &[stk]) }
    if lk > 0. {
        let m = fx4::leak_map(lt as f32, 3, &[[1., 0.35, 0.08, 1.], [1., 0.65, 0.2, 1.], [0.9, 0.12, 0.3, 1.]]).0;
        let m = g.data(Dim::of(&m), bytes(&m.px));
        o = run("fx.film6", &format!("let v = 1.0 - exp(-asmp((n.x * 0.5 + 0.5) * 160.0 + 1.5, (n.y * 0.5 + 0.5) * 90.0 + 1.5).xyz * P[0] * 1.4); {ADD}"), &o, Some(&m), &[lk]);
    }
    let none = black(g, &GImg { w: 1, h: 1, ..b.clone() });
    let f = fx3::tick(lt, 24.) as f32 * 13.37;
    let v = [hal, con, sat, fade, sh[0], sh[1], sh[2], hi[0], hi[1], hi[2], pc("strength"), pc("vignette"), pc("grain") * 0.14, (p.f("grain_size") * s).max(0.5), f, b.ox as f32, b.oy as f32];
    Some(run("fx.film7", "if (P[0] > 0.0) { let h = aat(i32(x), i32(y)); let v = max(h.x, h.y) * P[0] * vec3<f32>(1.0, 0.28, 0.08); c = c + v - c * v; }
        let c0 = c; let w = clamp(c, vec3<f32>(0.0), vec3<f32>(1.2)); let t = min(w, vec3<f32>(1.0)); c = mix(w, t * t * (3.0 - 2.0 * t), vec3<f32>(P[1]));
        let l = lum3(c); c = l + (c - l) * P[2] + vec3<f32>(P[4], P[5], P[6]) * (1.0 - l) * (1.0 - l) + vec3<f32>(P[7], P[8], P[9]) * l; c = P[3] + c * (1.0 - P[3] * 1.4); c = mix(c0, c, vec3<f32>(P[10]));
        let xi = x - 0.5; let yi = y - 0.5; let cw = f32(H.s.x) / 2.0; let chh = f32(H.s.y) / 2.0;
        if (P[11] > 0.0) { c *= 1.0 - P[11] * sm(0.5, 1.5, hyp((xi - cw) / cw, (yi - chh) / chh)); }
        if (P[12] > 0.0) { let gx = (xi + P[15]) / P[13]; let gy = (yi + P[16]) / P[13]; let k = noise3(gx, gy, P[14], 5u) * 0.7 + noise3(gx * 2.1, gy * 2.1, P[14], 9u) * 0.5; let m = clamp(l, 0.0, 1.0); c += k * P[12] * (0.35 + 2.6 * m * (1.0 - m)); }
        c = max(c, vec3<f32>(0.0));", &o, Some(halo.as_ref().unwrap_or(&none)), &v))
}
const REC: usize = 14;
const TILE: usize = 16;
/// Partikel: tiap petak 16 piksel punya daftar gambar yang menyentuhnya, dalam urutan tumpukan.
fn particles(g: &Gpu, b: &GImg, d: &fx4::Draws) -> Option<GImg> {
    let (tw, th) = (b.w.div_ceil(TILE), b.h.div_ceil(TILE));
    let mut rec: Vec<[f32; REC]> = Vec::with_capacity(d.lines.len() + d.dots.len());
    let mut ext: Vec<[f32; 4]> = vec![];
    for (a, z, r, c) in &d.lines {
        rec.push([7., a[0], a[1], *r, z[0], z[1], c[3], c[0], c[1], c[2], 0., 0., 0., 0.]);
        ext.push([a[0].min(z[0]) - r - 1., a[1].min(z[1]) - r - 1., a[0].max(z[0]) + r + 1., a[1].max(z[1]) + r + 1.]);
    }
    for q in &d.dots {
        let (sn, cs) = q.rot.sin_cos();
        let e = match q.shape { 0 => q.r * 2., 4 | 5 => q.r * 8. + 1., _ => q.r * 1.45 + 1. };
        if q.a <= 0.002 { continue }
        rec.push([q.shape as f32, q.x, q.y, q.r, sn, cs, q.a, q.c[0], q.c[1], q.c[2], 0., 0., 0., 0.]);
        ext.push([q.x - e, q.y - e, q.x + e, q.y + e]);
    }
    // Semua tingkat resolusi tekstur ditumpuk ke bawah dalam satu gambar.
    let mut atlas: Vec<(usize, Arc<Buf>)> = vec![];
    let (mut aw, mut ah) = (1usize, 0usize);
    for (t, q) in &d.tex {
        if t.w == 0 || t.h == 0 { continue }
        let mips = fx4::chain(t);
        let first = atlas.len();
        for m in &mips { atlas.push((ah + 1, m.clone())); aw = aw.max(m.w + 2); ah += m.h + 2 }
        let m = t.w.max(t.h) as f32;
        for (c, r, rot, al, tint) in q {
            let lv = ((m / (2. * r).max(1.)).log2().floor().max(0.) as usize).min(mips.len() - 1);
            let (y0, q) = &atlas[first + lv];
            let (sn, cs) = rot.sin_cos();
            let t = tint.unwrap_or([1.; 3]);
            rec.push([6., c[0], c[1], *r, sn, cs, *al, t[0], t[1], t[2], *y0 as f32, q.w as f32, q.h as f32, q.w.max(q.h) as f32 / (2. * r).max(1e-3)]);
            let e = r * 1.45 + 1.;
            ext.push([c[0] - e, c[1] - e, c[0] + e, c[1] + e]);
        }
    }
    if rec.is_empty() { return Some(b.clone()) }
    let span = |e: &[f32; 4]| -> Option<[usize; 4]> {
        if !(e[2] >= 0. && e[3] >= 0. && e[0] < b.w as f32 && e[1] < b.h as f32) { return None }
        Some([e[0].max(0.) as usize / TILE, e[1].max(0.) as usize / TILE, (e[2] as usize).min(b.w - 1) / TILE, (e[3] as usize).min(b.h - 1) / TILE])
    };
    let sp: Vec<_> = ext.iter().map(span).collect();
    let mut at = vec![0u32; tw * th + 1];
    for q in sp.iter().flatten() { for y in q[1]..=q[3] { for x in q[0]..=q[2] { at[y * tw + x + 1] += 1 } } }
    // Tumpukan sangat tebal dikerjakan CPU supaya satu kiriman tidak melewati batas waktu driver.
    if at.iter().max().is_some_and(|m| *m > 6000) { return None }
    for i in 1..at.len() { at[i] += at[i - 1] }
    let total = *at.last()? as usize;
    if total > 6_000_000 || rec.len() * REC + total > 14_000_000 { return None }
    let mut ix = vec![0f32; total];
    let mut fill = at.clone();
    for (i, q) in sp.iter().enumerate() { let Some(q) = q else { continue }; for y in q[1]..=q[3] { for x in q[0]..=q[2] { let k = &mut fill[y * tw + x]; ix[*k as usize] = i as f32; *k += 1 } } }
    let mut v = Vec::with_capacity(4 + at.len() + ix.len() + rec.len() * REC);
    v.extend([tw as f32, d.add as u32 as f32, (4 + at.len()) as f32, (4 + at.len() + total) as f32]);
    v.extend(at.iter().map(|x| *x as f32));
    v.extend(ix);
    v.extend(rec.iter().flatten());
    let a = (!atlas.is_empty()).then(|| {
        let mut t = Buf::new(aw, ah, 1.);
        for (y0, m) in &atlas { for y in 0..m.h { t.px[(y0 + y) * aw + 1..(y0 + y) * aw + 1 + m.w].copy_from_slice(&m.px[y * m.w..(y + 1) * m.w]) } }
        g.data(Dim::of(&t), bytes(&t.px))
    });
    if (v.len() * 4) as u64 > g.dev.limits().max_storage_buffer_binding_size as u64 || !g.fits(aw, ah.max(1)) { return None }
    Some(g.map("fx.emitter", "let ti = i32(y) / 16 * i32(P[0]) + i32(x) / 16; let ad = P[1] > 0.5; let lo = i32(P[4 + ti]); let hi = i32(P[5 + ti]); let li = i32(P[2]); let rb = i32(P[3]); var o = q;
        for (var i = lo; i < hi; i++) {
          let b = rb + i32(P[li + i]) * 14; let k = i32(P[b]); let r = P[b + 3]; let dx = x - P[b + 1]; let dy = y - P[b + 2]; let c = vec3<f32>(P[b + 7], P[b + 8], P[b + 9]);
          if (k == 7) {
            let ex = P[b + 4] - P[b + 1]; let ey = P[b + 5] - P[b + 2]; let t = sat1((dx * ex + dy * ey) / max(ex * ex + ey * ey, 1e-6));
            let m = min(sat1(r - hyp(dx - ex * t, dy - ey * t) + 0.5), min(r * 2.0, 1.0)); if (m <= 0.0) { continue; }
            let s = vec4<f32>(c, P[b + 6]) * m; if (ad) { o = tambah(o, s.xyz); } else { o = over(s, o); } continue;
          }
          let u = dx * P[b + 5] + dy * P[b + 4]; let v = dy * P[b + 5] - dx * P[b + 4]; let a = P[b + 6];
          if (k == 6) {
            let kx = P[b + 13]; let sx = u * kx + P[b + 11] / 2.0; let sy = v * kx + P[b + 12] / 2.0;
            if (sx <= -0.5 || sy <= -0.5 || sx >= P[b + 11] + 0.5 || sy >= P[b + 12] + 0.5) { continue; }
            var s = asmp(sx + 1.0, sy + P[b + 10]); if (s.w <= 0.001) { continue; } s *= a; s = vec4<f32>(s.xyz * c, s.w);
            if (ad) { o = tambah(o, s.xyz); } else { o = over(s, o); } continue;
          }
          var m = 0.0; let h = hyp(dx, dy);
          if (k == 0) { let d = (dx * dx + dy * dy) / max(r * r, 0.01); let e = max(1.0 - d / 4.0, 0.0); m = e * e * exp(-min(d, 40.0) * 1.6) * 1.3; }
          else if (k == 1) { m = sat1(r - h + 0.5); }
          else if (k == 2) { m = sat1(r - abs(u) + 0.5) * sat1(r - abs(v) + 0.5); }
          else if (k == 3) { let w = TAU / 5.0; let e = abs(emod(at2(u, -v), w) - w / 2.0); m = sat1(r * 1.3 * 0.42 / (0.42 + 0.58 * (1.0 - e / (w / 2.0))) - h + 0.5); }
          else { let l = max(r * 7.0, 1e-4); let t = clamp(v / l, -1.0, 1.0); m = sat1(max(r * 0.5, 0.5) - hyp(u, v - t * l) + 0.5) * (0.4 + 0.3 * (1.0 + t)); }
          m = min(m, 1.0) * a; if (m <= 0.0) { continue; }
          if (ad) { o = vec4<f32>(min(o.xyz + c * m, vec3<f32>(1.0)), o.w + m * (1.0 - o.w)); } else { o = over(vec4<f32>(c * m, m), o); }
        } return o;", b, a.as_ref(), b.dim(), &v))
}
