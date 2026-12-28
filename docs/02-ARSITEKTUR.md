# Arsitektur

```
bm-app (GUI egui)      bm-cli (bernka-render)
        \                 /
         bm-media  (impor, FFmpeg, ekspor)
              |
         bm-render (piksel dan audio)
              |
         bm-core   (model, animasi, ekspresi, operasi edit)
```

Ketergantungan hanya mengalir ke bawah. `bm-core` tidak mengenal piksel atau GUI.

## Model data
Semua yang bisa dianimasikan adalah `Prop` di dalam pohon `Group`. Transform, mask, shape, teks, dan efek memakai bentuk yang sama, sehingga timeline, undo, salin-tempel, dan ekspresi cukup ditulis sekali. Label, batas nilai, dan nilai awal ada di `registry.rs`, bukan di berkas proyek. Properti baru otomatis ditambahkan saat proyek lama dibuka.

Waktu keyframe disimpan relatif terhadap layer, jadi menggeser layer ikut menggeser animasinya.

## Alur render satu frame
1. Layer aktif dikumpulkan dari bawah ke atas. Deretan layer 3D yang bersebelahan diurutkan menurut kedalaman.
2. Isi layer dibuat di ruang layer: sumber, mask, lalu efek. Hasil yang tidak berubah antar frame diambil dari `ContentCache`.
3. Isi dipetakan ke kanvas dengan homografi 3x3, yang berlaku untuk 2D maupun 3D. Motion blur merata-ratakan beberapa posisi dalam bukaan shutter.
4. Matte dan mode blend diterapkan.

Piksel berformat RGBA f32 premultiplied. Pembauran dilakukan di ruang sRGB.

## Thread
- **GUI**: satu-satunya yang mengubah proyek, selalu lewat `App::edit`.
- **Render**: menerima snapshot `Arc<Project>`, sehingga tidak perlu mengunci data.
- **Latar belakang**: impor, pelacakan, campuran audio, ekspor. Hasil kembali lewat kanal `Msg`.

## Keputusan teknis

| Keputusan | Alasan | Konsekuensi |
|---|---|---|
| Renderer CPU dengan rayon | Deterministik, bisa diuji tanpa GPU | Lebih lambat dari GPU; GPU ada di roadmap |
| Mesin ekspresi sendiri | Akses langsung ke proyek, batas langkah dan rekursi, tanpa mesin JS besar | Hanya subset JavaScript |
| FFmpeg sebagai proses terpisah | Codec lengkap; kode aplikasi tetap MIT | Installer membawa `ffmpeg.exe` GPL v3 beserta lisensi dan tautan sumbernya |
| Undo dengan snapshot `Arc` | Sederhana dan sulit salah | Memori naik untuk komposisi sangat besar |
| Proyek berformat JSON | Bisa dibaca, di-diff, dan dibuat skrip | Lebih besar dari biner |
