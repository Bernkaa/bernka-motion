//! SVG menjadi komposisi berisi shape layer yang bisa disunting dan dianimasikan.
use bm_core::registry::new_group;
use bm_core::*;
use std::path::Path;
use usvg::tiny_skia_path::{PathSegment, Transform};

/// Hasil impor yang berupa komposisi: potongan proyek siap digabung.
pub struct Scene {
    pub items: Vec<(u64, String, ItemKind, Option<u64>)>,
    pub root: u64,
    /// Hal yang tidak bisa dibawa apa adanya, untuk diberitahukan ke pengguna.
    pub notes: Vec<String>,
}

const S: [f64; 2] = [100.; 2];
/// Lebih banyak dari ini digabung ke satu layer supaya timeline tetap terbaca.
const MAX_LAYERS: usize = 60;

#[derive(Default)]
struct Notes(std::collections::BTreeMap<&'static str, usize>);
impl Notes {
    fn add(&mut self, s: &'static str) {
        *self.0.entry(s).or_default() += 1;
    }
}

pub fn import(p: &Path) -> Result<Scene, String> {
    let d = std::fs::read(p).map_err(|e| e.to_string())?;
    let name = p.file_stem().and_then(|s| s.to_str()).unwrap_or("SVG");
    parse(&d, name, p.parent())
}
pub fn parse(d: &[u8], name: &str, dir: Option<&Path>) -> Result<Scene, String> {
    static FONTS: std::sync::OnceLock<std::sync::Arc<usvg::fontdb::Database>> = std::sync::OnceLock::new();
    let mut o = usvg::Options { resources_dir: dir.map(|d| d.to_path_buf()), ..Default::default() };
    // Font hanya dimuat bila ada teks: memindai folder font cukup lama.
    if d.windows(5).any(|w| w == b"<text") || d.starts_with(&[0x1f, 0x8b]) {
        o.fontdb = FONTS.get_or_init(|| {
            let mut f = usvg::fontdb::Database::new();
            f.load_system_fonts();
            std::sync::Arc::new(f)
        }).clone();
    }
    let t = usvg::Tree::from_data(d, &o).map_err(|e| format!("SVG tidak bisa dibaca: {e}"))?;
    let z = t.size();
    // Kanvas raksasa (umumnya ekspor CAD) dikecilkan lewat skala layer.
    let k = (4096. / z.width().max(z.height())).min(1.) as f64;
    let f = |v: f32| ((v as f64 * k).round() as u32).max(1);
    let (w, h) = (f(z.width()), f(z.height()));
    let mut c = Comp::new(w, h, 30., 10.);
    c.bg = [1.; 3];
    let mut n = Notes::default();
    // Bungkus tunggal di sekeliling seluruh gambar dibuka supaya tiap bagian mendapat layernya sendiri.
    let mut g = t.root();
    while let [usvg::Node::Group(x)] = g.children() {
        if !plain(g) || !plain(x) {
            break;
        }
        g = x;
    }
    let size = [w as f64, h as f64];
    if plain(g) && g.children().len() <= MAX_LAYERS {
        for (i, k) in g.children().iter().enumerate() {
            if let Some(l) = layer(std::slice::from_ref(k), i, size, &mut n) {
                c.layers.splice(0..0, l);
            }
        }
    } else {
        let one = usvg::Node::Group(Box::new(g.clone()));
        c.layers.extend(layer(&[one], 0, size, &mut n).into_iter().flatten());
    }
    if k < 1. {
        for l in &mut c.layers {
            let v = l.tr("position").value.v2();
            l.tr_mut("position").value = Value::V3([v[0] * k, v[1] * k, 0.]);
            l.tr_mut("scale").value = Value::V3([k * 100., k * 100., 100.]);
        }
    }
    if c.layers.is_empty() {
        return Err("SVG ini tidak memuat bentuk yang bisa diimpor".into());
    }
    let root = next_id();
    let notes = n.0.into_iter().map(|(k, n)| if n > 1 { format!("{k} ({n}x)") } else { k.to_string() }).collect();
    Ok(Scene { items: vec![(root, name.into(), ItemKind::Comp(c), None)], root, notes })
}
fn plain(g: &usvg::Group) -> bool {
    g.opacity().get() >= 1. && g.clip_path().is_none() && g.mask().is_none() && g.filters().is_empty() && g.blend_mode() == usvg::BlendMode::Normal
}
fn blend(b: usvg::BlendMode) -> Blend {
    use usvg::BlendMode as B;
    match b {
        B::Normal => Blend::Normal, B::Multiply => Blend::Multiply, B::Screen => Blend::Screen, B::Overlay => Blend::Overlay, B::Darken => Blend::Darken, B::Lighten => Blend::Lighten,
        B::ColorDodge => Blend::ColorDodge, B::ColorBurn => Blend::ColorBurn, B::HardLight => Blend::HardLight, B::SoftLight => Blend::SoftLight, B::Difference => Blend::Difference,
        B::Exclusion => Blend::Exclusion, B::Hue => Blend::Hue, B::Saturation => Blend::Saturation, B::Color => Blend::Color, B::Luminosity => Blend::Luminosity,
    }
}

const FILTER: &str = "filter (blur, bayangan) dilewati, pasang efeknya di layer";
/// Titik nol layer dan transform tambahan (untuk isi clip path dan mask).
#[derive(Clone, Copy)]
struct Cx {
    o: [f64; 2],
    t: Transform,
}
fn layer(nodes: &[usvg::Node], i: usize, size: [f64; 2], n: &mut Notes) -> Option<Vec<Layer>> {
    let k = nodes.first()?;
    let b = nodes.iter().map(|k| k.abs_stroke_bounding_box()).reduce(|a, b| usvg::Rect::from_ltrb(a.left().min(b.left()), a.top().min(b.top()), a.right().max(b.right()), a.bottom().max(b.bottom())).unwrap_or(a))?;
    // Titik jangkar di tengah isi, jadi rotasi dan skala langsung terasa wajar.
    // Dibulatkan: jangkar di tengah piksel akan mengaburkan tepi.
    let o = [((b.left() + b.right()) as f64 / 2.).round(), ((b.top() + b.bottom()) as f64 / 2.).round()];
    let cx = Cx { o, t: Transform::identity() };
    let name = if k.id().is_empty() { format!("{} {}", if matches!(k, usvg::Node::Text(_)) { "Text" } else { "Shape" }, i + 1) } else { k.id().to_string() };
    let mut l = Layer::new(&name, LayerKind::Shape, 10., size);
    l.tr_mut("position").value = Value::V3([o[0], o[1], 0.]);
    let (mut items, mut extra) = (vec![], None);
    match k {
        usvg::Node::Group(g) => {
            l.blend = blend(g.blend_mode());
            l.tr_mut("opacity").value = Value::Num(g.opacity().get() as f64 * 100.);
            if let Some(c) = g.clip_path() {
                clip(c, Cx { o, t: g.abs_transform() }, &mut l, n);
            }
            if let Some(m) = g.mask() {
                // Mask SVG menjadi layer sendiri yang dipakai sebagai track matte.
                let cx = Cx { o, t: g.abs_transform() };
                let mut v = vec![];
                children(m.root(), cx, &mut v, n);
                let mut k = Layer::new(&format!("{name} (mask)"), LayerKind::Shape, 10., size);
                k.tr_mut("position").value = Value::V3([o[0], o[1], 0.]);
                k.visible = false;
                k.root.child_mut("contents")?.items = v.into_iter().map(Node::Group).collect();
                if m.mask().is_some() { n.add("mask bertingkat disederhanakan") }
                l.matte = Some(Matte { layer: k.id, mode: if m.kind() == usvg::MaskType::Alpha { MatteMode::Alpha } else { MatteMode::Luma } });
                extra = Some(k);
            }
            if !g.filters().is_empty() { n.add(FILTER) }
            children(g, cx, &mut items, n);
        }
        k => node(k, cx, &mut items, n),
    }
    if items.is_empty() {
        return None;
    }
    l.root.child_mut("contents")?.items = items.into_iter().map(Node::Group).collect();
    Some([Some(l), extra].into_iter().flatten().collect())
}
fn unsupported(g: &usvg::Group, n: &mut Notes) {
    if g.mask().is_some() { n.add("mask di dalam grup dilewati") }
    if !g.filters().is_empty() { n.add(FILTER) }
}
/// Clip path grup menjadi mask layer.
fn clip(c: &usvg::ClipPath, cx: Cx, l: &mut Layer, n: &mut Notes) {
    fn paths(g: &usvg::Group, cx: Cx, v: &mut Vec<BPath>) {
        for k in g.children() {
            match k {
                usvg::Node::Group(g) => paths(g, cx, v),
                usvg::Node::Path(p) => v.extend(to_paths(p.data(), p.abs_transform().post_concat(cx.t), cx.o)),
                usvg::Node::Text(x) => paths(x.flattened(), Cx { t: x.abs_transform().post_concat(cx.t), ..cx }, v),
                _ => {}
            }
        }
    }
    let mut v = vec![];
    paths(c.root(), Cx { t: c.transform().post_concat(cx.t), ..cx }, &mut v);
    if c.clip_path().is_some() { n.add("clip path bertingkat disederhanakan") }
    if let Some(m) = l.root.child_mut("masks") {
        m.items = v.into_iter().filter(|p| p.pts.len() > 1).take(24).map(|p| Node::Group(new_group("mask", S).with("path", Value::Path(BPath { closed: true, ..p })))).collect();
    }
}
/// Anak grup, yang paling atas lebih dulu seperti susunan Contents.
fn children(g: &usvg::Group, cx: Cx, out: &mut Vec<Group>, n: &mut Notes) {
    for k in g.children().iter().rev() {
        node(k, cx, out, n);
    }
}
fn node(k: &usvg::Node, cx: Cx, out: &mut Vec<Group>, n: &mut Notes) {
    match k {
        usvg::Node::Group(g) => {
            let mut v = vec![];
            children(g, cx, &mut v, n);
            unsupported(g, n);
            if g.clip_path().is_some() { n.add("clip path di dalam grup dilewati") }
            if g.blend_mode() != usvg::BlendMode::Normal { n.add("mode blend di dalam grup dilewati") }
            if plain(g) && (g.id().is_empty() || v.len() < 2) {
                return out.extend(v);
            }
            let mut q = new_group("shape.group", S);
            if !g.id().is_empty() { q.name = g.id().into() }
            q.items = v.into_iter().map(Node::Group).collect();
            out.push(q.push(new_group("shape.transform", S).with("opacity", Value::Num(g.opacity().get() as f64 * 100.))));
        }
        usvg::Node::Path(p) => out.extend(path(p, cx, n)),
        usvg::Node::Text(t) => {
            let mut v = vec![];
            // Huruf yang sudah diuraikan memakai koordinat teksnya sendiri, belum transform-nya.
            children(t.flattened(), Cx { t: t.abs_transform().post_concat(cx.t), ..cx }, &mut v, n);
            let mut q = new_group("shape.group", S);
            q.name = t.chunks().iter().map(|c| c.text()).collect::<Vec<_>>().join(" ").chars().take(40).collect();
            q.items = v.into_iter().map(Node::Group).collect();
            out.push(q.push(new_group("shape.transform", S)));
            n.add("teks menjadi bentuk");
        }
        usvg::Node::Image(_) => n.add("gambar di dalam SVG dilewati"),
    }
}
fn to_paths(d: &usvg::tiny_skia_path::Path, t: Transform, o: [f64; 2]) -> Vec<BPath> {
    let Some(d) = d.clone().transform(t) else { return vec![] };
    let f = |p: usvg::tiny_skia_path::Point| [p.x as f64 - o[0], p.y as f64 - o[1]];
    let sub = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let mut v: Vec<BPath> = vec![];
    for s in d.segments() {
        let cur = |v: &mut Vec<BPath>, c1: Option<[f64; 2]>, c2: Option<[f64; 2]>, e: [f64; 2]| {
            let Some(p) = v.last_mut() else { return };
            if let (Some(l), Some(c)) = (p.pts.last_mut(), c1) { l.o = sub(c, l.p) }
            p.pts.push(BPt { p: e, i: c2.map_or([0.; 2], |c| sub(c, e)), o: [0.; 2] });
        };
        match s {
            PathSegment::MoveTo(p) => v.push(BPath { pts: vec![BPt { p: f(p), i: [0.; 2], o: [0.; 2] }], closed: false }),
            PathSegment::LineTo(p) => cur(&mut v, None, None, f(p)),
            PathSegment::QuadTo(c, p) => {
                let (c, e) = (f(c), f(p));
                let a = v.last().and_then(|p| p.pts.last()).map_or(e, |q| q.p);
                let m = |a: [f64; 2]| [a[0] + (c[0] - a[0]) * 2. / 3., a[1] + (c[1] - a[1]) * 2. / 3.];
                cur(&mut v, Some(m(a)), Some(m(e)), e);
            }
            PathSegment::CubicTo(a, b, p) => cur(&mut v, Some(f(a)), Some(f(b)), f(p)),
            PathSegment::Close => {
                let Some(p) = v.last_mut() else { continue };
                p.closed = true;
                // Titik penutup yang berimpit dengan titik awal digabung.
                if p.pts.len() > 2 {
                    let (a, z) = (p.pts[0], p.pts[p.pts.len() - 1]);
                    if (a.p[0] - z.p[0]).hypot(a.p[1] - z.p[1]) < 1e-3 {
                        p.pts[0].i = z.i;
                        p.pts.pop();
                    }
                }
            }
        }
    }
    v.retain(|p| p.pts.len() > 1);
    v
}
fn path(p: &usvg::Path, cx: Cx, n: &mut Notes) -> Option<Group> {
    if !p.is_visible() {
        return None;
    }
    let (t, o) = (p.abs_transform().post_concat(cx.t), cx.o);
    let mut g = new_group("shape.group", S);
    if !p.id().is_empty() { g.name = p.id().into() }
    for b in to_paths(p.data(), t, o) {
        g = g.push(new_group("shape.path", S).with("path", Value::Path(b)));
    }
    if g.items.is_empty() {
        return None;
    }
    let mut paints = vec![];
    if let Some(s) = p.stroke() {
        let k = (t.sx * t.sy - t.kx * t.ky).abs().sqrt() as f64;
        if let Some(q) = paint(s.paint(), s.opacity().get(), t, o, true, n) {
            let cap = match s.linecap() { usvg::LineCap::Butt => 0., usvg::LineCap::Round => 1., usvg::LineCap::Square => 2. };
            let join = match s.linejoin() { usvg::LineJoin::Round => 1., usvg::LineJoin::Bevel => 2., _ => 0. };
            let mut q = q.with("width", Value::Num(s.width().get() as f64 * k)).with("cap", Value::Num(cap)).with("join", Value::Num(join)).with("miter", Value::Num(s.miterlimit().get() as f64));
            if let Some([a, b, r @ ..]) = s.dasharray() {
                q = q.with("dash", Value::Num(*a as f64 * k)).with("gap", Value::Num(*b as f64 * k)).with("dash_offset", Value::Num(s.dashoffset() as f64 * k));
                if !r.is_empty() && r.chunks(2).any(|c| c != [*a, *b]) { n.add("pola garis putus disederhanakan") }
            }
            paints.push(q);
        }
    }
    if let Some(f) = p.fill() {
        if let Some(q) = paint(f.paint(), f.opacity().get(), t, o, false, n) {
            paints.push(q.with("rule", Value::Num((f.rule() == usvg::FillRule::EvenOdd) as u8 as f64)));
        }
    }
    // Yang lebih dulu dalam daftar tampil di atas.
    if p.paint_order() == usvg::PaintOrder::StrokeAndFill { paints.reverse() }
    if paints.is_empty() {
        return None;
    }
    for q in paints { g = g.push(q) }
    Some(g.push(new_group("shape.transform", S)))
}
fn paint(p: &usvg::Paint, op: f32, t: Transform, o: [f64; 2], stroke: bool, n: &mut Notes) -> Option<Group> {
    let rgb = |c: usvg::Color, a: f32| Value::Color([c.red as f64 / 255., c.green as f64 / 255., c.blue as f64 / 255., a as f64]);
    let grad = |b: &usvg::BaseGradient, radial: bool, a: [f32; 2], e: [f32; 2], n: &mut Notes| {
        if b.spread_method() != usvg::SpreadMethod::Pad { n.add("gradasi berulang disederhanakan") }
        let m = t.pre_concat(b.transform());
        let f = |p: [f32; 2]| { let mut q = usvg::tiny_skia_path::Point::from_xy(p[0], p[1]); m.map_point(&mut q); [q.x as f64 - o[0], q.y as f64 - o[1]] };
        let (mut a, mut e) = (f(a), f(e));
        if radial {
            // Lingkaran yang menjadi elips didekati dengan jari-jari rata-rata.
            let r = (m.sx * m.sy - m.kx * m.ky).abs().sqrt() as f64;
            let l = (m.sx.hypot(m.ky) as f64).max(1e-9);
            if (r / l - 1.).abs() > 0.05 { n.add("gradasi elips dibulatkan") }
            e = [a[0] + (e[0] - a[0]) * r / l, a[1] + (e[1] - a[1]) * r / l];
        }
        let s = b.stops();
        let (z0, z1) = (s.first()?, s.last()?);
        // Hentian pertama dan terakhir dijadikan ujung gradien.
        let (u, v) = (z0.offset().get() as f64, z1.offset().get() as f64);
        let mid: Vec<String> = if radial {
            // Radial harus tetap berpusat di awal, jadi ujung dalamnya ditulis sebagai warna tengah.
            s.iter().map(|s| (s, s.offset().get() as f64)).filter(|x| x.1 > 0. && x.1 < 1.).map(|(s, k)| hex(s, k)).collect()
        } else {
            let (p, q) = (a, e);
            a = [p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u];
            e = [p[0] + (q[0] - p[0]) * v.max(u + 1e-3), p[1] + (q[1] - p[1]) * v.max(u + 1e-3)];
            s[1..s.len() - 1].iter().map(|s| hex(s, (s.offset().get() as f64 - u) / (v - u).max(1e-3))).collect()
        };
        Some(new_group(if stroke { "shape.gstroke" } else { "shape.gfill" }, S).with("type", Value::Num(radial as u8 as f64)).with("start", Value::V2(a)).with("end", Value::V2(e))
            .with("color1", rgb(z0.color(), z0.opacity().get())).with("color2", rgb(z1.color(), z1.opacity().get())).with("stops", Value::Text(mid.join(", "))))
    };
    let g = match p {
        usvg::Paint::Color(c) => new_group(if stroke { "shape.stroke" } else { "shape.fill" }, S).with("color", rgb(*c, 1.)),
        usvg::Paint::LinearGradient(g) => grad(g, false, [g.x1(), g.y1()], [g.x2(), g.y2()], n)?,
        usvg::Paint::RadialGradient(g) => {
            if (g.fx() - g.cx()).hypot(g.fy() - g.cy()) > g.r().get() * 0.02 { n.add("titik fokus gradasi radial dipusatkan") }
            grad(g, true, [g.cx(), g.cy()], [g.cx() + g.r().get(), g.cy()], n)?
        }
        usvg::Paint::Pattern(_) => {
            n.add("isian pola dilewati");
            return None;
        }
    };
    Some(g.with("opacity", Value::Num(op as f64 * 100.)))
}
fn hex(s: &usvg::Stop, k: f64) -> String {
    let c = s.color();
    format!("{:.2}% #{:02x}{:02x}{:02x}{:02x}", k * 100., c.red, c.green, c.blue, (s.opacity().get() * 255.).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bm_render::{ContentCache, NoMedia, Renderer};
    fn render(s: &str) -> (Scene, bm_render::Buf) {
        let r = parse(s.as_bytes(), "x", None).unwrap();
        let p = Project { items: r.items.iter().map(|(i, n, k, f)| std::sync::Arc::new(Item { id: *i, name: n.clone(), folder: *f, kind: k.clone(), label: 0, note: String::new() })).collect(), ..Default::default() };
        let b = Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(r.root, 0., 1., true);
        (r, b)
    }
    #[test]
    fn layers_colors_and_order() {
        let (r, b) = render(r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="80">
            <rect id="dasar" width="100" height="80" fill="#0000ff"/>
            <g id="atas" transform="translate(50 40) scale(2)"><path d="M-10-10h20v20h-20z M-4-4v8h8v-8z" fill="red" fill-rule="evenodd"/></g></svg>"##);
        let ItemKind::Comp(c) = &r.items[0].2 else { panic!() };
        assert_eq!(c.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["atas", "dasar"]);
        assert_eq!(c.layers[0].tr("position").value.v2(), [50., 40.]);
        let px = |x: usize, y: usize| { let p = b.px[y * b.w + x]; [p[0], p[1], p[2]].map(|v| v.round() as i32) };
        assert_eq!((px(5, 5), px(35, 25), px(50, 40)), ([0, 0, 1], [1, 0, 0], [0, 0, 1]));
        assert!(r.notes.is_empty());
    }
    #[test]
    fn gradient_with_middle_stop_and_clip() {
        let (r, b) = render(r##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="20"><defs>
            <linearGradient id="g"><stop offset="0" stop-color="#f00"/><stop offset=".5" stop-color="#0f0"/><stop offset="1" stop-color="#00f"/></linearGradient>
            <clipPath id="c"><rect width="100" height="10"/></clipPath></defs>
            <rect width="100" height="20" fill="url(#g)" clip-path="url(#c)"/></svg>"##);
        let px = |x: usize, y: usize| b.px[y * b.w + x];
        assert!(px(50, 5)[1] > 0.95 && px(1, 5)[0] > 0.95 && px(98, 5)[2] > 0.95);
        assert!(px(50, 15)[0] > 0.99, "terpotong clip path");
        assert!(r.notes.is_empty(), "{:?}", r.notes);
    }
}
