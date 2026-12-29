//! Buat proyek berisi satu komposisi dari sebuah video: proyek_video <video> <keluaran.bmotion> [durasi]
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let f = bm_media::probe(&std::fs::canonicalize(&a[0]).unwrap()).unwrap();
    let mut p = Project::default();
    let mut c = Comp::new(f.w, f.h, if f.fps > 0. { f.fps } else { 25. }, a.get(2).map_or(f.dur, |d| d.parse().unwrap()));
    let (w, h, d) = (f.w as f64, f.h as f64, if f.dur > 0. { f.dur } else { c.dur });
    c.bg = if f.dur > 0. { [0.; 3] } else { [0.93, 0.9, 0.84] };
    let i = p.add("video", ItemKind::Footage(f), None);
    let mut l = Layer::new("video", LayerKind::Item(i), d.min(c.dur), [w, h]);
    l.tr_mut("anchor").value = Value::V3([w / 2., h / 2., 0.]);
    c.layers.push(l);
    p.add("Main", ItemKind::Comp(c), None);
    std::fs::write(&a[1], p.to_json()).unwrap();
}
