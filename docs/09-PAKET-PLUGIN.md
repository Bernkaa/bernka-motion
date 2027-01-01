# Paket plugin bawaan

Daftar ini sama dengan **Effect > Manage Plugins > Included**. Semua efek ditulis dari nol. Nama plugin di kolom judul hanya penunjuk alur kerja yang mirip, bukan isi atau buatan pemilik nama tersebut, dan hasilnya tidak sama per piksel.

## Paket utama

### Look Designer (seperti Magic Bullet Looks)

Look sinematik siap pakai, rantai alat kamera sampai film, dan scope.

Effect Stack, Input Transform, Film Look, 4-Way Color, Color Grade, Blockbuster Grade, Film Curve, Selective Color, Photo Filter, Vintage Color Process, Bleach Bypass, Halation, Optical Diffusion, Haze, Anamorphic Streak, Edge Softness, Tilt-Shift, Graduated Filter, Spot Exposure, Shadow/Highlight, Shutter Streak, Telecine Net, Duotone, Skin Retouch, Apply Color LUT.

### Twitch (seperti Twitch)

Hentakan acak pada blur, warna, cahaya, skala, geseran, dan waktu. Bisa mengikuti musik.

Twitch, Strobe Light, Flashbulbs, Camera Shake.

### Particle & Form Suite (seperti Trapcode Suite)

Partikel 3D berlapis, grid, permukaan, garis 3D, sinar, dan cahaya volumetrik.

Particle Studio, Swarm, Particle Grid, 3D Surface, 3D Stroke, Star Glow, Edge Rays, Volumetric Lights, Sky Dome, Node Network, Wave Lines, Sparkles, Audio Spectrum.

### Flare Designer (seperti Optical Flares)

Flare lensa dari elemen yang bisa disusun, menempel pada cahaya 3D.

Flare Studio, Lens Flare, Light Leak, Bokeh Lights, Spotlight Beam.

### 3D Scene & Objects (seperti Element 3D)

Banyak objek, teks tebal, bahan, penggandaan, dan pantulan di layer 3D.

3D Replicator, 3D Deform, 3D Environment, 3D Reflections, 3D Ambient Occlusion, 3D Part Transform.

### Motion Retime (seperti Twixtor)

Gerak lambat dan cepat dengan frame antara dari gerakan gambarnya, titik pemandu, dan matte.

Motion Retime, Vector Motion Blur, Echo, Posterize Time, Time Displacement, Seamless Loop.

### Light & Style Collection (seperti Sapphire)

Cahaya, glow, gaya gambar, distorsi, dan transisi bergaya film.

Deep Glow, Glow, Spectral Glow, Dark Glow, Light Rays, Caustics, Aurora, Cloud Sky, Star Field, Fire, Plasma Stripes, Sketch, Etching, Oil Paint, Cartoon, Zebra Bands, Solarize, Symbol Mosaic, Hologram, HUD Elements, Muzzle Flash, Prism Lens, Spectral Warp, Kaleidoscope, Infinite Zoom, Rain on Lens, Heat Haze, Pixel Mosh, Compression Damage, Band Pass, Grunge, Effect Dissolve, Light Transition, Camera Lens Blur, Depth of Field, Luminance Color.

### Complete Toolkit (seperti Continuum (BCC))

Perbaikan gambar, film, glitch, perspektif, dan transisi untuk pekerjaan sehari-hari.

Film Damage, Clone Patch, Light Wrap, Unmultiply Black, Tape Look, Scanlines / CRT, Glitch, Block Glitch, Chromatic Aberration, Stone Mosaic, Glass Relief, Magnifier, Parallax Strips, Page Turn, Sphere Wrap, Basic 3D, Floor Reflection, Cylinder Wrap, Pattern Wipe, Motion Transition, Card Wipe, Shatter, Advanced Lightning, Snow & Rain, Particle World, Remove Grain, Flicker Removal, Color Match, Clarity & Dehaze, Smart Blur, Soft Shadow, Long Shadow, Outline, Bevel Alpha, Beam.

## Paket lainnya

### Keying & Matte (seperti Keylight, Primatte)

Green screen, seleksi objek, dan perapian tepi.

Green Screen Pro, Chroma Key, Luma Key, Color Range, Advanced Spill Suppressor, Simple Choker, Light Wrap, Unmultiply Black, Roto Brush & Refine Edge, Set Matte.

### Tracking & Warp (seperti Mocha, Puppet)

Pelacak bidang dan kamera, boneka, dan pelengkung gambar.

Planar Track, 3D Camera Tracker, Puppet, Mesh Warp, Corner Pin.

### Energy & Glitch (seperti Saber, Datamosh, Pixel Sorter)

Garis energi, urutan piksel, dan gaya digital.

Energy Outline, Pixel Sorter, Dither, Low Poly, Recursive Mosaic, Contour Lines, Split Blur, Slice, Pixel Stretch, Bend, Halftone, Mosaic.

### Organic & Data (seperti Plexus, Stardust)

Jaringan, nebula, jamur lendir, gradasi bebas, dan grafik data.

Nebula, Slime Mold, Free Gradient, Line Chart, Audio Waveform, Fractal Noise, Cell Pattern, Node Network, Wave Lines, Particle Grid.

### Immersive Video
VR Blur, VR Chromatic Aberrations, VR Color Gradients, VR Converter, VR De-Noise, VR Digital Glitch, VR Fractal Noise, VR Glow, VR Plane to Sphere, VR Rotate Sphere, VR Sharpen, VR Sphere to Plane.

### 3D Channel
3D Channel Extract, Cryptomatte, Depth Matte, EXtractoR, Fog 3D, ID Matte, IDentifier. Membutuhkan berkas OpenEXR yang memuat kanal itu.

### Audio

Efek untuk layer bersuara.

Parametric EQ, Delay, Reverb.

### Pixel Formula (seperti Pixel Bender)

Tulis efek sendiri dengan rumus per piksel, lalu jadikan plugin.

Pixel Formula.

### Essentials

Efek dasar yang selalu tersedia.

Gaussian Blur, Fast Box Blur, Directional Blur, Radial Blur, Sharpen, Unsharp Mask, Levels, Curves, Brightness & Contrast, Hue/Saturation, Color Balance, Exposure, Vibrance, White Balance, Tint, Tritone, Black & White, Channel Mixer, Invert, Threshold, Posterize, Transform, Wave Warp, Twirl, Bulge, Ripple, Turbulent Displace, Displacement Map, Mirror, Polar Coordinates, Offset, Motion Tile, Optics Compensation, Fill, Gradient Ramp, 4-Color Gradient, Checkerboard, Grid, Circle, Colorama, Stroke, Roughen Edges, Noise, Add Grain, Median, Drop Shadow, Find Edges, Emboss, Vignette, Linear Wipe, Radial Wipe, Iris Wipe, Venetian Blinds, Block Dissolve, Gradient Wipe, Slider Control, Angle Control, Checkbox Control, Color Control, Point Control, Layer Control.

## Menambah dan membuat plugin

Lihat [Panduan: Plugin](06-PANDUAN.md#plugin). Paket buatan pengguna berupa satu berkas `.bmplugin` berisi JSON: nama paket, daftar efek, rangkaian efek bawaan di dalamnya, dan kendali yang ditampilkan. Tidak ada kode mesin di dalamnya.
