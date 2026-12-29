//! Alokator yang menyimpan blok besar untuk dipakai ulang.
//! Satu frame 1080p membuat dan membuang puluhan buffer 33 MB; meminta ulang ke sistem operasi
//! setiap kali memakan waktu lebih lama daripada mengisinya.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;

const BIG: usize = 1 << 20;
const SLOTS: usize = 48;
/// Batas memori menganggur.
const KEEP: usize = 512 << 20;

struct Free {
    s: [(usize, usize); SLOTS],
    n: usize,
    bytes: usize,
}
pub struct Pool(Mutex<Free>);
impl Pool {
    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Pool(Mutex::new(Free { s: [(0, 0); SLOTS], n: 0, bytes: 0 }))
    }
    fn big(l: &Layout) -> Option<Layout> {
        if l.size() < BIG || l.align() > 64 {
            return None;
        }
        // Ukuran dibulatkan supaya buffer yang hampir sama besar bisa saling menggantikan.
        Layout::from_size_align(l.size().checked_add(BIG - 1)? & !(BIG - 1), 64).ok()
    }
    fn take(&self, size: usize) -> Option<*mut u8> {
        let mut f = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let i = (0..f.n).rev().find(|i| f.s[*i].0 == size)?;
        let p = f.s[i].1;
        f.n -= 1;
        f.s[i] = f.s[f.n];
        f.bytes -= size;
        Some(p as *mut u8)
    }
}
// SAFETY: blok besar selalu dialokasikan dan dibebaskan dengan layout yang dihitung sama oleh `big`.
unsafe impl GlobalAlloc for Pool {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        match Self::big(&l) {
            Some(b) => self.take(b.size()).unwrap_or_else(|| System.alloc(b)),
            None => System.alloc(l),
        }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        match Self::big(&l) {
            Some(b) => match self.take(b.size()) {
                Some(p) => {
                    std::ptr::write_bytes(p, 0, l.size());
                    p
                }
                None => System.alloc_zeroed(b),
            },
            None => System.alloc_zeroed(l),
        }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let Some(b) = Self::big(&l) else { return System.dealloc(p, l) };
        {
            let mut f = self.0.lock().unwrap_or_else(|e| e.into_inner());
            if f.n < SLOTS && f.bytes + b.size() <= KEEP {
                let n = f.n;
                f.s[n] = (b.size(), p as usize);
                f.n += 1;
                f.bytes += b.size();
                return;
            }
        }
        System.dealloc(p, b);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        let Ok(nl) = Layout::from_size_align(n, l.align()) else { return std::ptr::null_mut() };
        match (Self::big(&l), Self::big(&nl)) {
            (None, None) => System.realloc(p, l, n),
            (Some(a), Some(b)) if a.size() == b.size() => p,
            _ => {
                let q = self.alloc(nl);
                if !q.is_null() {
                    std::ptr::copy_nonoverlapping(p, q, l.size().min(n));
                    self.dealloc(p, l);
                }
                q
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reused_block_is_zeroed_and_grows_safely() {
        let a = Pool::new();
        unsafe {
            let l = Layout::from_size_align(3 * BIG + 5, 16).unwrap();
            let p = a.alloc(l);
            std::ptr::write_bytes(p, 7, l.size());
            a.dealloc(p, l);
            let q = a.alloc_zeroed(l);
            assert_eq!(p, q, "blok dipakai ulang");
            assert!((0..l.size()).all(|i| *q.add(i) == 0));
            *q.add(9) = 42;
            let q = a.realloc(q, l, 9 * BIG);
            assert_eq!(*q.add(9), 42);
            let l = Layout::from_size_align(9 * BIG, 16).unwrap();
            let q = a.realloc(q, l, 100);
            assert_eq!(*q.add(9), 42);
            a.dealloc(q, Layout::from_size_align(100, 16).unwrap());
        }
    }
}
