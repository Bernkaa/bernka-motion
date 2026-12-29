//! Pustaka milik pengguna: preset yang disimpan sendiri dan yang diterima dari orang lain.
use crate::state::*;
use bm_core::preset::{Parts, Preset, EXT};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Library {
    pub presets: Vec<(PathBuf, String)>,
}
pub fn preset_dir() -> PathBuf {
    config_dir().join("Presets")
}
/// Nama berkas aman di Windows; tidak pernah menimpa berkas yang ada.
pub fn free_name(dir: &Path, name: &str, ext: &str) -> PathBuf {
    let s: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c }).take(80).collect();
    let s = s.trim().trim_end_matches('.');
    let s = if s.is_empty() { "Tanpa Nama" } else { s };
    (1..).map(|i| dir.join(if i == 1 { format!("{s}.{ext}") } else { format!("{s} {i}.{ext}") })).find(|p| !p.exists()).unwrap_or_default()
}
pub fn load_preset(p: &Path) -> Result<Preset, String> {
    let m = std::fs::metadata(p).map_err(|e| e.to_string())?;
    if m.len() > 32 << 20 { return Err("Berkas preset terlalu besar".into()) }
    Preset::from_json(&std::fs::read_to_string(p).map_err(|e| e.to_string())?)
}
impl Library {
    pub fn load() -> Library {
        let mut l = Library::default();
        l.refresh();
        l
    }
    pub fn refresh(&mut self) {
        let list = |d: PathBuf, ext: &str| -> Vec<PathBuf> { std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))).collect() };
        self.presets = list(preset_dir(), EXT).into_iter().map(|p| { let n = p.file_stem().map_or(String::new(), |s| s.to_string_lossy().into()); (p, n) }).collect();
        self.presets.sort_by_key(|p| p.1.to_lowercase());
    }
}
pub const EXTS: &[&str] = &[EXT];
pub fn is_library(p: &Path) -> bool {
    p.extension().is_some_and(|e| EXTS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}
impl App {
    pub fn save_preset(&mut self, name: &str, what: Parts) {
        let (t, ids) = (self.time, self.sel.clone());
        let p = self.proj.clone();
        let Some((c, l)) = self.comp.and_then(|i| p.comp(i)).and_then(|c| ids.first().and_then(|i| c.layer(*i)).map(|l| (c, l))) else { return self.err("Pilih satu layer dulu") };
        let q = Preset::capture(l, name, t, p.layer_size(c, l), what);
        let d = preset_dir();
        let f = free_name(&d, name, EXT);
        match std::fs::create_dir_all(&d).and_then(|_| write_atomic(&f, &q.to_json())) {
            Ok(()) => { self.lib.refresh(); self.say(format!("Preset {name} tersimpan di My Presets")) }
            Err(e) => self.err(format!("Preset gagal disimpan: {e}")),
        }
    }
    pub fn use_preset(&mut self, f: &Path) {
        let q = match load_preset(f) { Ok(q) => q, Err(e) => return self.err(e) };
        let (ids, t, p) = (self.sel.clone(), self.time, self.proj.clone());
        let Some(c) = self.comp.and_then(|i| p.comp(i)) else { return };
        if ids.is_empty() { return self.err("Pilih layer dulu") }
        let mut ok = false;
        self.edit_layers(&format!("Apply Preset {}", q.name), false, &ids, |l| { let s = c.layer(l.id).map_or([1920., 1080.], |x| p.layer_size(c, x)); ok |= q.apply(l, t, s) });
        if ok { self.say(format!("{} diterapkan", q.name)) } else { self.err("Preset ini tidak cocok untuk layer terpilih") }
    }
    /// Pasang berkas pustaka yang diseret atau diimpor.
    pub fn install(&mut self, f: &Path) {
        let r = load_preset(f).and_then(|q| {
            let d = preset_dir();
            std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
            // Berkas yang sudah berada di pustaka tidak digandakan.
            if f.parent() != Some(&d) { std::fs::copy(f, free_name(&d, &q.name, EXT)).map_err(|e| e.to_string())?; }
            Ok(q.name)
        });
        match r {
            Ok(n) => { self.lib.refresh(); self.right = RightTab::Library; self.say(format!("Preset {n} masuk ke My Presets")) }
            Err(e) => self.err(e),
        }
    }
    pub fn forget(&mut self, f: &Path) {
        if let Err(e) = std::fs::remove_file(f) { return self.err(format!("Tidak bisa dihapus: {e}")) }
        self.lib.refresh();
        self.say("Dihapus dari pustaka");
    }
}
