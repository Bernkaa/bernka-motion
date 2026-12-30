# Kesetaraan dengan After Effects

Status per 0.17. **Ada** berarti berfungsi, bukan berarti identik.

| Area | Status | Catatan |
|---|---|---|
| Komposisi, precompose, komposisi bersarang | Ada | |
| Layer solid, shape, teks, null, adjustment, kamera, cahaya | Ada | |
| Keyframe, easing, hold, lintasan spasial halus | Ada | Tangen spasial manual, roving, dimensi terpisah |
| Graph editor nilai dan kecepatan | Ada | Grafik kecepatan hanya dibaca |
| Parenting, track matte alpha/luma, mode blend | Ada | 31 mode |
| Mask bezier: feather, expansion, mode, animasi path | Ada | Tanpa feather per titik |
| Shape: rect, elips, polystar, path, fill, gradien, stroke, trim, merge, offset, round, repeater, wiggle, zig zag, pucker | Ada | |
| Animator teks per karakter, kata, baris | Ada | Termasuk teks di sepanjang path; karakter tidak berputar sendiri-sendiri di ruang 3D |
| 3D: kamera, orbit, cahaya ambient/point/spot/parallel, depth of field, bayangan, layer berpotongan | Ada | Lingkungan bawaan atau dari layer panorama lewat 3D Environment; ambient occlusion lewat 3D Ambient Occlusion |
| Bentuk 3D, teks dan shape berketebalan | Ada | Tujuh bentuk dasar; bevel, bahan metalik, tekstur dari layer |
| Model 3D | Sebagian | glTF, GLB, OBJ, dan STL; bagian model bisa digerakkan sendiri; animasi pertama; tanpa Draco, Meshopt, KTX2, morph target, dan efek 2D langsung pada model |
| Motion blur, time remap, stretch, mundur | Ada | Termasuk Frame Mix dan Pixel Motion |
| Ekspresi | Sebagian | Subset JavaScript; tanpa `sampleImage` dan ekspresi gaya teks |
| Efek | Sebagian | 211 efek dan 6 kontrol, ditambah plugin OpenFX; After Effects punya ratusan |
| Keying | Sebagian | Green Screen Pro memulihkan rambut, bulu, dan kain tipis; tanpa inside/outside mask dan eyedropper. Diukur pada adegan buatan dan foto bulu, belum pada rekaman studio |
| Pelacakan titik | Ada | Satu titik ke Null |
| Pelacakan bidang (planar) dan stabilisasi | Sebagian | Satu bidang per proses; tanpa Mesh Warp, koreksi lensa, dan penghapusan objek |
| Pelacak kamera 3D | Sebagian | Fokus otomatis atau manual, kamera tripod; tanpa zoom berubah, distorsi lensa kuat, dan bidang tanah |
| Audio: level, pan, EQ, delay, reverb, spektrum, waveform, audio ke keyframe | Ada | |
| RAM preview | Ada | Dengan cache disk |
| Render Queue dan CLI | Ada | H.264, H.265, ProRes 4444, VP9, GIF, PNG, WAV |
| Akselerasi GPU | Sebagian | 70 dari 211 efek, benda 3D, bayangannya, dan ambient occlusion; bahan berlubang dan bayangan dari layer datar dihitung CPU |
| Seleksi objek (Roto Brush) | Sebagian | Coretan, penerusan dua arah, koreksi, tepi halus; tanpa model AI, jadi butuh coretan lebih banyak pada latar yang mirip |
| Puppet | Ada | Pin gerak, pin kaku, urutan depan-belakang, rekam gerak; tanpa pin lentur dan pin putar-skala |
| Content-Aware Fill | Belum | |
| Template yang bisa dibagikan | Ada | Format sendiri `.bmtemplate`; berkas MOGRT tidak bisa dibuka |
| Preset sendiri | Ada | Efek, animator teks, dan keyframe transform |
| Plugin | Sebagian | Paket bawaan, plugin buatan pengguna (`.bmplugin`), dan standar OpenFX, hanya CPU. Tanpa kendali di viewer milik plugin dan plugin khusus GPU. Plugin After Effects (`.aex`) tidak bisa dipakai |
| Skrip ExtendScript | Belum | |
| Impor PSD/PSB berlapis | Sebagian | Tanpa Layer Style, adjustment layer, isian pola, dan teks yang bisa diketik ulang |
| Impor SVG menjadi shape | Sebagian | Tanpa filter, pola, dan gambar tertanam; gradien elips dibulatkan |
| Buka `.aep`, impor AI berlapis | Belum | |
| Manajemen warna ICC/ACES, 32-bit linear | Belum | Hitungan internal sudah f32 |

## Delapan plugin acuan

Dibuat dari nol berdasarkan alur kerjanya. Hasil per piksel tidak sama, dan proyek atau preset buatan plugin aslinya tidak bisa dibuka.

| Plugin | Yang sudah setara alurnya | Yang belum |
|---|---|---|
| Magic Bullet Looks | Look bergambar di atas gambar sendiri, alat per tahap, rantai alat, scope, pembanding | Tahap Subject dan Matte terpisah, kendali alat langsung di gambar, masukan log dan ACES |
| Twitch | Enam operator dengan sakelar, kecepatan, dan benih sendiri; mengikuti marker | Twitch yang disunting satu per satu di timeline |
| Trapcode Suite | Banyak sistem, partikel anak, kurva dan gradien sepanjang umur, medan gaya, jejak, sprite, padanan Form, Mir, 3D Stroke, Shine, Starglow, Lux, Horizon, Tao sebagian | Fluid dan flocking, OBJ sebagai emitter, bayangan antarpartikel, Sound Keys di dalam jendela |
| Optical Flares | Susunan elemen, preset, cahaya 3D, penghalang, pemicu dinamis, kedip, tekstur lensa | Jumlah preset dan tekstur lensa foto, penyuntingan kurva warna per elemen |
| Element 3D | Scene Setup, lima grup, ekstrusi, bahan, penggandaan, pantulan lingkungan, bayangan, AO | Pantulan antarobjek, urutan OBJ beranimasi, pustaka model, impor C4D |
| Twixtor | Kecepatan atau nomor frame, titik pemandu, tiga matte, vektor gerak, peringatan ganti adegan | Vektor gerak dari luar, spline pemandu, mode interlace |
| Sapphire | Peramban preset, glow, cahaya, gaya, distorsi, transisi yang paling sering dipakai | Sebagian besar dari 270 lebih efeknya, Builder berbasis simpul, mask bawaan di tiap efek |
| Continuum | Glitch, film, cahaya, transisi, partikel, dan perbaikan gambar yang umum | Efek berbasis model AI, Title Studio, pelacak Mocha di dalam tiap efek |

## Padanan plugin populer

Efek bawaan dengan fungsi serupa. Ditulis dari nol, jadi hasil dan pilihannya tidak sama persis.

| Yang biasa dicari | Di Bernka Motion |
|---|---|
| Glow lanjutan, garis energi | Deep Glow, Energy Outline |
| Flare, cahaya bergaris | Flare Studio dengan Flare Designer, Star Glow, Edge Rays, Lens Flare, Light Rays |
| Gambar tangan, lukisan, kartun | Sketch, Etching, Oil Paint, Cartoon |
| Langit, api, air, bintang | Cloud Sky, Fire, Caustics, Star Field, Aurora |
| Slow motion dan motion blur dari gambar | Motion Retime, Pixel Motion, Vector Motion Blur |
| Lens blur dan bokeh | Camera Lens Blur, Depth of Field |
| Grading dan emulasi film | Color Grade, Film Look, Apply Color LUT, Effect Stack |
| Pixel sorting, glitch, dither | Pixel Sorter, Block Glitch, Glitch, Twitch, Dither |
| Partikel, jaringan titik, grid partikel | Particle Studio, Particle World, Node Network, Particle Grid |
| Objek dan teks 3D | 3D Shape, teks 3D, model glTF/OBJ/STL, 3D Replicator, 3D Deform, 3D Environment, 3D Ambient Occlusion, 3D Part Transform |
| Simulasi organik, nebula, garis gelombang | Slime Mold, Nebula, Wave Lines |
| Slit scan, putaran mulus | Time Displacement, Seamless Loop |
| Bocoran cahaya, transisi cahaya, pelangi lensa | Light Leak, Light Transition, Spectral Warp |
| Penghalus kulit | Skin Retouch |
| Pembersih bintik, kedip, kabut | Remove Grain, Flicker Removal, Clarity & Dehaze |
| Penyelaras suara multikamera | Synchronize Layers by Audio |
| Peta kedalaman, gaya gambar, dan pembesaran berbasis AI | Belum |

## Alur yang sengaja dibuat lebih singkat

| Pekerjaan | Di Bernka Motion |
|---|---|
| Caption bergaya dari subtitle | Seret berkas SRT/VTT/ASS, pilih gaya |
| Animasi mengikuti musik | Tandai beat, lalu pasang preset Beat |
| Satu video ke banyak ukuran | Buat format lain, tiga klik |
| Ratusan versi dari data | Render dari CSV, tanpa skrip |
| Memilih preset | Pratinjau bergerak sebelum diterapkan |
