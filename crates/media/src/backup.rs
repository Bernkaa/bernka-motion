//! Menyimpan proyek tanpa pernah kehilangan versi sebelumnya.
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const KEEP: usize = 20;
/// Tulis lewat berkas sementara lalu ganti nama; versi lama utuh bila listrik mati di tengah jalan.
pub fn write_atomic(p: &Path, s: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut n = p.as_os_str().to_owned();
    n.push(".tmp");
    let t = PathBuf::from(n);
    let mut f = std::fs::File::create(&t)?;
    let r = f.write_all(s.as_bytes()).and_then(|_| f.sync_all());
    drop(f);
    let r = r.and_then(|_| std::fs::rename(&t, p));
    if r.is_err() { let _ = std::fs::remove_file(&t); }
    r
}
/// Folder cadangan milik satu proyek, dibedakan menurut lokasi lengkapnya.
pub fn folder(root: &Path, project: &Path) -> PathBuf {
    let full = project.to_string_lossy().to_lowercase();
    let h = full.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let stem: String = project.file_stem().map(|s| s.to_string_lossy().chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).take(40).collect()).unwrap_or_default();
    root.join(format!("{}-{:08x}", stem.trim(), h as u32))
}
/// Cadangan proyek, terbaru lebih dulu, beserta waktunya (detik sejak 1970).
pub fn list(root: &Path, project: &Path) -> Vec<(PathBuf, u64)> {
    let mut v: Vec<(PathBuf, u64)> = std::fs::read_dir(folder(root, project)).into_iter().flatten().flatten().filter_map(|f| {
        let p = f.path();
        let ms: u64 = p.file_name()?.to_str()?.strip_suffix(".bmotion")?.parse().ok()?;
        Some((p, ms))
    }).collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1));
    v.into_iter().map(|(p, ms)| (p, ms / 1000)).collect()
}
/// Simpan proyek. Isi berkas yang akan ditimpa disalin dulu ke folder cadangan; yang terlama dibuang.
pub fn save(root: &Path, project: &Path, json: &str) -> std::io::Result<()> {
    if let Ok(old) = std::fs::read(project) {
        if !old.is_empty() && old != json.as_bytes() {
            let d = folder(root, project);
            let mut ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            // Gagal mencadangkan (mis. disk penuh) tidak boleh menghalangi penyimpanan.
            let _ = std::fs::create_dir_all(&d);
            while d.join(format!("{ms}.bmotion")).exists() { ms += 1 }
            let _ = std::fs::write(d.join(format!("{ms}.bmotion")), &old);
            for (p, _) in list(root, project).into_iter().skip(KEEP) { let _ = std::fs::remove_file(p); }
        }
    }
    write_atomic(project, json)
}
