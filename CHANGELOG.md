# Catatan perubahan

## 0.3.0 (29 Desember 2026)
Fokus: konten pendek yang selesai lebih cepat.

- Caption otomatis dari SRT, VTT, atau ASS dengan empat gaya, termasuk sorotan per kata
- Tandai beat musik, preset yang bergerak mengikuti beat, dan susun klip mengikuti beat
- Buat format lain: satu komposisi ditata ulang ke 9:16, 4:5, 1:1, dan 16:9
- Render banyak versi dari CSV, di aplikasi maupun `bernka-render --csv`
- Pustaka baru dengan 10 template dan pratinjau bergerak; preset menjadi 63
- 7 efek baru: Bokeh Blur, Apply LUT, Green Screen Pro, Light Rays, Long Shadow, Kaleidoscope, Tape Look
- Teks mengikuti lintasan dan kotak latar teks
- Perbaikan: titik efek pada teks dan shape sekarang berpusat di isinya

## 0.2.0 (28 Desember 2026)
- Windows 10 dan 11: tampilan memakai DirectX 12, dengan cadangan perangkat lunak lalu OpenGL
- Tajam di layar 125% sampai 200%, jalur panjang, dan nama berkas UTF-8
- Layar awal baru: pilih kanvas video lebar, TikTok, atau feed; proyek terakhir
- Panduan Langkah pertama, baris petunjuk, dan tombol + pada efek dan preset
- Hapus menampilkan tombol Urungkan; hasil render bisa langsung dibuka di foldernya
- Ukuran tampilan bisa diatur dan diingat; dukungan awal pembaca layar
- Proyek diselamatkan bila aplikasi berhenti mendadak
- Installer menolak Windows lama dan mengingatkan bila aplikasi masih terbuka

## 0.1.1 (28 Desember 2026)
- FFmpeg 9.0.2 (build gyan.dev) disertakan di installer Windows; tidak perlu dipasang terpisah
- Info media bisa dibaca tanpa `ffprobe`

## 0.1.0 (28 Desember 2026)
Rilis pertama.

- Komposisi, layer, keyframe, graph editor, parenting, track matte, 31 mode blend
- Shape dan teks vektor dengan animator, mask bezier
- Ruang 3D dengan kamera, cahaya, dan depth of field
- 78 efek, 6 kontrol ekspresi, 20 preset animasi
- Ekspresi bersintaks JavaScript
- Impor gambar, video, audio; ekspor MP4, MOV, WebM, GIF, PNG, WAV
- Render Queue dan alat baris perintah `bernka-render`
- Simpan otomatis dan pemulihan setelah crash
