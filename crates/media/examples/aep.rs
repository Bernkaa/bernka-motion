//! Lihat hasil baca proyek After Effects: `cargo run -p bm-media --example aep -- proyek.aep [keluaran.bmotion]`.
use bm_core::*;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = bm_media::aep::import(std::path::Path::new(&a[1])).unwrap_or_else(|e| panic!("{e}"));
    for (id, n, k, _) in &s.items {
        match k {
            ItemKind::Comp(c) => {
                println!("{}COMP {n} {}x{} {} fps {:.2} dtk", if *id == s.root { "* " } else { "" }, c.w, c.h, c.fps, c.dur);
                for l in &c.layers { println!("    {:?} {} [{:.2}..{:.2}] start {:.2} x{:.0}% mata {} 3D {} efek {} mask {} pos {:?} key {}", l.kind, l.name, l.tin, l.tout, l.start, l.stretch, l.visible, l.three_d, l.effects().count(), l.masks().count(), l.tr("position").value, l.transform().items.iter().filter(|n| matches!(n, Node::Prop(p) if p.animated())).count()) }
            }
            k => println!("{n}: {}", if let ItemKind::Footage(f) = k { format!("{:?} {}", f.kind, f.path) } else { "folder".into() }),
        }
    }
    println!("Catatan: {:#?}", s.notes);
    if let Some(o) = a.get(2) {
        let p = Project { items: s.items.into_iter().map(|(id, name, kind, folder)| std::sync::Arc::new(Item { id, name, folder, kind, label: 0, note: String::new() })).collect(), ..Project::default() };
        std::fs::write(o, p.to_json()).unwrap();
    }
}
