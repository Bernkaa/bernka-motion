# Panduan singkat

## Alur dasar
1. **Ctrl+N** membuat komposisi. **Ctrl+I** mengimpor media, atau seret berkas ke jendela.
2. Klik dua kali item di Project untuk memasukkannya ke komposisi.
3. Klik ikon jam di samping properti untuk mulai menganimasikan. Pindahkan playhead, ubah nilai, keyframe dibuat otomatis.
4. Pilih keyframe lalu **F9** untuk easing. **Shift+F3** membuka graph editor.
5. **Spasi** memutar pratinjau. Garis hijau di penggaris menandai frame yang siap.
6. **Ctrl+M** menambahkan ke Render Queue.

**F1** menampilkan semua pintasan. **Ctrl+Shift+P** mencari perintah dan efek.

## Memutar video
- **Spasi** memutar komposisi. Klik dua kali video di panel Project untuk memutarnya sendiri di panel Footage.
- Angka di bawah viewer, misalnya `28 / 30 fps`, menunjukkan gambar yang sempat tampil. Bila rendah, pilih **1/2** atau **1/4** di sebelah zoom. Hasil render tidak terpengaruh.
- **Composition > Preview > Play Every Frame** menampilkan semua frame walau lebih lambat.

- **Ctrl+3** membuka panel Preview. Nyalakan **Cache Before Playback** bila ingin pemutaran mulus sejak frame pertama.
- Frame juga disiapkan sendiri saat Anda berhenti sejenak; garis hijau di penggaris menunjukkan yang sudah siap.
- **Shift+F5** mengambil snapshot, tahan **F5** untuk membandingkan.

## Marker
- **\*** di papan angka atau **Ctrl+8** menambah marker pada waktu sekarang: di layer yang dipilih, atau di komposisi bila tidak ada yang dipilih.
- **Shift+angka** menaruh marker bernomor, angkanya saja melompat ke sana.
- Seret untuk menggeser, **Alt+seret** untuk durasi, klik dua kali untuk komentar dan warna, klik kanan untuk menghapus.

## Garis bantu
**Ctrl+R** menampilkan penggaris. Tarik dari penggaris untuk membuat garis bantu; kembalikan ke penggaris untuk membuangnya. Layer merekat saat digeser; tahan **Ctrl** untuk mematikannya sementara.

## Alat gambar
Rectangle, Ellipse, Star, dan Pen Tool membuat **mask** bila satu layer solid, media, atau teks sedang terpilih. Bila tidak ada yang terpilih, alat itu membuat **shape layer** baru. Batalkan pilihan dengan **Ctrl+Shift+A**.

Dengan Pen Tool: klik menambah titik, seret membuat lengkung, klik titik pertama menutup path, **Enter** selesai.

## 3D
Nyalakan ikon kubus pada layer, lalu tambah kamera (**Ctrl+Alt+Shift+C**). Tekan **C** untuk berganti alat orbit, geser, dan maju-mundur. Layer 3D terkena cahaya begitu ada layer Light. Layer yang saling menembus terpotong di garis pertemuannya.

**Model 3D.** Impor berkas `.glb` atau `.gltf` seperti media lain, lalu seret ke timeline. Animasi di dalamnya berjalan otomatis dan berulang. Model menerima efek di kategori 3D Objects, tetapi tidak efek lain dan mask secara langsung; pakai **Layer > Pre-compose** dulu.

**Model 3D.** Impor berkas glTF, GLB, OBJ, atau STL seperti media lain, lalu aktifkan 3D Layer. Tambah **3D Ambient Occlusion** supaya celah dan sudutnya lebih gelap, atau **3D Part Transform** untuk menggerakkan satu bagian.

**Bentuk 3D.** Layer > New 3D Shape. Warna, Metallic, Roughness, dan Texture Layer ada di panel Properties.

**Teks dan shape 3D.** Pilih **3D Text** di menu yang sama, atau nyalakan ikon kubus pada layer teks atau shape lalu isi **Geometry Options > Extrusion Depth**. Bevel Depth menghaluskan tepinya, Side Color membedakan warna sisinya. Tanpa cahaya, benda memakai pencahayaan studio bawaan.

**Bayangan** butuh dua sakelar, sama seperti di After Effects:
1. Pada layer cahaya: **Casts Shadows**. Shadow Diffusion melembutkan tepinya. Cahaya Ambient tidak punya bayangan.
2. Pada layer yang menghalangi: **Material Options > Casts Shadows**. Pilihan Only menyembunyikan layernya dan menyisakan bayangannya.

## Menggambar di atas video
**Brush**, **Clone Stamp**, dan **Eraser** ada di bilah alat; Ctrl+B berganti di antaranya. Pilih satu layer, lalu coret langsung di viewer.
- Ctrl + seret menyamping mengubah ukuran kuas, naik turun mengubah kekerasan tepinya.
- **Duration**: Constant tampil terus, Write On menulis seiring waktu mengikuti kecepatan tangan, Single Frame hanya di frame ini.
- **Clone Stamp**: Alt + klik memasang sumber, lalu coret di tujuan. Lock Source Time selalu menyalin dari frame sumbernya.
- Tiap coretan tersimpan di efek Paint. Pilih coretannya di Effect Controls untuk membentuk ulang titiknya atau menganimasikannya.

**Liquify** (Distort) memakai kuas yang sama: Warp, Twirl, Pucker, Bloat, Shift Pixels, dan Reconstruction.

## Merekam dan merapikan gerak
- Animation > Keyframe Assistant > **Motion Sketch**: tekan Start Capture, lalu seret di viewer. Lintasan tangan menjadi keyframe Position.
- **Smoother** membuang keyframe yang tidak perlu, **Wiggler** menambah keyframe acak, **Mask Interpolation** menghubungkan dua bentuk mask yang jumlah titiknya berbeda.
- Di Graph Editor tekan **Speed Graph**, lalu tarik titiknya naik turun untuk kecepatan dan gagangnya ke samping untuk pengaruh. Tahan Alt untuk mengatur satu sisi saja.

## Tampilan 3D dan beberapa viewer
Di bawah viewer, pilih tampilan (Active Camera, Front, Top, Custom View) dan susunannya (1, 2, atau 4). Klik sebuah petak untuk mengaktifkannya.
- Panah merah, hijau, dan biru menggeser layer 3D sepanjang satu sumbu. Dengan Rotation Tool, cincinnya memutar. View > 3D Axis memilih sumbu Local, World, atau View.
- Alat kamera (C) menggeser, mendekatkan, dan memutar tampilan tanpa mengubah kamera Anda.
- View > Look at All Layers membingkai semuanya.
- Layer 2D tidak tampil di sini, karena tidak punya letak di ruang 3D.

Layer > **Open Layer** membuka satu layer sendirian. **Region of Interest** membatasi daerah yang terlihat; Composition > Crop Comp to Region of Interest memotong komposisinya.

## Feather dan pelacakan mask
- **Mask Feather Tool**: klik tepi mask, lalu seret keluar atau ke dalam. Tiap titik punya lebar sendiri. Alt + klik menghapus titik.
- Animation > **Track Mask**: mask mendapat keyframe di tiap frame dan mengikuti objeknya. Pilihan kedua menganalisis untuk Insert Layer, Corner Pin, atau Stabilize.
- **Warp Stabilizer** ada di Window > Tracker. Putaran pertama lebih lambat karena geraknya dianalisis.

## Teks dengan beberapa gaya
Sorot sebagian huruf di Source Text, lalu buka Window > **Character**. Judul panelnya menyebutkan huruf yang sedang diatur. Tanpa sorotan, pengaturannya berlaku untuk seluruh teks. Gaya ikut bergeser saat teksnya diketik ulang.

Font variabel punya kendali ketebalan di panel yang sama, dan animator teks punya Font Weight untuk menganimasikannya huruf demi huruf. Window > **Paragraph** berisi justify, indent, jarak paragraf, dan teks tegak. Justify memerlukan Wrap Width.

## Video 360 dan OpenEXR
Kategori **Immersive Video** bekerja pada video equirectangular 2:1 dan menyambung di tepi serta kutubnya. Kategori **3D Channel** membaca kanal tambahan OpenEXR. Di Cryptomatte, tulis nama objeknya atau nyalakan Pick From Point.

## Menyusun panel
Seret nama panel ke tepi panel lain untuk membaginya, atau ke tengahnya untuk menumpuk sebagai tab. Lepaskan sambil menahan Ctrl supaya panelnya mengambang. Composition dan Timeline tidak punya deret tab; seret pegangan titik-titik di pojok kanan atasnya.

Klik kanan nama panel untuk Close Panel, Undock Panel, Move to Separate Window, dan Maximize Panel. Panel yang ditutup dibuka lagi dari menu Window. Bila susunannya berantakan, pilih Window > Workspace > Reset Workspace to Saved Layout.

## Skrip
File > Scripts > Run Script File menjalankan berkas `.jsx` atau `.js`. Install Script File menyalinnya ke menu supaya tinggal diklik. Untuk menulis sendiri, buka Script Editor (Ctrl+Alt+F11); tombol Samples memuat contoh yang bisa diubah.

```js
var comp = app.project.activeItem;
app.beginUndoGroup("Judul");
var t = comp.layers.addText("Halo");
var p = t.property("Position");
p.setValueAtTime(0, [0, 540]);
p.setValueAtTime(1, [960, 540]);
p.setTemporalEaseAtKey(2, [new KeyframeEase(0, 80)]);
app.endUndoGroup();
```

Yang didukung: `app.project`, `items`, `CompItem`, `layers`, `property` dengan nama tampilan maupun nama internal (`ADBE ...`), keyframe dan ease, ekspresi, efek, mask, shape, teks, marker, `renderQueue.items.add`, `File` untuk membaca, dan jendela ScriptUI.

Yang belum: skrip terkunci `.jsxbin`, `app.executeCommand`, `#include`, `system.callSystem`, soket, preset `.ffx`, gambar di dalam jendela, dan panel yang menempel di susunan panel. Skrip yang memakainya berhenti dengan pesan yang menyebut nama dan barisnya; Ctrl+Z membatalkan yang sudah dikerjakan.

Skrip bisa membaca berkas Anda, jadi jalankan hanya yang Anda percayai. Menulis berkas dikunci sampai Anda menyalakan Preferences > Scripting > Allow Scripts to Write Files.

## Memotong video menurut adegan
Pilih layer video, lalu Layer > Scene Edit Detection. Naikkan Sensitivity bila ada potongan yang terlewat, turunkan bila terlalu banyak. Peralihan yang memudar perlahan tidak ikut terdeteksi; yang dicari adalah potongan langsung.

## Mencari layer yang lambat
Klik kanan judul kolom Timeline dan nyalakan Render Time. Buka grup Effects untuk melihat waktu tiap efek. Hijau di bawah 10 ms, jingga di bawah 40 ms, merah lebih lama. Matikan lagi setelah selesai, karena pengukuran sedikit memperlambat pratinjau di kartu grafis.

## Ruang kerja dan pintasan
- Window > **Workspace** berisi sebelas susunan. Atur panel sesuka Anda, lalu Save as New Workspace.
- **F1** membuka daftar pintasan. Klik sebuah pintasan dan tekan tombol barunya. Delete mengosongkan, Reset All mengembalikan semuanya.
- Ctrl+Spasi mencari perintah atau efek lalu langsung memasangnya.

## Proxy dan beberapa keluaran
- File > Proxy > **Create Proxy** membuat versi setengah ukuran dari video yang dipilih. Hasil render selalu memakai video asli.
- Di Render Queue, **Add Output Module** menyimpan format lain dari render yang sama.
- Bila video 4K tersendat, coba Edit > Preferences > **Hardware Accelerated Decoding**.

## Lintasan gerak
Pilih layer yang Position-nya punya keyframe. Titik dan gagangnya tampil di viewer; seret gagang untuk melengkungkan jalur. Klik kanan keyframe untuk **Spatial Interpolation** dan **Rove Across Time**. **Separate Dimensions** memisahkan X, Y, dan Z.

## Gerak lambat yang halus
**Layer > Frame Blending**: Frame Mix mencampur dua frame, Pixel Motion membuat frame antara dari gerakan gambarnya. Pixel Motion lebih halus tetapi jauh lebih lambat dihitung.

## Impor SVG dan Photoshop
Impor `.svg`, `.psd`, atau `.psb` seperti media lain. Hasilnya komposisi dengan layer yang terpisah. Bila ada bagian yang tidak bisa dibawa, pesannya muncul setelah impor. Teks Photoshop masuk sebagai gambar.

## Impor proyek After Effects
**File > Import > After Effects Project** membuka `.aep` atau `.aepx`. Semua komposisinya masuk ke panel Project, siap disunting. Footage dicari di letak aslinya, lalu di sekitar berkas proyek; yang tidak ketemu bisa disambungkan lewat **File > Dependencies > Find Missing Footage**. Setelah impor, sebuah jendela menyebut apa saja yang tidak punya padanan, misalnya efek dari plugin komersial. Berkas aslinya tidak diubah. Periksa hasilnya sebelum dipakai untuk pekerjaan akhir.

## Pembaruan
Versi baru diunduh sendiri di latar belakang dan dipasang saat aplikasi ditutup. Bila tombol **Restart to Update** muncul di kanan atas, klik untuk memasangnya saat itu juga; proyek yang belum disimpan ditanyakan dulu. Periksa kapan saja lewat **Help > Check for Updates**, atau matikan di **Edit > Preferences > Updates**.

Aplikasi hanya menghubungi GitHub, tanpa mengirim data proyek.

## Template dan preset sendiri
**Menyimpan preset:** pilih layer, lalu **Animation > Save Animation Preset**. Efek, animator teks, dan keyframe transform bisa dipilih.

**Menyimpan template:** buka komposisinya, lalu **File > Templates > Save Composition as Template**. Centang teks dan media yang boleh diganti orang lain. Frame yang sedang tampil menjadi gambar pratinjaunya, dan semua medianya ikut dikemas.

Keduanya muncul paling atas di panel Effects & Presets. Klik kanan > **Show in Folder** untuk mengambil berkasnya dan membagikannya. Penerima cukup menyeret berkas itu ke jendela aplikasi. Font tidak ikut dikemas; nama font yang tidak ada akan disebutkan.

## Plugin
**Effect > Manage Plugins** punya tiga tab.

**Included** berisi paket bawaan. Klik paketnya, klik sebuah efek, lalu **Apply to Layer**. Sakelar di kanan nama paket menyembunyikan paket itu dari menu; proyek yang sudah memakainya tetap normal.

**Installed** berisi plugin tambahan. **Add Plugin...** menerima:
- `.bmplugin`, paket buatan pengguna Bernka Motion. Berkas ini juga bisa dipasang dengan menyeretnya ke jendela atau klik dua kali.
- `.ofx`, plugin versi **OpenFX** (sering ditulis "OFX" atau "untuk Resolve, Nuke, Vegas"). Yang memakai installer sendiri tidak perlu Add Plugin; cukup buka ulang aplikasi.

Plugin After Effects (`.aex`) tidak bisa dipakai.

**Create** membuat plugin sendiri dari efek di layer terpilih:
1. Pasang satu atau beberapa efek pada layer dan atur sampai hasilnya pas.
2. Buka **Effect > Create Plugin from Layer**. Centang pengaturan yang boleh diubah pemakai dan beri nama. Dua pengaturan dengan nama yang sama digerakkan satu kendali.
3. Isi nama dan paketnya, lalu **Create Plugin**. Efeknya langsung ada di menu Effect.
4. Untuk membagikannya, tekan **Export...** di tab Installed. Penerima cukup memasang berkas itu. Proyek yang memakai plugin buatan sendiri membutuhkan berkas `.bmplugin`-nya di komputer lain.

Jalan pintas: **Customize as My Plugin** di tab Included memulai dari efek bawaan. **Edit** di tab Installed menguraikan plugin kembali ke layer.

### Pixel Formula
Efek dengan rumus sendiri untuk tiap piksel, ada di Effect > Stylize. Setiap baris berbentuk `nama = rumus`, dan hasilnya dibaca dari `r`, `g`, `b`, `a` dengan nilai 0 sampai 1.
```
// Terang di sekitar Point, gelap di luar
d = len(x - px, y - py) / (s1 * 10)
k = 1 - smoothstep(0.4, 1, d)
r = r * k
g = g * k
b = b * k
```
Slider, Point, dan Color di bawahnya dibaca sebagai `s1` sampai `s6`, `px py`, `c1r c1g c1b`, dan `c2r c2g c2b`. Tombol **Examples** berisi contoh, **Reference** berisi semua nama dan fungsi. Kesalahan penulisan ditunjukkan beserta nomor barisnya.

### Folder plugin
- `%APPDATA%\BernkaMotion\Plugins`, tidak butuh hak admin
- `C:\Program Files\Common Files\OFX\Plugins` (OpenFX)
- folder di variabel `OFX_PLUGIN_PATH` (OpenFX)

Plugin OpenFX berisi kode program. Pasang hanya dari sumber yang Anda percaya: program terpisah melindungi aplikasi dari plugin yang rusak, bukan dari plugin yang berniat jahat.

## Ekspresi
Klik kanan properti, pilih Tambah ekspresi. Hasil dan galat tampil langsung.

```js
wiggle(2, 30)                                       // goyang 2x per detik, 30 px
loopOut("pingpong")                                 // ulangi keyframe bolak-balik
value + time * 90                                   // berputar terus
thisComp.layer("Logo").position.valueAtTime(time - 0.2)   // mengikuti dengan jeda
linear(time, 0, 2, 0, 100)                          // petakan rentang
effect("Slider Control")("Slider")                  // dikendalikan slider
[value[0], thisComp.height / 2]                     // satu sumbu saja
const r = thisComp.layer("Judul").sourceRectAtTime(); [r.width + 40, r.height + 24]   // kotak mengikuti teks
"Rp " + Math.round(time * 1000000).toLocaleString("id-ID")   // penghitung angka
style.setFontSize(40 + time * 10)                   // gaya dari ekspresi Source Text
textIndex / textTotal * 100                         // di Amount animator: berbeda tiap huruf
```

Tersedia: `time value index thisComp thisLayer thisProperty wiggle loopIn loopOut key nearestKey numKeys sampleImage sourceRectAtTime valueAtTime velocityAtTime speedAtTime smooth temporalWiggle linear ease easeIn easeOut clamp random seedRandom gaussRandom noise length add sub mul div normalize lookAt timeToFrames framesToTime toComp fromComp toWorld fromWorld createPath pointOnPath style textIndex footage hexToRgb marker Math JSON Object`, ditambah sintaks JavaScript modern. Belum ada `class`, `Date`, dan gaya untuk sebagian huruf.

## Visual musik
Beri Solid efek **Audio Spectrum**, pilih layer musik pada Audio Layer. Untuk menggerakkan properti lain, pilih layer musik lalu **Animation > Keyframe Assistant > Convert Audio to Keyframes**, dan rujuk slider hasilnya lewat ekspresi.

## Partikel, flare, dan retime
- **Particle Studio** paling mudah dimulai dari preset **Particles:** (Sparks, Smoke, Fire, Snowfall 3D, dan lainnya) pada Solid. Tambahkan layer Camera dan partikelnya ikut ruang 3D. Untuk teks yang buyar menjadi partikel, pilih Emitter Type **Layer** lalu pilih layer teksnya.
- **Flare Studio** dengan Source **3D Lights** menempel pada setiap layer Light. Isi **Obscuration Layer** dengan layer yang boleh menutupi cahaya.
- **Motion Retime** pada klip video: Speed 50 berarti setengah kecepatan. Beri keyframe pada Speed untuk speed ramp. Isi Input Frame Rate dengan fps klip bila berbeda dari komposisi.
- Bila tepi objek yang bergerak cepat tampak menyeret latar, isi **Foreground Matte Layer** di Motion Retime dengan layer berisi bentuk objeknya, misalnya salinan klip yang sudah diberi Roto Brush.
- Bila benda melompat terlalu jauh antarframe, set **Display** ke Source, naikkan **Tracking Points Used**, lalu beri keyframe pada Point 1 supaya mengikuti benda itu di gambar asli. Kembalikan Display ke Retimed Output. **Motion Vectors** dan **Confidence** memperlihatkan bagian yang masih meragukan.
- **3D Replicator** pada 3D Shape, model, atau teks 3D. Animasikan **Reveal** dari 0 ke 100 supaya salinan muncul bergantian.
- **Twitch: Convert to Keyframes** di Effect Controls mengubah hentakan otomatis menjadi keyframe pada **Twitch Now**. Geser, hapus, atau ubah nilainya di timeline.
- **Partikel dari model 3D**: Emitter Type **3D Model Surface**, lalu pilih layer 3D-nya. **Emitter Behavior: Explode** melepas semua partikel sekaligus. **Turbulence Type: Fluid Swirl** membuat aliran seperti asap, dan **Self Shadow** memberi kedalaman.
- **Vektor gerak dari luar**: pilih layernya di **Motion Vector Layer** pada Motion Retime, lalu isi **Vector Displacement** dengan jarak terjauh dalam piksel. Merah berarti ke kanan, abu-abu berarti diam.
- **Twitch** dengan Trigger **Composition Markers** menghentak tepat di marker, misalnya setelah **Ctrl+Shift+B**.

## Warna dan 32-bit
**File > Project Settings (Color)**. **Blend Colors in Linear Light** menggabungkan layer seperti cahaya sungguhan: glow, blur, dan opasitas tampak lebih alami. **Keep Values Above White** mempertahankan cahaya yang lebih terang dari putih, lalu **View Transform** (ACES Filmic atau Soft Highlights) menggulungnya supaya tidak terpotong. Mengaktifkannya pada proyek lama mengubah tampilannya.

Untuk hasil bermutu tinggi, pilih **OpenEXR**, **PNG 16-bit**, atau **H.265 10-bit** di Render Queue. **Effect > Export Look as LUT** menyimpan warna layer terpilih sebagai `.cube` untuk aplikasi lain; efek yang bergantung pada letak piksel dilewati dan disebutkan.

**ACES dan OpenColorIO**: di View Transform pilih **ACES 1.3 SDR** atau **ACES 2.0 SDR**, atau **OpenColorIO Config** lalu pilih berkas `.ocio`, layar, dan tampilannya. Untuk mengubah ruang warna satu layer saja, pasang efek **OpenColorIO Transform**. Tampilan HDR dan berkas CLF belum didukung.

## Menghapus latar dan objek
- **Remove Background** (Effect > Matte) membuang latar tanpa green screen. Paling baik untuk satu objek utama yang jelas.
- **Model AI teliti**: pilih **Effect > Download Detailed AI Model** sekali (170 MB), lalu ubah **AI Model** menjadi **Detailed**, atau **Detailed (Faster)** untuk video. Tepinya jauh lebih rapi, tetapi butuh beberapa detik per frame dan sekitar 900 MB memori.
- **Object Box** di Roto Brush memilih benda yang Anda kurung dengan kotak, walaupun bukan objek utama. Ulangi untuk menambah benda, atau tahan Alt untuk mengurangi. Benda rumit mungkin perlu dirapikan dengan coretan.
- **Select Subject** di Roto Brush memilih objek utama sebagai coretan awal; lanjutkan dengan **Propagate** seperti biasa. Pakai ini bila tepi atau pilihannya perlu dibetulkan.
- **Content-Aware Fill** (Effect > Matte) mengisi bagian yang transparan. Buat mask di sekeliling benda yang ingin dihilangkan, lalu pasang efeknya; mode mask-nya diubah ke **Subtract** otomatis. Beri keyframe pada Mask Path bila bendanya bergerak. Latarnya diambil dari frame lain saat tidak tertutup; yang tidak pernah terlihat disusun dari tekstur sekitarnya.
- **Track Target** di Clone Patch menempelkan tambalan pada gerakan gambar.

## Teks ketik, acak, dan 3D per huruf
Preset teks di Effects & Presets memuat ketikan dengan kursor dan huruf teracak. Pengaturannya ada di layer teks: **Type On**, **Cursor**, dan **Scramble Characters**. Animator **X Rotation** dan **Y Rotation** memutar tiap huruf dengan perspektif.

## Bila sesuatu terputus
Bila aplikasi tidak ditutup normal, salinan otomatisnya ditawarkan saat dibuka lagi. **File > Previous Versions** membuka salah satu dari 20 simpanan terakhir. Berkas proyek yang rusak dibuka dari simpanan terakhir yang masih utuh.

## Membatasi efek dan menyatukan gambar
- **Mask, matte, atau opasitas pada satu efek**: klik kanan nama efek, lalu **Compositing Options**. Setel mode mask ke **None** bila mask itu hanya untuk efeknya.
- **Footage log kamera** (S-Log3, LogC, V-Log, C-Log3): pasang **Input Transform** di paling atas dan pilih kameranya.
- **Light Wrap**: isi **Background Layer** dengan layer latar supaya cahayanya merembes ke tepi objek.
- **Clone Patch** menutup noda dengan bagian gambar lain. Beri keyframe pada Source Point dan Target Point bila gambarnya bergerak.
- **Pantulan antarobjek 3D**: centang **Reflections** di Scene Setup.

## Merancang look, flare, partikel, dan adegan 3D
Tombol di bagian atas efek pada Effect Controls membuka jendela perancang. Kiri berisi preset, tengah pratinjau, kanan pengaturan. **OK** menyimpan, **Cancel** mengembalikan semuanya. Klik bintang pada preset untuk menyimpannya di Favorites.

- **Look** (Effect > Stylize > Effect Stack, lalu **Edit Look**): klik look di kiri. Alatnya muncul di rantai bawah: klik untuk mengatur, seret untuk mengubah urutan, seret keluar untuk membuang, klik mata untuk mematikan. **Tools** menambah alat, **Scopes** menampilkan alat ukur, **Compare** membandingkan sebelum dan sesudah.
- **Flare** (**Flare Options**): preset di Presets, elemen baru di Lens Objects. Klik pratinjau untuk memindahkan cahaya. Klik kanan preset lalu **Combine With Current** untuk menggabungkan dua flare.
- **Partikel** (**Designer**): **Add System** menambah pemancar atau partikel anak. Pilih sistemnya, lalu buka bagian yang ingin diatur dari kartu di bawah.
- **Adegan 3D** (Layer > New 3D Shape > **3D Scene**, atau **Scene Setup** di Properties): tambah objek dari **Models**, pilih objeknya, lalu klik bahan di **Materials**. Klik nama grup untuk menggandakan isinya dengan Particle Replicator. Seret pratinjau untuk memutar, Shift + seret untuk menggeser, gulir untuk mendekat.
- **Efek lain** yang punya preset memakai **Browse Presets**.

## Bila lambat
**Help > Measure Performance** mengukur enam komposisi khas di kartu grafis dan prosesor Anda, lalu menyalin laporannya. Sertakan laporan itu bila melaporkan kelambatan.

Edit > Preferences menunjukkan apakah GPU sedang dipakai dan berapa ruang cache disk. Garis hijau di timeline berarti frame ada di memori, biru berarti ada di disk. Bayangan dengan Shadow Diffusion termasuk yang paling berat; isi 0 selagi menyunting.

Turunkan Resolution di bawah viewer, matikan motion blur komposisi selagi menyunting, atau naikkan memori pratinjau di Edit > Preferences.

## Caption dari subtitle
**Ctrl+Alt+I**, atau seret berkas `.srt`, `.vtt`, `.ass` ke jendela. Waktu per kata diperkirakan dari panjang kata, karena subtitle hanya menyimpan waktu per baris. Geser keyframe Start dan End pada animator bila perlu lebih tepat.

## Mengikuti musik
1. Masukkan lagu. Gelombang suaranya tampil di bar layer; tekan **L** dua kali untuk melihatnya lebih besar.
2. Cara otomatis: **Ctrl+Shift+B** menandai semua beat. Cara manual: **Spasi** untuk memutar, lalu ketuk **\*** atau **Ctrl+8** mengikuti irama.
2. Pasang preset **Beat: Pulse, Shake, Flash, Quarter Turn, Zoom Step** pada layer apa pun.
3. Untuk montase, pilih beberapa klip sesuai urutan, lalu **Animation > Beat > Sequence Layers to Beat**.

## Satu video, banyak ukuran
**Composition > Create Alternate Formats** menyalin komposisi ke 9:16, 4:5, 1:1, atau 16:9 dan menata ulang isinya. Periksa hasilnya; ekspresi yang memuat angka posisi tidak ikut disesuaikan.

## Banyak versi dari CSV
1. **Composition > Batch Render > Save Sample CSV**. Judul kolom adalah nama layer.
2. Isi satu baris per video. Teks mengganti layer teks, nama berkas mengganti foto atau video, `#RRGGBB` mengganti warna solid. Simpan sebagai CSV UTF-8.
3. **Composition > Batch Render > Render Versions from CSV**.

Dari baris perintah: `bernka-render proyek.bmotion --csv data.csv -o hasil`

## Memisahkan objek dari latar (Roto Brush Tool)
1. Pilih layer video, tekan **Alt+W**, lalu coret bagian dalam objek. Coretan tidak perlu rapi.
2. Bagian latar ikut terpilih? Tahan **Alt** dan coret bagian itu.
3. Klik **Propagate**. Hasilnya bisa dibatalkan di tengah jalan tanpa hilang.
4. Putar klipnya. Di frame yang meleset, coret lagi, lalu Propagate lagi. Hanya bagian setelahnya yang dihitung ulang.

5. Ada rambut atau bulu? Pilih **Refine Edge** di bilah atas gambar, lalu sapukan di sepanjang tepinya. Sapuan mengikuti objek di frame lain; tahan **Alt** untuk menghapusnya.

Tepi diatur di Effect Controls: *Refine Edge* untuk rambut dan bulu, *Shift Edge* untuk menyusutkan, *Edge Color Cleanup* untuk membuang sisa warna latar.

## Melenturkan gambar (Puppet Position Pin Tool)
1. Pilih gambar, shape, atau teks, tekan **Ctrl+P**, lalu klik di sendi: bahu, siku, tangan.
2. Geser playhead, lalu seret pin. Keyframe dibuat sendiri.
3. **Ctrl + seret** merekam gerak sambil waktu berjalan.
4. **Starch Pin** menahan kepala atau badan supaya tidak ikut melentur. **Advanced Pin** juga memutar dan memperbesar: tarik lingkarannya atau kotak kecilnya. **Bend Pin** mengikuti pin lain dan hanya diputar, cocok untuk dada atau ekor. *In Front* menentukan bagian mana yang tampil di depan saat bertumpuk.

## Memakai berkas Photoshop dan Illustrator
1. **Ctrl+I**, lalu pilih `.psd`, `.ai`, atau `.pdf`. Setiap layer menjadi layer sendiri di satu komposisi.
2. Layer Style dan adjustment layer bisa diubah di Effect Controls.
3. Untuk mengetik ulang teks Photoshop, pilih layernya lalu **Layer > Create > Convert to Editable Text**. Pasang dulu font aslinya supaya bentuknya sama.

## Satu komposisi, banyak isi (Essential Graphics)
1. Di timeline, klik kanan properti yang ingin diganti-ganti, lalu **Add Property to Essential Graphics**.
2. Pakai komposisi itu di komposisi lain, sebanyak yang diperlukan.
3. Buka **Essential Properties** pada tiap layer dan isi nilainya. Yang belum diubah tetap mengikuti komposisi sumber; klik kanan untuk **Pull** atau **Push**.

## Menempel di layar, papan, atau dinding (Track Mask)
1. Pilih video. Dengan Pen Tool, klik empat sudut permukaannya dan tutup di titik pertama.
2. **Ctrl+Alt+P**, lalu **Analyze**. Permukaan dilacak maju dan mundur dari frame ini.
3. Pilih pemakaiannya: Insert Layer, Create Corner Pin, Apply to Mask, atau Stabilize. Sudut oranye bisa digeser kapan saja.

## Menaruh teks di dalam adegan (Track Camera)
1. Atur work area ke bagian yang dipakai, pilih video, lalu **Ctrl+Alt+M**.
2. Klik titik di permukaan, atau seret kotak di sekitar beberapa titik. Lingkaran oranye menunjukkan kemiringan bidangnya.
3. Pilih Text, Solid, Null, atau Attach Layer untuk layer yang sudah ada.

Paling baik untuk video yang kameranya berpindah, tajam, dan tanpa zoom. Orang atau kendaraan besar yang bergerak sebaiknya ditutup mask Subtract dulu.

## Green screen dan blue screen
Pasang **Effect > Keying > Green Screen Pro**. Biasanya setelan awalnya sudah cukup. Bila belum:

1. Ganti **View** ke *Status*: hitam berarti layar, putih berarti objek, abu-abu berarti tembus. Badan harus putih dan layar harus hitam.
2. Layar masih berbintik: naikkan *Screen Gain* sedikit atau *Noise Cleanup*.
3. Badan berlubang: turunkan *Clip White*, bukan menaikkan Gain, supaya rambut tetap utuh.
4. Rambut pirang tampak oranye: naikkan *Despill Bias*. Masih ada pantulan hijau: turunkan.
5. Rambut terlalu tebal atau tipis: ubah *Hair Detail*. *Screen Shrink/Grow* dipakai paling akhir.

Beri mask kasar di sekeliling orangnya bila lampu, tripod, atau ujung kain terlihat. Rekaman yang tajam, layar yang terang merata, dan codec 4:2:2 ke atas memberi rambut terbaik.
