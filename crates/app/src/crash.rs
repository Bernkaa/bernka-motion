//! Bila aplikasi berhenti mendadak: selamatkan proyek, catat penyebab, beri tahu pengguna.
use crate::state::{autosave_path, config_dir, write_atomic};
use bm_core::Project;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

static LAST: Mutex<Option<Arc<Project>>> = Mutex::new(None);
pub fn watch(p: &Arc<Project>) {
    if let Ok(mut g) = LAST.lock() {
        *g = Some(p.clone());
    }
}
pub fn log_path() -> PathBuf {
    config_dir().join("catatan.txt")
}
pub fn log(s: &str) {
    let _ = std::fs::create_dir_all(config_dir());
    let p = log_path();
    // Catatan dipangkas supaya tidak tumbuh tanpa batas.
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 512 << 10) {
        let _ = std::fs::remove_file(&p);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "[{t}] {} {s}", env!("CARGO_PKG_VERSION"));
    }
}
pub fn install(quiet: bool) {
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        old(i);
        log(&format!("panik di thread {:?}: {i}", std::thread::current().name()));
        // Thread render menangani kegagalannya sendiri; hanya thread utama yang fatal.
        if std::thread::current().name() != Some("main") {
            return;
        }
        let saved = LAST.try_lock().ok().and_then(|g| g.clone()).filter(|p| !p.items.is_empty()).is_some_and(|p| write_atomic(&autosave_path(), &p.to_json()).is_ok());
        if !quiet {
            tell(if saved { "Bernka Motion berhenti karena galat tak terduga. Proyek Anda sudah diselamatkan dan akan ditawarkan saat aplikasi dibuka lagi." } else { "Bernka Motion berhenti karena galat tak terduga." });
        }
    }));
}
pub fn tell(s: &str) {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Bernka Motion").set_description(format!("{s}\n\nCatatan teknis: {}", log_path().display())).show();
}
