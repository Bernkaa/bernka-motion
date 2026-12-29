# Kesetaraan dengan After Effects

Status per 0.9. **Ada** berarti berfungsi, bukan berarti identik.

| Area | Status | Catatan |
|---|---|---|
| Komposisi, precompose, komposisi bersarang | Ada | |
| Layer solid, shape, teks, null, adjustment, kamera, cahaya | Ada | |
| Keyframe, easing, hold, lintasan spasial halus | Ada | Tangen spasial manual, roving, dimensi terpisah |
| Graph editor nilai dan kecepatan | Ada | Grafik kecepatan hanya dibaca |
| Parenting, track matte alpha/luma, mode blend | Ada | 31 mode |
| Mask bezier: feather, expansion, mode, animasi path | Ada | Tanpa feather per titik |
| Shape: rect, elips, polystar, path, fill, gradien, stroke, trim, merge, offset, round, repeater, wiggle, zig zag, pucker | Ada | |
| Animator teks per karakter, kata, baris | Ada | Termasuk teks di sepanjang path; tanpa karakter 3D |
| 3D: kamera, orbit, cahaya ambient/point/spot/parallel, depth of field, bayangan, layer berpotongan | Ada | Tanpa cahaya lingkungan dari HDRI |
| Model 3D | Sebagian | glTF dan GLB, animasi pertama; tanpa Draco, Meshopt, KTX2, morph target, dan efek langsung pada model |
| Motion blur, time remap, stretch, mundur | Ada | Termasuk Frame Mix dan Pixel Motion |
| Ekspresi | Sebagian | Subset JavaScript; tanpa `sampleImage` dan ekspresi gaya teks |
| Efek | Sebagian | 89 efek dan 6 kontrol; After Effects punya ratusan |
| Keying | Sebagian | Green Screen Pro memulihkan rambut, bulu, dan kain tipis; tanpa inside/outside mask dan eyedropper. Diukur pada adegan buatan dan foto bulu, belum pada rekaman studio |
| Pelacakan titik | Ada | Satu titik ke Null |
| Pelacakan bidang (planar) dan stabilisasi | Sebagian | Satu bidang per proses; tanpa Mesh Warp, koreksi lensa, dan penghapusan objek |
| Pelacak kamera 3D | Sebagian | Fokus otomatis atau manual, kamera tripod; tanpa zoom berubah, distorsi lensa kuat, dan bidang tanah |
| Audio: level, pan, spektrum, waveform, audio ke keyframe | Ada | |
| RAM preview | Ada | Dengan cache disk |
| Render Queue dan CLI | Ada | H.264, H.265, ProRes 4444, VP9, GIF, PNG, WAV |
| Akselerasi GPU | Sebagian | 60 dari 89 efek; model, bayangan, dan perpotongan dihitung CPU |
| Seleksi objek (Roto Brush) | Sebagian | Coretan, penerusan dua arah, koreksi, tepi halus; tanpa model AI, jadi butuh coretan lebih banyak pada latar yang mirip |
| Puppet | Ada | Pin gerak, pin kaku, urutan depan-belakang, rekam gerak; tanpa pin lentur dan pin putar-skala |
| Content-Aware Fill | Belum | |
| Plugin, skrip ExtendScript, template MOGRT | Belum | |
| Impor PSD/PSB berlapis | Sebagian | Tanpa Layer Style, adjustment layer, isian pola, dan teks yang bisa diketik ulang |
| Impor SVG menjadi shape | Sebagian | Tanpa filter, pola, dan gambar tertanam; gradien elips dibulatkan |
| Buka `.aep`, impor AI berlapis | Belum | |
| Manajemen warna ICC/ACES, 32-bit linear | Belum | Hitungan internal sudah f32 |

## Alur yang sengaja dibuat lebih singkat

| Pekerjaan | Di Bernka Motion |
|---|---|
| Caption bergaya dari subtitle | Seret berkas SRT/VTT/ASS, pilih gaya |
| Animasi mengikuti musik | Tandai beat, lalu pasang preset Beat |
| Satu video ke banyak ukuran | Buat format lain, tiga klik |
| Ratusan versi dari data | Render dari CSV, tanpa skrip |
| Memilih preset | Pratinjau bergerak sebelum diterapkan |
