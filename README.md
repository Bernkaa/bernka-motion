# Bernka Motion

Aplikasi desktop motion graphics dan compositing, ditulis dengan Rust. Layer, keyframe, efek, mask, shape, teks, kamera 3D, ekspresi, seleksi objek dengan kuas, boneka, pelacakan bidang dan kamera 3D, bentuk dan teks 3D, template yang bisa dibagikan, plugin OpenFX, dan render ke video.

Produk independen dengan kode, nama, dan tampilan sendiri. Tidak berafiliasi dengan Adobe.

## Unduh

[![Unduh untuk Windows](https://img.shields.io/github/v/release/Bernkaa/bernka-motion?style=for-the-badge&label=Unduh%20untuk%20Windows&color=ff8a4c)](https://github.com/Bernkaa/bernka-motion/releases/latest)

**[BernkaMotion-Setup.exe](https://github.com/Bernkaa/bernka-motion/releases/latest/download/BernkaMotion-Setup.exe)** (versi terbaru, 57 MB, Windows 10/11 64-bit) · [Catatan perubahan](CHANGELOG.md)

![Tampilan Bernka Motion](docs/gambar/tampilan.png)

## Memasang

Unduh installer di atas, lalu jalankan. Tidak butuh hak admin.

Setelah terpasang, aplikasi memperbarui dirinya sendiri setiap ada rilis baru (mulai versi 0.13).

Installer belum ditandatangani secara digital, jadi Windows SmartScreen bisa menampilkan peringatan. Pilih **More info > Run anyway** untuk melanjutkan. Keaslian berkas bisa dicocokkan dengan `SHA256SUMS.txt` di halaman rilis.

FFmpeg 9.0.2 (build gyan.dev) sudah disertakan, jadi video dan ekspor MP4, MOV, WebM langsung bisa dipakai. Versi lain bisa dipilih di Edit > Preferences.

## Membangun dari sumber

    cargo run --release -p bm-app
    cargo test --workspace --release

Linux butuh `libasound2-dev`. Render tanpa GUI:

    bernka-render proyek.bmotion --comp Pembuka -o hasil.mp4

## Dokumen

| Berkas | Isi |
|---|---|
| [docs/01-PRD.md](docs/01-PRD.md) | Kebutuhan produk dan kriteria terima |
| [docs/02-ARSITEKTUR.md](docs/02-ARSITEKTUR.md) | Struktur kode, alur data, keputusan teknis |
| [docs/03-KESETARAAN-FITUR.md](docs/03-KESETARAAN-FITUR.md) | Fitur After Effects: ada, sebagian, belum |
| [docs/04-RENCANA-UJI.md](docs/04-RENCANA-UJI.md) | Lapisan uji dan daftar periksa manual |
| [docs/05-ROADMAP.md](docs/05-ROADMAP.md) | Rencana rilis |
| [docs/06-PANDUAN.md](docs/06-PANDUAN.md) | Panduan pemakaian dan ekspresi |
| [docs/07-UX.md](docs/07-UX.md) | Prinsip UX dan aksesibilitas |
| [docs/09-PAKET-PLUGIN.md](docs/09-PAKET-PLUGIN.md) | Paket plugin bawaan dan isinya |
| [docs/08-DUKUNGAN-WINDOWS.md](docs/08-DUKUNGAN-WINDOWS.md) | Windows 10 dan 11: penanganan dan uji |
| [docs/10-FORMAT-PROYEK.md](docs/10-FORMAT-PROYEK.md) | Format proyek dan janji kompatibilitas |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Alur kerja, cara menambah efek, cara merilis |

Lisensi MIT. FFmpeg di dalam installer adalah program terpisah berlisensi GPL v3, lihat `installer/ffmpeg`. Model U²-Net-p berlisensi Apache 2.0, lihat `THIRD-PARTY.md`. Font bawaan berlisensi SIL OFL, lihat `assets/fonts`.
