# Roadmap

| Rilis | Fokus | Selesai bila |
|---|---|---|
| 0.1 | Fondasi: model, renderer, GUI, ekspor | Selesai |
| 0.2 | Windows 10 dan 11, pengalaman pengguna | Uji mandiri lolos di CI Windows |
| 0.3 | Alur cepat: caption, beat, multi format, render CSV, template | Selesai |
| 0.4 | Roto Brush, Puppet, Track Mask, Track Camera | Selesai |
| 0.5 | Green Screen Pro untuk rambut dan tepi halus | Selesai |
| 0.6 | Kecepatan: GPU, cache disk | Selesai; kecepatan di kartu grafis sungguhan belum diukur |
| 0.7 | Animasi: tangen manual, roving, Merge Paths, frame blending | Selesai |
| 0.8 | Impor: SVG menjadi shape, PSD berlapis | Selesai |
| 0.9 | 3D: bayangan, layer berpotongan, model glTF | Selesai |
| 0.10 | 12 efek baru, efek suara, preset sendiri | Selesai |
| 0.11 | Template yang dibagikan, 150 preset, bentuk dan teks 3D | Selesai |
| 0.12 | Plugin OpenFX di proses terpisah | Selesai untuk plugin CPU; plugin berbayar belum diuji |
| 0.13 | Pembaruan otomatis | Selesai |
| 0.14 | 46 efek baru termasuk partikel 3D, flare, retime, dan replikator 3D; penyelaras suara | Selesai |
| 0.15 | Flare Designer, Effect Stack, OBJ/STL, ambient occlusion, retime dengan matte, benda 3D dan partikel di GPU | Selesai; kecepatan di kartu grafis sungguhan belum diukur |
| 0.16 | Perancang look, flare, partikel, dan adegan 3D; 59 efek baru; 356 preset bergambar; retime berpemandu | Selesai; efek baru masih dihitung CPU |
| 0.17 | Manage Plugins baru: paket bawaan, plugin buatan pengguna, Pixel Formula | Selesai |
| 0.18 | Menutup selisih plugin acuan: input log, mask per efek, partikel, pantulan 3D, retime, 10 efek baru, 19 efek lagi di GPU | Selesai |
| 0.19 | Manajemen warna: ruang kerja linear, view transform, EXR dan 16-bit, ekspor LUT | Selesai |
| 0.20 | Select Subject dan Remove Background berbasis model AI | Selesai |
| 0.21 | Content-Aware Fill, tambal klon yang melacak | Selesai |
| 0.22 | Teks ketik dan acak, putaran 3D per huruf, `sampleImage` | Selesai |
| 0.23 | 26 efek lagi dan penggabungan linear di GPU | Selesai; kecepatan di kartu grafis sungguhan belum diukur |
| **1.0** | Format proyek dibekukan, pemulihan per jendela, uji ketahanan berkas | Selesai; belum ada laporan kehilangan data yang terbuka |
| 1.1 | Impor `.aep`, ACES dan OpenColorIO, model AI teliti, alat ukur kecepatan, 7 efek lagi di GPU | Selesai; kecepatan di kartu grafis sungguhan menunggu laporan pengguna |
| 1.2 | Ekspresi lengkap, Object Box, Collapse Transformations, impor `.aep` lebih utuh, proyek besar | Selesai; impor `.aep` masih menunggu proyek nyata dari pengguna |
| 1.3 | Pemutaran mengikuti waktu, panel Footage, marker, menu lengkap, penggaris dan garis bantu | Selesai; kelancaran di komputer pengguna menunggu laporan |
| 1.4 | Pratinjau yang bertahan dan siap saat diam, panel Preview, gelombang suara, 97 efek dan kontrol baru, audit | Selesai; kelancaran di komputer pengguna menunggu laporan |
| 1.5 | Seluruh daftar audit: Paint, tampilan 3D, feather per titik, pelacakan mask, 48 efek, gaya per huruf, ruang kerja, pintasan, proxy, Output Module | Selesai; dekode kartu grafis dan kelancaran di komputer pengguna menunggu laporan |
| 1.6 | Path dan mask lengkap, teks langsung di gambar, timeline dan keyframe | Selesai |
| 1.7 | Layer Styles, PSD yang tetap bisa diubah, Illustrator dan PDF, Essential Properties, Bend dan Advanced Pin | Selesai; `.mogrt` asli belum pernah diuji |
| 1.8 | Skrip dan ScriptUI, panel bebas, Lumetri Scopes, panel Audio, papan angka | Selesai; skrip dari pembuat lain belum banyak diuji |
| 1.9 | Scene Edit Detection, Render Time, Paint dan Brushes, alat bentuk baru, kendali lengkap 14 efek | Selesai |

Versi 0.19 sampai 0.23 adalah tahap pengerjaan dan terbit sekaligus sebagai 1.0.

## Setelah 1.9
Sisa yang belum ada tercatat di [audit](11-AUDIT-AFTER-EFFECTS.md). Kandidat berikutnya: memperluas impor `.aep` dari proyek nyata, efek 1.5 di GPU, Region of Interest yang mempercepat render, bentuk kuas khusus, tampilan HDR, Mesh Warp dan koreksi lensa di pelacak bidang.

Urutan bisa berubah menurut masukan pengguna.
