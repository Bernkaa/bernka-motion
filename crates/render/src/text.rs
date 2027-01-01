//! Tata letak teks, animator per karakter, dan daftar font.
use crate::buf::{gauss, over, Buf};
use crate::vector::{raster, stroke, Draw, Paint};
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
/// Nama font di sini untuk nama PostScript, misalnya "Poppins-Bold".
pub fn font_by_postscript(ps: &str) -> Option<String> {
    let f = fonts();
    f.names.iter().find(|(_, id)| f.db.face(**id).is_some_and(|x| x.post_script_name.eq_ignore_ascii_case(ps))).map(|(n, _)| n.clone())
}
/// Nama semua font terpasang, misalnya "Poppins Bold".
pub fn font_names() -> Vec<String> {
    fonts().names.keys().cloned().collect()
}
/// Sumbu font variabel: (tanda, terkecil, bawaan, terbesar). Kosong untuk font biasa.
pub fn axes(name: &str) -> Arc<Vec<(String, f32, f32, f32)>> {
    type C = Mutex<HashMap<String, Arc<Vec<(String, f32, f32, f32)>>>>;
    static M: OnceLock<C> = OnceLock::new();
    M.get_or_init(Default::default).lock().unwrap().entry(name.into()).or_insert_with(|| Arc::new(load(name).and_then(|f| Some(Face::from_slice(&f.data, f.index)?.variation_axes().into_iter().filter(|a| !a.hidden).map(|a| (a.tag.to_string(), a.min_value, a.def_value, a.max_value)).collect())).unwrap_or_default())).clone()
}
fn load(name: &str) -> Option<Arc<FontFile>> {
    let f = fonts();
    let id = *f.names.get(name).or_else(|| f.names.get(&font_by_postscript(name)?)).or_else(|| f.names.get("Poppins Bold")).or_else(|| f.names.values().next())?;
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
    /// Nomor hurufnya di teks yang sudah diubah kapitalnya.
    src: usize,
    /// Gaya, nomor glyph, dan penempatan garis luarnya; dipakai saat bentuknya dihitung ulang.
    st: usize,
    gid: Option<GlyphId>,
    fit: Transform,
}
/// Satu huruf hasil pembentukan font, dalam piksel layer.
struct Raw {
    at: usize,
    id: u16,
    st: usize,
    /// Lebar huruf dan langkah ke huruf berikutnya.
    w: f32,
    adv: f32,
    off: [f32; 2],
    k: f32,
}
/// Gaya satu kelompok huruf.
struct Look {
    font: Arc<FontFile>,
    axes: [(&'static [u8; 4], f32); 4],
    size: f32,
    full: f32,
    track: f32,
    fill: [f32; 4],
    fill_on: bool,
    stroke: [f32; 4],
    sw: f32,
    base: f32,
    hs: f32,
    vs: f32,
    bold: bool,
    italic: bool,
}
impl Look {
    fn face(&self, more: f32) -> Option<Face<'_>> {
        let mut f = Face::from_slice(&self.font.data, self.font.index)?;
        let def = |f: &Face, t: &[u8; 4]| f.variation_axes().into_iter().find(|a| a.tag == rustybuzz::ttf_parser::Tag::from_bytes(t)).map(|a| (a.def_value, a.min_value, a.max_value));
        let v: Vec<rustybuzz::Variation> = self.axes.iter().enumerate().filter_map(|(i, (t, x))| {
            let (d, lo, hi) = def(&f, t)?;
            let x = if *x == 0. { d } else { *x } + if i == 0 { more } else { 0. };
            (x != d).then(|| rustybuzz::Variation { tag: rustybuzz::ttf_parser::Tag::from_bytes(t), value: x.clamp(lo, hi) })
        }).collect();
        if !v.is_empty() { f.set_variations(&v) }
        Some(f)
    }
    /// Skala dan letak garis luar huruf; pada teks tegak digeser supaya berpusat di garisnya.
    fn fit(&self, k: f32, orient: usize, up: bool, w: f32) -> Transform {
        let t = if self.hs == 1. && self.vs == 1. { Transform::from_scale(k, k) } else { Transform::from_scale(k * self.hs, k * self.vs) };
        let t = if self.italic { t.post_concat(Transform::from_row(1., 0., -0.21, 1., 0., 0.)) } else { t };
        match (orient, up) { (0, _) => t, (_, false) => t.post_translate(0., self.size * 0.35), _ => t.post_translate(-w / 2., self.size * 0.88).post_concat(Transform::from_rotate(-90.)) }
    }
}
/// Aksara yang tetap tegak pada teks vertikal.
fn upright(c: char) -> bool {
    matches!(c as u32, 0x1100..=0x11ff | 0x2e80..=0xa4cf | 0xac00..=0xd7af | 0xf900..=0xfaff | 0xfe30..=0xfe4f | 0xff00..=0xffef | 0x1f300..=0x1faff | 0x20000..=0x3ffff)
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
    /// Selector tambahan di dalam animator ini.
    more: Vec<Anim<'a>>,
    order: Vec<usize>,
    unit: Vec<Option<usize>>,
    n: usize,
}

/// Selector lengkap: Units, Smoothness, Ease High dan Ease Low. Hasilnya 0..1 sebelum dikalikan Amount.
fn range(p: &Params, u: usize, n: usize) -> f64 {
    let index = p.i("units") == 1;
    let k = if index { n as f64 } else { 100. };
    let (s, e, o) = (p.n("start") / k, p.n("end") / k, p.n("offset") / k);
    let shape = p.i("shape");
    let mut w = selector(shape, s + o, e + o, u, n);
    let smooth = p.n("smooth") / 100.;
    if shape == 0 && smooth < 1. {
        // Tanpa kehalusan, huruf menyala atau mati sekaligus.
        let hard = if w >= 0.5 { 1. } else { 0. };
        w = if smooth <= 0. { hard } else { ((w - 0.5) / smooth + 0.5).clamp(0., 1.) };
    }
    let (hi, lo) = (p.n("ease_hi") / 100., p.n("ease_lo") / 100.);
    if (hi, lo) != (0., 0.) && shape > 0 {
        // Kurva Hermite dengan kemiringan ujung diatur Ease: 100 = mendatar, -100 = curam.
        let (a, b) = (1. - lo, 1. - hi);
        let (t, t2, t3) = (w, w * w, w * w * w);
        w = ((t3 - 2. * t2 + t) * a + (-2. * t3 + 3. * t2) + (t3 - t2) * b).clamp(0., 1.);
    }
    w
}
fn combine(mode: usize, a: f64, b: f64) -> f64 {
    match mode { 0 => (a + b).min(1.), 1 => (a - b).max(-1.), 2 => a * b, 3 => a.min(b), 4 => a.max(b), _ => (a - b).abs() }
}
/// Garis luar semua huruf setelah animator, untuk dijadikan benda 3D.
pub fn draws(tp: &Params, animators: Option<&bm_core::Group>) -> Option<Vec<Draw>> {
    let (mut a, soft) = layout(tp, animators, None)?;
    a.extend(soft.into_iter().flat_map(|s| s.0));
    Some(a)
}
/// Garis luar tiap bagian teks tanpa kotak, kursor, dan garis tepinya, sebagai kurva Bezier yang bisa diedit.
pub fn outlines(tp: &Params, animators: Option<&bm_core::Group>) -> Vec<Vec<bm_core::BPath>> {
    let mut g = tp.group.clone();
    for (k, v) in [("stroke_width", 0.), ("box_on", 0.), ("cursor", 0.), ("fill_on", 1.)] {
        if let Some(p) = g.prop_mut(k) { p.keys.clear(); p.expr = None; p.value = bm_core::Value::Num(v) }
    }
    let Some((mut v, soft)) = layout(&Params { group: &g, ..*tp }, animators, None) else { return vec![] };
    v.extend(soft.into_iter().flat_map(|s| s.0));
    v.iter().map(|d| crate::vector::from_skia(&d.path, d.t)).filter(|v| !v.is_empty()).collect()
}
/// Render layer teks pada skala tertentu.
pub fn render(tp: &Params, animators: Option<&bm_core::Group>, scale: f32) -> Option<Buf> {
    let (plain, soft) = layout(tp, animators, None)?;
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
    out
}
/// Letak kursor sebelum sebuah huruf: titik di garis dasar, arah ke atas setinggi hurufnya, dan nomor barisnya.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caret { pub p: [f32; 2], pub up: [f32; 2], pub line: usize }
/// Letak kursor untuk tiap huruf teks sumber (jumlahnya satu lebih banyak daripada hurufnya), tanpa animator.
pub fn carets(tp: &Params) -> Vec<Caret> {
    let mut g = tp.group.clone();
    for (k, v) in [("reveal", 100.), ("scramble", 0.), ("cursor", 0.), ("on_path", 0.)] { if let Some(p) = g.prop_mut(k) { p.keys.clear(); p.expr = None; p.value = bm_core::Value::Num(v) } }
    let mut v = vec![];
    layout(&Params { group: &g, ..*tp }, None, Some(&mut v));
    v
}
/// Huruf tajam, dan huruf yang dikaburkan beserta radiusnya.
#[allow(clippy::type_complexity)]
fn layout(tp: &Params, animators: Option<&bm_core::Group>, probe: Option<&mut Vec<Caret>>) -> Option<(Vec<Draw>, Vec<(Vec<Draw>, f32)>)> {
    let raw = tp.get("text");
    let case = tp.i("case");
    let plain_text = raw.text().replace('\r', "\n");
    // Huruf besar bisa lebih panjang (ß menjadi SS); `from` mengingat huruf asalnya untuk gayanya.
    let mut txt = String::new();
    let (mut from, mut small) = (vec![], vec![]);
    for (i, c) in plain_text.chars().enumerate() {
        match case { 1 => txt.extend(c.to_uppercase()), 2 => txt.extend(c.to_lowercase()), 3 => txt.extend(c.to_uppercase()), _ => txt.push(c) }
        let m = match case { 1 | 3 => c.to_uppercase().count(), 2 => c.to_lowercase().count(), _ => 1 };
        for _ in 0..m { from.push(i); small.push(case == 3 && c.is_lowercase()) }
    }
    let size = tp.f("size").max(0.1);
    let (track, lead) = (tp.f("tracking") / 1000. * size, tp.f("leading") / 100. * size);
    let axes = [(b"wght", tp.f("wght")), (b"wdth", tp.f("wdth")), (b"slnt", tp.f("slnt")), (b"opsz", tp.f("opsz"))];
    let runs = bm_core::rich::parse(tp.get("runs").text());
    let rich = !runs.is_empty() || case == 3;
    let (mut styles, mut keys): (Vec<Look>, Vec<(bm_core::rich::Style, bool)>) = (vec![], vec![]);
    let base_look = |st: &bm_core::rich::Style, small: bool| -> Option<Look> {
        let sc = st.script.map_or(tp.i("script"), |v| v as usize);
        let full = st.size.map_or(size, |v| v as f32).max(0.1);
        let sz = full * if small { 0.75 } else { 1. } * if sc > 0 { 0.583 } else { 1. };
        let f = |v: Option<f64>, k: &str| v.map_or_else(|| tp.f(k), |v| v as f32);
        let c = |v: Option<[f64; 4]>, k: &str| v.map_or_else(|| tp.c(k), |v| v.map(|v| v as f32));
        let b = |v: Option<bool>, k: &str| v.unwrap_or_else(|| tp.b(k));
        let mut ax = axes;
        if let Some(w) = st.wght { ax[0].1 = w as f32 }
        Some(Look { font: load(st.font.as_deref().unwrap_or(tp.get("font").text()))?, axes: ax, size: sz, full, track: f(st.tracking, "tracking") / 1000. * sz, fill: c(st.fill, "fill"), fill_on: b(st.fill_on, "fill_on"), stroke: c(st.stroke, "stroke"), sw: f(st.stroke_width, "stroke_width"), base: f(st.baseline, "baseline") + match sc { 1 => full * 0.333, 2 => -full * 0.333, _ => 0. }, hs: f(st.hscale, "hscale") / 100., vs: f(st.vscale, "vscale") / 100., bold: b(st.bold, "bold"), italic: b(st.italic, "italic") })
    };
    styles.push(base_look(&Default::default(), false)?);
    keys.push(Default::default());
    // Gaya tiap huruf.
    let sty: Vec<usize> = if !rich { vec![] } else { from.iter().zip(&small).map(|(i, sm)| {
        let k = (bm_core::rich::at(&runs, *i), *sm);
        if let Some(n) = keys.iter().position(|q| *q == k) { return n }
        match base_look(&k.0, k.1) { Some(l) => { styles.push(l); keys.push(k); styles.len() - 1 } None => 0 }
    }).collect() };
    let faces: Vec<Face> = styles.iter().map(|l| l.face(0.)).collect::<Option<_>>()?;
    let face = &faces[0];
    let k = size / face.units_per_em() as f32;
    let orient = tp.i("orient");
    let up = |c: char| orient == 2 || orient == 1 && upright(c);
    // Ketikan: `head` = batas huruf yang tampak, `calm` = batas huruf yang sudah tenang.
    let chars = txt.chars().filter(|c| *c != '\n').count() as f32;
    let (zone, reveal) = (tp.f("scramble").round(), (tp.f("reveal") / 100.).clamp(0., 1.));
    let calm = if zone > 0. { reveal * (chars + zone) - zone } else { reveal * chars };
    let head = (calm + zone).min(chars);
    let lt = tp.layer.local(tp.t);
    let set: Vec<char> = match tp.i("scr_set") { 1 => "0123456789", 2 => "01", 3 => "#$%&@*+=<>/?!{}[]", 4 => "ABCDEFGHJKLMNPQRSTUVWXYZ0123456789", _ => "ABCDEFGHIJKLMNOPQRSTUVWXYZ" }.chars().collect();
    let tick = (lt * tp.n("scr_rate")).floor() as i64 as u64;
    let mut seen = 0f32;
    // Letak kursor: baris dan posisi sesudah huruf terakhir yang tampak.
    let mut caret = (0usize, 0f32);
    let mut gl: Vec<Glyph> = vec![];
    let mut word = 0;
    let mut nlines = 0;
    // Baris panjang dipotong di spasi; spasinya tetap di ujung baris supaya urutan huruf tidak berubah.
    let wrap = tp.f("wrap");
    let (ind_l, ind_r, ind_f, sp_b, sp_a) = (tp.f("ind_l"), tp.f("ind_r"), tp.f("ind_f"), tp.f("sp_b"), tp.f("sp_a"));
    let source = txt;
    // Bentuk sepotong baris; `c0` = nomor huruf pertamanya di seluruh teks.
    let shape = |line: &str, c0: usize| -> Vec<Raw> {
        let mut out = vec![];
        let mut go = |s: &str, off: usize, st: usize| {
            let mut b = UnicodeBuffer::new();
            b.push_str(s);
            let (l, f) = (&styles[st], &faces[st]);
            let kk = l.size / f.units_per_em() as f32;
            let sh = rustybuzz::shape(f, &[], b);
            for (i, p) in sh.glyph_infos().iter().zip(sh.glyph_positions()) {
                let at = off + i.cluster as usize;
                let c = line[at..].chars().next().unwrap_or(' ');
                let w = p.x_advance as f32 * kk * l.hs;
                let adv = if up(c) && !c.is_whitespace() { l.size } else { w };
                out.push(Raw { at, id: i.glyph_id as u16, st, w, adv: adv + if st == 0 { track } else { l.track }, off: [p.x_offset as f32 * kk * l.hs, p.y_offset as f32 * kk * l.vs], k: kk });
            }
        };
        if sty.is_empty() { go(line, 0, 0); return out }
        let (mut a, mut cur) = (0, None);
        for (n, (at, _)) in line.char_indices().enumerate() {
            let st = sty.get(c0 + n).copied().unwrap_or(0);
            if cur.is_some_and(|c| c != st) { go(&line[a..at], a, cur.unwrap_or(0)); a = at }
            cur = Some(st);
        }
        if let Some(c) = cur { go(&line[a..], a, c) }
        out
    };
    // (isi baris, nomor huruf pertama, baris pertama paragraf, baris terakhir paragraf)
    let mut rows: Vec<(&str, usize, bool, bool)> = vec![];
    let mut c0 = 0;
    for line in source.split('\n') {
        let n = line.chars().count();
        if wrap <= 0. { rows.push((line, c0, true, true)); c0 += n + 1; continue }
        let (mut from, mut cut, mut x, mut at_cut, mut first) = (0, None, 0f32, 0f32, true);
        for r in shape(line, c0) {
            let at = r.at;
            let c = line[at..].chars().next().unwrap_or(' ');
            let w = r.adv;
            let room = (wrap - ind_l - ind_r - if first { ind_f } else { 0. }).max(1.);
            if x + w - if r.st == 0 { track } else { styles[r.st].track } > room && !c.is_whitespace() {
                // Kata yang lebih panjang daripada kotaknya dipotong di hurufnya.
                let (e, used) = cut.filter(|e| *e > from).map_or((at, x), |e| (e, at_cut));
                if e > from { rows.push((&line[from..e], c0 + line[..from].chars().count(), first, false)); from = e; x -= used; cut = None; first = false }
            }
            x += w;
            if c.is_whitespace() { cut = Some(at + c.len_utf8()); at_cut = x }
        }
        rows.push((&line[from..], c0 + line[..from].chars().count(), first, true));
        c0 += n + 1;
    }
    // Letak tiap baris: huruf terbesar di baris itu menentukan jaraknya.
    let mut row_y: Vec<f32> = vec![];
    let fancy = rich || sp_b != 0. || sp_a != 0.;
    let mut y_at = 0f32;
    for (li, (line, c0, first, last)) in rows.iter().enumerate() {
        if !fancy { row_y.push(li as f32 * lead); continue }
        let big = if sty.is_empty() { size } else { (*c0..*c0 + line.chars().count().max(1)).map(|i| styles[sty.get(i).copied().unwrap_or(0)].full).fold(0., f32::max) };
        if li > 0 { y_at += lead * big / size + if *first { sp_b } else { 0. } }
        row_y.push(y_at);
        if *last { y_at += sp_a }
    }
    let (firsts, lasts): (Vec<bool>, Vec<bool>) = rows.iter().map(|r| (r.2, r.3)).unzip();
    for (li, (line, c0, ..)) in rows.iter().enumerate() {
        nlines = li + 1;
        let mut x = 0.;
        for r in shape(line, *c0) {
            let mut o = Outline(PathBuilder::new());
            let (l, face) = (&styles[r.st], &faces[r.st]);
            let c = line[r.at..].chars().next();
            let space = c.is_none_or(char::is_whitespace);
            let at = seen + line[..r.at].chars().count() as f32;
            let mut dx = 0.;
            let mut gid = None;
            if at + 0.5 < head || head >= chars {
                let id = GlyphId(r.id);
                if at + 0.5 > calm && zone > 0. && !space {
                    // Huruf acak ditaruh di tengah ruang huruf aslinya supaya kalimatnya tidak bergoyang.
                    let q = set[(hash(tick.wrapping_mul(0x9E37_79B9) ^ hash(at as u64 + 77)) % set.len() as u64) as usize];
                    let q = if c.is_some_and(char::is_lowercase) { q.to_ascii_lowercase() } else { q };
                    let q = face.glyph_index(q).unwrap_or(id);
                    dx = (r.w - face.glyph_hor_advance(q).unwrap_or(0) as f32 * r.k * l.hs) / 2.;
                    let _ = face.outline_glyph(q, &mut o);
                    gid = Some(q);
                } else {
                    let _ = face.outline_glyph(id, &mut o);
                    gid = Some(id);
                }
                caret = (li, x + r.adv - if r.st == 0 { track } else { l.track });
            }
            if space {
                word += 1;
            }
            let fit = l.fit(r.k, orient, c.is_some_and(&up), r.w);
            let path = o.0.finish().and_then(|q| q.transform(fit));
            gl.push(Glyph { path, x: x + dx + r.off[0], y: row_y[li] - r.off[1], adv: r.adv, line: li, word, space, src: c0 + line[..r.at].chars().count(), st: r.st, gid, fit });
            x += r.adv;
        }
        word += 1;
        if head > seen && line.is_empty() { caret = (li, 0.) }
        seen += line.chars().count() as f32;
    }
    // Kursor diam saat mengetik dan berkedip saat berhenti.
    let cur = tp.i("cursor");
    if cur > 0 && (reveal > 0. && reveal < 1. || (lt * 2.).rem_euclid(2.) < 1.) {
        let (h, w) = (size * 0.72, size * 0.5);
        let r = match cur { 1 => tiny_skia::Rect::from_xywh(size * 0.05, -h, (size * 0.06).max(1.), h * 1.1), 2 => tiny_skia::Rect::from_xywh(size * 0.05, size * 0.06, w, (size * 0.07).max(1.)), _ => tiny_skia::Rect::from_xywh(size * 0.05, -h, w, h) };
        if let Some(r) = r { gl.push(Glyph { path: Some(PathBuilder::from_rect(r)), x: caret.1, y: row_y.get(caret.0).copied().unwrap_or(0.), adv: track, line: caret.0, word, space: false, src: usize::MAX, st: 0, gid: None, fit: Transform::identity() }) }
    }
    fn plan<'a>(g: &'a bm_core::Group, tp: &Params<'a>, gl: &[Glyph]) -> Anim<'a> {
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
        Anim { p, more: g.groups().filter(|s| s.enabled && s.kind.starts_with("sel.")).map(|s| plan(s, tp, gl)).collect(), order, unit, n }
    }
    let anims: Vec<Anim> = animators.into_iter().flat_map(|g| g.groups()).filter(|g| g.enabled).map(|g| plan(g, tp, &gl)).collect();
    // Bobot tiap animator per glyph.
    let weights: Vec<Vec<f32>> = anims.iter().map(|a| {
        let wg = a.p.n("wiggle");
        let first = a.p.i("mode");
        // Ekspresi pada Amount dihitung untuk tiap huruf, seperti Expression Selector.
        let ex = a.p.group.prop("amount").and_then(|q| q.expr.as_deref().filter(|_| q.expr_on));
        let (each, own) = (ex.is_some_and(|s| ["textIndex", "textTotal", "selectorValue"].iter().any(|k| s.contains(k))), ex.is_some_and(|s| s.contains("selectorValue")));
        let all = if each { 1. } else { a.p.n("amount") / 100. };
        let one: Vec<f32> = (0..a.n).map(|u| {
            let w = range(&a.p, a.order[u], a.n);
            let amt = if each { bm_core::expr::with_text(a.order[u] + 1, a.n, w * 100., || a.p.n("amount")) / 100. } else { all };
            let mut w = if own { amt } else { w * amt };
            if wg > 0. { w *= noise1(a.p.layer.local(a.p.t) * wg, hash(u as u64 ^ 0x5eed)) * 1.4 }
            // Mode selector pertama: Subtract membalik pilihannya.
            if first == 1 { w = all - w }
            w as f32
        }).collect();
        let mut out: Vec<f32> = a.unit.iter().map(|u| u.map_or(0., |u| one[u])).collect();
        for m in &a.more {
            let p = &m.p;
            let lt = p.layer.local(p.t);
            let v: Vec<f64> = (0..m.n).map(|u| match p.group.kind.as_str() {
                "sel.wiggly" => {
                    let co = 1. - p.n("corr") / 100.;
                    let k = noise1(lt * p.n("speed") + p.n("tphase") / 360. + (u as f64 * co * 0.9) + p.n("sphase") / 360., hash(p.n("seed") as u64 ^ 0x77)) * 0.5 + 0.5;
                    (p.n("min") + (p.n("max") - p.n("min")) * k) / 100.
                }
                "sel.expr" => bm_core::expr::with_text(m.order[u] + 1, m.n, 100., || p.n("amount")) / 100.,
                _ => range(p, m.order[u], m.n) * p.n("amount") / 100.,
            }).collect();
            let mode = if p.group.kind == "sel.expr" { 2 } else { p.i("mode") };
            for (o, u) in out.iter_mut().zip(&m.unit) { *o = combine(mode, *o as f64, u.map_or(0., |u| v[u])) as f32 }
        }
        out
    }).collect();
    let weight = |a: usize, i: usize| weights[a][i];
    // Tracking animator menggeser glyph sesudahnya, lalu tiap baris diratakan.
    let mut lx = vec![0f32; nlines];
    for i in 0..gl.len() {
        let ex: f32 = anims.iter().enumerate().map(|(k, a)| a.p.f("tracking") / 1000. * size * weight(k, i)).sum();
        let l = gl[i].line;
        gl[i].x += lx[l];
        lx[l] += ex;
        gl[i].adv += ex;
    }
    let mut width = vec![0f32; nlines];
    for g in gl.iter().filter(|g| wrap <= 0. || !g.space) {
        width[g.line] = width[g.line].max(g.x + g.adv - if g.st == 0 { track } else { styles[g.st].track });
    }
    let al = tp.i("align");
    // Justify: sisa lebar dibagi ke spasi di antara kata; baris terakhir ikut pilihannya.
    let room = |l: usize| wrap - ind_l - ind_r - if firsts.get(l) == Some(&true) { ind_f } else { 0. };
    if al >= 3 && wrap > 0. {
        for l in 0..nlines {
            if lasts.get(l) == Some(&true) && al != 6 { continue }
            let end = gl.iter().rposition(|g| g.line == l && !g.space).unwrap_or(0);
            let gaps = gl[..end].iter().filter(|g| g.line == l && g.space).count();
            let add = (room(l) - width[l]) / gaps.max(1) as f32;
            if gaps == 0 || add <= 0. { continue }
            let mut acc = 0.;
            for g in gl[..=end].iter_mut().filter(|g| g.line == l) { g.x += acc; if g.space { acc += add; g.adv += add } }
            width[l] = room(l);
        }
    }
    let al = match al { 3 | 6 => 0, 4 => 1, 5 => 2, a => a };
    let justify = tp.i("align") >= 3 && wrap > 0.;
    // Titik awal tiap baris terhadap titik teks.
    let start_x = |l: usize| { let w = width[l]; let i = ind_l + if firsts.get(l) == Some(&true) { ind_f } else { 0. }; if justify { i + match al { 0 => 0., 1 => (room(l) - w) / 2., _ => room(l) - w } } else { match al { 0 => i, 1 => -w / 2. + (i - ind_r) / 2., _ => -w - ind_r } } };
    let base = tp.f("baseline");
    if let Some(out) = probe {
        let n = plain_text.chars().count();
        let first = |i: usize| from.iter().position(|f| *f == i).unwrap_or(from.len());
        // Baris yang memuat letak itu; di batas baris yang terlipat, kursor ikut baris berikutnya.
        for i in 0..=n {
            let k = first(i);
            let l = rows.iter().rposition(|r| r.1 <= k).unwrap_or(0);
            let st = sty.get(k.min(sty.len().saturating_sub(1))).copied().unwrap_or(0);
            let g = gl.iter().find(|g| g.line == l && g.src == k);
            let x = g.map(|g| g.x).or_else(|| gl.iter().filter(|g| g.line == l && g.src < k).map(|g| g.x + g.adv).reduce(f32::max)).unwrap_or(0.);
            let (p, h) = ([start_x(l) + x, row_y.get(l).copied().unwrap_or(0.) - styles[st].base], styles[st].size);
            out.push(if orient > 0 { Caret { p: [-p[1], p[0]], up: [h * 0.8, 0.], line: l } } else { Caret { p, up: [0., -h * 0.8], line: l } });
        }
    }
    // Kotak teks: baris di bawah batasnya tidak tampak.
    let (box_h, top) = (tp.f("box_h"), row_y.first().copied().unwrap_or(0.) - size * 0.9);
    let over = |l: usize| wrap > 0. && box_h > 0. && row_y.get(l).copied().unwrap_or(0.) > top + box_h;
    // Lintasan dari mask pertama: panjang kumulatif untuk menaruh huruf merata.
    let track_path = tp.b("on_path").then(|| tp.layer.masks().next()).flatten().and_then(|m| match (Params { group: m, ..*tp }).get("path") {
        bm_core::Value::Path(p) if p.pts.len() > 1 => {
            let mut q = p.flatten(40);
            if p.closed { q.push(q[0]) }
            let mut c = vec![0f64];
            for w in q.windows(2) { c.push(c[c.len() - 1] + (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])) }
            (c[c.len() - 1] > 1.).then_some((q, c, p.closed))
        }
        _ => None,
    });
    let track_path = track_path.map(|(mut q, c, z)| { if tp.b("path_rev") { q.reverse(); let l = c[c.len() - 1]; let c = c.iter().rev().map(|v| l - v).collect(); (q, c, z) } else { (q, c, z) } });
    let poff = tp.n("path_offset") / 100.;
    let (perp, force, m0, m1) = (tp.b("path_perp"), tp.b("path_force"), tp.n("path_first"), tp.n("path_last"));
    // Titik putar: pusat kata, baris, atau seluruh teks.
    let (grp, ga) = (tp.i("group"), tp.v2("galign"));
    let pivot = |i: usize, own: [f32; 2]| -> [f32; 2] {
        if grp == 0 { return own }
        let g = &gl[i];
        let same = |q: &Glyph| match grp { 1 => q.word == g.word && q.line == g.line && !q.space, 2 => q.line == g.line, _ => true };
        let (mut a, mut z, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for q in gl.iter().filter(|q| same(q)) { let x = q.x + start_x(q.line); a = a.min(x); z = z.max(x + q.adv); y0 = y0.min(q.y); y1 = y1.max(q.y) }
        if z < a { return own }
        [(a + z) / 2., (y0 + y1) / 2.]
    };
    let along = |d: f64| -> ([f32; 2], f32, bool) {
        let Some((q, c, closed)) = &track_path else { return ([0.; 2], 0., true) };
        let len = c[c.len() - 1];
        let (e, ok) = if *closed { (d.rem_euclid(len), true) } else { (d.clamp(0., len), (0. ..=len).contains(&d)) };
        let i = c.partition_point(|v| *v < e).clamp(1, c.len() - 1);
        let f = (e - c[i - 1]) / (c[i] - c[i - 1]).max(1e-9);
        let (a, b) = (q[i - 1], q[i]);
        ([(a[0] + (b[0] - a[0]) * f) as f32, (a[1] + (b[1] - a[1]) * f) as f32], (b[1] - a[1]).atan2(b[0] - a[0]).to_degrees() as f32, ok)
    };
    let mut plain: Vec<Draw> = vec![];
    if tp.b("box_on") && track_path.is_none() {
        // Satu kotak per baris; tinggi mengikuti metrik font supaya tidak melompat saat teks berganti.
        let (up, dn) = (face.ascender() as f32 * k * 0.86, -face.descender() as f32 * k * 0.8);
        let (pad, rd) = (tp.f("box_pad"), tp.f("box_round"));
        // Sebelum huruf pertama terlihat, kotaknya ikut tersembunyi.
        let show = |l: usize| gl.iter().enumerate().filter(|(_, g)| g.line == l && !g.space).map(|(i, _)| anims.iter().enumerate().fold(1f32, |o, (k, a)| o * (1. + (a.p.f("opacity") / 100. - 1.) * weight(k, i)).clamp(0., 1.))).fold(0., f32::max);
        for (l, w) in width.iter().enumerate().filter(|w| *w.1 > 0.) {
            let x = start_x(l);
            let y = row_y.get(l).copied().unwrap_or(0.) - base;
            let (x0, y0, w, h) = ((x - pad) as f64, (y - up - pad * 0.6) as f64, (w + pad * 2.) as f64, (up + dn + pad * 1.2) as f64);
            let r = (rd as f64).min(w / 2.).min(h / 2.);
            let e = r * bm_core::value::KAPPA;
            let q = |x, y, i: [f64; 2], o: [f64; 2]| bm_core::BPt { p: [x, y], i, o };
            let z = [0.; 2];
            let b = bm_core::BPath { closed: true, pts: vec![q(x0 + r, y0, [-e, 0.], z), q(x0 + w - r, y0, z, [e, 0.]), q(x0 + w, y0 + r, [0., -e], z), q(x0 + w, y0 + h - r, z, [0., e]), q(x0 + w - r, y0 + h, [e, 0.], z), q(x0 + r, y0 + h, z, [-e, 0.]), q(x0, y0 + h - r, [0., e], z), q(x0, y0 + r, z, [0., -e])] };
            if let Some(path) = crate::vector::to_skia(&[b]) {
                plain.push(Draw { path, rule: FillRule::Winding, t: Transform::identity(), paint: Paint::Solid(tp.c("box_color")), opacity: show(l), mode: bm_core::Blend::Normal });
            }
        }
    }
    let mut soft: Vec<(Vec<Draw>, f32)> = vec![];
    let (lines_from, mut is_line) = (plain.len(), vec![]);
    let inter = bm_core::Blend::ALL.get(tp.i("blend")).map_or(bm_core::Blend::Normal, |b| b.0);
    for (i, g) in gl.iter().enumerate() {
        let Some(path) = &g.path else { continue };
        if over(g.line) { continue }
        let look = &styles[g.st];
        let shift = start_x(g.line);
        let mut tilt = [0f32; 2];
        let mut heavy = 0f32;
        let (mut anc, mut depth, mut sk, mut ska) = ([0f32; 2], 0f32, 0f32, 0f32);
        let (mut scol, mut sw, mut sop, mut fop, mut hsb, mut shift_c, mut val) = (look.stroke, look.sw, 1f32, 1f32, [0f32; 3], 0f32, None);
        let (mut pos, mut s, mut r, mut op, mut bl, mut col) = ([g.x + shift, g.y - look.base], [1f32; 2], 0., 1., 0., look.fill);
        for (k, a) in anims.iter().enumerate() {
            let w = weight(k, i);
            if w == 0. {
                continue;
            }
            let (dp, ds) = (a.p.v2("position"), a.p.v2("scale"));
            // Teks tegak digambar mendatar lalu diputar, jadi arah gesernya ikut dibalik.
            let dp = if orient > 0 { [dp[1], -dp[0]] } else { dp };
            heavy += a.p.f("wght") * w;
            pos[0] += dp[0] as f32 * w;
            pos[1] += dp[1] as f32 * w;
            s[0] *= 1. + (ds[0] as f32 / 100. - 1.) * w;
            s[1] *= 1. + (ds[1] as f32 / 100. - 1.) * w;
            r += a.p.f("rotation") * w;
            tilt[0] += a.p.f("rotation_x") * w;
            tilt[1] += a.p.f("rotation_y") * w;
            op *= (1. + (a.p.f("opacity") / 100. - 1.) * w).clamp(0., 1.);
            bl += a.p.f("blur") * w.abs();
            let (q, l) = (a.p.v2("anchor"), a.p.v2("line"));
            anc = [anc[0] + q[0] as f32 * w, anc[1] + q[1] as f32 * w];
            pos[0] += l[0] as f32 * w * g.line as f32;
            pos[1] += l[1] as f32 * w * g.line as f32;
            depth += a.p.f("z") * w;
            sk += a.p.f("skew") * w;
            ska += a.p.f("skew_axis") * w;
            if a.p.b("st_on") { scol = crate::buf::mix(scol, a.p.c("st_color"), w.clamp(0., 1.)) }
            sw = (sw + a.p.f("st_width") * w).max(0.);
            sop *= (1. + (a.p.f("st_op") / 100. - 1.) * w).clamp(0., 1.);
            fop *= (1. + (a.p.f("f_op") / 100. - 1.) * w).clamp(0., 1.);
            for (i, k) in ["f_hue", "f_sat", "f_bri"].iter().enumerate() { hsb[i] += a.p.f(k) * w }
            shift_c += a.p.f("chr_off") * w;
            if a.p.n("chr_val") > 0. && w > 0.5 { val = char::from_u32(a.p.n("chr_val") as u32) }
            if a.p.b("color_on") {
                col = crate::buf::mix(col, a.p.c("color"), w.clamp(0., 1.));
            }
        }
        if op <= 0.001 {
            continue;
        }
        let cx = (g.adv - if g.st == 0 { track } else { look.track }) / 2.;
        // Animator Weight membentuk ulang huruf font variabel.
        let mold = if heavy.abs() > 0.5 { g.gid.and_then(|id| { let mut o = Outline(PathBuilder::new()); look.face(heavy)?.outline_glyph(id, &mut o)?; o.0.finish()?.transform(g.fit) }) } else { None };
        let path = mold.as_ref().unwrap_or(path);
        // Character Offset dan Character Value menukar hurufnya; lebar barisnya tetap.
        let other = if shift_c.abs() >= 0.5 || val.is_some() {
            source_char(&source, g.src).and_then(|c| {
                let full = anims.iter().any(|a| a.p.i("chr_range") == 1);
                let c = slide(val.unwrap_or(c), shift_c.round() as i64, full);
                let f = &faces[g.st];
                let id = f.glyph_index(c)?;
                let mut o = Outline(PathBuilder::new());
                f.outline_glyph(id, &mut o)?;
                let dx = (g.adv - if g.st == 0 { track } else { look.track } - f.glyph_hor_advance(id).unwrap_or(0) as f32 * g.fit.sx) / 2.;
                o.0.finish()?.transform(g.fit.post_translate(dx, 0.))
            })
        } else { None };
        let path = other.as_ref().unwrap_or(path);
        if hsb != [0.; 3] { let c = crate::fx::hsl([col[0], col[1], col[2]], |h| { h[0] = (h[0] + hsb[0] as f64 / 360.).rem_euclid(1.); h[1] *= 1. + hsb[1] as f64 / 100.; h[2] = (h[2] + hsb[2] as f64 / 200.).clamp(0., 1.) }); col = [c[0], c[1], c[2], col[3]] }
        let bent = if tilt == [0.; 2] { None } else { match lean(path, [cx, -size * 0.35], tilt, size * 5.) { Some(p) => Some(p), None => continue } };
        let path = bent.as_ref().unwrap_or(path);
        // Jarak ke kamera mengecilkan huruf ke arah titik tengah teks.
        let zk = if depth != 0. { let f = size * 12.; f / (f + depth).max(f * 0.05) } else { 1. };
        let home = [g.x + shift, g.y - look.base];
        let pv = pivot(i, [home[0] + cx, home[1]]);
        let pv = [pv[0] - home[0] + ga[0] as f32 / 100. * size + anc[0], pv[1] - home[1] + ga[1] as f32 / 100. * size + anc[1]];
        let simple = sk == 0. && zk == 1. && grp == 0 && ga == [0.; 2] && anc == [0.; 2];
        let t = if simple { Transform::from_translate(-cx, 0.).post_scale(s[0], s[1]).post_concat(Transform::from_rotate(r)).post_translate(cx + pos[0], pos[1]) } else {
            let t = Transform::from_translate(-pv[0], -pv[1]).post_scale(s[0], s[1]).post_concat(crate::vector::lean2(sk, ska)).post_concat(Transform::from_rotate(r)).post_translate(pv[0] - anc[0] + pos[0], pv[1] - anc[1] + pos[1]);
            if zk != 1. { t.post_scale(zk, zk) } else { t }
        };
        let t = if track_path.is_some() {
            let len = track_path.as_ref().map_or(0., |p| p.1[p.1.len() - 1]);
            // Rata tengah berpusat di awal lintasan (puncak elips) untuk path tertutup, di tengah untuk garis.
            let start = match (al, track_path.as_ref().is_some_and(|p| p.2)) { (1, false) => 0.5, (2, false) => 1., _ => 0. } + poff;
            let (o, ang, ok) = if force {
                // Force Alignment: huruf dibagi rata dari First Margin sampai Last Margin.
                let (a, z) = gl.iter().filter(|q| q.line == g.line).fold((f32::MAX, f32::MIN), |m, q| (m.0.min(q.x), m.1.max(q.x + q.adv)));
                let u = ((g.x + cx - a) / (z - a).max(1e-3)) as f64;
                along(m0 + (len - m0 + m1) * u + poff * len)
            } else { along(start * len + (g.x + shift + cx) as f64 + match al { 0 => m0, 1 => (m0 + m1) / 2., _ => m1 }) };
            let ang = if perp { ang } else { 0. };
            if !ok { continue }
            Transform::from_translate(-cx, 0.).post_scale(s[0], s[1]).post_concat(Transform::from_rotate(r)).post_translate(pos[0] - g.x - shift, pos[1]).post_concat(Transform::from_rotate(ang)).post_translate(o[0], o[1])
        } else { t };
        let mut d = vec![];
        if sw > 0. && sop > 0. {
            if let Some(q) = stroke(path, &Stroke { width: sw, line_join: LineJoin::Round, ..Default::default() }) {
                d.push(Draw { path: q, rule: FillRule::Winding, t, paint: Paint::Solid(scol), opacity: op * sop, mode: bm_core::Blend::Normal });
            }
        }
        if look.bold && look.fill_on {
            if let Some(q) = stroke(path, &Stroke { width: look.size * 0.035, line_join: LineJoin::Round, ..Default::default() }) { d.push(Draw { path: q, rule: FillRule::Winding, t, paint: Paint::Solid(col), opacity: op, mode: bm_core::Blend::Normal }) }
        }
        if look.fill_on {
            d.push(Draw { path: path.clone(), rule: FillRule::Winding, t, paint: Paint::Solid(col), opacity: op * fop, mode: bm_core::Blend::Normal });
        }
        if inter != bm_core::Blend::Normal { for q in &mut d { q.mode = inter } }
        if bl > 0.05 { soft.push((d, bl)) } else { let n = d.len(); let has = sw > 0. && sop > 0.; is_line.extend((0..n).map(|k| k == 0 && has)); plain.extend(d) }
    }
    // All Fills Over All Strokes dan sebaliknya: urutannya dipisah untuk seluruh teks.
    let fs = tp.i("fs");
    if fs > 0 { let n = plain.len() - lines_from.min(plain.len()); let tail = plain.split_off(plain.len() - n); let (a, b): (Vec<_>, Vec<_>) = tail.into_iter().zip(is_line).partition(|d| d.1 == (fs == 1)); plain.extend(a.into_iter().chain(b).map(|d| d.0)) }
    if orient > 0 { for d in plain.iter_mut().chain(soft.iter_mut().flat_map(|s| s.0.iter_mut())) { d.t = d.t.post_concat(Transform::from_rotate(90.)) } }
    Some((plain, soft))
}
fn source_char(s: &str, i: usize) -> Option<char> { s.chars().nth(i).filter(|c| !c.is_whitespace()) }
/// Geser huruf `n` langkah; huruf besar, kecil, dan angka tetap di kelompoknya kecuali `full`.
fn slide(c: char, n: i64, full: bool) -> char {
    let turn = |a: u32, k: i64| char::from_u32(a + (c as i64 - a as i64 + n).rem_euclid(k) as u32).unwrap_or(c);
    if full { char::from_u32((c as i64 + n).clamp(33, 0xffff) as u32).unwrap_or(c) } else if c.is_ascii_uppercase() { turn('A' as u32, 26) } else if c.is_ascii_lowercase() { turn('a' as u32, 26) } else if c.is_ascii_digit() { turn('0' as u32, 10) } else { c }
}
/// Putar satu huruf di ruang 3D pada pusatnya, dilihat dengan perspektif. `None` bila hurufnya tepat menyamping.
fn lean(p: &Path, c: [f32; 2], deg: [f32; 2], f: f32) -> Option<Path> {
    use tiny_skia::PathSegment::*;
    let ((sx, cx), (sy, cy)) = (deg[0].to_radians().sin_cos(), deg[1].to_radians().sin_cos());
    if (cx * cy).abs() < 0.004 { return None }
    let q = |p: tiny_skia::Point| {
        let (x, y) = (p.x - c[0], p.y - c[1]);
        let (y, z) = (y * cx, y * sx);
        let (x, z) = (x * cy + z * sy, z * cy - x * sy);
        let k = f / (f + z).max(f * 0.05);
        (c[0] + x * k, c[1] + y * k)
    };
    let mut o = PathBuilder::new();
    for s in p.segments() {
        match s {
            MoveTo(a) => { let a = q(a); o.move_to(a.0, a.1) }
            LineTo(a) => { let a = q(a); o.line_to(a.0, a.1) }
            QuadTo(a, b) => { let (a, b) = (q(a), q(b)); o.quad_to(a.0, a.1, b.0, b.1) }
            CubicTo(a, b, d) => { let (a, b, d) = (q(a), q(b), q(d)); o.cubic_to(a.0, a.1, b.0, b.1, d.0, d.1) }
            Close => o.close(),
        }
    }
    o.finish()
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
