# Audit terhadap After Effects

Disusun 1 Januari 2027 untuk versi 1.4, dari dokumentasi resmi Adobe: [daftar efek](https://helpx.adobe.com/after-effects/desktop/apply-effects-and-animation-presets/effects-and-animation-presets/effect-list.html), [pintasan](https://helpx.adobe.com/my_ms/after-effects/desktop/get-started/keyboard-shortcuts/keyboard-shortcuts-reference.html), [pratinjau](https://helpx.adobe.com/after-effects/desktop/view-and-preview/preview-video-and-audio/previewing.html), [marker](https://helpx.adobe.com/after-effects/desktop/work-with-layers/work-with-layer-and-composition-markers/layer-markers-composition-markers.html), dan [fitur baru](https://helpx.adobe.com/after-effects/desktop/what-s-new/whats-new.html).

"Ada" berarti berfungsi untuk tujuan yang sama. Hasil per piksel, nama kendali, dan nilai bawaannya tidak dijamin sama.

## Mengapa ada yang terlewat
Sampai 1.3, kemajuan diukur dari jumlah efek dan perintah, bukan dicocokkan satu per satu dengan daftar Adobe, dan alur kerja tidak dicoba dari awal sampai akhir. Akibatnya marker sudah ada tetapi beat tidak bisa dilihat, dan pemutaran sudah jalan tetapi pratinjaunya hilang setiap kali ada perubahan kecil. Mulai 1.4, daftar di berkas ini yang menjadi patokan.

## Pratinjau
| After Effects | 1.3 | 1.4 |
|---|---|---|
| Cache bertahan saat marker, nama, label, atau work area diubah | Tidak, semuanya dibuang | Ada, termasuk saat Undo |
| Cache Frames When Idle | Tidak | Ada |
| Panel Preview: Range, Play From, Skip, Resolution, Loop, Mute, Cache Before Playback, Move Time to Preview Time | Tidak | Ada |
| Pengaturan terpisah untuk tiap tombol (Spasi, Numpad 0, dan seterusnya) | Tidak | Belum |
| Audio saja, geser playhead sambil bersuara | Tidak | Ada (Ctrl+Alt+Spasi, Ctrl+seret) |
| Suara langsung terdengar pada komposisi panjang | Menunggu seluruh komposisi | Ada, disiapkan bertahap dari posisi putar |
| Snapshot F5 sampai F8 | Tidak | Ada |
| Tampilan kanal, perbesar viewer | Sebagian | Ada |
| Fast Previews, Region of Interest, monitor luar | Tidak | Belum |
| Dekode video di kartu grafis | Tidak | Belum |

## Marker dan beat
| After Effects | 1.3 | 1.4 |
|---|---|---|
| Gelombang suara di timeline (LL) | Tidak | Ada, juga langsung di bar layer |
| Menaruh marker saat lagu berjalan | Ada, tetapi pratinjau terbuang | Ada |
| Ctrl+klik menghapus, menarik ujung durasi | Tidak | Ada |
| Marker komposisi bersarang menjadi marker layer | Tidak | Ada saat dimasukkan |
| Update Markers From Source, metadata XMP, Chapter dan Web Link | Tidak | Belum |
| Mencari beat otomatis | Ada | Ada; After Effects tidak punya |

## Efek
Dari 285 efek bawaan After Effects, 163 ada dengan nama yang sama, 73 punya padanan dengan nama lain, dan 49 belum ada.

| Kategori | Jumlah | Nama sama | Padanan nama lain | Belum ada |
|---|---|---|---|---|
| 3D Channel | 8 | 1 | 0 | 3D Channel Extract, Cryptomatte, Depth Matte, Extractor, Fog 3D, ID Matte, IDentifier |
| Audio | 14 | 13 | 0 | Backwards |
| Blur & Sharpen | 16 | 10 | 4 | Camera-Shake Deblur, CC Vector Blur |
| Channel | 14 | 12 | 2 | - |
| Color Correction | 35 | 28 | 6 | PS Arbitrary Map |
| Distort | 37 | 16 | 11 | CC Bender, CC Blobbylize, CC Ripple Pulse, CC Smear, Detail-preserving Upscale, Liquify, Reshape, Rolling Shutter Repair, Smear, Warp Stabilizer |
| Expression Controls | 8 | 8 | 0 | - |
| Generate | 26 | 20 | 3 | CC Glue Gun, CC Threads, Vegas |
| Immersive Video | 12 | 0 | 0 | VR Blur, VR Chromatic Aberrations, VR Color Gradients, VR Converter, VR De-Noise, VR Digital Glitch, VR Fractal Noise, VR Glow, VR Plane to Sphere, VR Rotate Sphere, VR Sharpen, VR Sphere to Plane |
| Keying | 10 | 5 | 3 | Inner/Outer Key, Key Cleaner |
| Matte | 5 | 2 | 2 | Mocha shape |
| Noise & Grain | 12 | 9 | 2 | Match Grain |
| Perspective | 10 | 6 | 4 | - |
| Simulation | 18 | 2 | 10 | Card Dance, CC Bubbles, CC Hair, CC Mr. Mercury, Foam, Wave World |
| Stylize | 26 | 13 | 11 | CC Mr. Smoothie, Contour Paint |
| Text | 2 | 2 | 0 | - |
| Time | 8 | 4 | 4 | - |
| Transition | 17 | 7 | 9 | CC WarpoMatic |
| Utility | 7 | 5 | 2 | - |
| **Jumlah** | **285** | **163** | **73** | **49 belum ada** |

Sebelum 1.4 yang namanya sama baru 95. CINEWARE dan efek Obsolete tidak dihitung.

Padanan dengan nama lain: Bilateral Blur → Smart Blur, Brush Strokes → Oil Paint, CC Bend It → Bend, CC Color Neutralizer → 4-Way Color, CC Composite → Blend, CC Cylinder → Cylinder Wrap, CC Environment → Sky Dome, CC Flo Motion → Pinch Flow, CC Force Motion Blur → Vector Motion Blur, CC Glass → Glass Relief, CC Glass Wipe → Gradient Wipe, CC Griddler → Grid Distort, CC HexTile → Hex Tile, CC Image Wipe → Gradient Wipe, CC Kaleida → Kaleidoscope, CC Kernel → Convolution Kernel, CC Lens → Lens Ball, CC Light Burst 2.5 → Light Rays, CC Particle Systems II → Particle Studio, CC Pixel Polly → Shatter, CC Plastic → Glass Relief, CC Power Pin → Corner Pin, CC Radial Fast Blur → Radial Blur, CC Radial ScaleWipe → Radial Scale Wipe, CC Rainfall → Snow & Rain, CC RepeTile → Motion Tile, CC Scatterize → Scatter, CC Simple Wire Removal → Wire Removal, CC Snowfall → Snow & Rain, CC Sphere → Sphere Wrap, CC Split → Split Open, CC Split 2 → Split Open, CC Star Burst → Star Field, Color Difference Key → Green Screen Pro, Color Profile Converter → OpenColorIO Transform, Color Stabilizer → Flicker Removal, Keylight (1.2) → Green Screen Pro, Lumetri Color → Color Grade, Magnify → Magnifier, Mocha AE → Planar Track, Noise HLS Auto → Noise HLS, Particle Playground → Particle Studio, Pixel Motion Blur → Vector Motion Blur, Refine Hard Matte → Refine Matte, Refine Soft Matte → Refine Matte, Timewarp → Motion Retime, Turbulent Noise → Fractal Noise, Unmult → Unmultiply Black.

## Panel dan cara kerja yang belum ada
| Area | Yang belum |
|---|---|
| Menggambar | Brush, Clone Stamp, dan Eraser; panel Paint dan Brushes |
| Viewer | Panel Layer tersendiri, beberapa viewer sekaligus, tampilan 3D Front/Top/Left, gizmo 3D terpisah |
| Animasi | Motion Sketch, Smoother, Wiggler, Mask Interpolation; grafik kecepatan belum bisa ditarik |
| Teks | Gaya berbeda dalam satu teks, variable font, teks vertikal, panel Character dan Paragraph tersendiri |
| Mask | Feather per titik, pelacakan mask otomatis |
| Layer | Quality dan Sampling, Preserve Transparency, Auto-trace |
| Project | Proxy, beberapa output per antrean, Essential Graphics dan MOGRT, skrip, plugin `.aex` |
| Ruang kerja | Panel yang bisa dipindah dan disimpan, pintasan yang bisa diubah |
| Baru di 2026 | Object Matte sekelas Adobe, Quick Apply, Proportional Scrubbing, bahan Substance, mesh parametrik dengan displacement, AI Assistant, Adobe Stock |
| VR | Seluruh efek Immersive Video |

Tidak akan ada: Dynamic Link, Creative Cloud, Adobe Stock, dan CINEWARE, karena terikat layanan atau produk perusahaan lain.

## Urutan pengerjaan
| Versi | Isi |
|---|---|
| 1.5 | Brush, Clone Stamp, Eraser; grafik kecepatan yang bisa ditarik; Motion Sketch, Smoother, Wiggler; Region of Interest |
| 1.6 | Beberapa viewer dan tampilan 3D; gizmo; feather mask per titik; pelacakan mask |
| 1.7 | Efek yang tersisa: Warp Stabilizer, Liquify, Card Dance, Wave World, 3D Channel, VR |
| 1.8 | Gaya per huruf, variable font, ruang kerja dan pintasan yang bisa diatur, proxy, dekode video di kartu grafis |
