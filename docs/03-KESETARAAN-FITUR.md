# Kesetaraan dengan After Effects

Status per 1.4. Perbandingan satu per satu ada di [11-AUDIT-AFTER-EFFECTS.md](11-AUDIT-AFTER-EFFECTS.md). **Ada** berarti berfungsi, bukan berarti identik.

| Area | Status | Catatan |
|---|---|---|
| Komposisi, precompose, komposisi bersarang | Ada | Termasuk Collapse Transformations; bila precomp punya efek, mask, matte, atau mode blend, isinya digambar biasa |
| Layer solid, shape, teks, null, adjustment, kamera, cahaya | Ada | |
| Keyframe, easing, hold, lintasan spasial halus | Ada | Tangen spasial manual, roving, dimensi terpisah |
| Graph editor nilai dan kecepatan | Ada | Grafik kecepatan hanya dibaca |
| Parenting, track matte alpha/luma, mode blend | Ada | 31 mode |
| Mask bezier: feather, expansion, mode, animasi path | Ada | Tanpa feather per titik |
| Shape: rect, elips, polystar, path, fill, gradien, stroke, trim, merge, offset, round, repeater, wiggle, zig zag, pucker | Ada | |
| Animator teks per karakter, kata, baris | Ada | Termasuk teks di sepanjang path; X dan Y Rotation per huruf dengan perspektif; hurufnya tetap datar dan tidak saling menembus |
| 3D: kamera, orbit, cahaya ambient/point/spot/parallel, depth of field, bayangan, layer berpotongan | Ada | Lingkungan bawaan atau dari layer panorama lewat 3D Environment; ambient occlusion lewat 3D Ambient Occlusion |
| Bentuk 3D, teks dan shape berketebalan | Ada | Tujuh bentuk dasar; bevel, bahan metalik, tekstur dari layer |
| Model 3D | Sebagian | glTF, GLB, OBJ, dan STL; bagian model bisa digerakkan sendiri; animasi pertama; tanpa Draco, Meshopt, KTX2, morph target, dan efek 2D langsung pada model |
| Motion blur, time remap, stretch, mundur | Ada | Termasuk Frame Mix dan Pixel Motion |
| Ekspresi | Ada | JavaScript modern tanpa `class`, `Date`, dan lookaround pada regex; fungsi After Effects yang umum, gaya teks untuk seluruh teks, path, dan per huruf. Ekspresi belum bisa memberi gaya pada sebagian huruf atau membaca berkas data JSON/CSV sebagai footage |
| Efek | Sebagian | 369 efek dan 8 kontrol, ditambah plugin OpenFX; 285 efek bawaan After Effects semuanya punya padanan, tetapi hasil per pikselnya tidak dijamin sama |
| Keying | Sebagian | Green Screen Pro memulihkan rambut, bulu, dan kain tipis; tanpa eyedropper; mask dalam dan luar lewat Inner/Outer Key. Diukur pada adegan buatan dan foto bulu, belum pada rekaman studio |
| Pelacakan titik | Ada | Satu titik ke Null |
| Pelacakan bidang (planar) dan stabilisasi | Sebagian | Satu bidang per proses; tanpa Mesh Warp, dan koreksi lensa |
| Pelacak kamera 3D | Sebagian | Fokus otomatis atau manual, kamera tripod; tanpa zoom berubah, distorsi lensa kuat, dan bidang tanah |
| Audio: level, pan, EQ, delay, reverb, spektrum, waveform, audio ke keyframe | Ada | |
| RAM preview | Ada | Dengan cache disk, disiapkan saat aplikasi diam, dan bertahan saat hal yang tidak tampak diubah; frame yang terlambat dilewati supaya waktunya tepat. Dekode video di kartu grafis bisa dinyalakan; belum diukur di komputer nyata |
| Panel Footage | Ada | Putar, Set In/Out, tambahkan ke komposisi; tanpa Overlay Edit dan Ripple Insert |
| Brush, Clone Stamp, Eraser | Ada | Ditulis sebagai efek Paint; tanpa bentuk kuas khusus dan tekanan pena |
| Tampilan 3D dan beberapa viewer | Ada | 1, 2, atau 4 petak; layer 2D tidak tampil di tampilan selain Active Camera |
| Gaya per huruf, font variabel, teks tegak | Ada | Tanpa pilihan fitur OpenType |
| Mask Feather Tool dan Track Mask | Ada | |
| Warp Stabilizer | Sebagian | Geser, putar, dan skala; tanpa Subspace Warp dan No Motion |
| Proxy dan Output Module | Ada | |
| Ruang kerja dan pintasan | Ada | Panel bebas dipindah, ditumpuk, dan dilepas; susunan disimpan dan pintasan bisa diubah |
| Marker komposisi dan layer | Ada | Durasi, warna, komentar, bernomor; tanpa Chapter dan Web Link |
| Penggaris, garis bantu, grid | Ada | Perekatan hanya saat menggeser layer 2D tanpa induk; ukuran grid tetap |
| Interpret Footage | Sebagian | Frame rate dan ulangan; tanpa pilihan alpha, field, dan pulldown |
| Layer Styles | Ada | Sembilan gaya dalam satu susunan, Fill Opacity, dan Global Light; tanpa Pattern Overlay dan kontur |
| Render Queue dan CLI | Ada | H.264, H.265, ProRes 4444, VP9, GIF, PNG, WAV |
| Akselerasi GPU | Sebagian | 122 dari 369 efek, benda 3D, bayangannya, dan ambient occlusion; bahan berlubang dan bayangan dari layer datar dihitung CPU |
| Seleksi objek (Roto Brush) | Sebagian | Select Subject memilih objek utama dengan model AI yang berjalan di komputer sendiri; lalu coretan, penerusan dua arah, koreksi, tepi halus. Model cepat sering masih perlu coretan; model teliti (unduhan terpisah) jauh lebih rapi tetapi beberapa detik per frame. Object Box memilih benda lain satu per satu; benda yang rumit atau kabur sering masih perlu coretan |
| Puppet | Ada | Pin gerak, pin kaku, pin lentur, pin putar-skala, urutan depan-belakang, rekam gerak |
| Content-Aware Fill | Sebagian | Lubang mask diisi dari frame lain, lalu tekstur sekitar; tanpa frame acuan buatan sendiri; paling baik bila latarnya diam atau bidang datar. Belum diuji pada rekaman nyata yang panjang |
| Template yang bisa dibagikan | Ada | Format sendiri `.bmtemplate`; berkas MOGRT tidak bisa dibuka |
| Preset sendiri | Ada | Efek, animator teks, dan keyframe transform |
| Plugin | Sebagian | Paket bawaan, plugin buatan pengguna (`.bmplugin`), dan standar OpenFX, hanya CPU. Tanpa kendali di viewer milik plugin dan plugin khusus GPU. Plugin After Effects (`.aex`) tidak bisa dipakai |
| Skrip ExtendScript | Sebagian | File > Scripts, ScriptUI, dan editor; tanpa `.jsxbin`, `executeCommand`, dan `#include` |
| Impor PSD/PSB berlapis | Ada | Layer Style, adjustment layer, gradien, bentuk, mask, dan teks yang bisa diketik ulang; tanpa pola, Color Lookup, dan knockout |
| Impor Illustrator (`.ai`) dan PDF | Sebagian | Menjadi shape layer; tanpa gambar di dalamnya, pola, dan EPS |
| Essential Properties | Ada | Nilai per pemakaian, Pull, Push; tanpa penggantian footage |
| Impor SVG menjadi shape | Sebagian | Tanpa filter, pola, dan gambar tertanam; gradien elips dibulatkan |
| Buka proyek After Effects (`.aep`, `.aepx`) | Sebagian | Komposisi, layer, transform, keyframe, mask, shape, teks, kamera, cahaya, matte, time remap, footage, dan efek bawaan yang punya padanan; termasuk Collapse Transformations, teks berkotak, dan Layer Style Drop Shadow, Stroke, dan Color Overlay; tanpa efek plugin, Puppet, Roto Brush, Layer Style lain, dan gaya campuran dalam satu teks. Diuji pada berkas buatan dan satu proyek publik, belum pada banyak proyek nyata |
| Impor AI berlapis | Belum | |
| Manajemen warna | Sebagian | Penggabungan linear, 32-bit di atas putih, view transform bergaya film, EXR dan PNG 16-bit masuk dan keluar, H.265 10-bit, ekspor LUT `.cube`; tampilan ACES 1.3 dan 2.0 SDR, berkas OpenColorIO sebagai tampilan atau efek; tanpa profil ICC, tampilan HDR, CLF, dan ruang kerja selain sRGB/Rec.709 |

## Menu After Effects yang belum ada

| Menu | Perintah |
|---|---|
| File | Adobe Dynamic Link dan Bridge, Import Multiple Files sebagai jendela tersendiri, Create Proxy, Scripts, Export ke Premiere Pro |
| Edit | Templates untuk Render Settings dan Output Module |
| Composition | Crop Comp to Region of Interest, Add Output Module, Responsive Design, Save Frame As Photoshop Layers, VR |
| Layer | Quality dan Sampling, Preserve Transparency, Auto-trace, Create Stereo 3D Rig, Environment Layer |
| Animation | Save/Recent Animation Presets sebagai submenu, Track in Mocha, Warp Stabilizer sebagai perintah menu |
| View | New Viewer dan beberapa tampilan sekaligus, Simulate Output, 3D View Layout |
| Window | Motion Sketch, Smoother, Wiggler, Mask Interpolation, ruang kerja yang bisa disimpan |

## Delapan plugin acuan

Dibuat dari nol berdasarkan alur kerjanya. Hasil per piksel tidak sama, dan proyek atau preset buatan plugin aslinya tidak bisa dibuka.

| Plugin | Yang sudah setara alurnya | Yang belum |
|---|---|---|
| Magic Bullet Looks | Look bergambar di atas gambar sendiri, lima tahap alat (Input sampai Color), masukan log kamera, titik alat digeser di gambar, scope, pembanding; alat utamanya di GPU | Profil lensa |
| Twitch | Enam operator dengan sakelar, kecepatan, dan benih sendiri; mengikuti marker, atau tiap hentakan diatur sebagai keyframe | Penyuntingan hentakan per operator di timeline |
| Trapcode Suite | Banyak sistem, partikel anak, ledakan sekali, arah cakram dan ke dalam, aliran fluida, kawanan, permukaan model 3D sebagai emitter, bayangan antarpartikel, kurva dan gradien sepanjang umur, medan gaya, jejak, sprite, padanan Form, Mir, 3D Stroke, Shine, Starglow, Lux, Horizon, Tao sebagian | Simulasi fluida sungguhan (yang ada: medan pusaran), Sound Keys di dalam jendela, jutaan partikel |
| Optical Flares | Susunan elemen, 52 preset, cahaya 3D, penghalang, pemicu dinamis, kedip, tekstur lensa | Tekstur lensa dari foto, kurva warna per elemen |
| Element 3D | Scene Setup, lima grup, ekstrusi, bahan termasuk tembus cahaya dan kawat, penggandaan, pantulan lingkungan dan antarobjek, urutan OBJ, bayangan, AO | Pustaka model, impor C4D, pantulan antarlayer; pantulan antarobjek dan bahan tembus cahaya masih dihitung CPU |
| Twixtor | Kecepatan atau nomor frame, titik dan garis pemandu, tiga matte, vektor gerak dari luar, tampilan vektor, peringatan ganti adegan | Mode interlace, vektor gerak bertanda |
| Sapphire | Peramban preset, glow, cahaya, gaya, distorsi, transisi yang paling sering dipakai; mask, matte, dan opasitas di setiap efek | Sebagian besar dari 270 lebih efeknya, Builder berbasis simpul |
| Continuum | Glitch, film, cahaya, transisi, partikel, tambal klon, light wrap, dan perbaikan gambar yang umum | Efek AI selain hapus latar, Title Studio, pelacak Mocha di dalam tiap efek |
| Universe | Teks ketik dan teks acak, glitch, VHS, retro, hologram, HUD dan kemajuan, mosaik simbol, transisi | Logo Motion |
| VFX Suite | Light wrap, glow, pelacak bidang, bayangan, tambal klon yang melacak, keyer | Supercomp sebagai satu jendela |
| Shooter Suite | Penyelaras suara, pemasangan dan ekspor LUT | Pembesaran gambar khusus |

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
| Hapus latar tanpa green screen | Remove Background, Select Subject |
| Hapus objek dari video | Content-Aware Fill, Clone Patch dengan Track Target |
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
