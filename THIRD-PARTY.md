# Komponen pihak ketiga

| Komponen | Dipakai untuk | Lisensi |
|---|---|---|
| U-2-Net (`u2netp`), Xuebin Qin dkk. | Mengenali objek utama pada Roto Brush dan Remove Background | Apache License 2.0, teksnya di `crates/vision/model/LICENSE-U2NET.txt` |
| IS-Net (DIS), Xuebin Qin dkk. | Model teliti untuk Remove Background dan Select Subject; diunduh bila diminta, tidak ikut di installer | Apache License 2.0 |
| tract | Menjalankan model itu di CPU | MIT atau Apache 2.0 |
| FFmpeg (build gyan.dev) | Membaca dan menulis video, dijalankan sebagai program terpisah | GPL, teksnya disertakan di folder `ffmpeg` |
| Font Poppins dan font lain di `assets/fonts` | Teks bawaan | SIL Open Font License |

| Tabel tampilan ACES (`crates/render/aces`) | Tampilan ACES 1.3 dan 2.0; dihitung dengan OpenColorIO lewat `tools/bakar-aces.py` | OpenColorIO: BSD 3-Clause. ACES: lisensi Academy of Motion Picture Arts and Sciences |

Kurva Brightness/Contrast cara baru, lebar blur bayangan, dan cara Spread pada Layer Styles mengikuti hasil pengukuran proyek psd-tools (lisensi MIT, hak cipta Kota Yamaguchi). Kodenya ditulis sendiri.

Pembaca OpenColorIO ditulis ulang dalam Rust; pustaka aslinya tidak disertakan. Pembaca `.aep` ditulis sendiri dari dokumentasi format yang terbuka, yaitu lottie-docs dan catatan EffectCraft; tidak ada kode Adobe di dalamnya.

Berkas model tidak diubah. Pustaka Rust lain tercatat di `Cargo.lock`.
