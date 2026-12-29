# Berkontribusi

## Alur kerja
1. Buat issue yang menjelaskan masalah atau kebutuhan.
2. Buat cabang `fitur/nama` atau `perbaikan/nama` dari `main`.
3. Sertakan uji. Perbaikan bug dimulai dari uji yang gagal.
4. `cargo test --workspace --release` harus lolos, lalu buka pull request.
5. Catat perubahan yang terlihat pengguna di `CHANGELOG.md`.

Selesai berarti: uji lolos di Linux dan Windows, dokumen diperbarui, dan matriks kesetaraan fitur sesuai.

## Menambah efek
1. Daftarkan di `crates/core/src/registry.rs`: kind, nama, kategori, parameter.
2. Tambah cabang di `crates/render/src/fx.rs`. Kalikan jarak dengan `buf.scale`.
3. Bila hasilnya bergantung pada waktu atau layer lain, tambahkan ke `time_dependent`.

Panel, timeline, undo, ekspresi, dan uji `every_effect_is_finite` mengenalinya otomatis.

## Merilis
1. Naikkan versi di `Cargo.toml`, perbarui `CHANGELOG.md`, jalankan daftar periksa di `docs/04-RENCANA-UJI.md`.
2. Terbitkan rilis di GitHub dengan tag `v<versi>`. Biarkan kolom catatannya kosong: isinya diambil otomatis dari `CHANGELOG.md`.
3. GitHub Actions mengambil FFmpeg (`installer/ambil-ffmpeg.py`, SHA-256 dipatok), membangun installer dan melampirkannya ke rilis itu.
4. Setelah itu rilis lama otomatis diubah menjadi draf, jadi publik hanya melihat versi terbaru. Berkasnya tidak dihapus.
