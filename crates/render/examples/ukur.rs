//! Ukur waktu render: `ukur <proyek> [komp] [n]`. Tanpa media luar.
use bm_render::*;
#[global_allocator]
static ALLOC: bm_render::pool::Pool = bm_render::pool::Pool::new();

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let p = bm_core::Project::from_json(&std::fs::read_to_string(&a[1]).unwrap()).unwrap();
    let id = a.get(2).filter(|s| !s.is_empty()).map_or_else(|| p.comps().next().unwrap().0, |n| p.comps().find(|c| c.1 == n).unwrap().0);
    let n: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(10);
    let c = p.comp(id).unwrap();
    let cache = ContentCache::default();
    let r = Renderer::new(&p, &NoMedia, &cache);
    let t0 = std::time::Instant::now();
    let mut s = 0.;
    for i in 0..n {
        let f = (i * c.frames() as usize / n) as f64 / c.fps;
        let b = r.frame(id, f, 1., true);
        s += b.px.iter().map(|p| (p[0] + p[1] + p[2]) as f64).sum::<f64>();
    }
    println!("{:.0} ms/frame, jumlah {:.3}", t0.elapsed().as_secs_f64() * 1000. / n as f64, s / n as f64);
}
