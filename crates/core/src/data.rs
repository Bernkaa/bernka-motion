//! Hasil hitungan berat (seleksi, pelacakan) yang disimpan di dalam proyek.
use crate::model::next_id;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Seleksi Kuas: satu gambar hitam-putih termampat per frame sumber.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Roto {
    pub w: usize,
    pub h: usize,
    pub fps: f64,
    /// Frame yang disentuh pengguna.
    pub keys: Vec<i64>,
    pub frames: BTreeMap<i64, String>,
    /// Coretan per frame kunci: (menambah?, titik x, y, radius dalam piksel layer).
    #[serde(default)]
    pub strokes: BTreeMap<i64, Vec<(bool, Vec<[f32; 3]>)>>,
    /// Sapuan Refine Edge per frame kunci, bentuknya sama dengan `strokes`. Frame lain memakai sapuan terdekat yang digeser mengikuti objeknya.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub refine: BTreeMap<i64, Vec<(bool, Vec<[f32; 3]>)>>,
}
impl Roto {
    /// Seleksi untuk frame `k`, atau frame terdekat bila belum dihitung.
    pub fn at(&self, k: i64) -> Option<(i64, &str)> {
        let a = self.frames.range(..=k).next_back();
        a.or_else(|| self.frames.range(k..).next()).map(|(k, s)| (*k, s.as_str()))
    }
    /// Batas daerah yang bergantung pada frame kunci `k`.
    pub fn reach(&self, k: i64) -> (Option<i64>, Option<i64>) {
        (self.keys.iter().copied().filter(|x| *x < k).max(), self.keys.iter().copied().filter(|x| *x > k).min())
    }
}
/// Pelacak Bidang: homografi (baris demi baris) dari frame acuan ke tiap frame sumber.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub fps: f64,
    pub base: i64,
    pub first: i64,
    pub h: Vec<[f64; 9]>,
    pub score: Vec<f32>,
}
impl Plane {
    pub fn at(&self, k: i64) -> Option<[f64; 9]> {
        self.h.get(usize::try_from(k - self.first).ok()?).copied()
    }
    pub fn clamped(&self, k: i64) -> Option<[f64; 9]> {
        self.at(k.clamp(self.first, self.first + self.h.len() as i64 - 1))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CamPoint {
    /// Posisi dalam ruang komposisi.
    pub x: [f64; 3],
    /// Frame komposisi pertama dan terakhir saat titik terlihat.
    pub a: u32,
    pub b: u32,
    pub err: f32,
}
/// Pelacak Kamera: titik-titik 3D hasil hitungan.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cam {
    pub points: Vec<CamPoint>,
    pub rms: f64,
    pub tripod: bool,
    /// Layer kamera yang dibuat.
    pub layer: u64,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Data {
    #[default]
    Empty,
    Roto(Roto),
    Plane(Plane),
    Cam(Cam),
}
/// `Data` yang murah disalin; `stamp` berganti setiap kali isinya diganti (kunci cache).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Blob {
    #[serde(skip, default = "next_id")]
    pub stamp: u64,
    pub d: Arc<Data>,
}
impl Blob {
    pub fn new(d: Data) -> Blob {
        Blob { stamp: next_id(), d: Arc::new(d) }
    }
    pub fn roto(&self) -> Option<&Roto> {
        if let Data::Roto(r) = &*self.d { Some(r) } else { None }
    }
    pub fn plane(&self) -> Option<&Plane> {
        if let Data::Plane(r) = &*self.d { Some(r) } else { None }
    }
    pub fn cam(&self) -> Option<&Cam> {
        if let Data::Cam(r) = &*self.d { Some(r) } else { None }
    }
}
impl PartialEq for Blob {
    fn eq(&self, o: &Blob) -> bool {
        Arc::ptr_eq(&self.d, &o.d) || self.d == o.d
    }
}
