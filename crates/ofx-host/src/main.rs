//! `bernka-ofx`: memuat satu berkas plugin OpenFX dan melayani aplikasi lewat stdin/stdout.
//! Proses ini terpisah supaya plugin yang rusak tidak ikut menutup aplikasi.
//!
//! `bernka-ofx scan <berkas>` mencetak daftar plugin; `bernka-ofx run <berkas>` melayani render.
#![allow(clippy::missing_safety_doc)]
mod effect;
mod host;
mod props;
use bm_ofx_host::{recv, send, Ask, Reply};
use std::fs::File;

/// Saluran ke aplikasi diambil lebih dulu, lalu stdout dialihkan ke stderr karena plugin suka mencetak ke sana.
fn channel() -> (File, File) {
    #[cfg(unix)]
    unsafe {
        use std::os::fd::FromRawFd;
        let (i, o) = (libc::dup(0), libc::dup(1));
        libc::dup2(2, 1);
        (File::from_raw_fd(i), File::from_raw_fd(o))
    }
    #[cfg(windows)]
    unsafe {
        use std::os::windows::io::FromRawHandle;
        extern "system" {
            fn GetStdHandle(n: u32) -> *mut std::ffi::c_void;
            fn SetStdHandle(n: u32, h: *mut std::ffi::c_void) -> i32;
            fn SetErrorMode(m: u32) -> u32;
        }
        // Tanpa ini Windows menampilkan kotak dialog saat plugin rusak dan prosesnya menggantung.
        SetErrorMode(0x8003);
        let (i, o) = (GetStdHandle(-10i32 as u32), GetStdHandle(-11i32 as u32));
        SetStdHandle(-11i32 as u32, GetStdHandle(-12i32 as u32));
        (File::from_raw_handle(i), File::from_raw_handle(o))
    }
}
fn main() {
    let a: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let (Some(mode), Some(file)) = (a.get(1).and_then(|m| m.to_str()), a.get(2)) else {
        eprintln!("Pemakaian: bernka-ofx scan|run <berkas .ofx>");
        std::process::exit(2);
    };
    let (mut i, mut o) = channel();
    let lib = host::load(std::path::Path::new(file));
    if mode == "scan" {
        let r = lib.map(|l| l.scan());
        let _ = send(&mut o, &r, &[]);
        // Plugin yang rusak kadang macet saat dibongkar; hasilnya sudah terkirim.
        std::process::exit(0);
    }
    let first: Result<(), String> = lib.as_ref().map(|_| ()).map_err(|e| e.clone());
    let _ = send(&mut o, &first, &[]);
    let Ok(mut lib) = lib else { std::process::exit(1) };
    loop {
        let Ok((ask, _)) = recv::<Ask>(&mut i) else { break };
        host::attach(i.try_clone().unwrap(), o.try_clone().unwrap());
        let (r, px) = match ask {
            Ask::Render(j) => lib.render(j),
            Ask::Changed(j, p) => (lib.changed(j, &p).map_or_else(Reply::Fail, Reply::Changed), vec![]),
            _ => (Reply::Fail("permintaan tidak dikenal".into()), vec![]),
        };
        if send(&mut o, &r, bm_ofx_host::bytes(&px)).is_err() { break }
    }
    std::process::exit(0);
}
