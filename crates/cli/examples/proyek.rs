use bm_core::*;
fn main() {
    let s = [1920., 1080.];
    let mut p = Project::default();
    let f = bm_media::probe(std::path::Path::new("/usr/local/lib/python3.13/dist-packages/skimage/data/astronaut.png")).unwrap();
    let i = p.add("astronaut.png", ItemKind::Footage(f), None);
    let mut foto = Comp::new(1920, 1080, 30., 6.);
    let mut m = Layer::new("Foto", LayerKind::Item(i), 6., [512., 512.]);
    m.tr_mut("anchor").value = Value::V3([256., 256., 0.]);
    m.tr_mut("scale").value = Value::V3([375., 375., 100.]);
    m.tr_mut("position").value = Value::V3([960., 860., 0.]);
    foto.layers.push(m);
    let fi = p.add("Foto", ItemKind::Comp(foto), None);
    for (n, k, v) in [("1 Look", "fx.stack", ""), ("2 Flare", "fx.flares", "style=1"), ("3 Partikel", "fx.emitter", ""), ("4 Twitch", "fx.twitch", ""), ("5 Sketch", "fx.sketch", "")] {
        let mut c = Comp::new(1920, 1080, 30., 6.);
        let mut l = Layer::new("Foto", LayerKind::Item(fi), 6., s);
        l.tr_mut("anchor").value = Value::V3([960., 540., 0.]);
        l.root.child_mut("effects").unwrap().items.push(Node::Group(gallery::parse(k, v, s).unwrap()));
        c.layers.push(l);
        p.add(n, ItemKind::Comp(c), None);
    }
    let mut c = Comp::new(1920, 1080, 30., 6.); c.bg = [0.1, 0.11, 0.14];
    let mut t = Layer::new("GERAK", LayerKind::Text, 6., s);
    if let Some(q) = t.root.child_mut("text").and_then(|g| g.prop_mut("text")) { q.value = Value::Text("GERAK".into()) }
    let mut l = Layer::new("Adegan", LayerKind::Mesh, 6., s); l.three_d = true;
    l.tr_mut("position").value = Value::V3([960., 540., 0.]);
    c.layers = vec![l, t];
    p.add("6 Adegan 3D", ItemKind::Comp(c), None);
    std::fs::write("/tmp/k15/v16.bmotion", p.to_json()).unwrap();
}
