"""Cetak catatan rilis satu versi dari CHANGELOG.md, siap ditampilkan di halaman rilis GitHub.

Pemakaian: python installer/catatan.py 0.13.0
"""
import pathlib
import re
import sys

PENUTUP = """
## Memasang
Unduh `BernkaMotion-{v}-Setup.exe` di bawah, lalu jalankan. Windows 10 atau 11, 64-bit, tanpa hak admin. Pengguna versi 0.13 ke atas menerima versi ini otomatis.

Installer belum ditandatangani secara digital, jadi SmartScreen bisa menampilkan peringatan: pilih **More info > Run anyway**. Keasliannya bisa dicocokkan dengan `SHA256SUMS.txt`.
"""


def catatan(teks: str, v: str) -> str:
    """Isi bagian `## v` sampai judul versi berikutnya."""
    m = re.search(rf"^## {re.escape(v)}(?: [^\n]*)?\n(.*?)(?=^## |\Z)", teks, re.M | re.S)
    isi = m.group(1).strip() if m else ""
    if not isi:
        sys.exit(f"CHANGELOG.md belum punya catatan untuk versi {v}")
    return f"## Yang baru\n{isi}\n{PENUTUP.format(v=v)}"


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    akar = pathlib.Path(__file__).resolve().parent.parent
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    print(catatan((akar / "CHANGELOG.md").read_text(encoding="utf-8"), sys.argv[1]), end="")
