//! Terapkan efek ke gambar atau video: terapkan_efek <masuk> <keluar.png> <fx.nama> [kunci=nilai ...]
//! Nilai: angka, `x,y`, atau `#rrggbb`. `@t=1.2` waktu, `@mask=1` menambah mask elips, `@s=0.5` skala.
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let f = bm_media::probe(&std::fs::canonicalize(&a[0]).unwrap()).unwrap();
    let (w, h, dur) = (f.w, f.h, f.dur.max(5.));
    let (mut p, mut c) = (Project::default(), Comp::new(w, h, if f.fps > 0. { f.fps } else { 25. }, dur));
    let s = [w as f64, h as f64];
    let mut l = Layer::new("a", LayerKind::Item(p.add("a", ItemKind::Footage(f), None)), dur, s);
    l.tr_mut("anchor").value = Value::V3([s[0] / 2., s[1] / 2., 0.]);
    let mut g = new_group(&a[2], s);
    let (mut t, mut z) = (0.16, 1.);
    for kv in &a[3..] {
        let (k, v) = kv.split_once('=').unwrap();
        let n = |v: &str| v.parse::<f64>().unwrap();
        match k {
            "@t" => t = n(v),
            "@s" => z = n(v) as f32,
            "@mask" => l.root.child_mut("masks").unwrap().items.push(Node::Group(new_group("mask", s).with("mode", Value::Num(4.)).with("path", Value::Path(BPath::ellipse(s[0] / 2., s[1] / 2., s[0] * 0.3, s[1] * 0.35))))),
            _ => g.prop_mut(k).unwrap().value = if let Some(h) = v.strip_prefix('#') { let h = u32::from_str_radix(h, 16).unwrap(); Value::Color([(h >> 16) as f64 / 255., (h >> 8 & 255) as f64 / 255., (h & 255) as f64 / 255., 1.]) } else if let Some((x, y)) = v.split_once(',') { Value::V2([n(x), n(y)]) } else { Value::Num(n(v)) },
        }
    }
    l.root.child_mut("effects").unwrap().items.push(Node::Group(g));
    c.bg = [0.12, 0.13, 0.15];
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    let (m, k) = (bm_media::MediaStore::default(), bm_render::ContentCache::default());
    let r = bm_render::Renderer::new(&p, &m, &k);
    r.frame(id, t, 0.25, false);
    let at = std::time::Instant::now();
    let b = r.frame(id, t, z, true);
    eprintln!("{} {} ms", a[2], at.elapsed().as_millis());
    image::save_buffer(&a[1], &b.to_rgba8(), b.w as u32, b.h as u32, image::ColorType::Rgba8).unwrap();
}
