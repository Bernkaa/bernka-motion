//! Isi blok tambahan PSD: Layer Style, adjustment layer, isian gradien, dan teks yang bisa disunting.
//! Semua pembacaan diperiksa batasnya; isi yang tidak dikenal dilewati.
use bm_core::registry::new_group;
use bm_core::*;

const Z: [f64; 2] = [1., 1.];
struct Rd<'a> { d: &'a [u8], p: usize }
impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { let e = self.p.checked_add(n).filter(|e| *e <= self.d.len())?; let s = &self.d[self.p..e]; self.p = e; Some(s) }
    fn u8(&mut self) -> Option<u8> { Some(self.take(1)?[0]) }
    fn u16(&mut self) -> Option<u16> { self.take(2).map(|b| u16::from_be_bytes([b[0], b[1]])) }
    fn i16(&mut self) -> Option<f64> { self.u16().map(|v| v as i16 as f64) }
    fn u32(&mut self) -> Option<u32> { self.take(4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])) }
    fn f32(&mut self) -> Option<f64> { self.u32().map(|v| f32::from_bits(v) as f64).filter(|v| v.is_finite()) }
    fn f64(&mut self) -> Option<f64> { self.take(8).map(|b| f64::from_be_bytes(b.try_into().unwrap())).filter(|v| v.is_finite()) }
    fn uni(&mut self) -> Option<String> {
        let n = self.u32()? as usize;
        let u: Vec<u16> = self.take(n.checked_mul(2)?)?.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        Some(String::from_utf16_lossy(&u).trim_end_matches('\0').into())
    }
    fn id(&mut self) -> Option<String> { let n = self.u32()? as usize; Some(self.take(if n == 0 { 4 } else { n })?.iter().map(|c| *c as char).collect()) }
}
/// Nilai di dalam deskriptor Photoshop.
#[derive(Debug)]
enum D { Num(f64), Pt(f64), Enum(String), Obj(Vec<(String, D)>), List(Vec<D>), Raw(Vec<u8>), Other }
impl D {
    fn get(&self, k: &str) -> Option<&D> { match self { D::Obj(v) => v.iter().find(|x| x.0.trim_end() == k).map(|x| &x.1), _ => None } }
    fn num(&self, k: &str) -> Option<f64> { match self.get(k)? { D::Num(v) | D::Pt(v) => Some(*v), _ => None } }
    fn en(&self, k: &str) -> &str { match self.get(k) { Some(D::Enum(s)) => s.trim_end(), _ => "" } }
    fn list(&self, k: &str) -> &[D] { match self.get(k) { Some(D::List(v)) => v, _ => &[] } }
}
fn descriptor(r: &mut Rd, deep: usize) -> Option<D> {
    if deep > 24 { return None }
    r.uni()?;
    r.id()?;
    let n = r.u32()? as usize;
    let mut v = vec![];
    for _ in 0..n.min(20_000) { let k = r.id()?; let t: [u8; 4] = r.take(4)?.try_into().ok()?; v.push((k, value(r, &t, deep)?)) }
    Some(D::Obj(v))
}
fn value(r: &mut Rd, t: &[u8; 4], deep: usize) -> Option<D> {
    if deep > 24 { return None }
    Some(match t {
        b"Objc" | b"GlbO" => descriptor(r, deep + 1)?,
        b"VlLs" => { let n = r.u32()? as usize; let mut v = vec![]; for _ in 0..n.min(200_000) { let t: [u8; 4] = r.take(4)?.try_into().ok()?; v.push(value(r, &t, deep + 1)?) } D::List(v) }
        b"doub" => D::Num(r.f64()?),
        b"UntF" => { let u = r.take(4)? == b"#Pnt"; let v = r.f64()?; if u { D::Pt(v) } else { D::Num(v) } }
        b"TEXT" => { r.uni()?; D::Other },
        b"enum" => { r.id()?; D::Enum(r.id()?) }
        b"long" => D::Num(r.u32()? as i32 as f64),
        b"comp" => { r.take(8)?; D::Other }
        b"bool" => D::Num(r.u8()? as f64),
        b"type" | b"GlbC" => { r.uni()?; r.id()?; D::Other }
        b"alis" | b"tdta" | b"Pth " => { let n = r.u32()? as usize; D::Raw(r.take(n)?.to_vec()) }
        b"UnFl" => { r.take(4)?; let n = r.u32()? as usize; r.take(n.checked_mul(8)?)?; D::Other }
        b"ObAr" => { r.u32()?; r.uni()?; r.id()?; let n = r.u32()?; for _ in 0..n.min(1000) { r.id()?; let t: [u8; 4] = r.take(4)?.try_into().ok()?; value(r, &t, deep + 1)?; } D::Other }
        b"obj " => {
            let n = r.u32()?;
            for _ in 0..n.min(1000) {
                let t = r.take(4)?;
                match t {
                    b"prop" => { r.uni()?; r.id()?; r.id()?; }
                    b"Clss" => { r.uni()?; r.id()?; }
                    b"Enmr" => { r.uni()?; r.id()?; r.id()?; r.id()?; }
                    b"rele" => { r.uni()?; r.id()?; r.u32()?; }
                    b"Idnt" | b"indx" => { r.u32()?; }
                    b"name" => { r.uni()?; r.id()?; r.uni()?; }
                    _ => return None,
                }
            }
            D::Other
        }
        _ => return None,
    })
}
/// Deskriptor yang didahului nomor versinya.
fn versioned(d: &[u8], skip: usize) -> Option<D> { let mut r = Rd { d, p: skip }; if r.u32()? != 16 { return None } descriptor(&mut r, 0) }
fn color(d: &D) -> Option<[f64; 4]> {
    let n = |k| d.num(k);
    if let (Some(r), Some(g), Some(b)) = (n("Rd").or(n("redFloat").map(|v| v * 255.)), n("Grn").or(n("greenFloat").map(|v| v * 255.)), n("Bl").or(n("blueFloat").map(|v| v * 255.))) { return Some([r / 255., g / 255., b / 255., 1.].map(|v: f64| v.clamp(0., 1.))) }
    if let Some(g) = n("Gry") { let v = (1. - g / 100.).clamp(0., 1.); return Some([v, v, v, 1.]) }
    if let (Some(h), Some(s), Some(b)) = (n("H"), n("Strt"), n("Brgh")) {
        let (h, s, v) = (h.rem_euclid(360.) / 60., (s / 100.).clamp(0., 1.), (b / 100.).clamp(0., 1.));
        let f = |k: f64| { let k = (k + h) % 6.; v - v * s * k.min(4. - k).clamp(0., 1.) };
        return Some([f(5.), f(3.), f(1.), 1.]);
    }
    let v = [n("Cyn")?, n("Mgnt")?, n("Ylw")?, n("Blck")?].map(|v| (v / 100.).clamp(0., 1.));
    Some([(1. - v[0]) * (1. - v[3]), (1. - v[1]) * (1. - v[3]), (1. - v[2]) * (1. - v[3]), 1.])
}
fn blend(k: &str) -> Option<Blend> {
    use Blend::*;
    Some(match k.trim_end() {
        "Nrml" => Normal, "Dslv" => Dissolve, "Drkn" => Darken, "Mltp" => Multiply, "CBrn" => ColorBurn, "linearBurn" => LinearBurn, "darkerColor" => DarkerColor,
        "Lghn" => Lighten, "Scrn" => Screen, "CDdg" => ColorDodge, "linearDodge" => Add, "lighterColor" => LighterColor, "Ovrl" => Overlay, "SftL" => SoftLight, "HrdL" => HardLight,
        "vividLight" => VividLight, "linearLight" => LinearLight, "pinLight" => PinLight, "hardMix" => HardMix, "Dfrn" => Difference, "Xclu" => Exclusion, "blendSubtraction" => Subtract, "blendDivide" => Divide,
        "H" => Hue, "Strt" => Saturation, "Clr" => Color, "Lmns" => Luminosity, _ => return None,
    })
}
fn index(b: Blend) -> f64 { Blend::ALL.iter().position(|x| x.0 == b).unwrap_or(0) as f64 }
fn set(g: &mut Group, k: &str, v: Option<f64>) { if let (Some(v), Some(p)) = (v, g.prop_mut(k)) { p.value = Value::Num(v) } }
fn tint(g: &mut Group, k: &str, v: Option<&D>) { if let (Some(v), Some(p)) = (v.and_then(color), g.prop_mut(k)) { p.value = Value::Color(v) } }
fn stops(d: &D) -> Option<String> {
    let mut v: Vec<(f32, [f32; 3])> = d.list("Clrs").iter().filter_map(|s| {
        let at = s.num("Lctn")? as f32 / 4096.;
        let c = match s.en("Type") { "FrgC" => [0., 0., 0., 1.], "BckC" => [1.; 4], _ => color(s.get("Clr")?)? };
        Some((at.clamp(0., 1.), [c[0] as f32, c[1] as f32, c[2] as f32]))
    }).take(64).collect();
    if v.is_empty() { return None }
    if v.len() == 1 { v.push((1., v[0].1)) }
    Some(bm_core::value::gradient_text(&v))
}
/// Titik tembus pandang gradien sebagai gradien abu-abu; `None` bila seluruhnya penuh.
fn holes(d: &D) -> Option<String> {
    let mut v: Vec<(f32, [f32; 3])> = d.list("Trns").iter().filter_map(|s| Some(((s.num("Lctn")? as f32 / 4096.).clamp(0., 1.), [(s.num("Opct")? as f32 / 100.).clamp(0., 1.); 3]))).take(64).collect();
    if v.iter().all(|s| s.1[0] > 0.999) { return None }
    if v.len() == 1 { v.push((1., v[0].1)) }
    Some(bm_core::value::gradient_text(&v))
}
/// Kendali gradien yang sama untuk Gradient Overlay dan Gradient Fill.
fn ramp(g: &mut Group, d: &D) {
    if let (Some(s), Some(p)) = (d.get("Grad").and_then(stops), g.prop_mut("grad")) { p.value = Value::Text(s) }
    if let (Some(s), Some(p)) = (d.get("Grad").and_then(holes), g.prop_mut("alpha")) { p.value = Value::Text(s) }
    set(g, "angle", d.num("Angl"));
    set(g, "style", Some(match d.en("Type") { "Rdl" => 1., "Angl" => 2., "Rflc" => 3., "Dmnd" => 4., _ => 0. }));
    set(g, "reverse", d.num("Rvrs"));
    set(g, "align", d.num("Algn"));
    set(g, "scale", d.num("Scl"));
    if let (Some(o), Some(p)) = (d.get("Ofst"), g.prop_mut("offset")) { p.value = Value::V2([o.num("Hrzn").unwrap_or(0.), o.num("Vrtc").unwrap_or(0.)]) }
}
/// Blok `lfx2` atau `lmfx` menjadi grup Layer Styles. `light` = arah dan ketinggian cahaya dokumen.
pub fn styles(d: &[u8], light: [f64; 2], fill: f64, lost: &mut Vec<&'static str>) -> Option<Group> {
    let d = versioned(d, 4)?;
    let mut o = new_group("fx.styles", Z);
    set(&mut o, "fill", Some((fill * 1000.).round() / 10.));
    set(&mut o, "angle", Some(light[0]));
    set(&mut o, "alt", Some(light[1]));
    o.enabled = d.num("masterFXSwitch") != Some(0.);
    const ROWS: &[(&str, &str, &str)] = &[("DrSh", "dropShadowMulti", "style.shadow"), ("IrSh", "innerShadowMulti", "style.ishadow"), ("OrGl", "", "style.glow"), ("IrGl", "", "style.iglow"), ("ebbl", "", "style.bevel"), ("ChFX", "", "style.satin"), ("SoFi", "solidFillMulti", "style.color"), ("GrFl", "gradientFillMulti", "style.gradient"), ("FrFX", "frameFXMulti", "style.stroke")];
    if d.get("patternFill").is_some_and(|e| e.num("enab") != Some(0.)) { lost.push("Pattern Overlay") }
    for (key, multi, kind) in ROWS {
        let all: Vec<&D> = d.list(multi).iter().collect();
        if all.iter().filter(|e| e.num("enab") != Some(0.)).count() > 1 { lost.push("gaya yang dipasang lebih dari sekali") }
        // Yang menyala didahulukan; gaya yang mati tetap dibawa dalam keadaan mati.
        let Some(e) = all.iter().find(|e| e.num("enab") != Some(0.)).copied().or(d.get(key)).or(all.first().copied()) else { continue };
        if e.num("present") == Some(0.) { continue }
        let mut g = new_group(kind, Z);
        g.enabled = e.num("enab") != Some(0.);
        set(&mut g, "opacity", e.num("Opct"));
        tint(&mut g, "color", e.get("Clr"));
        match blend(e.en("Md")) {
            Some(b) if g.prop("blend").is_some() => set(&mut g, "blend", Some(index(b))),
            _ => {}
        }
        set(&mut g, "global", e.num("uglg"));
        set(&mut g, "angle", e.num("lagl"));
        set(&mut g, "dist", e.num("Dstn"));
        set(&mut g, "size", e.num("blur"));
        set(&mut g, "noise", e.num("Nose"));
        set(&mut g, "spread", e.num("Ckmt"));
        set(&mut g, "choke", e.num("Ckmt"));
        set(&mut g, "range", e.num("Inpr"));
        set(&mut g, "knock", e.num("layerConceals"));
        match *kind {
            "style.glow" | "style.iglow" => {
                if e.get("Clr").is_none() { if let Some(c) = e.get("Grad").and_then(|g| g.list("Clrs").last()).and_then(|s| color(s.get("Clr")?)) { if let Some(p) = g.prop_mut("color") { p.value = Value::Color(c) } lost.push("gradien pada Glow") } }
                set(&mut g, "tech", Some((e.en("GlwT") == "PrBL") as u8 as f64));
                set(&mut g, "source", Some((e.en("glwS") == "SrcC") as u8 as f64));
            }
            "style.bevel" => {
                set(&mut g, "style", Some(match e.en("bvlS") { "OtrB" => 0., "Embs" | "strokeEmboss" => 2., "PlEb" => 3., _ => 1. }));
                set(&mut g, "tech", Some(match e.en("bvlT") { "PrBL" => 1., "Slmt" => 2., _ => 0. }));
                set(&mut g, "depth", e.num("srgR"));
                set(&mut g, "dir", Some((e.en("bvlD") == "Out") as u8 as f64));
                set(&mut g, "soften", e.num("Sftn"));
                set(&mut g, "alt", e.num("Lald"));
                for (m, c, op, [a, b, k]) in [("hglM", "hglC", "hglO", ["hi_mode", "hi_color", "hi_op"]), ("sdwM", "sdwC", "sdwO", ["lo_mode", "lo_color", "lo_op"])] { set(&mut g, a, blend(e.en(m)).map(index)); tint(&mut g, b, e.get(c)); set(&mut g, k, e.num(op)) }
                if e.num("useTexture") == Some(1.) { lost.push("tekstur pada Bevel") }
            }
            "style.satin" => set(&mut g, "invert", e.num("Invr")),
            "style.gradient" => ramp(&mut g, e),
            "style.stroke" => {
                set(&mut g, "size", e.num("Sz"));
                set(&mut g, "pos", Some(match e.en("Styl") { "InsF" => 1., "CtrF" => 2., _ => 0. }));
                if matches!(e.en("PntT"), "GrFl" | "Ptrn") {
                    lost.push("gradien atau pola pada Stroke");
                    if let (Some(c), Some(p)) = (e.get("Grad").and_then(|g| g.list("Clrs").first()).and_then(|s| color(s.get("Clr")?)), g.prop_mut("color")) { p.value = Value::Color(c) }
                }
            }
            _ => {}
        }
        o.items.push(Node::Group(g));
    }
    let any = o.groups().next().is_some();
    any.then_some(o)
}
/// Isian gradien (`GdFl`) sebagai Gradient Overlay di atas solid.
pub fn gradient_fill(d: &[u8]) -> Option<Group> {
    let d = versioned(d, 0)?;
    let mut o = new_group("fx.styles", Z);
    let mut g = new_group("style.gradient", Z);
    ramp(&mut g, &d);
    // Gradien yang tembus pandang tidak boleh memperlihatkan warna dasar solidnya.
    if g.prop("alpha").is_some_and(|p| p.value.text().split_whitespace().any(|s| !s.ends_with("ffffff"))) { set(&mut o, "fill", Some(0.)) }
    o.items.push(Node::Group(g));
    Some(o)
}
/// Garis tepi bentuk: lebar piksel, warna, letak (0 luar, 1 dalam, 2 tengah), dan apakah isinya tampak.
pub fn outline(d: &[u8]) -> (Option<(f64, [f64; 4], u8)>, bool) {
    let Some(d) = versioned(d, 0) else { return (None, true) };
    let w = d.num("strokeStyleLineWidth").unwrap_or(1.) * if matches!(d.get("strokeStyleLineWidth"), Some(D::Pt(_))) { d.num("strokeStyleResolution").unwrap_or(72.) / 72. } else { 1. };
    let pos = match d.en("strokeStyleLineAlignment") { "strokeStyleAlignInside" => 1, "strokeStyleAlignOutside" => 0, _ => 2 };
    let c = d.get("strokeStyleContent").and_then(|c| c.get("Clr").and_then(color).or_else(|| c.get("Grad")?.list("Clrs").first().and_then(|s| color(s.get("Clr")?))));
    (c.filter(|_| d.num("strokeEnabled") == Some(1.) && (0. ..5000.).contains(&w)).map(|c| (w, c, pos)), d.num("fillEnabled") != Some(0.))
}
/// Adjustment layer menjadi efek warna. `extra` = blok `CgEd` milik Brightness/Contrast.
pub fn adjust(k: &[u8; 4], d: &[u8], extra: Option<&[u8]>, gray: bool) -> Option<Vec<Group>> {
    let mut r = Rd { d, p: 0 };
    let one = |kind: &str, v: &[(&str, f64)]| { let mut g = new_group(kind, Z); for (k, v) in v { set(&mut g, k, Some(*v)) } Some(vec![g]) };
    match k {
        b"brit" => {
            if let Some(e) = extra.and_then(|d| versioned(d, 0)) { return one("fx.brightness", &[("legacy", e.num("useLegacy").unwrap_or(0.)), ("brightness", e.num("Brgh")?), ("contrast", e.num("Cntr")?)]) }
            one("fx.brightness", &[("brightness", r.i16()?), ("contrast", r.i16()?)])
        }
        b"levl" => {
            r.u16()?;
            let mut g = new_group("fx.levelsind", Z);
            for c in ["m", "r", "g", "b"] {
                if gray && c == "g" { for k in ["ib", "iw", "ob", "ow", "g"] { let v = g.prop(&format!("r_{k}")).map(|p| p.value.num()); set(&mut g, &format!("g_{k}"), v); set(&mut g, &format!("b_{k}"), v) } break }
                let v = [r.i16()?, r.i16()?, r.i16()?, r.i16()?, r.i16()?];
                for (k, v) in [("ib", v[0]), ("iw", v[1]), ("ob", v[2]), ("ow", v[3]), ("g", (v[4] / 100.).max(0.1))] { set(&mut g, &format!("{c}_{k}"), Some(v)) }
            }
            Some(vec![g])
        }
        b"curv" => {
            let map = r.u8()? != 0;
            let v = r.u16()?;
            let bits = r.u32()?;
            if map { return None }
            let mut g = new_group("fx.curves", Z);
            let which: Vec<u32> = if v == 1 { (0..32).filter(|i| bits >> i & 1 == 1).collect() } else { (0..bits.min(32)).collect() };
            for i in which {
                let n = r.u16()? as usize;
                let mut p = vec![];
                for _ in 0..n.min(64) { let (o, i) = (r.i16()?, r.i16()?); p.push([i / 255., o / 255.]) }
                p.sort_by(|a, b| a[0].total_cmp(&b[0]));
                if p.len() > 2 { p = natural(&p) }
                // Di luar titik ujung kurva Photoshop mendatar.
                if let (Some(a), Some(z)) = (p.first().copied(), p.last().copied()) { if a[0] > 0.002 { p.insert(0, [0., a[1]]) } if z[0] < 0.998 { p.push([1., z[1]]) } }
                if let (Some(k), true) = (["rgb", "r", "g", "b"].get(i as usize), p.len() >= 2) { for k in if gray && i == 1 { vec!["r", "g", "b"] } else { vec![*k] } { if let Some(q) = g.prop_mut(k) { q.value = Value::Curve(p.clone()) } } }
            }
            Some(vec![g])
        }
        b"expA" => { r.u16()?; one("fx.exposure", &[("exposure", r.f32()?), ("offset", r.f32()?), ("gamma", r.f32()?)]) }
        b"vibA" => { let e = versioned(d, 0)?; one("fx.vibrance", &[("vibrance", e.num("vibrance").unwrap_or(0.)), ("sat", e.num("Strt").unwrap_or(0.))]) }
        b"hue2" => {
            r.u16()?;
            let c = r.u8()? != 0;
            r.u8()?;
            let col = [r.i16()?, r.i16()?, r.i16()?];
            let mut rng: Vec<String> = vec![];
            let m = [r.i16()?, r.i16()?, r.i16()?];
            let mut v = vec![("colorize".to_string(), c as u8 as f64), ("ps".into(), 1.)];
            if c { v.extend([("c_hue".into(), col[0]), ("c_sat".into(), col[1]), ("c_light".into(), col[2])]) } else {
                v.extend([("hue".into(), m[0]), ("sat".into(), m[1]), ("light".into(), m[2])]);
                for i in 0..6 { let (Some(a), Some(b), Some(c), Some(e)) = (r.i16(), r.i16(), r.i16(), r.i16()) else { break }; rng.extend([a, b, c, e].map(|v| v.to_string())); for k in ["h", "s", "l"] { v.push((format!("{k}{i}"), r.i16()?)) } }
            }
            let mut g = one("fx.hue", &v.iter().map(|x| (x.0.as_str(), x.1)).collect::<Vec<_>>())?;
            if let (24, Some(p)) = (rng.len(), g[0].prop_mut("ranges")) { p.value = Value::Text(rng.join(",")) }
            Some(g)
        }
        b"blnc" => { let mut v = vec![]; for k in ["sr", "sg", "sb", "mr", "mg", "mb", "hr", "hg", "hb"] { v.push((k, r.i16()?)) } one("fx.balance", &v) }
        b"blwh" => {
            let e = versioned(d, 0)?;
            let n = |k| e.num(k).unwrap_or(0.);
            let mut g = one("fx.bw", &[("ps", 1.), ("r", n("Rd")), ("g", n("Grn")), ("b", n("Bl")), ("yy", n("Yllw")), ("cc", n("Cyn")), ("mm", n("Mgnt")), ("tint", n("useTint"))])?;
            tint(&mut g[0], "color", e.get("tintColor"));
            Some(g)
        }
        b"phfl" => {
            let c = match r.u16()? {
                3 => { let v = [r.u32()?, r.u32()?, r.u32()?].map(|v| v as i32 as f64 / 32768.); xyz([v[0] / 1., v[1] / 1., v[2] / 1.]) }
                _ => space(&mut r)?,
            };
            let (den, keep) = (r.u32()? as f64, r.u8()? as f64);
            let mut g = one("fx.photofilter", &[("filter", 7.), ("density", den), ("keep", keep)])?;
            if let Some(p) = g[0].prop_mut("color") { p.value = Value::Color(c) }
            Some(g)
        }
        b"mixr" => {
            r.u16()?;
            let mono = r.u16()? != 0;
            let mut m = [[0.; 3]; 3];
            let mut off = [0.; 3];
            for i in 0..if mono { 1 } else { 3 } { m[i] = [r.i16()?, r.i16()?, r.i16()?]; r.i16()?; off[i] = r.i16()? }
            if mono { m = [m[0]; 3]; off = [off[0]; 3] }
            let mut v = vec![];
            for (i, a) in ["r", "g", "b"].iter().enumerate() { for (j, b) in ["r", "g", "b"].iter().enumerate() { v.push((format!("{a}{b}"), m[i][j])) } v.push((format!("{a}c"), off[i])) }
            one("fx.mixer", &v.iter().map(|x| (x.0.as_str(), x.1)).collect::<Vec<_>>())
        }
        b"nvrt" => one("fx.invert", &[]),
        b"post" => one("fx.posterize", &[("levels", r.u16()? as f64)]),
        b"thrs" => one("fx.threshold", &[("level", r.u16()? as f64)]),
        b"grdm" => {
            let v = r.u16()?;
            let rev = r.u8()? != 0;
            r.u8()?;
            if v >= 3 { r.take(4)?; }
            r.uni()?;
            let n = r.u16()? as usize;
            let mut s: Vec<(f32, [f32; 3])> = vec![];
            for _ in 0..n.min(64) { let at = r.u32()? as f32 / 4096.; r.u32()?; let c = space(&mut r)?; r.u16()?; s.push((at.clamp(0., 1.), [c[0] as f32, c[1] as f32, c[2] as f32])) }
            if s.is_empty() { return None }
            if rev { s = s.iter().rev().map(|x| (1. - x.0, x.1)).collect() }
            if s.len() == 1 { s.push((1., s[0].1)) }
            let mut g = new_group("fx.gradmap", Z);
            if let Some(p) = g.prop_mut("grad") { p.value = Value::Text(bm_core::value::gradient_text(&s)) }
            Some(vec![g])
        }
        b"selc" => {
            r.u16()?;
            let m = r.u16()?;
            r.take(8)?;
            let mut v = vec![("method".to_string(), m as f64)];
            for i in 0..9 { for k in ["c", "m", "y", "k"] { v.push((format!("{k}{i}x"), r.i16()?)) } }
            one("fx.selective", &v.iter().map(|x| (x.0.as_str(), x.1)).collect::<Vec<_>>())
        }
        _ => None,
    }
}
/// Spline kubik alami lewat titik kurva, dicuplik rapat supaya bentuknya sama dengan Photoshop.
fn natural(p: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut p = p.to_vec();
    p.dedup_by(|a, b| a[0] - b[0] < 1e-6);
    let n = p.len();
    if n < 3 { return p }
    let h: Vec<f64> = p.windows(2).map(|w| w[1][0] - w[0][0]).collect();
    let (mut c, mut d, mut m) = (vec![0.; n], vec![0.; n], vec![0.; n]);
    for i in 1..n - 1 {
        let r = 6. * ((p[i + 1][1] - p[i][1]) / h[i] - (p[i][1] - p[i - 1][1]) / h[i - 1]);
        let k = 2. * (h[i - 1] + h[i]) - h[i - 1] * c[i - 1];
        c[i] = h[i] / k;
        d[i] = (r - h[i - 1] * d[i - 1]) / k;
    }
    for i in (1..n - 1).rev() { m[i] = d[i] - c[i] * m[i + 1] }
    let mut o = vec![];
    for i in 0..n - 1 {
        let k = ((h[i] * 24.).ceil() as usize).max(2);
        for j in 0..k { let v = h[i] * j as f64 / k as f64; let u = h[i] - v; o.push([p[i][0] + v, ((m[i] * u.powi(3) + m[i + 1] * v.powi(3)) / (6. * h[i]) + (p[i][1] / h[i] - m[i] * h[i] / 6.) * u + (p[i + 1][1] / h[i] - m[i + 1] * h[i] / 6.) * v).clamp(0., 1.)]) }
    }
    o.push(p[n - 1]);
    o
}
fn xyz(c: [f64; 3]) -> [f64; 4] {
    // XYZ D50 ke sRGB.
    let m = [[3.1338561, -1.6168667, -0.4906146], [-0.9787684, 1.9161415, 0.0334540], [0.0719453, -0.2289914, 1.4052427]];
    let f = |v: f64| { let v = v.clamp(0., 1.); if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 } };
    let o = m.map(|r| f(r[0] * c[0] + r[1] * c[1] + r[2] * c[2]));
    [o[0], o[1], o[2], 1.]
}
/// Warna beserta nomor ruang warnanya.
fn space(r: &mut Rd) -> Option<[f64; 4]> {
    let s = r.u16()?;
    let v = [r.u16()?, r.u16()?, r.u16()?, r.u16()?];
    let f = v.map(|v| v as f64 / 65535.);
    Some(match s {
        0 => [f[0], f[1], f[2], 1.],
        1 => { let (h, s, v) = (f[0] * 6., f[1], f[2]); let q = |k: f64| { let k = (k + h) % 6.; v - v * s * k.min(4. - k).clamp(0., 1.) }; [q(5.), q(3.), q(1.), 1.] }
        2 => [f[0] * f[3], f[1] * f[3], f[2] * f[3], 1.],
        7 => {
            let (l, a, b) = (v[0] as f64 / 100., v[1] as i16 as f64 / 100., v[2] as i16 as f64 / 100.);
            let y = (l + 16.) / 116.;
            let g = |t: f64| if t > 6. / 29. { t * t * t } else { 3. * (6f64 / 29.).powi(2) * (t - 4. / 29.) };
            xyz([0.9642 * g(y + a / 500.), g(y), 0.8249 * g(y - b / 200.)])
        }
        8 => { let g = 1. - v[0] as f64 / 10000.; [g, g, g, 1.] }
        _ => return None,
    })
}

// ---------- Teks ----------
/// Isi `EngineData`: bahasa kecil berisi kamus, daftar, dan angka.
#[derive(Debug)]
enum E { Dict(Vec<(String, E)>), List(Vec<E>), Num(f64), Str(String), No }
impl E {
    fn at(&self, path: &str) -> Option<&E> { path.split('/').try_fold(self, |e, k| match e { E::Dict(v) => v.iter().find(|x| x.0 == k).map(|x| &x.1), E::List(v) => v.get(k.parse::<usize>().ok()?), _ => None }) }
    fn num(&self, path: &str) -> Option<f64> { match self.at(path)? { E::Num(v) => Some(*v), _ => None } }
    fn list(&self, path: &str) -> &[E] { match self.at(path) { Some(E::List(v)) => v, _ => &[] } }
}
fn engine(d: &[u8], p: &mut usize, deep: usize) -> Option<E> {
    let ws = |p: &mut usize| while d.get(*p).is_some_and(|c| c.is_ascii_whitespace() || *c == 0) { *p += 1 };
    ws(p);
    if deep > 40 { return None }
    match *d.get(*p)? {
        b'<' if d.get(*p + 1) == Some(&b'<') => {
            *p += 2;
            let mut v = vec![];
            loop {
                ws(p);
                match *d.get(*p)? {
                    b'>' => { *p += 2; return Some(E::Dict(v)) }
                    b'/' => { *p += 1; let a = *p; while d.get(*p).is_some_and(|c| !c.is_ascii_whitespace() && !matches!(c, b'/' | b'<' | b'[' | b'(')) { *p += 1 } let k = String::from_utf8_lossy(&d[a..*p]).into(); v.push((k, engine(d, p, deep + 1)?)) }
                    _ => return None,
                }
            }
        }
        b'[' => { *p += 1; let mut v = vec![]; loop { ws(p); if *d.get(*p)? == b']' { *p += 1; return Some(E::List(v)) } v.push(engine(d, p, deep + 1)?) } }
        b'(' => {
            *p += 1;
            let mut b = vec![];
            loop { match *d.get(*p)? { b')' => { *p += 1; break } b'\\' => { b.push(*d.get(*p + 1)?); *p += 2 } c => { b.push(c); *p += 1 } } }
            let s = if b.starts_with(&[0xfe, 0xff]) { String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { b.iter().map(|c| *c as char).collect() };
            Some(E::Str(s))
        }
        b'/' => { *p += 1; while d.get(*p).is_some_and(|c| !c.is_ascii_whitespace() && !matches!(c, b'/' | b'>' | b']')) { *p += 1 } Some(E::No) }
        _ => {
            let a = *p;
            while d.get(*p).is_some_and(|c| !c.is_ascii_whitespace() && !matches!(c, b'>' | b']' | b'/' | b'<' | b'[' | b'(')) { *p += 1 }
            if *p == a { return None }
            Some(match &d[a..*p] { b"true" => E::Num(1.), b"false" => E::Num(0.), s => std::str::from_utf8(s).ok().and_then(|s| s.parse().ok()).filter(|v: &f64| v.is_finite()).map_or(E::No, E::Num) })
        }
    }
}
/// Blok `TySh` menjadi layer teks yang bisa disunting.
pub fn text(d: &[u8], name: &str, size: [f64; 2], dur: f64) -> Option<Layer> {
    let mut r = Rd { d, p: 0 };
    r.u16()?;
    let m = [r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?, r.f64()?];
    r.u16()?;
    if r.u32()? != 16 { return None }
    let t = descriptor(&mut r, 0)?;
    let D::Raw(raw) = t.get("EngineData")? else { return None };
    let e = engine(raw, &mut 0, 0)?;
    let E::Str(s) = e.at("EngineDict/Editor/Text")? else { return None };
    let all = s.trim_end_matches(['\r', '\n', '\u{3}']).replace(['\r', '\u{3}'], "\n");
    let fonts: Vec<&str> = e.list("ResourceDict/FontSet").iter().map(|f| match f.at("Name") { Some(E::Str(s)) => s.as_str(), _ => "" }).collect();
    let (kx, ky) = (m[0].hypot(m[1]), m[2].hypot(m[3]));
    if !(kx > 1e-6 && ky > 1e-6) { return None }
    let base = e.list("ResourceDict/StyleSheetSet").get(e.num("ResourceDict/TheNormalStyleSheet").unwrap_or(0.) as usize);
    // Nilai yang tidak tertulis pada potongan huruf diambil dari gaya dasar dokumen.
    let style = |x: Option<&E>| {
        let g = |k: &str| x.and_then(|x| x.at(&format!("StyleSheet/StyleSheetData/{k}"))).or_else(|| base?.at(&format!("StyleSheetData/{k}")));
        let n = |k: &str| match g(k) { Some(E::Num(v)) => Some(*v), _ => None };
        let col = |k: &str| match g(k)?.at("Values")? { E::List(v) => { let v: Vec<f64> = v.iter().map(|x| if let E::Num(v) = x { v.clamp(0., 1.) } else { 0. }).collect(); match v.len() { 4 => Some([v[1], v[2], v[3], 1.]), 2 => Some([v[1], v[1], v[1], 1.]), 5 => Some([(1. - v[1]) * (1. - v[4]), (1. - v[2]) * (1. - v[4]), (1. - v[3]) * (1. - v[4]), 1.]), _ => None } } _ => None };
        let stroke = n("StrokeFlag") == Some(1.);
        rich::Style {
            font: n("Font").and_then(|i| fonts.get(i as usize)).and_then(|f| bm_render::text::font_by_postscript(f)),
            size: Some((n("FontSize").unwrap_or(12.) * ky * 100.).round() / 100.), fill: col("FillColor"), fill_on: Some(n("FillFlag") != Some(0.)),
            stroke: if stroke { col("StrokeColor") } else { None }, stroke_width: stroke.then(|| n("OutlineWidth").unwrap_or(1.) * ky),
            tracking: Some(n("Tracking").unwrap_or(0.)), baseline: Some(n("BaselineShift").unwrap_or(0.) * ky),
            hscale: Some(n("HorizontalScale").unwrap_or(1.) * 100. * kx / ky), vscale: Some(n("VerticalScale").unwrap_or(1.) * 100.),
            bold: Some(n("FauxBold") == Some(1.)), italic: Some(n("FauxItalic") == Some(1.)), ..Default::default()
        }
    };
    let runs = e.list("EngineDict/StyleRun/RunArray");
    let lens = e.list("EngineDict/StyleRun/RunLengthArray");
    let first = style(runs.first());
    let mut l = Layer::new(name, LayerKind::Text, dur, size);
    let lead = { let g = |k: &str| runs.first().and_then(|x| x.num(&format!("StyleSheet/StyleSheetData/{k}"))).or_else(|| base?.num(&format!("StyleSheetData/{k}"))); if g("AutoLeading") == Some(0.) { g("Leading").zip(first.size).map(|(l, s)| l * ky / s * 100.) } else { Some(120.) } };
    let just = e.num("EngineDict/ParagraphRun/RunArray/0/ParagraphSheet/Properties/Justification").unwrap_or(0.);
    let align = match just as i32 { 0 => 0., 1 => 2., 2 => 1., 3 => 3., 4 => 5., 5 => 4., _ => 6. };
    let boxed = e.at("EngineDict/Rendered/Shapes/Children/0/Cookie/Photoshop/BoxBounds").map(|b| (0..4).map(|i| b.num(&i.to_string()).unwrap_or(0.)).collect::<Vec<_>>()).filter(|_| e.num("EngineDict/Rendered/Shapes/Children/0/ShapeType") == Some(1.));
    let g = l.root.child_mut("text")?;
    let mut put = |k: &str, v: Value| if let Some(p) = g.prop_mut(k) { p.value = v };
    put("text", Value::Text(all.clone()));
    if let Some(f) = &first.font { put("font", Value::Text(f.clone())) }
    for (k, v) in [("size", first.size), ("fill_on", first.fill_on.map(|v| v as u8 as f64)), ("stroke_width", first.stroke_width), ("tracking", first.tracking), ("baseline", first.baseline), ("hscale", first.hscale), ("vscale", first.vscale), ("bold", first.bold.map(|v| v as u8 as f64)), ("italic", first.italic.map(|v| v as u8 as f64)), ("leading", lead), ("align", Some(align))] { if let Some(v) = v { put(k, Value::Num(v)) } }
    if let Some(c) = first.fill { put("fill", Value::Color(c)) }
    if let Some(c) = first.stroke { put("stroke", Value::Color(c)) }
    // Potongan yang berbeda dari huruf pertama menjadi gaya per huruf; panjangnya dalam satuan UTF-16.
    let (mut v, mut at) = (vec![], 0usize);
    let pos: Vec<usize> = all.chars().enumerate().flat_map(|(i, c)| std::iter::repeat_n(i, c.len_utf16())).collect();
    let n = all.chars().count();
    for (i, x) in runs.iter().enumerate() {
        let len = match lens.get(i) { Some(E::Num(v)) => *v as usize, _ => break };
        let (a, z) = (pos.get(at).copied().unwrap_or(n), pos.get(at + len).copied().unwrap_or(n));
        at += len;
        if i == 0 || z <= a { continue }
        let s = style(Some(x));
        let d = rich::Style { font: s.font.filter(|f| Some(f) != first.font.as_ref()), size: s.size.filter(|v| Some(*v) != first.size), fill: s.fill.filter(|v| Some(*v) != first.fill), fill_on: s.fill_on.filter(|v| Some(*v) != first.fill_on), stroke: s.stroke.filter(|v| Some(*v) != first.stroke), stroke_width: s.stroke_width.filter(|v| Some(*v) != first.stroke_width), tracking: s.tracking.filter(|v| Some(*v) != first.tracking), baseline: s.baseline.filter(|v| Some(*v) != first.baseline), hscale: s.hscale.filter(|v| Some(*v) != first.hscale), vscale: s.vscale.filter(|v| Some(*v) != first.vscale), bold: s.bold.filter(|v| Some(*v) != first.bold), italic: s.italic.filter(|v| Some(*v) != first.italic), ..Default::default() };
        rich::apply(&mut v, a, z, &d);
    }
    if !v.is_empty() { put("runs", Value::Text(rich::write(&v))) }
    let mut at = [m[4], m[5]];
    if let Some(b) = boxed {
        let (w, h) = ((b[2] - b[0]) * kx, (b[3] - b[1]) * ky);
        if w > 1. && h > 1. { put("wrap", Value::Num(w)); put("box_h", Value::Num(h + first.size.unwrap_or(12.) * 0.2)) }
        // Titik layer kotak teks: tepi sesuai perataannya, garis dasar pertama 0,7 kali ukuran huruf di bawah sisi atas.
        let c = [match align as i32 { 1 => (b[0] + b[2]) / 2., 2 => b[2], _ => b[0] }, b[1] + first.size.unwrap_or(12.) * 0.7 / ky];
        at = [m[0] * c[0] + m[2] * c[1] + m[4], m[1] * c[0] + m[3] * c[1] + m[5]];
    }
    l.tr_mut("position").value = Value::V3([at[0], at[1], 0.]);
    l.tr_mut("rotation").value = Value::Num((m[1].atan2(m[0]).to_degrees() * 100.).round() / 100.);
    Some(l)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(s: &str) -> Vec<u8> { if s.len() == 4 { [&[0u8; 4][..], s.as_bytes()].concat() } else { [&(s.len() as u32).to_be_bytes()[..], s.as_bytes()].concat() } }
    fn num(k: &str, v: f64) -> Vec<u8> { [id(k), b"UntF#Prc".to_vec(), v.to_be_bytes().to_vec()].concat() }
    fn yes(k: &str, v: bool) -> Vec<u8> { [id(k), b"bool".to_vec(), vec![v as u8]].concat() }
    fn en(k: &str, v: &str) -> Vec<u8> { [id(k), b"enum".to_vec(), id("Tipe"), id(v)].concat() }
    fn desc(v: &[Vec<u8>]) -> Vec<u8> { [0u32.to_be_bytes().to_vec(), id("null"), (v.len() as u32).to_be_bytes().to_vec(), v.concat()].concat() }
    fn obj(k: &str, v: &[Vec<u8>]) -> Vec<u8> { [id(k), b"Objc".to_vec(), desc(v)].concat() }
    fn lfx() -> Vec<u8> {
        let red = obj("Clr ", &[num("Rd  ", 255.), num("Grn ", 0.), num("Bl  ", 0.)]);
        [vec![0, 0, 0, 0, 0, 0, 0, 16], desc(&[yes("masterFXSwitch", true),
            obj("DrSh", &[yes("enab", true), num("Opct", 60.), red.clone(), yes("uglg", false), num("lagl", 90.), num("Dstn", 7.), num("Ckmt", 10.), num("blur", 9.)]),
            obj("FrFX", &[yes("enab", false), en("Styl", "InsF"), en("Md  ", "Mltp"), num("Sz  ", 4.), red])])].concat()
    }
    #[test]
    fn layer_styles() {
        let g = styles(&lfx(), [33., 44.], 0.5, &mut vec![]).unwrap();
        let v = |g: &Group, k: &str| g.prop(k).unwrap().value.num();
        assert_eq!((v(&g, "fill"), v(&g, "angle"), v(&g, "alt")), (50., 33., 44.));
        let s: Vec<_> = g.groups().collect();
        assert_eq!((s[0].kind.as_str(), v(s[0], "dist"), v(s[0], "size"), v(s[0], "spread"), v(s[0], "global"), v(s[0], "opacity")), ("style.shadow", 7., 9., 10., 0., 60.));
        assert_eq!((s[1].kind.as_str(), s[1].enabled, v(s[1], "pos"), v(s[1], "size"), v(s[1], "blend")), ("style.stroke", false, 1., 4., index(Blend::Multiply)));
    }
    #[test]
    fn adjustments() {
        let w = |v: &[i16]| v.iter().flat_map(|v| v.to_be_bytes()).collect::<Vec<u8>>();
        let n = |g: &[Group], k: &str| g[0].prop(k).unwrap().value.num();
        let g = adjust(b"brit", &w(&[30, -20, 0, 0]), None, false).unwrap();
        assert_eq!((n(&g, "brightness"), n(&g, "contrast"), n(&g, "legacy")), (30., -20., 1.));
        let g = adjust(b"levl", &w(&[2, 10, 240, 5, 250, 150, 1, 2, 3, 4, 100, 1, 2, 3, 4, 100, 1, 2, 3, 4, 100]), None, false).unwrap();
        assert_eq!((n(&g, "m_ib"), n(&g, "m_ow"), n(&g, "m_g"), n(&g, "b_iw")), (10., 250., 1.5, 2.));
        let g = adjust(b"curv", &[vec![0], w(&[1, 0, 1, 3, 0, 0, 200, 128, 255, 255])].concat(), None, false).unwrap();
        let Value::Curve(p) = &g[0].prop("rgb").unwrap().value else { panic!() };
        assert!(p.len() > 20 && p.iter().any(|q| (q[0] - 128. / 255.).abs() < 1e-6 && (q[1] - 200. / 255.).abs() < 1e-6));
        assert!(adjust(b"clrL", &[], None, false).is_none());
    }
    #[test]
    fn engine_data() {
        let d = b"<< /A << /B [ 1 2.5 -3 ] /C (\xfe\xff\x00a\x00b) >> /D true >>";
        let e = engine(d, &mut 0, 0).unwrap();
        assert_eq!((e.num("A/B/1"), e.num("A/B/2"), e.num("D")), (Some(2.5), Some(-3.), Some(1.)));
        assert!(matches!(e.at("A/C"), Some(E::Str(s)) if s == "ab"));
    }
    #[test]
    fn broken_blocks_never_panic() {
        let base = lfx();
        let mut s = 7u32;
        let mut r = || { s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (s >> 8) as usize };
        for _ in 0..3000 {
            let mut d = base.clone();
            for _ in 0..1 + r() % 4 { let i = r() % d.len(); d[i] = r() as u8 }
            d.truncate(r() % (base.len() + 1));
            styles(&d, [0.; 2], 1., &mut vec![]);
            gradient_fill(&d);
            outline(&d);
            text(&d, "x", [10.; 2], 1.);
            for k in [b"brit", b"levl", b"curv", b"expA", b"vibA", b"hue2", b"blnc", b"blwh", b"phfl", b"mixr", b"post", b"thrs", b"grdm", b"selc"] { adjust(k, &d, None, false); }
            engine(&d, &mut 0, 0);
        }
    }
}
