# Kesetaraan dengan After Effects

Status per 0.1. **Ada** berarti berfungsi, bukan berarti identik.

| Area | Status | Catatan |
|---|---|---|
| Komposisi, precompose, komposisi bersarang | Ada | |
| Layer solid, shape, teks, null, adjustment, kamera, cahaya | Ada | |
| Keyframe, easing, hold, lintasan spasial halus | Ada | Tanpa roving keyframe; tangen spasial otomatis saja |
| Graph editor nilai dan kecepatan | Ada | Grafik kecepatan hanya dibaca |
| Parenting, track matte alpha/luma, mode blend | Ada | 31 mode |
| Mask bezier: feather, expansion, mode, animasi path | Ada | Tanpa feather per titik |
| Shape: rect, elips, polystar, path, fill, gradien, stroke, trim, repeater, wiggle, zig zag, pucker | Ada | Tanpa merge paths dan offset paths |
| Animator teks per karakter, kata, baris | Ada | Tanpa teks di sepanjang path dan karakter 3D |
| 3D: kamera, orbit, cahaya ambient/point/spot/parallel, depth of field | Sebagian | Tanpa bayangan, layer berpotongan, dan model 3D |
| Motion blur, time remap, stretch, mundur | Ada | Tanpa frame blending dan optical flow |
| Ekspresi | Sebagian | Subset JavaScript; tanpa `sampleImage` dan ekspresi gaya teks |
| Efek | Sebagian | 78 efek dan 6 kontrol; After Effects punya ratusan |
| Keying | Sebagian | Chroma dan luma key, setingkat dasar |
| Pelacakan gerak | Sebagian | Satu titik ke Null; tanpa kamera 3D tracker, stabilizer, planar |
| Audio: level, pan, spektrum, waveform, audio ke keyframe | Ada | |
| RAM preview | Ada | Tanpa disk cache |
| Render Queue dan CLI | Ada | H.264, H.265, ProRes 4444, VP9, GIF, PNG, WAV |
| Akselerasi GPU | Belum | |
| Roto Brush, Content-Aware Fill, Puppet | Belum | |
| Plugin, skrip ExtendScript, template MOGRT | Belum | |
| Buka `.aep`, impor layer PSD/AI | Belum | |
| Manajemen warna ICC/ACES, 32-bit linear | Belum | Hitungan internal sudah f32 |
