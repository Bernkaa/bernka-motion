//! Pembaca PSD dan PSB: tiap layer menjadi footage, tiap grup menjadi komposisi.
//! Berkas dari luar tidak dipercaya: semua pembacaan diperiksa batasnya.
use crate::svg::Scene;
use bm_core::*;
use bm_render::Buf;
use rayon::prelude::*;
use std::io::Read;
use std::path::Path;

type R<T> = Result<T, String>;
fn bad<T>() -> R<T> {
    Err("Berkas PSD rusak atau terpotong".into())
}
#[derive(Clone, Copy)]
struct Rd<'a> {
    d: &'a [u8],
    p: usize,
}
impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> R<&'a [u8]> {
        let e = self.p.checked_add(n).filter(|e| *e <= self.d.len());
        let Some(e) = e else { return bad() };
        let s = &self.d[self.p..e];
        self.p = e;
        Ok(s)
    }
    fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> R<u16> {
        let b = self.take(2)?;
        Ok(u16::from_be_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> R<u32> {
        let b = self.take(4)?;
        Ok(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    /// Panjang bagian: 4 byte di PSD, 8 byte di PSB.
    fn len(&mut self, big: bool) -> R<usize> {
        if big {
            let h = self.u32()?;
            let l = self.u32()?;
            return usize::try_from((h as u64) << 32 | l as u64).map_err(|_| "Berkas PSD terlalu besar".into());
        }
        Ok(self.u32()? as usize)
    }
    fn sub(&mut self, n: usize) -> R<Rd<'a>> {
        Ok(Rd { d: self.take(n)?, p: 0 })
    }
    fn left(&self) -> usize {
        self.d.len() - self.p
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: usize,
    pub h: usize,
}
fn rect(r: &mut Rd) -> R<Rect> {
    let (t, l, b, rr) = (r.u32()? as i32, r.u32()? as i32, r.u32()? as i32, r.u32()? as i32);
    let (w, h) = ((rr as i64 - l as i64).max(0), (b as i64 - t as i64).max(0));
    if w > 300_000 || h > 300_000 || w * h > 1 << 28 {
        return bad();
    }
    Ok(Rect { x: l, y: t, w: w as usize, h: h as usize })
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Section {
    None,
    Open,
    /// Penanda dasar grup.
    End,
}
#[derive(Clone, Debug)]
struct Chan {
    id: i16,
    at: usize,
    len: usize,
}
#[derive(Clone, Debug)]
pub struct PLayer {
    pub name: String,
    pub rect: Rect,
    pub hidden: bool,
    pub opacity: f64,
    pub blend: Option<Blend>,
    pub clip: bool,
    pub section: Section,
    /// Warna polos (Solid Color fill layer).
    pub solid: Option<[f64; 4]>,
    /// Isian selain warna polos (gradien, pola).
    pub other_fill: bool,
    pub adjustment: bool,
    /// Layer Styles, sudah dibaca menjadi grup.
    pub styles: Option<Group>,
    /// Isian gradien sebagai Gradient Overlay.
    pub ramp: Option<Group>,
    /// Efek pengganti adjustment layer.
    pub adjust: Option<Vec<Group>>,
    /// Isi blok teks, dibaca saat teksnya ingin disunting.
    pub text: Option<Vec<u8>>,
    pub lost: Vec<&'static str>,
    /// Ukuran kotak batas path vektor, dalam piksel.
    boxed: Option<[f64; 2]>,
    /// Path vektor: operasi gabung, titik dalam pecahan ukuran dokumen, dan apakah dibalik.
    pub vector: Option<(Vec<(i16, BPath)>, bool)>,
    /// Lebar garis tepi bentuk dan warnanya.
    pub stroke: Option<(f64, [f64; 4], u8)>,
    /// Grup yang tembus: isinya menyatu dengan layer di bawahnya.
    pub pass: bool,
    pub filled: bool,
    chans: Vec<Chan>,
    mask: Option<(Rect, u8)>,
    /// Density (0..1) dan Feather (piksel) untuk mask layer, lalu untuk mask vektor.
    soft: [f64; 4],
}
pub struct Psd {
    pub w: usize,
    pub h: usize,
    pub layers: Vec<PLayer>,
    depth: u16,
    mode: u16,
    pal: Vec<u8>,
    big: bool,
    channels: usize,
    merged: usize,
    d: Vec<u8>,
}

fn blend(k: &[u8]) -> Option<Blend> {
    use Blend::*;
    Some(match k {
        b"norm" | b"pass" => Normal, b"diss" => Dissolve, b"dark" => Darken, b"mul " => Multiply, b"idiv" => ColorBurn, b"lbrn" => LinearBurn, b"dkCl" => DarkerColor,
        b"lite" => Lighten, b"scrn" => Screen, b"div " => ColorDodge, b"lddg" => Add, b"lgCl" => LighterColor, b"over" => Overlay, b"sLit" => SoftLight, b"hLit" => HardLight,
        b"vLit" => VividLight, b"lLit" => LinearLight, b"pLit" => PinLight, b"hMix" => HardMix, b"diff" => Difference, b"smud" => Exclusion, b"fsub" => Subtract, b"fdiv" => Divide,
        b"hue " => Hue, b"sat " => Saturation, b"colr" => Color, b"lum " => Luminosity,
        _ => return None,
    })
}
const ADJ: &[&[u8; 4]] = &[b"brit", b"levl", b"curv", b"expA", b"vibA", b"hue2", b"hue ", b"blnc", b"blwh", b"phfl", b"mixr", b"clrL", b"nvrt", b"post", b"thrs", b"grdm", b"selc"];

pub fn read(path: &Path) -> R<Psd> {
    parse(std::fs::read(path).map_err(|e| e.to_string())?)
}
/// Arah dan ketinggian cahaya dokumen untuk Layer Styles.
fn lights(mut r: Rd) -> [f64; 2] {
    let mut o = [120., 30.];
    let mut f = || -> R<()> {
        while r.left() >= 12 {
            r.take(4)?;
            let id = r.u16()?;
            let n = r.u8()? as usize;
            r.take(n + (n + 1) % 2)?;
            let n = r.u32()? as usize;
            let mut b = r.sub(n)?;
            match id { 1037 if n >= 4 => o[0] = b.u32()? as i32 as f64, 1049 if n >= 4 => o[1] = b.u32()? as i32 as f64, _ => {} }
            r.take((n & 1).min(r.left()))?;
        }
        Ok(())
    };
    let _ = f();
    o
}
pub fn parse(d: Vec<u8>) -> R<Psd> {
    let mut r = Rd { d: &d, p: 0 };
    if r.take(4).ok() != Some(b"8BPS") {
        return Err("Bukan berkas PSD".into());
    }
    let big = match r.u16()? { 1 => false, 2 => true, _ => return Err("Versi PSD tidak dikenal".into()) };
    r.take(6)?;
    let (channels, h, w, depth, mode) = (r.u16()? as usize, r.u32()? as usize, r.u32()? as usize, r.u16()?, r.u16()?);
    if w == 0 || h == 0 || w > 32_768 || h > 32_768 || w * h > 1 << 28 || channels == 0 || channels > 56 {
        return Err("Ukuran PSD di luar jangkauan (maksimal 32768 piksel)".into());
    }
    if !matches!(depth, 1 | 8 | 16 | 32) || !matches!(mode, 0 | 1 | 2 | 3 | 4 | 8 | 9) {
        return Err("Mode warna PSD ini belum didukung. Ubah ke RGB di Photoshop lalu simpan lagi.".into());
    }
    let n = r.u32()? as usize;
    let pal = r.take(n)?.to_vec();
    let n = r.u32()? as usize;
    let light = (lights(r.sub(n)?), matches!(mode, 1 | 8));
    let n = r.len(big)?;
    let lm = r.p;
    let mut s = r.sub(n)?;
    let merged = r.p;
    let mut layers = vec![];
    if s.left() >= 4 {
        let n = s.len(big)?;
        let at = lm + s.p;
        let mut l = s.sub(n)?;
        if l.left() > 2 {
            layers = layer_info(&mut l, at, big, light)?;
        } else if s.left() >= 4 {
            // Dokumen 16 dan 32 bit menyimpan layer di blok tambahan.
            let n = s.u32()? as usize;
            s.take(n)?;
            while s.left() >= 12 {
                if !matches!(s.take(4)?, b"8BIM" | b"8B64") {
                    break;
                }
                let k = s.take(4)?;
                let n = s.len(big && wide(k))?;
                let at = lm + s.p;
                let mut b = s.sub(n)?;
                if matches!(k, b"Lr16" | b"Lr32" | b"Layr") {
                    layers = layer_info(&mut b, at, big, light)?;
                    break;
                }
                // Blok dibulatkan ke kelipatan empat.
                let pad = n.next_multiple_of(4) - n;
                s.take(pad.min(s.left()))?;
            }
        }
    }
    if depth == 32 {
        // Warna isian dokumen 32 bit ditulis sebagai cahaya linear.
        for c in layers.iter_mut().flat_map(|l: &mut PLayer| l.solid.iter_mut().chain(l.stroke.iter_mut().map(|s| &mut s.1))) {
            (0..3).for_each(|i| c[i] = c[i].powf(1. / 2.2));
        }
    }
    Ok(Psd { w, h, layers, depth, mode, pal, big, channels, merged, d })
}
/// Kunci yang panjangnya 8 byte di PSB.
fn wide(k: &[u8]) -> bool {
    matches!(k, b"LMsk" | b"Lr16" | b"Lr32" | b"Layr" | b"Mt16" | b"Mt32" | b"Mtrn" | b"Alph" | b"FMsk" | b"lnk2" | b"FEid" | b"FXid" | b"PxSD")
}
fn layer_info(r: &mut Rd, base: usize, big: bool, light: ([f64; 2], bool)) -> R<Vec<PLayer>> {
    let n = (r.u16()? as i16).unsigned_abs() as usize;
    if n > 20_000 {
        return bad();
    }
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        v.push(record(r, big, light)?);
    }
    // Data piksel semua layer menyusul berurutan setelah semua catatan.
    for l in &mut v {
        for c in &mut l.chans {
            c.at = base + r.p;
            r.take(c.len)?;
        }
    }
    Ok(v)
}
fn record(r: &mut Rd, big: bool, (light, gray): ([f64; 2], bool)) -> R<PLayer> {
    let rc = rect(r)?;
    let n = r.u16()? as usize;
    let mut chans = vec![];
    for _ in 0..n.min(56) {
        chans.push(Chan { id: r.u16()? as i16, at: 0, len: r.len(big)? });
    }
    r.take(4)?;
    let mut bl = blend(r.take(4)?);
    let (op, clip, flags, _) = (r.u8()?, r.u8()? != 0, r.u8()?, r.u8()?);
    let n = r.u32()? as usize;
    let mut x = r.sub(n)?;
    let mn = x.u32()? as usize;
    let mut m = x.sub(mn)?;
    let mut soft = [1., 0., 1., 0.];
    let mask = if mn >= 18 {
        let (q, c, f) = (rect(&mut m)?, m.u8()?, m.u8()?);
        if f & 16 != 0 {
            let k = m.u8()?;
            let f8 = |m: &mut Rd| -> R<f64> { let b = m.take(8)?; let v = f64::from_be_bytes(b.try_into().unwrap()); Ok(if v.is_finite() { v.clamp(0., 1000.) } else { 0. }) };
            if k & 1 != 0 { soft[0] = m.u8()? as f64 / 255. }
            if k & 2 != 0 { soft[1] = f8(&mut m)? }
            if k & 4 != 0 { soft[2] = m.u8()? as f64 / 255. }
            if k & 8 != 0 { soft[3] = f8(&mut m)? }
        }
        // Bit 1 = mask dimatikan.
        (f & 2 == 0).then_some((q, c))
    } else {
        None
    };
    let n = x.u32()? as usize;
    x.take(n)?;
    let n = x.u8()? as usize;
    let mut name: String = x.take(n)?.iter().map(|c| *c as char).collect();
    x.take(((n + 1).next_multiple_of(4) - (n + 1)).min(x.left()))?;
    let mut l = PLayer { name: String::new(), rect: rc, hidden: flags & 2 != 0, opacity: op as f64 / 255., blend: bl, clip, section: Section::None, solid: None, other_fill: false, adjustment: false, styles: None, ramp: None, adjust: None, text: None, lost: vec![], boxed: None, soft, vector: None, stroke: None, pass: false, filled: true, chans, mask };
    let (mut fx, mut adj, mut edge, mut fill) = (None, None, None, 1.);
    while x.left() >= 12 {
        if !matches!(x.take(4)?, b"8BIM" | b"8B64") {
            break;
        }
        let k = x.take(4)?;
        let n = x.len(big && wide(k))?;
        let mut b = x.sub(n)?;
        match k {
            b"luni" => {
                let n = b.u32()? as usize;
                if n * 2 <= b.left() {
                    let u: Vec<u16> = b.take(n * 2)?.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                    name = String::from_utf16_lossy(&u).trim_end_matches('\0').into();
                }
            }
            b"lsct" | b"lsdk" => {
                l.section = match b.u32()? { 1 | 2 => Section::Open, 3 => Section::End, _ => Section::None };
                if b.left() >= 8 {
                    b.take(4)?;
                    let k = b.take(4)?;
                    l.pass = k == b"pass";
                    bl = blend(k);
                }
            }
            b"iOpa" => fill = b.u8()? as f64 / 255.,
            b"SoCo" => l.solid = solid_color(b.d),
            b"GdFl" => { l.ramp = crate::psdfx::gradient_fill(b.d); l.other_fill = l.ramp.is_none() }
            b"PtFl" => l.other_fill = true,
            b"TySh" => l.text = Some(b.d.to_vec()),
            b"CgEd" => edge = Some(b.d),
            // Isi bentuk di Photoshop baru: kunci isian lalu deskriptornya.
            b"vscg" => match b.d.get(..4) {
                Some(b"SoCo") => l.solid = solid_color(b.d),
                Some(b"GdFl") => { l.ramp = crate::psdfx::gradient_fill(&b.d[4..]); l.other_fill = l.ramp.is_none() }
                _ => l.other_fill = true,
            },
            b"vstk" => (l.stroke, l.filled) = crate::psdfx::outline(b.d),
            b"vmsk" | b"vsms" => l.vector = vector(&mut b).ok().flatten(),
            b"lfx2" if fx.is_none() => fx = Some(b.d),
            b"lfxs" if fx.is_none() => fx = Some(b.d),
            b"lmfx" => fx = Some(b.d),
            k if ADJ.iter().any(|a| *a == k) => { l.adjustment = true; adj = k.try_into().ok().map(|k: [u8; 4]| (k, b.d)) }
            _ => {}
        }
        x.take((n & 1).min(x.left()))?;
    }
    if let Some((k, d)) = adj { l.adjust = crate::psdfx::adjust(&k, d, edge, gray) }
    // Fill Opacity hanya meredupkan isi; gaya layernya tetap penuh.
    l.styles = fx.and_then(|d| crate::psdfx::styles(d, light, fill, &mut l.lost));
    if l.styles.is_none() { l.opacity *= fill }
    l.blend = bl;
    l.name = name;
    Ok(l)
}
/// Warna dari deskriptor `SoCo`: cukup cari tiga angka ganda Rd, Grn, Bl.
fn solid_color(d: &[u8]) -> Option<[f64; 4]> {
    let f = |k: &[u8]| {
        let i = d.windows(k.len()).position(|w| w == k)? + k.len();
        Some((f64::from_be_bytes(d.get(i..i + 8)?.try_into().ok()?) / 255.).clamp(0., 1.))
    };
    let raw = |k: &[u8]| {
        let i = d.windows(k.len()).position(|w| w == k)? + k.len();
        Some((f64::from_be_bytes(d.get(i..i + 8)?.try_into().ok()?) / 100.).clamp(0., 1.))
    };
    if let (Some(r), Some(g), Some(b)) = (f(b"Rd  doub"), f(b"Grn doub"), f(b"Bl  doub")) {
        return Some([r, g, b, 1.]);
    }
    if let Some(g) = raw(b"Gry doub") {
        return Some([1. - g, 1. - g, 1. - g, 1.]);
    }
    let v = [raw(b"Cyn doub")?, raw(b"Mgntdoub")?, raw(b"Ylw doub")?, raw(b"Blckdoub")?].map(|v| v as f32);
    let o = cmyk(v[0], v[1], v[2], v[3]).map(|v| v as f64);
    Some([o[0], o[1], o[2], 1.])
}
/// Path vektor: catatan 26 byte berisi awal sub-path dan titik Bézier 8.24.
#[allow(clippy::type_complexity)]
fn vector(b: &mut Rd) -> R<Option<(Vec<(i16, BPath)>, bool)>> {
    b.u32()?;
    let flags = b.u32()?;
    if flags & 4 != 0 {
        return Ok(None);
    }
    let mut v: Vec<(i16, BPath)> = vec![];
    while b.left() >= 26 {
        let mut q = b.sub(26)?;
        match q.u16()? {
            k @ (0 | 3) => {
                q.u16()?;
                v.push((q.u16()? as i16, BPath { pts: vec![], closed: k == 0 }));
            }
            1 | 2 | 4 | 5 => {
                let mut p = [[0f64; 2]; 3];
                for p in &mut p {
                    let (y, x) = (q.u32()? as i32, q.u32()? as i32);
                    *p = [x as f64 / 16_777_216., y as f64 / 16_777_216.];
                }
                let [i, a, o] = p;
                if let Some((_, b)) = v.last_mut() { b.pts.push(BPt { p: a, i: [i[0] - a[0], i[1] - a[1]], o: [o[0] - a[0], o[1] - a[1]] }) }
            }
            _ => {}
        }
    }
    v.retain(|p| p.1.pts.len() > 1);
    Ok((!v.is_empty()).then_some((v, flags & 1 != 0)))
}

/// Satu baris PackBits.
fn unpack(s: &[u8], o: &mut [u8]) {
    let (mut i, mut j) = (0, 0);
    while i < s.len() && j < o.len() {
        let n = s[i] as i8;
        i += 1;
        if n >= 0 {
            let k = (n as usize + 1).min(s.len() - i).min(o.len() - j);
            o[j..j + k].copy_from_slice(&s[i..i + k]);
            i += k;
            j += k;
        } else if n != -128 && i < s.len() {
            let k = (1 - n as isize) as usize;
            let k = k.min(o.len() - j);
            o[j..j + k].fill(s[i]);
            i += 1;
            j += k;
        }
    }
}
impl Psd {
    fn row(&self, w: usize) -> usize {
        match self.depth { 1 => w.div_ceil(8), d => w * d as usize / 8 }
    }
    /// Uraikan `n` bidang berukuran `w`x`h` dari data yang diawali kode kompresi.
    fn planes(&self, r: &mut Rd, w: usize, h: usize, n: usize) -> R<Vec<Vec<f32>>> {
        let (c, row) = (r.u16()?, self.row(w));
        let total = row * h * n;
        let mut raw = vec![0u8; total];
        match c {
            0 => {
                let s = r.take(total.min(r.left()))?;
                raw[..s.len()].copy_from_slice(s);
            }
            1 => {
                let mut lens = Vec::with_capacity(h * n);
                for _ in 0..h * n {
                    lens.push(if self.big { r.u32()? as usize } else { r.u16()? as usize });
                }
                let mut rows = Vec::with_capacity(h * n);
                for l in lens {
                    rows.push(r.take(l.min(r.left()))?);
                }
                if row > 0 {
                    raw.par_chunks_mut(row).zip(rows).for_each(|(o, s)| unpack(s, o));
                }
            }
            2 | 3 => {
                let mut z = flate2::read::ZlibDecoder::new(r.take(r.left())?);
                let mut at = 0;
                while at < total {
                    match z.read(&mut raw[at..]) {
                        Ok(0) | Err(_) => break,
                        Ok(k) => at += k,
                    }
                }
                if c == 3 && row > 0 {
                    raw.par_chunks_mut(row).for_each(|r| predict(r, self.depth, w));
                }
            }
            _ => return bad(),
        }
        if w == 0 || h == 0 {
            return Ok(vec![vec![]; n]);
        }
        let d = self.depth;
        Ok(raw.par_chunks(row * h).map(|p| {
            let mut o = Vec::with_capacity(w * h);
            for r in p.chunks(row) {
                match d {
                    1 => o.extend((0..w).map(|x| if r[x / 8] >> (7 - x % 8) & 1 == 1 { 0. } else { 1. })),
                    8 => o.extend(r.iter().map(|v| *v as f32 / 255.)),
                    16 => o.extend(r.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]]) as f32 / 65535.)),
                    _ => o.extend(r.chunks_exact(4).map(|b| f32::from_be_bytes([b[0], b[1], b[2], b[3]])).map(|v| if v.is_finite() { v.max(0.) } else { 0. })),
                }
            }
            o
        }).collect())
    }
    fn color_channels(&self) -> usize {
        match self.mode { 3 | 9 => 3, 4 => 4, _ => 1 }
    }
    /// Warna satu piksel → RGB.
    fn rgb(&self, c: &[f32]) -> [f32; 3] {
        // Dokumen 32 bit menyimpan cahaya linear.
        let g = |v: f32| if self.depth == 32 { v.powf(1. / 2.2) } else { v };
        match self.mode {
            3 => [g(c[0]), g(c[1]), g(c[2])],
            4 => cmyk(1. - c[0], 1. - c[1], 1. - c[2], 1. - c[3]),
            2 => {
                let (i, n) = ((c[0] * 255.).round() as usize, self.pal.len() / 3);
                let f = |k: usize| self.pal.get(i + k * n).copied().unwrap_or(0) as f32 / 255.;
                [f(0), f(1), f(2)]
            }
            9 => lab(c[0] * 100., c[1] * 255. - 128., c[2] * 255. - 128.),
            _ => [g(c[0]); 3],
        }
    }
    /// Piksel satu layer pada kotaknya sendiri, termasuk mask-nya.
    pub fn pixels(&self, i: usize) -> R<Buf> {
        let Some(l) = self.layers.get(i) else { return Err("Layer ini sudah tidak ada di berkas PSD".into()) };
        let (w, h, n) = (l.rect.w, l.rect.h, self.color_channels());
        let plane = |id: i16, w: usize, h: usize| -> R<Option<Vec<f32>>> {
            let Some(c) = l.chans.iter().find(|c| c.id == id) else { return Ok(None) };
            if c.len < 2 {
                return Ok(None);
            }
            Ok(self.planes(&mut Rd { d: &self.d[c.at..c.at + c.len], p: 0 }, w, h, 1)?.pop())
        };
        let col = (0..n as i16).map(|k| Ok(plane(k, w, h)?.unwrap_or_else(|| vec![0.; w * h]))).collect::<R<Vec<_>>>()?;
        let a = plane(-1, w, h)?;
        // Mask yang diburamkan atau diencerkan dibuat seukuran dokumen dulu.
        let whole = if l.mask.is_some() && (l.soft[0] < 0.999 || l.soft[1] > 0.1) { Some(self.mask_image(i)?) } else { None };
        let mask = match l.mask.filter(|_| whole.is_none()) {
            Some((q, d)) => Some((q, d as f32 / 255., plane(-2, q.w, q.h)?.unwrap_or_default())),
            None => None,
        };
        let mut b = Buf::new(w.max(1), h.max(1), 1.);
        if w * h == 0 {
            return Ok(b);
        }
        b.map(|x, y, _| {
            let k = y * w + x;
            let mut c = [0f32; 4];
            for (v, p) in c.iter_mut().zip(&col) { *v = p[k] }
            let mut al = a.as_ref().map_or(1., |a| a[k]);
            if let Some((q, d, m)) = &mask {
                let (u, v) = (x as i32 + l.rect.x - q.x, y as i32 + l.rect.y - q.y);
                al *= if u >= 0 && v >= 0 && (u as usize) < q.w && (v as usize) < q.h { m.get(v as usize * q.w + u as usize).copied().unwrap_or(*d) } else { *d };
            }
            if let Some(m) = &whole { let (u, v) = (x as i32 + l.rect.x, y as i32 + l.rect.y); al *= m.px[v.clamp(0, m.h as i32 - 1) as usize * m.w + u.clamp(0, m.w as i32 - 1) as usize][3] }
            let c = self.rgb(&c);
            [c[0] * al, c[1] * al, c[2] * al, al]
        });
        Ok(b)
    }
    /// Mask sebuah layer sebagai gambar putih seukuran dokumen; untuk grup dan bentuk.
    pub fn mask_image(&self, i: usize) -> R<Buf> {
        let Some((l, (q, d))) = self.layers.get(i).and_then(|l| Some((l, l.mask?))) else { return Err("Mask ini sudah tidak ada di berkas PSD".into()) };
        let c = l.chans.iter().find(|c| c.id == -2 && c.len >= 2);
        let m = match c { Some(c) => self.planes(&mut Rd { d: &self.d[c.at..c.at + c.len], p: 0 }, q.w, q.h, 1)?.pop().unwrap_or_default(), None => vec![] };
        let mut b = Buf::new(self.w, self.h, 1.);
        b.map(|x, y, _| {
            let (u, v) = (x as i32 - q.x, y as i32 - q.y);
            let a = if u >= 0 && v >= 0 && (u as usize) < q.w && (v as usize) < q.h { m.get(v as usize * q.w + u as usize).copied() } else { None };
            [a.unwrap_or(d as f32 / 255.); 4]
        });
        if l.soft[1] > 0.1 { let r = l.soft[1] as f32; b = bm_render::buf::gauss(&b, r, r, true) }
        if l.soft[0] < 0.999 { let k = l.soft[0] as f32; b.map(|_, _, p| [1. - k + k * p[3]; 4]) }
        Ok(b)
    }
    /// Gambar gabungan yang disimpan Photoshop.
    pub fn composite(&self) -> R<Buf> {
        let n = self.color_channels();
        let alpha = self.channels > n && self.mode != 2;
        let p = self.planes(&mut Rd { d: &self.d, p: self.merged }, self.w, self.h, self.channels.min(n + 1))?;
        if p.len() < n {
            return bad();
        }
        let mut b = Buf::new(self.w, self.h, 1.);
        b.map(|x, y, _| {
            let k = y * self.w + x;
            let mut c = [0f32; 4];
            for (v, p) in c.iter_mut().zip(&p[..n]) { *v = p[k] }
            let c = self.rgb(&c);
            let a = if alpha { p.get(n).map_or(1., |p| p[k]) } else { 1. };
            // Warna gabungan sudah dicampur putih di daerah transparan.
            [(c[0] - 1. + a).max(0.), (c[1] - 1. + a).max(0.), (c[2] - 1. + a).max(0.), a]
        });
        Ok(b)
    }
}
/// CMYK → sRGB: campuran warna tinta cetak offset (Neugebauer) supaya tidak terlalu jenuh.
fn cmyk(c: f32, m: f32, y: f32, k: f32) -> [f32; 3] {
    // Kertas, C, M, CM, Y, CY, MY, CMY.
    const INK: [[f32; 3]; 8] = [[255., 255., 255.], [0., 174., 239.], [236., 0., 140.], [46., 49., 146.], [255., 242., 0.], [0., 166., 81.], [237., 28., 36.], [54., 54., 57.]];
    let mut o = [0f32; 3];
    for (i, p) in INK.iter().enumerate() {
        let w = [c, m, y].iter().enumerate().map(|(j, v)| if i >> j & 1 == 1 { *v } else { 1. - v }).product::<f32>();
        for n in 0..3 { o[n] += w * p[n] / 255. }
    }
    // Hitam cetak tidak benar-benar hitam.
    o.map(|v| (v * (1. - k * 0.87)).clamp(0., 1.))
}
fn predict(r: &mut [u8], depth: u16, w: usize) {
    match depth {
        16 => {
            let mut p = 0u16;
            for c in r.chunks_exact_mut(2) {
                p = p.wrapping_add(u16::from_be_bytes([c[0], c[1]]));
                c.copy_from_slice(&p.to_be_bytes());
            }
        }
        32 => {
            // Byte sepadan dikelompokkan per baris, lalu diambil selisihnya.
            for i in 1..r.len() { r[i] = r[i].wrapping_add(r[i - 1]) }
            let s = r.to_vec();
            for x in 0..w { for k in 0..4 { r[x * 4 + k] = s[x + k * w] } }
        }
        _ => for i in 1..r.len() { r[i] = r[i].wrapping_add(r[i - 1]) },
    }
}
fn lab(l: f32, a: f32, b: f32) -> [f32; 3] {
    let fy = (l + 16.) / 116.;
    let f = |t: f32| if t > 6. / 29. { t * t * t } else { 3. * (6f32 / 29.).powi(2) * (t - 4. / 29.) };
    // Putih D50 langsung ke sRGB.
    let (x, y, z) = (0.9642 * f(fy + a / 500.), f(fy), 0.8249 * f(fy - b / 200.));
    let g = |v: f32| { let v = v.clamp(0., 1.); if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 } };
    [g(3.1339 * x - 1.6169 * y - 0.4906 * z), g(-0.9788 * x + 1.9161 * y + 0.0335 * z), g(0.0719 * x - 0.229 * y + 1.4052 * z)]
}

/// Bit penanda: footage ini mask layer, bukan isinya.
/// Feather Photoshop adalah separuh dari Mask Feather di sini.
const FEATHER: f64 = 2.;
pub const MASK: u32 = 1 << 31;

/// Bentuk Photoshop menjadi isi shape layer, relatif terhadap `o`.
fn shape(l: &PLayer, v: &[(i16, BPath)], inv: bool, size: [f64; 2], o: [f64; 2]) -> Group {
    use bm_core::registry::new_group;
    let z = [100.; 2];
    let mut acc: Option<Group> = inv.then(|| new_group("shape.rect", z).with("size", Value::V2(size)).with("position", Value::V2([size[0] / 2. - o[0], size[1] / 2. - o[1]])));
    let mut it = v.iter().peekable();
    while let Some((op, p)) = it.next() {
        let one = |p: &BPath| new_group("shape.path", z).with("path", Value::Path(place(p, size, o)));
        let mut q = one(p);
        // Operasi -1 berarti sub-path ini masih bagian dari bentuk sebelumnya.
        if it.peek().is_some_and(|n| n.0 == -1) {
            q = new_group("shape.group", z).push(q);
            while let Some((_, p)) = it.next_if(|n| n.0 == -1) { q = q.push(one(p)) }
        }
        if acc.is_none() && matches!(op, 2) {
            acc = Some(new_group("shape.rect", z).with("size", Value::V2(size)).with("position", Value::V2([size[0] / 2. - o[0], size[1] / 2. - o[1]])));
        }
        // Operasi disusun bertingkat: hasil sebelumnya menjadi operan pertama.
        let mode = if inv { 2. } else { match op { 1 => 1., 2 => 2., 3 => 3., _ => 4. } };
        acc = Some(match acc {
            None => q,
            Some(a) => new_group("shape.group", z).push(a).push(q).push(new_group("shape.merge", z).with("mode", Value::Num(mode))),
        });
    }
    let mut g = new_group("shape.group", z);
    if let Some(a) = acc { g = g.push(a) }
    if let Some((w, c, pos)) = l.stroke {
        // Garis di dalam atau di luar tepi digambar pada bentuk yang digeser setengah tebalnya.
        if pos != 2 { let mut h = new_group("shape.group", z); for n in &g.items { if let Node::Group(x) = n { h = h.push(x.clone()) } } g = new_group("shape.group", z).push(h.push(new_group("shape.offset", z).with("amount", Value::Num(if pos == 1 { -w / 2. } else { w / 2. }))).push(line(w, c)).push(new_group("shape.transform", z))).push({ let mut h = new_group("shape.group", z); for n in &g.items { if let Node::Group(x) = n { h = h.push(x.clone()) } } fill(h, l).push(new_group("shape.transform", z)) }); return g.push(new_group("shape.transform", z)) }
        g = g.push(line(w, c))
    }
    fill(g, l).push(new_group("shape.transform", z))
}
fn line(w: f64, c: [f64; 4]) -> Group { bm_core::registry::new_group("shape.stroke", [100.; 2]).with("width", Value::Num(w)).with("color", Value::Color(c)).with("join", Value::Num(0.)).with("cap", Value::Num(0.)) }
/// Gradient Overlay menjadi Gradient Fill pada bentuk, dari tepi ke tepi kotak batasnya.
fn ramp(r: &Group, l: &PLayer) -> Option<Group> {
    let s = r.groups().find(|g| g.kind == "style.gradient")?;
    let n = |k: &str| s.prop(k).map_or(0., |p| p.value.num());
    let mut st = bm_core::value::gradient(s.prop("grad")?.value.text());
    if n("reverse") > 0.5 { st = st.iter().rev().map(|x| (1. - x.0, x.1)).collect() }
    let b = l.boxed?;
    let (t, k) = (n("angle").to_radians(), n("scale").max(1.) / 100.);
    let half = (b[0] / t.cos().abs().max(1e-4)).min(b[1] / t.sin().abs().max(1e-4)) / 2. * k;
    let (d, radial) = ([t.cos() * half, -t.sin() * half], n("style") == 1.);
    let c = |v: [f32; 3]| Value::Color([v[0] as f64, v[1] as f64, v[2] as f64, 1.]);
    let (a, z) = (st.first()?, st.last()?);
    let mid = if st.len() > 2 { bm_core::value::gradient_text(&st[1..st.len() - 1]) } else { String::new() };
    Some(bm_core::registry::new_group("shape.gfill", [100.; 2]).with("type", Value::Num(radial as u8 as f64)).with("start", Value::V2(if radial { [0.; 2] } else { [-d[0], -d[1]] })).with("end", Value::V2(d)).with("color1", c(a.1)).with("color2", c(z.1)).with("stops", Value::Text(mid)))
}
/// Isian polos, atau gradien dua ujung bila bentuknya juga bergaris tepi.
fn fill(g: Group, l: &PLayer) -> Group {
    let f = |c| bm_core::registry::new_group("shape.fill", [100.; 2]).with("color", Value::Color(c));
    match (l.filled, l.solid, &l.ramp) { (true, Some(c), _) => g.push(f(c)), (true, None, Some(r)) => match ramp(r, l) { Some(x) => g.push(x), None => g.push(f([1.; 4])) }, _ => g }
}
fn place(p: &BPath, size: [f64; 2], o: [f64; 2]) -> BPath {
    let f = |v: [f64; 2], k: f64| [v[0] * size[0] - o[0] * k, v[1] * size[1] - o[1] * k];
    BPath { pts: p.pts.iter().map(|q| BPt { p: f(q.p, 1.), i: f(q.i, 0.), o: f(q.o, 0.) }).collect(), closed: p.closed }
}

/// PSD berlapis menjadi komposisi; yang tanpa layer menjadi satu gambar.
pub fn import(path: &Path) -> R<Scene> {
    let p = read(path)?;
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("PSD").to_string();
    let ps = path.to_string_lossy().to_string();
    let foot = |layer: Option<u32>, w: usize, h: usize| ItemKind::Footage(Footage { path: ps.clone(), kind: FootageKind::Psd { layer }, w: w as u32, h: h as u32, fps: 0., dur: 0., has_audio: false, rate: 1., loops: 1, proxy: None, interp: Default::default() });
    let size = [p.w as f64, p.h as f64];
    let new = || Comp::new(p.w as u32, p.h as u32, 30., 10.);
    let folder = next_id();
    let mut items = vec![(folder, format!("{name} Layers"), ItemKind::Folder, None)];
    let (mut adj, mut odd, mut fill) = (0, 0, 0);
    let mut lost: Vec<&str> = vec![];
    let centre = |mut l: Layer| {
        l.tr_mut("anchor").value = Value::V3([size[0] / 2., size[1] / 2., 0.]);
        l
    };
    struct Open {
        c: Comp,
        l: Option<PLayer>,
        /// Dasar clipping terakhir.
        base: Option<u64>,
    }
    let mut stack = vec![Open { c: new(), l: None, base: None }];
    // Catatan PSD tersusun dari bawah ke atas; grup dibuka penanda `End` dan ditutup folder-nya.
    for (i, l) in p.layers.iter().enumerate() {
        for s in &l.lost { if !lost.contains(s) { lost.push(*s) } }
        if l.section == Section::End {
            stack.push(Open { c: new(), l: None, base: None });
            continue;
        }
        let mut lay = if l.section == Section::Open {
            if stack.len() < 2 { continue }
            let Some(o) = stack.pop() else { continue };
            let _ = o.l;
            if o.c.layers.is_empty() { continue }
            let id = next_id();
            items.push((id, l.name.clone(), ItemKind::Comp(o.c), Some(folder)));
            let mut q = centre(Layer::new(&l.name, LayerKind::Item(id), 10., size));
            q.collapse = l.pass && l.opacity > 0.999 && !l.clip;
            q
        } else if let (Some((v, inv)), true) = (&l.vector, l.solid.is_some() || l.stroke.is_some() || l.ramp.is_some()) {
            let e = |i: usize| v.iter().flat_map(|p| &p.1.pts).map(|q| q.p[i] * size[i]).fold((f64::MAX, f64::MIN), |a, x| (a.0.min(x), a.1.max(x)));
            let o = [0, 1].map(|i| { let e = e(i); ((e.0 + e.1) / 2.).round() });
            let mut q = Layer::new(&l.name, LayerKind::Shape, 10., size);
            q.tr_mut("position").value = Value::V3([o[0], o[1], 0.]);
            if let Some(c) = q.root.child_mut("contents") { let mut l = l.clone(); l.boxed = Some([0, 1].map(|i| { let e = e(i); e.1 - e.0 })); c.items.push(Node::Group(shape(&l, v, *inv, size, o))) }
            if let (Some(g), Some(e), true) = (&l.ramp, q.root.child_mut("effects"), l.filled && l.stroke.is_none()) { e.items.push(Node::Group(g.clone())) }
            q
        } else if let Some(k) = l.solid {
            let mut q = centre(Layer::new(&l.name, LayerKind::Solid, 10., size));
            if let Some(g) = q.root.child_mut("source") {
                if let Some(s) = g.prop_mut("size") { s.value = Value::V2(size) }
                if let Some(s) = g.prop_mut("color") { s.value = Value::Color(k) }
            }
            q
        } else if let Some(v) = &l.adjust {
            let mut q = centre(Layer::new(&l.name, LayerKind::Solid, 10., size));
            q.adjustment = true;
            if let Some(s) = q.root.child_mut("source").and_then(|g| g.prop_mut("size")) { s.value = Value::V2(size) }
            if let Some(e) = q.root.child_mut("effects") { e.items.extend(v.iter().cloned().map(Node::Group)) }
            q
        } else if let Some(g) = &l.ramp {
            let mut q = centre(Layer::new(&l.name, LayerKind::Solid, 10., size));
            if let Some(s) = q.root.child_mut("source").and_then(|g| g.prop_mut("size")) { s.value = Value::V2(size) }
            if let Some(e) = q.root.child_mut("effects") { e.items.push(Node::Group(g.clone())) }
            q
        } else if l.adjustment {
            adj += 1;
            continue;
        } else {
            if l.rect.w == 0 || l.rect.h == 0 {
                fill += l.other_fill as usize;
                continue;
            }
            let id = next_id();
            items.push((id, l.name.clone(), foot(Some(i as u32), l.rect.w, l.rect.h), Some(folder)));
            let mut q = Layer::new(&l.name, LayerKind::Item(id), 10., size);
            q.tr_mut("anchor").value = Value::V3([l.rect.w as f64 / 2., l.rect.h as f64 / 2., 0.]);
            q.tr_mut("position").value = Value::V3([l.rect.x as f64 + l.rect.w as f64 / 2., l.rect.y as f64 + l.rect.h as f64 / 2., 0.]);
            q
        };
        // Path vektor pada gambar dan grup menjadi mask layer.
        if let (Some((v, inv)), false) = (&l.vector, lay.kind == LayerKind::Shape) {
            let a = lay.tr("anchor").value.v2();
            let p = lay.tr("position").value.v2();
            let o = [p[0] - a[0], p[1] - a[1]];
            if let Some(m) = lay.root.child_mut("masks") {
                m.items = v.iter().take(32).map(|(op, b)| Node::Group(bm_core::registry::new_group("mask", size).with("path", Value::Path(place(b, size, o))).with("feather", Value::Num(l.soft[3] * FEATHER)).with("invert", Value::Num(*inv as u8 as f64)).with("mode", Value::Num(match op { 2 => 1., 3 => 2., 0 if v.len() > 1 => 3., _ => 0. })))).collect();
            }
        }
        let mut extra = None;
        if l.mask.is_some() && !matches!(lay.kind, LayerKind::Item(x) if items.iter().any(|i| i.0 == x && matches!(i.2, ItemKind::Footage(_)))) {
            let id = next_id();
            items.push((id, format!("{} mask", l.name), foot(Some(i as u32 | MASK), p.w, p.h), Some(folder)));
            let mut m = centre(Layer::new(&format!("{} (mask)", l.name), LayerKind::Item(id), 10., size));
            m.visible = false;
            // Dipasang sebagai Set Matte supaya layer ini tetap bisa menjadi dasar clipping layer lain.
            let set = !lay.adjustment && matches!(lay.kind, LayerKind::Solid | LayerKind::Item(_));
            if set { if let Some(e) = lay.root.child_mut("effects") { e.items.insert(0, Node::Group(bm_core::registry::new_group("fx.setmatte", size).with("layer", Value::Num(m.id as f64)))) } }
            else if !l.clip { lay.matte = Some(Matte { layer: m.id, mode: MatteMode::Alpha }) }
            extra = Some(m);
        }
        if let Some(g) = &l.styles {
            if let Some(e) = lay.root.child_mut("effects") {
                // Isian gradien memakai grup yang sama.
                let old = e.items.iter().position(|n| matches!(n, Node::Group(g) if g.kind == "fx.styles")).map(|i| e.items.remove(i));
                let mut g = g.clone();
                let has = g.groups().any(|x| x.kind == "style.gradient");
                if let (Some(Node::Group(o)), false) = (old, has) {
                    if let (Some(a), Some(b)) = (o.prop("fill").filter(|p| p.value.num() == 0.).map(|p| p.value.clone()), g.prop_mut("fill")) { b.value = a } g.items.extend(o.items.into_iter().filter(|n| matches!(n, Node::Group(_)))) }
                e.items.push(Node::Group(g));
            }
        }
        lay.visible = !l.hidden;
        lay.tr_mut("opacity").value = Value::Num((l.opacity * 1000.).round() / 10.);
        odd += l.blend.is_none() as usize;
        lay.blend = l.blend.unwrap_or(Blend::Normal);
        let Some(o) = stack.last_mut() else { continue };
        if l.clip {
            if let Some(b) = o.base {
                let mut to = b;
                // Mask sendiri dan clipping sekaligus: keduanya digabung di komposisi kecil sebagai satu matte.
                if let (Some(m), Some(base)) = (if lay.effects().any(|e| e.kind == "fx.setmatte") { None } else { extra.take() }, o.c.layer(b).cloned()) {
                    let (mut m, mut base) = (m, base);
                    base.id = next_id();
                    base.matte = None;
                    (base.visible, m.visible) = (false, true);
                    m.matte = Some(Matte { layer: base.id, mode: MatteMode::Alpha });
                    let mut c = new();
                    base.adjustment = false;
                    // Mask milik layer dasarnya ikut dibawa ke komposisi kecil ini.
                    let own = base.effects().find(|e| e.kind == "fx.setmatte").and_then(|e| e.prop("layer")).and_then(|p| o.c.layer(p.value.num() as u64)).cloned();
                    let own = own.map(|mut k| { k.id = next_id(); let id = k.id as f64; if let Some(e) = base.root.child_mut("effects") { for n in &mut e.items { if let Node::Group(g) = n { if g.kind == "fx.setmatte" { if let Some(p) = g.prop_mut("layer") { p.value = Value::Num(id) } } } } } k });
                    c.layers = [Some(m), Some(base), own].into_iter().flatten().collect();
                    let id = next_id();
                    items.push((id, format!("{} clip", l.name), ItemKind::Comp(c), Some(folder)));
                    let mut q = centre(Layer::new(&format!("{} (mask)", l.name), LayerKind::Item(id), 10., size));
                    q.visible = false;
                    to = q.id;
                    extra = Some(q);
                }
                lay.matte = Some(Matte { layer: to, mode: MatteMode::Alpha });
            }
        } else {
            o.base = Some(lay.id);
        }
        o.c.layers.splice(0..0, [Some(lay), extra].into_iter().flatten());
    }
    // Grup yang tidak tertutup di berkas rusak tetap dipakai isinya.
    while stack.len() > 1 {
        let Some(o) = stack.pop() else { break };
        if let Some(q) = stack.last_mut() { q.c.layers.splice(0..0, o.c.layers); }
    }
    let Some(o) = stack.pop() else { return bad() };
    let mut c = o.c;
    if c.layers.is_empty() {
        let id = next_id();
        items = vec![(id, name.clone(), foot(None, p.w, p.h), None)];
        c.layers.push(centre(Layer::new(&name, LayerKind::Item(id), 10., size)));
    }
    c.bg = [1.; 3];
    let root = next_id();
    items.insert(0, (root, name, ItemKind::Comp(c), None));
    let mut notes = vec![];
    let mut say = |n: usize, s: &str| if n > 0 { notes.push(format!("{n} {s}")) };
    say(adj, "adjustment layer dilewati (Color Lookup atau yang belum dikenal)");
    say(fill, "layer isian gradien atau pola dilewati");
    say(odd, "mode blend diganti Normal");
    if !lost.is_empty() { notes.push(format!("Layer Style tanpa: {}", lost.join(", "))) }
    Ok(Scene { items, root, notes })
}
/// Teks yang bisa disunting dari layer PSD ke-`i`, beserta letak gambar semulanya saat diimpor (Layer > Create > Convert to Editable Text).
pub fn editable(path: &Path, i: usize) -> R<(Layer, [f64; 2])> {
    let p = read(path)?;
    let l = p.layers.get(i).ok_or("Layer itu tidak ada lagi di berkasnya")?;
    let d = l.text.as_ref().ok_or("Layer ini bukan teks di Photoshop")?;
    let t = crate::psdfx::text(d, &l.name, [p.w as f64, p.h as f64], 10.).ok_or_else(|| "Isi teks layer ini tidak terbaca".to_string())?;
    Ok((t, [l.rect.x as f64 + l.rect.w as f64 / 2., l.rect.y as f64 + l.rect.h as f64 / 2.]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packbits_and_damage() {
        let mut o = [0u8; 8];
        unpack(&[2, 1, 2, 3, 0xfd, 9, 0x80, 0, 7], &mut o);
        assert_eq!(o, [1, 2, 3, 9, 9, 9, 9, 7]);
        unpack(&[0x81], &mut o);
        assert!(parse(b"8BPS".to_vec()).is_err() && parse(vec![]).is_err());
        // Potong berkas sah di setiap tempat: tidak boleh panik.
        let mut d = b"8BPS\0\x01\0\0\0\0\0\0\0\x03\0\0\0\x02\0\0\0\x02\0\x08\0\x03\0\0\0\0\0\0\0\0\0\0\0\0\0\0".to_vec();
        d.extend([10u8, 20, 30, 40].repeat(3));
        let p = parse(d.clone()).unwrap();
        assert!((p.composite().unwrap().px[1][0] - 20. / 255.).abs() < 1e-6);
        for n in 0..d.len() {
            if let Ok(p) = parse(d[..n].to_vec()) { let _ = p.composite(); }
        }
    }
}
