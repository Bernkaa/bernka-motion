//! Cache frame di disk. Kuncinya sidik jari isi komposisi, jadi frame tetap terpakai setelah
//! aplikasi dibuka ulang, setelah Undo, dan tidak pernah tampil bila isinya sudah berubah.
use bm_core::{Item, ItemKind, Project};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::SystemTime;

const MAGIC: &[u8; 4] = b"BMF1";

/// Dua hash 64 bit berbeda benih; tabrakan praktis mustahil.
#[derive(Clone, Copy)]
struct Fnv(u64, u64);
impl Default for Fnv {
    fn default() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325, 0x9ae1_6a3b_2f90_404f)
    }
}
impl Fnv {
    fn put(&mut self, b: &[u8]) {
        for c in b.chunks(8) {
            let mut w = [0u8; 8];
            w[..c.len()].copy_from_slice(c);
            let v = u64::from_le_bytes(w) ^ c.len() as u64;
            self.0 = (self.0 ^ v).wrapping_mul(0x0100_0000_01b3).rotate_left(29);
            self.1 = bm_core::noise::hash(self.1 ^ v);
        }
    }
    fn end(self) -> u128 {
        (bm_core::noise::hash(self.0) as u128) << 64 | self.1 as u128
    }
}
impl Write for Fnv {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.put(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[derive(Default)]
struct Index {
    /// kunci → (ukuran, terakhir dipakai)
    m: HashMap<u128, (u64, SystemTime)>,
    bytes: u64,
}
pub struct DiskCache {
    dir: PathBuf,
    limit: Mutex<u64>,
    ix: Mutex<Index>,
    items: Mutex<HashMap<usize, (Weak<Item>, u128)>>,
}
impl DiskCache {
    /// Buka (atau buat) cache di `dir`; `limit` 0 = mati.
    pub fn open(dir: &Path, limit: u64) -> DiskCache {
        let mut ix = Index::default();
        let _ = std::fs::create_dir_all(dir);
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = f.path();
            let Some(k) = p.file_stem().and_then(|s| s.to_str()).and_then(|s| u128::from_str_radix(s, 16).ok()).filter(|_| p.extension().is_some_and(|e| e == "bmf")) else { continue };
            if let Ok(m) = f.metadata() {
                ix.bytes += m.len();
                ix.m.insert(k, (m.len(), m.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
            }
        }
        let c = DiskCache { dir: dir.into(), limit: Mutex::new(limit), ix: Mutex::new(ix), items: Mutex::default() };
        c.trim();
        c
    }
    pub fn set_limit(&self, n: u64) {
        *self.limit.lock().unwrap() = n;
        self.trim();
    }
    pub fn on(&self) -> bool {
        *self.limit.lock().unwrap() > 0
    }
    pub fn bytes(&self) -> u64 {
        self.ix.lock().unwrap().bytes
    }
    pub fn clear(&self) {
        let mut g = self.ix.lock().unwrap();
        for k in g.m.keys() {
            let _ = std::fs::remove_file(self.path(*k));
        }
        *g = Index::default();
    }
    fn path(&self, k: u128) -> PathBuf {
        self.dir.join(format!("{k:032x}.bmf"))
    }
    /// Sidik jari komposisi beserta semua yang dipakainya; berkas media ikut lewat waktu ubah dan ukurannya.
    pub fn comp_key(&self, p: &Project, comp: u64) -> u128 {
        let mut h = Fnv::default();
        h.put(env!("CARGO_PKG_VERSION").as_bytes());
        h.put(&comp.to_le_bytes());
        h.put(format!("{:?}", p.color).as_bytes());
        for id in bm_render::dependencies(p, comp) {
            let Some(it) = p.items.iter().find(|i| i.id == id) else { continue };
            h.put(&self.item_key(it).to_le_bytes());
            // Plugin buatan pengguna bisa berubah tanpa proyeknya berubah.
            if let ItemKind::Comp(c) = &it.kind { for e in c.layers.iter().flat_map(|l| l.effects()).filter(|e| e.kind.starts_with(bm_core::plugin::PREFIX)) { h.put(bm_core::plugin::mark(&e.kind).as_bytes()) } }
            if let ItemKind::Footage(f) = &it.kind {
                if let Ok(m) = std::fs::metadata(&f.path) {
                    h.put(&m.len().to_le_bytes());
                    let t = m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
                    h.put(&t.to_le_bytes());
                }
            }
        }
        h.end()
    }
    fn item_key(&self, it: &Arc<Item>) -> u128 {
        let k = Arc::as_ptr(it) as usize;
        if let Some((w, h)) = self.items.lock().unwrap().get(&k) {
            if w.upgrade().is_some_and(|x| Arc::ptr_eq(&x, it)) {
                return *h;
            }
        }
        let mut h = Fnv::default();
        let _ = serde_json::to_writer(std::io::BufWriter::with_capacity(1 << 16, &mut h), &**it);
        let mut m = self.items.lock().unwrap();
        m.retain(|_, v| v.0.strong_count() > 0);
        m.insert(k, (Arc::downgrade(it), h.end()));
        h.end()
    }
    pub fn frame_key(comp: u128, frame: i64, res: u32) -> u128 {
        let mut h = Fnv::default();
        h.put(&comp.to_le_bytes());
        h.put(&frame.to_le_bytes());
        h.put(&res.to_le_bytes());
        h.end()
    }
    pub fn has(&self, k: u128) -> bool {
        self.ix.lock().unwrap().m.contains_key(&k)
    }
    /// RGBA8 beserta ukurannya. Berkas rusak dianggap tidak ada lalu dihapus.
    pub fn get(&self, k: u128) -> Option<(usize, usize, Vec<u8>)> {
        if !self.on() || !self.has(k) {
            return None;
        }
        let p = self.path(k);
        let r = std::fs::read(&p).ok().and_then(|d| {
            let n = |i: usize| Some(u32::from_le_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize);
            let (w, h) = (n(4)?, n(8)?);
            // Kepala berkas yang rusak tidak boleh meminta memori raksasa.
            if w > 32_768 || h > 32_768 || w * h > 1 << 28 {
                return None;
            }
            let v = (d.get(..4)? == MAGIC).then(|| lz4_flex::block::decompress(&d[12..], w.checked_mul(h)?.checked_mul(4)?).ok())??;
            (v.len() == w * h * 4).then_some((w, h, v))
        });
        let mut g = self.ix.lock().unwrap();
        if r.is_some() {
            let now = SystemTime::now();
            if let Some(e) = g.m.get_mut(&k) {
                e.1 = now;
            }
            if let Ok(f) = std::fs::File::options().append(true).open(&p) {
                let _ = f.set_modified(now);
            }
        } else if let Some(e) = g.m.remove(&k) {
            g.bytes -= e.0;
            let _ = std::fs::remove_file(&p);
        }
        r
    }
    pub fn put(&self, k: u128, w: usize, h: usize, px: &[u8]) {
        if !self.on() || self.has(k) {
            return;
        }
        let mut d = MAGIC.to_vec();
        d.extend((w as u32).to_le_bytes());
        d.extend((h as u32).to_le_bytes());
        d.extend(lz4_flex::block::compress(px));
        let (p, t) = (self.path(k), self.path(k).with_extension("tmp"));
        // Disk penuh atau folder hilang tidak boleh mengganggu pratinjau.
        if std::fs::write(&t, &d).and_then(|_| std::fs::rename(&t, &p)).is_err() {
            let _ = std::fs::remove_file(&t);
            return;
        }
        {
            let mut g = self.ix.lock().unwrap();
            g.bytes += d.len() as u64;
            g.m.insert(k, (d.len() as u64, SystemTime::now()));
        }
        self.trim();
    }
    fn trim(&self) {
        let lim = *self.limit.lock().unwrap();
        let mut g = self.ix.lock().unwrap();
        if lim == 0 || g.bytes <= lim {
            return;
        }
        let mut v: Vec<_> = g.m.iter().map(|(k, e)| (e.1, *k, e.0)).collect();
        v.sort_unstable();
        // Sisakan ruang 10% supaya pemangkasan tidak terjadi di setiap frame.
        for (_, k, n) in v {
            if g.bytes <= lim / 10 * 9 {
                break;
            }
            let _ = std::fs::remove_file(self.path(k));
            g.m.remove(&k);
            g.bytes -= n;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bm_core::*;
    fn tmp(n: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("bm-disk-{n}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }
    #[test]
    fn survives_reopen_and_rejects_damage() {
        let d = tmp("buka");
        let px: Vec<u8> = (0..64 * 32 * 4).map(|i| (i / 7) as u8).collect();
        DiskCache::open(&d, 1 << 30).put(5, 64, 32, &px);
        let c = DiskCache::open(&d, 1 << 30);
        assert_eq!(c.get(5), Some((64, 32, px)));
        assert_eq!(c.get(6), None);
        std::fs::write(c.path(5), b"BMF1rusak rusak rusak").unwrap();
        assert_eq!(c.get(5), None);
        assert!(!c.has(5) && c.bytes() == 0 || !c.path(5).exists());
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn oldest_frames_leave_first() {
        let d = tmp("batas");
        let c = DiskCache::open(&d, 60_000);
        for k in 0..20u128 {
            let px: Vec<u8> = (0..4096u64 * 4).map(|i| noise::hash(i ^ (k as u64) << 40) as u8).collect();
            c.put(k, 64, 64, &px);
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        assert!(c.bytes() <= 60_000);
        assert!(c.has(19) && !c.has(0));
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn key_follows_content_not_history() {
        let d = tmp("kunci");
        let c = DiskCache::open(&d, 1 << 20);
        let mut p = Project::default();
        let mut n = Comp::new(100, 100, 25., 1.);
        n.layers.push(Layer::new("a", LayerKind::Solid, 1., [100.; 2]));
        let inner = p.add("dalam", ItemKind::Comp(n), None);
        let mut o = Comp::new(100, 100, 25., 1.);
        o.layers.push(Layer::new("n", LayerKind::Item(inner), 1., [100.; 2]));
        let id = p.add("luar", ItemKind::Comp(o), None);
        p.add("lain", ItemKind::Folder, None);
        let k = c.comp_key(&p, id);
        assert_eq!(k, c.comp_key(&Project::from_json(&p.to_json()).unwrap(), id), "sama setelah simpan dan buka");
        let mut q = p.clone();
        q.comp_mut(inner).unwrap().layers[0].tr_mut("opacity").value = Value::Num(50.);
        assert_ne!(k, c.comp_key(&q, id), "isi komposisi bersarang ikut dihitung");
        q.comp_mut(inner).unwrap().layers[0].tr_mut("opacity").value = Value::Num(100.);
        assert_eq!(k, c.comp_key(&q, id), "kembali seperti semula");
        let _ = std::fs::remove_dir_all(&d);
    }
}
