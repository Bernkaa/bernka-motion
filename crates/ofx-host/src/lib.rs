//! Protokol antara aplikasi dan proses `bernka-ofx`.
//! Tiap pesan: panjang JSON (u32), panjang data (u64), JSON, lalu data piksel.
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};

/// Naik setiap kali protokol berubah; hasil pindai lama dibuang.
pub const VERSION: u32 = 1;
/// Batas satu gambar (sekitar 16K x 8K RGBA f32).
const MAX_BLOB: u64 = 2200 << 20;

/// Kotak piksel [x1, y1, x2, y2), sumbu y ke atas seperti di OpenFX.
pub type Rect = [i32; 4];
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Val {
    N(Vec<f64>),
    S(String),
    /// Kurva per dimensi: titik (x, y).
    C(Vec<Vec<[f64; 2]>>),
}
pub type Vals = BTreeMap<String, Val>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ParamDesc {
    pub name: String,
    pub label: String,
    /// Nama jenis OpenFX tanpa awalan `OfxParamType`.
    pub ty: String,
    /// Jenis angka tanpa awalan `OfxParamDoubleType`.
    pub sub: String,
    pub hint: String,
    pub parent: String,
    pub def: Vec<f64>,
    pub text: String,
    pub min: Vec<f64>,
    pub max: Vec<f64>,
    pub dmin: Vec<f64>,
    pub dmax: Vec<f64>,
    pub choices: Vec<String>,
    pub curves: Vec<Vec<[f64; 2]>>,
    pub range: [f64; 2],
    /// Nilai bawaan berupa pecahan ukuran proyek.
    pub normalised: bool,
    pub secret: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ClipDesc {
    pub name: String,
    pub label: String,
    pub optional: bool,
    pub mask: bool,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PluginDesc {
    pub id: String,
    pub label: String,
    pub group: String,
    pub note: String,
    pub version: [u32; 2],
    /// Konteks yang dipakai: Filter, General, Generator, atau Transition.
    pub context: String,
    /// Boleh mengambil frame lain dari clip sumbernya.
    pub temporal: bool,
    pub params: Vec<ParamDesc>,
    pub clips: Vec<ClipDesc>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Scan {
    pub plugins: Vec<PluginDesc>,
    /// Plugin yang tidak bisa dipakai beserta alasannya.
    pub skipped: Vec<(String, String)>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Job {
    pub plugin: String,
    /// Nomor efek di proyek; satu instance per efek.
    pub uid: u64,
    pub time: f64,
    pub scale: f64,
    pub size: [f64; 2],
    pub fps: f64,
    pub dur: f64,
    pub params: Vals,
    /// Parameter yang nilainya berubah menurut waktu.
    pub moving: Vec<String>,
    /// Clip yang tersambung beserta kotak pikselnya pada waktu ini.
    pub clips: Vec<(String, Rect)>,
}
/// Aplikasi ke proses plugin.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Ask {
    Render(Job),
    /// Pengguna mengubah atau menekan parameter; plugin boleh mengubah parameter lain.
    Changed(Job, String),
    /// Balasan atas `Reply::Image`; datanya RGBA f32 dari baris terbawah.
    Image(Option<Rect>),
    Params(Vals),
}
/// Proses plugin ke aplikasi.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Reply {
    Image { clip: String, time: f64 },
    Params { time: f64 },
    Done(Rect),
    /// Hasilnya sama dengan clip ini.
    Same { clip: String, time: f64 },
    Changed(Vals),
    Fail(String),
}
pub fn send(w: &mut impl Write, m: &impl Serialize, blob: &[u8]) -> io::Result<()> {
    let j = serde_json::to_vec(m)?;
    let mut h = Vec::with_capacity(12 + j.len());
    h.extend((j.len() as u32).to_le_bytes());
    h.extend((blob.len() as u64).to_le_bytes());
    h.extend(j);
    w.write_all(&h)?;
    w.write_all(blob)?;
    w.flush()
}
pub fn recv<T: DeserializeOwned>(r: &mut impl Read) -> io::Result<(T, Vec<f32>)> {
    let mut h = [0u8; 12];
    r.read_exact(&mut h)?;
    let (n, k) = (u32::from_le_bytes(h[..4].try_into().unwrap()) as usize, u64::from_le_bytes(h[4..].try_into().unwrap()));
    if n > 64 << 20 || k > MAX_BLOB || k % 4 != 0 {
        return Err(io::Error::other("pesan plugin rusak"));
    }
    let mut j = vec![0u8; n];
    r.read_exact(&mut j)?;
    let mut b = vec![0f32; k as usize / 4];
    r.read_exact(bytes_mut(&mut b))?;
    Ok((serde_json::from_slice(&j)?, b))
}
pub fn bytes(v: &[f32]) -> &[u8] {
    // SAFETY: f32 tidak punya padding dan u8 tidak punya syarat perataan.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), v.len() * 4) }
}
pub fn bytes_mut(v: &mut [f32]) -> &mut [u8] {
    // SAFETY: semua pola bit sah untuk f32.
    unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr().cast(), v.len() * 4) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn messages_survive_the_pipe() {
        let mut b = vec![];
        let v = Vals::from([("a".into(), Val::N(vec![1., 2.])), ("s".into(), Val::S("é".into())), ("c".into(), Val::C(vec![vec![[0., 1.]]]))]);
        send(&mut b, &Ask::Params(v.clone()), bytes(&[1., -2.5])).unwrap();
        let (m, px): (Ask, _) = recv(&mut &b[..]).unwrap();
        assert!(matches!(m, Ask::Params(q) if q == v));
        assert_eq!(px, [1., -2.5]);
        b[4..12].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(recv::<Ask>(&mut &b[..]).is_err());
    }
}
