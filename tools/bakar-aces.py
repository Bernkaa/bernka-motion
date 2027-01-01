"""Membuat tabel tampilan ACES di crates/render/aces dengan OpenColorIO resmi (pip install opencolorio).

Masukan: AP1, tiap kanal dikodekan ACEScct lalu dibagi MAX. Keluaran: Rec.2020 D65 linear pangkat 1/2,4, 16 bit big-endian.
"""
import sys
import numpy as np
import PyOpenColorIO as ocio

N, MAX = 49, 1.1
STYLES = {
    "aces1-video": "SDR-VIDEO_1.0",
    "aces1-cinema": "SDR-CINEMA_1.0",
    "aces2-rec709": "SDR-100nit-REC709_2.0",
    "aces2-p3": "SDR-100nit-P3-D65_2.0",
}
AP1_AP0 = np.array([[0.6954522414, 0.1406786965, 0.1638690622], [0.0447945634, 0.8596711185, 0.0955343182], [-0.0055258826, 0.0040252103, 1.0015006723]])
XYZ_2020 = np.array([[1.716651188, -0.3556707838, -0.2533662814], [-0.6666843518, 1.6164812366, 0.0157685458], [0.0176398574, -0.0427706133, 0.9421031212]])

def cct(v):
    return np.where(v <= 0.155251141552511, (v - 0.0729055341958355) / 10.5402377416545, 2.0 ** (v * 17.52 - 9.72))

def main(out):
    cfg = ocio.Config.CreateRaw()
    g = cct(np.arange(N) / (N - 1) * MAX)
    # Merah bergerak paling cepat.
    b, gr, r = np.meshgrid(g, g, g, indexing="ij")
    px = np.stack([r, gr, b], -1).reshape(-1, 3) @ AP1_AP0.T
    for name, style in STYLES.items():
        p = cfg.getProcessor(ocio.BuiltinTransform("ACES-OUTPUT - ACES2065-1_to_CIE-XYZ-D65 - " + style)).getDefaultCPUProcessor()
        d = px.astype("f4").copy(order="C")
        p.applyRGB(d)
        v = np.clip(d.astype("f8") @ XYZ_2020.T, 0, 1) ** (1 / 2.4)
        (v * 65535 + 0.5).astype(">u2").tofile(f"{out}/{name}.bin")

main(sys.argv[1] if len(sys.argv) > 1 else "crates/render/aces")
