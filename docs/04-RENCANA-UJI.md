# Rencana uji

| Lapisan | Lokasi | Yang dijaga |
|---|---|---|
| Unit | `crates/core/src` | Interpolasi, ekspresi, operasi edit, bolak-balik JSON |
| Unit | `crates/render/src` | Energi blur, blend, trim path, pelacak |
| Integrasi | `crates/render/tests` | Geometri tepat piksel, 3D, matte, motion blur, semua efek |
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
