# Audit terhadap After Effects

Disusun ulang 2 Januari 2027 untuk versi 1.7, per item, terhadap daftar perintah menu After Effects 2025 dan dokumentasi Adobe sampai 27.0. Dari 761 item: 388 ada, 257 sebagian, 116 belum; 19 lagi tidak berlaku.

"Ada" berarti berfungsi untuk tujuan yang sama, bukan hasil yang identik. Kendali efek After Effects dibandingkan dari pengetahuan tentang efeknya, bukan dari aplikasinya yang dibuka berdampingan.

## Koreksi atas audit sebelumnya
- Efek dulu hanya dicocokkan dari namanya. Kini kendali di dalamnya ikut dinilai, dan sebagian besar efek ternyata belum lengkap.
- After Effects terbaru punya perintah marker otomatis dari ketukan musik. Audit lama menyebutnya tidak ada.
- Titik path dan mask yang sudah jadi belum bisa ditambah, dihapus, atau dipilih beberapa sekaligus.

## Menu File
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| New Project | Ada | - |  |
| New Team Project, Open Team Project | Tidak berlaku | - | Terikat layanan Creative Cloud |
| New Folder | Ada | - |  |
| New Adobe Photoshop File | Belum | Rendah | Membuat PSD kosong dari dalam aplikasi |
| Open Project | Sebagian | Rendah | Membuka proyek sendiri. Proyek .aep diimpor lewat File > Import |
| Open Recent, Open Most Recent Project | Ada | - |  |
| Browse in Bridge | Tidak berlaku | - | Perlu Adobe Bridge |
| Close Project | Ada | - |  |
| Save, Save As, Save a Copy | Ada | - |  |
| Save a Copy As (versi lama), Save a Copy As XML | Belum | Rendah | Format proyek kita sudah berupa teks JSON |
| Increment and Save | Ada | - |  |
| Revert | Ada | - |  |
| Import > File, Multiple Files | Ada | - | Satu dialog menerima banyak file |
| Import Recent Footage | Belum | Rendah | Daftar footage terakhir belum ada |
| Import > Image Sequence | Ada | - |  |
| Import > After Effects Project | Ada | - | Komposisi, layer, keyframe, mask, teks, shape. Efek yang dikenali hanya yang umum |
| Import > Solid | Belum | Rendah | Membuat footage solid di panel Project tanpa komposisi |
| Import > Placeholder | Belum | Sedang | Footage pengganti sementara |
| Import Adobe Premiere Pro Project, With Layered Comp | Belum | Rendah | Proyek Premiere tidak bisa dibaca |
| Import from Libraries, Maxon Cinema 4D File | Tidak berlaku | - | Terikat produk lain |
| Export > Add to Adobe Media Encoder Queue, Maxon Cinema 4D Exporter, Premiere Pro Project | Tidak berlaku | - | Terikat produk lain |
| Find (di panel Project) lewat menu | Belum | Rendah | Kotak Search ada di panel, tetapi Ctrl+F selalu ke timeline |
| Add Footage to Comp | Sebagian | Rendah | Ada, selalu di paling atas |
| New Comp from Selection | Ada | - |  |
| New Comp from Selection: dialog pilihan | Sebagian | Sedang | Opsi Single/Multiple Compositions, Still Duration, dan Sequence Layers belum ada |
| Dependencies > Collect Files | Ada | - |  |
| Collect Files: pilihan | Sebagian | Rendah | Opsi laporan, hanya komposisi terpilih, dan Watch Folder belum ada |
| Dependencies > Consolidate All Footage, Remove Unused Footage, Reduce Project | Ada | - |  |
| Dependencies > Find Missing Effects, Find Missing Fonts | Belum | Sedang | Efek atau font yang hilang tidak bisa dicari lewat menu |
| Dependencies > Find Missing Footage | Ada | - |  |
| Watch Folder | Belum | Rendah | Render otomatis dari folder bersama |
| Scripts (Run Script File, Install Script File, ScriptUI) | Belum | Tinggi | Tidak ada mesin skrip |
| Create Proxy > Still | Belum | Rendah | Hanya proxy video |
| Create Proxy > Movie | Ada | - |  |
| Set Proxy > File, None | Ada | - |  |
| Interpret Footage > Main | Sebagian | Rendah | Alpha, Fields, Pixel Aspect Ratio, frame rate, dan Loop ada. Color Management per footage dan Pulldown belum |
| Interpret Footage > Proxy, Remember Interpretation, Apply Interpretation | Belum | Rendah | Belum ada |
| Replace Footage > File | Sebagian | Rendah | Ada. With Placeholder, With Solid, dan With Layered Comp belum ada |
| Reload Footage | Ada | - |  |
| License Footage | Tidak berlaku | - | Terikat Adobe Stock |
| Reveal in Explorer | Ada | - |  |
| Reveal in Bridge | Tidak berlaku | - | Perlu Adobe Bridge |
| Project Settings | Sebagian | Sedang | Hanya warna. Video Rendering, Time Display Style (timecode, frame, feet), Audio sample rate, dan mesin ekspresi belum ada |
| File Info / Metadata XMP | Belum | Rendah | Belum ada |
| Exit | Ada | - |  |

## Menu Edit
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Undo, Redo, History | Ada | - |  |
| Cut, Copy, Paste, Clear | Ada | - |  |
| Copy with Property Links | Ada | - |  |
| Copy with Relative Property Links | Belum | Rendah | Tautan yang mengikuti nama layer tujuan |
| Copy Expression Only | Ada | - |  |
| Paste Reversed Keyframes, Paste at Current Time | Ada | - |  |
| Paste Mocha mask | Tidak berlaku | - | Terikat plugin Mocha |
| Copy Frame to Clipboard | Ada | - |  |
| Paste SVG/Illustrator sebagai shape layer | Belum | Sedang | Baru di AE 26.3 |
| Copy/Paste Text Formatting saja | Belum | Rendah | Baru di AE 26.3 |
| Duplicate, Split Layer | Ada | - |  |
| Lift Work Area, Extract Work Area | Sebagian | Rendah | Ada; bekerja pada layer terpilih |
| Select All, Deselect All | Ada | - |  |
| Label > warna label | Sebagian | Sedang | 10 warna. AE punya 16 dan namanya bisa diubah |
| Label > Select Label Group | Ada | - |  |
| Purge | Sebagian | Rendah | All Memory & Disk, All Memory, dan Undo ada. Snapshot dan cache 3D tidak dipisah |
| Edit Original, Edit in Adobe Audition | Ada | - |  |
| Templates > Render Settings, Output Module | Ada | - |  |
| Preferences | Sebagian | Sedang | Sembilan halaman. Pengaturan tampilan gelap/terang, jumlah versi Auto-Save, dan beberapa kategori kecil belum |
| Sync Settings | Tidak berlaku | - | Terikat akun Adobe |
| Keyboard Shortcuts (bisa diubah) | Ada | - |  |
| Keyboard Shortcuts: susunan tersimpan | Sebagian | Rendah | Bisa diubah dan dikembalikan. Menyimpan beberapa susunan dan tampilan papan tombol belum ada |

## Menu Composition
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| New Composition | Ada | - |  |
| Composition Settings (dialog) | Ada | - | Isinya dirinci di bagian Composition Settings |
| Set Poster Time | Belum | Rendah | Gambar mini selalu dari frame bawaan |
| Trim Comp to Work Area, Crop Comp to Region of Interest | Ada | - |  |
| Crop Comp to Selected Layers | Ada | - |  |
| Add to Render Queue | Ada | - |  |
| Add Output Module (lewat menu) | Belum | Rendah | Ada sebagai tombol di Render Queue |
| Preview > Play Current Preview, Audio | Sebagian | Rendah | Ada. Cache Work Area in Background hanya lewat Cache Frames When Idle |
| Save Frame As > File | Sebagian | Sedang | PNG. Photoshop Layers belum ada |
| Pre-render | Belum | Sedang | Merender komposisi lalu menggantinya dengan hasilnya |
| Save Current Preview | Belum | Rendah | Menyimpan cache pratinjau sebagai video |
| Responsive Design - Time (Intro, Outro, Protected Region) | Belum | Sedang | Belum ada |
| Composition Flowchart | Ada | - |  |
| Composition Mini-Flowchart | Ada | - |  |
| VR > Create VR Environment, Extract Cubemap | Belum | Rendah | Efek VR ada, pembuat lingkungannya belum |

## Menu Layer
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| New > Text, Solid, Light, Camera, Null Object, Shape Layer, Adjustment Layer | Ada | - |  |
| New > Light, Camera: dialog pengaturan | Ada | - |  |
| New > Environment Light | Belum | Sedang | Cahaya dari gambar HDR belum ada sebagai layer |
| New > Content-Aware Fill Layer | Belum | Rendah | Ada sebagai efek, bukan sebagai layer hasil |
| New > Adobe Photoshop File, Cinema 4D File | Tidak berlaku | - | Terikat produk lain |
| New > Parametric Mesh | Ada | - | Sphere, Cube, Cylinder, Cone, Torus, Plane, ditambah Capsule dan teks 3D |
| Layer Settings | Ada | - |  |
| Open Layer, Open Layer Source | Sebagian | Rendah | Open Layer ada. Open Layer Source (Footage) hanya lewat panel Project |
| Mask > New Mask, Reset Mask, Remove Mask, Remove All Masks, Inverted | Ada | - |  |
| Mask > Mode | Ada | - |  |
| Mask > Mask Shape, Mask Feather, Mask Opacity, Mask Expansion (dialog angka) | Belum | Rendah | Diatur di panel, tanpa dialog |
| Mask > Motion Blur per mask | Belum | Rendah | Belum ada |
| Mask > Feather Falloff (Smooth, Linear) | Belum | Rendah | Belum ada |
| Mask > Locked, Lock Other Masks, Unlock All Masks, Hide Locked Masks | Ada | - |  |
| Mask and Shape Path > RotoBezier, Set First Vertex, Free Transform Points, Convert To Bezier Path | Ada | - |  |
| Mask and Shape Path > Closed | Sebagian | Rendah | Hanya saat menggambar |
| Quality > Best, Draft, Wireframe, Bilinear, Bicubic | Ada | - |  |
| Switches (Lock, Shy, Video, Audio, Solo, Effect, Motion Blur, Adjustment, Hide Other Video, Show All Video) | Ada | - |  |
| Transform > Reset, Flip, Center in View, Center Anchor Point, Fit to Comp, Fit Width, Fit Height | Ada | - |  |
| Transform > Anchor Point, Position, Scale, Orientation, Rotation, Opacity (dialog angka) | Belum | Rendah | Nilai diketik di panel, tanpa dialog satuan |
| Auto-Orient | Sebagian | Sedang | Off, Along Path, Towards Camera ada. Orient Each Character Independently belum ada |
| Time > Enable Time Remapping, Time-Reverse Layer, Time Stretch, Freeze Frame, Freeze On Last Frame | Ada | - |  |
| Frame Blending > Off, Frame Mix, Pixel Motion | Ada | - |  |
| 3D Layer, Guide Layer | Ada | - |  |
| Environment Layer | Belum | Sedang | Layer sebagai lingkungan pantulan 3D |
| Markers > Add Marker, Settings, Delete, Update From Source, Lock | Ada | - |  |
| Markers > Generate Layer Markers From Audio Beats / Audio Events, Sync Property to Audio Beats | Belum | Sedang | Ada di AE terbaru. Di sini Mark Music Beats setara dengan yang pertama; menurut peristiwa suara dan penyelaras properti belum ada |
| Preserve Transparency | Ada | - |  |
| Blending Mode | Sebagian | Sedang | 31 mode. Dancing Dissolve, Classic Color Dodge/Burn, Classic Difference, Alpha Add, Luminescent Premul belum ada |
| Next Blending Mode, Previous Blending Mode | Ada | - |  |
| Track Matte (Alpha, Luma, dibalik, layer mana pun) | Ada | - |  |
| Layer Styles | Sebagian | Rendah | Satu susunan Layer Styles dengan Fill Opacity, Global Light, dan sembilan gaya termasuk Satin. Pattern Overlay, gradien pada Stroke dan Glow, serta kontur belum |
| Arrange | Sebagian | Rendah | Front, Forward, Backward, Back ada |
| Reveal > Layer Source in Project | Ada | - |  |
| Reveal > Layer in Project Flowchart, Reveal Expression Errors | Belum | Rendah | Belum ada |
| Create > Shapes from Text, Masks from Text | Ada | - |  |
| Create > Shapes from Vector Layer, Convert to Editable Text, Keyframes from Data | Sebagian | Sedang | Convert to Editable Text ada untuk teks PSD. Shapes from Vector Layer pada layer lama dan Keyframes from Data belum |
| Camera > Create Orbit Null, Set Focus Distance to Layer | Sebagian | Sedang | Ada. Create Stereo 3D Rig, Link Focus Distance to Layer/Point of Interest, Create Camera from 3D View belum ada |
| Light > Link Light to Camera, 3D Helper commands | Belum | Rendah | Belum ada |
| Auto-trace | Ada | - |  |
| Pre-compose | Ada | - |  |
| Scene Edit Detection | Belum | Sedang | Memotong video di pergantian adegan |

## Menu Effect
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Effect Controls, Last Effect, Remove All | Ada | - |  |
| Manage Effects | Ada | - | Menjadi Manage Plugins |
| Semua kategori efek | Ada | - | Kendali tiap efek dirinci di bagian Efek |

## Menu Animation
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Save Animation Preset, Browse Presets | Ada | - |  |
| Apply Animation Preset dari file .ffx | Belum | Sedang | Preset AE (.ffx) tidak bisa dibaca |
| Recent Animation Presets | Belum | Rendah | Belum ada |
| Add Keyframe (Position, Scale, Rotation, Opacity) | Ada | - |  |
| Add Keyframe untuk properti apa pun yang dipilih | Sebagian | Rendah | Lewat tombol di timeline |
| Toggle Hold Keyframe, Keyframe Interpolation, Keyframe Velocity | Ada | - |  |
| Remove All Text Animators | Ada | - |  |
| Animate Text | Sebagian | Rendah | 19 properti. Line Anchor dan Stroke Hue/Saturation/Brightness belum |
| Add Text Selector (Range, Wiggly, Expression) | Ada | - |  |
| Add Expression | Ada | - |  |
| Separate Dimensions | Ada | - |  |
| Track Camera, Track Motion, Stabilize, Track Mask | Ada | - |  |
| Track this Property | Sebagian | Rendah | Hanya lewat jendela Apply Track |
| Warp Stabilizer VFX lewat menu Animation | Belum | Rendah | Dipasang dari menu Effect |
| Reveal Properties with Keyframes, Reveal Modified Properties, Reveal with Animation | Ada | - |  |
| Keyframe Assistant > Easy Ease, In, Out, Exponential Scale, Time-Reverse, Sequence Layers, Convert Audio to Keyframes | Ada | - |  |
| Sequence Layers: dialog Overlap dan Transition | Sebagian | Sedang | Langsung berurutan tanpa tumpang tindih silang |
| Convert Expression to Keyframes | Sebagian | Rendah | Lewat klik kanan properti |
| Keyframe Assistant > RPF Camera Import | Belum | Rendah | Belum ada |
| Create Cameras from 3D Model, Create Lights from 3D Model | Belum | Rendah | Kamera dan lampu di file GLB diabaikan |
| Select Previous / Following / Equal Keyframes, Keyframe Label | Belum | Sedang | Belum ada |
| Rove Across Time | Ada | - |  |
| Edit Value (dialog nilai keyframe) | Belum | Rendah | Nilai keyframe diubah di panel |

## Menu View
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| New Viewer, Split (beberapa viewer bebas) | Belum | Sedang | 2 dan 4 tampilan ada, tetapi viewer terpisah untuk komposisi lain belum |
| Zoom In, Zoom Out, Fit, 100% | Ada | - |  |
| Resolution | Sebagian | Rendah | Auto, Full, Half, Third, Quarter. Custom belum ada |
| Use Display Color Management, Simulate Output | Sebagian | Sedang | View Transform ada. Profil ICC layar dan simulasi keluaran belum |
| Show/Snap/Lock/Clear Guides, Show/Snap Grid, Rulers | Ada | - |  |
| Import Guides, Export Guides, Proportional Grid | Belum | Rendah | Juga fitur Guides baru di AE 26.5 |
| Show Layer Controls | Ada | - |  |
| View Options (pilih kendali yang tampil) | Belum | Rendah | Semua tampil atau semua hilang |
| Switch 3D View, View Layout, Look at Selected/All Layers | Ada | - |  |
| Reset 3D View, Create Camera from 3D View, Assign Shortcut to View | Sebagian | Rendah | Belum ada, hanya pilihan tampilannya |
| Go to Time | Ada | - |  |

## Menu Window
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Align | Sebagian | Sedang | Align dan Distribute ada, selalu terhadap komposisi. Align to Selection serta Distribute menurut tepi belum ada |
| Audio | Sebagian | Sedang | Meter suara ada di panel Preview. Panel Audio sendiri dan slider kiri/kanan belum ada; menunya hanya membuka Properties |
| Character, Paragraph, Info, Preview, Tracker, Effects & Presets, Effect Controls, Project, Render Queue, Timeline | Ada | - |  |
| Brushes, Paint (sebagai panel) | Belum | Sedang | Hanya baris pengaturan saat alat dipakai |
| Content-Aware Fill (panel) | Sebagian | Sedang | Menjadi efek dengan hasil langsung, tanpa Reference Frame |
| Essential Graphics | Sebagian | Sedang | Daftar properti, ganti nama, urutan, dan Export Template sendiri (.bmtemplate) ada. Menulis berkas .mogrt dan kelompok kendali belum |
| Mask Interpolation, Motion Sketch, Smoother, Wiggler | Sebagian | Rendah | Ada sebagai dialog di menu Animation |
| Layer, Footage, Flowchart sebagai panel yang bisa diletakkan | Belum | Rendah | Menempati viewer bergantian |
| Lumetri Scopes (Waveform, Vectorscope, Histogram, Parade) | Sebagian | Sedang | Parade, Waveform, Hue/Saturation, dan Histogram hanya ada di desainer Looks, tidak sebagai panel untuk komposisi |
| Media Browser, Learn, Libraries, Progress, Metadata, Review with Frame.io, Assistant | Belum | Rendah | Sebagian terikat layanan Adobe |
| Extensions (UXP/CEP) | Tidak berlaku | - | Terikat ekosistem Adobe |
| Workspace | Sebagian | Tinggi | Tujuh bawaan dan susunan sendiri, tetapi panel tidak bisa dilepas, ditumpuk, atau dipindah |
| Properties | Ada | - |  |

## Menu Help
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Keyboard Shortcuts, Check for Updates, About, Enable/Reveal Logging File | Ada | - |  |
| Help, Effect Reference, Expression Reference | Sebagian | Sedang | Ada panduan awal dan contoh, belum ada bantuan per efek |
| System Compatibility Report | Belum | Rendah | Ada Measure Performance, tanpa laporan kecocokan |
| Online Tutorials, User Forums, Provide Feedback, Manage Account | Tidak berlaku | - | Terikat Adobe |

## Composition Settings
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Name, Preset, Width, Height, Frame Rate, Duration, Background Color | Ada | - |  |
| Lock Aspect Ratio | Belum | Rendah | Ubah lebar tidak mengikuti tinggi |
| Pixel Aspect Ratio | Belum | Sedang | Selalu piksel persegi |
| Resolution milik komposisi | Belum | Rendah | Diatur di viewer |
| Start Timecode / Start Frame, Drop Frame | Ada | - |  |
| Anchor (posisi isi saat ukuran diubah) | Ada | - |  |
| Shutter Angle, Samples Per Frame | Ada | - |  |
| Shutter Phase, Adaptive Sample Limit | Sebagian | Rendah | Shutter Phase ada. Adaptive Sample Limit belum |
| Preserve frame rate / resolution when nested | Ada | - |  |
| 3D Renderer (Classic 3D, Advanced 3D, Cinema 4D) | Belum | Rendah | Satu perender untuk semua |
| Preset komposisi | Sebagian | Rendah | Ada beberapa, tetapi tidak bisa menyimpan preset sendiri |

## Panel Timeline
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Kolom Layer Name, Switches, Mode, Track Matte, Parent & Link | Ada | - |  |
| Kolom Source Name, Comment, Keys, In, Out, Duration, Stretch | Ada | - |  |
| Kolom Render Time | Belum | Sedang | Lama render tiap layer dan efek tidak terlihat |
| Kolom Label (klik untuk memilih warna) | Ada | - |  |
| Parent Pick Whip | Ada | - |  |
| Property Pick Whip (Parent & Link untuk properti) | Ada | - |  |
| Search, Hide Shy Layers, Motion Blur, Graph Editor, Snapping | Ada | - |  |
| Enable Frame Blending, Draft 3D sebagai tombol utama | Belum | Rendah | Frame blending diatur per layer |
| Cache hijau di penggaris, Work Area, marker | Ada | - |  |
| Waktu sekarang bisa diketik | Sebagian | Rendah | Lewat Go to Time |
| Menyaring properti dengan satu huruf (P, S, R, T, U, E, M ...) | Ada | - |  |
| Shift + huruf untuk menambah properti yang tampil | Ada | - |  |
| Mengubah nilai banyak layer sekaligus, sebanding (Proportional Scrubbing) | Ada | - | Tahan Ctrl |
| Nilai geser halus dan cepat | Ada | - |  |
| Lipat/buka semua anak dengan Ctrl+klik segitiga | Belum | Rendah | Belum ada |
| Collapse/Expand Work Area, Comp Marker Bin | Belum | Rendah | Marker dibuat dari menu atau tombol |
| Klik dua kali layer membuka panel Layer/Footage | Belum | Rendah | Klik dua kali mengganti nama atau membuka komposisi |

## Graph Editor
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Value Graph, Speed Graph, menarik gagang, banyak properti | Ada | - |  |
| Choose Graph Type: Auto-Select, Show Reference Graph | Sebagian | Rendah | Hanya Value dan Speed |
| Show Audio Waveforms, In/Out Points, Markers, Tool Tips, Expression Editor di grafik | Belum | Rendah | Belum ada |
| Transform Box untuk beberapa keyframe | Ada | - |  |
| Auto-zoom, Fit Selection, Fit All | Belum | Sedang | Belum ada tombolnya |
| Edit Selected Keyframes, Convert to Hold/Linear/Auto Bezier di bilah grafik | Belum | Rendah | Lewat klik kanan dan F9 |

## Tools
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Selection, Hand, Rotation, Pan Behind, Pen, Text, Roto Brush, Puppet | Ada | - |  |
| Orbit, Pan, Dolly | Ada | - |  |
| Orbit Around Cursor/Scene/Camera POI, Pan Under Cursor/Camera POI, Dolly Towards/to Cursor/POI | Sebagian | Sedang | Satu ragam tiap alat; AE punya tiga |
| Shape: Rectangle, Ellipse, Star | Sebagian | Sedang | Rounded Rectangle dan Polygon lewat mengubah properti, bukan alat sendiri |
| Pen: Add Vertex, Delete Vertex, Convert Vertex | Ada | - |  |
| Memilih beberapa titik path sekaligus | Ada | - |  |
| Mask Feather Tool | Ada | - |  |
| Type: Horizontal, Vertical | Sebagian | Rendah | Teks tegak lewat properti Orientation |
| Mengetik langsung di viewer | Ada | - |  |
| Brush, Clone Stamp, Eraser | Ada | - |  |
| Refine Edge Tool | Ada | - |  |
| Puppet: Position, Starch, Overlap | Ada | - |  |
| Puppet: Bend Pin dan Advanced Pin (skala dan putaran per pin) | Ada | - |  |
| Puppet: Mesh Density, Expansion, Show Mesh per layer | Ada | - |  |
| Fill dan Stroke di bilah alat | Ada | - |  |
| Zoom Tool (Z) | Belum | Rendah | Zoom hanya dengan roda tetikus dan tombol . dan , |
| Snapping antar layer di viewer, dengan perpanjangan garis tepi | Belum | Sedang | Snap hanya ke guide dan grid |

## Viewer (Composition)
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Zoom, resolusi, kanal, pengaman judul, grid, guide, transparency grid, Region of Interest, snapshot | Ada | - |  |
| 3D view, susunan tampilan, gizmo posisi dan putaran | Ada | - |  |
| 3D Gizmo | Sebagian | Sedang | Gagang skala dan gizmo bersama untuk banyak layer belum ada |
| Exposure | Sebagian | Rendah | Ada di Project Settings, tidak di bawah viewer |
| Draft 3D, Extended Viewer, 3D Ground Plane | Belum | Sedang | Belum ada |
| Motion path | Sebagian | Rendah | Bisa dilengkungkan. Jumlah keyframe yang tampil tidak bisa diatur |
| Region of Interest | Sebagian | Sedang | Memotong tampilan, belum mempercepat render |
| Monitor luar (Mercury Transmit) | Belum | Sedang | Belum ada |

## Panel Project
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Daftar item, folder, cari, seret | Sebagian | Rendah | Tanpa gambar mini di kepala panel dan tanpa keterangan jumlah pemakaian |
| Kolom Type, Size, Frame Rate, In, Out, Comment, File Path, Date | Sebagian | Sedang | Ukuran, fps, durasi, komentar, dan label tampil saat panel dilebarkan. Urutan kolom belum bisa dipilih |
| Warna label item | Ada | - |  |
| Filter Search | Sebagian | Rendah | Hanya nama; Used, Unused, Missing Footage belum ada |
| Project Flowchart | Belum | Rendah | Hanya flowchart komposisi |
| Bits per channel (8, 16, 32) | Tidak berlaku | - | Selalu float 32-bit, lebih teliti tetapi tanpa pilihan |
| Rename, Duplicate, Replace, Open in Footage Panel | Ada | - |  |

## Properti layer
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Anchor Point, Position, Scale, Rotation, Opacity | Ada | - |  |
| 3D: Orientation, X/Y/Z Rotation | Ada | - |  |
| Material Options | Sebagian | Rendah | Termasuk Casts Shadows Only. Metal memakai Metallic pada Geometry Options |
| Geometry Options (ekstrusi) | Sebagian | Sedang | Bevel None, Angular, Round. Concave, Convex, Hole Bevel Depth, dan bahan per sisi belum ada |
| Camera Options: Zoom, Depth of Field, Focus Distance, Aperture, Blur Level | Ada | - |  |
| Camera: Iris Shape, Rotation, Roundness, Aspect Ratio, Diffraction Fringe, Highlight Gain/Threshold/Saturation | Ada | - |  |
| Light Options: Ambient, Point, Spot, Parallel, Cone, Shadow | Ada | - |  |
| Light: Falloff None/Smooth/Inverse Square dengan Radius dan Distance, Environment | Ada | - |  |
| Audio Levels | Sebagian | Rendah | Satu nilai dan Pan, bukan kiri dan kanan terpisah |
| Time Remap | Ada | - |  |
| Label 16 warna | Ada | - |  |
| Layer Comment | Ada | - |  |
| Essential Properties (Master Properties) | Sebagian | Sedang | Nilai per pemakaian, keyframe, ekspresi, Pull, dan Push ada. Mengganti footage lewat Essential Properties belum |
| Motion Blur, Collapse Transformations, Frame Blending, Adjustment, Guide, Shy | Ada | - |  |

## Mask
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Mask Path, Feather, Opacity, Expansion, Inverted, feather per titik | Ada | - |  |
| Mode mask | Sebagian | Sedang | Add, Subtract, Intersect, Difference, None |
| Mode Lighten dan Darken | Ada | - |  |
| Mask Feather X dan Y terpisah | Ada | - |  |
| Free Transform mask dengan klik dua kali | Ada | - |  |
| Track Mask | Ada | - |  |
| Mask Tracker baru (AE 26.3, tombol di timeline) | Sebagian | Rendah | Pelacakannya ada, tombolnya belum |
| Warna mask, kunci mask | Ada | - |  |

## Shape Layer
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Rectangle, Ellipse, Polystar, Path | Ada | - |  |
| Fill, Stroke, Gradient Fill, Gradient Stroke | Ada | - |  |
| Composite (Below/Above Previous in Same Group) dan Blend Mode pada Fill/Stroke | Ada | - |  |
| Blend Mode pada Group | Ada | - |  |
| Stroke Dashes | Ada | - |  |
| Stroke Taper (Start/End Length, Width, Ease) | Ada | - |  |
| Stroke Wave (Amount, Units, Phase) | Ada | - |  |
| Gradient Highlight Length dan Angle | Belum | Rendah | Belum ada |
| Trim Paths, Merge Paths, Offset Paths, Round Corners, Zig Zag, Pucker & Bloat | Ada | - |  |
| Offset Paths: Copies dan Copy Offset | Ada | - |  |
| Twist | Ada | - |  |
| Wiggle Transform | Ada | - |  |
| Wiggle Paths | Ada | - |  |
| Repeater | Ada | - |  |
| Repeater: Composite Above/Below | Ada | - |  |
| Group Transform | Ada | - |  |
| Group Shapes, Ungroup Shapes | Ada | - |  |
| Arah path (reverse path direction) | Belum | Sedang | Belum ada |
| Create Nulls From Paths | Ada | - |  |

## Teks
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Character: Font, Size, Fill, Stroke, Leading, Tracking, Baseline, Scale, Faux, All/Small Caps, Super/Subscript | Ada | - |  |
| Gaya berbeda per huruf | Ada | - |  |
| Kerning | Sebagian | Sedang | Metrics saja. Optical dan kerning per pasangan belum ada |
| Stroke Over Fill / Fill Over Stroke | Ada | - |  |
| Ligatures, Stylistic Sets, Alternates, Hindi Digits (OpenType) | Belum | Rendah | Belum ada |
| Variable Font Axes | Sebagian | Rendah | Weight, Width, Slant, Optical Size |
| Daftar font | Sebagian | Sedang | Favorit, font terakhir, dan filter variable font belum ada |
| Paragraph: rata kiri sampai Justify All, indent, jarak paragraf | Ada | - |  |
| Arah teks kanan ke kiri, Composer (Single-line, Every-line) | Belum | Rendah | Teks Arab belum dijamin benar |
| Paragraph text (kotak teks) | Ada | - |  |
| Path Options | Ada | - |  |
| More Options: Anchor Point Grouping, Grouping Alignment, Fill & Stroke, Inter-Character Blending | Ada | - |  |
| Animator: Position, Scale, Rotation, Opacity, Tracking, Blur, Fill Color | Ada | - |  |
| Animator: Anchor Point, Skew, Skew Axis | Ada | - |  |
| Animator: Stroke Color, Stroke Width | Ada | - |  |
| Animator: Fill Hue, Saturation, Brightness, Opacity; Stroke Hue, Saturation, Brightness, Opacity | Ada | - |  |
| Animator: Line Anchor, Line Spacing, Character Offset, Character Value, Character Range | Sebagian | Rendah | Line Anchor belum |
| Animator: Z Position, per-character 3D | Ada | - |  |
| Animator: Font Weight (variable font) | Ada | - |  |
| Range Selector: Based On, Shape, Start, End, Offset, Amount, Randomize Order | Ada | - |  |
| Range Selector: Units Index, Mode, Smoothness, Ease High, Ease Low | Ada | - |  |
| Wiggly Selector | Sebagian | Rendah | Lock Dimensions belum: kedua sumbu selalu bergerak bersama |
| Expression Selector (textIndex, textTotal, selectorValue) | Ada | - |  |

## Keyframe dan animasi
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Linear, Bezier, Auto Bezier, Hold, Easy Ease, Rove Across Time | Ada | - |  |
| Continuous Bezier | Ada | - | Gagang menyatu, Alt memisahkannya |
| Motion Sketch, Smoother, Wiggler, Mask Interpolation | Ada | - |  |
| Keyframe berlabel warna | Belum | Rendah | Belum ada |
| Alt+tarik keyframe ujung untuk merenggangkan semua | Ada | - |  |
| Preference: default spatial interpolation Linear | Belum | Sedang | Belum ada |

## Render Queue
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Banyak antrean, beberapa Output Module | Ada | - |  |
| Format: H.264, H.265, ProRes 4444, VP9, GIF, PNG, EXR, WAV | Ada | - |  |
| Format: AVI, QuickTime Animation, DNxHR, ProRes 422/LT/Proxy, TIFF, TGA, PSD, JPEG, DPX/Cineon, AIFF, MP3 | Sebagian | Rendah | ProRes 422 HQ/422/LT/Proxy, Animation, DNxHR, AVI, TIFF, Targa, JPEG, DPX, MP3, AIFF ada. Keluaran PSD dan Cineon belum |
| Render Settings: Quality, Proxy Use, Effects, Solo Switches, Guide Layers, Color Depth, Frame Blending, Motion Blur, Time Span, Frame Rate | Ada | - |  |
| Output Module: Channels, Depth, Color (Straight/Premultiplied), Starting # | Ada | - |  |
| Output Module: Resize, Crop, Use Region of Interest | Sebagian | Rendah | Resize dan Crop ada. Use Region of Interest belum |
| Output Module: Post-Render Action (Import, Import & Replace, Set Proxy) | Ada | - |  |
| Output To dengan templat nama [compName]_[####] | Ada | - |  |
| Skip existing files (lanjutkan render berurutan) | Ada | - |  |
| Bit rate target/maksimum, profil H.264, format audio dan sample rate | Ada | - |  |
| Pause, Render in Background, perkiraan sisa waktu, pemberitahuan dan suara selesai | Ada | - |  |
| PNG compression level, segmentasi file, Embed Color Profile | Sebagian | Rendah | Kompresi PNG ada. Segmentasi berkas dan profil warna belum |
| Render dari baris perintah (aerender) | Ada | - | bernka-render |
| Multi-Frame Rendering | Sebagian | Sedang | Satu frame memakai semua inti; beberapa frame sekaligus belum |

## Impor dan format
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| PNG, JPG, WebP, BMP, TIFF, TGA, HDR, EXR, GIF | Ada | - |  |
| HEIC/AVIF, DPX, Cineon, Camera Raw (DNG, CR3, ARW) | Belum | Sedang | Belum ada |
| MP4, MOV, MKV, WebM, AVI, MPEG, WMV, FLV | Ada | - |  |
| R3D, ARRIRAW, MXF, BRAW | Sebagian | Rendah | MXF umumnya terbaca FFmpeg tetapi belum terdaftar; yang lain belum |
| WAV, MP3, AAC, FLAC, OGG, M4A | Ada | - |  |
| AIFF | Ada | - |  |
| PSD | Sebagian | Sedang | Layer Style, adjustment layer, isian gradien, bentuk, Feather dan Density mask, clipping, dan teks yang bisa disunting ada. Pattern, Color Lookup, dan knockout belum |
| Illustrator (.ai), PDF, EPS | Sebagian | Sedang | AI yang disimpan dengan kompatibilitas PDF, serta PDF, menjadi shape layer per layer Illustrator. EPS, gambar di dalam PDF, dan pola belum |
| SVG | Sebagian | Rendah | Menjadi komposisi shape. Filter dilewati, teks menjadi bentuk |
| Model 3D | Sebagian | Sedang | GLB, GLTF, OBJ, STL. Animasi pertama di GLB terbawa; pilihan animasi, kamera, dan lampunya belum |
| Substance (.sbsar), bahan dari layer | Belum | Rendah | Bahan dari layer baru di AE 27.0 |
| Data: JSON, CSV, TSV, mgJSON sebagai footage | Belum | Sedang | CSV hanya untuk render massal |
| Urutan gambar | Ada | - |  |
| MOGRT | Sebagian | Sedang | Template dari After Effects dibuka sebagai komposisi; template dari Premiere Pro tidak bisa. Belum pernah diuji dengan berkas asli |

## Warna
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| 32-bit float, Blend in Linear Light, ACES 1.3 dan 2.0, OCIO | Ada | - |  |
| Working Color Space pilihan (sRGB, Rec.709, Rec.2020, P3) | Belum | Sedang | Hanya lewat OCIO |
| Profil warna per footage | Belum | Sedang | Belum ada |
| HDR (PQ/HLG) pada keluaran | Belum | Sedang | Belum ada |

## 3D
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Kamera, lampu, bayangan, ekstrusi, model, bentuk dasar | Ada | - |  |
| Depth of Field pada model dan mesh sekualitas render fisik | Belum | Rendah | AE 26.3; di sini buram dihitung dari kedalaman |
| Cahaya lingkungan (HDRI) pada layer 3D | Belum | Sedang | Ada di desainer 3D, belum di layer biasa |
| Displacement pada mesh parametrik | Belum | Rendah | AE 26.2 |

## Roto, tracking, dan isi otomatis
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Roto Brush, Select Subject, pilih banyak objek | Ada | - |  |
| Object Matte (AI) | Sebagian | Sedang | Ada model AI di komputer, hasilnya di bawah Object Matte AE 26.2 |
| Track Motion 1, 2, dan 4 titik; planar; 3D Camera Tracker | Ada | - |  |
| Tracker: pilihan jenis dan opsi | Sebagian | Sedang | Affine dan Adaptive Feature, Channel, Process Before Match belum ada |
| 3D Camera Tracker | Sebagian | Rendah | Solusi kamera, null, teks, solid, shadow catcher. Shot Type, Solve Method, dan menghapus titik secara manual belum ada |
| Warp Stabilizer | Sebagian | Rendah | Perspective, Subspace Warp, dan Detailed Analysis belum |
| Content-Aware Fill | Sebagian | Sedang | Tanpa Reference Frame dan mode Object/Surface/Edge Blend yang setara |
| Scene Edit Detection | Belum | Sedang | Belum ada |
| Mocha AE | Tidak berlaku | - | Plugin pihak ketiga. Padanannya Track Mask planar |

## Ekspresi: alat bantu
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Editor ekspresi | Sebagian | Sedang | Dialog sendiri dengan hasil langsung. Tidak bisa diketik di timeline |
| Expression Pick Whip | Ada | - |  |
| Expression Language Menu | Ada | - |  |
| Autocomplete, warna sintaks, nomor baris | Ada | - |  |
| Graph ekspresi setelah dihitung (Post-Expression Graph) | Belum | Sedang | Belum ada |
| Enable/Disable Expressions untuk layer terpilih | Belum | Rendah | Hanya satu per satu |
| Alt+klik stopwatch untuk menambah ekspresi | Ada | - |  |

## Preferences
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| General/Startup: tooltips, Home Screen, Start in Safe Mode, migrate | Belum | Rendah | Belum ada |
| Auto-Save | Sebagian | Sedang | Jeda ada. Jumlah versi, lokasi, dan saat render dimulai belum bisa diatur |
| Project: template proyek baru, folder solid | Belum | Rendah | Belum ada |
| Composition: anchor di tengah untuk shape baru, layer mulai di awal komposisi, split di atas, Position terpisah, switch ke komposisi bersarang | Sebagian | Sedang | Layer mulai di awal komposisi ada. Anchor di tengah untuk shape baru, split di atas, dan Position terpisah belum |
| Previews: kualitas zoom dan warna, Mute saat tidak realtime, jeda cache | Belum | Rendah | Jeda cache tetap |
| Appearance: terang/gelap, warna label di gagang, kecerahan | Belum | Rendah | Tema gelap saja |
| Display: jumlah keyframe motion path, ukuran titik path | Belum | Rendah | Belum ada |
| Grids & Guides: warna, jarak, pembagian, batas aman | Ada | - |  |
| Labels: nama dan warna, label bawaan tiap jenis layer | Ada | - |  |
| Type: ukuran pratinjau font, font terakhir | Belum | Rendah | Belum ada |
| Import: durasi gambar diam, fps urutan gambar, alpha tak berlabel, reload otomatis | Ada | - |  |
| Output: nama dan folder bawaan, suara saat selesai | Ada | - |  |
| Audio Hardware: pilih perangkat, buffer, sample rate | Ada | - |  |
| Media & Disk Cache | Ada | - |  |
| Memory & CPU | Sebagian | Sedang | Batas cache ada. Cadangan RAM untuk aplikasi lain dan jumlah inti belum |
| 3D: perilaku tombol 1 sampai 6, arah roda | Belum | Rendah | Belum ada |

## Fitur baru AE 26.0 sampai 27.0
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| 26.0 Parametric meshes, lampu dan bayangan | Sebagian | Rendah | Ada; bahan Substance belum |
| 26.0 Variable Font Axes, impor SVG | Ada | - |  |
| 26.0 Lossless Compressed Playback | Belum | Rendah | Cache disk ada, tanpa pilihan kompresi |
| 26.0 Distortion, Compressor, Gate | Ada | - |  |
| 26.0 Modify Default Camera Settings, Single 3D Gizmo | Belum | Rendah | Belum ada |
| 26.2 Quick Apply, Proportional Scrubbing, Unmult | Ada | - |  |
| 26.3 Mask Tracker baru, Curl Noise | Sebagian | Rendah | Ada, tanpa tombol di timeline |
| 26.3 Copy Frame to Clipboard, paste SVG/Illustrator | Sebagian | Rendah | Copy Frame ada di Windows. Menempel SVG/Illustrator belum |
| 26.5 ACES 2.0 | Ada | - |  |
| 26.5 Color labels for effects, fungsi Guides baru, simpan hasil Object Matte di disk | Belum | Rendah | Belum ada |
| 27.0 AI Assistant | Tidak berlaku | - | Perlu layanan AI daring; bukan janji |
| 27.0 Contour Paint, De-esser, Auto-Save dan pemulihan | Sebagian | Rendah | Padanan Contour Lines, De-esser, dan pemulihan ada |
| 27.0 Layer sebagai bahan 3D, bahan pada teks dan shape 3D | Belum | Sedang | Texture Layer hanya pada bentuk dasar |
| 27.0 Teks Illustrator, PNG compression, item terakhir di Quick Apply | Sebagian | Rendah | PNG compression ada; teks Illustrator masuk sebagai bentuk |
| 27.0 Panel Adobe Stock | Tidak berlaku | - | Terikat layanan Adobe |

## Efek
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Curves | Sebagian | Sedang | Belum ada: Alpha, mode pensil, simpan/muat kurva |
| Levels | Sebagian | Rendah | Kanal terpisah lewat Levels (Individual Controls). Histogram belum |
| Hue/Saturation | Ada | - |  |
| Exposure | Sebagian | Rendah | Belum ada: Individual Channels, Bypass Linear Light |
| Gaussian Blur | Ada | - |  |
| Fast Box Blur | Ada | - |  |
| Camera Lens Blur | Sebagian | Sedang | Belum ada: Iris Rotation, Roundness, Aspect Ratio, Diffraction Fringe, Blur Map Layer, Specular Brightness |
| Directional Blur | Ada | - |  |
| Radial Blur | Sebagian | Rendah | Belum ada: Antialiasing |
| Glow | Ada | - |  |
| Drop Shadow | Ada | - |  |
| Fill | Sebagian | Sedang | Belum ada: Fill Mask, All Masks, Invert, Horizontal/Vertical Feather |
| Stroke | Ada | - |  |
| Gradient Ramp | Ada | - |  |
| 4-Color Gradient | Sebagian | Rendah | Belum ada: Jitter, Blending Mode |
| Fractal Noise | Ada | - |  |
| Turbulent Noise | Sebagian | Sedang | Kendali lengkap Transform dan Sub Settings |
| Turbulent Displace | Ada | - |  |
| Displacement Map | Sebagian | Sedang | Belum ada: Displacement Map Behavior, Edge Behavior Wrap Pixels, Expand Output |
| Corner Pin | Ada | - |  |
| Bezier Warp | Sebagian | Rendah | Belum ada: Quality |
| Warp | Ada | - |  |
| Warp Stabilizer | Sebagian | Rendah | Perspective, Subspace Warp, dan Detailed Analysis belum |
| Linear Color Key | Sebagian | Sedang | Belum ada: View, Preview, pipet tambah/kurang |
| Extract | Sebagian | Rendah | Belum ada: Histogram |
| Set Matte | Sebagian | Rendah | Belum ada: If Layer Sizes Differ: Stretch, Composite Matte with Original, Premultiply |
| Roughen Edges | Sebagian | Sedang | Belum ada: Fractal Influence, Stretch Width or Height, Cycle Evolution |
| Motion Tile | Sebagian | Sedang | Belum ada: Phase, Horizontal Phase Shift |
| Mosaic | Sebagian | Sedang | Belum ada: Sharp Colors |
| Posterize | Ada | - |  |
| Scribble | Sebagian | Sedang | Belum ada: Fill Type (7 jenis), Edge Options, Path Overlap, Curviness/Spacing Variation, Fill Paths Sequentially, Wiggle Type |
| Audio Spectrum | Ada | - |  |
| Audio Waveform | Sebagian | Sedang | Belum ada: Path, Audio Offset, Softness, Random Seed, Waveform Options, Display Options |
| Lens Flare | Sebagian | Rendah | Belum ada: Lens Type (50-300mm Zoom, 35mm Prime, 105mm Prime) |
| Shatter | Sebagian | Rendah | Custom Shatter Map, Corner Pins, dan Material belum |
| Card Dance | Sebagian | Sedang | Belum ada: Rotation Order, Transformation Order, Camera System Comp Camera/Corner Pins, Lighting, Material |
| Card Wipe | Sebagian | Sedang | Belum ada: Gradient Layer, Camera System, Lighting, Material, Position/Rotation Jitter |
| Linear Wipe | Ada | - |  |
| Radial Wipe | Ada | - |  |
| Echo | Ada | - |  |
| Timewarp | Sebagian | Rendah | Kendali lebih banyak dari AE lewat Motion Retime, tetapi namanya berbeda |
| Time Displacement | Sebagian | Rendah | Belum ada: If Layer Sizes Differ |
| Lumetri Color | Sebagian | Sedang | Tombol Auto, pipet HSL, dan HDR belum |
| Colorama | Sebagian | Rendah | Roda warna diganti gradien bebas; Composite Over Layer belum |
| Tint | Ada | - |  |
| Tritone | Ada | - |  |
| 3D Camera Tracker | Sebagian | Sedang | Belum ada: Shot Type, Show Track Points, Solve Method, Average Error |
| Numbers | Sebagian | Rendah | Belum ada: Bold/Italic, Stroke, Tracking, Proportional Spacing, jenis Timecode/Date lengkap |
| Timecode | Sebagian | Rendah | Belum ada: Time Units, Drop Frame |
| Vegas | Ada | - |  |
| Particle Playground | Sebagian | Sedang | Padanan Particle Studio. Grid, Layer Exploder, Particle Exploder, Wall, Property Mapper tidak ada |
| CC Particle World | Sebagian | Rendah | Semua jenis fisika, lantai, tekstur, dan kamera efek ada; Light Direction belum |
| CC Particle Systems II | Ada | - | Padanan Particle Studio |
| Advanced Lightning | Sebagian | Sedang | Belum ada: Alpha Obstacle, Decay, Decay Main Core, Expert Settings (Complexity, Min Forkdistance, Termination Threshold, Fractal Type) |
| Radio Waves | Sebagian | Sedang | Belum ada: Wave Type Image Contours dan Mask, Render Quality, Velocity, Reflection, Profile |
| Write-on | Sebagian | Rendah | Belum ada: Brush Time Properties |
| Optics Compensation | Sebagian | Sedang | Belum ada: Reverse Lens Distortion, FOV Orientation, Optimal Pixels, Resize |
| Transform | Ada | - |  |
| Cell Pattern | Sebagian | Sedang | Hanya 3 pola dari 12, Overflow, Tiling Options, Cycle Evolution |
| Grid | Sebagian | Rendah | Belum ada: Size From, Feather, Invert Grid, Blending Mode |
| Checkerboard | Sebagian | Rendah | Belum ada: Size From, Feather, Blending Mode |
| Circle | Sebagian | Rendah | Belum ada: Edge, Invert Circle, Blending Mode |
| Beam | Sebagian | Rendah | Belum ada: 3D Perspective |
| CC Light Sweep | Ada | - |  |
| Compound Blur | Sebagian | Rendah | Belum ada: If Layer Sizes Differ |
| Unsharp Mask | Ada | - |  |
| Remove Grain | Sebagian | Rendah | Belum ada: Viewing Mode, Passes, Fine Tuning, Unsharp Mask, Sampling |
| Match Grain | Sebagian | Rendah | Belum ada: Viewing Mode, Channel Intensities, Application, Blend |
| Add Grain | Sebagian | Sedang | Belum ada: Preset film, Softness, Aspect Ratio, Channel, Color, Application, Animation Speed |
| Selective Color | Ada | - |  |
| Photo Filter | Ada | - |  |
| Black & White | Ada | - |  |
| Shadow/Highlight | Sebagian | Rendah | Belum ada: Auto Amounts, Temporal Smoothing, kendali terpisah untuk Shadow dan Highlight, Black/White Clip |
| Color Balance | Sebagian | Sedang | Belum ada: Preserve Luminosity |
| Channel Mixer | Ada | - |  |
| Change to Color | Sebagian | Rendah | Toleransi terpisah Hue/Lightness/Saturation, View Correction Matte |
| Foam | Sebagian | Sedang | Belum ada: View, Bounce Velocity, Popping, Stickiness, Zoom, Universe Size, Flow Map, Reflection |
| Caustics | Sebagian | Rendah | Refraction ke tepi layer belum |
| Parametric EQ | Sebagian | Rendah | Kendali berbeda: shelf dan mid, bukan tiga Band bebas |
| Reverb | Ada | - |  |
| 3D Channel Extract | Ada | - |  |
| Cryptomatte | Ada | - |  |
| Depth Matte | Ada | - |  |
| Depth of Field | Ada | - |  |
| EXtractoR | Ada | - |  |
| Fog 3D | Ada | - |  |
| ID Matte | Sebagian | Rendah | Belum ada: Use Coverage |
| IDentifier | Ada | - |  |
| Backwards | Ada | - |  |
| Bass & Treble | Ada | - |  |
| Delay | Sebagian | Rendah | Dry Out dan Wet Out menjadi satu Mix |
| Flange & Chorus | Sebagian | Rendah | Belum ada: Invert Phase, Stereo Voices, Dry Out |
| High-Low Pass | Sebagian | Rendah | Dry Out |
| Modulator | Ada | - |  |
| Stereo Mixer | Ada | - |  |
| Tone | Sebagian | Rendah | Belum ada: Frequency 4 dan 5 |
| Bilateral Blur | Sebagian | Rendah | Belum ada: Colorize, pengaturannya lewat Smart Blur |
| Camera-Shake Deblur | Sebagian | Rendah | Belum ada: Deblur Method, Shutter Angle |
| CC Cross Blur | Sebagian | Rendah | Belum ada: Repeat Edge Pixels |
| CC Radial Blur | Sebagian | Rendah | Belum ada: Quality dan enam jenis blur perlu disamakan |
| CC Radial Fast Blur | Ada | - |  |
| CC Vector Blur | Sebagian | Rendah | Belum ada: Revolutions |
| Channel Blur | Sebagian | Rendah | Belum ada: Blur Dimensions |
| Sharpen | Ada | - |  |
| Smart Blur | Sebagian | Rendah | Belum ada: Mode Edge Only dan Overlay Edge |
| Arithmetic | Ada | - |  |
| Blend | Ada | - |  |
| Calculations | Sebagian | Rendah | Belum ada: Stretch Second Layer to Fit |
| CC Composite | Ada | - |  |
| Channel Combiner | Sebagian | Rendah | Belum ada: Use 2nd Layer, To, pilihan konversi lengkap |
| Compound Arithmetic | Sebagian | Rendah | Belum ada: Stretch Second Source to Fit |
| Invert | Ada | - |  |
| Minimax | Sebagian | Rendah | Belum ada: Don't Shrink Edges |
| Remove Color Matting | Ada | - |  |
| Set Channels | Sebagian | Rendah | Belum ada: If Layer Sizes Differ |
| Shift Channels | Ada | - |  |
| Solid Composite | Ada | - |  |
| Auto Color | Sebagian | Rendah | Belum ada: Temporal Smoothing, Scene Detect |
| Auto Contrast | Sebagian | Rendah | Belum ada: Temporal Smoothing, Scene Detect |
| Auto Levels | Sebagian | Rendah | Belum ada: Temporal Smoothing, Scene Detect |
| Brightness & Contrast | Ada | - |  |
| Broadcast Colors | Ada | - |  |
| CC Color Neutralizer | Ada | - |  |
| CC Color Offset | Ada | - |  |
| CC Kernel | Ada | - |  |
| CC Toner | Ada | - |  |
| Change Color | Sebagian | Rendah | Belum ada: Invert Color Correction Mask |
| Color Link | Sebagian | Rendah | Belum ada: Clip |
| Color Stabilizer | Sebagian | Rendah | Padanan Flicker Removal. Set Frame, Black/Mid/White Point tidak ada |
| Equalize | Ada | - |  |
| Gamma/Pedestal/Gain | Ada | - |  |
| Leave Color | Ada | - |  |
| OCIO CDL Transform | Belum | Rendah | Belum ada |
| OCIO Color Space Transform | Sebagian | Rendah | Digabung di OpenColorIO Transform |
| OCIO Display Transform | Sebagian | Rendah | Lewat View Transform proyek, bukan efek |
| OCIO File Transform | Belum | Rendah | Belum ada sebagai efek |
| OCIO Look Transform | Belum | Rendah | Belum ada |
| PS Arbitrary Map | Ada | - |  |
| Vibrance | Ada | - |  |
| Video Limiter | Ada | - |  |
| Bulge | Sebagian | Rendah | Belum ada: Taper Radius, Pinning, Antialiasing |
| CC Bend It | Sebagian | Rendah | Belum ada: Start, End dan Render Prestart/Distort; batangnya tidak berupa dua titik bebas |
| CC Bender | Ada | - |  |
| CC Blobbylize | Sebagian | Rendah | Belum ada: Light Type, Ambient/Diffuse lengkap, Metal |
| CC Flo Motion | Sebagian | Rendah | Belum ada: Tile Edges, Antialiasing |
| CC Griddler | Ada | - |  |
| CC Lens | Ada | - |  |
| CC Page Turn | Sebagian | Rendah | Belum ada: Controls (Classic UI, sudut), Render Front/Back Page |
| CC Power Pin | Sebagian | Sedang | Belum ada: Perspective, Unstretch, Expansion |
| CC Ripple Pulse | Ada | - |  |
| CC Slant | Sebagian | Rendah | Belum ada: Set Color, Color |
| CC Smear | Ada | - |  |
| CC Split | Ada | - |  |
| CC Split 2 | Sebagian | Rendah | Belum ada: Split 1 dan Split 2 terpisah |
| CC Tiler | Ada | - |  |
| Detail-preserving Upscale | Sebagian | Sedang | Belum ada: Fit to Comp Width/Height, Alpha |
| Liquify | Sebagian | Sedang | Belum ada: Warp Mesh Offset, Reconstruct, View Mesh, alat Shift Pixels/Reflection/Turbulence |
| Magnify | Sebagian | Rendah | Belum ada: Shape Square, Link, Blending Mode, Resize Layer |
| Mesh Warp | Sebagian | Sedang | Jala tetap 4x4; AE bisa sampai 31x31 |
| Mirror | Ada | - |  |
| Offset | Sebagian | Rendah | Belum ada: Blend With Original |
| Polar Coordinates | Ada | - |  |
| Reshape | Sebagian | Sedang | Belum ada: Elasticity, Correspondence Points |
| Ripple | Sebagian | Sedang | Belum ada: Type of Conversion, Ripple Phase, Radius per sumbu |
| Rolling Shutter Repair | Sebagian | Rendah | Belum ada: Method Warp/Pixel Motion, Detailed Analysis |
| Smear | Ada | - |  |
| Spherize | Ada | - |  |
| Twirl | Ada | - |  |
| Wave Warp | Sebagian | Sedang | Belum ada: 9 jenis gelombang (ada 5), Pinning, Antialiasing |
| 3D Point Control | Ada | - |  |
| Angle Control | Ada | - |  |
| Checkbox Control | Ada | - |  |
| Color Control | Ada | - |  |
| Dropdown Menu Control | Ada | - |  |
| Layer Control | Ada | - |  |
| Point Control | Ada | - |  |
| Slider Control | Ada | - |  |
| CC Glue Gun | Ada | - |  |
| CC Light Burst 2.5 | Ada | - |  |
| CC Light Rays | Sebagian | Sedang | Belum ada: Radius, Warp Softness, Shape, Color from Source, Transfer Mode |
| CC Threads | Ada | - |  |
| Ellipse | Ada | - |  |
| Eyedropper Fill | Ada | - |  |
| Fractal | Sebagian | Rendah | Belum ada: Post-Inversion Offset, High Quality Settings |
| Paint Bucket | Sebagian | Rendah | Belum ada: View Threshold, Stroke, Blending Mode |
| VR Blur | Sebagian | Rendah | Belum ada: Horizontal/Vertical Field of View |
| VR Chromatic Aberrations | Ada | - |  |
| VR Color Gradients | Sebagian | Rendah | Belum ada: Delapan titik (ada lima) |
| VR Converter | Ada | - |  |
| VR De-Noise | Sebagian | Rendah | Belum ada: Noise Type |
| VR Digital Glitch | Sebagian | Rendah | Belum ada: Color Evolution, Point of Interest, Geometry X/Y |
| VR Fractal Noise | Ada | - |  |
| VR Glow | Ada | - |  |
| VR Plane to Sphere | Sebagian | Rendah | Belum ada: Stereoscopic Disparity |
| VR Rotate Sphere | Ada | - |  |
| VR Sharpen | Ada | - |  |
| VR Sphere To Plane | Ada | - |  |
| Advanced Spill Suppressor | Sebagian | Sedang | Belum ada: Method Ultra (Key Color, Tolerance, Spill Range, Desaturate, Luma Correction) |
| CC Simple Wire Removal | Sebagian | Rendah | Belum ada: Mirror Blend, Slope, Frame Offset |
| Color Difference Key | Sebagian | Rendah | Padanan Green Screen Pro; cara kerja Partial A/B tidak ada |
| Color Range | Sebagian | Rendah | Belum ada: Min/Max per kanal, Color Space Lab/YUV/RGB |
| Difference Matte | Ada | - |  |
| Inner/Outer Key | Sebagian | Rendah | Belum ada: Additional Foreground/Background, Cleanup Foreground/Background |
| Key Cleaner | Ada | - |  |
| Keylight (1.2) | Sebagian | Rendah | Koreksi warna, mask dalam/luar, rollback, dan Replace Method ada; kurva koreksi tepi belum |
| Matte Choker | Ada | - |  |
| Refine Hard Matte | Sebagian | Rendah | Belum ada: Use Motion Blur, Increase Decontamination Radius, Chatter Reduction |
| Refine Soft Matte | Sebagian | Rendah | Belum ada: Calculate Edge Details, Additional Edge Radius, View Edge Region |
| Simple Choker | Sebagian | Rendah | Belum ada: View Final Output/Matte |
| Dust & Scratches | Ada | - |  |
| Median | Sebagian | Rendah | Belum ada: Operate on Alpha Channel |
| Noise | Sebagian | Rendah | Belum ada: Clipping |
| Noise Alpha | Sebagian | Rendah | Belum ada: Noise Options (Cycle Noise), Overflow |
| Noise HLS | Ada | - |  |
| Noise HLS Auto | Sebagian | Rendah | Lewat Noise HLS |
| Basic 3D | Ada | - |  |
| Basic Text | Sebagian | Rendah | Efek lama. Diganti Text Layer |
| Color Key | Sebagian | Rendah | Efek lama. Diganti Color Range |
| Lightning | Sebagian | Rendah | Efek lama. Diganti Advanced Lightning |
| Luma Key | Sebagian | Rendah | Belum ada: Tolerance, Edge Thin |
| Path Text | Sebagian | Rendah | Efek lama. Diganti Follow First Mask Path |
| Reduce Interlace Flicker | Belum | Rendah | Belum ada |
| Spill Suppressor | Sebagian | Rendah | Diganti Advanced Spill Suppressor |
| mocha shape | Sebagian | Rendah | Diganti Track Mask |
| 3D Glasses | Sebagian | Rendah | Belum ada: Balance, Vertical Alignment, Units |
| Bevel Alpha | Sebagian | Rendah | Belum ada: Light Color |
| Bevel Edges | Ada | - |  |
| CC Cylinder | Sebagian | Sedang | Belum ada: Position X/Y/Z, Rotation 3 sumbu lengkap, Light dan Shading |
| CC Environment | Sebagian | Rendah | Belum ada: Mapping (Spherical, Probe, Vertical Cross), Filter Environment |
| CC Sphere | Sebagian | Sedang | Belum ada: Light Height/Color, Reflective, Roughness, Metal, Reflection Map |
| CC Spotlight | Sebagian | Rendah | Belum ada: Render (8 jenis), Gel Layer |
| Radial Shadow | Sebagian | Rendah | Belum ada: Render Glass Edge, Color Influence, Resize Layer |
| CC Ball Action | Sebagian | Rendah | Belum ada: Rotation Axis, Twist Property, Scatter, Instability Steps |
| CC Bubbles | Ada | - |  |
| CC Drizzle | Sebagian | Rendah | Belum ada: Light dan Shading lengkap |
| CC Hair | Ada | - |  |
| CC Mr. Mercury | Ada | - |  |
| CC Pixel Polly | Sebagian | Rendah | Padanan Shatter; Force Center, Start Time sederhana |
| CC Rainfall | Sebagian | Sedang | Padanan Snow & Rain. Scene Depth, Background Reflection, Extras tidak ada |
| CC Scatterize | Sebagian | Rendah | Belum ada: Left/Right Twist, Transfer Mode |
| CC Snowfall | Sebagian | Sedang | Padanan Snow & Rain. Scene Depth, Variation, Background Illumination tidak ada |
| CC Star Burst | Sebagian | Rendah | Padanan Star Field; tidak memakai warna layer |
| Wave World | Sebagian | Rendah | Belum ada: Simulation Grid, Ground (Steepness, Height), Prefill |
| Brush Strokes | Sebagian | Rendah | Padanan Oil Paint. Stroke Length, Density, Randomness, Paint Surface tidak ada |
| Cartoon | Sebagian | Rendah | Belum ada: Render, Detail Radius/Threshold, Advanced (Edge Enhancement, Edge Black Level) |
| CC Block Load | Ada | - |  |
| CC Burn Film | Ada | - |  |
| CC Glass | Sebagian | Rendah | Belum ada: Property, Light dan Shading lengkap |
| CC HexTile | Ada | - |  |
| CC Kaleida | Sebagian | Sedang | Belum ada: Mirroring (9 jenis), Floating Center, Size |
| CC Mr. Smoothie | Ada | - |  |
| CC Plastic | Sebagian | Rendah | Padanan Glass Relief; Shading tidak lengkap |
| CC RepeTile | Sebagian | Sedang | Belum ada: Expand per sisi dan 10 jenis Tiling; padanannya Motion Tile |
| CC Threshold | Sebagian | Rendah | Belum ada: Channel, Invert, Blend w. Original |
| CC Threshold RGB | Ada | - |  |
| CC Vignette | Sebagian | Rendah | Belum ada: Angle of View, Center, Pin Highlights |
| Color Emboss | Ada | - |  |
| Emboss | Sebagian | Rendah | Belum ada: Blend With Original |
| Find Edges | Ada | - |  |
| Scatter | Ada | - |  |
| Strobe Light | Sebagian | Rendah | Belum ada: Strobe Operator |
| Texturize | Ada | - |  |
| Threshold | Ada | - |  |
| CC Force Motion Blur | Sebagian | Rendah | Padanan Vector Motion Blur |
| CC Wide Time | Sebagian | Rendah | Belum ada: Native Motion Blur |
| Pixel Motion Blur | Ada | - | Lewat Vector Motion Blur |
| Posterize Time | Ada | - |  |
| Time Difference | Ada | - |  |
| Block Dissolve | Sebagian | Rendah | Belum ada: Block Width dan Height terpisah |
| CC Glass Wipe | Sebagian | Sedang | Padanan Gradient Wipe; tanpa pembiasan kaca |
| CC Grid Wipe | Ada | - |  |
| CC Image Wipe | Sebagian | Rendah | Padanan Gradient Wipe; Property dan Blur tidak ada |
| CC Jaws | Ada | - |  |
| CC Light Wipe | Sebagian | Rendah | Belum ada: Color from Source, Reverse Transition |
| CC Line Sweep | Ada | - |  |
| CC Radial ScaleWipe | Ada | - |  |
| CC Scale Wipe | Ada | - |  |
| CC Twister | Sebagian | Rendah | Belum ada: Shading |
| CC WarpoMatic | Ada | - |  |
| Gradient Wipe | Sebagian | Rendah | Belum ada: Gradient Placement |
| Iris Wipe | Sebagian | Sedang | Belum ada: Outer/Inner Radius, Use Inner Radius |
| Venetian Blinds | Ada | - |  |
| Apply Color LUT | Ada | - |  |
| CC Overbrights | Ada | - |  |
| Cineon Converter | Sebagian | Rendah | Belum ada: Internal Black/White Point |
| Color Profile Converter | Sebagian | Sedang | Lewat OCIO; profil ICC tidak didukung |
| Grow Bounds | Ada | - |  |
| HDR Compander | Ada | - |  |
| HDR Highlight Compression | Ada | - |  |
| Distortion, Compressor, Gate, De-esser | Sebagian | Rendah | Kendalinya disederhanakan |
| Mocha AE | Tidak berlaku | - | Plugin pihak ketiga Boris FX |
| Cineware | Tidak berlaku | - | Terikat Maxon Cinema 4D |
| PathMaster | Tidak berlaku | - | Efek internal AE |

## Pintasan papan tombol
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Select All, Deselect All (Ctrl+A, Ctrl+Shift+A, F2) | Ada | - |  |
| Rename (Enter), Duplicate, Undo, Redo, Quit | Ada | - |  |
| Pindah urutan layer (Ctrl+Alt+Panah) | Ada | - |  |
| Perluas pilihan ke layer berikut (Ctrl+Shift+Panah) | Ada | - |  |
| Purge all memory (Ctrl+Alt+/ angka) | Belum | Rendah | Lewat menu |
| New/Open/Save/Save As/Increment and Save/Project Settings/Preferences | Ada | - |  |
| Panel Tools, Paint, Brushes (Ctrl+1, Ctrl+8, Ctrl+9) | Belum | Rendah | Panelnya belum ada |
| Info, Preview, Audio, Effects & Presets, Character, Paragraph, Effect Controls, Project, Render Queue | Ada | - |  |
| Pindah ruang kerja (Shift+F10, F11, F12) | Ada | - |  |
| Tutup panel/viewer (Ctrl+W) | Ada | - |  |
| Perbesar panel (`) | Ada | - | Hanya viewer |
| Pindah Composition/Timeline (\) | Belum | Rendah | Belum ada |
| Composition Mini-Flowchart (Tab), komposisi terakhir (Shift+Esc) | Ada | - |  |
| Work area B/N, Ctrl+Alt+B, Trim Comp, New Comp from Selection | Ada | - |  |
| J/K, Home/End, Page Up/Down, Shift, Ctrl+Panah, I/O, D | Ada | - |  |
| In/Out point berikutnya (Ctrl+Alt+Shift+Kiri/Kanan) | Ada | - |  |
| Spasi, Shift+Spasi | Ada | - |  |
| Numpad 0, Shift+Numpad 0, Alt+Numpad 0, Numpad . dan * terpisah | Belum | Tinggi | Papan angka dianggap sama dengan angka biasa |
| Scrub audio (Ctrl+tarik) | Ada | - |  |
| Snapshot F5 sampai F8 | Ada | - |  |
| Fast Previews (Ctrl+Alt+1 sampai 5) | Ada | - |  |
| Kanal (Alt+1 sampai 4) | Sebagian | Rendah | Alpha Boundary, Alpha Overlay, dan kanal berwarna belum |
| Zoom . , / Shift+/ dan resolusi Ctrl+J, Ctrl+Shift+J | Ada | - |  |
| Grid, guide, ruler, title safe, snap | Ada | - |  |
| Caps Lock menghentikan pembaruan gambar | Belum | Sedang | Belum ada |
| Proportional Grid (Alt+'), View Options (Ctrl+Alt+U), resolusi Custom (Ctrl+Alt+J) | Belum | Rendah | Belum ada |
| Impor (Ctrl+I) | Sebagian | Sedang | Ctrl+Alt+I di AE membuka Multiple Files; di sini membuka Subtitles |
| Ganti sumber layer (Ctrl+Alt+/), atau Alt+tarik footage ke layer | Ada | - |  |
| Interpret, Replace, Reload, Add to Comp | Ada | - |  |
| Set Proxy (Ctrl+Alt+P) | Belum | Rendah | Dipakai untuk Track Mask |
| Edit Original (Ctrl+E) | Ada | - |  |
| Remove All Effects, Last Effect | Ada | - |  |
| Last Animation Preset (Ctrl+Alt+Shift+F) | Belum | Rendah | Belum ada |
| Alat V H W Y Q G C, Ctrl+T, Ctrl+B, Ctrl+P, Alt+W | Ada | - |  |
| Menekan tombol alat berulang untuk berganti ragam | Sebagian | Sedang | Q, G, dan C perlu berputar antar bentuk seperti AE |
| Zoom Tool (Z) | Belum | Rendah | Belum ada |
| New Solid, Null, Adjustment, Text, Light, Camera, Layer Settings | Ada | - |  |
| Pilih layer menurut nomor (papan angka) | Belum | Sedang | Belum ada |
| Layer atas/bawah (Ctrl+Atas/Bawah), Lock, Unlock, [ ] Alt+[ Alt+] | Ada | - |  |
| F4 dan Shift+F4 (kolom Switches/Modes, Parent) | Ada | - |  |
| Kualitas (Ctrl+U), Sampling (Alt+B) | Ada | - |  |
| Stretch In/Out ke waktu sekarang (Ctrl+Shift+, dan Ctrl+Alt+,) | Ada | - |  |
| Precompose, Split, Time Remap, Time-Reverse, mode campuran | Ada | - |  |
| Lipat/buka layer terpilih (Ctrl+`) | Ada | - |  |
| A P S R T M F E L U, UU, EE, LL, MM, TT, RR, AA, SS | Ada | - |  |
| FF dan PP | Belum | Rendah | Belum ada |
| Alt+Shift+huruf menambah keyframe | Sebagian | Rendah | P, S, R, T saja |
| Nilai pasti: Ctrl+Shift+P, Ctrl+Shift+R, Ctrl+Shift+O, Ctrl+Alt+O | Belum | Rendah | Belum ada |
| Panah 1 piksel, Shift+Panah 10 piksel | Ada | - |  |
| Numpad + dan - untuk putaran, skala, opasitas | Belum | Sedang | Belum ada |
| Klik dua kali alat Selection/Rotation untuk mengembalikan nilai | Belum | Rendah | Belum ada |
| Fit to Comp, Width, Height, Center | Ada | - |  |
| F10, F11, F12 untuk tampilan 3D | Sebagian | Rendah | Ada; Esc ke tampilan sebelumnya belum |
| 1, 2, 3 (orbit, pan, dolly) dan 4, 5, 6 (gizmo) | Belum | Sedang | Angka dipakai untuk marker |
| Keyframe: F9, Shift+F9, Ctrl+Shift+F9, Ctrl+Alt+K/H, Ctrl+Shift+K, Alt+Panah, Shift+F3 | Ada | - |  |
| Ctrl+klik keyframe (Linear/Auto Bezier), Ctrl+Alt+klik (Hold) | Ada | - |  |
| Teks: rata, kapital, ukuran, leading, tracking, baseline (sekitar 25 pintasan) | Ada | - |  |
| Mask: Ctrl+Shift+I, Ctrl+Shift+F, Ctrl+Shift+M, Alt+` | Sebagian | Rendah | Ctrl+Shift+F dan lainnya lewat menu |
| Mask: huruf A S I D F N untuk mode | Belum | Rendah | Belum ada |
| Brush: Ctrl+tarik ukuran dan kekerasan, Alt+klik sumber | Sebagian | Rendah | Ada; Shift menyambung coretan, X/D warna, angka untuk opasitas belum |
| Shape: panah saat menggambar untuk jumlah titik dan sudut, Spasi memindahkan | Belum | Sedang | Belum ada |
| Group/Ungroup Shapes (Ctrl+G, Ctrl+Shift+G) | Ada | - |  |
| Marker: 0-9, Shift+0-9, *, Ctrl+klik | Sebagian | Rendah | Alt+klik untuk jarak antar marker belum |
| Titik pelacak digeser dengan panah | Belum | Rendah | Belum ada |
| Render Queue (Ctrl+M, Ctrl+Shift+/), Save Frame (Ctrl+Alt+S) | Ada | - |  |
| Adobe Media Encoder (Ctrl+Alt+M) | Tidak berlaku | - | Terikat Adobe; di sini Track Camera |

## Ekspresi: fungsi
| Item | Status | Prioritas | Catatan |
|---|---|---|---|
| Global (8 dari 10) | Ada | - |  |
| Konversi waktu (6 dari 6) | Ada | - |  |
| Vektor (11 dari 11) | Ada | - |  |
| Acak (6 dari 6) | Ada | - |  |
| Interpolasi (5 dari 5) | Ada | - |  |
| Warna (3 dari 3) | Ada | - |  |
| Matematika lain (2 dari 2) | Ada | - |  |
| Komposisi (20 dari 22) | Ada | - |  |
| Layer umum (30 dari 30) | Ada | - |  |
| Layer audio (0 dari 1) | Ada | - |  |
| Layer 3D (4 dari 14) | Sebagian | Rendah | materialOption dan semua nilainya ada; metal lewat geometryOption |
| Ruang koordinat (8 dari 9) | Ada | - |  |
| Kamera (7 dari 16) | Ada | - |  |
| Lampu (7 dari 8) | Ada | - |  |
| Efek (4 dari 4) | Ada | - |  |
| Mask (5 dari 5) | Ada | - |  |
| Properti (24 dari 26) | Ada | - |  |
| Keyframe (3 dari 3) | Ada | - |  |
| Proyek (0 dari 3) | Ada | - |  |
| Marker (4 dari 11) | Sebagian | Rendah | Semua nama dikenali. Chapter, URL, dan cue point selalu kosong karena marker kita tidak menyimpannya |
| Path (8 dari 8) | Ada | - |  |
| Data (0 dari 6) | Belum | Sedang | Belum ada: sourceText, sourceData, dataValue([0,0]), dataKeyCount([0]), dataKeyTimes([0]), dataKeyValues([0]) |
| Teks (11 dari 24) | Sebagian | Rendah | Gaya huruf dan gaya sebagian huruf ada. setDirection dan jenis Digit belum |
| JavaScript (19 dari 25) | Sebagian | Rendah | eval ada. class, Date, Map, Set, dan generator belum |
