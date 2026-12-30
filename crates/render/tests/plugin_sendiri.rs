//! Plugin buatan pengguna memberi gambar yang sama dengan efek aslinya, dan rumus berjalan di ukuran apa pun.
use bm_core::*;
use bm_render::{Buf, ContentCache, NoMedia, Renderer};
fn draw(z: [f64; 2], fx: Vec<Group>, t: f64) -> Buf {
    let mut p = Project::default();
    let mut c = Comp::new(z[0] as u32, z[1] as u32, 25., 5.);
    let mut l = Layer::new("s", LayerKind::Solid, 5., z);
    l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2(z);
    l.tr_mut("anchor").value = Value::V3([z[0] / 2., z[1] / 2., 0.]);
    l.root.child_mut("effects").unwrap().items = std::iter::once(new_group("fx.four", z)).chain(fx).map(Node::Group).collect();
    c.layers.push(l);
    let id = p.add("c", ItemKind::Comp(c), None);
    Renderer::new(&p, &NoMedia, &ContentCache::default()).frame(id, t, 1., true)
}
fn far(a: &Buf, b: &Buf) -> f32 { a.px.iter().flatten().zip(b.px.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0., f32::max) }
#[test]
fn a_plugin_draws_the_same_picture_as_its_effects() {
    let z = [320., 180.];
    let mut a = new_group("fx.formula", z);
    a.prop_mut("s1").unwrap().value = Value::Num(12.);
    let mut b = new_group("fx.vignette", z);
    let key = b.items.iter().find_map(|n| match n { Node::Prop(p) if matches!(p.value, Value::Num(v) if v > 5.) => Some(p.key.clone()), _ => None }).unwrap();
    // Pengaturan yang tidak ditampilkan tetap membawa keyframe-nya.
    let q = a.prop_mut("s3").unwrap();
    q.set_key(0., Value::Num(0.));
    q.set_key(2., Value::Num(100.));
    let show = vec![(a.prop("s1").unwrap().uid, "Lebar".to_string()), (b.prop(&key).unwrap().uid, "Gelap".to_string())];
    let e = plugin::make("uji-gambar", "Cincin", "", z, &[a.clone(), b.clone()], &show, 0.).unwrap();
    plugin::install([plugin::Pack { format: 1, name: "Uji".into(), author: String::new(), about: String::new(), effects: vec![e] }].iter());
    let g = new_group("fx.my:uji-gambar", z);
    for t in [0., 0.8, 3.] {
        assert!(far(&draw(z, vec![a.clone(), b.clone()], t), &draw(z, vec![g.clone()], t)) < 1e-6, "{t}");
    }
    assert!(far(&draw(z, vec![], 0.8), &draw(z, vec![g.clone()], 0.8)) > 0.1);
    // Kendali menggerakkan isinya, dan kekuatan nol berarti tidak ada efek.
    let mut h = g.clone();
    h.prop_mut("k1").unwrap().value = Value::Num(40.);
    a.prop_mut("s1").unwrap().value = Value::Num(40.);
    b.enabled = true;
    assert!(far(&draw(z, vec![a, b], 0.8), &draw(z, vec![h.clone()], 0.8)) < 1e-6);
    h.prop_mut("mix").unwrap().value = Value::Num(0.);
    assert!(far(&draw(z, vec![], 0.8), &draw(z, vec![h], 0.8)) < 1e-6);
    plugin::install(std::iter::empty());
    // Plugin yang hilang dilewati, bukan menghentikan render.
    assert!(far(&draw(z, vec![], 0.8), &draw(z, vec![g], 0.8)) < 1e-6);
}
#[test]
fn formulas_run_at_any_size() {
    for (n, code) in bm_render::formula::EXAMPLES {
        for z in [[320., 180.], [1., 1.], [65., 3.], [2., 130.]] {
            let mut g = new_group("fx.formula", z);
            g.prop_mut("code").unwrap().value = Value::Text(code.to_string());
            let b = draw(z, vec![g], 0.7);
            assert!(b.px.iter().flatten().all(|v| v.is_finite()), "{n}");
        }
    }
    let z = [1920., 1080.];
    let t = std::time::Instant::now();
    for i in 0..3 { draw(z, vec![new_group("fx.formula", z)], i as f64); }
    println!("rumus 1080p {} md", t.elapsed().as_millis() / 3);
}
