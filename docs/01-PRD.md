# PRD Bernka Motion 0.1

## Masalah
Pembuat konten butuh alat motion graphics berbasis layer dan keyframe yang ringan, tanpa langganan, dan bisa diotomatisasi lewat baris perintah.

## Pengguna
1. **Kreator video pendek**: judul, transisi, visual musik, format vertikal.
2. **Motion designer**: shape, teks, ekspresi, kamera 3D.
3. **Operator otomatisasi**: merender banyak proyek dari skrip.

## Kebutuhan fungsional

| ID | Kebutuhan | Kriteria terima |
|---|---|---|
| F1 | Proyek, komposisi, komposisi bersarang | Simpan lalu buka menghasilkan proyek identik |
| F2 | Keyframe linear, bezier, hold, dan graph editor | Kurva monoton untuk easing standar, nilai tepat di keyframe |
| F3 | Mask, track matte, 31 mode blend | Semua mode menghasilkan nilai 0 sampai 1 |
| F4 | Shape dan teks vektor dengan animator | Tetap tajam saat diperbesar |
| F5 | Ruang 3D: kamera, cahaya, depth of field | Kamera bawaan menampilkan layer 3D sama dengan 2D |
| F6 | Efek yang bisa ditumpuk dan dianimasikan | Tiap efek lolos uji isi biasa, transparan, dan 1x1 piksel |
| F7 | Ekspresi bersintaks JavaScript | Galat dilaporkan, tidak pernah menghentikan aplikasi |
| F8 | Impor gambar, video, audio, urutan gambar | Pencarian video akurat per frame |
| F9 | Render Queue dan CLI | Pratinjau dan ekspor memakai renderer yang sama |
| F10 | Undo, simpan otomatis, pemulihan | Berkas lama tidak rusak bila penyimpanan terputus |

## Kebutuhan nonfungsional
- **Determinisme**: masukan yang sama menghasilkan piksel yang sama, termasuk partikel dan wiggle.
- **Ketahanan**: kegagalan satu frame tidak menutup aplikasi.
- **Privasi**: tidak ada telemetri dan tidak ada koneksi jaringan.
- **Pemasangan**: per pengguna, tanpa hak admin.

## Di luar lingkup 0.1
Membuka berkas `.aep`, plugin pihak ketiga After Effects, rotoscoping berbasis AI, kolaborasi.
