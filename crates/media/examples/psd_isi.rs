//! Susunan hasil impor PSD dalam bentuk teks: `psd_isi berkas.psd`.
fn main() {
    let s = bm_media::psd::import(std::path::Path::new(&std::env::args().nth(1).unwrap())).unwrap();
    for (id, n, k, _) in &s.items {
        if let bm_core::ItemKind::Comp(c) = k { println!("KOMPOSISI {id} {n}"); for l in &c.layers { println!("  {} {:?} {:?} tampak={} adj={} matte={:?} efek={:?}", l.id, l.name, l.kind, l.visible, l.adjustment, l.matte.map(|m| m.layer), l.effects().map(|e| e.kind.as_str()).collect::<Vec<_>>()) } } else { println!("{id} {n}") }
    }
}
