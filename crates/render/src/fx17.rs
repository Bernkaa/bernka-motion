//! Jalur lengkap tahap 1.9: efek lama yang kendalinya dilengkapi, ditambah RepeTile dan Glass Wipe.
//! Dipakai hanya bila kendali barunya diubah (lihat `registry::wide`), jadi proyek lama tidak berubah.
use crate::buf::*;
use crate::fx::{channel, compass, other, pad_for, rot2, Ctx};
use crate::fx11::inside;
use crate::fx2::mask_offset;
use crate::fx3::canvas;
use crate::Buf;
use bm_core::eval::Params;
use bm_core::noise::{hash, noise3, rnd};
use glam::{Mat3, Vec3};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

pub const NEW: &[&str] = &["fx.repetile", "fx.glasswipe"];
pub(crate) fn time_dependent(k: &str) -> bool { k == "fx.glasswipe" }
pub(crate) fn handles(k: &str) -> bool { NEW.contains(&k) || matches!(k, "fx.wave" | "fx.ripple" | "fx.tile" | "fx.kaleido" | "fx.iris" | "fx.mosaic" | "fx.balance" | "fx.optics" | "fx.cylinder" | "fx.globe" | "fx.fill" | "fx.roughen" | "fx.displace" | "fx.cells") }
pub(crate) fn apply(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    match p.group.kind.as_str() {
        "fx.wave" => wave(b, p, cx), "fx.ripple" => ripple(b, p, cx), "fx.tile" => tile(b, p, cx), "fx.kaleido" => kaleido(b, p, cx), "fx.iris" => iris(b, p, cx), "fx.mosaic" => mosaic(b, p, cx),
        "fx.balance" => balance(b, p), "fx.optics" => optics(b, p, cx), "fx.cylinder" => cylinder(b, p, cx), "fx.globe" => globe(b, p, cx), "fx.fill" => fill(b, p, cx), "fx.roughen" => roughen(b, p),
        "fx.displace" => displace(b, p, cx), "fx.cells" => cells(b, p), "fx.repetile" => repetile(b, p, cx), "fx.glasswipe" => glasswipe(b, p, cx), _ => b,
    }
}
fn refl(v: f32, n: f32) -> f32 { let t = v.rem_euclid(2. * n); if t > n { 2. * n - t } else { t } }
/// Kotak layer dalam piksel buffer: kiri atas, lebar, tinggi.
fn area(b: &Buf, cx: &Ctx) -> ([f32; 2], f32, f32) { let (z, e) = (b.to_px([0., 0.]), b.to_px(cx.size)); (z, (e[0] - z[0]).max(1.), (e[1] - z[1]).max(1.)) }

fn wave(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (s, lt) = (b.scale, cx.layer.local(cx.t));
    let (h, w, ty, pin) = (p.f("height") * s, (p.f("width") * s).max(1.), p.i("type"), p.i("pin"));
    let ((dx, dy), ph) = (compass(p.f("dir")), p.f("phase") / 360. + (lt * p.n("speed")) as f32);
    let b = if pin == 1 { b } else { b.pad(pad_for(h.abs())) };
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    let (z, bw, bh) = area(&b, cx);
    b.gen(|x, y| {
        let u = ((x + ox) * dx + (y + oy) * dy) / w - ph;
        let f = u.rem_euclid(1.);
        // Setengah lingkaran di tiap paruh gelombang.
        let arc = |f: f32| (1. - (f * 2. - 1.).powi(2)).max(0.).sqrt();
        let k = match ty {
            0 => (u * TAU).sin(), 1 => if f < 0.5 { 1. } else { -1. }, 2 => 1. - 4. * (f - 0.5).abs(), 3 => 2. * f - 1., 4 => noise3(u * 2., 0., 0., 3),
            5 => if f < 0.5 { arc(f * 2.) } else { -arc(f * 2. - 1.) }, 6 => arc(f) * 2. - 1., 7 => if f < 0.5 { 1. - arc((f * 2. + 0.5).rem_euclid(1.)) } else { arc((f * 2. + 0.5).rem_euclid(1.)) - 1. },
            _ => { let (i, t) = (u.floor(), smooth(0., 1., f)); let r = |i: f32| rnd(hash(i as i64 as u64), 3) as f32 * 2. - 1.; lerp(r(i), r(i + 1.), t) }
        };
        let (l, t) = (((x - z[0]) / bw).clamp(0., 1.), ((y - z[1]) / bh).clamp(0., 1.));
        let edge = |v: f32| smooth(0., 0.25, v);
        let hold = match pin { 0 => 1., 1 => edge(l).min(edge(1. - l)).min(edge(t)).min(edge(1. - t)), 2 => edge((l - 0.5).hypot(t - 0.5)), 3 => edge(l), 4 => edge(t), 5 => edge(1. - l), 6 => edge(1. - t), 7 => edge(t).min(edge(1. - t)), _ => edge(l).min(edge(1. - l)) };
        b.sample(x - dy * k * h * hold, y + dx * k * h * hold)
    })
}
fn ripple(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (s, lt) = (b.scale, cx.layer.local(cx.t));
    let (c, r) = (b.to_px(p.v2("center")), p.f("radius") / 100. * cx.size[0].max(cx.size[1]) as f32 * s);
    let (w, h, ph, asym) = ((p.f("width") * s).max(1.), p.f("height") * s, (lt * p.n("speed")) as f32 - p.f("phase") / 360., p.i("conv") == 1);
    b.gen(|x, y| {
        let (dx, dy) = (x - c[0], y - c[1]);
        let d = dx.hypot(dy);
        if d < 1e-3 || d > r { return b.sample(x, y) }
        let (a, f) = ((d / w - ph) * TAU, h * (1. - d / r));
        let (k, t) = (a.sin() * f, if asym { a.cos() * f } else { 0. });
        b.sample(x + dx / d * k - dy / d * t, y + dy / d * k + dx / d * t)
    })
}
fn tile(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let (z, w, h) = area(&b, cx);
    let c = b.to_px(p.v2("center"));
    let (tw, th, mi) = ((w * p.f("tw") / 100.).max(1.), (h * p.f("th") / 100.).max(1.), p.b("mirror"));
    let (ow, oh) = ((w * p.f("ow") / 100.).min(16000.), (h * p.f("oh") / 100.).min(16000.));
    let (ph, hs) = (p.f("phase") / 360., p.b("hshift"));
    let out = Buf::at(ow.max(1.) as usize, oh.max(1.) as usize, b.ox + (z[0] + w / 2. - ow / 2.) as i32, b.oy + (z[1] + h / 2. - oh / 2.) as i32, s);
    let (dx, dy) = ((out.ox - b.ox) as f32, (out.oy - b.oy) as f32);
    let wrap = |v: f32| { let i = v.floor(); let f = v - i; if mi && (i as i32).rem_euclid(2) == 1 { 1. - f } else { f } };
    out.gen(|x, y| {
        let (mut u, mut v) = ((x + dx - c[0]) / tw + 0.5, (y + dy - c[1]) / th + 0.5);
        // Kolom (atau baris) ganjil bergeser sebesar Phase.
        if hs { if (v.floor() as i32).rem_euclid(2) == 1 { u += ph } } else if (u.floor() as i32).rem_euclid(2) == 1 { v += ph }
        b.sample_clamp(z[0] + wrap(u) * w, z[1] + wrap(v) * h)
    })
}
fn kaleido(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (z, w, h) = area(&b, cx);
    let (c, ro, mode) = (b.to_px(p.v2("center")), p.f("rotation").to_radians(), p.i("mode"));
    let sz = (p.f("size") / 100. * w.min(h)).max(2.);
    // Floating Center: pusat pola tetap di tengah layer, hanya potongan gambarnya yang ikut Center.
    let o = if p.b("float") { [z[0] + w / 2., z[1] + h / 2.] } else { c };
    let take = |u: f32, v: f32| { let (u, v) = rot2(u, v, ro); b.sample_clamp(z[0] + refl(c[0] - z[0] + u, w), z[1] + refl(c[1] - z[1] + v, h)) };
    let seg = |x: f32, y: f32, n: f32, flip: bool| { let (d, k) = (x.hypot(y), TAU / n); let a = y.atan2(x).rem_euclid(k); let a = if flip { a.min(k - a) } else { a }; (a.cos() * d, a.sin() * d) };
    let n = p.f("seg").round().max(2.);
    b.gen(|x, y| {
        let (x, y) = (x - o[0], y - o[1]);
        // Petak dan letak di dalamnya, -0,5 sampai 0,5.
        let (i, j) = ((x / sz + 0.5).floor(), (y / sz + 0.5).floor());
        let (u, v) = (x / sz - i, y / sz - j);
        let (oi, oj) = ((i as i32).rem_euclid(2) == 1, (j as i32).rem_euclid(2) == 1);
        let (u, v) = match mode {
            0 => { let q = seg(x, y, n, true); let k = w.min(h) / sz; return take(q.0 * k, q.1 * k) }
            1 => (if oi { -u } else { u }, if oj { -v } else { v }),
            2 => match (i as i32 + 2 * (j as i32).rem_euclid(2)).rem_euclid(4) { 0 => (u, v), 1 => (-v, u), 2 => (v, -u), _ => (-u, -v) },
            3 => { let (u, v) = (if oi { -u } else { u }, if oj { -v } else { v }); if u > v { (v, u) } else { (u, v) } }
            4 => { let q = seg(x, y, 6., true); (refl(q.0 / sz, 0.5), refl(q.1 / sz, 0.5)) }
            5 => if oi != oj { (-u, v) } else { (u, v) },
            6 => { let q = seg(u, v, 8., false); (q.0, q.1) }
            7 => { let (a, c) = ((x + y) / sz * 0.707, (y - x) / sz * 0.707); (refl(a + 0.5, 1.) - 0.5, refl(c + 0.5, 1.) - 0.5) }
            8 => (u, if oi { -v } else { v }),
            _ => { let (u, v) = (if oi { -u } else { u }, if oj { -v } else { v }); seg(u, v, 12., true) }
        };
        take(u * sz, v * sz)
    })
}
fn iris(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let (c, n, d, ro, f) = (b.to_px(p.v2("center")), p.f("points").round(), p.f("done") / 100., p.f("rotation").to_radians(), (p.f("feather") * s).max(1.));
    let e = b.to_px(cx.size);
    let inner = if p.b("use_inner") { (p.f("inner") / 100.).clamp(0.02, 1.) } else { 0. };
    let round = !p.b("use_inner") && n < 3.;
    let n = if n < 3. { 5. } else { n };
    let w = TAU / n;
    // Tanpa Inner Radius sisinya lurus: segi banyak biasa.
    let inner = if inner > 0. { inner } else { (w / 2.).cos() };
    // Jari-jari tepi bintang relatif terhadap ujungnya, pada sudut `g` dari ujung terdekat.
    let star = |g: f32| { if round { return 1. } let (a, h) = (g.abs(), w / 2.); let (x0, y0, x1, y1) = (1., 0., inner * h.cos(), inner * h.sin()); let (dx, dy) = (x1 - x0, y1 - y0); let q = a.cos() * dy - a.sin() * dx; if q.abs() < 1e-6 { 1. } else { ((x0 * dy - y0 * dx) / q).max(1e-3) } };
    let m = [[0., 0.], [e[0], 0.], [0., e[1]], e].iter().map(|q| (q[0] - c[0]).hypot(q[1] - c[1])).fold(0., f32::max) / star(w / 2.);
    let r = m * d;
    b.map(|x, y, q| {
        let (dx, dy) = (x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]);
        let g = (dx.atan2(-dy) - ro + w / 2.).rem_euclid(w) - w / 2.;
        mul(q, ((dx.hypot(dy) - r * star(g)) / f + 0.5).clamp(0., 1.) * if d >= 1. { 0. } else { 1. })
    });
    b
}
fn mosaic(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (z, w, h) = area(&b, cx);
    let (w, h) = ((w / p.f("h").round().max(1.)).max(1.), (h / p.f("v").round().max(1.)).max(1.));
    // Sharp Colors: warna piksel di tengah blok, bukan rata-ratanya.
    b.gen(|x, y| b.clamped((z[0] + (((x - z[0]) / w).floor() + 0.5) * w) as i32, (z[1] + (((y - z[1]) / h).floor() + 0.5) * h) as i32))
}
fn balance(mut b: Buf, p: &Params) -> Buf {
    let g = |a: &str| ["r", "g", "b"].map(|c| p.f(&format!("{a}{c}")) / 100. * 0.5);
    let (sh, mi, hi) = (g("s"), g("m"), g("h"));
    let l = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    b.map_rgb(|c| {
        let y = l(c);
        let (ws, wh) = (1. - smooth(0., 0.5, y), smooth(0.5, 1., y));
        let wm = 1. - ws - wh;
        let o: [f32; 3] = std::array::from_fn(|i| (c[i] + sh[i] * ws * 0.6 + mi[i] * wm * 0.8 + hi[i] * wh * 0.6).clamp(0., 1.));
        let d = y - l(o);
        // Terang dikembalikan; warna yang melewati batas ditarik ke abu-abu supaya terangnya tetap.
        let q = o.map(|v| v + d);
        let (lo, hi) = (q.iter().copied().fold(f32::MAX, f32::min), q.iter().copied().fold(f32::MIN, f32::max));
        let k = (if lo < 0. { y / (y - lo) } else { 1. }).min(if hi > 1. && y < 1. { (1. - y) / (hi - y) } else { 1. });
        q.map(|v| (y + (v - y) * k).clamp(0., 1.))
    });
    b
}
fn optics(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let (k, rev) = (p.f("amount") / 100., p.b("reverse"));
    let (sw, sh) = (cx.size[0] as f32, cx.size[1] as f32);
    let r = match p.i("fov") { 1 => sw / 2., 2 => sh / 2., _ => sw.hypot(sh) / 2. } * s;
    // q(r) = 1 + k r²; kebalikannya dicari dengan Newton.
    let q = |d2: f32| if !rev { 1. + k * d2 } else { let d = d2.sqrt(); let mut u = d; for _ in 0..8 { let g = u * (1. + k * u * u) - d; let m = 1. + 3. * k * u * u; if m.abs() < 1e-3 { break } u -= g / m } if d < 1e-6 { 1. } else { u / d } };
    let edge = [(sw / 2., 0.), (0., sh / 2.), (sw / 2., sh / 2.)].map(|(x, y)| q(((x * s / r).powi(2) + (y * s / r).powi(2)).max(1e-9)));
    // Optimal Pixels: dibesarkan secukupnya supaya tidak ada sudut kosong.
    let z = if p.b("optimal") { edge.iter().copied().fold(1f32, f32::max).max(0.05) } else { 1. };
    let need = 1. / (edge.iter().copied().fold(f32::MAX, f32::min) / z).clamp(0.05, 1.);
    let grow = match p.i("resize") { 0 => 1., 1 => need.min(2.), 2 => need.min(4.), _ => need.min(8.) };
    let b = if grow > 1. { b.pad((((grow - 1.) / 2. * sw.max(sh) * s) as usize).min(6000)) } else { b };
    let c = b.to_px(p.v2("center"));
    b.gen(|x, y| {
        let (dx, dy) = ((x - c[0]) / r / z, (y - c[1]) / r / z);
        let m = q(dx * dx + dy * dy);
        b.sample(c[0] + dx * m * r, c[1] + dy * m * r)
    })
}
/// Cahaya bergaya CC Sphere: arah, tinggi, warna, dan bahan.
struct Light { l: Vec3, c: [f32; 3], amb: f32, dif: f32, spec: f32, pw: f32, met: f32 }
impl Light {
    fn new(p: &Params) -> Light {
        let (a, h) = (p.f("light").to_radians(), (p.f("lheight") / 100.).clamp(-1., 1.));
        let f = (1. - h * h).max(0.).sqrt();
        let c = p.c("lcolor");
        let i = p.f("lint") / 100.;
        Light { l: Vec3::new(a.sin() * f, -a.cos() * f, -h), c: [c[0] * i, c[1] * i, c[2] * i], amb: p.f("ambient") / 100., dif: p.f("diffuse") / 100., spec: p.f("spec") / 100., pw: 2. / (p.f("rough") / 100.).clamp(0.01, 1.).powi(2), met: p.f("metal") / 100. }
    }
    fn on(&self, q: Px, n: Vec3) -> Px {
        let (d, s) = (n.dot(self.l).max(0.), n.dot((self.l + Vec3::NEG_Z).normalize_or_zero()).max(0.).powf(self.pw) * self.spec);
        let k = |i: usize| q[i] * (self.amb + self.dif * d * self.c[i]) + s * self.c[i] * lerp(q[3], q[i], self.met);
        [k(0).min(1.), k(1).min(1.), k(2).min(1.), q[3]]
    }
}
fn cylinder(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let r = p.f("radius") / 100. * cx.size[0] as f32 * s;
    if r < 1. { return b }
    let (z, w, h) = area(&b, cx);
    let pos = p.get("pos").v3().map(|v| v as f32 * s);
    let (side, rep, sh) = (p.i("side"), p.f("repeat").max(0.1), p.f("shade") / 100.);
    let m = Mat3::from_euler(glam::EulerRot::ZXY, p.f("roll").to_radians(), -p.f("tilt").to_radians(), p.f("rotate").to_radians());
    let (sy, cy) = p.f("rotate").to_radians().sin_cos();
    let (inv, f) = (m.transpose(), w * 1.8);
    let c = [z[0] + w / 2., z[1] + h / 2.];
    let li = p.b("lit").then(|| Light::new(p));
    b.gen(|x, y| {
        // Kamera dan sinarnya dipindah ke ruang silinder.
        let o = inv * Vec3::new(-pos[0], -pos[1], -f - pos[2]);
        let d = inv * Vec3::new(x - c[0], y - c[1], f).normalize();
        let (a, bb, cc) = (d.x * d.x + d.z * d.z, o.x * d.x + o.z * d.z, o.x * o.x + o.z * o.z - r * r);
        let q = bb * bb - a * cc;
        if q <= 0. || a < 1e-9 { return [0.; 4] }
        let hit = |t: f32, back: bool| {
            if t <= 0. { return [0.; 4] }
            let e = o + d * t;
            let u = ((e.x.atan2(-e.z) / TAU + 0.5).rem_euclid(1.) * rep).rem_euclid(1.);
            let q = b.sample(z[0] + u * w, z[1] + e.y + h / 2.);
            let n = m * Vec3::new(e.x / r, 0., e.z / r) * if back { -1. } else { 1. };
            match &li { Some(l) => l.on(q, n), None => { let k = 1. - sh * (1. - ((e.z * cy - e.x * sy) / r).abs().min(1.)); [q[0] * k, q[1] * k, q[2] * k, q[3]] } }
        };
        let (n, k) = ((-bb - q.sqrt()) / a, (-bb + q.sqrt()) / a);
        match side { 0 => over(hit(n, false), hit(k, true)), 1 => hit(n, false), _ => hit(k, true) }
    })
}
fn globe(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let b = canvas(b, cx);
    let r = (p.f("radius") / 100. * b.w.min(b.h) as f32).max(0.5);
    let c = b.to_px(p.v2("center"));
    let m = Mat3::from_euler(glam::EulerRot::ZXY, p.f("rz").to_radians(), p.f("rx").to_radians(), p.f("ry").to_radians()).transpose();
    let (n, side, mirror) = (p.f("repeat").max(0.1), p.i("side"), p.f("reflect") / 100.);
    let li = p.b("lit").then(|| Light::new(p));
    let (sd, sp) = (p.f("shade") / 100., p.f("shine") / 100.);
    let l = { let a = p.f("light").to_radians(); Vec3::new(a.sin() * 0.8, -0.55, -0.75 * a.cos().abs() - 0.2).normalize() };
    let mips = crate::fx4::chain(&Arc::new(b.clone()));
    let w = b.w as f32;
    b.gen(|x, y| {
        let (u, v) = ((x - c[0]) / r, (y - c[1]) / r);
        let d = u * u + v * v;
        let e = 1.5 / r;
        if d >= (1. + e).powi(2) { return [0.; 4] }
        let al = smooth(1. + e, 1. - e, d.sqrt());
        let z = (1. - d).max(0.).sqrt();
        let face = |z: f32| {
            let n0 = Vec3::new(u, v, -z);
            let q = m * n0;
            let (lon, lat) = (q.x.atan2(-q.z) / TAU, q.y.clamp(-1., 1.).asin() / PI + 0.5);
            let t = &mips[((n * w / (TAU * r) / z.abs().max(0.15)).log2().max(0.) as usize).min(mips.len() - 1)];
            let mut s = t.sample_clamp((lon * n + 0.5).rem_euclid(1.) * t.w as f32, lat * t.h as f32);
            if z > 0. && mirror > 0. {
                // Pantulan gambar layernya sendiri sebagai lingkungan, lebih kuat di tepi bola.
                let g = Vec3::Z - 2. * n0.z * n0;
                let t = &mips[2.min(mips.len() - 1)];
                let e = t.sample_clamp((g.x * 0.5 + 0.5) * t.w as f32, (g.y * 0.5 + 0.5) * t.h as f32);
                let k = (mirror * (0.35 + 0.65 * (1. - z).powi(2))).min(1.);
                s = std::array::from_fn(|i| if i == 3 { s[3] } else { lerp(s[i], e[i].min(s[3]), k) });
            }
            if let Some(li) = &li { return li.on(s, n0 * if z > 0. { 1. } else { -1. }) }
            let d = if z < 0. { 0.55 } else { n0.dot(l).max(0.) };
            let hl = if z > 0. { n0.dot((l + Vec3::NEG_Z).normalize()).max(0.).powf(40.) * sp } else { 0. };
            let k = lerp(1., 0.18 + 0.95 * d, sd);
            [s[0] * k + hl * s[3], s[1] * k + hl * s[3], s[2] * k + hl * s[3], s[3]].map(|v| v.min(1.))
        };
        let f = match side { 1 => face(z), 2 => face(-z), _ => { let a = face(z); if a[3] < 0.999 { over(a, face(-z)) } else { a } } };
        mul(f, al)
    })
}
fn fill(mut b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let (c, o, s) = (p.c("color"), p.f("opacity") / 100., b.scale);
    let (hf, vf, inv) = (p.f("hf") * s, p.f("vf") * s, p.b("invert"));
    let off = mask_offset(cx);
    let n = cx.layer.masks().count();
    let pick: Vec<usize> = if p.b("all") { (1..=n).collect() } else { vec![p.i("mask")] };
    let polys: Vec<Vec<[f32; 2]>> = pick.iter().filter_map(|i| crate::fx11::mask_nth(p, cx, *i)).map(|m| m.flatten(24).iter().map(|q| b.to_px([q[0] + off[0], q[1] + off[1]])).collect()).collect();
    let mut k = b.like();
    // Tanpa mask, seluruh layer diwarnai.
    if polys.is_empty() { k.px.iter_mut().for_each(|q| *q = [1.; 4]) } else {
        k.map(|x, y, _| { let mut n = 0; for (i, j) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] { n += polys.iter().any(|v| inside(v, x as f32 + i, y as f32 + j)) as u32 } [n as f32 / 4.; 4] });
        if hf > 0.2 || vf > 0.2 { k = gauss(&k, hf / 2., vf / 2., true) }
    }
    let w = b.w;
    b.map(|x, y, q| { let m = k.px[y * w + x][3]; mix(q, premul(c, q[3]), o * if inv { 1. - m } else { m }) });
    b
}
fn roughen(b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (ty, bd, sharp, z, oct, evo, off, sd) = (p.i("type"), p.f("border") * s, p.f("sharp").max(0.05), (p.f("scale") * s).max(0.5), p.f("complexity").clamp(1., 10.), p.f("evolution") / 90., p.v2("offset"), p.n("seed") as u32);
    if bd < 0.05 { return b }
    let (inf, st, c) = (p.f("influence"), p.f("stretch"), p.c("color"));
    let (zx, zy) = (z * if st > 0. { 1. + st } else { 1. }, z * if st < 0. { 1. - st } else { 1. });
    let per = p.b("cycle").then(|| p.f("cycles").max(1.).round() * 4.);
    let a = gauss(&b.pad(2), bd * 0.5, bd * 0.5, false);
    let (ax, ay, ox, oy) = (b.ox - a.ox, b.oy - a.oy, b.ox as f32 - off[0] as f32 * s, b.oy as f32 - off[1] as f32 * s);
    let mut o = b;
    o.map(|x, y, q| {
        if q[3] <= 0. { return q }
        let d = ((a.get(x as i32 + ax, y as i32 + ay)[3] - 0.5) * 2.).clamp(0., 1.);
        if d >= 0.999 { return q }
        let (u, v) = ((x as f32 + ox) / zx, (y as f32 + oy) / zy);
        let (mut n, mut k, mut f, mut t) = (0., 1., 1., 0.);
        for i in 0..oct.ceil() as u32 {
            let w = (oct - i as f32).min(1.) * k;
            let at = |e: f32| noise3(u * f, v * f, e + i as f32 * 3.7, sd.wrapping_add(i * 271));
            let q = match per { Some(c) => crate::fx::looped(c, evo, at), None => at(evo) };
            n += w * match ty { 2 => 1. - q.abs() * 2.6, _ => q };
            t += w;
            k *= 0.55;
            f *= 2.1;
        }
        let n = (n / t * if ty == 2 { 1. } else { 1.5 } * 0.5 * inf + 0.5).clamp(0.02, 0.98);
        let e = 0.5 / (sharp * 4.);
        let m = smooth(n - e, n + e, d + e * 0.5);
        if ty == 1 { return mul(mix(q, premul(c, q[3]), ((1. - d).powf(0.6) * (0.5 + n * 0.8)).clamp(0., 0.9)), m) }
        mul(q, m)
    });
    o
}
fn displace(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let Some(m) = other(cx, p, "map", s) else { return b };
    let (hc, vc, h, v, wrap) = (p.i("hch"), p.i("vch"), p.f("h") * s, p.f("v") * s, p.b("wrap"));
    let b = if p.b("expand") && !wrap { b.pad(pad_for(h.abs().max(v.abs()))) } else { b };
    let k = m.scale / s;
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    let (z, w, hh) = area(&b, cx);
    let (mw, mh) = (m.w as f32, m.h as f32);
    b.gen(|x, y| {
        let q = match p.i("behave") {
            0 => m.sample((x + ox) * k - m.ox as f32, (y + oy) * k - m.oy as f32),
            1 => m.sample_clamp((x - z[0]) / w * mw, (y - z[1]) / hh * mh),
            _ => m.sample_clamp(((x - z[0]) * k).rem_euclid(mw), ((y - z[1]) * k).rem_euclid(mh)),
        };
        if q[3] <= 0. { return b.sample(x, y) }
        let (u, t) = (x - (channel(q, hc) - 0.5) * 2. * h, y - (channel(q, vc) - 0.5) * 2. * v);
        if wrap { b.sample_clamp(z[0] + (u - z[0]).rem_euclid(w), z[1] + (t - z[1]).rem_euclid(hh)) } else { b.sample(u, t) }
    })
}
fn cells(mut b: Buf, p: &Params) -> Buf {
    let s = b.scale;
    let (ty, z, di, con, sd, inv) = (p.i("type"), (p.f("size") * s).max(2.), p.f("disorder") / 100., p.f("contrast") / 100., p.n("seed") as u64, p.b("invert"));
    let (over_, off) = (p.i("overflow"), p.v2("offset"));
    let (tx, ty_) = (p.f("tx").round() as i32, p.f("ty").round() as i32);
    let ev = p.f("evolution").to_radians();
    let (ox, oy) = (b.ox as f32 - off[0] as f32 * s, b.oy as f32 - off[1] as f32 * s);
    b.map(|x, y, q| {
        let (u, v) = ((x as f32 + ox) / z, (y as f32 + oy) / z);
        let (iu, iv) = (u.floor() as i32, v.floor() as i32);
        let (mut d1, mut d2, mut d3, mut id, mut dir) = (9f32, 9f32, 9f32, 0u64, [0f32; 2]);
        for j in -2..=2 { for i in -2..=2 {
            let w = |a: i32, n: i32| if n > 0 { a.rem_euclid(n) } else { a };
            let k = hash((w(iu + i, tx) as u32 as u64) << 32 | w(iv + j, ty_) as u32 as u64) ^ sd;
            let (a, r) = (rnd(k, 1) as f32 * TAU + if matches!(ty, 3 | 8) { 0. } else { ev }, rnd(k, 2) as f32 * 0.5 * di);
            let o = [(iu + i) as f32 + 0.5 + a.cos() * r - u, (iv + j) as f32 + 0.5 + a.sin() * r - v];
            let d = if ty == 5 { o[0].abs().max(o[1].abs()) } else { o[0].hypot(o[1]) };
            if d < d1 { d3 = d2; d2 = d1; d1 = d; id = k; dir = o } else if d < d2 { d3 = d2; d2 = d } else if d < d3 { d3 = d }
        } }
        let face = (rnd(id, 3) as f32 + if matches!(ty, 3 | 8) { ev / TAU } else { 0. }).rem_euclid(1.);
        // Kemiringan muka kristal diterangi dari kiri atas.
        let tilt = { let a = rnd(id, 4) as f32 * TAU; 0.5 + (dir[0] * a.cos() + dir[1] * a.sin()) * 0.6 };
        let mut f = match ty {
            0 => 1. - d1 * 1.1, 1 => (d2 - d1) * 1.3, 2 | 3 => face,
            4 => tilt * 0.7 + face * 0.3, 5 => 1. - d1.powi(3) * 1.6, 6 => smooth(0., 0.12, d2 - d1) * (0.35 + face * 0.65),
            7 => if (id >> 7) & 1 == 0 { (d2 - d1) * 1.3 } else { tilt }, 8 => smooth(0.02, 0.06, d2 - d1) * face, _ => smooth(0.32, 0.12, (d2 - d1).min(d3 - d1 * 0.9)) * (1. - (d2 - d1)),
        };
        f = (f - 0.5) * con + 0.5;
        if inv { f = 1. - f }
        f = match over_ { 1 => smooth(-0.25, 1.25, f), 2 => refl(f, 1.), _ => f.clamp(0., 1.) };
        [f * q[3], f * q[3], f * q[3], q[3]]
    });
    b
}
fn repetile(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let (z, w, h) = area(&b, cx);
    let [r, l, d, u] = ["right", "left", "down", "up"].map(|k| (p.f(k) * s).max(0.).min(8000.));
    let (ty, bl) = (p.i("tiling"), p.f("blend") * s);
    let out = Buf::at((w + l + r).max(1.) as usize, (h + d + u).max(1.) as usize, b.ox + (z[0] - l) as i32, b.oy + (z[1] - u) as i32, s);
    let (dx, dy) = ((out.ox - b.ox) as f32 - z[0], (out.oy - b.oy) as f32 - z[1]);
    let take = |x: f32, y: f32| {
        let (mut i, mut j) = ((x / w).floor(), (y / h).floor());
        let (mut u, mut v) = (x - i * w, y - j * h);
        let odd = |i: f32| (i as i32).rem_euclid(2) == 1;
        match ty {
            1 => if odd(i + j) { u = w - u }, 2 => if odd(i + j) { v = h - v }, 3 => if odd(i + j) { u = w - u; v = h - v },
            4 => { if odd(i) { u = w - u } if odd(j) { v = h - v } }
            5 => { let (a, c) = (u / w, v / h); let (a, c) = match (i as i32 + j as i32).rem_euclid(4) { 0 => (a, c), 1 => (c, 1. - a), 2 => (1. - a, 1. - c), _ => (1. - c, a) }; u = a * w; v = c * h }
            6 => { let k = hash((i as i32 as u32 as u64) << 32 | j as i32 as u32 as u64); if (i, j) != (0., 0.) { u = (u + rnd(k, 1) as f32 * w).rem_euclid(w); v = (v + rnd(k, 2) as f32 * h).rem_euclid(h) } }
            7 => { if odd(j) { u += w / 2.; if u >= w { u -= w; i += 1. } } }
            8 => { if odd(i) { v += h / 2.; if v >= h { v -= h; j += 1. } } }
            _ => {}
        }
        let _ = (i, j);
        b.sample_clamp(z[0] + u.clamp(0.5, w - 0.5), z[1] + v.clamp(0.5, h - 0.5))
    };
    out.gen(|x, y| {
        let (x, y) = (x + dx, y + dy);
        if x >= 0. && y >= 0. && x < w && y < h && bl < 0.5 { return b.sample(z[0] + x, z[1] + y) }
        let q = take(x, y);
        if bl < 0.5 { return q }
        // Sambungan dilunakkan dengan petak di seberangnya.
        let side = |v: f32, n: f32| { let f = v.rem_euclid(n); if f < n / 2. { (f, -1.) } else { (n - f, 1.) } };
        let ((ex, sx), (ey, sy)) = (side(x, w), side(y, h));
        let mut o = q;
        if ex < bl { o = mix(o, take(x + sx * 2. * ex, y), 0.5 * (1. - ex / bl)) }
        if ey < bl { o = mix(o, take(x, y + sy * 2. * ey), 0.5 * (1. - ey / bl)) }
        o
    })
}
fn glasswipe(b: Buf, p: &Params, cx: &Ctx) -> Buf {
    let s = b.scale;
    let (d, so, amt) = (p.f("done") / 100., (p.f("soft") / 100.).max(0.01), p.f("disp") * s);
    if d <= 0. { return b }
    let to = other(cx, p, "reveal", s);
    let (ox, oy) = (b.ox as f32, b.oy as f32);
    let back = |x: f32, y: f32| to.as_ref().map_or([0.; 4], |m| { let k = m.scale / s; m.sample((x + ox) * k - m.ox as f32, (y + oy) * k - m.oy as f32) });
    if d >= 1. { return b.gen(back) }
    // Terang gambar (atau layer gradasi) menjadi tinggi kaca.
    let g = other(cx, p, "grad", s);
    let mut hgt = b.gen(|x, y| [match &g { Some(m) => { let k = m.scale / s; luma(unmul(m.sample_clamp((x + ox) * k - m.ox as f32, (y + oy) * k - m.oy as f32))) } None => luma(unmul(b.sample_clamp(x, y))) }; 4]);
    hgt = gauss(&hgt, 2. * s + so * 12. * s, 2. * s + so * 12. * s, true);
    b.gen(|x, y| {
        let f = |i: f32, j: f32| hgt.sample_clamp(x + i, y + j)[0];
        let v = f(0., 0.);
        let m = smooth(v - so * 0.5, v + so * 0.5 + 1e-4, d * (1. + so) - so * 0.5);
        // Pembiasan paling kuat di tepi peralihan.
        let e = 4. * m * (1. - m) * amt;
        let (gx, gy) = ((f(1.5, 0.) - f(-1.5, 0.)) * 12., (f(0., 1.5) - f(0., -1.5)) * 12.);
        let (px, py) = (x - gx * e, y - gy * e);
        let li = ((-gx - gy) * 4. * m * (1. - m)).clamp(-0.4, 0.4);
        let q = mix(b.sample(px, py), back(px, py), m);
        [(q[0] + li * q[3]).clamp(0., 1.), (q[1] + li * q[3]).clamp(0., 1.), (q[2] + li * q[3]).clamp(0., 1.), q[3]]
    })
}
