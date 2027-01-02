# Catatan perubahan

## 1.9.0 (3 Januari 2027)
Fokus: kekurangan berprioritas sedang dari audit yang paling sering terasa saat bekerja.

**Alur kerja**
- **Scene Edit Detection** mencari pergantian adegan pada video, lalu memberi marker, memotong layer, atau membuat komposisi per adegan
- Kolom **Render Time** di Timeline menunjukkan lama render tiap layer dan efek, supaya yang lambat ketahuan. Klik kanan judul kolom untuk menampilkannya
- **Sequence Layers** kini punya Overlap dan peralihan Dissolve; **New Comp from Selection** bisa membuat satu komposisi atau satu per item
- **Pre-render** menggantikan komposisi dengan hasil rendernya
- Panel Project bisa disaring menurut **Used, Unused, dan Missing Footage**, dan menunjukkan berapa kali item dipakai

**Menggambar**
- Alat baru **Rounded Rectangle** dan **Polygon**. Selama menyeret, panah mengubah sudut atau jumlah titik dan Spasi memindahkan bentuknya
- Panel **Paint** dan **Brushes** dengan ujung kuas siap pakai dan kuas simpanan sendiri
- **Align** bisa terhadap Selection, dan Distribute menurut tepi maupun tengah layer, termasuk layer yang punya parent

**Kamera**
- Create Camera from 3D View, serta Link Focus Distance to Layer dan to Point of Interest

**Efek**
- Dua efek baru: **RepeTile** dan **Glass Wipe**
- **Sphere Wrap** dan **Cylinder Wrap**: cahaya, warna cahaya, Specular, Roughness, Metal; bola bisa memantulkan, silinder bisa digeser dan diputar ke tiga arah
- **Kaleidoscope**: sembilan pola Mirroring, Size, Floating Center
- **Cell Pattern**: tujuh pola baru, Overflow, dan Tiling
- **Wave Warp**: empat bentuk gelombang dan Pinning. **Iris Wipe**: bentuk bintang. **Optics Compensation**: Reverse, FOV Orientation, Optimal Pixels, Resize
- **Fill** pada mask tertentu dengan Feather, **Displacement Map** dengan Wrap dan Tile, **Motion Tile** dengan Phase, **Mosaic** dengan Sharp Colors, **Color Balance** dengan Preserve Luminosity, **Roughen Edges** dengan Fractal Influence, dan **Ripple** dengan Phase
- Proyek lama tampil sama; kendali baru hanya berpengaruh bila diubah

**Preferences**
- Maximum Project Versions dan Default Spatial Interpolation to Linear

## 1.8.0 (3 Januari 2027)
Fokus: tiga item prioritas tinggi terakhir dari audit, yaitu skrip, panel yang bebas disusun, dan papan angka.

**Skrip**
- **File > Scripts** menjalankan skrip `.jsx` gaya After Effects: membuat komposisi dan layer, mengatur properti, keyframe, ease, ekspresi, efek, mask, shape, teks, marker, dan Render Queue
- **Jendela skrip (ScriptUI)**: dialog dan panel dengan tombol, kotak isian, daftar, slider, dan pilihan. Panel tetap terbuka selama bekerja
- **Script Editor** (Ctrl+Alt+F11) untuk menulis dan mencoba skrip; galat menunjukkan nomor barisnya
- **Install Script File** menaruh skrip di menu. Empat contoh disertakan: Ease Panel, Grid Duplicate, Rename Layers, Stagger Layers
- Satu kali jalan menjadi satu langkah Undo. Skrip tidak bisa menjalankan program lain atau menghapus berkas, dan baru boleh menulis berkas bila diizinkan di Preferences > Scripting

**Panel**
- **Seret tab panel ke mana saja**: ke tepi panel lain untuk membaginya, ke tengah untuk menumpuknya, atau ke luar supaya mengambang
- **Move to Separate Window** memindahkan panel ke jendela sendiri, misalnya di monitor kedua
- Panel Composition dan Timeline dipindah lewat pegangan titik-titik di pojok kanan atasnya
- Tombol ` memaksimalkan panel di bawah penunjuk, bukan hanya gambarnya
- Susunan terakhir diingat saat aplikasi dibuka lagi; Workspace menyimpan seluruh susunannya
- Panel baru **Lumetri Scopes** (waveform, parade, vectorscope, histogram) dan **Audio** (meter dB dan level layer)
- Workspace baru: Color, Essential Graphics, dan Audio

**Papan angka**
- 0 memutar, Shift+0 memakai pengaturan kedua, titik untuk suara saja, bintang menambah marker
- Angka 1 sampai 9 memilih layer menurut nomornya; ketik beruntun untuk nomor dua angka
- Tambah dan kurang memutar layer 1 derajat; dengan Ctrl mengubah skala, dengan Ctrl+Alt mengubah opasitas. Shift melipatkannya sepuluh kali

## 1.7.0 (2 Januari 2027)
Fokus: gaya layer, berkas Photoshop dan Illustrator, serta item prioritas tinggi berikutnya dari audit.

**Layer Styles**
- **Layer Styles sejati** dalam satu susunan: Drop Shadow, Inner Shadow, Outer Glow, Inner Glow, Bevel and Emboss, **Satin**, Color Overlay, Gradient Overlay, dan Stroke
- **Fill Opacity** meredupkan isi tanpa meredupkan gayanya; **Global Light** mengatur arah cahaya semua gaya sekaligus
- Selalu dikerjakan sesudah semua efek; Show All dan Remove All di menu Layer > Layer Styles

**Photoshop**
- **Layer Style, adjustment layer, isian gradien, dan bentuk** dari PSD tetap bisa diubah setelah diimpor
- **Convert to Editable Text**: teks Photoshop menjadi layer teks yang bisa diketik ulang, lengkap dengan gaya per huruf
- Feather dan Density pada mask, clipping bersama mask, grup Pass Through, dan letak garis tepi bentuk

**Illustrator dan PDF**
- **Berkas `.ai` dan `.pdf`** masuk sebagai shape layer, satu per layer Illustrator, termasuk gradien, clipping, blend mode, dan teks
- Berkas `.ai` perlu disimpan dengan pilihan *Create PDF Compatible File*, yaitu bawaan Illustrator

**Puppet dan Roto**
- **Advanced Pin** mengatur letak, putaran, dan skala; **Bend Pin** mengikuti pin lain dan hanya memutar atau memperbesar. Tarik lingkaran dan kotaknya langsung di gambar
- **Refine Edge Tool**: sapukan di tepi rambut atau bulu, helai tipisnya dipisahkan dari latar di semua frame

**Essential Graphics**
- **Essential Properties**: teks, warna, atau angka di dalam komposisi bisa diisi berbeda di tiap pemakaian, lengkap dengan keyframe, Pull, dan Push
- Panel **Essential Graphics** untuk memilih, menamai, dan mengurutkan propertinya
- Impor **Motion Graphics Template** (`.mogrt`) yang dibuat di After Effects

**Shape dan warna**
- **Create Nulls From Paths**: Points Follow Nulls, Nulls Follow Points, dan Trace Path
- **Group Shapes** (Ctrl+G) dan **Ungroup Shapes** (Ctrl+Shift+G)
- Efek baru **Gradient Map**; Constant dan Monochrome di Channel Mixer
- Brightness & Contrast, Hue/Saturation, dan Black & White yang baru dipasang memakai rumus Photoshop; proyek lama tetap seperti semula

**Diperbaiki**
- Teks di dalam berkas SVG yang digeser atau diputar sebelumnya tampil di tempat yang salah
- Posterize sekarang membagi warna seperti After Effects, jadi hasilnya pada proyek lama bisa sedikit berbeda

## 1.6.0 (1 Januari 2027)
Fokus: kekurangan berprioritas tinggi dari audit per item terhadap After Effects.

**Path dan mask**
- **Titik path dan mask** bisa ditambah, dihapus, diubah jenisnya, dan dipilih beberapa sekaligus; **Free Transform Points**, RotoBezier, Set First Vertex, dan Convert To Bezier Path
- Mask bisa dikunci dan diberi warna; mode Lighten dan Darken; feather mendatar dan tegak terpisah

**Teks**
- **Ketik teks langsung di gambar**, lengkap dengan kursor, sorotan, dan kotak teks yang bisa ditarik
- **Beberapa selector dalam satu animator**: Range, Wiggly, dan Expression, dengan Mode, Units, Smoothness, Ease High, dan Ease Low
- 17 properti animator baru: Anchor Point, Z Position, Skew, Stroke, Fill Hue/Saturation/Brightness, Line Spacing, Character Offset, dan lainnya
- Anchor Point Grouping, Grouping Alignment, Fill & Stroke, Inter-Character Blending, serta Path Options lengkap

**Timeline**
- **Pick whip** untuk parent dan properti; kolom In, Out, Duration, Stretch, Comment, dan Source Name
- **Transform Box** di Graph Editor, Alt+seret untuk meregangkan keyframe, Mini-Flowchart (Tab), ganti sumber layer, dan dialog Pre-compose lengkap
- Editor ekspresi dengan nomor baris, warna, saran kata, dan Expression Language Menu

**Shape**
- **Stroke Taper dan Stroke Wave**, tiga pasang Dash, **Twist**, **Wiggle Transform**, Skew pada grup, dan Blend Mode per isian
- Warna Fill dan Stroke dipilih dari bilah alat sebelum menggambar

**Render dan impor**
- **Render Settings dan Output Module** seperti After Effects: kualitas, rentang waktu, frame rate, kanal, crop, resize, penomoran, tindakan sesudah render, dan **templat** yang bisa disimpan
- **13 format baru**: ProRes 422 HQ/422/LT/Proxy, QuickTime Animation, DNxHR, AVI lossless, urutan JPEG/TIFF/Targa/DPX, MP3, dan AIFF
- Jeda, perkiraan sisa waktu, urutan antrean yang bisa diubah, pola nama berkas, dan suara saat selesai
- **Interpret Footage**: alpha premultiplied atau diabaikan, Invert Alpha, pemisahan field, dan Pixel Aspect Ratio
- **Preferences** sembilan halaman; label dan komentar untuk item Project; Start Timecode, drop-frame, Shutter Phase, dan Preserve saat bersarang

**Efek**
- **15 efek utama mendapat kendali lengkap**: Hue/Saturation, Glow, Fractal Noise (18 jenis), Turbulent Displace, Audio Spectrum, Black & White, Colorama, Warp Stabilizer, Selective Color, Caustics, Transform, Shatter, Color Grade, Green Screen Pro, dan Particle World

**Kamera, lampu, ekspresi**
- **Camera Settings** dengan preset lensa 15-200 mm, sudut pandang, dan F-Stop; **Iris Shape** dan Highlight; **Light Settings** dan Falloff
- Ekspresi: thisProject, colorDepth, layerByComment, nextKey/previousKey, cameraOption, lightOption, materialOption, eval, dan gaya untuk sebagian huruf

**Diperbaiki**
- Pintasan yang memakai Ctrl dengan Shift atau Alt ditambah C, X, atau V (misalnya Ctrl+Shift+C untuk Pre-compose) sebelumnya hanya menyalin dan tidak menjalankan perintahnya

Proyek lama terbuka dan tampil sama seperti sebelumnya.

## 1.5.0 (1 Januari 2027)
Fokus: seluruh daftar kekurangan dari audit terhadap After Effects dikerjakan dalam satu rilis.

**Menggambar dan menganimasi**
- **Brush, Clone Stamp, dan Eraser** (Ctrl+B berganti). Coretan tetap bisa diubah, dibentuk ulang, dan dianimasikan; Write On menulis mengikuti kecepatan tangan
- **Motion Sketch** merekam gerak mouse menjadi lintasan; **Smoother**, **Wiggler**, dan **Mask Interpolation** di Animation > Keyframe Assistant
- **Speed Graph** sekarang bisa ditarik, termasuk pengaruh masuk dan keluar

**Viewer dan 3D**
- **2 atau 4 tampilan sekaligus**: Front, Left, Top, Back, Right, Bottom, dan tiga Custom View yang bisa diputar. Kamera dan lampu terlihat dan bisa digeser di sana
- **Gizmo 3D**: panah untuk menggeser per sumbu, cincin untuk memutar. Sumbu Local, World, atau View
- **Panel Layer** membuka satu layer tanpa transformasinya, **Region of Interest** beserta Crop Comp, dan **Fast Previews**

**Mask dan pelacakan**
- **Mask Feather Tool**: lebar feather berbeda di tiap titik tepi mask
- **Track Mask** langsung membuat keyframe Mask Path
- **Warp Stabilizer**, Rolling Shutter Repair, dan Camera-Shake Deblur

**Teks**
- **Gaya berbeda per huruf**: sorot sebagian Source Text, lalu atur di panel **Character**
- Font variabel (termasuk animasi ketebalan per huruf), teks tegak, justify, indent, superscript, small caps, dan panel **Paragraph**

**48 efek baru**, sehingga setiap efek bawaan After Effects punya padanannya: Liquify, Reshape, Smear, Vegas, Card Dance, Foam, Wave World, Inner/Outer Key, Key Cleaner, Match Grain, Detail-preserving Upscale, dan lainnya. Dua paket baru:
- **Immersive Video**: 12 efek untuk video 360 derajat
- **3D Channel**: kedalaman, ID objek, dan Cryptomatte dari OpenEXR

**Cara kerja**
- **Ruang kerja** yang bisa disimpan, dengan tujuh susunan bawaan, dan **pintasan yang bisa diubah** (F1)
- **Proxy**: video berat diganti versi ringan selama bekerja; hasil render tetap memakai aslinya
- **Output Module**: satu render, beberapa format sekaligus
- Quality, Sampling Bicubic, Preserve Underlying Transparency, Auto-trace, dan Update Markers From Source
- Mengubah nilai saat beberapa layer terpilih mengubah semuanya; tahan Ctrl supaya sebanding
- **Hardware Accelerated Decoding** di Preferences, mati pada bawaannya. Coba nyalakan bila video 4K tersendat
- Ctrl+Spasi membuka pencarian perintah dan efek. Shift+Spasi memutar dengan pengaturan pratinjau kedua

Proyek lama terbuka dengan gambar yang sama. Yang masih belum ada ditulis di [docs/11](docs/11-AUDIT-AFTER-EFFECTS.md).

## 1.4.0 (1 Januari 2027)
Fokus: pratinjau dan alur beat yang bekerja seperti di After Effects, dan efek bawaan yang selama ini belum ada.

**Pratinjau**
- **Tidak hilang lagi saat mengedit**: menaruh marker, mengganti nama, label, atau work area tidak membuang frame yang sudah siap. Undo juga memakai lagi frame lama
- **Cache Frames When Idle**: frame dan suara disiapkan sendiri saat Anda berhenti sejenak
- **Panel Preview** (Ctrl+3): rentang putar, titik mulai, Skip, resolusi, Cache Before Playback, dan pengukur suara
- Suara langsung terdengar pada komposisi panjang; **Audio Only** dengan Ctrl+Alt+Spasi; Ctrl+seret playhead untuk mendengar sambil menggeser
- **Snapshot**: Shift+F5 sampai F8 mengambil, tahan F5 sampai F8 untuk membandingkan
- Tombol **`** memperbesar viewer, Alt+1 sampai 4 menampilkan satu kanal

**Beat dan marker**
- **Gelombang suara** tampil di bar layer, dan besar dengan **LL**
- Ketuk `*` atau Ctrl+8 mengikuti lagu yang sedang diputar; pratinjaunya tetap mulus
- Ctrl+klik menghapus marker, ujung durasinya bisa ditarik, dan marker komposisi bersarang ikut menjadi marker layer

**Efek**
- 97 entri baru: 85 efek gambar, 10 efek suara, serta Dropdown Menu dan 3D Point Control. Antara lain Warp, Bezier Warp, Spherize, Calculations, Set Channels, Minimax, Levels (Individual Controls), Auto Levels, Change Color, Leave Color, Equalize, Light Sweep, Radio Waves, Scribble, Write-on, Fractal, Numbers, Timecode, Matte Choker, Linear Color Key, Compressor, dan Gate
- Kategori baru **Text** dan **Utility**

**Pintasan** dicocokkan dengan After Effects, antara lain Enter untuk mengganti nama, Ctrl+Alt+V menempel di waktu sekarang, Alt+Home, Shift+Home, serta tekan dua kali TT, MM, RR, AA, LL, dan SS. Yang berubah: Mark Music Beats kini **Ctrl+Shift+B**, karena Ctrl+Alt+B mengatur work area ke layer terpilih.

**Perbaikan**: komposisi baru dari lagu atau video kini memakai seluruh durasinya sebagai work area.

Perbandingan lengkap, termasuk yang belum ada, di [docs/11](docs/11-AUDIT-AFTER-EFFECTS.md).

## 1.3.0 (1 Januari 2027)
Fokus: pratinjau video yang benar-benar berjalan, marker di penggaris waktu, dan menu yang lengkap.

**Pratinjau video**
- Pemutaran mengikuti waktu sebenarnya. Dulu pratinjau bisa berhenti selamanya begitu memori pratinjau penuh; sekarang frame yang terlambat dilewati dan videonya tetap jalan
- **Panel Footage**: klik dua kali video, gambar, atau suara di panel Project untuk memutarnya tanpa membuat komposisi. Ada Set In, Set Out, Add to Comp, dan New Composition
- Video dibaca pada ukuran yang diperlukan pratinjau saja, jadi 1080p dan 4K jauh lebih ringan diputar
- **Play Every Frame** untuk memeriksa tiap frame walau lebih lambat

**Marker**
- Marker di penggaris waktu kini berbentuk perisai besar yang bisa digeser, diberi komentar, warna, dan durasi
- Tombol **\*** di papan angka atau **Ctrl+8** menambah marker. **Shift+0** sampai **Shift+9** menaruh marker bernomor; angkanya saja melompat ke sana
- Klik dua kali membuka Marker Settings. Klik kanan: hapus satu, hapus semua, kunci. Alt+seret mengatur durasi

**Menu**
- Menu yang panjang dulu terpotong sehingga sebagian perintahnya tidak tampak. Sekarang tampil utuh
- Hampir 100 perintah baru, antara lain Collect Files, Interpret Footage, Replace Footage, Increment and Save, History, Lift dan Extract Work Area, Switches, Mask, Auto-Orient, Time Stretch, Freeze Frame, Guide Layer, Blending Mode, Track Matte, Layer Styles, Create Shapes/Masks from Text, Keyframe Velocity, Animate Text, Exponential Scale, Go to Time, Resolution, dan Composition Flowchart
- **Penggaris dan garis bantu** di viewer, dengan perekatan ke garis bantu dan grid
- Panel **Info** menampilkan koordinat dan warna di bawah kursor
- Menekan **U** dua kali menampilkan properti yang diubah, **E** dua kali menampilkan yang punya ekspresi
- Efek baru **Inner Shadow** dan **Inner Glow**

**Pintasan yang berubah** supaya sama dengan After Effects: Light **Ctrl+Alt+Shift+L**, Camera **Ctrl+Alt+Shift+C**, Null Object **Ctrl+Alt+Shift+Y**. Create Alternate Formats kini tanpa pintasan karena **Ctrl+Alt+K** dipakai Keyframe Interpolation.

## 1.2.0 (1 Januari 2027)
Fokus: ekspresi yang hampir lengkap, memilih beberapa objek, dan proyek After Effects yang terbuka lebih utuh.

**Ekspresi**
- **sourceRectAtTime** kini mengukur teks dan shape yang sebenarnya, jadi kotak latar bisa mengikuti panjang teks
- **Gaya teks dari ekspresi**: `style.setFontSize(80).setFillColor([1, 0, 0]).setText("Halo")`
- **Path dari ekspresi**: `createPath`, `points`, `inTangents`, `outTangents`, `pointOnPath`, `tangentOnPath`, `normalOnPath`
- **Per huruf**: `textIndex`, `textTotal`, dan `selectorValue` di Amount pada animator teks
- **Lainnya**: `fromComp`, `fromWorld`, `smooth`, `temporalWiggle`, `loopOutDuration`, `propertyGroup`, `footage`, `hexToRgb`, dan angka berpemisah ribuan lewat `toLocaleString("id-ID")`
- **Sintaks JavaScript modern**: `switch`, `do`, pola regex, `...`, `?.`, bongkar larik dan objek, `sort`, `find`, `Object`, `JSON`
- `posterizeTime` kini memengaruhi seluruh ekspresi seperti di After Effects. Ekspresi lama yang memakainya bisa tampak berbeda

**Seleksi**
- **Object Box** di Roto Brush: seret kotak mengelilingi sebuah benda untuk memilihnya, lalu ulangi untuk benda lain
- **Detailed (Faster)** di Remove Background: dua kali lebih cepat daripada Detailed, dengan celah halus sedikit berkurang

**Impor After Effects**
- **Collapse Transformations**, teks berkotak yang membungkus baris, dan selektor ekspresi ikut terbawa
- Efek bawaan yang namanya sama, misalnya Wave Warp dan Fractal Noise, dipasang menurut nama kendalinya. Kendali yang tidak ikut disebutkan satu per satu
- Layer Style Drop Shadow, Stroke, dan Color Overlay menjadi efek

**Komposisi dan teks**
- Sakelar **Collapse Transformations** pada komposisi bersarang: isi tetap tajam saat diperbesar, tidak terpotong bingkai, dan layer 3D di dalamnya menyatu dengan adegan luar
- **Wrap** pada layer teks memotong baris di lebar yang dipilih

**Proyek besar**
- Berkas proyek lima kali lebih kecil dan tersimpan tiga kali lebih cepat. Versi 1.0 dan 1.1 tetap bisa membukanya

## 1.1.0 (1 Januari 2027)
Fokus: membawa pekerjaan dari After Effects, warna standar studio, seleksi yang lebih teliti, dan kecepatan.

**Membuka proyek After Effects**
- **File > Import > After Effects Project** membaca `.aep` dan `.aepx`: komposisi, layer, transform, keyframe beserta easing, mask, shape, teks, kamera, cahaya, track matte, time remap, dan footage
- Efek bawaan After Effects yang punya padanan ikut terpasang. Yang tidak punya padanan, termasuk plugin komersial, disebutkan di jendela setelah impor
- Belum diuji pada banyak proyek nyata. Bila hasilnya keliru, kirimkan berkasnya lewat halaman Issues

**Warna**
- Tampilan **ACES 1.3** dan **ACES 2.0** di Project Settings
- **OpenColorIO**: pakai berkas `.ocio` milik studio sebagai tampilan proyek, atau per layer lewat efek **OpenColorIO Transform**
- Tampilan HDR dan CLF belum didukung

**Seleksi**
- **Detailed AI Model** untuk Remove Background dan Select Subject: tepi jauh lebih rapi, tetapi beberapa detik per frame. Unduh sekali (170 MB) lewat Effect > Download Detailed AI Model. Proyek lama tetap memakai model cepat

**Kecepatan**
- Outline, Long Shadow, Oil Paint, Cartoon, Shutter Streak, Smart Blur, dan Energy Outline dihitung di GPU, kini 122 dari 224 efek
- Tanpa kartu grafis, Outline, Long Shadow, Oil Paint, Cartoon, dan Shutter Streak 5 sampai 15 kali lebih cepat. Directional Blur, Camera Lens Blur, dan Depth of Field 12 sampai 15 kali lebih cepat pada layer yang sebagian besar kosong, seperti teks dan shape
- **Help > Measure Performance** mengukur kecepatan komputer Anda dan menyalin laporannya
- Serat cat pada Oil Paint bisa bergeser sangat tipis dibanding 1.0; efek lain tidak berubah

## 1.0.0 (31 Desember 2026)
Versi stabil pertama. Format proyek dibekukan: proyek dari versi mana pun tetap terbuka di seluruh seri 1.x.

**Warna**
- **Project Settings (Color)**: penggabungan layer dalam cahaya linear, 32-bit di atas putih, dan tampilan ACES Filmic atau Soft Highlights. Proyek lama tidak berubah kecuali Anda mengaktifkannya
- Impor dan ekspor **OpenEXR**, PNG 16-bit, dan H.265 10-bit
- **Export Look as LUT** menyimpan warna sebuah layer sebagai `.cube`

**Seleksi dan pembersihan**
- **Remove Background** membuang latar tanpa green screen, dan **Select Subject** memulai Roto Brush tanpa mencoret. Keduanya memakai model AI yang berjalan di komputer Anda, tanpa internet
- **Content-Aware Fill** mengisi bekas objek dengan latar dari frame lain
- **Track Target** membuat Clone Patch mengikuti gerakan gambar

**Teks dan ekspresi**
- Efek ketik dengan kursor, huruf teracak, putaran X dan Y per huruf, dan 10 preset teks baru
- `sampleImage` di ekspresi

**Kecepatan**
- 26 efek lagi dihitung di GPU, kini 115 dari 223. Penggabungan linear juga berjalan di GPU

**Keamanan data**
- **Previous Versions** menyimpan 20 versi terakhir tiap proyek
- Tiap jendela punya salinan otomatis sendiri, dan pemulihan juga ditawarkan saat aplikasi dibuka lewat berkas proyek
- Berkas proyek yang rusak dibuka dari simpanan terakhir yang masih utuh
- Nilai kendali dari ekspresi dijaga di batasnya, sehingga angka yang terlalu besar tidak lagi menggantungkan render

## 0.18.0 (30 Desember 2026)
Fokus: menutup selisih dengan plugin After Effects yang paling banyak dipakai.
- **Compositing Options**: klik kanan efek apa pun untuk membatasinya dengan mask, layer matte, atau opasitas
- **Input Transform** membuka footage S-Log3, LogC3, LogC4, V-Log, C-Log3, dan HLG. Look Designer kini punya lima tahap, dan titik alatnya bisa digeser langsung di pratinjau
- **Twitch**: Convert to Keyframes mengubah hentakan otomatis menjadi keyframe yang bisa diatur satu per satu
- **Partikel**: ledakan sekali, arah cakram, dua arah, dan ke dalam, aliran fluida, bayangan antarpartikel, serta permukaan model 3D sebagai sumber. **Swarm** membuat kawanan burung atau ikan
- **Adegan 3D**: benda saling memantulkan, bahan tembus cahaya, bahan kawat, dan urutan model OBJ bernomor
- **Motion Retime**: mask sebagai garis pemandu, dan vektor gerak dari layer lain
- **Efek baru lainnya**: Hologram, HUD Elements, Symbol Mosaic, Light Wrap, Clone Patch, Unmultiply Black, Muzzle Flash
- 39 preset baru, termasuk 16 flare
- 19 efek lagi dihitung di GPU, terutama alat warna Look Designer

## 0.17.0 (30 Desember 2026)
Fokus: plugin.
- **Manage Plugins** baru dengan tiga tab. **Included** menampilkan semua efek bawaan dalam 15 paket beserta pratinjaunya, dimulai dari delapan paket yang alurnya mengikuti Magic Bullet Looks, Twitch, Trapcode, Optical Flares, Element 3D, Twixtor, Sapphire, dan Continuum. Paket yang tidak dipakai bisa disembunyikan
- **Buat plugin sendiri**: Effect > Create Plugin from Layer menyimpan rangkaian efek menjadi satu efek baru dengan kendali pilihan Anda. Hasilnya muncul di menu Effect dan bisa disunting lagi
- **Bagikan**: paket plugin berupa satu berkas `.bmplugin`. Penerima memasangnya lewat Add Plugin, menyeretnya ke jendela, atau klik dua kali. Isinya tanpa kode program
- **Pixel Formula**: tulis efek dengan rumus per piksel, lengkap dengan contoh, daftar fungsi, dan pesan kesalahan
- **Add Plugin** juga menyalin plugin OpenFX ke folder yang benar

## 0.16.0 (30 Desember 2026)
Fokus: alur kerja delapan plugin yang paling banyak dipakai. 59 efek baru (kini 210) dan 356 preset bergambar.

**Satu jendela untuk merancang**
- **Look Designer** (Effect Stack): 52 look bergambar yang ditampilkan di atas gambar Anda sendiri, laci alat menurut tahap (Selective, Camera, Film, Color), rantai alat di bawah yang bisa diseret, scope (RGB parade, waveform, vektor warna, histogram), dan garis pembanding sebelum/sesudah
- **Flare Designer**: 36 preset, 5 elemen baru (glint, spikes, shimmer, kaustik, orbs), hingga lima sumber cahaya, dan pemicu dinamis yang menguatkan elemen saat cahaya mendekati tepi atau tengah
- **Particle Designer**: 33 preset, banyak sistem dalam satu efek, dan partikel anak yang lahir di sepanjang jejak, saat induknya mati, atau saat memantul. Ukuran, opacity, dan warna bisa digambar sebagai kurva dan gradien sepanjang umur
- **Scene Setup** untuk layer 3D: banyak objek dalam lima grup, model dari berkas, teks dan shape yang ditebalkan, 21 bahan, penggandaan per grup, dan pratinjau yang bisa diputar. Mulai dari Layer > New 3D Shape > 3D Scene
- **Browse Presets** pada setiap efek yang punya preset, lengkap dengan pencarian, kelompok, dan favorit. Cancel mengembalikan semuanya

**Efek yang diperdalam**
- **Twitch**: enam operator (Blur, Color, Light, Scale, Slide, Time) dengan sakelar, kecepatan, dan benih acak masing-masing
- **Motion Retime**: hingga delapan titik pemandu untuk gerakan yang terlalu jauh untuk ditebak, tiga matte depan, sumber gerak pengganti, serta tampilan vektor gerak dan keyakinan
- **3D Environment**: pantulan Studio, Daylight, Sunset, dan Neon City tanpa perlu layer panorama
- **Color Grade** memakai roda warna

**Efek baru**
- Kamera dan film: Graduated Filter, Spot Exposure, Optical Diffusion, Edge Softness, Tilt-Shift, Haze, Anamorphic Streak, Shutter Streak, Halation, Bleach Bypass, Vintage Color Process, Film Curve, Film Damage, 4-Way Color, Selective Color, dan lainnya
- Pembangkit: Caustics, Star Field, Aurora, Cloud Sky, Fire, Bokeh Lights, Sparkles, Flashbulbs, 3D Stroke, 3D Surface, Volumetric Lights, Sky Dome, dan lainnya
- Gaya: Sketch, Etching, Oil Paint, Cartoon, Prism Lens, Glass Relief, Spectral Glow, Dark Glow, Pixel Mosh, Compression Damage, dan lainnya
- Distorsi dan transisi: Rain on Lens, Infinite Zoom, Magnifier, Page Turn, Sphere Wrap, Pattern Wipe, Effect Dissolve, dan lainnya

Efek baru ini dihitung di CPU; yang paling berat adalah Pixel Mosh.

## 0.15.0 (30 Desember 2026)
Fokus: menyusun efek sendiri, objek 3D, dan GPU.
- **Flare Designer**: susun flare dari 9 jenis elemen (cahaya inti, goresan, sinar, duri, cincin, busur pelangi, rantai iris, iris tunggal, gambar sendiri). Tiap elemen punya pengaturan sendiri, urutannya bisa diseret, cahayanya bisa digeser langsung di pratinjau, dan hasilnya bisa disimpan sebagai preset. Mulai dari 10 gaya bawaan
- **Effect Stack**: gabungkan banyak efek menjadi satu dengan satu pengatur kekuatan. Ada 8 resep awal dan perancang yang sama
- **Impor OBJ dan STL**, termasuk warna dan tekstur dari MTL
- **3D Ambient Occlusion** menggelapkan celah dan sudut benda 3D. **3D Part Transform** memindah, memutar, atau menyembunyikan satu bagian model
- **Motion Retime dengan matte**: gerakan objek depan dan latar dihitung terpisah, jadi tepi objek cepat tidak ikut menyeret latar
- **GPU** kini juga mengerjakan Particle Studio, Flare Studio, Star Glow, Edge Rays, Light Leak, Film Look, Deep Glow, Twitch, dan benda 3D termasuk bayangannya. Aplikasi memilih GPU atau CPU menurut yang lebih cepat
- Perbaikan: tepi objek di viewer tidak lagi bergaris terang saat gambar diperkecil, dan klik ganda pada item pertama di panel Project tidak lagi mengenai tombol lain

## 0.14.0 (29 Desember 2026)
Fokus: efek kelas studio. 46 efek baru dan 37 preset baru, semuanya bawaan. Jumlah efek menjadi 147, preset menjadi 207.

**Efek unggulan**
- **Particle Studio**: partikel 3D di kamera komposisi. Lahir dari titik, kotak, bola, cincin, atau isi layer; gravitasi, angin, hambatan udara, turbulensi, pantulan lantai; jejak, asap, sprite dari layer, dan motion blur
- **Flare Studio**: 10 gaya flare lensa dengan cahaya inti, goresan anamorfik, sinar, cincin, pantulan iris, dan debu lensa. Bisa menempel pada layer Light 3D dan tertutup oleh layer lain
- **Motion Retime**: percepat atau perlambat dengan gambar antara yang dihitung dari gerakan. Kecepatannya bisa dianimasikan
- **3D Replicator, 3D Deform, 3D Environment** untuk benda 3D: gandakan menjadi grid, cincin, bola, spiral, atau sebaran; puntir, lengkungkan, gelombangkan, pecahkan; pantulan dari layer panorama
- **Film Look** kini punya 24 gaya, ditambah exposure, diffusion, goresan anamorfik, bocoran cahaya, tepi lembut, dan aberasi warna
- **Twitch** bisa mengikuti marker komposisi (misalnya hasil Mark Music Beats), ditambah lompatan waktu dan warna
- **Star Glow, Edge Rays, Spectral Warp, Light Leak, Light Transition, Skin Retouch**

**Efek kreatif**
- **Cahaya dan gaya**: Deep Glow, Energy Outline, Film Look, Soft Shadow, Luminance Color, Clarity & Dehaze
- **Glitch dan retro**: Pixel Sorter, Block Glitch, Twitch, Dither (6 pola, 6 palet), Recursive Mosaic, Low Poly, Contour Lines
- **Kabur**: Depth of Field dengan peta kedalaman, Vector Motion Blur dari gerakan gambar, Split Blur
- **Distorsi dan waktu**: Heat Haze, Pixel Stretch, Bend, Slice, Cylinder Wrap, Time Displacement, Seamless Loop
- **Pembangkit**: Node Network, Particle Grid, Wave Lines, Nebula, Slime Mold, Free Gradient, Line Chart
- **Koreksi**: Color Match, Flicker Removal, Color Range
- **Transisi**: Motion Transition (zoom, whip, putar)
- **Layer > Time > Synchronize Layers by Audio** menyelaraskan rekaman kamera dan mikrofon dari suaranya
- Perbaikan: Echo pada layer teks dan shape kini jatuh di tempat yang benar

## 0.13.0 (29 Desember 2026)
- **Pembaruan otomatis**: versi baru dicari saat aplikasi dibuka dan tiap 6 jam, diunduh di latar belakang, lalu dipasang saat aplikasi ditutup. Tombol **Restart to Update** memasangnya langsung dan membuka lagi proyek yang tadi terbuka
- Installer hanya dijalankan bila sidik jari SHA-256-nya cocok dengan yang ada di halaman rilis
- Help > Check for Updates dan Help > What's New; bisa dimatikan di Edit > Preferences > Updates
- `bernka-motion --perbarui` memperbarui dari baris perintah

## 0.12.0 (29 Desember 2026)
Fokus: plugin.
- **Plugin OpenFX**: efek dari plugin yang terpasang muncul di menu Effect dan panel Effects & Presets, dengan parameter, keyframe, ekspresi, dan layer tambahan (misalnya Merge dan Matte)
- Plugin berjalan di program terpisah (`bernka-ofx`). Bila plugin rusak atau macet, efeknya dilewati, pesannya ditampilkan, dan aplikasi tetap terbuka
- Effect > Manage Plugins: daftar plugin, alasan yang dilewati, pindai ulang, dan folder plugin sendiri tanpa hak admin
- Proyek yang memakai plugin tetap bisa dibuka di komputer tanpa plugin itu; pengaturannya tidak hilang
- `bernka-render` juga menjalankan plugin

## 0.11.0
Fokus: template dan 3D.
- **Template sendiri** (`.bmtemplate`): simpan komposisi beserta medianya, tentukan teks dan media yang boleh diganti, bagikan sebagai satu berkas, impor dengan menyeretnya ke jendela
- **Bentuk 3D**: bola, kubus, silinder, kerucut, torus, kapsul, bidang; dengan warna, tekstur dari layer lain, metalik, kekasaran, dan emisi
- **Teks dan shape 3D**: Geometry Options pada layer 3D memberi ketebalan, bevel, dan warna sisi
- Preset bawaan bertambah dari 63 menjadi 170
- Format proyek 4; proyek lama tetap terbuka, proyek baru butuh versi 0.11 ke atas

## 0.10.0
Fokus: efek.
- **12 efek baru**: Color Grade, Colorama, Mesh Warp, Stroke, Roughen Edges, Lightning, Shatter, Card Wipe, Remove Grain, serta efek suara EQ, Delay, dan Reverb
- **Preset sendiri** (`.bmpreset`): Animation > Save Animation Preset, muncul di My Presets dan bisa dibagikan

## 0.9.1 (29 Desember 2026)
Perbaikan GPU di Windows, ditemukan lewat uji pertama di DirectX 12.
- Aplikasi tidak lagi bermasalah bila kartu grafis terputus di tengah render; pekerjaan dilanjutkan CPU
- Efek Curves dan kunci warna (`fx.chroma`) kini berjalan di DirectX 12; sebelumnya mematikan GPU sampai aplikasi dibuka lagi
- Pratinjau dan ekspor yang berjalan bersamaan tidak lagi memutus kartu grafis

## 0.9.0 (29 Desember 2026)
Fokus: ruang 3D.
- **Model 3D**: impor `.glb` dan `.gltf` dengan tekstur, bahan PBR, transparansi, dan animasi tulang. Tanpa cahaya, model memakai pencahayaan studio bawaan
- **Bayangan**: Casts Shadows, Shadow Darkness, dan Shadow Diffusion pada cahaya; Casts Shadows (Off, On, Only), Accepts Shadows, dan Light Transmission di Material Options
- **Layer 3D yang berpotongan** kini terpotong di garis pertemuannya, tidak lagi saling menimpa
- Urutan layer 3D dihitung dari letak bidangnya, bukan hanya titik tengahnya
- Format proyek 3; proyek lama tetap terbuka, proyek baru butuh versi 0.9 ke atas

## 0.8.0
Fokus: impor.
- **SVG** menjadi komposisi berisi shape layer yang bisa disunting: isian, garis, gradien, mask, grup
- **PSD dan PSB berlapis** menjadi komposisi: grup, mode blend, opasitas, mask, clipping mask, dan shape vektor. 8, 16, dan 32 bit; RGB, Grayscale, CMYK, Lab, Indexed
- Bagian yang tidak bisa dibawa (misalnya Layer Style dan adjustment layer Photoshop) disebutkan setelah impor

## 0.7.0
Fokus: animasi.
- Gagang lintasan bisa ditarik langsung di viewer; Spatial Interpolation Linear, Bezier, dan Auto Bezier
- Rove Across Time dan Separate Dimensions
- Merge Paths, Offset Paths, Round Corners, Gradient Stroke, dan gradien banyak warna
- Frame Blending: Frame Mix dan Pixel Motion (membuat frame antara dari gerakan gambar)

## 0.6.0
Fokus: kecepatan.
- Render CPU sekitar 1,8 kali lebih cepat pada proyek contoh 1080p
- **GPU** (DirectX 12 atau Vulkan) untuk transformasi, blend, matte, dan 60 efek. Kartu grafis diperiksa saat mulai: bila hasilnya berbeda dari CPU atau lebih lambat, aplikasi memakai CPU
- **Cache disk**: frame yang sudah dihitung tetap ada setelah aplikasi ditutup, ditandai biru di timeline
- `bernka-render --cpu` untuk mematikan GPU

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
