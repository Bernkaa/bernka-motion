# Rencana uji

| Lapisan | Lokasi | Yang dijaga |
|---|---|---|
| Unit | `crates/core/src` | Interpolasi, ekspresi, operasi edit, bolak-balik JSON |
| Unit | `crates/render/src` | Energi blur, blend, trim path, pelacak |
| Integrasi | `crates/render/tests` | Geometri tepat piksel, 3D, matte, motion blur, semua efek |
| Pelacakan dan seleksi | `crates/vision`, `crates/render/tests/vfx.rs` | Adegan buatan dengan jawaban pasti: homografi, jalur kamera, alpha objek, bentuk boneka |
| Ujung ke ujung | `crates/media/tests` | Ekspor MP4/WebM/MOV lalu impor lagi, akurat per frame |
| Visual | contoh `lembar_efek` | Lembar kontak semua efek, diperiksa mata |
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
