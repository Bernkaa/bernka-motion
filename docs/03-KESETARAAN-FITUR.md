# Kesetaraan dengan After Effects

Status per 0.4. **Ada** berarti berfungsi, bukan berarti identik.

| Area | Status | Catatan |
|---|---|---|
| Komposisi, precompose, komposisi bersarang | Ada | |
| Layer solid, shape, teks, null, adjustment, kamera, cahaya | Ada | |
| Keyframe, easing, hold, lintasan spasial halus | Ada | Tanpa roving keyframe; tangen spasial otomatis saja |
| Graph editor nilai dan kecepatan | Ada | Grafik kecepatan hanya dibaca |
| Parenting, track matte alpha/luma, mode blend | Ada | 31 mode |
| Mask bezier: feather, expansion, mode, animasi path | Ada | Tanpa feather per titik |
| Shape: rect, elips, polystar, path, fill, gradien, stroke, trim, repeater, wiggle, zig zag, pucker | Ada | Tanpa merge paths dan offset paths |
| Animator teks per karakter, kata, baris | Ada | Termasuk teks di sepanjang path; tanpa karakter 3D |
| 3D: kamera, orbit, cahaya ambient/point/spot/parallel, depth of field | Sebagian | Tanpa bayangan, layer berpotongan, dan model 3D |
| Motion blur, time remap, stretch, mundur | Ada | Tanpa frame blending dan optical flow |
| Ekspresi | Sebagian | Subset JavaScript; tanpa `sampleImage` dan ekspresi gaya teks |
| Efek | Sebagian | 89 efek dan 6 kontrol; After Effects punya ratusan |
| Keying | Sebagian | Green Screen Pro memulihkan rambut, bulu, dan kain tipis; tanpa inside/outside mask dan eyedropper. Diukur pada adegan buatan dan foto bulu, belum pada rekaman studio |
| Pelacakan titik | Ada | Satu titik ke Null |
| Pelacakan bidang (planar) dan stabilisasi | Sebagian | Satu bidang per proses; tanpa Mesh Warp, koreksi lensa, dan penghapusan objek |
| Pelacak kamera 3D | Sebagian | Fokus otomatis atau manual, kamera tripod; tanpa zoom berubah, distorsi lensa kuat, dan bidang tanah |
| Audio: level, pan, spektrum, waveform, audio ke keyframe | Ada | |
| RAM preview | Ada | Tanpa disk cache |
| Render Queue dan CLI | Ada | H.264, H.265, ProRes 4444, VP9, GIF, PNG, WAV |
| Akselerasi GPU | Belum | |
| Seleksi objek (Roto Brush) | Sebagian | Coretan, penerusan dua arah, koreksi, tepi halus; tanpa model AI, jadi butuh coretan lebih banyak pada latar yang mirip |
| Puppet | Ada | Pin gerak, pin kaku, urutan depan-belakang, rekam gerak; tanpa pin lentur dan pin putar-skala |
| Content-Aware Fill | Belum | |
| Plugin, skrip ExtendScript, template MOGRT | Belum | |
| Buka `.aep`, impor layer PSD/AI | Belum | |
| Manajemen warna ICC/ACES, 32-bit linear | Belum | Hitungan internal sudah f32 |

## Alur yang sengaja dibuat lebih singkat

| Pekerjaan | Di Bernka Motion |
|---|---|
| Caption bergaya dari subtitle | Seret berkas SRT/VTT/ASS, pilih gaya |
| Animasi mengikuti musik | Tandai beat, lalu pasang preset Beat |
| Satu video ke banyak ukuran | Buat format lain, tiga klik |
| Ratusan versi dari data | Render dari CSV, tanpa skrip |
| Memilih preset | Pratinjau bergerak sebelum diterapkan |
