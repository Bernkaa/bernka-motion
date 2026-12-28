# Dukungan Windows

Sasaran utama Windows 10 64-bit, lalu Windows 11.

| Risiko | Penanganan |
|---|---|
| Tidak ada driver OpenGL (VM, Remote Desktop, driver lama) | DirectX 12 lebih dulu, termasuk WARP tanpa kartu grafis; bila gagal pindah ke OpenGL |
| Visual C++ Redistributable belum terpasang | Tidak dibutuhkan |
| Layar 125% sampai 200% dan beberapa monitor | Manifest PerMonitorV2 |
| Nama berkas berhuruf khusus dan jalur panjang | UTF-8 dan `longPathAware` |
| Tidak punya hak admin | Pemasangan per pengguna |
| Laptop 1366x768 | Panel menyesuaikan lebar layar, jendela dibuka penuh |
| Aplikasi berhenti mendadak | Proyek diselamatkan dan ditawarkan saat dibuka lagi; penyebab ada di `%APPDATA%\BernkaMotion\catatan.txt` |

## Status pengujian
- Lolos di Wine sebagai Windows 10 dan 11: pasang, pasang ulang, hapus, dan uji mandiri lewat jalur OpenGL.
- CI menguji di windows-2022 dan windows-2025, termasuk jalur DirectX 12.
- Belum tercakup: kartu grafis fisik, suara, dan dialog berkas. Lihat daftar periksa di `04-RENCANA-UJI.md`.

## Uji mandiri di PC Anda

    "%LOCALAPPDATA%\Programs\Bernka Motion\bernka-motion.exe" --uji-mandiri "%USERPROFILE%\Desktop\uji"

Hasilnya `hasil.txt` dan tangkapan layar di folder itu.
