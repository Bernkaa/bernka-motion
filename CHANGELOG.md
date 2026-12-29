# Catatan perubahan

## 0.5.0 (29 Desember 2026)
- **Green Screen Pro ditulis ulang** untuk rambut, bulu, tepi buram, dan kain tembus pandang
  - Warna layar dihitung per wilayah, jadi pencahayaan tidak rata tidak perlu dikoreksi dulu
  - Warna rambut yang tercampur layar dipulihkan, bukan sekadar dikurangi hijaunya
  - Helai halus pada video 4:2:0 diambil dari terang-gelap gambar
  - Hijau atau biru dikenali otomatis; tampilan baru Status dan Clean Plate
  - Setelan baru: Hair Detail, Noise Cleanup, Fill Interior, Despill Bias
- Warna video dibaca lebih halus (mengurangi tepi bergerigi pada objek berwarna)
- Pencarian efek mengenali sebutan lain, misalnya "keylight" dan "green screen"
- Proyek lama tetap memakai nilai setelan lamanya; Reset efek ini untuk hasil terbaik

## 0.4.1 (29 Desember 2026)
- Nama menu, submenu, tool, panel, kolom timeline, dan perintah mengikuti istilah After Effects
- Menu baru: Effect (seluruh efek per kategori) dan Window; Cut, Copy, Paste kini juga ada di menu Edit
- Kategori dan nama beberapa efek disesuaikan, misalnya Fast Box Blur, Camera Lens Blur, Optics Compensation. Proyek lama tidak berubah
- Kalimat petunjuk dan pesan tetap berbahasa Indonesia

## 0.4.0 (29 Desember 2026)
Fokus: memisahkan, melenturkan, dan melacak.

- **Seleksi Kuas** (Alt+W): coret objek, teruskan ke seluruh klip, tepi halus mengikuti gambar
- **Boneka** (Ctrl+P): pin gerak dan pin kaku, urutan depan-belakang, rekam gerak dengan Ctrl + seret
- **Lacak bidang datar** (Ctrl+Alt+P): tempel layer, stabilkan, gerakkan mask, atau buat keyframe Corner Pin
- **Lacak kamera 3D** (Ctrl+Alt+M): titik 3D, layer kamera, dan menaruh teks, bidang, null, atau layer lain di permukaan
- Bilah kemajuan dengan tombol Batalkan untuk pekerjaan panjang
- Perbaikan: tombol keyframe menimpa nama properti di panel kanan
- Format proyek menjadi 2; proyek lama tetap terbuka, proyek baru butuh versi 0.4 ke atas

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
