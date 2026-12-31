//! Visi komputer Bernka Motion: pelacak fitur, pelacak bidang, pelacak kamera 3D, dan seleksi objek.
//! Crate ini hanya mengenal piksel dan angka; tidak tahu soal proyek, layer, atau berkas.
pub mod ai;
pub mod camera;
pub mod dense;
pub mod flow;
pub mod img;
pub mod la;
pub mod mincut;
pub mod planar;
pub mod roto;

pub use img::{Gray, Pyr, Rgb};

/// Laporan kemajuan; kembalikan `false` untuk berhenti.
pub type Tick<'a> = &'a (dyn Fn(usize, usize) -> bool + Sync);
