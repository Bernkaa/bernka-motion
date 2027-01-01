"""Membuat data uji crates/render/tests/ocio.rs: konfigurasi contoh dan hasilnya menurut OpenColorIO resmi."""
import json, math, os
import PyOpenColorIO as o

D = "crates/render/tests/data/ocio"
IN = [[0.18, 0.18, 0.18], [0.02, 0.05, 0.01], [0.9, 0.4, 0.1], [0.05, 0.3, 0.8], [3.0, 2.0, 1.0], [0.0, 0.0, 0.0], [0.5, 0.01, 0.02], [0.7, 0.75, 0.65]]
SRC = "lin_rec709"
LOCAL = """ocio_profile_version: 2
search_path: luts
roles:
  scene_linear: lin_ap1
  default: raw
  aces_interchange: ap0
displays:
  Layar:
    - !<View> {name: Film, colorspace: film, looks: +hangat}
    - !<View> {name: Meja, colorspace: meja}
    - !<View> {name: Mentah, colorspace: raw}
looks:
  - !<Look>
    name: hangat
    process_space: lin_ap1
    transform: !<CDLTransform> {slope: [1.1, 1, 0.9], offset: [0.01, 0, -0.005], power: [1, 1.1, 0.95], sat: 0.85}
colorspaces:
  - !<ColorSpace> {name: lin_ap1, isdata: false}
  - !<ColorSpace> {name: raw, isdata: true}
  - !<ColorSpace>
    name: ap0
    to_reference: !<FileTransform> {src: ap0.spimtx, interpolation: linear}
  - !<ColorSpace>
    name: log
    to_reference: !<FileTransform> {src: kurva.spi1d, interpolation: linear}
  - !<ColorSpace>
    name: film
    from_reference: !<GroupTransform>
      children:
        - !<FileTransform> {src: kurva.spi1d, interpolation: linear, direction: inverse}
        - !<FileTransform> {src: film.spi3d, interpolation: tetrahedral}
        - !<LogTransform> {base: 10, direction: inverse}
        - !<RangeTransform> {min_in_value: 0, max_in_value: 10, min_out_value: 0, max_out_value: 1}
        - !<ExponentTransform> {value: [2.2, 2.2, 2.2, 1], direction: inverse}
  - !<ColorSpace>
    name: meja
    from_reference: !<GroupTransform>
      children:
        - !<LogAffineTransform> {base: 10, log_side_slope: 0.3, log_side_offset: 0.6, lin_side_slope: 1, lin_side_offset: 0.02}
        - !<FileTransform> {src: meja.cube, interpolation: tetrahedral}
        - !<ExponentWithLinearTransform> {gamma: [2.4, 2.4, 2.4, 1], offset: [0.055, 0.055, 0.055, 0], direction: inverse}
"""

def luts():
    os.makedirs(D + "/luts", exist_ok=True)
    m = o.Config.CreateRaw().getProcessor(o.BuiltinTransform("ACEScg_to_ACES2065-1", o.TRANSFORM_DIR_INVERSE)).createGroupTransform()[0].getMatrix()
    open(D + "/luts/ap0.spimtx", "w").write("\n".join(" ".join(f"{m[r*4+c]:.9f}" for c in range(3)) + " 0" for r in range(3)))
    n = 256
    open(D + "/luts/kurva.spi1d", "w").write("Version 1\nFrom 0.0 1.0\nLength %d\nComponents 1\n{\n%s\n}\n" % (n, "\n".join(f"  {2 ** (i / (n - 1) * 14 - 8) - 2 ** -8:.9f}" for i in range(n))))
    k = 9
    f = lambda r, g, b: [0.05 + 0.9 * (0.9 * r + 0.1 * g) ** 1.2, 0.05 + 0.9 * (0.9 * g + 0.1 * b), 0.05 + 0.9 * (0.9 * b + 0.1 * r) ** 0.9]
    open(D + "/luts/film.spi3d", "w").write("SPILUT 1.0\n3 3\n%d %d %d\n" % (k, k, k) + "\n".join(f"{r} {g} {b} " + " ".join(f"{v:.6f}" for v in f(r / 8, g / 8, b / 8)) for r in range(k) for g in range(k) for b in range(k)))
    open(D + "/luts/meja.cube", "w").write("# contoh\nLUT_3D_SIZE %d\n" % k + "\n".join(" ".join(f"{v:.6f}" for v in f(r / 8, g / 8, b / 8)) for b in range(k) for g in range(k) for r in range(k)))
    open(D + "/lokal.ocio", "w").write(LOCAL)

def run(c, p):
    p = p.getDefaultCPUProcessor()
    return [[round(v, 6) for v in p.applyRGB(x)] for x in IN]

def main():
    luts()
    out = {"masuk": IN, "view": [], "space": []}
    for name, built in [("cg13", "cg-config-v1.0.0_aces-v1.3_ocio-v2.1"), ("studio13", "studio-config-v2.2.0_aces-v1.3_ocio-v2.4"), ("cg20", "cg-config-v4.0.0_aces-v2.0_ocio-v2.5"), ("lokal", None)]:
        if built:
            c = o.Config.CreateFromBuiltinConfig(built)
            open(f"{D}/{name}.ocio", "w").write(c.serialize())
            src = SRC
        else:
            c, src = o.Config.CreateFromFile(D + "/lokal.ocio"), "lin_ap1"
        for d in c.getDisplays():
            for v in c.getViews(d):
                out["view"].append([name, d, v, run(c, c.getProcessor(src, d, v, o.TRANSFORM_DIR_FORWARD))])
        for s in c.getColorSpaces(o.SEARCH_REFERENCE_SPACE_SCENE, o.COLORSPACE_ACTIVE):
            out["space"].append([name, s.getName(), run(c, c.getProcessor(s.getName(), src))])
    json.dump(out, open(D + "/hasil.json", "w"))

main()
