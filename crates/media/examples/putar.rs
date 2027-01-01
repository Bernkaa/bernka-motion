//! Ukur pemutaran video berurutan: `putar <video> [skala]`.
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s: f32 = a.get(2).map_or(0.5, |v| v.parse().unwrap());
    let f = bm_media::probe(std::path::Path::new(&a[1])).unwrap();
    let (w, h, fps) = (f.w, f.h, f.fps);
    let mut p = Project::default();
    let i = p.add("v", ItemKind::Footage(f), None);
    let mut c = Comp::new(w, h, fps, 5.);
    let mut l = Layer::new("v", LayerKind::Item(i), 5., [w as f64, h as f64]);
    l.tr_mut("anchor").value = Value::V3([w as f64 / 2., h as f64 / 2., 0.]);
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    let (m, k) = (bm_media::MediaStore::default(), bm_render::ContentCache::default());
    for gpu in [false, true] {
        if gpu { bm_render::gpu::force() }
        let r = bm_render::Renderer::new(&p, &m, &k);
        let r = if gpu { r.with_gpu() } else { r };
        m.clear();
        let t = std::time::Instant::now();
        let n = 90;
        for i in 0..n { r.frame_rgba8(id, i as f64 / fps, s, false, true); }
        println!("{} skala {s}: {:.1} ms/frame ({:.0} fps)", if gpu { "GPU" } else { "CPU" }, t.elapsed().as_secs_f64() * 1000. / n as f64, n as f64 / t.elapsed().as_secs_f64());
    }
}
