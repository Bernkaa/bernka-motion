//! Pembaca Wavefront OBJ (beserta MTL) dan STL.
use bm_render::mesh::*;
use glam::{Quat, Vec2, Vec3, Vec4};
use std::collections::HashMap;
use std::path::Path;

const MAX_TRIS: usize = 2_000_000;
const DENSE: &str = "Model terlalu rapat (lebih dari 2 juta segitiga)";

/// Baca berkas pendamping. Hanya berkas di dalam folder model; alamat mutlak dari komputer lain dicari menurut namanya.
fn near(dir: &Path, name: &str) -> Option<Vec<u8>> {
    let n = name.trim().trim_matches('"').replace('\\', "/");
    let p = Path::new(&n);
    let safe = !n.contains(':') && p.components().all(|c| matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir));
    if safe { if let Ok(d) = std::fs::read(dir.join(p)) { return Some(d) } }
    let last = n.rsplit('/').next().filter(|x| !x.is_empty() && *x != ".." && !x.contains(':'))?;
    std::fs::read(dir.join(last)).ok()
}
/// Nama berkas di akhir baris peta tekstur, setelah pilihan seperti `-bm 0.5`.
fn map_name(s: &str) -> (&str, f32) {
    let (mut r, mut bump) = (s.trim(), 1.);
    while let Some(o) = r.strip_prefix('-') {
        let mut w = o.splitn(2, char::is_whitespace);
        let (k, rest) = (w.next().unwrap_or(""), w.next().unwrap_or("").trim_start());
        // Berapa nilai yang mengikuti pilihan ini paling banyak.
        let max = match k { "o" | "s" | "t" => 3, "mm" => 2, _ => 1 };
        let mut q = rest;
        for i in 0..max {
            let (a, b) = q.split_once(char::is_whitespace).unwrap_or((q, ""));
            if i > 0 && a.parse::<f32>().is_err() { break }
            if k == "bm" { bump = a.parse().unwrap_or(1.) }
            q = b.trim_start();
        }
        if q.len() >= r.len() { break }
        r = q;
    }
    (r, bump)
}
struct Mats {
    m: Model,
    by: HashMap<String, usize>,
    tex: HashMap<String, Option<usize>>,
}
impl Mats {
    fn texture(&mut self, dir: &Path, n: &str) -> Option<usize> {
        if let Some(i) = self.tex.get(n) { return *i }
        // Peta yang hilang tidak menggagalkan model.
        let r = near(dir, n).and_then(|d| image::load_from_memory(&d).ok()).map(|i| {
            let i = i.into_rgba8();
            self.m.texs.push(Texture::new(i.width() as usize, i.height() as usize, i.pixels().map(|p| p.0).collect()).into());
            self.m.texs.len() - 1
        });
        self.tex.insert(n.into(), r);
        r
    }
    fn mtl(&mut self, dir: &Path, s: &str) {
        let mut cur: Option<usize> = None;
        for l in s.lines() {
            let l = l.trim();
            let (k, r) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
            let v: Vec<f32> = r.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            let c3 = || Vec3::new(v.first().copied().unwrap_or(0.), v.get(1).or(v.first()).copied().unwrap_or(0.), v.get(2).or(v.first()).copied().unwrap_or(0.));
            if k == "newmtl" {
                self.by.insert(r.trim().into(), self.m.mats.len());
                cur = Some(self.m.mats.len());
                self.m.mats.push(Mat { rough: 0.6, ..Default::default() });
                continue;
            }
            let Some(i) = cur else { continue };
            let one = v.first().copied();
            let lk = k.to_ascii_lowercase();
            if lk.starts_with("map_") || matches!(lk.as_str(), "bump" | "norm") {
                let (n, bump) = map_name(r);
                let slot = match lk.as_str() { "map_kd" => 0, "norm" | "map_kn" | "map_norm" => 2, "map_ke" => 4, _ => continue };
                let t = self.texture(dir, n);
                let m = &mut self.m.mats[i];
                m.tex[slot] = t;
                if slot == 2 { m.normal_scale = bump }
                // Banyak pengekspor menulis Kd hitam bila warnanya datang dari tekstur.
                if slot == 0 && t.is_some() && m.color.truncate().max_element() <= 0. { m.color = Vec4::new(1., 1., 1., m.color.w) }
                if slot == 4 && t.is_some() && m.emissive.max_element() <= 0. { m.emissive = Vec3::ONE }
                continue;
            }
            let m = &mut self.m.mats[i];
            match k {
                // Nilai MTL ditulis seperti yang tampak di layar; perhitungan memakai ruang linear.
                "Kd" => m.color = c3().clamp(Vec3::ZERO, Vec3::ONE).to_array().map(lin).into_iter().chain([m.color.w]).collect::<Vec<_>>().try_into().map_or(m.color, Vec4::from_array),
                "Ke" => m.emissive = Vec3::from_array(c3().max(Vec3::ZERO).to_array().map(lin)),
                "Ns" => if let Some(n) = one { m.rough = (2. / (n.max(0.) + 2.)).sqrt().sqrt().clamp(0.05, 1.) },
                "Pr" => if let Some(n) = one { m.rough = n.clamp(0.04, 1.) },
                "Pm" => if let Some(n) = one { m.metal = n.clamp(0., 1.) },
                "d" => if let Some(n) = v.last() { m.color.w = n.clamp(0., 1.); m.alpha = if *n < 0.999 { 2 } else { 0 } },
                "Tr" => if let Some(n) = one { m.color.w = (1. - n).clamp(0., 1.); m.alpha = if n > 0.001 { 2 } else { 0 } },
                _ => {}
            }
        }
    }
}
/// Sudut lipatan: sisi yang bertemu lebih tajam dari ini tetap tampak tajam.
const CREASE: f32 = 0.72;

/// Kumpulkan segitiga satu bagian menjadi geometri, menghitung normal yang tidak ada.
fn prim(f: &[[[u32; 3]; 3]], pos: &[Vec3], uv: &[Vec2], nor: &[Vec3], smooth: &HashMap<u32, Vec<Vec3>>, mat: usize) -> Prim {
    let mut p = Prim { verts: vec![], tris: vec![], mat };
    let mut seen: HashMap<([u32; 3], [u32; 3]), u32> = HashMap::new();
    for t in f {
        let q = t.map(|c| pos[c[0] as usize]);
        let fc = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero();
        p.tris.push(t.map(|c| {
            let n = if c[2] != u32::MAX { nor[c[2] as usize].normalize_or(fc) } else { smooth.get(&c[0]).map_or(fc, |v| v.iter().filter(|n| n.normalize_or_zero().dot(fc) > CREASE).sum::<Vec3>().normalize_or(fc)) };
            *seen.entry((c, n.to_array().map(|v| (v * 1000.) as i32 as u32))).or_insert_with(|| {
                p.verts.push(Vert { p: pos[c[0] as usize], n, uv: uv.get(c[1] as usize).copied().unwrap_or_default(), joints: [0; 4], weights: [0.; 4] });
                p.verts.len() as u32 - 1
            })
        }));
    }
    p
}
fn node(prims: Vec<usize>) -> NodeT {
    NodeT { parent: None, t: Vec3::ZERO, r: Quat::IDENTITY, s: Vec3::ONE, prims, skin: None }
}
pub fn load(path: &Path) -> Result<Model, String> {
    let raw = std::fs::read(path).map_err(|e| e.to_string())?;
    if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("stl")) { return stl(&raw) }
    let dir = path.parent().unwrap_or(Path::new("."));
    let s = String::from_utf8_lossy(&raw).replace("\\\r\n", " ").replace("\\\n", " ");
    let mut mt = Mats { m: Model::default(), by: HashMap::new(), tex: HashMap::new() };
    let (mut pos, mut uv, mut nor): (Vec<Vec3>, Vec<Vec2>, Vec<Vec3>) = (vec![], vec![], vec![]);
    // Tiap objek atau grup menjadi satu bagian; di dalamnya segitiga dikelompokkan per bahan.
    type Part = Vec<(Option<String>, Vec<[[u32; 3]; 3]>)>;
    let mut parts: Vec<Part> = vec![vec![]];
    let mut cur: Option<String> = None;
    let mut total = 0usize;
    for l in s.lines() {
        let l = l.trim();
        let (k, r) = l.split_once(char::is_whitespace).unwrap_or((l, ""));
        let mut f = r.split_whitespace().map(|x| x.parse::<f32>().unwrap_or(0.));
        let mut n = || f.next().filter(|v| v.is_finite()).unwrap_or(0.);
        match k {
            "v" => pos.push(Vec3::new(n(), n(), n())),
            "vt" => { let (u, v) = (n(), n()); uv.push(Vec2::new(u, 1. - v)) }
            "vn" => nor.push(Vec3::new(n(), n(), n())),
            "o" | "g" => if parts.last().is_some_and(|p| !p.is_empty()) { parts.push(vec![]) },
            "usemtl" => cur = Some(r.trim().into()),
            "mtllib" => if let Some(d) = near(dir, r) { mt.mtl(dir, &String::from_utf8_lossy(&d)) },
            "f" => {
                let ix = |x: &str, len: usize| -> Option<u32> { let i: i64 = x.parse().ok()?; let i = if i < 0 { len as i64 + i } else { i - 1 }; (0..len as i64).contains(&i).then_some(i as u32) };
                let c: Option<Vec<[u32; 3]>> = r.split_whitespace().map(|w| {
                    let mut p = w.split('/');
                    let v = ix(p.next()?, pos.len())?;
                    let t = p.next().and_then(|x| ix(x, uv.len())).unwrap_or(u32::MAX);
                    Some([v, t, p.next().and_then(|x| ix(x, nor.len())).unwrap_or(u32::MAX)])
                }).collect();
                let Some(c) = c.filter(|c| c.len() >= 3) else { continue };
                total += c.len() - 2;
                if total > MAX_TRIS { return Err(DENSE.into()) }
                let Some(p) = parts.last_mut() else { continue };
                if p.last().is_none_or(|g| g.0 != cur) { p.push((cur.clone(), vec![])) }
                if let Some(g) = p.last_mut() { for i in 1..c.len() - 1 { g.1.push([c[0], c[i], c[i + 1]]) } }
            }
            _ => {}
        }
    }
    let mut smooth: HashMap<u32, Vec<Vec3>> = HashMap::new();
    for t in parts.iter().flatten().flat_map(|g| &g.1).filter(|t| t.iter().any(|c| c[2] == u32::MAX)) {
        let q = t.map(|c| pos[c[0] as usize]);
        // Panjang normal sebanding luas, jadi segitiga besar lebih berpengaruh.
        let n = (q[1] - q[0]).cross(q[2] - q[0]);
        for c in t { smooth.entry(c[0]).or_default().push(n) }
    }
    let Mats { mut m, by, .. } = mt;
    let plain = m.mats.len();
    m.mats.push(Mat { rough: 0.5, ..Default::default() });
    for p in &parts {
        if p.is_empty() { continue }
        let first = m.prims.len();
        for (n, f) in p { m.prims.push(prim(f, &pos, &uv, &nor, &smooth, n.as_ref().and_then(|n| by.get(n)).copied().unwrap_or(plain))) }
        m.nodes.push(node((first..m.prims.len()).collect()));
    }
    m.finish()
}
fn stl(d: &[u8]) -> Result<Model, String> {
    let mut t: Vec<[Vec3; 3]> = vec![];
    let n = d.get(80..84).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if n > 0 && d.len() >= 84 + n.saturating_mul(50) {
        if n > MAX_TRIS { return Err(DENSE.into()) }
        for c in d[84..84 + n * 50].chunks_exact(50) {
            let f = |i: usize| f32::from_le_bytes([c[i], c[i + 1], c[i + 2], c[i + 3]]);
            t.push([12, 24, 36].map(|i| Vec3::new(f(i), f(i + 4), f(i + 8))));
        }
    } else {
        let s = String::from_utf8_lossy(d);
        let v: Vec<Vec3> = s.lines().filter_map(|l| l.trim().strip_prefix("vertex")).map(|r| { let mut f = r.split_whitespace().map(|x| x.parse().unwrap_or(0.)); Vec3::new(f.next().unwrap_or(0.), f.next().unwrap_or(0.), f.next().unwrap_or(0.)) }).collect();
        if v.len() / 3 > MAX_TRIS { return Err(DENSE.into()) }
        t.extend(v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]));
    }
    // STL memakai z ke atas; titik yang berimpit disatukan supaya permukaan lengkung halus.
    let (mut pos, mut at): (Vec<Vec3>, HashMap<[u32; 3], u32>) = (vec![], HashMap::new());
    let f: Vec<[[u32; 3]; 3]> = t.iter().map(|q| q.map(|p| { let p = Vec3::new(p.x, p.z, -p.y); [*at.entry(p.to_array().map(f32::to_bits)).or_insert_with(|| { pos.push(p); pos.len() as u32 - 1 }), u32::MAX, u32::MAX] })).collect();
    let mut smooth: HashMap<u32, Vec<Vec3>> = HashMap::new();
    for t in &f { let q = t.map(|c| pos[c[0] as usize]); let n = (q[1] - q[0]).cross(q[2] - q[0]); for c in t { smooth.entry(c[0]).or_default().push(n) } }
    let mut m = Model { mats: vec![Mat { rough: 0.45, ..Default::default() }], ..Default::default() };
    m.prims.push(prim(&f, &pos, &[], &[], &smooth, 0));
    m.nodes.push(node(vec![0]));
    m.finish()
}
