# Rencana uji

| Lapisan | Lokasi | Yang dijaga |
|---|---|---|
| Unit | `crates/core/src` | Interpolasi, ekspresi, operasi edit, bolak-balik JSON |
| Unit | `crates/render/src` | Energi blur, blend, trim path, pelacak |
| Integrasi | `crates/render/tests` | Geometri tepat piksel, 3D, matte, motion blur, semua efek |
| Pelacakan dan seleksi | `crates/vision`, `crates/render/tests/vfx.rs` | Adegan buatan dengan jawaban pasti: homografi, jalur kamera, alpha objek, bentuk boneka |
| Ujung ke ujung | `crates/media/tests` | Ekspor MP4/WebM/MOV lalu impor lagi, akurat per frame |
| GPU | `crates/render/tests/gpu.rs` | Hasil GPU sama dengan CPU untuk setiap efek, blend, matte, dan 3D; dilewati bila tidak ada adaptor. Di CI Windows Server 2025 berjalan di DirectX 12 perangkat lunak (WARP); WARP di Server 2022 rusak, jadi di sana yang diuji adalah aplikasi tetap selesai saat GPU mati |
| GPU hilang | `crates/render/tests/gpu_hilang.rs` | Perangkat yang diputus di tengah kerja tidak menghentikan render |
| Ruang 3D | `crates/media/tests/ruang.rs` | Perpotongan, letak bayangan, urutan dan bayangan model |
| Benda padat | `crates/media/tests/padat.rs` | Siluet bentuk 3D, celah, kesamaan muka teks 3D dengan teks datar |
| Efek 0.10 | `crates/render/tests/efek_baru.rs` | Respons EQ, waktu delay dan reverb, pembersihan bintik |
| Efek kreatif | `crates/render/tests/efek_kreatif.rs` | Sambungan putaran, arah blur gerak, kedip, warna acuan, terang rata-rata dither, posisi gema teks |
| Plugin | `crates/ofx-host/tests` | Plugin contoh lewat proses terpisah: arah sumbu, frame lain, nilai beranimasi, plugin rusak, plugin tidak terpasang |
| Efek unggulan | `crates/render/tests/unggulan.rs` | Gambar antara Motion Retime terhadap gambar sebenarnya, laju beranimasi, gravitasi dan perspektif partikel, letak dan penghalang flare, jumlah salinan 3D, warna lingkungan, tekstur kulit, hentakan di marker |
| Fitur 0.18 | `crates/render/tests/acuan.rs` | Mask dan matte per efek, Twitch manual, emitter permukaan model, kawanan, urutan OBJ, garis pemandu dan vektor gerak, pantulan, light wrap, tambal klon |
| Warna | `crates/media/tests/warna.rs` | Penggabungan linear, cahaya di atas putih, view transform, EXR dan 16-bit bolak-balik, LUT, cadangan proyek |
| Seleksi dan isian | `crates/render/tests/pintar.rs` | Siluet orang dari model, isian lubang dari frame lain dan dari tekstur |
| Teks dan ekspresi | `crates/media/tests/teks.rs` | Ketikan, acakan huruf, putaran per huruf, `sampleImage` |
| Ketahanan | `crates/media/tests/stabil.rs` | Proyek 0.9.1 sampai 0.18 terbuka tanpa nilai berubah, simpan-buka tanpa selisih, berkas terpotong dan teracak, semua kendali di ujung batasnya, pemulihan sesi, simpan yang gagal |
| Efek 0.16 | `crates/render/tests/baru.rs` | Semua efek baru di ukuran apa pun, preset pustaka di GPU dan CPU, partikel anak, grup adegan, titik pemandu |
| Plugin buatan pengguna | `crates/core/src/plugin.rs`, `crates/render/tests/plugin_sendiri.rs` | Gambar plugin sama dengan efek penyusunnya, berkas rusak ditolak, plugin hilang dilewati, rumus salah tidak menghentikan aplikasi |
| Plugin sungguhan | contoh `coba` di `crates/ofx` | Memindai folder plugin dan merender tiap efek sekali |
| Visual | contoh `lembar_kreatif`, `lembar_3d`, dan `lembar_efek` | Lembar kontak semua efek, diperiksa mata |
| Manual | Daftar di bawah | GUI |

Semua uji otomatis berjalan di CI pada Linux dan Windows. Uji video dilewati bila FFmpeg tidak ada.

## Daftar periksa manual sebelum rilis
- [ ] Pasang di Windows bersih, buka contoh proyek
- [ ] Buat komposisi, solid, mask, teks; simpan, tutup, buka lagi
- [ ] Impor MP4 bersuara, putar, pastikan gambar dan suara sinkron
- [ ] Seret keyframe dan gagang di graph editor, lalu urungkan
- [ ] Render MP4 dan GIF, putar hasilnya
- [ ] Batalkan render di tengah jalan, pastikan tidak ada berkas `.part` tersisa
- [ ] Matikan paksa aplikasi, buka lagi, pulihkan salinan otomatis
- [ ] Tampilan pada skala layar 100%, 150%, 200%

## Rekaman nyata untuk pelacakan
Dijalankan manual karena berkasnya besar: `cargo run --release -p bm-vision --example kamera_nyata -- <video> <awal> <jumlah> <lebar> [pose.txt]` dan `--example roto_nyata`.

| Klip | Pembanding | Hasil 0.4.0 |
|---|---|---|
| TUM fr1/xyz, kamera di tangan, 150 frame | pose sebenarnya | lintasan meleset 0,65%, fokus 0,819 (sebenarnya 0,820) |
| TUM fr1/xyz, 200 frame lain | pose sebenarnya | lintasan meleset 1,40% |
| KITTI 06, kamera di mobil, 80 frame | pose sebenarnya | lintasan meleset 0,06% dari 94 m, fokus 0,632 (sebenarnya 0,577) |
| TUM fr1/rpy, putaran cepat dan buram | - | ditolak dengan pesan jelas |

## Paint, tampilan 3D, teks, dan efek 1.5
| Yang diuji | Hasil |
|---|---|
| Teks: 16 ragam dibandingkan dengan 1.4 | sama persis, piksel demi piksel |
| Semua template dan adegan 3D dibandingkan dengan 1.4 | sama persis; preset yang memakai angka acak bergeser karena benihnya nomor properti |
| Semua efek baru pada klip bergerak | tidak ada yang kosong, tak berhingga, atau tanpa pengaruh |
| Warp Stabilizer pada guncangan 6 piksel antarframe | tersisa paling banyak 1 piksel |
| Cryptomatte: hash nama | cocok dengan nilai rujukan MurmurHash3 |
| Lima proyeksi bola bolak-balik; putar 180 derajat dua kali | kembali ke titik dan gambar semula |
| Lima keluaran dari satu render | frame PNG sama persis dengan render terpisah; satu tujuan yang gagal tidak menahan yang lain |
| Proxy | dipakai di pratinjau, tidak di hasil; berkas yang hilang kembali ke aslinya |
| Feather per titik, Smoother, Wiggler, grafik kecepatan, crop | sesuai perhitungan |

Belum diuji: dekode video di kartu grafis, EXR dari perangkat render sungguhan, dan video 360 sungguhan.

## Pratinjau, beat, dan efek 1.4
| Yang diuji | Hasil |
|---|---|
| Delapan marker diketuk saat lagu 120 BPM diputar | semua tertaruh; 300 dari 300 frame tetap siap, 30 dari 30 gambar per detik |
| Perubahan yang tampak dan yang tidak tampak | hanya yang tampak membuang cache; ekspresi yang membaca marker dihitung sebagai tampak |
| Tujuh transisi baru pada 0%, 50%, dan 100% | utuh, sebagian, dan kosong |
| Gate, Compressor, High-Low Pass, Tone | level keluaran sesuai perhitungan |
| Efek gambar baru pada foto nyata | diperiksa dengan mata satu per satu |
| Semua efek dengan nilai ekstrem | tidak ada yang berhenti |

## Pratinjau, marker, dan menu 1.3
Mesin uji: dua inti, tanpa kartu grafis.

| Yang diuji | Hasil |
|---|---|
| Video 1080p30 dua menit, pratinjau otomatis | waktunya tepat; 28 sampai 31 gambar per detik di jendela 1000x620, 19 sampai 23 di jendela 1600x950 |
| Video yang sama dengan memori pratinjau 150 MB | tetap berjalan; versi sebelumnya berhenti saat memori penuh menurut pembacaan kodenya |
| Video 4K60 | waktunya tetap tepat, 6 sampai 10 gambar per detik yang tampil |
| Guide Layer di render, pratinjau, dan komposisi bersarang | hanya tampak di pratinjau komposisinya sendiri |
| Create Shapes from Text dibanding teks aslinya | tidak ada piksel yang berbeda lebih dari 0,3 |
| Semua pintasan di menu | tidak ada yang bentrok |
| Collect Files dengan nama berkas kembar dan berkas hilang | keduanya tersalin terpisah; yang hilang dilaporkan |

## Ekspresi, seleksi, dan proyek besar 1.2
| Yang diuji | Hasil |
|---|---|
| 6000 ekspresi dari potongan acak | tidak ada yang menghentikan program |
| Collapse Transformations dibanding precomp biasa, CPU dan GPU | selisih rata-rata di bawah 0,4% |
| Object Box pada foto nyata | benda kedua terpilih tanpa objek utama; benda yang kabur terpilih sebagian |
| Detailed (Faster) dibanding Detailed, empat foto | 2,3 dtk dibanding 4,9 dtk; kemiripan 0,90 sampai 1,00 |

Proyek buatan 30 menit, dua inti, tanpa GPU:

| Layer | Simpan | Buka | Frame pratinjau setengah resolusi | Memori puncak |
|---|---|---|---|---|
| 1600 | 56 ms, 21 MB | 83 ms | 52 ms | 1,0 GB |
| 6000 | 220 ms, 80 MB | 297 ms | 188 ms | 1,3 GB |

Proyek dengan banyak video panjang belum diuji.

## Impor, warna, seleksi, dan kecepatan 1.1
| Yang diuji | Hasil |
|---|---|
| 61 tampilan dan 74 ruang warna dari konfigurasi OpenColorIO resmi | cocok dengan pustaka aslinya dalam toleransi uji |
| Impor `.aep`/`.aepx`: berkas buatan dan satu proyek publik | susunan, keyframe, dan gambar benar; `.aep` nyata dari berbagai versi belum diuji |
| Tujuh efek yang dipindah ke GPU | dibandingkan dengan CPU lewat uji yang sama seperti efek lain |
| Efek yang dipercepat di CPU | keluaran dibandingkan dengan 1.0 pada tiga adegan: sama, kecuali Oil Paint (rata-rata 0,13 dari 255) |

Waktu per efek di 1920 x 1080, dua inti, tanpa GPU, pada bentuk di bidang kosong (ms):

| Efek | 1.0 | 1.1 |
|---|---|---|
| Oil Paint | 3813 | 260 |
| Depth of Field | 2157 | 142 |
| Cartoon | 1737 | 265 |
| Shutter Streak | 1629 | 308 |
| Long Shadow | 1555 | 101 |
| Camera Lens Blur | 1588 | 116 |
| Outline | 1066 | 100 |
| Directional Blur | 1025 | 82 |

Pada video yang memenuhi bidang, Camera Lens Blur, Depth of Field, dan Directional Blur di CPU tetap seperti 1.0.

## Ketahanan 1.0
| Yang diuji | Hasil |
|---|---|
| Proyek berisi semua efek dari 0.9.1, 0.12, 0.15, dan 0.18 | semua nilai dan keyframe tetap |
| 200 berkas terpotong dan 300 berkas teracak | ditolak atau terbuka, tidak ada yang berhenti |
| Semua efek dengan semua kendali di ujung atas, ujung bawah, dan bukan angka | semuanya selesai |
| 40 proyek dengan angka ekstrem acak | yang lolos dibuka semuanya bisa digambar |

Uji ini menemukan dan menutup dua masalah: kendali tanpa batas yang bisa menggantungkan render, dan warna dengan alpha negatif yang menghentikan sebuah frame.

## Isian dan seleksi 0.20 sampai 0.21
| Yang diuji | Hasil |
|---|---|
| Content-Aware Fill pada kamera bergerak, gambar asli diketahui | galat rata-rata 0,0014 sampai 0,0053 (skala 0 sampai 1); piksel di luar lubang tidak berubah |

Belum diukur pada rekaman nyata yang panjang.

## Perancang 0.16
| Yang diuji | Hasil |
|---|---|
| 59 efek baru pada gambar 320x180, 1x1, 3x2, dan 2x40, tiga waktu | tidak ada nilai rusak dan tidak ada yang berhenti |
| Semua preset partikel, flare, Twitch, dan adegan 3D di GPU dibanding CPU | dalam toleransi di Vulkan perangkat lunak |
| Motion Retime, benda melompat 110 piksel per frame | galat kuadrat 0,0112 tanpa titik pemandu, 0,0004 dengan satu titik |
| Partikel anak, grup adegan, dan empat lingkungan bawaan | sesuai harapan |
| Lama hitung 59 efek baru di 1080p, 2 inti CPU | median 22 md; terlama Pixel Mosh sekitar 0,8 dtk |

## Studio 0.15
| Yang diuji | Hasil |
|---|---|
| Gaya flare yang diuraikan menjadi elemen dibanding gaya bawaan, 10 gaya | sama persis per piksel |
| Effect Stack dibanding efek yang sama dipasang satu per satu | sama persis per piksel |
| Motion Retime, benda cepat di depan latar bergerak | 26,5 dB tanpa matte, 34,6 dB dengan matte |
| Ambient occlusion pada kubus tunggal dan kubus berdempetan | tunggal tidak berubah, berdempetan 4,5% lebih gelap rata-rata |
| Efek dan benda 3D di GPU dibanding CPU | dalam toleransi di Vulkan perangkat lunak dan DX12 WARP; kecepatan di kartu grafis sungguhan belum diukur |

## Impor dan frame antara
| Yang diuji | Hasil |
|---|---|
| 400 SVG acak dibanding rsvg | 398 terimpor, 2 berkas kosong; 59 berbeda kecil, umumnya karena font tidak terpasang |
| 679 PSD dari kumpulan uji psd-tools | 678 terbaca, 1 ditolak (multichannel); 203 cocok dengan gambar gabungannya, sisanya memakai fitur yang tidak didukung |
| 568 PSD yang dirusak acak | tidak ada yang membuat aplikasi berhenti |
| Pixel Motion pada 8 video nyata | 0,8 sampai 6 dB lebih dekat ke frame asli daripada Frame Mix |

Perintah: `cargo run --release -p bm-media --example impor`, `uji_interpolasi`, dan `uji3d`.

## Green Screen Pro
Rata-rata galat pada lima adegan dengan alpha asli (foto lemur dari pymatting, serta rambut sintetis hitam, cokelat, pirang di layar hijau dan cokelat di layar biru; layar tidak rata, berbising, ada pantulan). Angka dalam persen, makin kecil makin baik. Perintah: `cargo run --release -p bm-media --example terapkan_efek -- <masuk> <keluar.png> fx.screen`.

| Rata-rata | Tepi | Inti | Warna | Kain tembus |
|---|---|---|---|---|
| 0.4.1, gambar asli | 8,20 | 3,60 | 5,71 | 5,87 |
| 0.5.0, gambar asli | 4,62 | 0,52 | 2,24 | 2,84 |
| 0.4.1, video H.264 4:2:0 | 19,54 | 4,57 | 9,00 | 6,72 |
| 0.5.0, video H.264 4:2:0 | 12,12 | 2,22 | 4,78 | 4,88 |

Ketepatan tepi pada foto lemur setara versi lama (6,46 dibanding 6,34); yang membaik di sana adalah warnanya (6,07 menjadi 2,61). Belum diuji pada rekaman studio.

![Sebelum, sesudah, dan gambar sebenarnya pada video terkompresi](gambar/green-screen.png)
