# Arsitektur

```
bm-app (GUI egui)      bm-cli (bernka-render)
        \                 /
         bm-media  (impor, FFmpeg, ekspor)
              |
         bm-render (piksel dan audio) ── bm-vision (pelacakan, seleksi; hanya piksel dan angka)
              |
         bm-core   (model, animasi, ekspresi, operasi edit)
```

`bm-ofx` duduk di antara aplikasi dan `bm-render`: ia mencari plugin OpenFX, mendaftarkan parameternya ke `registry.rs`, dan berbicara dengan program `bernka-ofx` (`bm-ofx-host`) yang memuat plugin.

Ketergantungan hanya mengalir ke bawah. `bm-core` tidak mengenal piksel atau GUI.

## Model data
Semua yang bisa dianimasikan adalah `Prop` di dalam pohon `Group`. Transform, mask, shape, teks, dan efek memakai bentuk yang sama, sehingga timeline, undo, salin-tempel, dan ekspresi cukup ditulis sekali. Label, batas nilai, dan nilai awal ada di `registry.rs`, bukan di berkas proyek. Properti baru otomatis ditambahkan saat proyek lama dibuka.

Waktu keyframe disimpan relatif terhadap layer, jadi menggeser layer ikut menggeser animasinya.

## Alur render satu frame
1. Layer aktif dikumpulkan dari bawah ke atas. Deretan layer 3D yang bersebelahan diurutkan menurut letak bidangnya. Bila ada model atau bidang yang berpotongan, deretan itu digabung per piksel menurut kedalaman (`render/space.rs`).
2. Isi layer dibuat di ruang layer: sumber, mask, lalu efek. Hasil yang tidak berubah antar frame diambil dari `ContentCache`.
3. Isi dipetakan ke kanvas dengan homografi 3x3, yang berlaku untuk 2D maupun 3D. Motion blur merata-ratakan beberapa posisi dalam bukaan shutter.
4. Matte dan mode blend diterapkan.

Piksel berformat RGBA f32 premultiplied. Pembauran dilakukan di ruang sRGB, atau di cahaya linear bila diaktifkan di Project Settings. View transform hanya diterapkan pada gambar yang ditampilkan dan diekspor (`render/view.rs`), tidak pada isi cache layer.

## Thread
- **GUI**: satu-satunya yang mengubah proyek, selalu lewat `App::edit`.
- **Render**: menerima snapshot `Arc<Project>`, sehingga tidak perlu mengunci data.
- **Latar belakang**: impor, pelacakan, campuran audio, ekspor. Hasil kembali lewat kanal `Msg`.

## Keputusan teknis

| Keputusan | Alasan | Konsekuensi |
|---|---|---|
| Renderer CPU sebagai acuan, GPU (wgpu) sebagai percepatan | Selalu ada jalur yang benar walau driver bermasalah | Setiap efek GPU ditulis dua kali dan dibandingkan; kartu grafis diuji saat aplikasi mulai |
| Cache disk berkunci isi komposisi | Urungkan atau buka ulang proyek memakai frame lama | Berkas acuan glTF terpisah (tekstur, .bin) yang berubah tidak terdeteksi; hapus cache di Preferences |
| Bayangan dengan sinar, bukan shadow map | Tepi tepat, tidak perlu setelan resolusi | Berat bila cahayanya lebar |
| Mesin ekspresi sendiri | Akses langsung ke proyek, batas langkah dan rekursi, tanpa mesin JS besar | Hanya subset JavaScript |
| FFmpeg sebagai proses terpisah | Codec lengkap; kode aplikasi tetap MIT | Installer membawa `ffmpeg.exe` GPL v3 beserta lisensi dan tautan sumbernya |
| Plugin OpenFX di proses terpisah | Plugin rusak atau macet tidak menutup aplikasi | Piksel disalin lewat pipa; plugin yang hanya berjalan di GPU tidak didukung |
| Undo dengan snapshot `Arc` | Sederhana dan sulit salah | Memori naik untuk komposisi sangat besar |
| Proyek berformat JSON | Bisa dibaca, di-diff, dan dibuat skrip | Lebih besar dari biner |

## Plugin OpenFX
Satu proses `bernka-ofx` memuat satu berkas plugin. Aplikasi mengirim pekerjaan (waktu, skala, nilai parameter), lalu proses itu meminta gambar yang dibutuhkannya: clip mana, pada frame berapa. Dengan begitu efek yang membaca frame lain berjalan tanpa cara khusus. Bila semua proses sedang sibuk, proses baru dibuka; aplikasi tidak pernah menunggu giliran, supaya efek bersarang tidak saling mengunci.

Hasil pindai disimpan per ukuran dan tanggal berkas. Frame yang dirender saat plugin gagal tidak disimpan ke cache disk.

## Model AI
Select Subject dan Remove Background memakai U²-Net-p (4,6 MB, Apache-2.0) lewat tract, seluruhnya di CPU dan tanpa jaringan internet. Modelnya melihat gambar 320 piksel; tepinya diperhalus dengan guided filter pada resolusi penuh.

## Ketahanan data
Susunan berkas dan janjinya ada di [10-FORMAT-PROYEK.md](10-FORMAT-PROYEK.md). Nilai kendali dijaga di batasnya saat dibaca (`registry::bounded`), bukan di tiap efek.

## Pelacakan dan seleksi
Hasil hitungan berat disimpan di proyek sebagai `Value::Data`, sehingga render tetap murni fungsi dari proyek dan waktu, dan urungkan bekerja seperti biasa. Isinya dibungkus `Arc`, jadi snapshot tetap murah.

- **Seleksi Kuas**: model warna campuran Gauss, jarak geodesik, dan potongan graf minimum. Antarframe, gerak dihitung hanya dari piksel objek, lalu tepi dinilai ulang dengan model warna lokal. Disimpan hitam-putih pada lebar 640; tepi halus dihitung saat render dengan guided filter pada resolusi penuh.
- **Pelacak Bidang**: fitur Lucas-Kanade dan RANSAC untuk gerak kasar, lalu penyelarasan langsung terhadap frame acuan supaya kesalahan tidak menumpuk.
- **Pelacak Kamera**: pose relatif dari jarak epipolar dengan banyak titik awal, lalu bundle adjustment dengan komplemen Schur. Fokus ikut dicari.
- **Boneka**: jaring segitiga as-rigid-as-possible, dihitung per frame dari keyframe pin.
