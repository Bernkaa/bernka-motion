//! Lanjutan katalog: alat look, efek studio, partikel berlapis, dan isi adegan 3D.
use crate::registry::*;

const OVER: PSpec = ck("over", "Composite On Original", true);
const SEED: PSpec = n("seed", "Random Seed", 0., 0., 1000.);

pub const MORE: &[GSpec] = &[
    // --- Alat look: selektif, kamera, film, warna ---
    g("fx.gradexp", "Graduated Filter", COL, &[pt("p1", "Start", 0.5, 0.), pt("p2", "End", 0.5, 0.6), n("exposure", "Exposure (stops)", -1., -8., 8.), co("color", "Tint Color", 1., 0.55, 0.3), pc("tint", "Tint", 0., 0., 100.), pc("sat", "Saturation", 100., 0., 300.), ch("shape", "Falloff", 0, &["Linear", "Reflected"])]),
    g("fx.spotexp", "Spot Exposure", COL, &[pt("center", "Center", 0.5, 0.5), sz("size", "Size", 900., 700.), an("angle", "Rotation", 0.), pc("feather", "Feather", 70., 0., 100.), n("exposure", "Exposure Inside (stops)", 0.7, -8., 8.), n("outside", "Exposure Outside (stops)", -0.4, -8., 8.), pc("sat", "Saturation Outside", 100., 0., 300.), pc("temp", "Warmth Inside", 0., -100., 100.)]),
    g("fx.shadhigh", "Shadow/Highlight", COL, &[pc("shadows", "Shadow Amount", 40., -100., 100.), pc("highlights", "Highlight Amount", 20., -100., 100.), pc("width", "Tonal Width", 50., 1., 100.), n("radius", "Radius", 40., 0., 1000.), pc("color", "Color Correction", 20., -100., 100.), pc("mid", "Midtone Contrast", 0., -100., 100.)]),
    g("fx.diffusion", "Optical Diffusion", BLUR, &[n("size", "Size", 40., 0., 1000.), pc("glow", "Glow", 55., 0., 200.), pc("soft", "Softness", 25., 0., 100.), ch("from", "Diffuse", 1, &["Everything", "Highlights", "Shadows"]), pc("threshold", "Threshold", 45., 0., 100.), co("color", "Color", 1., 0.96, 0.9)]),
    g("fx.edgesoft", "Edge Softness", BLUR, &[pc("start", "Clear Area", 45., 0., 150.), n("blur", "Blur Size", 18., 0., 500.), pc("chroma", "Edge Aberration", 30., 0., 300.), pt("center", "Center", 0.5, 0.5)]),
    g("fx.tiltshift", "Tilt-Shift", BLUR, &[pt("center", "Focus Line", 0.5, 0.55), an("angle", "Rotation", 0.), n("width", "Focus Width", 160., 0., 10000.), n("feather", "Transition", 260., 1., 10000.), n("blur", "Blur Size", 22., 0., 300.), pc("sat", "Saturation", 115., 0., 300.)]),
    g("fx.haze", "Haze", STY, &[pt("source", "Light Direction", 0.5, 0.), pc("amount", "Amount", 45., 0., 200.), pc("spread", "Spread", 75., 1., 300.), pc("lift", "Black Lift", 25., 0., 100.), co("color", "Color", 1., 0.88, 0.72)]),
    g("fx.anastreak", "Anamorphic Streak", STY, &[pc("threshold", "Threshold", 80., 0., 100.), n("length", "Length", 700., 1., 10000.), n("intensity", "Intensity", 1., 0., 20.), co("color", "Color", 0.3, 0.55, 1.), an("angle", "Angle", 0.), n("thick", "Thickness", 3., 0.5, 200.), ck("only", "Streak Only", false)]),
    g("fx.shutter", "Shutter Streak", STY, &[pc("threshold", "Threshold", 86., 0., 100.), n("length", "Length", 600., 1., 10000.), n("intensity", "Intensity", 0.8, 0., 20.), co("color", "Color", 1., 0.95, 0.9), ch("dir", "Direction", 0, &["Both", "Up", "Down"])]),
    g("fx.twotone", "Blockbuster Grade", COL, &[pc("amount", "Amount", 80., 0., 100.), pc("tint", "Shadow Tint", 45., 0., 100.), pc("punch", "Punch", 35., -100., 100.), pc("bleach", "Bleach", 10., 0., 100.), pc("fade", "Fade", 0., 0., 100.), pc("squeeze", "Blue Squeeze", 45., 0., 100.), pc("skin", "Skin Squeeze", 45., 0., 100.), pc("warm", "Cool / Warm", 0., -100., 100.), pc("magenta", "Green / Magenta", 0., -100., 100.), co("color", "Shadow Color", 0., 0.42, 0.5)]),
    g("fx.wheels", "4-Way Color", COL, &[wh("shadow", "Shadows"), wh("mid", "Midtones"), wh("high", "Highlights"), wh("master", "Master"), pc("l_shadow", "Shadow Level", 0., -100., 100.), pc("l_mid", "Midtone Level", 0., -100., 100.), pc("l_high", "Highlight Level", 0., -100., 100.), pc("sat", "Saturation", 100., 0., 300.), pc("range", "Shadow Range", 35., 5., 95.), pc("range2", "Highlight Range", 65., 5., 95.)]),
    g("fx.duotone", "Duotone", COL, &[co("dark", "Shadow Color", 0.12, 0.05, 0.35), co("light", "Highlight Color", 1., 0.78, 0.45), pc("balance", "Balance", 50., 0., 100.), pc("contrast", "Contrast", 20., 0., 100.), pc("amount", "Strength", 100., 0., 100.)]),
    g("fx.scurve", "Film Curve", COL, &[pc("contrast", "Contrast", 35., -100., 100.), pc("mid", "Midpoint", 43., 5., 95.), pc("black", "Black Point", 0., -50., 50.), pc("white", "White Point", 100., 30., 200.), pc("shoulder", "Shoulder", 30., 0., 100.), pc("toe", "Toe", 20., 0., 100.)]),
    g("fx.photofilter", "Photo Filter", COL, &[ch("filter", "Filter", 0, &["Warming (85)", "Warming (81)", "Cooling (80)", "Cooling (82)", "Sepia", "Underwater", "Violet", "Custom"]), co("color", "Custom Color", 1., 0.6, 0.2), pc("density", "Density", 30., 0., 100.), ck("keep", "Preserve Luminosity", true)]),
    g("fx.halation", "Halation", STY, &[pc("threshold", "Threshold", 68., 0., 100.), n("size", "Size", 30., 0., 1000.), pc("amount", "Amount", 70., 0., 400.), co("inner", "Inner Color", 1., 0.55, 0.25), co("outer", "Outer Color", 1., 0.12, 0.05), pc("aniso", "Anamorphic", 0., 0., 100.), ck("only", "Halation Only", false)]),
    g("fx.bleach", "Bleach Bypass", COL, &[pc("amount", "Amount", 70., 0., 100.), pc("sat", "Saturation", 55., 0., 200.), pc("bright", "Brightness", 0., -100., 100.)]),
    g("fx.strip", "Vintage Color Process", COL, &[ch("type", "Process", 0, &["Two-Strip", "Three-Strip", "Cross Process", "Tintype", "Faded Slide", "Instant Print"]), pc("amount", "Strength", 100., 0., 100.)]),
    g("fx.net", "Telecine Net", BLUR, &[pc("amount", "Amount", 50., 0., 100.), n("size", "Size", 14., 0., 300.), ch("on", "Affect", 1, &["Everything", "Highlights", "Shadows"]), co("color", "Net Color", 1., 0.95, 0.88)]),
    g("fx.selective", "Selective Color", COL, &[
        an("h0", "Reds Hue", 0.), pc("s0", "Reds Saturation", 0., -100., 200.), pc("l0", "Reds Lightness", 0., -100., 100.), an("h1", "Yellows Hue", 0.), pc("s1", "Yellows Saturation", 0., -100., 200.), pc("l1", "Yellows Lightness", 0., -100., 100.),
        an("h2", "Greens Hue", 0.), pc("s2", "Greens Saturation", 0., -100., 200.), pc("l2", "Greens Lightness", 0., -100., 100.), an("h3", "Cyans Hue", 0.), pc("s3", "Cyans Saturation", 0., -100., 200.), pc("l3", "Cyans Lightness", 0., -100., 100.),
        an("h4", "Blues Hue", 0.), pc("s4", "Blues Saturation", 0., -100., 200.), pc("l4", "Blues Lightness", 0., -100., 100.), an("h5", "Magentas Hue", 0.), pc("s5", "Magentas Saturation", 0., -100., 200.), pc("l5", "Magentas Lightness", 0., -100., 100.), pc("soft", "Range Softness", 50., 0., 100.),
    ]),
    // --- Pembangkit ---
    g("fx.caustics", "Caustics", GEN, &[n("size", "Scale", 220., 10., 5000.), pc("bright", "Brightness", 100., 0., 500.), n("sharp", "Sharpness", 5., 0.5, 20.), n("speed", "Speed", 0.6, 0., 20.), pc("chroma", "Chromatic Spread", 40., 0., 300.), co("color", "Light Color", 0.75, 0.95, 1.), co("deep", "Water Color", 0.02, 0.18, 0.28), OVER, SEED]),
    g("fx.starfield", "Star Field", GEN, &[n("count", "Stars", 1200., 1., 20000.), ch("mode", "Motion", 0, &["Fly Through", "Drift", "Still"]), n("speed", "Speed", 0.25, -20., 20.), n("size", "Size", 2.4, 0.2, 100.), pc("streak", "Warp Streak", 0., 0., 400.), pc("twinkle", "Twinkle", 40., 0., 100.), pt("center", "Center", 0.5, 0.5), co("c1", "Color 1", 1., 0.95, 0.88), co("c2", "Color 2", 0.65, 0.78, 1.), OVER, SEED]),
    g("fx.aurora", "Aurora", GEN, &[n("bands", "Bands", 3., 1., 12.), pc("height", "Height", 45., 1., 200.), pc("pos", "Vertical Position", 62., -100., 200.), pc("bright", "Brightness", 100., 0., 500.), pc("detail", "Curtain Detail", 60., 0., 200.), n("speed", "Speed", 0.4, 0., 20.), co("c1", "Lower Color", 0.2, 1., 0.55), co("c2", "Upper Color", 0.55, 0.25, 0.95), OVER, SEED]),
    g("fx.sparkles", "Sparkles", GEN, &[n("count", "Count", 60., 1., 3000.), ch("from", "Place On", 0, &["Whole Frame", "Bright Areas", "Layer Edges"]), n("size", "Size", 60., 1., 2000.), pc("size_r", "Size Random", 70., 0., 100.), n("points", "Points", 4., 2., 12.), n("speed", "Twinkle Speed", 0.8, 0., 20.), an("angle", "Rotation", 0.), co("c1", "Color 1", 1., 0.95, 0.8), co("c2", "Color 2", 0.7, 0.85, 1.), OVER, SEED]),
    g("fx.grunge", "Grunge", GEN, &[pc("amount", "Amount", 60., 0., 200.), n("size", "Scale", 260., 5., 5000.), pc("contrast", "Contrast", 60., 0., 100.), pc("scratch", "Scratches", 40., 0., 200.), pc("speck", "Specks", 40., 0., 200.), co("color", "Color", 0.1, 0.07, 0.05), ch("mode", "Apply As", 0, &["Darken", "Lighten", "Cut Alpha", "Texture Only"]), SEED]),
    g("fx.sky", "Cloud Sky", GEN, &[pc("cover", "Coverage", 50., 0., 100.), n("size", "Cloud Size", 500., 10., 10000.), pc("horizon", "Horizon", 95., 5., 400.), pc("persp", "Perspective", 100., 0., 100.), n("speed", "Speed", 0.3, -20., 20.), co("top", "Upper Sky", 0.1, 0.32, 0.68), co("low", "Lower Sky", 0.62, 0.8, 0.95), co("cloud", "Cloud Color", 1., 1., 1.), co("shade", "Cloud Shadow", 0.55, 0.62, 0.72), pt("sun", "Sun Position", 0.7, 0.35), pc("glow", "Sun Glow", 60., 0., 300.), ck("over", "Composite On Original", false), SEED]),
    g("fx.bokehlights", "Bokeh Lights", GEN, &[n("count", "Count", 45., 1., 1000.), n("size", "Size", 90., 1., 2000.), pc("size_r", "Size Random", 60., 0., 100.), n("blades", "Iris Sides (0 = round)", 6., 0., 12.), pc("ring", "Edge Brightness", 40., 0., 100.), pc("bright", "Brightness", 35., 0., 300.), n("speed", "Drift Speed", 0.4, 0., 20.), co("c1", "Color 1", 1., 0.75, 0.35), co("c2", "Color 2", 0.95, 0.35, 0.45), co("c3", "Color 3", 0.35, 0.65, 1.), OVER, SEED]),
    g("fx.flashbulbs", "Flashbulbs", GEN, &[n("rate", "Flashes per Second", 12., 0., 200.), n("size", "Size", 500., 1., 5000.), pc("bright", "Brightness", 100., 0., 500.), n("decay", "Flash Length (sec)", 0.15, 0.01, 5.), pc("low", "Lowest Position", 100., 0., 100.), pc("light", "Light the Scene", 30., 0., 200.), co("color", "Color", 0.92, 0.96, 1.), SEED]),
    g("fx.spotbeam", "Spotlight Beam", GEN, &[pt("from", "Light Position", 0.2, 0.), pt("to", "Aim", 0.55, 0.95), pc("cone", "Cone Width", 22., 1., 200.), pc("soft", "Edge Softness", 45., 0., 100.), pc("bright", "Beam Brightness", 70., 0., 500.), pc("pool", "Light on Image", 60., 0., 300.), pc("dark", "Darken Surroundings", 35., 0., 100.), pc("dust", "Smoke", 55., 0., 100.), n("speed", "Smoke Speed", 0.4, 0., 20.), co("color", "Color", 1., 0.93, 0.78), SEED]),
    g("fx.fire", "Fire", GEN, &[ch("from", "Burn From", 0, &["Bottom", "Layer Edges"]), pc("height", "Height", 70., 1., 300.), n("size", "Flame Size", 180., 5., 3000.), n("speed", "Speed", 1., 0., 20.), pc("detail", "Turbulence", 60., 0., 200.), pc("bright", "Brightness", 100., 0., 500.), co("c1", "Core Color", 1., 0.92, 0.6), co("c2", "Middle Color", 1., 0.45, 0.08), co("c3", "Edge Color", 0.6, 0.06, 0.02), OVER, SEED]),
    g("fx.input", "Input Transform", COL, &[
        ch("from", "Camera Footage", 0, &["ARRI LogC3", "ARRI LogC4", "Sony S-Log3 / S-Gamut3.Cine", "Sony S-Log3 / S-Gamut3", "Panasonic V-Log", "Canon Log 3 / Cinema Gamut", "HLG (Rec.2020)", "Rec.709"]),
        n("exposure", "Exposure (stops)", 0., -10., 10.), n("kelvin", "Color Temperature", 6500., 2000., 20000.), pc("tint", "Tint", 0., -100., 100.),
        ch("tone", "Display Rendering", 0, &["Filmic", "Soft", "Linear Clip"]), pc("sat", "Saturation", 100., 0., 400.), pc("amount", "Amount", 100., 0., 100.),
    ]),
    g("opt.mask", "Compositing Options", "Options", &[
        pc("opacity", "Effect Opacity", 100., 0., 100.), ch("mask", "Mask Reference", 0, &["None", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6", "Mask 7", "Mask 8"]),
        ly("matte", "Matte Layer"), ch("matte_from", "Matte Uses", 0, &["Alpha", "Luma"]), ck("invert", "Invert", false),
    ]),
    g("fx.swarm", "Swarm", GEN, &[
        n("count", "Members", 500., 2., 4000.), pt("target", "Follow Point", 0.5, 0.5), n("follow", "Follow Strength", 60., 0., 1000.), p3("area", "Start Area", 1200., 700., 600.),
        n("speed", "Speed", 320., 1., 5000.), n("near", "Personal Space", 26., 1., 1000.), n("sight", "Sight Distance", 90., 2., 2000.), pc("sep", "Separation", 100., 0., 1000.), pc("ali", "Alignment", 100., 0., 1000.), pc("coh", "Cohesion", 100., 0., 1000.), pc("wild", "Wander", 40., 0., 1000.),
        ch("shape", "Shape", 1, &["Glow", "Streaklet", "Sprite Layer"]), ly("sprite", "Sprite Layer"), n("size", "Size", 7., 0.1, 1000.), pc("size_r", "Size Random", 40., 0., 100.), ch("color_mode", "Set Color", 0, &["Random from Gradient", "By Speed", "By Depth"]), gr("grad", "Color Gradient", "0:fff4c8 0.4:ff9a3c 0.75:e0406a 1:5a3aa0"), pc("opacity", "Opacity", 100., 0., 100.),
        n("trail", "Trail Length (sec)", 0.35, 0., 5.), ck("camera", "Use Composition Camera", true), ch("blend", "Transfer Mode", 0, &["Add", "Normal"]), n("seed", "Random Seed", 0., 0., 1000.), ck("over", "Composite On Original", true),
    ]),
    g("fx.reflect3d", "3D Reflections", D3, &[pc("amount", "Amount", 100., 0., 200.), pc("rough", "Roughness Limit", 60., 1., 100.), n("bounces", "Bounces", 1., 1., 4.), n("range", "Reach (0 = unlimited)", 0., 0., 100000.)]),
    g("fx.formula", "Pixel Formula", STY, &[
        tx("code", "Formula", "// Cincin warna dari Point\nd = len(x - px, y - py)\nk = (0.5 + 0.5 * sin(d / max(s1, 1) - t * s2)) * s3 / 100\nr = mix(r, c1r, k)\ng = mix(g, c1g, k)\nb = mix(b, c1b, k)", false),
        n("s1", "Slider 1", 30., -10000., 10000.), n("s2", "Slider 2", 4., -10000., 10000.), n("s3", "Slider 3", 60., -10000., 10000.), n("s4", "Slider 4", 0., -10000., 10000.), n("s5", "Slider 5", 0., -10000., 10000.), n("s6", "Slider 6", 0., -10000., 10000.),
        pt("point", "Point", 0.5, 0.5), co("c1", "Color 1", 1., 0.5, 0.2), co("c2", "Color 2", 0.08, 0.1, 0.3),
    ]),
    g("fx.plasma", "Plasma Stripes", GEN, &[n("size", "Scale", 300., 5., 5000.), n("bands", "Bands", 8., 1., 100.), n("speed", "Speed", 0.5, -20., 20.), an("phase", "Phase", 0.), pc("warp", "Warp", 60., 0., 300.), pc("sharp", "Sharpness", 30., 0., 100.), co("c1", "Color 1", 0.98, 0.25, 0.55), co("c2", "Color 2", 0.15, 0.2, 0.9), co("c3", "Color 3", 0.1, 0.9, 0.8), pc("mix", "Blend With Original", 0., 0., 100.), SEED]),
    // --- Gaya ---
    g("fx.sketch", "Sketch", STY, &[pc("dark", "Line Darkness", 100., 0., 400.), n("detail", "Line Size", 3., 0.5, 50.), pc("hatch", "Shading Strokes", 50., 0., 200.), an("angle", "Stroke Angle", 40.), pc("color", "Keep Color", 0., 0., 100.), co("ink", "Pencil Color", 0.15, 0.14, 0.16), co("paper", "Paper Color", 0.97, 0.95, 0.9), pc("grain", "Paper Grain", 30., 0., 100.), n("boil", "Redraws per Second", 0., 0., 60.)]),
    g("fx.etch", "Etching", STY, &[ch("type", "Pattern", 0, &["Engraving", "Crosshatch", "Stipple", "Rings"]), n("size", "Spacing", 7., 2., 200.), an("angle", "Angle", 35.), pc("follow", "Follow Shape", 40., 0., 300.), pc("contrast", "Contrast", 30., 0., 100.), co("ink", "Ink Color", 0.08, 0.1, 0.16), co("paper", "Paper Color", 0.95, 0.92, 0.84), pc("color", "Keep Color", 0., 0., 100.)]),
    g("fx.oil", "Oil Paint", STY, &[n("size", "Brush Size", 7., 1., 40.), pc("sharp", "Stroke Definition", 60., 0., 100.), pc("relief", "Paint Relief", 35., 0., 200.), pc("sat", "Saturation", 120., 0., 300.), an("light", "Light Angle", -45.)]),
    g("fx.cartoon", "Cartoon", STY, &[n("levels", "Shading Steps", 5., 2., 32.), pc("soft", "Step Softness", 25., 0., 100.), n("smooth", "Smoothing", 6., 0., 40.), pc("edge", "Edge Strength", 100., 0., 400.), n("width", "Edge Width", 1.6, 0.3, 30.), co("ink", "Edge Color", 0.05, 0.04, 0.08), pc("sat", "Saturation", 130., 0., 300.)]),
    g("fx.zebra", "Zebra Bands", STY, &[n("bands", "Bands", 8., 1., 100.), an("phase", "Phase", 0.), pc("sharp", "Sharpness", 80., 0., 100.), ch("color", "Colors", 0, &["Two Colors", "Original and Inverted", "Rainbow"]), co("c1", "Color 1", 0.03, 0.03, 0.05), co("c2", "Color 2", 0.96, 0.95, 0.92), n("smooth", "Smoothing", 4., 0., 200.)]),
    g("fx.jpegdmg", "Compression Damage", STY, &[pc("damage", "Damage", 60., 0., 100.), n("size", "Block Size", 8., 4., 128.), pc("color", "Color Damage", 60., 0., 100.), pc("drop", "Broken Blocks", 6., 0., 100.), n("speed", "Changes per Second", 8., 0., 60.), SEED]),
    g("fx.mosh", "Pixel Mosh", STY, &[n("length", "Smear Length (frames)", 12., 1., 40.), pc("amount", "Amount", 100., 0., 300.), n("block", "Block Size", 16., 1., 200.), pc("chance", "Affected Blocks", 80., 0., 100.), n("reset", "Refresh Every (frames)", 24., 1., 1000.), SEED]),
    g("fx.bandpass", "Band Pass", STY, &[n("small", "Smallest Detail", 2., 0., 500.), n("large", "Largest Detail", 20., 0.5, 1000.), n("gain", "Gain", 2., 0., 50.), ch("mode", "Result", 0, &["Gray Center", "Add to Original", "Absolute"])]),
    g("fx.prism", "Prism Lens", STY, &[n("count", "Facets", 5., 1., 16.), n("offset", "Offset", 160., 0., 5000.), an("angle", "Rotation", 0.), pc("chroma", "Chromatic Spread", 50., 0., 400.), pc("opacity", "Ghost Opacity", 55., 0., 100.), pt("center", "Clear Center", 0.5, 0.5), pc("clear", "Clear Size", 30., 0., 150.), n("blur", "Ghost Blur", 2., 0., 200.)]),
    g("fx.stones", "Stone Mosaic", STY, &[n("size", "Tile Size", 26., 3., 500.), ch("shape", "Tiles", 0, &["Stones", "Square", "Hexagon", "Stained Glass"]), pc("jitter", "Irregularity", 60., 0., 100.), n("gap", "Grout Width", 2.5, 0., 100.), co("grout", "Grout Color", 0.12, 0.11, 0.1), pc("relief", "Relief", 45., 0., 200.), pc("vary", "Color Variation", 12., 0., 100.), SEED]),
    g("fx.filmdamage", "Film Damage", STY, &[pc("dust", "Dust", 50., 0., 300.), pc("scratch", "Scratches", 40., 0., 300.), pc("hair", "Hairs", 25., 0., 300.), pc("stain", "Stains", 25., 0., 300.), pc("flicker", "Flicker", 30., 0., 100.), n("shake", "Gate Weave", 3., 0., 200.), n("fps", "Film Frame Rate", 18., 1., 60.), co("color", "Damage Color", 0.95, 0.92, 0.85), pc("dark", "Dark Damage", 40., 0., 100.), SEED]),
    g("fx.solarize", "Solarize", STY, &[pc("threshold", "Threshold", 50., 0., 100.), pc("soft", "Softness", 20., 0., 100.), pc("amount", "Amount", 100., 0., 100.), ck("mono", "Monochrome", false)]),
    g("fx.relief", "Glass Relief", STY, &[ly("map", "Relief Layer (None = this layer)"), n("height", "Refraction", 40., -1000., 1000.), n("smooth", "Smoothing", 5., 0., 200.), pc("light", "Specular", 60., 0., 300.), an("angle", "Light Angle", -45.), pc("chroma", "Chromatic Spread", 20., 0., 300.)]),
    g("fx.specglow", "Spectral Glow", STY, &[pc("threshold", "Threshold", 70., 0., 100.), n("radius", "Radius", 90., 1., 2000.), n("rings", "Rings", 2., 0.5, 12.), pc("amount", "Brightness", 100., 0., 1000.), pc("sat", "Rainbow Saturation", 100., 0., 100.), an("phase", "Phase", 0.)]),
    g("fx.darkglow", "Dark Glow", STY, &[pc("threshold", "Threshold", 35., 0., 100.), n("radius", "Radius", 40., 0., 1000.), pc("amount", "Amount", 70., 0., 300.), co("color", "Color", 0.05, 0., 0.12)]),
    // --- Distorsi dan perspektif ---
    g("fx.droplets", "Rain on Lens", DIS, &[n("count", "Drops", 420., 0., 5000.), n("size", "Drop Size", 62., 2., 500.), pc("refract", "Refraction", 100., 0., 300.), n("runs", "Running Drops", 14., 0., 400.), n("speed", "Run Speed", 0.5, 0., 20.), n("fog", "Background Blur", 6., 0., 200.), pc("shine", "Shine", 60., 0., 300.), SEED]),
    g("fx.infzoom", "Infinite Zoom", DIS, &[pt("center", "Center", 0.5, 0.5), n("speed", "Zoom Speed", 0.4, -20., 20.), n("ratio", "Copy Ratio", 3., 1.2, 20.), an("spiral", "Spiral", 0.), pc("soft", "Seam Softness", 30., 1., 100.), n("phase", "Zoom", 0., -1000., 1000.)]),
    g("fx.parallax", "Parallax Strips", DIS, &[n("count", "Strips", 9., 1., 200.), an("angle", "Angle", 0.), n("depth", "Depth", 120., -5000., 5000.), pc("shift", "Shift", 0., -400., 400.), pc("zoom", "Depth Zoom", 20., 0., 300.), pc("shadow", "Edge Shadow", 50., 0., 100.), pc("random", "Random", 100., 0., 100.), SEED]),
    g("fx.magnify", "Magnifier", DIS, &[pt("center", "Center", 0.5, 0.5), n("radius", "Radius", 220., 1., 5000.), pc("zoom", "Magnification", 200., 10., 2000.), pc("curve", "Lens Curve", 25., 0., 100.), n("rim", "Rim Width", 8., 0., 200.), co("rim_color", "Rim Color", 0.85, 0.86, 0.9), pc("shadow", "Shadow", 45., 0., 100.), pc("chroma", "Chromatic Spread", 20., 0., 300.)]),
    g("fx.floor", "Floor Reflection", PER, &[n("gap", "Offset", 0., -2000., 2000.), pc("opacity", "Opacity", 45., 0., 100.), pc("fade", "Fade Length", 60., 1., 300.), n("blur", "Blur", 4., 0., 300.), n("ripple", "Ripple", 0., 0., 300.), n("speed", "Ripple Speed", 1., 0., 20.), pc("skew", "Height", 100., 5., 300.)]),
    g("fx.pageturn", "Page Turn", PER, &[ch("corner", "Fold From", 3, &["Top Left", "Top Right", "Bottom Left", "Bottom Right", "Left Edge", "Right Edge"]), pc("done", "Turn", 45., 0., 100.), n("radius", "Fold Radius", 90., 1., 2000.), an("angle", "Fold Angle Offset", 0.), pc("back", "Back Opacity", 100., 0., 100.), co("back_color", "Back Color", 0.95, 0.94, 0.9), pc("tint", "Back Color Amount", 70., 0., 100.), pc("light", "Shading", 60., 0., 100.), ly("next", "Page Below")]),
    g("fx.globe", "Sphere Wrap", PER, &[pc("radius", "Radius", 42., 1., 400.), pt("center", "Center", 0.5, 0.5), an("rx", "Rotation X", 0.), an("ry", "Rotation Y", 0.), an("rz", "Rotation Z", 0.), n("repeat", "Repeat Around", 2., 0.1, 50.), ch("side", "Render", 0, &["Full", "Outside", "Inside"]), an("light", "Light Angle", -40.), pc("shade", "Shading", 70., 0., 100.), pc("shine", "Specular", 30., 0., 300.)]),
    g("fx.card3d", "Basic 3D", PER, &[an("swivel", "Swivel", 30.), an("tilt", "Tilt", 0.), an("roll", "Roll", 0.), n("distance", "Distance to Image", 0., -900., 10000.), pc("lens", "Perspective", 100., 1., 500.), pc("shine", "Specular Highlight", 0., 0., 300.), ck("back", "Show Back", true)]),
    // --- Transisi dan waktu ---
    g("fx.patwipe", "Pattern Wipe", TRA, &[pc("done", "Transition Completion", 0., 0., 100.), ch("type", "Pattern", 0, &["Bars", "Checkerboard", "Dots", "Diamonds", "Star", "Spiral", "Zigzag", "Clouds", "Pixels", "Hexagons", "Clock Teeth", "Weave"]), n("size", "Pattern Size", 120., 2., 4000.), pc("soft", "Edge Softness", 6., 0., 100.), an("angle", "Direction", 0.), pc("spread", "Stagger", 50., 0., 100.), n("border", "Border Width", 0., 0., 300.), co("color", "Border Color", 1., 0.7, 0.3), ck("invert", "Reverse", false), SEED]),
    g("fx.fxdissolve", "Effect Dissolve", TRA, &[pc("done", "Transition Completion", 0., 0., 100.), ch("type", "Type", 0, &["Blur", "Defocus", "Ripple", "Swirl", "Shake", "Glare", "Rays", "Mosaic", "RGB Split", "Luminance", "Stretch", "Glitch", "Bubbles", "Diffuse"]), pc("strength", "Strength", 100., 0., 400.), ly("to", "Reveal Layer"), SEED]),
    g("fx.strobe", "Strobe Light", STY, &[co("color", "Strobe Color", 1., 1., 1.), n("duration", "Strobe Duration (sec)", 0.05, 0., 10.), n("period", "Strobe Period (sec)", 0.4, 0.02, 60.), pc("random", "Random Strobe", 0., 0., 100.), ch("mode", "Strobe", 0, &["Color", "Invert", "Make Transparent"]), pc("mix", "Blend With Original", 0., 0., 100.), SEED]),
    // --- Keluarga garis, permukaan, dan cahaya 3D ---
    g("fx.stroke3d", "3D Stroke", GEN, &[
        co("color", "Color", 1., 0.5, 0.2), co("color2", "End Color", 0.95, 0.25, 0.6), n("width", "Thickness", 10., 0.1, 1000.), pc("feather", "Feather", 20., 0., 100.), pc("opacity", "Opacity", 100., 0., 100.),
        pc("start", "Start", 0., 0., 100.), pc("end", "End", 100., 0., 100.), an("offset", "Offset", 0.), ck("loop", "Loop", true),
        pc("taper", "Taper Start", 0., 0., 100.), pc("taper2", "Taper End", 0., 0., 100.),
        an("bend", "Bend", 0.), p3("pos", "Position Offset", 0., 0., 0.), an("rx", "X Rotation", 0.), an("ry", "Y Rotation", 0.), an("rz", "Z Rotation", 0.),
        n("copies", "Repeater Instances", 0., 0., 60.), p3("r_pos", "Repeater Displace", 0., 0., 120.), an("r_rx", "Repeater X Rotation", 0.), an("r_ry", "Repeater Y Rotation", 0.), an("r_rz", "Repeater Z Rotation", 0.), pc("r_scale", "Repeater Scale", 100., 0., 300.), pc("r_op", "Repeater Opacity", 85., 0., 100.),
        ck("camera", "Use Composition Camera", true), ch("blend", "Transfer Mode", 0, &["Add", "Normal"]), ck("over", "Composite On Original", false),
    ]),
    g("fx.surface", "3D Surface", GEN, &[
        n("nx", "Vertices X", 90., 2., 400.), n("ny", "Vertices Y", 60., 2., 400.), sz("size", "Size", 2200., 1600.), pt("center", "Position", 0.5, 0.6), n("z", "Position Z", 0., -20000., 20000.), an("rx", "X Rotation", 72.), an("ry", "Y Rotation", 0.), an("rz", "Z Rotation", 0.),
        n("amp", "Fractal Amplitude", 260., 0., 10000.), pc("freq", "Fractal Frequency", 100., 1., 2000.), n("octaves", "Complexity", 4., 1., 8.), an("evolution", "Evolution", 0.), xy("scroll", "Scroll", 0., 0.), n("speed", "Flow Speed", 0.2, -20., 20.), pc("bend", "Bend", 0., -200., 200.),
        ch("draw", "Shader", 0, &["Flat", "Smooth", "Wireframe", "Points", "Flat with Lines"]), co("c1", "Low Color", 0.2, 0.14, 0.62), co("c2", "High Color", 1., 0.45, 0.35), co("line_color", "Line Color", 0.9, 0.95, 1.), n("line", "Line Size", 1.2, 0.1, 100.), pc("spec", "Specular", 50., 0., 300.), an("light", "Light Angle", -50.), n("fog", "Distance Fade (0 = off)", 5200., 0., 100000.),
        ck("camera", "Use Composition Camera", true), ck("over", "Composite On Original", true), SEED,
    ]),
    g("fx.lux", "Volumetric Lights", GEN, &[pc("bright", "Beam Intensity", 110., 0., 1000.), pc("source", "Light Source Glow", 60., 0., 1000.), n("falloff", "Falloff Length", 1400., 1., 50000.), pc("noise", "Smoke", 40., 0., 100.), n("noise_size", "Smoke Size", 220., 5., 5000.), n("speed", "Smoke Speed", 0.4, 0., 20.), pc("soft", "Edge Softness", 40., 0., 100.), n("samples", "Quality", 28., 6., 100.), OVER, SEED]),
    g("fx.horizon", "Sky Dome", GEN, &[ly("map", "Panorama Layer (None = gradient)"), co("top", "Zenith", 0.04, 0.09, 0.26), co("mid", "Horizon", 0.95, 0.55, 0.35), co("low", "Ground", 0.08, 0.07, 0.1), pc("soft", "Horizon Softness", 40., 1., 200.), an("rotate", "Rotation", 0.), pc("stars", "Stars", 0., 0., 100.), pc("bright", "Brightness", 100., 0., 1000.), SEED]),
    // --- Isi adegan 3D ---
    g("obj.model", "3D Object", "Scene", &[
        ch("source", "Object", 0, &["Primitive", "Model File", "Extruded Layer"]), ch("shape", "Shape", 1, &["Sphere", "Cube", "Cylinder", "Cone", "Torus", "Capsule", "Plane"]), file("file", "Model File", &["glb", "gltf", "obj", "stl"]), ly("layer", "Text or Shape Layer"),
        ck("seq", "3D Sequence", false), n("seq_fps", "Sequence Frame Rate", 30., 0.1, 240.), ck("seq_loop", "Loop Sequence", true),
        ch("group", "Group", 0, &["1", "2", "3", "4", "5"]),
        p3("position", "Position", 0., 0., 0.), an("rotation_x", "X Rotation", 0.), an("rotation_y", "Y Rotation", 0.), an("rotation_z", "Z Rotation", 0.), pc("scale", "Scale", 100., 0., 10000.),
        p3("size", "Size", 300., 300., 300.), pc("round", "Roundness", 8., 0., 100.), pc("tube", "Torus Thickness", 45., 1., 100.), n("detail", "Detail", 48., 3., 256.),
        n("depth", "Extrusion", 60., 0.1, 5000.), ch("bevel", "Bevel", 2, &["None", "Angular", "Round"]), n("bevel_size", "Bevel Size", 4., 0., 500.),
        ck("own", "Use Object Material", true), co("color", "Diffuse Color", 0.9, 0.9, 0.92), pc("metal", "Metallic", 0., 0., 100.), pc("rough", "Roughness", 35., 0., 100.), pc("opacity", "Opacity", 100., 0., 100.), co("emit", "Emission Color", 1., 0.8, 0.5), pc("glow", "Emission", 0., 0., 1000.),
        ly("texture", "Diffuse Texture Layer"), ly("bump", "Bump Layer"), pc("bump_amt", "Bump Amount", 50., 0., 400.), pc("uv", "Texture Scale", 100., 1., 5000.),
    ]),
    g("obj.group", "Group", "Scene", &[
        ch("group", "Group", 0, &["1", "2", "3", "4", "5"]), p3("position", "Position", 0., 0., 0.), an("rotation_x", "X Rotation", 0.), an("rotation_y", "Y Rotation", 0.), an("rotation_z", "Z Rotation", 0.), pc("size", "Scale", 100., 0., 10000.),
        ck("array", "Particle Replicator", false),
        ch("mode", "Replicator Shape", 0, &["Grid", "Ring", "Sphere", "Spiral", "Scatter"]), n("nx", "Columns", 3., 1., 200.), n("ny", "Rows", 1., 1., 200.), n("nz", "Layers", 3., 1., 200.), p3("spacing", "Spacing", 400., 400., 400.),
        n("count", "Particle Count", 12., 1., 5000.), n("radius", "Radius", 800., 0., 50000.), ck("face", "Face Outward", true), p3("turn", "Rotation per Copy", 0., 0., 0.), pc("step", "Scale Change", 0., -100., 500.), pc("scale", "Particle Size", 100., 0., 1000.),
        p3("rand_pos", "Position Random", 0., 0., 0.), pc("rand_rot", "Rotation Random", 0., 0., 100.), pc("rand_scale", "Size Random", 0., 0., 100.), pc("done", "Reveal", 100., 0., 100.), SEED,
    ]),
];

/// Judul bagian yang dimulai pada sebuah parameter, supaya daftar panjang bisa dilipat.
const SECTIONS: &[(&str, &[(&str, &str)])] = &[
    ("fx.twitch", &[("on_blur", "Enable"), ("speed_blur", "Blur"), ("speed_color", "Color"), ("speed_light", "Light"), ("speed_scale", "Scale"), ("speed_slide", "Slide"), ("speed_time", "Time")]),
    ("fx.emitter", &[("emitter", "Emitter"), ("life", "Particle"), ("size_life", "Over Life"), ("gravity", "Physics"), ("field", "Force Field"), ("trail", "Rendering"), ("parent", "Emit From Parent System")]),
    ("part.system", &[("emitter", "Emitter"), ("life", "Particle"), ("size_life", "Over Life"), ("gravity", "Physics"), ("field", "Force Field"), ("trail", "Rendering"), ("parent", "Emit From Parent System")]),
    ("fx.flares", &[("source", "Positioning"), ("p2", "Additional Flares"), ("bright", "Global Parameters"), ("dirt", "Lens Texture"), ("flicker", "Flicker"), ("edge", "Dynamic Triggering"), ("mask", "Foreground Layers"), ("only", "Render Mode")]),
    ("fx.swarm", &[("speed", "Behavior"), ("shape", "Appearance"), ("trail", "Rendering")]),
    ("fx.retimer", &[("quality", "Motion Estimation"), ("matte", "Foreground / Background"), ("guides", "Tracking Points")]),
    ("fx.stroke3d", &[("start", "Path"), ("taper", "Taper"), ("bend", "Transform"), ("copies", "Repeater"), ("camera", "Rendering")]),
    ("fx.surface", &[("amp", "Fractal"), ("draw", "Material"), ("camera", "Rendering")]),
    ("fx.wheels", &[("l_shadow", "Levels"), ("range", "Ranges")]),
    ("fx.selective", &[("h1", "Yellows"), ("h2", "Greens"), ("h3", "Cyans"), ("h4", "Blues"), ("h5", "Magentas")]),
    ("obj.model", &[("position", "Transform"), ("size", "Geometry"), ("own", "Material"), ("texture", "Textures")]),
    ("obj.group", &[("position", "World Transform"), ("array", "Particle Replicator"), ("rand_pos", "Random")]),
];
pub fn section(kind: &str, key: &str) -> Option<&'static str> {
    SECTIONS.iter().find(|s| s.0 == kind)?.1.iter().find(|s| s.0 == key).map(|s| s.1)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sections_point_to_real_settings() {
        for (k, v) in SECTIONS { for (p, _) in *v { assert!(prop_spec(k, p).is_some(), "{k}.{p}") } }
    }
}
