//! Pembaruan otomatis: periksa rilis terbaru di GitHub, unduh di latar belakang, pasang saat aplikasi ditutup.
//!
//! Sumbernya `SHA256SUMS.txt` pada rilis terbaru. Berkas itu memuat versi sekaligus sidik jari installernya,
//! dan baru ada setelah installernya selesai diunggah.
use crate::dialogs::{primary, window};
use crate::state::*;
use crate::theme::*;
use bm_core::{Node, Value};
use eframe::egui::{self, RichText};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const HOME: &str = "https://github.com/Bernkaa/bernka-motion/releases";
const MAX: u64 = 600 << 20;
const AGAIN: Duration = Duration::from_secs(6 * 3600);
/// Setelah gagal memasang sebanyak ini, pengguna diarahkan memasang sendiri.
const TRIES: u32 = 3;

pub type Version = [u32; 3];
#[derive(Clone, Debug, PartialEq, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    /// Sudah versi terbaru.
    Current,
    Downloading(Version, u8),
    Ready(Version, PathBuf, String),
    /// Ada versi baru, tetapi harus dipasang sendiri.
    Manual(Version),
    Failed(String),
}
#[derive(Default)]
pub struct Updater {
    pub state: Arc<Mutex<State>>,
    last: Option<Instant>,
}
pub fn show(v: Version) -> String {
    format!("{}.{}.{}", v[0], v[1], v[2])
}
fn parse(s: &str) -> Option<Version> {
    let v: Vec<u32> = s.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?;
    v.try_into().ok()
}
pub fn mine() -> Version {
    parse(env!("CARGO_PKG_VERSION")).unwrap_or_default()
}
/// Alamat rilis. Untuk uji boleh diganti, tetapi hanya ke komputer ini sendiri.
fn home() -> String {
    std::env::var("BERNKA_UJI_RILIS").ok().filter(|s| s.starts_with("http://127.0.0.1:")).unwrap_or_else(|| HOME.into())
}
/// Versi terbaru dan SHA-256 installernya.
fn read_sums(s: &str) -> Option<(Version, String)> {
    s.lines().filter_map(|l| {
        let (h, n) = l.split_once(char::is_whitespace)?;
        let v = parse(n.trim().trim_start_matches('*').strip_prefix("BernkaMotion-")?.strip_suffix("-Setup.exe")?)?;
        (h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit())).then(|| (v, h.to_lowercase()))
    }).max()
}
fn hash(f: &Path) -> std::io::Result<String> {
    let (mut f, mut h, mut b) = (std::fs::File::open(f)?, Sha256::new(), vec![0u8; 1 << 20]);
    loop {
        let n = f.read(&mut b)?;
        if n == 0 { break }
        h.update(&b[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
fn agent() -> Result<ureq::Agent, String> {
    let b = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(15)).timeout_read(Duration::from_secs(45)).try_proxy_from_env(true)
        .https_only(home() == HOME).user_agent(concat!("BernkaMotion/", env!("CARGO_PKG_VERSION")));
    #[cfg(windows)]
    let b = b.tls_connector(Arc::new(native_tls::TlsConnector::new().map_err(|e| e.to_string())?));
    Ok(b.build())
}
/// Folder pemasangan bila aplikasi ini dipasang lewat installer dan boleh ditulis.
fn installed() -> Option<PathBuf> {
    let d = std::env::current_exe().ok()?.parent()?.to_path_buf();
    if !cfg!(windows) || !d.join("uninstall.exe").is_file() { return None }
    let t = d.join("uji-tulis.tmp~");
    std::fs::write(&t, b"").ok()?;
    let _ = std::fs::remove_file(&t);
    Some(d)
}
fn folder() -> PathBuf {
    cache_dir().with_file_name("Updates")
}
fn work(state: &Mutex<State>, auto: bool, tired: Option<Version>) -> Result<State, String> {
    let (a, base) = (agent()?, home());
    let get = |u: &str| a.get(u).call().map_err(|e| match e {
        ureq::Error::Status(404, _) => "rilis terbaru belum siap diunduh".to_string(),
        ureq::Error::Status(c, _) => format!("server menjawab {c}"),
        _ => "tidak bisa terhubung ke GitHub".to_string(),
    });
    let mut s = String::new();
    get(&format!("{base}/latest/download/SHA256SUMS.txt"))?.into_reader().take(64 << 10).read_to_string(&mut s).map_err(|e| e.to_string())?;
    let (v, want) = read_sums(&s).ok_or("daftar rilis tidak terbaca")?;
    let dir = folder();
    if v <= mine() {
        // Installer lama tidak dibutuhkan lagi.
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().starts_with("BernkaMotion-") { let _ = std::fs::remove_file(e.path()); }
        }
        return Ok(State::Current);
    }
    if !auto || installed().is_none() || tired == Some(v) { return Ok(State::Manual(v)) }
    let name = format!("BernkaMotion-{}-Setup.exe", show(v));
    let out = dir.join(&name);
    if hash(&out).is_ok_and(|h| h == want) { return Ok(State::Ready(v, out, want)) }
    let r = get(&format!("{base}/download/v{}/{name}", show(v)))?;
    let total = r.header("Content-Length").and_then(|l| l.parse::<u64>().ok()).unwrap_or(0);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let part = dir.join(format!("{name}.part"));
    let tick = |n: u64| { *state.lock().unwrap() = State::Downloading(v, (n * 100).checked_div(total).unwrap_or(0).min(100) as u8); true };
    save(r, &part, &out, &want, &tick).map(|_| State::Ready(v, out, want))
}
/// Tulis jawaban server ke `part`, cocokkan sidik jarinya, lalu beri nama akhirnya.
fn save(r: ureq::Response, part: &Path, out: &Path, want: &str, tick: &dyn Fn(u64) -> bool) -> Result<(), String> {
    let r = (|| -> Result<(), String> {
        let mut f = std::fs::File::create(part).map_err(|e| e.to_string())?;
        let (mut src, mut b, mut n) = (r.into_reader().take(MAX), vec![0u8; 256 << 10], 0u64);
        loop {
            let k = src.read(&mut b).map_err(|_| "unduhan terputus")?;
            if k == 0 { break }
            f.write_all(&b[..k]).map_err(|e| e.to_string())?;
            n += k as u64;
            if !tick(n) { return Err("Unduhan dibatalkan".into()) }
        }
        f.sync_all().map_err(|e| e.to_string())?;
        drop(f);
        if hash(part).map_err(|e| e.to_string())? != want { return Err("berkas unduhan tidak cocok dengan sidik jarinya dan sudah dihapus".into()) }
        std::fs::rename(part, out).map_err(|e| e.to_string())
    })();
    if r.is_err() { let _ = std::fs::remove_file(part); }
    r
}
/// Unduh model AI teliti ke komputer ini.
fn fetch_model(tick: bm_vision::Tick) -> Result<(), String> {
    use bm_vision::ai;
    let (out, url) = (ai::fine_path(), if home() == HOME { ai::FINE_URL.to_string() } else { format!("{}/isnet.onnx", home()) });
    let r = agent()?.get(&url).call().map_err(|e| match e { ureq::Error::Status(c, _) => format!("Server menjawab {c}. Coba lagi nanti."), _ => "Tidak bisa terhubung ke GitHub. Periksa internet Anda.".to_string() })?;
    std::fs::create_dir_all(out.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    save(r, &out.with_extension("part"), &out, ai::FINE_SHA256, &|n| tick((n >> 10) as usize, (ai::FINE_BYTES >> 10) as usize))
}
/// Yang dikerjakan setelah jendela tertutup: installer, sidik jarinya, dan apakah aplikasi dibuka lagi.
static PENDING: Mutex<Option<(PathBuf, String, bool)>> = Mutex::new(None);
/// Jalankan installer diam-diam. Dipanggil tepat sebelum proses berakhir; installer menunggu berkasnya bebas.
pub fn apply() {
    let Some((f, want, again)) = PENDING.lock().unwrap().take() else { return };
    let Some(dir) = installed() else { return };
    // Diperiksa sekali lagi karena berkasnya bisa sudah lama berada di disk.
    if hash(&f).ok().as_deref() != Some(&want) {
        let _ = std::fs::remove_file(&f);
        return;
    }
    let mut c = std::process::Command::new(&f);
    c.args(["/S", "/UPDATE"]);
    if again { c.arg("/RESTART"); }
    #[cfg(windows)]
    {
        // NSIS meminta /D di urutan terakhir dan tanpa tanda kutip.
        std::os::windows::process::CommandExt::raw_arg(&mut c, format!("/D={}", dir.display()));
    }
    #[cfg(not(windows))]
    c.arg(format!("/D={}", dir.display()));
    let r = c.current_dir(std::env::temp_dir()).spawn();
    crate::crash::log(&format!("memasang pembaruan {}: {}", f.display(), r.map_or_else(|e| e.to_string(), |_| "dimulai".into())));
}
/// `--perbarui`: periksa dan pasang tanpa membuka jendela. Mengembalikan kode keluar.
pub fn now() -> u8 {
    let r = work(&Mutex::default(), true, None);
    crate::crash::log(&format!("pembaruan lewat baris perintah: {r:?}"));
    match r {
        Ok(State::Ready(_, f, h)) => { *PENDING.lock().unwrap() = Some((f, h, false)); apply(); 0 }
        Ok(_) => 0,
        Err(_) => 1,
    }
}
fn reopen_file() -> PathBuf {
    config_dir().join("buka-lagi.txt")
}
/// Proyek yang terbuka sebelum aplikasi diperbarui.
pub fn reopen() -> Option<PathBuf> {
    let s = std::fs::read_to_string(reopen_file()).ok()?;
    let _ = std::fs::remove_file(reopen_file());
    Some(PathBuf::from(s)).filter(|p| p.is_file())
}
impl App {
    pub fn update_state(&self) -> State {
        self.updater.state.lock().unwrap().clone()
    }
    /// Effect > Download Detailed AI Model.
    pub fn get_model(&mut self) {
        if bm_vision::ai::fine_ready() { return self.say("Model AI teliti sudah terpasang. Pilih Detailed di kendali AI Model.") }
        self.work("Downloading AI Model", |_, _, t| fetch_model(t), |a, _| {
            // Efek yang sudah terpasang di layer terpilih langsung memakainya.
            let ids = a.sel.clone();
            a.edit_layers("AI Model", false, &ids, |l| if let Some(e) = l.root.child_mut("effects") { for n in &mut e.items { if let Node::Group(g) = n { if g.kind == "fx.aimatte" { if let Some(p) = g.prop_mut("model") { p.value = Value::Num(1.) } } } } });
            a.say("Model AI teliti terpasang. Select Subject dan Remove Background kini lebih rapi, tetapi lebih lama.");
        });
    }
    pub fn check_update(&mut self, ctx: &egui::Context) {
        let mut g = self.updater.state.lock().unwrap();
        if matches!(*g, State::Checking | State::Downloading(..)) { return }
        // Yang sudah siap tetap siap; tidak ditimpa keadaan memeriksa.
        if matches!(*g, State::Ready(..)) { return }
        *g = State::Checking;
        drop(g);
        self.updater.last = Some(Instant::now());
        let (s, ctx, auto) = (self.updater.state.clone(), ctx.clone(), self.prefs.auto_update);
        let tired = self.prefs.update_try.as_ref().filter(|t| t.1 >= TRIES).and_then(|t| parse(&t.0));
        std::thread::spawn(move || {
            let r = work(&s, auto, tired).unwrap_or_else(State::Failed);
            *s.lock().unwrap() = r;
            ctx.request_repaint();
        });
    }
    /// Pemeriksaan berkala; tidak pernah mengganggu bila komputer sedang luring.
    pub fn update_tick(&mut self, ctx: &egui::Context) {
        if self.test.is_some() { return }
        if self.prefs.auto_update && self.updater.last.is_none_or(|t| t.elapsed() > AGAIN) { self.check_update(ctx) }
        ctx.request_repaint_after(Duration::from_secs(600));
    }
    /// Kabar sekali setelah versi berganti.
    pub fn after_update(&mut self) {
        let v = env!("CARGO_PKG_VERSION");
        if self.prefs.version == v { return }
        if parse(&self.prefs.version).is_some_and(|o| o < mine()) { self.say(format!("Bernka Motion sudah diperbarui ke versi {v}. Perubahannya ada di Help > What's New.")) }
        self.prefs.version = v.into();
        self.prefs.update_try = None;
        self.prefs.save();
    }
    /// Siapkan pemasangan saat aplikasi ditutup.
    pub fn arm_update(&mut self, again: bool) {
        let State::Ready(v, f, h) = self.update_state() else { return };
        if !again && !self.prefs.auto_update { return }
        let v = show(v);
        let n = self.prefs.update_try.as_ref().filter(|t| t.0 == v).map_or(0, |t| t.1);
        self.prefs.update_try = Some((v, n + 1));
        self.prefs.save();
        if again { if let Some(p) = &self.path { let _ = write_atomic(&reopen_file(), &p.to_string_lossy()); } }
        *PENDING.lock().unwrap() = Some((f, h, again));
    }
    pub fn restart_update(&mut self, ctx: &egui::Context) {
        if self.jobs.iter().any(|j| matches!(*j.state.lock().unwrap(), JobState::Running)) { return self.err("Tunggu render selesai, lalu perbarui") }
        self.guard(After::Update, ctx)
    }
    /// Tombol kecil di ujung bilah menu; hanya muncul bila ada versi baru.
    pub fn update_badge(&mut self, ui: &mut egui::Ui) {
        match self.update_state() {
            State::Ready(v, ..) => if ui.add(primary(&format!("Restart to Update {}", show(v)))).on_hover_text("Versi baru sudah diunduh. Klik untuk memasangnya sekarang, atau biarkan: versi baru dipasang saat aplikasi ditutup.").clicked() { self.restart_update(&ui.ctx().clone()) },
            State::Manual(v) => if ui.button(RichText::new(format!("Versi {} tersedia", show(v))).color(EMBER)).clicked() { self.dialog = Some(Dialog::Update) },
            State::Downloading(v, p) => { ui.label(RichText::new(format!("Mengunduh versi {} ({p}%)", show(v))).small().color(MUTED)); ui.ctx().request_repaint_after(Duration::from_millis(400)); }
            _ => {}
        }
    }
    pub fn update_dialog(&mut self, ctx: &egui::Context) -> bool {
        let (s, mut go, mut again) = (self.update_state(), false, false);
        let mut auto = self.prefs.auto_update;
        let keep = window(ctx, "Software Update", 420., |ui| {
            ui.label(RichText::new(format!("Versi terpasang: {}", env!("CARGO_PKG_VERSION"))).color(MUTED));
            ui.add_space(6.);
            match &s {
                State::Idle | State::Checking => { ui.horizontal(|ui| { ui.spinner(); ui.label("Memeriksa versi terbaru...") }); }
                State::Current => { ui.label("Anda memakai versi terbaru."); }
                State::Downloading(v, p) => { ui.label(format!("Mengunduh versi {}", show(*v))); ui.add(egui::ProgressBar::new(*p as f32 / 100.).show_percentage()); }
                State::Ready(v, ..) => { ui.label(format!("Versi {} sudah diunduh dan akan dipasang saat aplikasi ditutup.", show(*v))); ui.add_space(6.); go = ui.add(primary("Restart Now")).clicked(); }
                State::Manual(v) => {
                    ui.label(format!("Versi {} tersedia.", show(*v)));
                    ui.add_space(6.);
                    if ui.add(primary("Open Download Page")).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(format!("{HOME}/tag/v{}", show(*v)))) }
                }
                State::Failed(e) => { ui.label(RichText::new(format!("Pemeriksaan gagal: {e}.")).color(ROSE)); ui.add_space(6.); again = ui.button("Try Again").clicked(); }
            }
            ui.add_space(8.);
            ui.checkbox(&mut auto, "Unduh dan pasang versi baru secara otomatis");
        });
        if matches!(s, State::Idle | State::Checking | State::Downloading(..)) { ctx.request_repaint_after(Duration::from_millis(200)) }
        if auto != self.prefs.auto_update {
            self.prefs.auto_update = auto;
            self.prefs.save();
            if auto { self.updater.last = None }
        }
        if again { self.check_update(ctx) }
        if go { self.restart_update(ctx); return false }
        keep
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn newest_installer_is_read_from_the_checksums() {
        let h = "ab".repeat(32);
        let s = format!("{h} *BernkaMotion-0.12.0-Setup.exe\r\n{h} *BernkaMotion-Setup.exe\r\n");
        assert_eq!(read_sums(&s), Some(([0, 12, 0], h.clone())));
        assert_eq!(read_sums(&format!("{h}  BernkaMotion-0.9.1-Setup.exe\n{h}  BernkaMotion-0.10.0-Setup.exe")).unwrap().0, [0, 10, 0]);
        // Nama aneh dan sidik jari pendek ditolak.
        for bad in [format!("{h} *BernkaMotion-../../x-Setup.exe"), "abc *BernkaMotion-1.0.0-Setup.exe".into(), "<html>".into(), String::new()] { assert_eq!(read_sums(&bad), None) }
    }
}
