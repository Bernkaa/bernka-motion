# Audit terhadap After Effects

Disusun 1 Januari 2027 untuk versi 1.4 dan diperbarui untuk 1.5, dari dokumentasi resmi Adobe: [daftar efek](https://helpx.adobe.com/after-effects/desktop/apply-effects-and-animation-presets/effects-and-animation-presets/effect-list.html), [pintasan](https://helpx.adobe.com/my_ms/after-effects/desktop/get-started/keyboard-shortcuts/keyboard-shortcuts-reference.html), [pratinjau](https://helpx.adobe.com/after-effects/desktop/view-and-preview/preview-video-and-audio/previewing.html), [marker](https://helpx.adobe.com/after-effects/desktop/work-with-layers/work-with-layer-and-composition-markers/layer-markers-composition-markers.html), dan [fitur baru](https://helpx.adobe.com/after-effects/desktop/what-s-new/whats-new.html).

"Ada" berarti berfungsi untuk tujuan yang sama. Hasil per piksel, nama kendali, dan nilai bawaannya tidak dijamin sama.

## Mengapa ada yang terlewat
Sampai 1.3, kemajuan diukur dari jumlah efek dan perintah, bukan dicocokkan satu per satu dengan daftar Adobe, dan alur kerja tidak dicoba dari awal sampai akhir. Akibatnya marker sudah ada tetapi beat tidak bisa dilihat, dan pemutaran sudah jalan tetapi pratinjaunya hilang setiap kali ada perubahan kecil. Mulai 1.4, daftar di berkas ini yang menjadi patokan.

## Pratinjau
| After Effects | 1.3 | 1.4 |
|---|---|---|
| Cache bertahan saat marker, nama, label, atau work area diubah | Tidak, semuanya dibuang | Ada, termasuk saat Undo |
| Cache Frames When Idle | Tidak | Ada |
| Panel Preview: Range, Play From, Skip, Resolution, Loop, Mute, Cache Before Playback, Move Time to Preview Time | Tidak | Ada |
| Pengaturan terpisah untuk tiap tombol | Tidak | 1.5: Spasi dan Shift+Spasi |
| Audio saja, geser playhead sambil bersuara | Tidak | Ada (Ctrl+Alt+Spasi, Ctrl+seret) |
| Suara langsung terdengar pada komposisi panjang | Menunggu seluruh komposisi | Ada, disiapkan bertahap dari posisi putar |
| Snapshot F5 sampai F8 | Tidak | Ada |
| Tampilan kanal, perbesar viewer | Sebagian | Ada |
| Fast Previews, Region of Interest | Tidak | 1.5 |
| Dekode video di kartu grafis | Tidak | 1.5, mati pada bawaannya |

## Marker dan beat
| After Effects | 1.3 | 1.4 |
|---|---|---|
| Gelombang suara di timeline (LL) | Tidak | Ada, juga langsung di bar layer |
| Menaruh marker saat lagu berjalan | Ada, tetapi pratinjau terbuang | Ada |
| Ctrl+klik menghapus, menarik ujung durasi | Tidak | Ada |
| Marker komposisi bersarang menjadi marker layer | Tidak | Ada saat dimasukkan |
| Update Markers From Source | Tidak | 1.5 |
| Metadata XMP, Chapter dan Web Link | Tidak | Belum |
| Mencari beat otomatis | Ada | Ada; After Effects tidak punya |

## Efek
Dari 285 efek bawaan After Effects, 234 ada dengan nama yang sama (tanpa awalan "CC") dan 51 punya padanan dengan nama lain. Tidak ada lagi yang kosong. Ini berarti kegunaannya tersedia, bukan hasilnya identik.

| Kategori | Jumlah | Nama sama | Padanan nama lain |
|---|---|---|---|
| 3D Channel | 8 | 8 | 0 |
| Audio | 14 | 14 | 0 |
| Blur & Sharpen | 16 | 14 | 2 |
| Channel | 14 | 12 | 2 |
| Color Correction | 35 | 31 | 4 |
| Distort | 37 | 29 | 8 |
| Expression Controls | 8 | 8 | 0 |
| Generate | 26 | 25 | 1 |
| Immersive Video | 12 | 12 | 0 |
| Keying | 10 | 7 | 3 |
| Matte | 5 | 2 | 3 |
| Noise & Grain | 12 | 10 | 2 |
| Perspective | 10 | 7 | 3 |
| Simulation | 18 | 10 | 8 |
| Stylize | 26 | 18 | 8 |
| Text | 2 | 2 | 0 |
| Time | 8 | 5 | 3 |
| Transition | 17 | 14 | 3 |
| Utility | 7 | 6 | 1 |
| **Jumlah** | **285** | **234** | **51** |

CINEWARE dan efek Obsolete tidak dihitung.

Batas yang perlu diketahui:
- Efek 3D Channel membaca OpenEXR. Berkas RPF dan RLA belum didukung.
- Warp Stabilizer meredam gerak dengan geser, putar, dan skala. Subspace Warp dan No Motion belum ada, dan ia bekerja langsung pada layer video, bukan pada komposisi bersarang.
- Camera-Shake Deblur meminjam ketajaman frame tetangga; buram yang merata di semua frame tidak bisa dipulihkan.
- Foam dan Wave World dihitung langsung dari waktunya, bukan disimulasikan langkah demi langkah, jadi tidak ada aliran antargelembung.

Padanan dengan nama lain: Bilateral Blur → Smart Blur, Brush Strokes → Oil Paint, CC Bend It → Bend, CC Color Neutralizer → 4-Way Color, CC Composite → Blend, CC Cylinder → Cylinder Wrap, CC Environment → Sky Dome, CC Flo Motion → Pinch Flow, CC Force Motion Blur → Vector Motion Blur, CC Glass → Glass Relief, CC Glass Wipe → Gradient Wipe, CC Griddler → Grid Distort, CC HexTile → Hex Tile, CC Image Wipe → Gradient Wipe, CC Kaleida → Kaleidoscope, CC Kernel → Convolution Kernel, CC Lens → Lens Ball, CC Light Burst 2.5 → Light Rays, CC Mr. Mercury → Liquid Mercury, CC Mr. Smoothie → Color Smoothie, CC Particle Systems II → Particle Studio, CC Pixel Polly → Shatter, CC Plastic → Glass Relief, CC Power Pin → Corner Pin, CC Radial Fast Blur → Radial Blur, CC Radial ScaleWipe → Radial Scale Wipe, CC Rainfall → Snow & Rain, CC RepeTile → Motion Tile, CC Scatterize → Scatter, CC Simple Wire Removal → Wire Removal, CC Snowfall → Snow & Rain, CC Sphere → Sphere Wrap, CC Split → Split Open, CC Split 2 → Split Open, CC Star Burst → Star Field, Color Difference Key → Green Screen Pro, Color Profile Converter → OpenColorIO Transform, Color Stabilizer → Flicker Removal, Contour Paint → Contour Lines, Keylight (1.2) → Green Screen Pro, Lumetri Color → Color Grade, Magnify → Magnifier, Mocha shape → Track Mask, Noise HLS Auto → Noise HLS, Particle Playground → Particle Studio, Pixel Motion Blur → Vector Motion Blur, Refine Hard Matte → Refine Matte, Refine Soft Matte → Refine Matte, Timewarp → Motion Retime, Turbulent Noise → Fractal Noise, Unmult → Unmultiply Black.

## Panel dan cara kerja
| Area | Ditambahkan di 1.5 | Masih belum |
|---|---|---|
| Menggambar | Brush, Clone Stamp, Eraser; Constant, Write On, Single Frame, Custom | Panel Brushes dengan bentuk kuas khusus, tekanan pena tablet, blending per coretan |
| Viewer | Panel Layer, 2 dan 4 tampilan, Front sampai Bottom, tiga Custom View, gizmo posisi dan putaran, Region of Interest, Fast Previews | Region of Interest memotong tampilan, belum mempercepat render; monitor luar |
| Animasi | Motion Sketch, Smoother, Wiggler, Mask Interpolation, grafik kecepatan yang bisa ditarik | - |
| Teks | Gaya per huruf, font variabel, teks tegak, justify, indent, panel Character dan Paragraph | Fitur OpenType pilihan, kerning per pasangan huruf |
| Mask | Mask Feather Tool, Track Mask langsung menjadi keyframe | - |
| Layer | Quality, Sampling Bicubic, Preserve Underlying Transparency, Auto-trace, Update Markers From Source | - |
| Project | Proxy, beberapa Output Module sekali render | Essential Graphics dan MOGRT, skrip, plugin `.aex` |
| Ruang kerja | Tujuh susunan bawaan, susunan sendiri, pintasan yang bisa diubah | Panel yang dilepas dan dipindah bebas |
| Pratinjau | Pengaturan kedua untuk Shift+Spasi, dekode video di kartu grafis | Numpad 0 terpisah dari 0 biasa |
| Baru di 2026 | Quick Apply (Ctrl+Spasi), mengubah beberapa layer sekaligus dan sebanding (tahan Ctrl) | Object Matte sekelas Adobe, bahan Substance, mesh parametrik dengan displacement, AI Assistant |

Tidak akan ada: Dynamic Link, Creative Cloud, Adobe Stock, dan CINEWARE, karena terikat layanan atau produk perusahaan lain.
