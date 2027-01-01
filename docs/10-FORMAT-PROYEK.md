# Format proyek

Berkas `.bmotion` adalah JSON UTF-8 tanpa indentasi sejak 1.2. Sejak 1.0 susunannya dibekukan pada **format 5**.

## Yang dijanjikan selama seri 1.x
- Proyek format 1 sampai 5 selalu bisa dibuka. Properti baru diisi nilai bawaannya, sehingga nilai yang sudah ada tidak berubah.
- Nama properti, jenis layer, dan jenis efek yang sudah terbit tidak dihapus dan tidak berganti arti.
- Versi 1.x hanya boleh menambah: properti baru wajib punya nilai bawaan yang mempertahankan gambar lama.
- Perubahan yang tidak bisa dibaca versi sebelumnya menaikkan nomor format. Aplikasi yang lebih lama menolak berkas itu dan menyarankan pembaruan.

Gambar bisa berubah tipis antarversi bila sebuah efek diperbaiki; perubahan seperti itu dicatat di CHANGELOG.

## Yang terjadi pada berkas bermasalah
| Keadaan | Perilaku |
|---|---|
| Berkas terpotong atau tidak terbaca | Dibuka versi sebelumnya yang masih utuh, dengan pemberitahuan. Bila tidak ada, pesan kesalahan |
| Nilai di luar batas kendali | Dibaca pada batas terdekat; angka di berkas tidak diubah |
| Jenis nilai keliru | Kembali ke nilai bawaan |
| Komposisi yang memuat dirinya sendiri | Layer penyebabnya dibuang |
| Induk layer yang melingkar | Hubungan induknya dilepas |
| Efek dari plugin yang tidak terpasang | Dilewati saat render, nilainya tetap disimpan |

## Tempat penyimpanan
| Isi | Letak |
|---|---|
| Salinan otomatis tiap jendela | `%APPDATA%\BernkaMotion\otomatis` |
| 20 versi terakhir tiap proyek | `%APPDATA%\BernkaMotion\versi` (File > Previous Versions) |

Penyimpanan menulis ke berkas sementara lalu mengganti namanya, jadi berkas lama tetap utuh bila listrik mati atau disk penuh.

## Susunan
```
Project { format, items[], color? }
  item   { id, name, folder, kind: Folder | Footage | Comp }
  Comp   { w, h, fps, dur, bg, layers[] }
  layer  { id, name, kind, start, tin, tout, blend, matte, parent, root, ... }
  group  { uid, kind, name, enabled, items[] }
  prop   { uid, key, value, keys[], expr? }
```
Tambahan 1.5, semuanya dengan nilai bawaan yang mempertahankan gambar lama: `quality`, `bicubic`, dan `keep` pada layer; `proxy` pada footage; properti `edge` pada mask; serta `runs`, `orient`, dan sumbu font pada teks. Versi lama melewati field yang tidak dikenalnya.

Waktu dalam detik; waktu keyframe relatif terhadap layer. `kind` dan `key` adalah nama tetap, sedangkan `name` boleh diganti pengguna.

Contoh proyek dari 0.9.1, 0.12, 0.15, dan 0.18 ada di `crates/media/tests/data/lama` dan dibuka pada setiap pengujian.
