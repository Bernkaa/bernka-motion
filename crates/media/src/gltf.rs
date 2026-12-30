//! Pembaca glTF 2.0 dan GLB. Berkas dari luar diperiksa oleh crate `gltf` dan oleh batas di sini.
use bm_render::mesh::*;
use glam::{Mat4, Quat, Vec2, Vec3, Vec4};
use std::path::Path;

fn b64(s: &str) -> Option<Vec<u8>> {
    let mut o = Vec::with_capacity(s.len() * 3 / 4);
    let (mut a, mut n) = (0u32, 0);
    for c in s.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, b'=' => break, b'\r' | b'\n' => continue, _ => return None };
        a = a << 6 | v as u32;
        n += 6;
        if n >= 8 {
            n -= 8;
            o.push((a >> n) as u8);
        }
    }
    Some(o)
}
/// Data dari URI: tertanam (base64) atau berkas di folder yang sama.
fn uri(u: &str, dir: &Path) -> Result<Vec<u8>, String> {
    if let Some(r) = u.strip_prefix("data:") {
        return r.split_once("base64,").and_then(|x| b64(x.1)).ok_or("Data tertanam di glTF rusak".into());
    }
    // Hanya berkas di dalam folder model; alamat ke luar folder ditolak.
    let mut n = String::new();
    let mut it = u.split('%');
    n.push_str(it.next().unwrap_or(""));
    let mut raw = n.into_bytes();
    for p in it {
        let (Some(h), Some(r)) = (p.get(..2), p.get(2..)) else { return Err(format!("Nama berkas tidak sah: {u}")) };
        raw.push(u8::from_str_radix(h, 16).map_err(|_| format!("Nama berkas tidak sah: {u}"))?);
        raw.extend(r.bytes());
    }
    let n = String::from_utf8(raw).map_err(|_| format!("Nama berkas tidak sah: {u}"))?;
    let p = Path::new(&n);
    if p.components().any(|c| !matches!(c, std::path::Component::Normal(_) | std::path::Component::CurDir)) {
        return Err(format!("Berkas di luar folder model tidak dibuka: {n}"));
    }
    std::fs::read(dir.join(p)).map_err(|_| format!("Berkas pendamping tidak ditemukan: {n}"))
}

pub fn load(path: &Path) -> Result<Model, String> {
    let e = |e: ::gltf::Error| format!("Model tidak bisa dibaca: {e}");
    let d = std::fs::read(path).map_err(|e| e.to_string())?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let need = |x: &[&str]| -> Result<(), String> {
        // Kompresi geometri butuh dekoder khusus.
        x.iter().find(|x| matches!(**x, "KHR_draco_mesh_compression" | "EXT_meshopt_compression" | "KHR_mesh_quantization" | "KHR_texture_basisu")).map_or(Ok(()), |x| Err(format!("Model ini memakai {x} yang belum didukung. Ekspor ulang tanpa kompresi.")))
    };
    let g = ::gltf::Gltf::from_slice(&d).or_else(|x| match x { ::gltf::Error::Validation(_) => ::gltf::Gltf::from_slice_without_validation(&d), x => Err(x) }).map_err(e)?;
    need(&g.extensions_required().collect::<Vec<_>>())?;
    let mut bufs = vec![];
    for b in g.buffers() {
        let v = match b.source() {
            ::gltf::buffer::Source::Bin => g.blob.clone().ok_or("Data GLB hilang")?,
            ::gltf::buffer::Source::Uri(u) => uri(u, dir)?,
        };
        if v.len() < b.length() {
            return Err("Data geometri model terpotong".into());
        }
        bufs.push(v);
    }
    let mut m = Model::default();
    for i in g.images() {
        let raw = match i.source() {
            ::gltf::image::Source::View { view, .. } => bufs.get(view.buffer().index()).and_then(|b| b.get(view.offset()..view.offset() + view.length())).map(|s| s.to_vec()).ok_or("Tekstur model terpotong".to_string()),
            ::gltf::image::Source::Uri { uri: u, .. } => uri(u, dir),
        };
        let t = raw.and_then(|r| image::load_from_memory(&r).map_err(|e| e.to_string())).map(|i| {
            let i = i.into_rgba8();
            Texture::new(i.width() as usize, i.height() as usize, i.pixels().map(|p| p.0).collect())
        });
        // Tekstur yang hilang tidak menggagalkan seluruh model.
        m.texs.push(t.unwrap_or_else(|_| Texture::new(1, 1, vec![[255; 4]])).into());
    }
    for x in g.materials() {
        let p = x.pbr_metallic_roughness();
        let ti = |t: ::gltf::texture::Texture| t.source().index();
        m.mats.push(Mat {
            color: Vec4::from_array(p.base_color_factor()), metal: p.metallic_factor(), rough: p.roughness_factor(), emissive: Vec3::from_array(x.emissive_factor()),
            tex: [p.base_color_texture().map(|t| ti(t.texture())), p.metallic_roughness_texture().map(|t| ti(t.texture())), x.normal_texture().map(|t| ti(t.texture())), x.occlusion_texture().map(|t| ti(t.texture())), x.emissive_texture().map(|t| ti(t.texture()))],
            normal_scale: x.normal_texture().map_or(1., |t| t.scale()),
            alpha: match x.alpha_mode() { ::gltf::material::AlphaMode::Opaque => 0, ::gltf::material::AlphaMode::Mask => 1, ::gltf::material::AlphaMode::Blend => 2 },
            cutoff: x.alpha_cutoff().unwrap_or(0.5), two_sided: x.double_sided(), unlit: false, ..Default::default()
        });
    }
    let plain = m.mats.len();
    m.mats.push(Mat::default());
    let mut first = vec![];
    let mut total = 0usize;
    for x in g.meshes() {
        first.push(m.prims.len()..m.prims.len() + x.primitives().count());
        for p in x.primitives() {
            let mut q = Prim { verts: vec![], tris: vec![], mat: p.material().index().unwrap_or(plain) };
            let r = p.reader(|b| bufs.get(b.index()).map(|v| &v[..]));
            if let Some(ps) = r.read_positions() {
                q.verts = ps.map(|p| Vert { p: p.into(), n: Vec3::ZERO, uv: Vec2::ZERO, joints: [0; 4], weights: [0.; 4] }).collect();
                let ix: Vec<u32> = r.read_indices().map_or_else(|| (0..q.verts.len() as u32).collect(), |i| i.into_u32().collect());
                use ::gltf::mesh::Mode as M;
                q.tris = match p.mode() {
                    M::Triangles => ix.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect(),
                    M::TriangleStrip => ix.windows(3).enumerate().map(|(i, c)| if i % 2 == 0 { [c[0], c[1], c[2]] } else { [c[1], c[0], c[2]] }).collect(),
                    M::TriangleFan => ix.windows(2).skip(1).map(|c| [ix[0], c[0], c[1]]).collect(),
                    _ => vec![],
                };
                let n = q.verts.len() as u32;
                q.tris.retain(|t| t.iter().all(|i| *i < n));
                match r.read_normals() {
                    Some(v) => q.verts.iter_mut().zip(v).for_each(|(a, b)| a.n = b.into()),
                    None => {
                        // Tanpa normal berarti permukaan bersegi: tiap segitiga memakai normalnya sendiri.
                        let src = std::mem::take(&mut q.verts);
                        let uv: Vec<Vec2> = r.read_tex_coords(0).map_or(vec![], |t| t.into_f32().map(Vec2::from).collect());
                        let ts = std::mem::take(&mut q.tris);
                        for t in ts {
                            let c = t.map(|i| src[i as usize].p);
                            let n = (c[1] - c[0]).cross(c[2] - c[0]).normalize_or_zero();
                            let b = q.verts.len() as u32;
                            for i in t { q.verts.push(Vert { n, uv: uv.get(i as usize).copied().unwrap_or_default(), ..src[i as usize] }) }
                            q.tris.push([b, b + 1, b + 2]);
                        }
                    }
                }
                if r.read_normals().is_some() {
                    if let Some(v) = r.read_tex_coords(0) { q.verts.iter_mut().zip(v.into_f32()).for_each(|(a, b)| a.uv = b.into()) }
                    if let (Some(j), Some(w)) = (r.read_joints(0), r.read_weights(0)) {
                        for ((a, j), w) in q.verts.iter_mut().zip(j.into_u16()).zip(w.into_f32()) { (a.joints, a.weights) = (j, w) }
                    }
                }
            }
            total += q.tris.len();
            if total > 8_000_000 {
                return Err("Model terlalu rapat (lebih dari 8 juta segitiga)".into());
            }
            m.prims.push(q);
        }
    }
    let n = g.nodes().len();
    let mut parent = vec![None; n];
    for x in g.nodes() { for c in x.children() { if c.index() < n { parent[c.index()] = Some(x.index()) } } }
    // Hanya simpul yang termasuk adegan utama yang digambar.
    let mut used = vec![false; n];
    if let Some(s) = g.default_scene().or_else(|| g.scenes().next()) {
        let mut st: Vec<_> = s.nodes().collect();
        while let Some(x) = st.pop() {
            if std::mem::replace(&mut used[x.index()], true) { continue }
            st.extend(x.children());
        }
    }
    for x in g.nodes() {
        let (t, r, s) = x.transform().decomposed();
        m.nodes.push(NodeT { parent: parent[x.index()], t: t.into(), r: Quat::from_array(r).normalize(), s: s.into(), prims: x.mesh().filter(|_| used[x.index()]).and_then(|k| first.get(k.index()).cloned()).map_or(vec![], |r| r.collect()), skin: x.skin().map(|s| s.index()) });
    }
    for s in g.skins() {
        let joints: Vec<usize> = s.joints().map(|j| j.index()).collect();
        let mut inv: Vec<Mat4> = s.reader(|b| bufs.get(b.index()).map(|v| &v[..])).read_inverse_bind_matrices().map_or(vec![], |v| v.map(|m| Mat4::from_cols_array_2d(&m)).collect());
        inv.resize(joints.len(), Mat4::IDENTITY);
        m.skins.push(Skin { joints, inv });
    }
    // Animasi pertama, seperti yang diputar kebanyakan penampil.
    if let Some(a) = g.animations().next() {
        for c in a.channels() {
            let r = c.reader(|b| bufs.get(b.index()).map(|v| &v[..]));
            let (Some(ti), Some(o)) = (r.read_inputs(), r.read_outputs()) else { continue };
            let times: Vec<f32> = ti.collect();
            use ::gltf::animation::{util::ReadOutputs as O, Interpolation as I};
            let cubic = c.sampler().interpolation() == I::CubicSpline;
            // Cubic spline menyimpan tiga nilai per keyframe; yang tengah adalah nilainya.
            let pick = |v: Vec<[f32; 3]>| -> Vec<Vec3> { if cubic { v.chunks_exact(3).map(|c| c[1].into()).collect() } else { v.into_iter().map(Vec3::from).collect() } };
            let v = match o {
                O::Translations(v) => Track::T(pick(v.collect())),
                O::Scales(v) => Track::S(pick(v.collect())),
                O::Rotations(v) => {
                    let v: Vec<Quat> = v.into_f32().map(Quat::from_array).collect();
                    Track::R(if cubic { v.chunks_exact(3).map(|c| c[1]).collect() } else { v })
                }
                O::MorphTargetWeights(_) => continue,
            };
            m.chans.push(Channel { node: c.target().node().index(), times, v, step: c.sampler().interpolation() == I::Step });
        }
    }
    m.finish()
}
