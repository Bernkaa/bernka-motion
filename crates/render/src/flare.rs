//! Flare Studio: elemen cahaya yang disusun bebas. CPU dan GPU membaca catatan elemen yang sama.
use crate::buf::*;
use crate::fx::{other, Ctx};
use crate::fx3::{canvas, light};
use crate::Buf;
use bm_core::eval::{camera_view, layer_matrix, Params};
use bm_core::noise::{noise1, noise3, rnd};
use bm_core::{Group, LayerKind, Node};
use glam::DVec3;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

/// Satu elemen: jenis, terang, enam angka, dua warna, cadangan.
type El = [f32; 16];
/// Satu sumber cahaya: x, y, terang, warna, kedekatan ke tepi dan ke tengah layar, skala.
type Hot = [f32; 9];
pub(crate) struct Plan {
    pub els: Vec<El>,
    pub hot: Vec<Hot>,
    /// Sisi terpanjang layer, skala, putaran, waktu, pusat layar.
    pub k: [f32; 6],
}
struct Pic<'a> {
    p: Params<'a>,
}

fn builtin(style: usize) -> &'static [Node] {
    static S: OnceLock<Vec<Vec<Node>>> = OnceLock::new();
    let v = S.get_or_init(|| (0..10).map(bm_core::studio::flare).collect());
    &v[style.min(v.len() - 1)]
}
/// Titik-titik paling terang di gambar, dipilih berjauhan supaya tidak menumpuk.
fn spots(b: &Buf, th: f32, n: usize) -> Vec<([f32; 2], f32)> {
    let k = (b.w.max(b.h) as f32 / 96.).max(1.);
    let (w, h) = (((b.w as f32 / k) as usize).max(1), ((b.h as f32 / k) as usize).max(1));
    let g = gauss(b, k * 0.6, k * 0.6, true);
    let mut v: Vec<(f32, usize)> = (0..w * h).map(|i| (luma(g.clamped(((i % w) as f32 * k + k / 2.) as i32, ((i / w) as f32 * k + k / 2.) as i32)), i)).filter(|q| q.0 >= th).collect();
    v.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut o: Vec<([f32; 2], f32)> = vec![];
    for (l, i) in v {
        let q = [((i % w) as f32 + 0.5) * k, ((i / w) as f32 + 0.5) * k];
        if o.iter().any(|e| (e.0[0] - q[0]).hypot(e.0[1] - q[1]) < k * 9.) { continue }
        o.push((q, 0.35 + 0.65 * ((l - th) / (1.02 - th).max(0.02)).min(1.)));
        if o.len() >= n { break }
    }
    o.into_iter().map(|(q, a)| ([(q[0] + b.ox as f32) / b.scale, (q[1] + b.oy as f32) / b.scale], a)).collect()
}
fn plan<'a>(p: &Params<'a>, cx: &Ctx, lt: f64, s: f32, img: Option<&Buf>) -> (Plan, Vec<Pic<'a>>) {
    let z = cx.size.map(|v| v as f32);
    let k = |n: &str| p.f(n) / 100.;
    // Sumber: titik di layar, atau setiap cahaya di komposisi.
    let mut src: Vec<([f32; 2], f32, [f32; 3])> = vec![];
    if p.i("source") == 1 {
        let cam = camera_view(cx.r.proj, cx.comp, cx.t);
        for l in cx.comp.layers.iter().filter(|l| l.kind == LayerKind::Light && l.visible && l.active(cx.t)) {
            let w = layer_matrix(cx.r.proj, cx.comp, l, cx.t).transform_point3(DVec3::ZERO);
            let (Some(q), Some(g)) = (cam.project(w), l.root.child("light")) else { continue };
            let q2 = cx.r.params(cx.comp, l, g, cx.t);
            if q2.i("type") == 0 || q2.i("type") == 4 { continue }
            let c = q2.c("color");
            // Cahaya yang jauh tampak lebih kecil.
            let d = (cam.zoom / cam.view.transform_point3(w).z.max(1.)) as f32;
            src.push(([q[0] as f32, q[1] as f32], q2.f("intensity").max(0.) / 100. * d.clamp(0.1, 3.), [c[0], c[1], c[2]]));
        }
    } else if p.i("source") == 2 {
        if let Some(b) = img { src.extend(spots(b, p.f("spot_level") / 100., p.i("spots").clamp(1, 24)).into_iter().map(|(q, a)| (q, a, [1.; 3]))) }
    } else if p.i("source") == 3 {
        // Satu cahaya di tengah tiap mask, jadi bisa mengikuti mask yang dilacak.
        for (v, _) in crate::fx7::mask_points(p, cx, 8.) { let n = v.len() as f32; let q = v.iter().fold([0f32; 2], |a, q| [a[0] + q[0] / n, a[1] + q[1] / n]); src.push((q, 1., [1.; 3])) }
    } else {
        let q = p.v2("center");
        src.push(([q[0] as f32, q[1] as f32], 1., [1.; 3]));
        for i in 2..2 + p.i("extra").min(4) { let q = p.v2(&format!("p{i}")); src.push(([q[0] as f32, q[1] as f32], p.f(&format!("b{i}")) / 100., [1.; 3])) }
    }
    let fl = 1. - k("flicker") * (0.5 + 0.5 * noise1(lt * p.n("speed") * 6., p.n("seed") as u64 ^ 5) as f32).clamp(0., 1.);
    // Penghalang: alpha layer lain di sekitar titik cahaya meredupkannya bertahap.
    let mask = other(cx, p, "mask", s);
    let seen = |q: [f32; 2]| mask.as_ref().map_or(1., |m| { let r = 14f32; let mut a = 0.; for i in 0..24 { let (d, t) = (((i as f32 + 0.5) / 24.).sqrt() * r, i as f32 * 2.4); a += m.sample((q[0] + t.cos() * d) * m.scale - m.ox as f32, (q[1] + t.sin() * d) * m.scale - m.oy as f32)[3] } 1. - a / 24. });
    let col = p.c("color");
    let hot: Vec<Hot> = src.iter().map(|(q, a, c)| {
        // Di dekat tepi layar cahaya boleh menguat, seperti kaca yang tersorot miring.
        let e = ((q[0] / z[0] - 0.5).abs().max((q[1] / z[1] - 0.5).abs()) * 2.).clamp(0., 2.);
        let (ed, mi) = (smooth(0.6, 1., e), 1. - smooth(0., 0.5, e));
        [q[0], q[1], a * k("bright") * fl * seen(*q) * (1. + k("edge") * ed).max(0.) * (1. + k("mid") * mi).max(0.) * (1. - smooth(1.2, 1.7, e)), c[0] * col[0], c[1] * col[1], c[2] * col[2], ed, mi, ((1. + k("edge_scale") * ed) * (1. + k("mid_scale") * mi)).max(0.02)]
    }).filter(|q| q[2] > 1e-3).collect();
    let mut els = vec![];
    let mut pics = vec![];
    let own: Vec<&'a Group> = p.group.groups().filter(|g| bm_core::studio::is_flare(&g.kind)).collect();
    let list: Vec<&'a Group> = if own.is_empty() { builtin(p.i("style")).iter().filter_map(|n| if let Node::Group(g) = n { Some(g) } else { None }).collect() } else { own };
    let (ch, bl, sd) = (k("chroma"), p.f("blades"), p.n("seed") as u64);
    for g in list.into_iter().filter(|g| g.enabled) {
        let q = Params { group: g, ..*p };
        let f = |n: &str| q.f(n) / 100.;
        let c = |n: &str| { let c = q.c(n); [c[0], c[1], c[2]] };
        let el = |ty: f32, a: f32, v: [f32; 6], c1: [f32; 3], c2: [f32; 3]| [ty, a, v[0], v[1], v[2], v[3], v[4], v[5], c1[0], c1[1], c1[2], c2[0], c2[1], c2[2], q.f("when"), q.f("boost") / 100.];
        let b = f("bright");
        match g.kind.as_str() {
            "flare.glow" => els.push(el(0., b * k("glow"), [f("scale").max(0.01), 0., 0., 0., 0., 0.], c("c1"), c("c2"))),
            "flare.streak" => els.push(el(1., b * k("streak"), [q.f("count").round(), f("length").max(0.01), q.f("width").max(0.1) / 1920., q.f("angle").to_radians(), 0., 0.], c("c1"), [0.; 3])),
            "flare.rays" => els.push(el(2., b * k("rays"), [q.f("count"), f("length").max(0.02), els.len() as f32, 0., 0., 0.], c("c1"), c("c2"))),
            "flare.ring" => els.push(el(3., b * k("ring"), [0.155 * f("radius"), 0.0075 * f("width").max(0.02), ch * f("chroma"), 0., 0., 0.], c("c1"), [0.; 3])),
            "flare.hoop" => els.push(el(6., b * k("ring"), [f("distance"), 0.155 * f("radius"), 0.0075 * f("width").max(0.02), ch * f("chroma"), (q.f("arc").to_radians() / 2.).clamp(0.01, PI), 0.], c("c1"), [0.; 3])),
            "flare.spark" => {
                let (n, r) = (q.i("count").clamp(1, 60), f("random"));
                let id = q.n("seed") as u64 ^ sd ^ 0x5A;
                for i in 0..n as u64 {
                    let a = (i as f32 + 0.8 * (rnd(id, i * 3) as f32 - 0.5)) / n as f32 * TAU + q.f("angle").to_radians();
                    els.push(el(5., b * k("streak") * (0.4 + 0.6 * rnd(id, i * 3 + 1) as f32), [a, f("length").max(0.01) * (1. - r * rnd(id, i * 3 + 2) as f32), q.f("width").max(0.1) / 1920., 0., 0., 0.], c("c1"), [0.; 3]));
                }
            }
            "flare.iris" => els.push(el(4., 0.14 * b * k("ghosts"), [f("distance"), 0.05 * f("scale"), if bl >= 3. { bl } else { q.f("blades") }, f("hollow"), q.f("angle").to_radians(), ch * f("chroma")], c("c1"), [0.; 3])),
            "flare.ghosts" => {
                let n = q.i("count").clamp(1, 60);
                let (c1, c2, sp) = (c("c1"), c("c2"), f("spread"));
                for i in 0..n as u64 {
                    let r = |k: u64| rnd(sd ^ q.n("seed") as u64 ^ 0xF1A2E, i * 7 + k) as f32;
                    let h = r(4);
                    let col = std::array::from_fn(|k| lerp(c1[k], c2[k], h) * (0.5 + 0.5 * r(5)));
                    let at = lerp(0.25, 2.35, (i as f32 + r(0)) / n as f32) * sp;
                    els.push(el(4., (0.05 + 0.13 * r(3)) * b * k("ghosts"), [at, lerp(0.008, 0.075, r(1).powf(1.8)) * (1. + 0.5 * r(2)) * (1. + 0.4 * at) * f("scale"), if bl >= 3. { bl } else { q.f("blades") }, r(6), 0.3 + r(2) * 0.2, ch * f("chroma")], col, [0.; 3]));
                }
            }
            "flare.glint" => {
                let (n, r) = (q.i("count").clamp(2, 60), f("random"));
                let id = q.n("seed") as u64 ^ sd ^ 0x611;
                for i in 0..n as u64 {
                    // Tiap ujung berdenyut sendiri supaya kilau tampak hidup.
                    let m = 1. - f("pulse") * (0.5 + 0.5 * noise1(lt * p.n("speed") * 2.5 + i as f64 * 9.1, id) as f32);
                    els.push(el(5., b * k("streak"), [i as f32 / n as f32 * TAU + q.f("angle").to_radians(), f("length").max(0.01) * (1. - r * rnd(id, i) as f32) * m, q.f("width").max(0.1) / 1920., 0., 0., 0.], c("c1"), [0.; 3]));
                }
            }
            "flare.spikes" => els.push(el(7., b * k("rays"), [q.f("count"), f("length").max(0.01), 1. + f("sharp") * 5., q.f("seed") * 3.1 + els.len() as f32, 0., 0.], c("c1"), c("c2"))),
            "flare.shimmer" => els.push(el(7., b * k("rays") * 0.7, [q.f("count"), f("length").max(0.01), 1.6, q.f("seed") * 3.1 + 40., f("speed"), 0.], c("c1"), c("c1"))),
            "flare.caustic" => els.push(el(8., 0.5 * b * k("ghosts"), [f("distance"), 0.09 * f("scale"), f("arc").clamp(0.02, 1.), ch * f("chroma"), 0., 0.], c("c1"), [0.; 3])),
            "flare.orbs" => {
                let (c1, c2, rd) = (c("c1"), c("c2"), f("random"));
                for i in 0..q.i("count").clamp(1, 200) as u64 {
                    let r = |k: u64| rnd(sd ^ q.n("seed") as u64 ^ 0x0B5, i * 7 + k) as f32;
                    let h = r(3);
                    els.push(el(9., 0.4 * b * k("ghosts") * (0.4 + 0.6 * r(4)), [r(0) * z[0], r(1) * z[1], 0.018 * f("scale") * (1. - rd * r(2)), f("reach").max(0.01) * 0.3, q.f("blades"), r(5)], std::array::from_fn(|k| lerp(c1[k], c2[k], h)), [0.; 3]));
                }
            }
            "flare.image" => pics.push(Pic { p: q }),
            _ => {}
        }
    }
    els.retain(|e| e[1] > 0.);
    let u = z[0].max(z[1]);
    (Plan { els, hot, k: { let m = p.v2("cpos"); [u, p.f("scale") / 100., p.f("angle").to_radians(), lt as f32 * p.f("speed") * 0.3, m[0] as f32, m[1] as f32] } }, pics)
}
/// Pemicu dinamis: elemen menguat atau baru muncul di tepi atau tengah layar.
fn trigger(q: &El, h: &Hot) -> f32 {
    match q[14] as u32 { 1 => 1. + q[15] * h[6], 2 => 1. + q[15] * h[7], 3 => q[15] * h[6], 4 => q[15] * h[7], _ => 1. }
}
/// Cahaya seluruh elemen di titik layer (px, py). Rumusnya sama dengan `FIELD` di bawah.
fn field(pl: &Plan, px: f32, py: f32) -> [f32; 3] {
    let [u, sz0, ang, tm, mx, my] = pl.k;
    let mut l = [0f32; 3];
    for (i, h) in pl.hot.iter().enumerate() {
        let sz = sz0 * h[8];
        let (dx, dy) = ((px - h[0]) / u / sz, (py - h[1]) / u / sz);
        let d = dx.hypot(dy);
        let t = dy.atan2(dx) + ang;
        let mut e = [0f32; 3];
        for q in &pl.els {
            let (a, c1, c2) = (q[1] * trigger(q, h), &q[8..11], &q[11..14]);
            if a <= 0. { continue }
            match q[0] as u32 {
                0 => {
                    // Inti dan lingkar cahaya: tiga peluruhan berbeda, dari putih ke warna tepi.
                    let d = d / q[2];
                    let core = a * 0.0006 / (d * d + 0.00016);
                    let (h1, h2) = (a * (-d * 14.).exp() * 0.5, a * (-d * 4.5).exp() * 0.14);
                    for j in 0..3 { e[j] += core * lerp(1., c1[j], 0.35) + h1 * c1[j] + h2 * c2[j] }
                }
                1 => for j in 0..q[2] as u32 {
                    let (sn, cs) = (q[5] + ang + j as f32 * PI / q[2]).sin_cos();
                    let (m, v) = ((dx * cs + dy * sn).abs(), (-dx * sn + dy * cs).abs());
                    let ww = q[4] * (1. + 0.6 / (1. + m * 40.));
                    let r = a * ((-(v / ww).powi(2)).exp() + 0.12 * (-v / (ww * 6.)).exp()) * (-m / (q[3] * 0.28)).exp() * 0.9;
                    for c in 0..3 { e[c] += r * lerp(1., c1[c], smooth(0.02, 0.2, m)) }
                },
                2 => {
                    let n = q[2];
                    let (ct, st) = (t.cos(), t.sin());
                    let v = (noise3(ct * n * 0.16, st * n * 0.16, tm + q[4] * 7., 21 + i as u32).abs() * 1.6).min(1.).powi(3) + (noise3(ct * n * 0.5, st * n * 0.5, 3. + q[4], 22) * 0.5 + 0.5).powi(6) * 0.7;
                    let r = a * v * (-d * 7. / q[3]).exp() * 0.75 * smooth(0., 0.02, d);
                    for j in 0..3 { e[j] += r * lerp(c1[j], c2[j], (d * 6.).min(1.)) }
                }
                3 => {
                    // Cincin pelangi: tiap warna punya jari-jari sendiri.
                    let sh = 0.6 + 0.4 * noise3(t.cos() * 9., t.sin() * 9., 1., 23);
                    for j in 0..3 { let r = q[2] + (j as f32 - 1.) * -0.008 * (0.4 + q[4]); e[j] += a * 0.2 * sh * c1[j] * (-((d - r) / q[3]).powi(2)).exp() }
                }
                5 => {
                    let (sn, cs) = (q[2] + ang).sin_cos();
                    let (m, v) = (dx * cs + dy * sn, (-dx * sn + dy * cs).abs());
                    if m > 0. {
                        // Meruncing ke ujung.
                        let f = (1. - m / (q[3] * 0.4)).max(0.);
                        let r = a * (-(v / (q[4] * f).max(1e-5)).powi(2)).exp() * f;
                        for c in 0..3 { e[c] += r * lerp(1., c1[c], smooth(0., 0.1, m)) }
                    }
                }
                7 => {
                    let n = q[2] * 0.16;
                    let v = noise3(t.cos() * n, t.sin() * n, tm * q[6] + q[5], 24) * 0.5 + 0.5;
                    let l = q[3] * 0.4 * (0.3 + 0.7 * v);
                    let r = a * v.max(0.).powf(q[4]) * 1.6 * (-d / l * 3.).exp() * smooth(0., 0.01, d);
                    for j in 0..3 { e[j] += r * lerp(c1[j], c2[j], (d / l).min(1.)) }
                }
                9 => {
                    let (gx, gy) = ((px - q[2]) / u, (py - q[3]) / u);
                    let d = gx.hypot(gy);
                    if d > q[4] { continue }
                    let d = if q[6] >= 3. { let w = TAU / q[6]; let t = gy.atan2(gx).rem_euclid(w) - w / 2.; d * t.cos() / (w / 2.).cos() } else { d };
                    let v = d / q[4];
                    // Bintik di kaca hanya menyala bila cahayanya dekat.
                    let m = ((q[2] - h[0]) / u).hypot((q[3] - h[1]) / u) / q[5];
                    let r = a * (1. - smooth(0.82, 1., v)) * (0.35 + 0.65 * v.powi(4)) * (-m * m).exp();
                    for j in 0..3 { e[j] += r * c1[j] }
                }
                8 => {
                    let (ex, ey) = (mx - h[0], my - h[1]);
                    let (gx, gy) = ((px - h[0] - ex * q[2]) / u, (py - h[1] - ey * q[2]) / u);
                    let r = q[3] * sz;
                    if gx.hypot(gy) > r * 1.3 { continue }
                    let l = ex.hypot(ey).max(1e-3);
                    let (ox, oy) = (ex / l * r * q[4], ey / l * r * q[4]);
                    // Bulan sabit: lingkaran dikurangi lingkaran yang digeser, terang di tepi luar.
                    for j in 0..3 { let k = r * (1. + (j as f32 - 1.) * 0.05 * q[5]); let v = gx.hypot(gy) / k; let w = (gx - ox).hypot(gy - oy) / k; e[j] += a * c1[j] * (1. - smooth(0.9, 1., v)) * smooth(0.72, 1.1, w) * (0.35 + 0.65 * v * v) }
                }
                k => {
                    let (ex, ey) = (mx - h[0], my - h[1]);
                    let (gx, gy) = ((px - h[0] - ex * q[2]) / u, (py - h[1] - ey * q[2]) / u);
                    let d = gx.hypot(gy);
                    if k == 4 {
                        let r = q[3] * sz;
                        if d > r * 1.35 { continue }
                        let d = if q[4] >= 3. { let w = TAU / q[4]; let t = (gy.atan2(gx) + q[6]).rem_euclid(w) - w / 2.; d * t.cos() / (w / 2.).cos() * 0.97 } else { d };
                        for j in 0..3 {
                            let v = d / (r * (1. + (j as f32 - 1.) * 0.045 * q[7]));
                            e[j] += (1. - smooth(0.93, 1., v)) * lerp(1., 0.25 + 1.3 * v.powi(5), q[5]) * a * c1[j];
                        }
                    } else {
                        // Busur pelangi yang membuka ke arah menjauhi cahaya.
                        let dt = (gy.atan2(gx) - ey.atan2(ex) + PI).rem_euclid(TAU) - PI;
                        let m = 1. - smooth(q[6] * 0.6, q[6], dt.abs());
                        for j in 0..3 { let r = (q[3] - (j as f32 - 1.) * 0.008 * q[5]) * sz; e[j] += a * 0.25 * m * c1[j] * (-((d - r) / (q[4] * sz)).powi(2)).exp() }
                    }
                }
            }
        }
        for j in 0..3 { l[j] += e[j] * h[2] * h[3 + j] }
    }
    l
}
/// Bercak kotoran di kaca depan pada koordinat kaca.
fn specks(u: f32, v: f32, sd: f32) -> f32 {
    let mut m = 0f32;
    for z in [1f32, 2.3] {
        let (i, j) = ((u * z).floor(), (v * z).floor());
        for a in -1..=1 { for e in -1..=1 {
            let (x, y) = (i + a as f32, j + e as f32);
            let r = |k: u32| noise3(x, y, sd, 70 + k + z as u32 * 10) * 0.5 + 0.5;
            if r(0) > 0.4 { continue }
            let d = (u * z - x - r(1)).hypot(v * z - y - r(2)) / (0.12 + 0.6 * r(3) * r(3));
            m = m.max((1. - smooth(0.75, 1., d)) * (0.3 + 0.5 * d.powi(4)) * (0.3 + 0.7 * r(4)));
        } }
    }
    m + (noise3(u * 3., v * 0.4, 0., 61) * noise3(u * 0.7, v * 5., 0., 62)).abs() * 0.5
}
pub(crate) fn draw(b: Buf, p: &Params, cx: &Ctx, lt: f64) -> Buf {
    let b = canvas(b, cx);
    let (pl, pics) = plan(p, cx, lt, b.scale, Some(&b));
    if pl.hot.is_empty() { return if p.b("only") { b.like() } else { b } }
    // Dihitung pada paling banyak 960 piksel lalu dibesarkan; isinya halus sehingga tidak terlihat bedanya.
    let lo = (960. / b.w.max(1) as f32).min(1.);
    let mut f = Buf::new(((b.w as f32 * lo) as usize).max(1), ((b.h as f32 * lo) as usize).max(1), b.scale * lo);
    let (fs, ox, oy) = (f.scale, b.ox as f32 * lo, b.oy as f32 * lo);
    f.map(|x, y, _| { let l = field(&pl, (x as f32 + 0.5 + ox) / fs, (y as f32 + 0.5 + oy) / fs); [l[0], l[1], l[2], 1.] });
    let dirt = p.f("dirt") / 100.;
    if dirt > 0. {
        let r = f.w as f32 * 0.06;
        let g = gauss(&f, r, r, true);
        let (w, u, sd) = (f.w, pl.k[0], p.n("seed") as f32);
        f.map(|x, y, q| { let m = specks((x as f32 + 0.5 + ox) / fs / u * 26., (y as f32 + 0.5 + oy) / fs / u * 26., sd) * dirt * 3.; let h = g.px[y * w + x]; [q[0] + h[0] * m, q[1] + h[1] * m, q[2] + h[2] * m, 1.] });
    }
    let mut o = if p.b("only") { b.like() } else { b };
    // Kurva film supaya pusat yang sangat terang tetap halus menuju putih.
    o.map(|x, y, q| { let v = f.sample_clamp((x as f32 + 0.5) * lo, (y as f32 + 0.5) * lo); light(q, [v[0], v[1], v[2]].map(|v| 1. - (-v * 1.25).exp())) });
    images(o, &pl, &pics, cx)
}
/// Gambar pengguna sebagai elemen: tekstur lensa sungguhan, logo, atau goresan buatan sendiri.
fn images(mut o: Buf, pl: &Plan, v: &[Pic], cx: &Ctx) -> Buf {
    for q in v {
        let Some(t) = other(cx, &q.p, "layer", o.scale) else { continue };
        let (br, at, k, c) = (q.p.f("bright") / 100., q.p.f("distance") / 100., q.p.f("scale") / 100. * pl.k[1], q.p.c("c1"));
        if k <= 0. || br <= 0. { continue }
        for h in &pl.hot {
            let (ex, ey) = (pl.k[4] - h[0], pl.k[5] - h[1]);
            let (cx, cy) = (h[0] + ex * at, h[1] + ey * at);
            let (sn, cs) = (q.p.f("angle").to_radians() + pl.k[2] + if q.p.b("aim") { ey.atan2(ex) } else { 0. }).sin_cos();
            let (s, x0, y0) = (o.scale, o.ox as f32, o.oy as f32);
            o.map(|x, y, d| {
                let (dx, dy) = ((x as f32 + 0.5 + x0) / s - cx, (y as f32 + 0.5 + y0) / s - cy);
                let g = t.sample((dx * cs + dy * sn) / k * t.scale + t.w as f32 / 2., (-dx * sn + dy * cs) / k * t.scale + t.h as f32 / 2.);
                if g[3] <= 0. { return d }
                light(d, std::array::from_fn(|i| (g[i] * br * h[2] * h[3 + i] * c[i]).min(1.)))
            });
        }
    }
    o
}

/// Versi GPU; `None` bila ada elemen gambar.
#[cfg(feature = "gpu")]
pub(crate) fn kernel(p: &Params, cx: &Ctx, lt: f64, s: f32) -> Option<(Vec<f32>, f32)> {
    if p.i("source") == 2 { return None }
    let (pl, pics) = plan(p, cx, lt, s, None);
    if !pics.is_empty() { return None }
    let mut v = vec![pl.hot.len() as f32, pl.els.len() as f32];
    v.extend(pl.k);
    v.extend(pl.hot.iter().flatten());
    v.extend(pl.els.iter().flatten());
    Some((v, p.f("dirt") / 100.))
}
/// `P` = catatan dari `kernel`, didahului skala dan sudut kiri atas buffer.
#[cfg(feature = "gpu")]
pub(crate) const FIELD: &str = "
let px = (x + P[1]) / P[0]; let py = (y + P[2]) / P[0]; let nh = i32(P[3]); let ne = i32(P[4]); let u = P[5]; let sz0 = P[6]; let ang = P[7]; let tm = P[8];
var l = vec3<f32>(0.0);
for (var i = 0; i < nh; i++) {
  let hb = 11 + i * 9; let sz = sz0 * P[hb + 8]; let hx = P[hb]; let hy = P[hb + 1];
  let dx = (px - hx) / u / sz; let dy = (py - hy) / u / sz; let d = hyp(dx, dy); let t = at2(dy, dx) + ang;
  let ct = cos(t); let st = sin(t); var e = vec3<f32>(0.0);
  for (var k = 0; k < ne; k++) {
    let b = 11 + nh * 9 + k * 16; let ty = i32(P[b]); let tr = i32(P[b + 14]); var a = P[b + 1];
    if (tr == 1) { a *= 1.0 + P[b + 15] * P[hb + 6]; } else if (tr == 2) { a *= 1.0 + P[b + 15] * P[hb + 7]; } else if (tr == 3) { a *= P[b + 15] * P[hb + 6]; } else if (tr == 4) { a *= P[b + 15] * P[hb + 7]; }
    if (a <= 0.0) { continue; }
    let c1 = vec3<f32>(P[b + 8], P[b + 9], P[b + 10]); let c2 = vec3<f32>(P[b + 11], P[b + 12], P[b + 13]);
    let w1 = vec3<f32>(1.0); let sp = vec3<f32>(-1.0, 0.0, 1.0);
    if (ty == 0) {
      let g = d / P[b + 2];
      e += a * 0.0006 / (g * g + 0.00016) * mix(w1, c1, 0.35) + a * exp(-g * 14.0) * 0.5 * c1 + a * exp(-g * 4.5) * 0.14 * c2;
    } else if (ty == 1) {
      let n = i32(P[b + 2]);
      for (var j = 0; j < n; j++) {
        let q = P[b + 5] + ang + f32(j) * PI / P[b + 2]; let cs = cos(q); let sn = sin(q);
        let m = abs(dx * cs + dy * sn); let v = abs(dy * cs - dx * sn); let ww = P[b + 4] * (1.0 + 0.6 / (1.0 + m * 40.0)); let r0 = min(v / ww, 30.0);
        e += a * (exp(-r0 * r0) + 0.12 * exp(-v / (ww * 6.0))) * exp(-m / (P[b + 3] * 0.28)) * 0.9 * mix(w1, c1, sm(0.02, 0.2, m));
      }
    } else if (ty == 2) {
      let n = P[b + 2]; let v0 = min(abs(noise3(ct * n * 0.16, st * n * 0.16, tm + P[b + 4] * 7.0, 21u + u32(i))) * 1.6, 1.0); let v1 = max(noise3(ct * n * 0.5, st * n * 0.5, 3.0 + P[b + 4], 22u) * 0.5 + 0.5, 0.0); let v2 = v1 * v1 * v1;
      e += a * (v0 * v0 * v0 + v2 * v2 * 0.7) * exp(-d * 7.0 / P[b + 3]) * 0.75 * sm(0.0, 0.02, d) * mix(c1, c2, min(d * 6.0, 1.0));
    } else if (ty == 3) {
      let sh = 0.6 + 0.4 * noise3(ct * 9.0, st * 9.0, 1.0, 23u); let r = P[b + 2] - sp * 0.008 * (0.4 + P[b + 4]); let q = clamp((d - r) / P[b + 3], vec3<f32>(-30.0), vec3<f32>(30.0));
      e += a * 0.2 * sh * c1 * exp(-q * q);
    } else if (ty == 5) {
      let q = P[b + 2] + ang; let cs = cos(q); let sn = sin(q); let m = dx * cs + dy * sn; let v = abs(dy * cs - dx * sn);
      if (m > 0.0) { let f = max(1.0 - m / (P[b + 3] * 0.4), 0.0); let r = min(v / max(P[b + 4] * f, 1e-5), 30.0); e += a * exp(-r * r) * f * mix(w1, c1, sm(0.0, 0.1, m)); }
    } else if (ty == 7) {
      let n = P[b + 2] * 0.16; let v = max(noise3(ct * n, st * n, tm * P[b + 6] + P[b + 5], 24u) * 0.5 + 0.5, 0.0); let l0 = P[b + 3] * 0.4 * (0.3 + 0.7 * v);
      e += a * pow(max(v, 1e-6), P[b + 4]) * 1.6 * exp(-d / l0 * 3.0) * sm(0.0, 0.01, d) * mix(c1, c2, min(d / l0, 1.0));
    } else if (ty == 9) {
      let gx = (px - P[b + 2]) / u; let gy = (py - P[b + 3]) / u; var g = hyp(gx, gy);
      if (g <= P[b + 4]) {
        if (P[b + 6] >= 3.0) { let w = TAU / P[b + 6]; let q = emod(at2(gy, gx), w) - w / 2.0; g = g * cos(q) / cos(w / 2.0); }
        let v = g / P[b + 4]; let m = hyp((P[b + 2] - hx) / u, (P[b + 3] - hy) / u) / P[b + 5];
        e += a * (1.0 - sm(0.82, 1.0, v)) * (0.35 + 0.65 * v * v * v * v) * exp(-m * m) * c1;
      }
    } else if (ty == 8) {
      let ex = P[9] - hx; let ey = P[10] - hy; let gx = (px - hx - ex * P[b + 2]) / u; let gy = (py - hy - ey * P[b + 2]) / u; let r = P[b + 3] * sz; let g = hyp(gx, gy);
      if (g <= r * 1.3) {
        let l0 = max(hyp(ex, ey), 1e-3); let w = hyp(gx - ex / l0 * r * P[b + 4], gy - ey / l0 * r * P[b + 4]); let kk = r * (1.0 + sp * 0.05 * P[b + 5]); let v = g / kk; let ww = w / kk;
        let s1 = clamp((v - 0.9) / 0.1, vec3<f32>(0.0), vec3<f32>(1.0)); let s2 = clamp((ww - 0.72) / 0.38, vec3<f32>(0.0), vec3<f32>(1.0));
        e += a * c1 * (1.0 - s1 * s1 * (3.0 - 2.0 * s1)) * s2 * s2 * (3.0 - 2.0 * s2) * (0.35 + 0.65 * v * v);
      }
    } else {
      let ex = P[9] - hx; let ey = P[10] - hy; let gx = (px - hx - ex * P[b + 2]) / u; let gy = (py - hy - ey * P[b + 2]) / u; var g = hyp(gx, gy);
      if (ty == 4) {
        let r = P[b + 3] * sz;
        if (g <= r * 1.35) {
          if (P[b + 4] >= 3.0) { let w = TAU / P[b + 4]; let q = emod(at2(gy, gx) + P[b + 6], w) - w / 2.0; g = g * cos(q) / cos(w / 2.0) * 0.97; }
          let v = g / (r * (1.0 + sp * 0.045 * P[b + 7])); let v5 = v * v * v * v * v; let s1 = clamp((v - 0.93) / 0.07, vec3<f32>(0.0), vec3<f32>(1.0));
          e += (1.0 - s1 * s1 * (3.0 - 2.0 * s1)) * mix(w1, 0.25 + 1.3 * v5, P[b + 5]) * a * c1;
        }
      } else {
        let dt = emod(at2(gy, gx) - at2(ey, ex) + PI, TAU) - PI; let m = 1.0 - sm(P[b + 6] * 0.6, P[b + 6], abs(dt)); let r = (P[b + 3] - sp * 0.008 * P[b + 5]) * sz; let q = clamp((g - r) / (P[b + 4] * sz), vec3<f32>(-30.0), vec3<f32>(30.0));
        e += a * 0.25 * m * c1 * exp(-q * q);
      }
    }
  }
  l += e * P[hb + 2] * vec3<f32>(P[hb + 3], P[hb + 4], P[hb + 5]);
}
return vec4<f32>(l, 1.0);";
/// S = medan cahaya, A = medan yang dikaburkan. P: skala, x0, y0, u, benih, kekuatan.
#[cfg(feature = "gpu")]
pub(crate) const DIRT: &str = "
let u = (x + P[1]) / P[0] / P[3] * 26.0; let v = (y + P[2]) / P[0] / P[3] * 26.0; var m = 0.0;
for (var o = 0; o < 2; o++) {
  let z = select(2.3, 1.0, o == 0); let sd = select(20u, 10u, o == 0); let i = floor(u * z); let j = floor(v * z);
  for (var k = 0; k < 9; k++) {
    let cx = i + f32(k % 3 - 1); let cy = j + f32(k / 3 - 1);
    if (noise3(cx, cy, P[4], 70u + sd) * 0.5 + 0.5 > 0.4) { continue; }
    let r3 = noise3(cx, cy, P[4], 73u + sd) * 0.5 + 0.5;
    let d = hyp(u * z - cx - (noise3(cx, cy, P[4], 71u + sd) * 0.5 + 0.5), v * z - cy - (noise3(cx, cy, P[4], 72u + sd) * 0.5 + 0.5)) / (0.12 + 0.6 * r3 * r3);
    m = max(m, (1.0 - sm(0.75, 1.0, d)) * (0.3 + 0.5 * d * d * d * d) * (0.3 + 0.7 * (noise3(cx, cy, P[4], 74u + sd) * 0.5 + 0.5)));
  }
}
m += abs(noise3(u * 3.0, v * 0.4, 0.0, 61u) * noise3(u * 0.7, v * 5.0, 0.0, 62u)) * 0.5;
return vec4<f32>(q.xyz + aat(i32(x), i32(y)).xyz * m * P[5] * 3.0, 1.0);";
