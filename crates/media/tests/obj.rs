//! Pembaca OBJ, MTL, dan STL.
use std::path::PathBuf;
fn dir(n: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bernka-obj-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
const CUBE: &str = "mtllib a.mtl\no Kotak\nv -1 -1 -1\nv 1 -1 -1\nv 1 1 -1\nv -1 1 -1\nv -1 -1 1\nv 1 -1 1\nv 1 1 1\nv -1 1 1\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nusemtl merah\nf 1/1 4/4 3/3 2/2\nf 5/1 6/2 7/3 8/4\nf 1 2 6 5\ng Tutup\nusemtl tekstur\nf 4 8 7 3\nf -8 -4 -1 -5\nf 2 3 7 6\n";
#[test]
fn obj_with_materials_and_parts() {
    let d = dir("a");
    std::fs::write(d.join("a.obj"), CUBE).unwrap();
    std::fs::write(d.join("a.mtl"), "newmtl merah\nKd 1 0 0\nNs 200\nPm 0.5\nnewmtl tekstur\nKd 0 0 0\nmap_Kd -s 1 1 1 C:\\jauh\\cat.png\nd 0.5\n").unwrap();
    image::RgbaImage::from_pixel(4, 4, image::Rgba([0, 255, 0, 255])).save(d.join("cat.png")).unwrap();
    let m = bm_media::model(&d.join("a.obj")).unwrap();
    assert_eq!(m.parts(), 2);
    let p = m.pose(0.);
    assert_eq!(p.tris.len(), 12);
    assert_eq!((p.tris.iter().filter(|t| t.part == 1).count(), p.tris.iter().filter(|t| t.part == 2).count()), (6, 6));
    assert!(m.mats[0].color.x > 0.99 && m.mats[0].metal == 0.5 && m.mats[0].rough < 0.4);
    // Kd hitam diganti putih supaya teksturnya terlihat; d membuatnya tembus.
    assert!(m.mats[1].tex[0].is_some() && m.mats[1].color.x == 1. && m.mats[1].alpha == 2);
    // Tanpa vn: sudut kubus 90 derajat tetap tajam dan menghadap keluar.
    let c = p.tris.iter().flat_map(|t| t.p).sum::<glam::Vec3>() / 36.;
    for t in &p.tris { let f = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalize(); for n in t.n { assert!(n.dot(f).abs() > 0.999) } let out = (t.p[0] + t.p[1] + t.p[2]) / 3. - c; assert!(t.n[0].dot(out) > 0.) }
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn broken_files_give_errors_not_panics() {
    let d = dir("b");
    for (n, s) in [("a.obj", "v 0 0 0\nf 1 2 3\nf\nf 1/ 1/ 1/\n"), ("b.obj", ""), ("c.stl", "solid x\nvertex 1 2\n"), ("d.stl", "")] {
        std::fs::write(d.join(n), s).unwrap();
        assert!(bm_media::model(&d.join(n)).is_err(), "{n}");
    }
    // Berkas bahan di luar folder tidak dibuka.
    std::fs::write(d.join("e.obj"), "mtllib ../../rahasia.mtl\nv 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n").unwrap();
    assert!(bm_media::model(&d.join("e.obj")).is_ok());
    std::fs::remove_dir_all(d).unwrap();
}
#[test]
fn stl_both_kinds() {
    let d = dir("c");
    let t = [[0f32, 0., 0.], [1., 0., 0.], [0., 0., 2.]];
    std::fs::write(d.join("a.stl"), format!("solid a\n{}endsolid", t.map(|v| format!("vertex {} {} {}\n", v[0], v[1], v[2])).concat())).unwrap();
    let mut b = vec![0u8; 80];
    b.extend(1u32.to_le_bytes());
    b.extend([0u8; 12]);
    for v in t.iter().flatten() { b.extend(v.to_le_bytes()) }
    b.extend([0u8; 2]);
    std::fs::write(d.join("b.stl"), b).unwrap();
    // Sumbu z STL menjadi tinggi.
    for n in ["a.stl", "b.stl"] { let m = bm_media::model(&d.join(n)).unwrap(); assert!((m.max.y - m.min.y - 2.).abs() < 1e-5, "{n}") }
    std::fs::remove_dir_all(d).unwrap();
}
