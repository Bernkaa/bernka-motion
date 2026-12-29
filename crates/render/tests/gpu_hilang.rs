//! Perangkat GPU yang hilang di tengah kerja tidak boleh menghentikan aplikasi. Berkas tersendiri karena GPU-nya dipakai bersama satu proses.
use bm_core::registry::new_group;
use bm_core::*;
use bm_render::{gpu, ContentCache, NoMedia, Renderer};

#[test]
fn lost_device_falls_back_to_cpu() {
    gpu::force();
    let Some(g) = gpu::shared() else {
        eprintln!("DILEWATI: {}", gpu::status());
        return;
    };
    let z = [320., 180.];
    let mut p = Project::default();
    let mut c = Comp::new(320, 180, 25., 5.);
    let mut l = Layer::new("s", LayerKind::Solid, 5., z);
    l.root.child_mut("effects").unwrap().items = ["fx.four", "fx.fractal", "fx.glow"].map(|k| Node::Group(new_group(k, z))).to_vec();
    c.layers = vec![l];
    let id = p.add("c", ItemKind::Comp(c), None);
    let (a, b) = (ContentCache::default(), ContentCache::default());
    let want = Renderer::new(&p, &NoMedia, &a).frame_rgba8(id, 1., 1., false, true);
    let mut r = Renderer::new(&p, &NoMedia, &b);
    r.gpu = Some(g);
    r.frame_rgba8(id, 0., 1., false, true);
    assert!(gpu::shared().is_some(), "GPU harus hidup sebelum diputus");
    g.lose();
    assert!(r.frame_rgba8(id, 1., 1., false, true) == want, "frame harus dikerjakan CPU");
    assert!(gpu::shared().is_none(), "GPU tidak dipakai lagi");
    assert!(gpu::status().contains("bermasalah"), "{}", gpu::status());
    g.forget();
}
