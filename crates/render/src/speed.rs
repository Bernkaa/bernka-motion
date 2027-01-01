//! Ukuran kecepatan: beberapa komposisi khas dirender berulang di GPU dan di CPU.
//! Hasilnya dipakai untuk membandingkan komputer dan versi, bukan untuk memilih mesin render.
use crate::{ContentCache, NoMedia, Renderer};
use bm_core::registry::new_group;
use bm_core::*;
use std::time::{Duration, Instant};

pub struct Scene {
    pub name: &'static str,
    pub proj: Project,
    pub comp: u64,
}
const S: [f64; 2] = [1920., 1080.];
fn fx(kind: &str, set: &[(&str, f64)]) -> Node {
    let mut g = new_group(kind, S);
    for (k, v) in set { if let Some(p) = g.prop_mut(k) { p.value = Value::Num(*v) } }
    Node::Group(g)
}
fn solid(name: &str, c: [f64; 3], e: Vec<Node>) -> Layer {
    let mut l = Layer::new(name, LayerKind::Solid, 4., S);
    l.tr_mut("anchor").value = Value::V3([S[0] / 2., S[1] / 2., 0.]);
    if let Some(g) = l.root.child_mut("source") {
        if let Some(p) = g.prop_mut("size") { p.value = Value::V2(S) }
        if let Some(p) = g.prop_mut("color") { p.value = Value::Color([c[0], c[1], c[2], 1.]) }
    }
    if let Some(g) = l.root.child_mut("effects") { g.items = e }
    l
}
/// Gambar bertekstur yang berubah tiap frame, supaya hasil sebelumnya tidak bisa dipakai lagi.
fn plate() -> Layer {
    let mut e = vec![fx("fx.fractal", &[("size", 160.), ("complexity", 5.)]), fx("fx.tint", &[])];
    if let Node::Group(g) = &mut e[0] { if let Some(p) = g.prop_mut("evolution") { p.set_key(0., Value::Num(0.)); p.set_key(4., Value::Num(360.)); } }
    solid("Gambar", [0.5; 3], e)
}
fn move_x(l: &mut Layer, a: f64, b: f64, y: f64) {
    let p = l.tr_mut("position");
    p.set_key(0., Value::V3([a, y, 0.]));
    p.set_key(4., Value::V3([b, y, 0.]));
}
fn text(s: &str, size: f64, y: f64) -> Layer {
    let mut l = Layer::new(s, LayerKind::Text, 4., S);
    if let Some(g) = l.root.child_mut("text") {
        if let Some(p) = g.prop_mut("text") { p.value = Value::Text(s.into()) }
        if let Some(p) = g.prop_mut("size") { p.value = Value::Num(size) }
    }
    move_x(&mut l, 700., 1220., y);
    l
}
pub fn scenes() -> Vec<Scene> {
    let make = |name, f: &dyn Fn(&mut Comp, &mut Project)| {
        let mut p = Project::default();
        let mut c = Comp::new(1920, 1080, 30., 4.);
        f(&mut c, &mut p);
        let comp = p.add(name, ItemKind::Comp(c), None);
        Scene { name, proj: p, comp }
    };
    vec![
        make("Teks dan bentuk, 12 layer", &|c, _| {
            for i in 0..6 {
                c.layers.push(text("Bernka Motion", 90. + i as f64 * 12., 140. + i as f64 * 160.));
                let mut l = Layer::new("Bentuk", LayerKind::Shape, 4., S);
                if let Some(g) = l.root.child_mut("contents") { g.items = vec![Node::Group(new_group("shape.rect", S)), Node::Group(new_group("shape.fill", S))] }
                move_x(&mut l, 1500., 400., 140. + i as f64 * 160.);
                c.layers.push(l);
            }
        }),
        make("Warna: grade, curves, film", &|c, _| {
            let mut l = plate();
            if let Some(g) = l.root.child_mut("effects") { g.items.extend([fx("fx.grade", &[("contrast", 20.), ("sat", 120.)]), fx("fx.exposure", &[("exposure", 0.4)]), fx("fx.film", &[]), fx("fx.vignette", &[])]) }
            c.layers.push(l);
        }),
        make("Blur dan glow", &|c, _| {
            let mut l = plate();
            if let Some(g) = l.root.child_mut("effects") { g.items.extend([fx("fx.gaussian", &[("radius", 30.)]), fx("fx.glow", &[("radius", 60.)]), fx("fx.deepglow", &[])]) }
            c.layers.push(l);
        }),
        make("Partikel", &|c, _| { c.layers.push(solid("Partikel", [0.; 3], vec![fx("fx.emitter", &[("rate", 2000.)])])) }),
        make("3D dengan cahaya", &|c, _| {
            for i in 0..3 {
                let mut l = Layer::new("Kubus", LayerKind::Mesh, 4., S);
                l.tr_mut("position").value = Value::V3([500. + i as f64 * 460., 540., i as f64 * 120.]);
                let r = l.tr_mut("rotation_y");
                r.set_key(0., Value::Num(0.));
                r.set_key(4., Value::Num(180.));
                c.layers.push(l);
            }
            let mut l = Layer::new("Cahaya", LayerKind::Light, 4., S);
            l.tr_mut("position").value = Value::V3([300., 100., -900.]);
            if let Some(p) = l.root.child_mut("light").and_then(|g| g.prop_mut("shadows")) { p.value = Value::Num(1.) }
            c.layers.push(l);
        }),
        make("Warna linear dan tampilan ACES", &|c, p| {
            p.color = ColorSettings { linear: true, hdr: true, view: 3, ..ColorSettings::default() };
            let mut a = text("Cahaya", 300., 600.);
            a.blend = Blend::Add;
            c.layers.extend([a, plate()]);
        }),
    ]
}
/// Rata-rata milidetik per frame 1920 x 1080. Frame pertama tidak dihitung karena memuat shader dan font.
pub fn measure(s: &Scene, gpu: bool, budget: Duration) -> Option<f64> {
    let cache = ContentCache::default();
    let frame = |i: u32| {
        let r = Renderer::new(&s.proj, &NoMedia, &cache);
        let r = if gpu { r.with_gpu() } else { r };
        #[cfg(feature = "gpu")]
        if gpu && r.gpu.is_none() { return false }
        #[cfg(not(feature = "gpu"))]
        if gpu { return false }
        let _ = std::hint::black_box(r.frame_rgba8(s.comp, i as f64 / 30., 1., false, true));
        true
    };
    if !frame(0) { return None }
    let t = Instant::now();
    let mut n = 0;
    while n < 60 && (n == 0 || t.elapsed() < budget) { n += 1; frame(n); }
    Some(t.elapsed().as_secs_f64() * 1000. / n as f64)
}
/// Nama kartu grafis yang dipakai.
pub fn adapter() -> Option<String> {
    #[cfg(feature = "gpu")]
    { crate::gpu::shared().map(|g| g.name.clone()) }
    #[cfg(not(feature = "gpu"))]
    { None }
}
/// Laporan lengkap sebagai teks yang bisa disalin. `step` dipanggil sebelum tiap pengukuran dan boleh menghentikannya.
pub fn report(budget: Duration, step: &dyn Fn(usize, usize) -> bool) -> Result<String, String> {
    let v = scenes();
    let g = adapter();
    let mut o = format!("Bernka Motion {} - ukuran kecepatan, 1920 x 1080\nKartu grafis: {}\nInti prosesor: {}\n\n{:<34}{:>12}{:>12}\n", env!("CARGO_PKG_VERSION"), g.as_deref().unwrap_or("tidak dipakai"), std::thread::available_parallelism().map_or(1, |n| n.get()), "Komposisi", "GPU", "CPU");
    for (i, s) in v.iter().enumerate() {
        let mut cell = vec![];
        for (j, gpu) in [true, false].into_iter().enumerate() {
            if !step(i * 2 + j, v.len() * 2) { return Err("Pengukuran dibatalkan".into()) }
            cell.push(measure(s, gpu, budget).map_or("-".to_string(), |m| format!("{:.1} fps", 1000. / m.max(0.01))));
        }
        o += &format!("{:<34}{:>12}{:>12}\n", s.name, cell[0], cell[1]);
    }
    Ok(o)
}
