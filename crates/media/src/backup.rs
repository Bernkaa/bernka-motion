//! Menyimpan proyek tanpa pernah kehilangan versi sebelumnya.
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Banyaknya versi lama yang disimpan tiap proyek.
pub static KEEP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(20);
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
            for (p, _) in list(root, project).into_iter().skip(KEEP.load(std::sync::atomic::Ordering::Relaxed).max(1)) { let _ = std::fs::remove_file(p); }
        }
    }
    write_atomic(project, json)
}

// ---------- Salinan otomatis per jendela ----------
/// Salinan otomatis milik satu jendela aplikasi. Selama hidup, berkas kuncinya dipegang
/// sehingga jendela lain tahu salinan ini bukan sisa sesi yang terputus.
pub struct Session {
    pub file: PathBuf,
    lock: PathBuf,
    held: Option<std::fs::File>,
}
impl Session {
    pub fn start(root: &Path) -> Session {
        let d = root.join("otomatis");
        let _ = std::fs::create_dir_all(&d);
        let ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
        let mut n = 0;
        loop {
            let name = format!("{}-{ms}-{n}", std::process::id());
            let lock = d.join(format!("{name}.kunci"));
            let file = d.join(format!("{name}.bmotion"));
            match std::fs::File::options().write(true).create_new(true).open(&lock) {
                Ok(f) => { let _ = f.lock(); return Session { file, lock, held: Some(f) } }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && n < 100 => n += 1,
                Err(_) => return Session { file, lock, held: None },
            }
        }
    }
    pub fn write(&self, json: &str) -> std::io::Result<()> {
        if let Some(d) = self.file.parent() { std::fs::create_dir_all(d)? }
        write_atomic(&self.file, json)
    }
    /// Proyek sudah aman di tempat lain.
    pub fn clear(&self) {
        let _ = std::fs::remove_file(&self.file);
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.held = None;
        let _ = std::fs::remove_file(&self.lock);
    }
}
/// Salinan otomatis dari sesi yang tidak ditutup normal, terbaru lebih dulu.
pub fn orphans(root: &Path) -> Vec<PathBuf> {
    let mut v: Vec<(SystemTime, PathBuf)> = vec![];
    for f in std::fs::read_dir(root.join("otomatis")).into_iter().flatten().flatten() {
        let p = f.path();
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("");
        let lock = p.with_extension("kunci");
        let alive = std::fs::File::options().write(true).open(&lock).is_ok_and(|f| f.try_lock().is_err());
        if alive { continue }
        // Sisa kunci tanpa proyek dan tulisan setengah jadi tidak berguna lagi.
        if ext == "kunci" && !p.with_extension("bmotion").exists() || ext == "tmp" { let _ = std::fs::remove_file(&p); }
        if ext == "bmotion" { v.push((f.metadata().and_then(|m| m.modified()).unwrap_or(UNIX_EPOCH), p)) }
    }
    // Letak salinan otomatis sebelum versi 1.0.
    let old = root.join("autosave.bmotion");
    if let Ok(m) = std::fs::metadata(&old) { v.push((m.modified().unwrap_or(UNIX_EPOCH), old)) }
    v.sort_by_key(|x| std::cmp::Reverse(x.0));
    v.into_iter().map(|x| x.1).collect()
}
/// Singkirkan salinan otomatis yang ditolak pengguna; isinya masih disimpan sebagai cadangan.
pub fn retire(backups: &Path, orphan: &Path) {
    if let Ok(s) = std::fs::read_to_string(orphan) {
        let keep = backups.join("Tidak dipulihkan.bmotion");
        let _ = std::fs::create_dir_all(backups);
        // Lewat `save` supaya salinan yang ditolak sebelumnya ikut tersimpan bertingkat.
        if save(backups, &keep, &s).is_err() { return }
    }
    let _ = std::fs::remove_file(orphan);
    let _ = std::fs::remove_file(orphan.with_extension("kunci"));
}
