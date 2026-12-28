"""Ambil ffmpeg.exe (build gyan.dev) yang disertakan installer.

Sumbernya paket PyPI imageio-ffmpeg, yang membawa ulang build itu apa adanya.
SHA-256 dipatok: berkas yang berbeda ditolak.
"""
import hashlib, pathlib, subprocess, sys, tempfile, zipfile

PAKET = "imageio-ffmpeg==0.8.2"
ISI = "imageio_ffmpeg/binaries/ffmpeg-win-x86_64-v9.0.2.exe"
SHA256 = "3256173f3f8bffd7df12227c68adf68025edb1832273a9530688a7bb1ed8edec"
TUJUAN = pathlib.Path(__file__).parent / "ffmpeg" / "ffmpeg.exe"


def cocok(b):
    return hashlib.sha256(b).hexdigest() == SHA256


if TUJUAN.is_file() and cocok(TUJUAN.read_bytes()):
    sys.exit(0)
with tempfile.TemporaryDirectory() as d:
    subprocess.check_call([sys.executable, "-m", "pip", "download", PAKET, "--no-deps", "--only-binary=:all:", "--platform", "win_amd64", "-q", "-d", d])
    with zipfile.ZipFile(next(pathlib.Path(d).glob("*.whl"))) as z:
        data = z.read(ISI)
if not cocok(data):
    sys.exit("SHA-256 ffmpeg.exe tidak cocok, dibatalkan")
TUJUAN.write_bytes(data)
print(f"{TUJUAN} siap ({len(data) >> 20} MB)")
