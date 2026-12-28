//! Tata letak teks, animator per karakter, dan daftar font.
use crate::buf::{gauss, over, Buf};
use crate::vector::{coverage, paint, raster, stroke, Draw, Paint};
use bm_core::eval::Params;
use bm_core::noise::{hash, noise1};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use rustybuzz::{Face, UnicodeBuffer};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use tiny_skia::{FillRule, LineJoin, Path, PathBuilder, Stroke, Transform};

struct FontFile {
    data: Vec<u8>,
    index: u32,
}
struct Fonts {
    db: fontdb::Database,
    names: BTreeMap<String, fontdb::ID>,
    cache: Mutex<HashMap<fontdb::ID, Arc<FontFile>>>,
}
fn fonts() -> &'static Fonts {
    static F: OnceLock<Fonts> = OnceLock::new();
    F.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        for d in [&include_bytes!("../../../assets/fonts/Poppins-Regular.ttf")[..], include_bytes!("../../../assets/fonts/Poppins-Medium.ttf"), include_bytes!("../../../assets/fonts/Poppins-Bold.ttf"), include_bytes!("../../../assets/fonts/Anton-Regular.ttf"), include_bytes!("../../../assets/fonts/DMSans.ttf")] {
            db.load_font_data(d.to_vec());
        }
        let mut names = BTreeMap::new();
        for f in db.faces() {
            let Some((fam, _)) = f.families.first() else { continue };
            if fam.starts_with('.') {
                continue;
            }
            let w = match f.weight.0 { 0..=149 => "Thin", 150..=249 => "ExtraLight", 250..=349 => "Light", 350..=449 => "Regular", 450..=549 => "Medium", 550..=649 => "SemiBold", 650..=749 => "Bold", 750..=849 => "ExtraBold", _ => "Black" };
            let it = if f.style == fontdb::Style::Normal { "" } else { " Italic" };
            names.insert(format!("{fam} {w}{it}"), f.id);
        }
        Fonts { db, names, cache: Mutex::default() }
    })
}
/// Nama semua font terpasang, misalnya "Poppins Bold".
pub fn font_names() -> Vec<String> {
    fonts().names.keys().cloned().collect()
}
fn load(name: &str) -> Option<Arc<FontFile>> {
    let f = fonts();
    let id = *f.names.get(name).or_else(|| f.names.get("Poppins Bold")).or_else(|| f.names.values().next())?;
    let mut c = f.cache.lock().unwrap();
    if let Some(x) = c.get(&id) {
        return Some(x.clone());
    }
    let x = f.db.with_face_data(id, |d, index| Arc::new(FontFile { data: d.to_vec(), index }))?;
    c.insert(id, x.clone());
    Some(x)
}

struct Outline(PathBuilder);
impl OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) { self.0.move_to(x, -y) }
    fn line_to(&mut self, x: f32, y: f32) { self.0.line_to(x, -y) }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) { self.0.quad_to(a, -b, x, -y) }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) { self.0.cubic_to(a, -b, c, -d, x, -y) }
    fn close(&mut self) { self.0.close() }
}

struct Glyph {
    path: Option<Path>,
    x: f32,
    y: f32,
    adv: f32,
    line: usize,
    word: usize,
    space: bool,
}

/// Pengaruh selektor (0..1) pada unit ke-`i` dari `n`.
fn selector(shape: usize, s: f64, e: f64, i: usize, n: usize) -> f64 {
    let (s, e) = (s.min(e), s.max(e));
    let (a, b) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
    if shape == 0 {
        return ((b.min(e) - a.max(s)) / (b - a)).clamp(0., 1.);
    }
    let x = ((a + b) / 2. - s) / (e - s).max(1e-9);
    let c = x.clamp(0., 1.);
    let inside = (0. ..=1.).contains(&x);
    match shape {
        1 => c,
        2 => 1. - c,
        3 if inside => 1. - (2. * x - 1.).abs(),
        4 if inside => (1. - (2. * x - 1.).powi(2)).max(0.).sqrt(),
        5 if inside => 0.5 - 0.5 * (x * std::f64::consts::TAU).cos(),
        _ => 0.,
    }
}

struct Anim<'a> {
    p: Params<'a>,
    order: Vec<usize>,
    unit: Vec<Option<usize>>,
    n: usize,
}

/// Render layer teks pada skala tertentu.
pub fn render(tp: &Params, animators: Option<&bm_core::Group>, scale: f32) -> Option<Buf> {
    let raw = tp.get("text");
    let txt = match tp.i("case") { 1 => raw.text().to_uppercase(), 2 => raw.text().to_lowercase(), _ => raw.text().to_string() };
    let font = load(tp.get("font").text())?;
    let face = Face::from_slice(&font.data, font.index)?;
    let size = tp.f("size").max(0.1);
    let k = size / face.units_per_em() as f32;
    let (track, lead) = (tp.f("tracking") / 1000. * size, tp.f("leading") / 100. * size);
    let mut gl: Vec<Glyph> = vec![];
    let mut word = 0;
    let mut nlines = 0;
    for (li, line) in txt.replace('\r', "\n").split('\n').enumerate() {
        nlines = li + 1;
        let mut b = UnicodeBuffer::new();
        b.push_str(line);
        let sh = rustybuzz::shape(&face, &[], b);
        let mut x = 0.;
        for (i, p) in sh.glyph_infos().iter().zip(sh.glyph_positions()) {
            let mut o = Outline(PathBuilder::new());
            let _ = face.outline_glyph(GlyphId(i.glyph_id as u16), &mut o);
            let space = line[i.cluster as usize..].chars().next().is_none_or(char::is_whitespace);
            if space {
                word += 1;
            }
            let path = o.0.finish().and_then(|q| q.transform(Transform::from_scale(k, k)));
            let adv = p.x_advance as f32 * k + track;
            gl.push(Glyph { path, x: x + p.x_offset as f32 * k, y: li as f32 * lead - p.y_offset as f32 * k, adv, line: li, word, space });
            x += adv;
        }
        word += 1;
    }
    let anims: Vec<Anim> = animators.into_iter().flat_map(|g| g.groups()).filter(|g| g.enabled).map(|g| {
        let p = Params { group: g, ..*tp };
        let based = p.i("based");
        let mut ids: Vec<usize> = vec![];
        let mut unit = vec![];
        for (i, q) in gl.iter().enumerate() {
            let id = match based { 1 if q.space => { unit.push(None); continue } 2 if q.space => { unit.push(None); continue } 2 => q.word, 3 => q.line, _ => i };
            if ids.last() != Some(&id) {
                ids.push(id);
            }
            unit.push(Some(ids.len() - 1));
        }
        let n = ids.len().max(1);
        let mut order: Vec<usize> = (0..n).collect();
        if p.b("random") {
            let s = p.n("seed") as u64;
            for i in (1..n).rev() {
                order.swap(i, (hash(s ^ hash(i as u64)) % (i as u64 + 1)) as usize);
            }
        }
        Anim { p, order, unit, n }
    }).collect();
    // Bobot tiap animator per glyph.
    let weight = |a: &Anim, i: usize| -> f32 {
        let Some(u) = a.unit[i] else { return 0. };
        let (o, amt) = (a.p.n("offset") / 100., a.p.n("amount") / 100.);
        let mut w = selector(a.p.i("shape"), a.p.n("start") / 100. + o, a.p.n("end") / 100. + o, a.order[u], a.n) * amt;
        let wg = a.p.n("wiggle");
        if wg > 0. {
            w *= noise1(a.p.layer.local(a.p.t) * wg, hash(u as u64 ^ 0x5eed)) * 1.4;
        }
        w as f32
    };
    // Tracking animator menggeser glyph sesudahnya, lalu tiap baris diratakan.
    let mut lx = vec![0f32; nlines];
    for i in 0..gl.len() {
        let ex: f32 = anims.iter().map(|a| a.p.f("tracking") / 1000. * size * weight(a, i)).sum();
        let l = gl[i].line;
        gl[i].x += lx[l];
        lx[l] += ex;
        gl[i].adv += ex;
    }
    let mut width = vec![0f32; nlines];
    for g in &gl {
        width[g.line] = width[g.line].max(g.x + g.adv - track);
    }
    let al = tp.i("align");
    let (fill, sc, sw) = (tp.c("fill"), tp.c("stroke"), tp.f("stroke_width"));
    let (fill_on, base) = (tp.b("fill_on"), tp.f("baseline"));
    let mut plain: Vec<Draw> = vec![];
    let mut soft: Vec<(Vec<Draw>, f32)> = vec![];
    for (i, g) in gl.iter().enumerate() {
        let Some(path) = &g.path else { continue };
        let shift = match al { 0 => 0., 1 => -width[g.line] / 2., _ => -width[g.line] };
        let (mut pos, mut s, mut r, mut op, mut bl, mut col) = ([g.x + shift, g.y - base], [1f32; 2], 0., 1., 0., fill);
        for a in &anims {
            let w = weight(a, i);
            if w == 0. {
                continue;
            }
            let (dp, ds) = (a.p.v2("position"), a.p.v2("scale"));
            pos[0] += dp[0] as f32 * w;
            pos[1] += dp[1] as f32 * w;
            s[0] *= 1. + (ds[0] as f32 / 100. - 1.) * w;
            s[1] *= 1. + (ds[1] as f32 / 100. - 1.) * w;
            r += a.p.f("rotation") * w;
            op *= (1. + (a.p.f("opacity") / 100. - 1.) * w).clamp(0., 1.);
            bl += a.p.f("blur") * w.abs();
            if a.p.b("color_on") {
                col = crate::buf::mix(col, a.p.c("color"), w.clamp(0., 1.));
            }
        }
        if op <= 0.001 {
            continue;
        }
        let cx = (g.adv - track) / 2.;
        let t = Transform::from_translate(-cx, 0.).post_scale(s[0], s[1]).post_concat(Transform::from_rotate(r)).post_translate(cx + pos[0], pos[1]);
        let mut d = vec![];
        if sw > 0. {
            if let Some(q) = stroke(path, &Stroke { width: sw, line_join: LineJoin::Round, ..Default::default() }) {
                d.push(Draw { path: q, rule: FillRule::Winding, t, paint: Paint::Solid(sc), opacity: op });
            }
        }
        if fill_on {
            d.push(Draw { path: path.clone(), rule: FillRule::Winding, t, paint: Paint::Solid(col), opacity: op });
        }
        if bl > 0.05 { soft.push((d, bl)) } else { plain.extend(d) }
    }
    // Semua stroke di bawah fill, supaya huruf berdempetan tetap bersih.
    let _ = coverage;
    let mut out = raster(&plain, scale);
    for (d, b) in soft {
        let Some(g) = raster(&d, scale) else { continue };
        let sg = b * g.scale / 2.;
        let g = gauss(&g.pad((sg * 3.) as usize + 1), sg, sg, false);
        out = Some(match out {
            None => g,
            Some(o) => union(o, &g),
        });
    }
    let _ = paint;
    out
}
fn union(a: Buf, b: &Buf) -> Buf {
    let (x0, y0) = (a.ox.min(b.ox), a.oy.min(b.oy));
    let (x1, y1) = ((a.ox + a.w as i32).max(b.ox + b.w as i32), (a.oy + a.h as i32).max(b.oy + b.h as i32));
    let mut o = a.window(x0, y0, (x1 - x0) as usize, (y1 - y0) as usize);
    let (dx, dy) = (x0 - b.ox, y0 - b.oy);
    o.map(|x, y, p| over(b.get(x as i32 + dx, y as i32 + dy), p));
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selector_shapes() {
        assert_eq!(selector(0, 0., 0.5, 0, 4), 1.);
        assert_eq!(selector(0, 0., 0.5, 3, 4), 0.);
        assert_eq!(selector(0, 0., 0.125, 0, 4), 0.5);
        assert_eq!(selector(1, -1., 0., 0, 4), 1.);
        assert_eq!(selector(1, 1., 2., 3, 4), 0.);
        assert!(selector(3, 0., 1., 1, 3) > 0.99);
    }
    #[test]
    fn bundled_font_exists() {
        assert!(font_names().iter().any(|n| n == "Poppins Bold"));
    }
}
