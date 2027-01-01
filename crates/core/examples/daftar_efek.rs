//! Cetak semua efek: kategori, jenis, nama. Dipakai untuk membandingkan dengan daftar After Effects.
fn main() { for e in bm_core::registry::effects() { println!("{}|{}|{}", e.cat, e.kind, e.label) } }
