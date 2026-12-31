# Komponen pihak ketiga

| Komponen | Dipakai untuk | Lisensi |
|---|---|---|
| U-2-Net (`u2netp`), Xuebin Qin dkk. | Mengenali objek utama pada Roto Brush dan Remove Background | Apache License 2.0, teksnya di `crates/vision/model/LICENSE-U2NET.txt` |
| tract | Menjalankan model itu di CPU | MIT atau Apache 2.0 |
| FFmpeg (build gyan.dev) | Membaca dan menulis video, dijalankan sebagai program terpisah | GPL, teksnya disertakan di folder `ffmpeg` |
| Font Poppins dan font lain di `assets/fonts` | Teks bawaan | SIL Open Font License |

Berkas model tidak diubah. Pustaka Rust lain tercatat di `Cargo.lock`.
