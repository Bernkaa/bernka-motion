//! Pindai folder plugin dan render tiap efeknya sekali dengan nilai bawaan.
//! Pemakaian: coba <folder plugin> <folder hasil>
use bm_core::*;
use bm_render::{Buf, ContentCache, Media, Renderer};
use std::sync::Arc;
struct Pic;
impl Media for Pic {
    fn frame(&self, _: &Footage, t: f64) -> Option<Arc<Buf>> {
        let mut b = Buf::new(320, 180, 1.);
        let k = (t * 60.) as f32;
        b.map(|x, y, _| { let (x, y) = (x as f32, y as f32); let d = ((x - 100. - k).powi(2) + (y - 60.).powi(2)).sqrt(); if d < 40. { [1., 0.85, 0.2, 1.] } else { [x / 320. * 0.8, y / 180. * 0.8, 0.3 + 0.2 * ((x / 9.).sin() * (y / 9.).cos()), 1.] } });
        Some(Arc::new(b))
    }
    fn audio(&self, _: &Footage) -> Option<Arc<bm_render::Audio>> { None }
}
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (d, o) = (std::path::PathBuf::from(&a[1]), std::path::PathBuf::from(&a[2]));
    std::fs::create_dir_all(&o).unwrap();
    let t = std::time::Instant::now();
    let c = o.join("cache.json");
    let (k, left) = bm_ofx::quick(&c, &[d]);
    let v = bm_ofx::scan(&c, k, &left);
    println!("pindai {:.2} dtk", t.elapsed().as_secs_f64());
    for f in &v { match &f.scan { Ok(s) => println!("{}: {} plugin, dilewati {:?}", f.file.display(), s.plugins.len(), s.skipped), Err(e) => println!("{}: {e}", f.file.display()) } }
    let (mut ok, mut same, mut bad) = (0, 0, 0);
    for e in registry::effects().filter(|e| e.kind.starts_with(registry::PLUGIN)) {
        if a.get(3).is_some_and(|q| !e.kind.contains(q.as_str())) { continue }
        let s = [320., 180.];
        let mut p = Project::default();
        let f = p.add("f", ItemKind::Footage(Footage { path: "x".into(), kind: FootageKind::Video, w: 320, h: 180, fps: 30., dur: 4., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() }), None);
        let mut c = Comp::new(320, 180, 30., 4.);
        let mk = || { let mut l = Layer::new("L", LayerKind::Item(f), 4., s); l.tr_mut("anchor").value = Value::V3([160., 90., 0.]); l };
        let (mut l, mut b) = (mk(), Layer::new("B", LayerKind::Solid, 4., s));
        b.visible = false;
        b.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2([200., 100.]);
        let mut g = new_group(e.kind, s);
        for n in &mut g.items { if let Node::Prop(q) = n { if q.key.starts_with("clip:") && !q.key.to_lowercase().contains("mask") { q.value = Value::Num(b.id as f64) } } }
        l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
        c.layers = vec![l, b];
        let id = p.add("c", ItemKind::Comp(c), None);
        let mut q = p.clone();
        if let ItemKind::Comp(c) = &mut q.item_mut(id).unwrap().kind { c.layers[0].root.child_mut("effects").unwrap().items.clear() }
        let t = std::time::Instant::now();
        let r = Renderer::new(&p, &Pic, &ContentCache::default()).frame(id, 1., 1., false);
        let ms = t.elapsed().as_millis();
        let z = Renderer::new(&q, &Pic, &ContentCache::default()).frame(id, 1., 1., false);
        let er = bm_ofx::take_errors();
        let diff = r.px.iter().zip(&z.px).map(|(a, b)| (0..4).map(|c| (a[c] - b[c]).abs()).sum::<f32>()).sum::<f32>() / r.px.len() as f32;
        let st = if !er.is_empty() { bad += 1; format!("GAGAL {}", er[0].1.replace('\n', " ")) } else if diff < 1e-5 { same += 1; "sama".into() } else { ok += 1; format!("berubah {diff:.3}") };
        println!("{:<28} {:<44} {ms:>5} ms {:>3} param  {st}", e.label, e.kind.trim_start_matches(registry::PLUGIN), e.props.len());
        let n: String = e.label.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        let px: Vec<u8> = r.px.iter().flat_map(|q| [0, 1, 2].map(|c| (q[c].clamp(0., 1.) * 255.) as u8)).collect();
        let mut w = format!("P6\n{} {}\n255\n", r.w, r.h).into_bytes();
        w.extend(px);
        std::fs::write(o.join(format!("{n}.ppm")), w).unwrap();
    }
    println!("berubah {ok}, sama {same}, gagal {bad}");
}
