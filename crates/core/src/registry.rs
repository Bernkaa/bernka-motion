//! Katalog semua grup properti (transform, mask, shape, teks, efek) beserta spesifikasinya.
//! Menambah efek = satu entri di sini + satu cabang di crate render.
use crate::anim::Prop;
use crate::model::{next_id, Group, Node};
use crate::value::{BPath, Value};
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PKind {
    /// min, max (batas nilai), langkah geser
    Num(f64, f64, f64),
    Percent(f64, f64),
    Angle,
    Point,
    Point3,
    Scale,
    Size,
    Color,
    Check,
    Choice(&'static [&'static str]),
    /// Id layer lain (0 = tidak ada).
    Layer,
    Path,
    Text,
    Font,
    /// Jalur berkas; ekstensi yang diterima.
    File(&'static [&'static str]),
    Curve,
    /// Hasil hitungan; tidak disunting langsung.
    Data,
    /// Dua angka: min, max, langkah.
    Pair(f64, f64, f64),
    /// Tombol milik plugin.
    Button,
    /// Roda warna; 0,5 abu-abu berarti netral.
    Wheel,
    /// Gradasi berupa teks `posisi:rrggbb` dipisah spasi.
    Gradient,
}

#[derive(Clone, Copy, Debug)]
pub enum Def {
    N(f64),
    P2(f64, f64),
    P3(f64, f64, f64),
    /// Pecahan ukuran layer, diubah menjadi piksel saat grup dibuat.
    Rel(f64, f64),
    C(f64, f64, f64),
    C4(f64, f64, f64, f64),
    T(&'static str),
    Curve,
    /// Kurva datar di tengah.
    Flat,
    Path,
    Data,
}

#[derive(Clone, Copy, Debug)]
pub struct PSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: PKind,
    pub def: Def,
}
#[derive(Clone, Copy, Debug)]
pub struct GSpec {
    pub kind: &'static str,
    pub label: &'static str,
    pub cat: &'static str,
    pub props: &'static [PSpec],
}

pub(crate) const fn n(key: &'static str, label: &'static str, d: f64, lo: f64, hi: f64) -> PSpec {
    let r = hi - lo;
    let step = if r > 2000. { 1. } else if r > 150. { 0.5 } else if r > 15. { 0.1 } else { 0.01 };
    PSpec { key, label, kind: PKind::Num(lo, hi, step), def: Def::N(d) }
}
pub(crate) const fn pc(key: &'static str, label: &'static str, d: f64, lo: f64, hi: f64) -> PSpec {
    PSpec { key, label, kind: PKind::Percent(lo, hi), def: Def::N(d) }
}
pub(crate) const fn an(key: &'static str, label: &'static str, d: f64) -> PSpec {
    PSpec { key, label, kind: PKind::Angle, def: Def::N(d) }
}
pub(crate) const fn ck(key: &'static str, label: &'static str, d: bool) -> PSpec {
    PSpec { key, label, kind: PKind::Check, def: Def::N(if d { 1. } else { 0. }) }
}
pub(crate) const fn ch(key: &'static str, label: &'static str, d: usize, o: &'static [&'static str]) -> PSpec {
    PSpec { key, label, kind: PKind::Choice(o), def: Def::N(d as f64) }
}
pub(crate) const fn co(key: &'static str, label: &'static str, r: f64, g: f64, b: f64) -> PSpec {
    PSpec { key, label, kind: PKind::Color, def: Def::C(r, g, b) }
}
pub(crate) const fn pt(key: &'static str, label: &'static str, x: f64, y: f64) -> PSpec {
    PSpec { key, label, kind: PKind::Point, def: Def::Rel(x, y) }
}
pub(crate) const fn xy(key: &'static str, label: &'static str, x: f64, y: f64) -> PSpec {
    PSpec { key, label, kind: PKind::Point, def: Def::P2(x, y) }
}
pub(crate) const fn sz(key: &'static str, label: &'static str, x: f64, y: f64) -> PSpec {
    PSpec { key, label, kind: PKind::Size, def: Def::P2(x, y) }
}
pub(crate) const fn p3(key: &'static str, label: &'static str, x: f64, y: f64, z: f64) -> PSpec {
    PSpec { key, label, kind: PKind::Point3, def: Def::P3(x, y, z) }
}
pub(crate) const fn ly(key: &'static str, label: &'static str) -> PSpec {
    PSpec { key, label, kind: PKind::Layer, def: Def::N(0.) }
}
pub(crate) const fn path(key: &'static str, label: &'static str) -> PSpec {
    PSpec { key, label, kind: PKind::Path, def: Def::Path }
}
pub(crate) const fn dt(key: &'static str, label: &'static str) -> PSpec {
    PSpec { key, label, kind: PKind::Data, def: Def::Data }
}
pub(crate) const fn cv(key: &'static str, label: &'static str) -> PSpec {
    PSpec { key, label, kind: PKind::Curve, def: Def::Curve }
}
pub(crate) const fn tx(key: &'static str, label: &'static str, d: &'static str, font: bool) -> PSpec {
    PSpec { key, label, kind: if font { PKind::Font } else { PKind::Text }, def: Def::T(d) }
}
/// Kurva geseran: garis datar di tengah berarti tidak berubah.
pub(crate) const fn fl(key: &'static str, label: &'static str) -> PSpec {
    PSpec { key, label, kind: PKind::Curve, def: Def::Flat }
}
pub(crate) const fn wh(key: &'static str, label: &'static str) -> PSpec {
    PSpec { key, label, kind: PKind::Wheel, def: Def::C(0.5, 0.5, 0.5) }
}
const MASKS: &[&str] = &["None", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6", "Mask 7", "Mask 8"];
pub(crate) const fn gr(key: &'static str, label: &'static str, d: &'static str) -> PSpec {
    PSpec { key, label, kind: PKind::Gradient, def: Def::T(d) }
}
pub(crate) const fn file(key: &'static str, label: &'static str, ext: &'static [&'static str]) -> PSpec {
    PSpec { key, label, kind: PKind::File(ext), def: Def::T("") }
}
pub(crate) const fn g(kind: &'static str, label: &'static str, cat: &'static str, props: &'static [PSpec]) -> GSpec {
    GSpec { kind, label, cat, props }
}

const BIG: f64 = 1e6;
const DIRS: &[&str] = &["Both", "Horizontal", "Vertical"];
pub const BLUR: &str = "Blur & Sharpen";
pub const COL: &str = "Color Correction";
pub const STY: &str = "Stylize";
pub const DIS: &str = "Distort";
pub const GEN: &str = "Generate";
pub const NOI: &str = "Noise & Grain";
pub const KEY: &str = "Keying";
pub const MAT: &str = "Matte";
pub const CHA: &str = "Channel";
pub const PER: &str = "Perspective";
pub const TIM: &str = "Time";
pub const TRA: &str = "Transition";
pub const CTL: &str = "Expression Controls";
pub const SIM: &str = "Simulation";
/// Efek yang mengubah benda 3D itu sendiri, bukan gambarnya.
pub const D3: &str = "3D Objects";
pub const AUD: &str = "Audio";
pub const TXT: &str = "Text";
pub const UTI: &str = "Utility";
pub const CH3: &str = "3D Channel";
pub const VRV: &str = "Immersive Video";
/// Urutan kategori di panel Effects.
pub const CATEGORIES: &[&str] = &[CH3, D3, AUD, BLUR, CHA, COL, DIS, CTL, GEN, VRV, KEY, MAT, NOI, PER, SIM, STY, TXT, TIM, TRA, UTI];

const SG_TR: &[PSpec] = &[
    xy("anchor", "Anchor Point", 0., 0.),
    xy("position", "Position", 0., 0.),
    PSpec { key: "scale", label: "Scale", kind: PKind::Scale, def: Def::P2(100., 100.) },
    an("rotation", "Rotation", 0.),
    pc("opacity", "Opacity", 100., 0., 100.),
    n("skew", "Skew", 0., -85., 85.),
    an("skew_axis", "Skew Axis", 0.),
    ch("blend", "Blend Mode", 0, BLENDS),
];
/// Urutannya sama dengan `Blend::ALL`.
const BLENDS: &[&str] = &["Normal", "Dissolve", "Darken", "Multiply", "Color Burn", "Linear Burn", "Darker Color", "Add", "Lighten", "Screen", "Color Dodge", "Lighter Color", "Overlay", "Soft Light", "Hard Light", "Linear Light", "Vivid Light", "Pin Light", "Hard Mix", "Difference", "Exclusion", "Subtract", "Divide", "Hue", "Saturation", "Color", "Luminosity"];
const COMP: &[&str] = &["Below Previous in Same Group", "Above Previous in Same Group"];
const WEDGE: [PSpec; 17] = [n("dash2", "Dash 2", 0., 0., 2000.), n("gap2", "Gap 2", 0., 0., 2000.), n("dash3", "Dash 3", 0., 0., 2000.), n("gap3", "Gap 3", 0., 0., 2000.),
    ch("t_units", "Taper Length Units", 0, &["Percent", "Pixels"]), n("t_start", "Taper Start Length", 0., 0., 10000.), n("t_end", "Taper End Length", 0., 0., 10000.), pc("t_sw", "Taper Start Width", 0., 0., 100.), pc("t_ew", "Taper End Width", 0., 0., 100.), pc("t_se", "Taper Start Ease", 0., 0., 100.), pc("t_ee", "Taper End Ease", 0., 0., 100.),
    pc("w_amount", "Wave Amount", 0., 0., 100.), ch("w_units", "Wave Units", 0, &["Pixels", "Cycles"]), n("w_len", "Wavelength or Cycles", 100., 0.5, 10000.), an("w_phase", "Wave Phase", 0.), ch("blend", "Blend Mode", 0, BLENDS), ch("comp", "Composite", 0, COMP)];

/// Parameter satu sistem partikel; sistem tambahan memakai daftar yang sama.
const EMIT: &[PSpec] = &[
    ch("behave", "Emitter Behavior", 0, &["Continuous", "Explode"]),    ch("emitter", "Emitter Type", 0, &["Point", "Box", "Sphere", "Ring", "Layer", "Lights", "Masks", "Layer Grid", "3D Model Surface"]), ly("layer", "Emitter Layer"), pt("pos", "Position", 0.5, 0.5), n("z", "Position Z", 0., -20000., 20000.), p3("area", "Emitter Size", 400., 400., 400.), n("rate", "Particles per Second", 400., 0., 20000.), n("warm", "Pre Run (sec)", 0., 0., 60.), ch("dir", "Direction", 1, &["Uniform", "Directional", "Outwards", "Bi-Directional", "Disc", "Inwards"]), an("yaw", "Direction X", 0.), an("pitch", "Direction Z", 0.), n("spread", "Spread Angle", 60., 0., 360.), n("speed", "Velocity", 520., 0., 20000.), pc("speed_r", "Velocity Random", 40., 0., 100.), pc("inherit", "Velocity from Motion", 0., -200., 200.),
    n("life", "Life (sec)", 2.5, 0.03, 60.), pc("life_r", "Life Random", 30., 0., 100.), ch("shape", "Particle Type", 0, &["Glow Sphere", "Sphere", "Square", "Star", "Streaklet", "Cloudlet", "Sprite Layer"]), ly("sprite", "Sprite Layer"), ck("tint", "Tint Sprite", false), n("size", "Size", 14., 0.1, 2000.), pc("size_r", "Size Random", 60., 0., 100.), pc("opacity", "Opacity", 100., 0., 100.), n("spin", "Rotation Speed", 0., -3600., 3600.), ch("color_mode", "Set Color", 0, &["Over Life", "Random", "From Emitter", "By Speed", "Gradient Over Life", "Random from Gradient"]), co("c1", "Birth Color", 1., 0.93, 0.7), co("c2", "Middle Color", 1., 0.5, 0.2), co("c3", "Death Color", 0.7, 0.1, 0.35),
    ch("size_life", "Size over Life", 0, &["Constant", "Shrink", "Grow", "Bell", "Pop In and Out", "Fast Shrink", "Curve"]), cv("size_curve", "Size Curve"), ch("op_life", "Opacity over Life", 4, &["Constant", "Fade Out", "Fade In", "Bell", "Fade In and Out", "Fast Fade", "Curve"]), cv("op_curve", "Opacity Curve"), gr("grad", "Color Gradient", "0:fff4c8 0.35:ff9a3c 0.7:e0304a 1:3a1a6a"),
    n("gravity", "Gravity", 200., -10000., 10000.), n("drag", "Air Resistance", 0.4, 0., 20.), p3("wind", "Wind", 0., 0., 0.), ch("turb_type", "Turbulence Type", 0, &["Random Push", "Fluid Swirl"]), n("turb", "Turbulence", 140., 0., 10000.), n("turb_size", "Turbulence Scale", 260., 1., 10000.), n("turb_speed", "Turbulence Evolution", 0.4, 0., 20.), ck("floor", "Bounce on Floor", false), n("floor_y", "Floor Position", 900., -10000., 10000.), pc("bounce", "Bounciness", 50., 0., 100.),
    ck("field", "Use Force Field", false), p3("f_pos", "Field Position", 960., 540., 0.), n("f_radius", "Field Radius", 400., 1., 20000.), n("f_force", "Push (+) / Pull (-)", 0., -20000., 20000.), n("f_swirl", "Swirl", 0., -20000., 20000.), ck("f_hard", "Solid Sphere", false),
    n("trail", "Trail Length (sec)", 0., 0., 10.), pc("trail_w", "Trail Thickness", 40., 1., 200.), n("shutter", "Motion Blur Angle", 180., 0., 720.), pc("shade", "Self Shadow", 0., 0., 100.), ck("camera", "Use Composition Camera", true), n("fog", "Distance Fade (0 = off)", 0., 0., 100000.), ch("blend", "Transfer Mode", 0, &["Add", "Normal"]), n("seed", "Random Seed", 0., 0., 1000.), ck("over", "Composite On Original", true),
    ch("parent", "Emit From", 0, &["Own Emitter", "Along Parent Path", "At Parent Death", "At Parent Bounce"]), n("per", "Particles per Parent", 20., 1., 500.), pc("child_vel", "Velocity from Parent", 20., -200., 200.), pc("child_col", "Color from Parent", 0., 0., 100.),
];
pub static GROUPS: &[GSpec] = &[
    g("root", "Layer", "", &[]),
    g("masks", "Masks", "", &[]),
    g("effects", "Effects", "", &[]),
    g("essential", "Essential Properties", "", &[]),
    g("contents", "Contents", "", &[]),
    g("animators", "Animators", "", &[]),
    g("transform", "Transform", "", &[
        p3("anchor", "Anchor Point", 0., 0., 0.),
        p3("position", "Position", 0., 0., 0.),
        PSpec { key: "scale", label: "Scale", kind: PKind::Scale, def: Def::P3(100., 100., 100.) },
        p3("orientation", "Orientation", 0., 0., 0.),
        an("rotation_x", "X Rotation", 0.),
        an("rotation_y", "Y Rotation", 0.),
        an("rotation", "Rotation", 0.),
        pc("opacity", "Opacity", 100., 0., 100.),
    ]),
    g("source", "Solid", "", &[sz("size", "Size", 1920., 1080.), co("color", "Color", 0.5, 0.5, 0.5)]),
    g("remap", "Time Remap", "", &[n("time", "Time Remap", 0., 0., 86400.)]),
    g("audio", "Audio", "", &[n("level", "Audio Level (dB)", 0., -96., 24.), n("pan", "Pan", 0., -100., 100.)]),
    g("material", "Material Options", "", &[
        ck("lights", "Accepts Lights", true),
        pc("ambient", "Ambient", 100., 0., 100.),
        pc("diffuse", "Diffuse", 60., 0., 100.),
        pc("specular", "Specular", 30., 0., 100.),
        n("shininess", "Shininess", 20., 1., 100.),
        ch("cast", "Casts Shadows", 0, &["Off", "On", "Only"]),
        ck("accept", "Accepts Shadows", true),
        pc("transmit", "Light Transmission", 0., 0., 100.),
    ]),
    g("geometry", "Geometry Options", "", &[
        n("depth", "Extrusion Depth", 0., 0., 5000.),
        ch("bevel", "Bevel Style", 2, &["None", "Angular", "Round"]),
        n("bevel_size", "Bevel Depth", 2., 0., 200.),
        pc("metal", "Metallic", 0., 0., 100.),
        pc("rough", "Roughness", 45., 0., 100.),
        ck("side_on", "Use Side Color", false),
        co("side", "Side Color", 0.2, 0.2, 0.24),
    ]),
    g("mesh", "3D Shape", "", &[
        ch("shape", "Shape", 1, &["Sphere", "Cube", "Cylinder", "Cone", "Torus", "Capsule", "Plane"]),
        p3("size", "Size", 400., 400., 400.),
        pc("round", "Roundness", 8., 0., 100.),
        pc("tube", "Torus Thickness", 45., 1., 100.),
        n("detail", "Detail", 48., 3., 256.),
        co("color", "Color", 0.95, 0.55, 0.25),
        ly("texture", "Texture Layer"),
        pc("metal", "Metallic", 0., 0., 100.),
        pc("rough", "Roughness", 40., 0., 100.),
        co("emit", "Emission Color", 1., 0.8, 0.5),
        pc("glow", "Emission", 0., 0., 1000.),
    ]),
    g("camera", "Camera Options", "", &[
        p3("target", "Point of Interest", 0., 0., 0.),
        ck("two_node", "Use Point of Interest", true),
        n("zoom", "Zoom (px)", 1866.7, 1., 100000.),
        ck("dof", "Depth of Field", false),
        n("focus", "Focus Distance", 1866.7, 1., 100000.),
        n("aperture", "Aperture", 25., 0., 1000.),
        pc("blur_level", "Blur Level", 100., 0., 500.),
        ch("iris", "Iris Shape", 0, &["Soft", "Fast Rectangle", "Triangle", "Square", "Pentagon", "Hexagon", "Heptagon", "Octagon", "Nonagon", "Decagon"]), an("iris_rot", "Iris Rotation", 0.), pc("iris_round", "Iris Roundness", 0., 0., 100.), n("iris_aspect", "Iris Aspect Ratio", 1., 0.1, 10.), pc("iris_fringe", "Iris Diffraction Fringe", 0., 0., 500.),
        pc("hl_gain", "Highlight Gain", 0., 0., 100.), n("hl_th", "Highlight Threshold", 255., 0., 255.), pc("hl_sat", "Highlight Saturation", 0., 0., 100.),
    ]),
    g("light", "Light Options", "", &[
        ch("type", "Light Type", 1, &["Ambient", "Point", "Spot", "Parallel"]),
        pc("intensity", "Intensity", 100., -500., 1000.),
        co("color", "Color", 1., 1., 1.),
        p3("target", "Point of Interest", 0., 0., 0.),
        n("cone", "Cone Angle", 90., 0., 180.),
        pc("feather", "Cone Feather", 50., 0., 100.),
        n("radius", "Fade-Out Distance (0 = off)", 0., 0., 100000.),
        ck("shadows", "Casts Shadows", false),
        pc("darkness", "Shadow Darkness", 100., 0., 100.),
        n("diffusion", "Shadow Diffusion", 0., 0., 2000.),
        ch("falloff", "Falloff", 0, &["None", "Smooth", "Inverse Square Clamped"]), n("f_radius", "Falloff Radius", 500., 0., 100000.), n("f_dist", "Falloff Distance", 500., 0., 100000.),
    ]),
    g("mask", "Mask", "", &[
        ch("mode", "Mode", 0, &["Add", "Subtract", "Intersect", "Difference", "None", "Lighten", "Darken"]),
        ck("invert", "Inverted", false),
        path("path", "Mask Path"),
        n("feather", "Mask Feather", 0., 0., 2000.),
        pc("opacity", "Mask Opacity", 100., 0., 100.),
        n("expansion", "Mask Expansion", 0., -2000., 2000.),
        path("edge", "Variable Feather"),
        n("feather_y", "Vertical Feather (-1 = same)", -1., -1., 2000.),
        ck("lock", "Locked", false),
        ch("color", "Mask Color", 0, &["Default", "Red", "Yellow", "Aqua", "Pink", "Lavender", "Orange", "Blue", "White"]),
    ]),
    // --- Teks ---
    g("text", "Text", "", &[
        tx("text", "Source Text", "Text", false),
        tx("font", "Font", "Poppins Bold", true),
        n("size", "Font Size", 96., 1., 2000.),
        co("fill", "Fill Color", 1., 1., 1.),
        ck("fill_on", "Fill", true),
        co("stroke", "Stroke Color", 0., 0., 0.),
        n("stroke_width", "Stroke Width", 0., 0., 200.),
        n("tracking", "Tracking", 0., -500., 2000.),
        pc("leading", "Line Spacing", 120., 0., 500.),
        n("baseline", "Baseline Shift", 0., -500., 500.),
        ch("align", "Paragraph", 1, &["Left", "Center", "Right", "Justify Last Left", "Justify Last Centered", "Justify Last Right", "Justify All"]),
        n("wrap", "Wrap (0 = off)", 0., 0., 30000.),
        n("box_h", "Text Box Height (0 = auto)", 0., 0., 30000.),
        ch("case", "Case", 0, &["Normal", "ALL CAPS", "lowercase", "Small Caps"]),
        ck("box_on", "Background Box", false),
        co("box_color", "Box Color", 0.08, 0.09, 0.11),
        n("box_pad", "Box Padding", 24., 0., 500.),
        n("box_round", "Box Roundness", 18., 0., 500.),
        pc("reveal", "Type On", 100., 0., 100.),
        ch("cursor", "Cursor", 0, &["None", "Bar", "Underscore", "Block"]),
        n("scramble", "Scramble Characters", 0., 0., 200.),
        ch("scr_set", "Scramble With", 0, &["Letters", "Digits", "Binary", "Symbols", "Letters and Digits"]),
        n("scr_rate", "Scrambles per Second", 15., 0.1, 60.),
        ck("on_path", "Follow First Mask Path", false),
        pc("path_offset", "Path Offset", 0., -1000., 1000.),
        pc("hscale", "Horizontal Scale", 100., 1., 1000.),
        pc("vscale", "Vertical Scale", 100., 1., 1000.),
        ck("bold", "Faux Bold", false),
        ck("italic", "Faux Italic", false),
        ch("script", "Position", 0, &["Normal", "Superscript", "Subscript"]),
        ch("orient", "Orientation", 0, &["Horizontal", "Vertical", "Vertical, Upright Roman"]),
        n("ind_l", "Indent Left Margin", 0., 0., 10000.),
        n("ind_r", "Indent Right Margin", 0., 0., 10000.),
        n("ind_f", "Indent First Line", 0., -10000., 10000.),
        n("sp_b", "Space Before Paragraph", 0., -2000., 2000.),
        n("sp_a", "Space After Paragraph", 0., -2000., 2000.),
        n("wght", "Variable Font: Weight (0 = default)", 0., 0., 1000.),
        n("wdth", "Variable Font: Width (0 = default)", 0., 0., 1000.),
        n("slnt", "Variable Font: Slant", 0., -90., 90.),
        n("opsz", "Variable Font: Optical Size (0 = default)", 0., 0., 1000.),
        tx("runs", "Character Styles", "", false),
        ck("path_rev", "Reverse Path", false), ck("path_perp", "Perpendicular To Path", true), ck("path_force", "Force Alignment", false), n("path_first", "First Margin", 0., -10000., 10000.), n("path_last", "Last Margin", 0., -10000., 10000.),
        ch("group", "Anchor Point Grouping", 0, &["Character", "Word", "Line", "All"]), xy("galign", "Grouping Alignment (%)", 0., 0.), ch("fs", "Fill & Stroke", 0, &["Per Character Palette", "All Fills Over All Strokes", "All Strokes Over All Fills"]), ch("blend", "Inter-Character Blending", 0, BLENDS),
    ]),
    g("animator", "Animator", "", &[
        ch("based", "Based On", 0, &["Characters", "Characters Excluding Spaces", "Words", "Lines"]),
        ch("shape", "Shape", 0, &["Square", "Ramp Up", "Ramp Down", "Triangle", "Round", "Smooth"]),
        pc("start", "Start", 0., -100., 200.),
        pc("end", "End", 100., -100., 200.),
        pc("offset", "Offset", 0., -200., 200.),
        pc("amount", "Amount", 100., -100., 100.),
        ck("random", "Randomize Order", false),
        n("seed", "Random Seed", 0., 0., 1000.),
        n("wiggle", "Wiggles/Second (0 = off)", 0., 0., 60.),
        xy("position", "Position", 0., 0.),
        PSpec { key: "scale", label: "Scale", kind: PKind::Scale, def: Def::P2(100., 100.) },
        an("rotation", "Rotation", 0.),
        an("rotation_x", "X Rotation (3D)", 0.),
        an("rotation_y", "Y Rotation (3D)", 0.),
        pc("opacity", "Opacity", 100., 0., 100.),
        n("tracking", "Tracking", 0., -500., 2000.),
        n("blur", "Blur", 0., 0., 200.),
        ck("color_on", "Use Fill Color", false),
        co("color", "Fill Color", 1., 0.45, 0.2),
        n("wght", "Font Weight", 0., -1000., 1000.),
        ch("units", "Units", 0, &["Percentage", "Index"]), ch("mode", "Mode", 0, &["Add", "Subtract", "Intersect", "Min", "Max", "Difference"]), pc("smooth", "Smoothness", 100., 0., 100.), pc("ease_hi", "Ease High", 0., -100., 100.), pc("ease_lo", "Ease Low", 0., -100., 100.),
        xy("anchor", "Anchor Point", 0., 0.), n("z", "Z Position", 0., -10000., 10000.), n("skew", "Skew", 0., -85., 85.), an("skew_axis", "Skew Axis", 0.),
        ck("st_on", "Use Stroke Color", false), co("st_color", "Stroke Color", 1., 1., 1.), n("st_width", "Stroke Width", 0., -200., 200.), pc("st_op", "Stroke Opacity", 100., 0., 100.),
        pc("f_op", "Fill Opacity", 100., 0., 100.), an("f_hue", "Fill Hue", 0.), pc("f_sat", "Fill Saturation", 0., -100., 100.), pc("f_bri", "Fill Brightness", 0., -100., 100.),
        xy("line", "Line Spacing", 0., 0.), n("chr_off", "Character Offset", 0., -1000., 1000.), n("chr_val", "Character Value (0 = off)", 0., 0., 65535.), ch("chr_range", "Character Range", 0, &["Preserve Case & Digits", "Full Unicode"]),
    ]),
    g("sel.range", "Range Selector", "Selector", &[
        ch("based", "Based On", 0, &["Characters", "Characters Excluding Spaces", "Words", "Lines"]), ch("shape", "Shape", 0, &["Square", "Ramp Up", "Ramp Down", "Triangle", "Round", "Smooth"]),
        pc("start", "Start", 0., -100., 200.), pc("end", "End", 100., -100., 200.), pc("offset", "Offset", 0., -200., 200.), pc("amount", "Amount", 100., -100., 100.), ck("random", "Randomize Order", false), n("seed", "Random Seed", 0., 0., 1000.),
        ch("units", "Units", 0, &["Percentage", "Index"]), ch("mode", "Mode", 2, &["Add", "Subtract", "Intersect", "Min", "Max", "Difference"]), pc("smooth", "Smoothness", 100., 0., 100.), pc("ease_hi", "Ease High", 0., -100., 100.), pc("ease_lo", "Ease Low", 0., -100., 100.),
    ]),
    g("sel.wiggly", "Wiggly Selector", "Selector", &[
        ch("mode", "Mode", 2, &["Add", "Subtract", "Intersect", "Min", "Max", "Difference"]), pc("max", "Max Amount", 100., -100., 100.), pc("min", "Min Amount", -100., -100., 100.), ch("based", "Based On", 0, &["Characters", "Characters Excluding Spaces", "Words", "Lines"]),
        n("speed", "Wiggles/Second", 2., 0., 60.), pc("corr", "Correlation", 50., 0., 100.), an("tphase", "Temporal Phase", 0.), an("sphase", "Spatial Phase", 0.), n("seed", "Random Seed", 0., 0., 1000.),
    ]),
    g("sel.expr", "Expression Selector", "Selector", &[ch("based", "Based On", 0, &["Characters", "Characters Excluding Spaces", "Words", "Lines"]), pc("amount", "Amount", 100., -100., 100.)]),
    // --- Shape ---
    g("shape.group", "Group", "Shape", &[]),
    g("shape.transform", "Group Transform", "", SG_TR),
    g("shape.rect", "Rectangle Path", "Shape", &[
        sz("size", "Size", 300., 200.),
        xy("position", "Position", 0., 0.),
        n("round", "Roundness", 0., 0., 5000.),
    ]),
    g("shape.ellipse", "Ellipse Path", "Shape", &[sz("size", "Size", 200., 200.), xy("position", "Position", 0., 0.)]),
    g("shape.star", "Polystar Path", "Shape", &[
        ch("type", "Type", 0, &["Star", "Polygon"]),
        n("points", "Points", 5., 3., 100.),
        xy("position", "Position", 0., 0.),
        an("rotation", "Rotation", 0.),
        n("inner", "Inner Radius", 60., 0., 5000.),
        n("outer", "Outer Radius", 130., 0., 5000.),
        pc("inner_round", "Inner Roundness", 0., -500., 500.),
        pc("outer_round", "Outer Roundness", 0., -500., 500.),
    ]),
    g("shape.path", "Path", "Shape", &[path("path", "Path")]),
    g("shape.fill", "Fill", "Shape", &[
        co("color", "Color", 0.95, 0.55, 0.25),
        pc("opacity", "Opacity", 100., 0., 100.),
        ch("rule", "Fill Rule", 0, &["Non-Zero", "Even-Odd"]),
        ch("blend", "Blend Mode", 0, BLENDS), ch("comp", "Composite", 0, COMP),
    ]),
    g("shape.gfill", "Gradient Fill", "Shape", &[
        ch("type", "Type", 0, &["Linear", "Radial"]),
        xy("start", "Start Point", -100., 0.),
        xy("end", "End Point", 100., 0.),
        co("color1", "Start Color", 1., 0.75, 0.3),
        co("color2", "End Color", 0.85, 0.2, 0.35),
        tx("stops", "Middle Stops", "", false),
        pc("opacity", "Opacity", 100., 0., 100.),
        ch("rule", "Fill Rule", 0, &["Non-Zero", "Even-Odd"]),
        ch("blend", "Blend Mode", 0, BLENDS), ch("comp", "Composite", 0, COMP),
    ]),
    g("shape.gstroke", "Gradient Stroke", "Shape", &[
        ch("type", "Type", 0, &["Linear", "Radial"]),
        xy("start", "Start Point", -100., 0.),
        xy("end", "End Point", 100., 0.),
        co("color1", "Start Color", 1., 0.75, 0.3),
        co("color2", "End Color", 0.85, 0.2, 0.35),
        tx("stops", "Middle Stops", "", false),
        pc("opacity", "Opacity", 100., 0., 100.),
        n("width", "Stroke Width", 4., 0., 1000.),
        ch("cap", "Line Cap", 1, &["Butt", "Round", "Square"]),
        ch("join", "Line Join", 1, &["Miter", "Round", "Bevel"]),
        n("miter", "Miter Limit", 4., 1., 100.),
        n("dash", "Dash (0 = solid)", 0., 0., 2000.),
        n("gap", "Gap", 10., 0., 2000.),
        n("dash_offset", "Dash Offset", 0., -BIG, BIG),
        WEDGE[0], WEDGE[1], WEDGE[2], WEDGE[3], WEDGE[4], WEDGE[5], WEDGE[6], WEDGE[7], WEDGE[8], WEDGE[9], WEDGE[10], WEDGE[11], WEDGE[12], WEDGE[13], WEDGE[14], WEDGE[15], WEDGE[16],
    ]),
    g("shape.stroke", "Stroke", "Shape", &[
        co("color", "Color", 1., 1., 1.),
        pc("opacity", "Opacity", 100., 0., 100.),
        n("width", "Stroke Width", 4., 0., 1000.),
        ch("cap", "Line Cap", 1, &["Butt", "Round", "Square"]),
        ch("join", "Line Join", 1, &["Miter", "Round", "Bevel"]),
        n("miter", "Miter Limit", 4., 1., 100.),
        n("dash", "Dash (0 = solid)", 0., 0., 2000.),
        n("gap", "Gap", 10., 0., 2000.),
        n("dash_offset", "Dash Offset", 0., -BIG, BIG),
        WEDGE[0], WEDGE[1], WEDGE[2], WEDGE[3], WEDGE[4], WEDGE[5], WEDGE[6], WEDGE[7], WEDGE[8], WEDGE[9], WEDGE[10], WEDGE[11], WEDGE[12], WEDGE[13], WEDGE[14], WEDGE[15], WEDGE[16],
    ]),
    g("shape.trim", "Trim Paths", "Shape", &[
        pc("start", "Start", 0., 0., 100.),
        pc("end", "End", 100., 0., 100.),
        an("offset", "Offset", 0.),
        ch("mode", "Trim Multiple Shapes", 0, &["Simultaneously", "Individually"]),
    ]),
    g("shape.merge", "Merge Paths", "Shape", &[ch("mode", "Mode", 1, &["Merge", "Add", "Subtract", "Intersect", "Exclude Intersections"])]),
    g("shape.offset", "Offset Paths", "Shape", &[n("amount", "Amount", 10., -5000., 5000.), ch("join", "Line Join", 0, &["Miter", "Round", "Bevel"]), n("miter", "Miter Limit", 4., 1., 100.), n("copies", "Copies", 1., 1., 100.), n("copy_offset", "Copy Offset", 0., -100., 100.)]),
    g("shape.twist", "Twist", "Shape", &[an("angle", "Angle", 90.), xy("center", "Center", 0., 0.)]),
    g("shape.wigtf", "Wiggle Transform", "Shape", &[n("speed", "Wiggles/Second", 2., 0., 60.), pc("corr", "Correlation", 50., 0., 100.), an("tphase", "Temporal Phase", 0.), an("sphase", "Spatial Phase", 0.), n("seed", "Random Seed", 0., 0., 1000.), xy("anchor", "Anchor Point", 0., 0.), xy("position", "Position", 30., 30.), PSpec { key: "scale", label: "Scale", kind: PKind::Scale, def: Def::P2(0., 0.) }, an("rotation", "Rotation", 0.)]),
    g("shape.round", "Round Corners", "Shape", &[n("radius", "Radius", 10., 0., 5000.)]),
    g("shape.repeater", "Repeater", "Shape", &[
        n("copies", "Copies", 3., 0., 500.),
        n("offset", "Offset", 0., -500., 500.),
        xy("anchor", "Anchor Point", 0., 0.),
        xy("position", "Position", 100., 0.),
        PSpec { key: "scale", label: "Scale", kind: PKind::Scale, def: Def::P2(100., 100.) },
        an("rotation", "Rotation", 0.),
        pc("start_opacity", "Start Opacity", 100., 0., 100.),
        pc("end_opacity", "End Opacity", 100., 0., 100.),
        ch("comp", "Composite", 0, &["Below", "Above"]),
    ]),
    g("shape.wiggle", "Wiggle Paths", "Shape", &[
        n("size", "Size", 10., 0., 1000.),
        n("detail", "Detail", 6., 1., 50.),
        n("speed", "Wiggles/Second", 2., 0., 60.),
        n("seed", "Random Seed", 0., 0., 1000.),
        pc("corr", "Correlation", 50., 0., 100.), an("tphase", "Temporal Phase", 0.), an("sphase", "Spatial Phase", 0.), ch("points", "Points", 0, &["Corner", "Smooth"]),
    ]),
    g("shape.zigzag", "Zig Zag", "Shape", &[n("size", "Size", 10., -1000., 1000.), n("ridges", "Ridges per Segment", 5., 0., 100.), ck("smooth", "Smooth", false)]),
    g("shape.pucker", "Pucker & Bloat", "Shape", &[pc("amount", "Amount", 20., -400., 400.)]),
    // --- Blur ---
    g("fx.gaussian", "Gaussian Blur", BLUR, &[n("radius", "Blurriness", 10., 0., 1000.), ch("dir", "Blur Dimensions", 0, DIRS), ck("edge", "Repeat Edge Pixels", false)]),
    g("fx.box", "Fast Box Blur", BLUR, &[n("radius", "Blur Radius", 10., 0., 1000.), n("iter", "Iterations", 1., 1., 10.), ch("dir", "Blur Dimensions", 0, DIRS), ck("edge", "Repeat Edge Pixels", false)]),
    g("fx.directional", "Directional Blur", BLUR, &[an("angle", "Direction", 0.), n("length", "Blur Length", 20., 0., 1000.)]),
    g("fx.radial", "Radial Blur", BLUR, &[n("amount", "Amount", 10., 0., 200.), pt("center", "Center", 0.5, 0.5), ch("type", "Type", 1, &["Spin", "Zoom"])]),
    g("fx.sharpen", "Sharpen", BLUR, &[n("amount", "Sharpen Amount", 50., 0., 500.)]),
    g("fx.unsharp", "Unsharp Mask", BLUR, &[pc("amount", "Amount", 80., 0., 500.), n("radius", "Radius", 3., 0.1, 250.), n("threshold", "Threshold", 0., 0., 255.)]),
    g("fx.bilateral", "Smart Blur", BLUR, &[n("radius", "Radius", 6., 1., 40.), pc("threshold", "Threshold", 12., 0.5, 100.)]),
    g("fx.bokeh", "Camera Lens Blur", BLUR, &[n("radius", "Radius", 14., 0., 80.), n("bright", "Highlight Boost", 3., 0., 20.), pc("threshold", "Highlight Threshold", 70., 0., 100.), n("blades", "Iris Blades (0 = round)", 6., 0., 12.)]),
    // --- Warna ---
    g("fx.lut", "Apply Color LUT", COL, &[PSpec { key: "file", label: "LUT File", kind: PKind::File(&["cube"]), def: Def::T("") }, pc("amount", "Intensity", 100., 0., 100.)]),
    g("fx.levels", "Levels", COL, &[
        ch("channel", "Channel", 0, &["RGB", "Red", "Green", "Blue", "Alpha"]),
        n("in_black", "Input Black", 0., 0., 255.),
        n("in_white", "Input White", 255., 0., 255.),
        n("gamma", "Gamma", 1., 0.05, 10.),
        n("out_black", "Output Black", 0., 0., 255.),
        n("out_white", "Output White", 255., 0., 255.),
    ]),
    g("fx.curves", "Curves", COL, &[cv("rgb", "RGB"), cv("r", "Red"), cv("g", "Green"), cv("b", "Blue")]),
    g("fx.brightness", "Brightness & Contrast", COL, &[n("brightness", "Brightness", 0., -150., 150.), n("contrast", "Contrast", 0., -100., 100.), ck("legacy", "Use Legacy", true)]),
    g("fx.hue", "Hue/Saturation", COL, &[
        an("hue", "Master Hue", 0.),
        n("sat", "Master Saturation", 0., -100., 100.),
        n("light", "Master Lightness", 0., -100., 100.),
        ck("colorize", "Colorize", false),
        an("c_hue", "Colorize Hue", 0.), pc("c_sat", "Colorize Saturation", 50., 0., 100.), n("c_light", "Colorize Lightness", 0., -100., 100.),
        an("h0", "Reds Hue", 0.), n("s0", "Reds Saturation", 0., -100., 100.), n("l0", "Reds Lightness", 0., -100., 100.), an("h1", "Yellows Hue", 0.), n("s1", "Yellows Saturation", 0., -100., 100.), n("l1", "Yellows Lightness", 0., -100., 100.), an("h2", "Greens Hue", 0.), n("s2", "Greens Saturation", 0., -100., 100.), n("l2", "Greens Lightness", 0., -100., 100.), an("h3", "Cyans Hue", 0.), n("s3", "Cyans Saturation", 0., -100., 100.), n("l3", "Cyans Lightness", 0., -100., 100.), an("h4", "Blues Hue", 0.), n("s4", "Blues Saturation", 0., -100., 100.), n("l4", "Blues Lightness", 0., -100., 100.), an("h5", "Magentas Hue", 0.), n("s5", "Magentas Saturation", 0., -100., 100.), n("l5", "Magentas Lightness", 0., -100., 100.), ck("ps", "Photoshop Mixing", false), tx("ranges", "Channel Ranges", "", false),
    ]),
    g("fx.balance", "Color Balance", COL, &[
        n("sr", "Shadow Red", 0., -100., 100.), n("sg", "Shadow Green", 0., -100., 100.), n("sb", "Shadow Blue", 0., -100., 100.),
        n("mr", "Midtone Red", 0., -100., 100.), n("mg", "Midtone Green", 0., -100., 100.), n("mb", "Midtone Blue", 0., -100., 100.),
        n("hr", "Highlight Red", 0., -100., 100.), n("hg", "Highlight Green", 0., -100., 100.), n("hb", "Highlight Blue", 0., -100., 100.),
        ck("keep", "Preserve Luminosity", false),
    ]),
    g("fx.exposure", "Exposure", COL, &[n("exposure", "Exposure", 0., -20., 20.), n("offset", "Offset", 0., -1., 1.), n("gamma", "Gamma Correction", 1., 0.05, 10.)]),
    g("fx.vibrance", "Vibrance", COL, &[n("vibrance", "Vibrance", 30., -100., 100.), n("sat", "Saturation", 0., -100., 100.)]),
    g("fx.temperature", "White Balance", COL, &[n("temp", "Temperature", 0., -100., 100.), n("tint", "Tint", 0., -100., 100.)]),
    g("fx.tint", "Tint", COL, &[co("black", "Map Black To", 0., 0., 0.), co("white", "Map White To", 1., 1., 1.), pc("amount", "Amount to Tint", 100., 0., 100.)]),
    g("fx.tritone", "Tritone", COL, &[co("high", "Highlights", 1., 0.95, 0.8), co("mid", "Midtones", 0.8, 0.35, 0.3), co("low", "Shadows", 0.08, 0.05, 0.2), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.bw", "Black & White", COL, &[n("r", "Reds", 30., -1000., 1000.), n("g", "Greens", 59., -1000., 1000.), n("b", "Blues", 11., -1000., 1000.), n("yy", "Yellows (Offset)", 0., -1000., 1000.), n("cc", "Cyans (Offset)", 0., -1000., 1000.), n("mm", "Magentas (Offset)", 0., -1000., 1000.), ck("tint", "Tint", false), co("color", "Tint Color", 0.88, 0.83, 0.7), ck("ps", "Photoshop Mixing", false)]),
    g("fx.mixer", "Channel Mixer", COL, &[
        n("rr", "Red-Red", 100., -200., 200.), n("rg", "Red-Green", 0., -200., 200.), n("rb", "Red-Blue", 0., -200., 200.),
        n("gr", "Green-Red", 0., -200., 200.), n("gg", "Green-Green", 100., -200., 200.), n("gb", "Green-Blue", 0., -200., 200.),
        n("br", "Blue-Red", 0., -200., 200.), n("bg", "Blue-Green", 0., -200., 200.), n("bb", "Blue-Blue", 100., -200., 200.),
        n("rc", "Red-Const", 0., -200., 200.), n("gc", "Green-Const", 0., -200., 200.), n("bc", "Blue-Const", 0., -200., 200.), ck("mono", "Monochrome", false),
    ]),
    g("fx.gradmap", "Gradient Map", COL, &[gr("grad", "Gradient", "0:000000 1:ffffff"), ck("reverse", "Reverse", false), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.invert", "Invert", CHA, &[ch("channel", "Channel", 0, &["RGB", "Alpha"]), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.threshold", "Threshold", COL, &[n("level", "Level", 128., 0., 255.)]),
    g("fx.posterize", "Posterize", COL, &[n("levels", "Level", 7., 2., 255.)]),
    // --- Distort ---
    g("fx.transform", "Transform", DIS, &[
        pt("anchor", "Anchor Point", 0.5, 0.5),
        pt("position", "Position", 0.5, 0.5),
        PSpec { key: "scale", label: "Scale", kind: PKind::Scale, def: Def::P2(100., 100.) },
        n("skew", "Skew", 0., -85., 85.),
        an("rotation", "Rotation", 0.),
        pc("opacity", "Opacity", 100., 0., 100.),
        ck("uniform", "Uniform Scale", false), an("skew_axis", "Skew Axis", 0.), ck("comp_sh", "Use Composition's Shutter Angle", false), n("shutter", "Shutter Angle", 0., 0., 360.), ch("samp", "Sampling", 0, &["Bilinear", "Bicubic"]),
    ]),
    g("fx.corner", "Corner Pin", DIS, &[pt("tl", "Upper Left", 0., 0.), pt("tr", "Upper Right", 1., 0.), pt("bl", "Lower Left", 0., 1.), pt("br", "Lower Right", 1., 1.)]),
    g("fx.styles", "Layer Styles", STY, &[pc("fill", "Fill Opacity", 100., 0., 100.), an("angle", "Global Light Angle", 120.), n("alt", "Global Light Altitude", 30., 0., 90.)]),
    g("style.shadow", "Drop Shadow", "", &[co("color", "Color", 0., 0., 0.), pc("opacity", "Opacity", 75., 0., 100.), ck("global", "Use Global Light", true), an("angle", "Angle", 120.), n("dist", "Distance", 5., 0., 30000.), pc("spread", "Spread", 0., 0., 100.), n("size", "Size", 5., 0., 250.), pc("noise", "Noise", 0., 0., 100.), ck("knock", "Layer Knocks Out Drop Shadow", true)]),
    g("style.ishadow", "Inner Shadow", "", &[ch("blend", "Blend Mode", 3, BLENDS), co("color", "Color", 0., 0., 0.), pc("opacity", "Opacity", 75., 0., 100.), ck("global", "Use Global Light", true), an("angle", "Angle", 120.), n("dist", "Distance", 5., 0., 30000.), pc("choke", "Choke", 0., 0., 100.), n("size", "Size", 5., 0., 250.), pc("noise", "Noise", 0., 0., 100.)]),
    g("style.glow", "Outer Glow", "", &[pc("opacity", "Opacity", 75., 0., 100.), pc("noise", "Noise", 0., 0., 100.), co("color", "Color", 1., 1., 0.745), pc("spread", "Spread", 0., 0., 100.), n("size", "Size", 5., 0., 250.), pc("range", "Range", 50., 1., 100.), ch("tech", "Technique", 0, &["Softer", "Precise"])]),
    g("style.iglow", "Inner Glow", "", &[ch("blend", "Blend Mode", 9, BLENDS), pc("opacity", "Opacity", 75., 0., 100.), pc("noise", "Noise", 0., 0., 100.), co("color", "Color", 1., 1., 0.745), ch("source", "Source", 0, &["Edge", "Center"]), pc("choke", "Choke", 0., 0., 100.), n("size", "Size", 5., 0., 250.), pc("range", "Range", 50., 1., 100.)]),
    g("style.bevel", "Bevel and Emboss", "", &[ch("style", "Style", 1, &["Outer Bevel", "Inner Bevel", "Emboss", "Pillow Emboss"]), ch("tech", "Technique", 0, &["Smooth", "Chisel Hard", "Chisel Soft"]), pc("depth", "Depth", 100., 1., 1000.), ch("dir", "Direction", 0, &["Up", "Down"]), n("size", "Size", 5., 0., 250.), n("soften", "Soften", 0., 0., 16.), ck("global", "Use Global Light", true), an("angle", "Angle", 120.), n("alt", "Altitude", 30., 0., 90.),
        ch("hi_mode", "Highlight Mode", 9, BLENDS), co("hi_color", "Highlight Color", 1., 1., 1.), pc("hi_op", "Highlight Opacity", 75., 0., 100.), ch("lo_mode", "Shadow Mode", 3, BLENDS), co("lo_color", "Shadow Color", 0., 0., 0.), pc("lo_op", "Shadow Opacity", 75., 0., 100.)]),
    g("style.satin", "Satin", "", &[ch("blend", "Blend Mode", 3, BLENDS), co("color", "Color", 0., 0., 0.), pc("opacity", "Opacity", 50., 0., 100.), an("angle", "Angle", 19.), n("dist", "Distance", 11., 1., 250.), n("size", "Size", 14., 0., 250.), ck("invert", "Invert", true)]),
    g("style.color", "Color Overlay", "", &[ch("blend", "Blend Mode", 0, BLENDS), co("color", "Color", 1., 0., 0.), pc("opacity", "Opacity", 100., 0., 100.)]),
    g("style.gradient", "Gradient Overlay", "", &[ch("blend", "Blend Mode", 0, BLENDS), pc("opacity", "Opacity", 100., 0., 100.), gr("grad", "Colors", "0:000000 1:ffffff"), gr("alpha", "Opacity Stops (white = opaque)", "0:ffffff 1:ffffff"), an("angle", "Angle", 90.), ch("style", "Style", 0, &["Linear", "Radial", "Angle", "Reflected", "Diamond"]), ck("reverse", "Reverse", false), ck("align", "Align With Layer", true), pc("scale", "Scale", 100., 10., 150.), xy("offset", "Offset (%)", 0., 0.)]),
    g("style.stroke", "Stroke", "", &[ch("blend", "Blend Mode", 0, BLENDS), co("color", "Color", 1., 0., 0.), n("size", "Size", 3., 0., 250.), pc("opacity", "Opacity", 100., 0., 100.), ch("pos", "Position", 0, &["Outside", "Inside", "Center"])]),
    g("fx.puppet", "Puppet", DIS, &[n("density", "Mesh Density", 26., 6., 80.), n("expand", "Mesh Expansion", 6., 0., 200.)]),
    g("pin", "Pin", "", &[
        ch("type", "Pin Type", 0, &["Position", "Starch", "Bend", "Advanced"]),
        xy("rest", "Rest Position", 0., 0.),
        xy("position", "Position", 0., 0.),
        pc("depth", "In Front", 0., -100., 100.),
        n("radius", "Starch Extent", 80., 1., 4000.),
        an("rotation", "Rotation", 0.),
        pc("scale", "Scale", 100., 0., 1000.),
    ]),
    g("fx.wave", "Wave Warp", DIS, &[
        ch("type", "Wave Type", 0, &["Sine", "Square", "Triangle", "Sawtooth", "Noise", "Circle", "Semicircle", "Uncircle", "Smooth Noise"]),
        n("height", "Wave Height", 10., -1000., 1000.),
        n("width", "Wave Width", 120., 1., 5000.),
        an("dir", "Direction", 90.),
        n("speed", "Wave Speed", 1., -100., 100.),
        an("phase", "Phase", 0.),
        ch("pin", "Pinning", 0, &["None", "All Edges", "Center", "Left Edge", "Top Edge", "Right Edge", "Bottom Edge", "Horizontal Edges", "Vertical Edges"]),
    ]),
    g("fx.twirl", "Twirl", DIS, &[an("angle", "Angle", 60.), pc("radius", "Twirl Radius", 50., 0., 200.), pt("center", "Twirl Center", 0.5, 0.5)]),
    g("fx.bulge", "Bulge", DIS, &[n("rx", "Horizontal Radius", 200., 1., 8000.), n("ry", "Vertical Radius", 200., 1., 8000.), pt("center", "Bulge Center", 0.5, 0.5), n("height", "Bulge Height", 1., -4., 4.)]),
    g("fx.ripple", "Ripple", DIS, &[pc("radius", "Radius", 80., 0., 200.), pt("center", "Center", 0.5, 0.5), n("speed", "Wave Speed", 1., -30., 30.), n("width", "Wave Width", 40., 2., 1000.), n("height", "Wave Height", 12., 0., 1000.), ch("conv", "Type of Conversion", 0, &["Symmetric", "Asymmetric"]), an("phase", "Ripple Phase", 0.)]),
    g("fx.turbulent", "Turbulent Displace", DIS, &[n("amount", "Amount", 50., -1000., 1000.), n("size", "Size", 100., 2., 3000.), n("complexity", "Complexity", 2., 1., 8.), an("evolution", "Evolution", 0.), xy("offset", "Offset", 0., 0.), n("seed", "Random Seed", 0., 0., 1000.), ch("disp", "Displacement", 0, &["Turbulent", "Bulge", "Twist", "Turbulent Smoother", "Bulge Smoother", "Twist Smoother", "Vertical Displacement", "Horizontal Displacement", "Cross Displacement"]), ch("pin", "Pinning", 0, &["None", "Pin All", "Pin Horizontally", "Pin Vertically", "Pin Left", "Pin Right", "Pin Top", "Pin Bottom", "Pin Left Locked", "Pin Right Locked", "Pin Top Locked", "Pin Bottom Locked"]), ck("cycle", "Cycle Evolution", false), n("cycles", "Cycle (in Revolutions)", 1., 1., 88.), ck("resize", "Resize Layer", true)]),
    g("fx.displace", "Displacement Map", DIS, &[ly("map", "Displacement Map Layer"), ch("hch", "Use For Horizontal", 0, &["Red", "Green", "Blue", "Alpha", "Luminance"]), n("h", "Max Horizontal", 20., -4000., 4000.), ch("vch", "Use For Vertical", 1, &["Red", "Green", "Blue", "Alpha", "Luminance"]), n("v", "Max Vertical", 20., -4000., 4000.), ch("behave", "Displacement Map Behavior", 0, &["Center Map", "Stretch Map to Fit", "Tile Map"]), ck("wrap", "Wrap Pixels Around", false), ck("expand", "Expand Output", true)]),
    g("fx.mirror", "Mirror", DIS, &[pt("center", "Reflection Center", 0.5, 0.5), an("angle", "Reflection Angle", 0.)]),
    g("fx.polar", "Polar Coordinates", DIS, &[pc("amount", "Interpolation", 100., 0., 100.), ch("type", "Type of Conversion", 0, &["Rect to Polar", "Polar to Rect"])]),
    g("fx.offset", "Offset", DIS, &[pt("shift", "Shift Center To", 0.5, 0.5)]),
    g("fx.tile", "Motion Tile", DIS, &[pc("tw", "Tile Width", 100., 1., 1000.), pc("th", "Tile Height", 100., 1., 1000.), pc("ow", "Output Width", 200., 1., 2000.), pc("oh", "Output Height", 200., 1., 2000.), ck("mirror", "Mirror Edges", true), pt("center", "Tile Center", 0.5, 0.5), an("phase", "Phase", 0.), ck("hshift", "Horizontal Phase Shift", false)]),
    g("fx.optics", "Optics Compensation", DIS, &[n("amount", "Distortion", 30., -100., 100.), pt("center", "View Center", 0.5, 0.5), ck("reverse", "Reverse Lens Distortion", false), ch("fov", "FOV Orientation", 0, &["Diagonal", "Horizontal", "Vertical"]), ck("optimal", "Optimal Pixels (Invalidates Reversal)", false), ch("resize", "Resize", 0, &["Off", "Max 2X", "Max 4X", "Unlimited"])]),
    g("fx.kaleido", "Kaleidoscope", DIS, &[n("seg", "Segments", 6., 2., 48.), pt("center", "Center", 0.5, 0.5), an("rotation", "Rotation", 0.), ch("mode", "Mirroring", 0, &["Segments", "Unfold", "Wheel", "Fish Head", "Can Meas", "Flip Flop", "Flower", "Dia Cross", "Flipper", "Starlish"]), pc("size", "Size", 100., 1., 400.), ck("float", "Floating Center", false)]),
    g("fx.shake", "Camera Shake", DIS, &[n("amp", "Amplitude", 20., 0., 1000.), n("freq", "Frequency", 6., 0., 60.), n("rot", "Rotation Amount", 1., 0., 90.), n("seed", "Random Seed", 0., 0., 1000.)]),
    // --- Generate ---
    g("fx.fill", "Fill", GEN, &[co("color", "Color", 1., 0.3, 0.2), pc("opacity", "Opacity", 100., 0., 100.), ch("mask", "Fill Mask", 0, MASKS), ck("all", "All Masks", false), ck("invert", "Invert", false), n("hf", "Horizontal Feather", 0., 0., 2000.), n("vf", "Vertical Feather", 0., 0., 2000.)]),
    g("fx.ramp", "Gradient Ramp", GEN, &[pt("start", "Start of Ramp", 0.5, 0.), co("c1", "Start Color", 0.05, 0.06, 0.12), pt("end", "End of Ramp", 0.5, 1.), co("c2", "End Color", 0.95, 0.45, 0.3), ch("shape", "Ramp Shape", 0, &["Linear", "Radial"]), n("scatter", "Ramp Scatter", 0., 0., 512.), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.four", "4-Color Gradient", GEN, &[pt("p1", "Point 1", 0.1, 0.1), co("c1", "Color 1", 1., 0.8, 0.3), pt("p2", "Point 2", 0.9, 0.1), co("c2", "Color 2", 0.95, 0.3, 0.35), pt("p3", "Point 3", 0.1, 0.9), co("c3", "Color 3", 0.1, 0.65, 0.6), pt("p4", "Point 4", 0.9, 0.9), co("c4", "Color 4", 0.15, 0.15, 0.4), n("smooth", "Blend", 100., 1., 500.), pc("opacity", "Opacity", 100., 0., 100.)]),
    g("fx.checker", "Checkerboard", GEN, &[pt("anchor", "Anchor", 0., 0.), sz("size", "Size", 64., 64.), co("color", "Color", 1., 1., 1.), pc("opacity", "Opacity", 100., 0., 100.), ck("over", "Composite Over Original", true)]),
    g("fx.grid", "Grid", GEN, &[pt("anchor", "Anchor", 0.5, 0.5), sz("size", "Cell Size", 80., 80.), n("border", "Border", 2., 0., 500.), co("color", "Color", 1., 1., 1.), pc("opacity", "Opacity", 100., 0., 100.), ck("over", "Composite Over Original", true)]),
    g("fx.circle", "Circle", GEN, &[pt("center", "Center", 0.5, 0.5), n("radius", "Radius", 100., 0., 8000.), n("thickness", "Thickness (0 = filled)", 0., 0., 4000.), n("feather", "Feather", 0., 0., 2000.), co("color", "Color", 1., 1., 1.), pc("opacity", "Opacity", 100., 0., 100.), ck("over", "Composite Over Original", true)]),
    g("fx.beam", "Beam", GEN, &[pt("start", "Starting Point", 0.1, 0.5), pt("end", "Ending Point", 0.9, 0.5), pc("length", "Length", 100., 0., 100.), pc("time", "Time", 50., 0., 100.), n("w1", "Starting Thickness", 10., 0., 500.), n("w2", "Ending Thickness", 10., 0., 500.), pc("soft", "Softness", 70., 0., 100.), co("inner", "Inside Color", 1., 1., 1.), co("outer", "Outside Color", 1., 0.35, 0.15), ck("over", "Composite Over Original", true)]),
    g("fx.flare", "Lens Flare", GEN, &[pt("center", "Flare Center", 0.3, 0.3), pc("bright", "Flare Brightness", 100., 0., 300.), co("color", "Color", 1., 0.85, 0.65), pc("ghosts", "Ghosts", 60., 0., 200.), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.cells", "Cell Pattern", GEN, &[ch("type", "Pattern", 0, &["Bubbles", "Crystals", "Plates", "Static Plates", "Crystallize", "Pillow", "Tiles", "Mixed Crystals", "Static Tiles", "Tubular"]), n("size", "Size", 60., 4., 2000.), pc("disorder", "Disorder", 100., 0., 100.), n("contrast", "Contrast", 100., 0., 400.), an("evolution", "Evolution", 0.), n("seed", "Random Seed", 0., 0., 1000.), ck("invert", "Invert", false), ch("overflow", "Overflow", 0, &["Clip", "Soft Clamp", "Wrap Back"]), xy("offset", "Offset", 0., 0.), n("tx", "Tiling: Horizontal Cells", 0., 0., 500.), n("ty", "Tiling: Vertical Cells", 0., 0., 500.)]),
    g("fx.spectrum", "Audio Spectrum", GEN, &[ly("layer", "Audio Layer"), pt("start", "Start Point", 0.1, 0.6), pt("end", "End Point", 0.9, 0.6), n("f0", "Start Frequency", 40., 1., 20000.), n("f1", "End Frequency", 8000., 1., 22000.), n("bands", "Frequency Bands", 48., 1., 512.), n("height", "Maximum Height", 300., 0., 8000.), n("width", "Thickness", 8., 0.5, 200.), co("c1", "Inside Color", 1., 0.8, 0.35), co("c2", "Outside Color", 0.95, 0.35, 0.3), ch("mode", "Display", 0, &["Bars", "Line", "Dots"]), ck("over", "Composite Over Original", true), n("path", "Path (Mask Number, 0 = Line)", 0., 0., 64.), ck("polar", "Use Polar Path", false), n("ms", "Audio Duration (ms)", 93., 1., 5000.), n("aoff", "Audio Offset (ms)", 0., -30000., 30000.), pc("soft", "Softness", 0., 0., 100.), an("hue", "Hue Interpolation", 0.), ck("huedyn", "Dynamic Hue Phase", false), ck("sym", "Color Symmetry", false), ch("side", "Side Options", 0, &["Side A", "Side B", "Side A & B"]), ck("avg", "Duration Averaging", false)]),
    g("fx.waveform", "Audio Waveform", GEN, &[ly("layer", "Audio Layer"), pt("start", "Start Point", 0.05, 0.5), pt("end", "End Point", 0.95, 0.5), n("samples", "Displayed Samples", 256., 8., 2048.), n("height", "Maximum Height", 200., 0., 8000.), n("width", "Thickness", 4., 0.5, 200.), n("ms", "Duration (ms)", 60., 1., 5000.), co("color", "Color", 1., 0.8, 0.35), ck("over", "Composite Over Original", true)]),
    // --- Keying ---
    g("fx.chroma", "Chroma Key", KEY, &[co("color", "Screen Color", 0.1, 0.8, 0.2), pc("tol", "Tolerance", 18., 0., 100.), pc("soft", "Softness", 12., 0., 100.), pc("spill", "Spill Suppression", 60., 0., 100.), ch("view", "View", 0, &["Final Result", "Matte"])]),
    g("fx.screen", "Green Screen Pro", KEY, &[
        ch("view", "View", 0, &["Final Result", "Screen Matte", "Status", "Clean Plate"]),
        ch("color", "Screen Colour", 2, &["Green", "Blue", "Auto"]),
        pc("gain", "Screen Gain", 100., 10., 300.),
        pc("balance", "Screen Balance", 50., 0., 100.),
        pc("detail", "Hair Detail", 85., 0., 100.),
        pc("clean", "Noise Cleanup", 100., 0., 300.),
        pc("core", "Fill Interior", 100., 0., 100.),
        pc("black", "Clip Black", 0., 0., 100.),
        pc("white", "Clip White", 100., 0., 100.),
        n("shrink", "Screen Shrink/Grow", 0., -20., 20.),
        n("soften", "Screen Softness", 0., 0., 50.),
        pc("spill", "Despill", 100., 0., 100.),
        pc("bias", "Despill Bias", 50., 0., 100.),
        pc("fg_sat", "Foreground Saturation", 100., 0., 300.), n("fg_con", "Foreground Contrast", 0., -100., 100.), n("fg_bri", "Foreground Brightness", 0., -100., 100.),
        pc("ed_sat", "Edge Saturation", 100., 0., 300.), n("ed_bri", "Edge Brightness", 0., -100., 100.), n("ed_w", "Edge Grow", 0., 0., 50.),
        pc("rollback", "Screen Matte Clip Rollback", 0., 0., 100.),
        ch("replace", "Screen Matte Replace Method", 0, &["None", "Source", "Hard Colour", "Soft Colour"]), co("rcolor", "Replace Colour", 0.5, 0.5, 0.5),
        n("inside", "Inside Mask (Mask Number)", 0., 0., 64.), n("outside", "Outside Mask (Mask Number)", 0., 0., 64.), n("garbage", "Mask Softness", 0., 0., 200.),
    ]),
    g("fx.roto", "Roto Brush & Refine Edge", MAT, &[
        dt("data", "Roto Brush"),
        ch("view", "View", 0, &["Final Result", "Matte", "Highlight"]),
        n("refine", "Refine Edge", 5., 0., 40.),
        n("feather", "Feather", 0., 0., 200.),
        n("shift", "Shift Edge", 0., -50., 50.),
        pc("contrast", "Edge Contrast", 25., 0., 100.),
        pc("smooth", "Reduce Chatter", 40., 0., 100.),
        pc("clean", "Edge Color Cleanup", 60., 0., 100.),
        ck("invert", "Invert Selection", false),
    ]),
    g("fx.aimatte", "Remove Background", MAT, &[
        ch("model", "AI Model", 0, &["Fast", "Detailed", "Detailed (Faster)"]),
        ch("view", "View", 0, &["Final Result", "Matte", "Highlight"]),
        n("refine", "Refine Edge", 6., 0., 40.),
        n("feather", "Feather", 0., 0., 200.),
        n("shift", "Shift Edge", 0., -50., 50.),
        pc("contrast", "Edge Contrast", 20., 0., 100.),
        pc("smooth", "Reduce Chatter", 40., 0., 100.),
        pc("clean", "Edge Color Cleanup", 60., 0., 100.),
        ck("invert", "Keep Background Instead", false),
    ]),
    g("fx.cafill", "Content-Aware Fill", MAT, &[
        ch("method", "Fill Method", 0, &["Other Frames, Then Texture", "Texture Only"]),
        n("range", "Search Range (frames)", 48., 0., 200.),
        n("grow", "Expand Hole", 4., 0., 100.),
        n("feather", "Edge Feather", 2., 0., 50.),
        ck("light", "Match Lighting", true),
        ch("view", "Output", 0, &["Filled Image", "Fill Only"]),
        n("seed", "Random Seed", 0., 0., 1000.),
    ]),
    g("fx.luma", "Luma Key", KEY, &[ch("type", "Key Type", 0, &["Key Out Darker", "Key Out Brighter"]), n("threshold", "Threshold", 40., 0., 255.), n("soft", "Edge Softness", 20., 0., 255.)]),
    g("fx.spill", "Advanced Spill Suppressor", KEY, &[ch("color", "Screen", 0, &["Green", "Blue"]), pc("amount", "Suppression", 100., 0., 200.)]),
    g("fx.choker", "Simple Choker", MAT, &[n("amount", "Choke Matte", 1., -100., 100.)]),
    g("fx.setmatte", "Set Matte", CHA, &[ly("layer", "Take Matte From Layer"), ch("ch", "Use For Matte", 0, &["Alpha", "Luminance"]), ck("invert", "Invert Matte", false)]),
    // --- Lanjutan ---
    g("fx.grade", "Color Grade", COL, &[
        n("temp", "Temperature", 0., -100., 100.), n("tint", "Tint", 0., -100., 100.),
        n("exposure", "Exposure", 0., -5., 5.), n("contrast", "Contrast", 0., -100., 100.),
        n("highlights", "Highlights", 0., -100., 100.), n("shadows", "Shadows", 0., -100., 100.),
        n("whites", "Whites", 0., -100., 100.), n("blacks", "Blacks", 0., -100., 100.),
        pc("sat", "Saturation", 0., -100., 100.), pc("vibrance", "Vibrance", 0., -100., 100.),
        pc("faded", "Faded Film", 0., 0., 100.), pc("sharpen", "Sharpen", 0., 0., 100.), pc("vignette", "Vignette", 0., -100., 100.),
        wh("w_shadow", "Shadow Wheel"), wh("w_mid", "Midtone Wheel"), wh("w_high", "Highlight Wheel"),
        cv("rgb", "RGB Curve"), cv("r", "Red Curve"), cv("g", "Green Curve"), cv("b", "Blue Curve"),
        an("key", "HSL Key Hue", 0.), n("range", "HSL Range (degrees)", 40., 1., 180.), an("k_hue", "HSL Hue Shift", 0.), pc("k_sat", "HSL Saturation", 0., -100., 200.), pc("k_light", "HSL Lightness", 0., -100., 100.),
        PSpec { key: "file", label: "Creative Look (LUT)", kind: PKind::File(&["cube"]), def: Def::T("") }, pc("lut", "Look Intensity", 100., 0., 100.),
        PSpec { key: "input", label: "Input LUT", kind: PKind::File(&["cube"]), def: Def::T("") },
        fl("hh", "Hue vs Hue"), fl("hs", "Hue vs Saturation"), fl("hl", "Hue vs Luma"), fl("ls", "Luma vs Saturation"), fl("ss", "Saturation vs Saturation"),
        ck("k_mask", "HSL Show Mask", false), pc("k_s0", "HSL Key Saturation Low", 0., 0., 100.), pc("k_s1", "HSL Key Saturation High", 100., 0., 100.), pc("k_l0", "HSL Key Lightness Low", 0., 0., 100.), pc("k_l1", "HSL Key Lightness High", 100., 0., 100.), n("k_blur", "HSL Blur", 0., 0., 100.), n("k_temp", "HSL Temperature", 0., -100., 100.), n("k_con", "HSL Contrast", 0., -100., 100.),
        pc("v_mid", "Vignette Midpoint", 50., 0., 100.), pc("v_round", "Vignette Roundness", 0., -100., 100.), pc("v_feather", "Vignette Feather", 50., 0., 100.),
    ]),
    g("fx.colorama", "Colorama", COL, &[
        ch("phase", "Get Phase From", 0, &["Intensity", "Hue", "Saturation", "Red", "Green", "Blue", "Alpha"]),
        an("shift", "Phase Shift", 0.), n("cycles", "Cycle Repetitions", 1., 0.1, 40.),
        ch("palette", "Output Cycle", 1, &["Hue Cycle", "Fire", "Ocean", "Sunset", "Golden", "Custom"]),
        co("c1", "Custom Color 1", 0.05, 0.05, 0.12), co("c2", "Custom Color 2", 0.2, 0.45, 0.85), co("c3", "Custom Color 3", 0.95, 0.5, 0.35), co("c4", "Custom Color 4", 1., 0.95, 0.8),
        ck("hard", "Hard Steps", false), pc("blend", "Blend With Original", 0., 0., 100.),
        gr("grad", "Custom Gradient", "0:ff0000 0.167:ffff00 0.333:00ff00 0.5:00ffff 0.667:0000ff 0.833:ff00ff 1:ff0000"), ck("usegrad", "Use Custom Gradient", false),
        ly("add", "Add Phase Layer"), ch("add_from", "Add Phase From", 0, &["Intensity", "Hue", "Saturation", "Red", "Green", "Blue", "Alpha"]), ch("add_mode", "Add Mode", 0, &["Wrap", "Clamp", "Average", "Screen"]),
        ch("modify", "Modify", 0, &["All", "Hue", "Lightness", "Saturation", "Saturation and Lightness", "Red", "Green", "Blue", "Alpha"]),
        ch("match", "Matching Mode", 0, &["Off", "RGB", "Hue", "Chroma"]), co("mcolor", "Matching Color", 1., 0., 0.), pc("tol", "Matching Tolerance", 15., 0., 100.), pc("msoft", "Matching Softness", 0., 0., 100.),
        ly("mask", "Mask Layer"), ch("mask_from", "Masking Mode", 0, &["Alpha", "Luminance", "Inverted Alpha", "Inverted Luminance"]),
    ]),
    g("fx.mesh", "Mesh Warp", DIS, &[
        pt("p11", "Point 1-1", 0., 0.), pt("p12", "Point 1-2", 1. / 3., 0.), pt("p13", "Point 1-3", 2. / 3., 0.), pt("p14", "Point 1-4", 1., 0.),
        pt("p21", "Point 2-1", 0., 1. / 3.), pt("p22", "Point 2-2", 1. / 3., 1. / 3.), pt("p23", "Point 2-3", 2. / 3., 1. / 3.), pt("p24", "Point 2-4", 1., 1. / 3.),
        pt("p31", "Point 3-1", 0., 2. / 3.), pt("p32", "Point 3-2", 1. / 3., 2. / 3.), pt("p33", "Point 3-3", 2. / 3., 2. / 3.), pt("p34", "Point 3-4", 1., 2. / 3.),
        pt("p41", "Point 4-1", 0., 1.), pt("p42", "Point 4-2", 1. / 3., 1.), pt("p43", "Point 4-3", 2. / 3., 1.), pt("p44", "Point 4-4", 1., 1.),
        pc("tension", "Tension", 0., 0., 100.),
    ]),
    g("fx.stroke", "Stroke", GEN, &[
        ck("all", "All Masks", false), ck("seq", "Stroke Sequentially", true),
        co("color", "Color", 1., 1., 1.), n("size", "Brush Size", 8., 0., 1000.), pc("hard", "Brush Hardness", 90., 0., 100.), pc("opacity", "Opacity", 100., 0., 100.),
        pc("start", "Start", 0., 0., 100.), pc("end", "End", 100., 0., 100.), pc("spacing", "Spacing", 15., 0., 1000.),
        ch("style", "Paint Style", 0, &["On Original Image", "On Transparent", "Reveal Original Image"]),
    ]),
    g("fx.lightning", "Advanced Lightning", GEN, &[
        ch("type", "Lightning Type", 0, &["Direction", "Omni", "Single Bolt"]),
        pt("origin", "Origin", 0.5, 0.08), pt("target", "Direction", 0.5, 0.92), n("state", "Conductivity State", 0., -BIG, BIG),
        n("core", "Core Radius", 3., 0.1, 100.), pc("opacity", "Core Opacity", 100., 0., 100.), co("color", "Core Color", 1., 1., 1.),
        n("glow", "Glow Radius", 40., 0., 500.), pc("glow_op", "Glow Opacity", 60., 0., 100.), co("glow_color", "Glow Color", 0.45, 0.6, 1.),
        n("turb", "Turbulence", 1., 0., 8.), pc("fork", "Forking", 40., 0., 100.), n("seed", "Random Seed", 0., 0., 1000.), ck("over", "Composite Over Original", true),
    ]),
    g("fx.shatter", "Shatter", SIM, &[
        ch("pattern", "Pattern", 0, &["Glass", "Bricks", "Squares", "Triangles", "Hexagons"]),
        n("reps", "Repetitions", 14., 1., 120.), n("start", "Start Time (sec)", 0., 0., 3600.),
        pt("point", "Force Position", 0.5, 0.5), n("radius", "Force Radius", 2000., 1., 20000.), n("force", "Force Strength", 3., -50., 100.),
        n("wave", "Shock Speed", 1600., 1., 100000.), pc("depth", "Toward Camera", 60., -200., 300.),
        pc("tumble", "Tumble", 50., 0., 500.), pc("random", "Randomness", 50., 0., 100.), n("viscosity", "Viscosity", 0.4, 0., 20.), n("gravity", "Gravity", 6., -50., 50.),
        n("extrude", "Extrusion Depth", 8., 0., 300.), pc("light", "Shading", 70., 0., 100.), n("seed", "Random Seed", 0., 0., 1000.),
        ch("view", "View", 0, &["Rendered", "Wireframe", "Wireframe + Forces"]), ch("render", "Render", 0, &["All", "Layer", "Pieces"]), an("pdir", "Pattern Direction", 0.),
        ly("grad", "Gradient Layer"), pc("thr", "Shatter Threshold", 0., 0., 100.), ck("ginv", "Invert Gradient", false),
        pt("point2", "Force 2 Position", 0.8, 0.5), n("radius2", "Force 2 Radius", 0., 0., 20000.), n("force2", "Force 2 Strength", 3., -50., 100.), an("gdir", "Gravity Direction", 180.), n("massvar", "Mass Variance", 30., 0., 100.),
        ch("side_mode", "Side Texture", 0, &["From Layer", "Color"]), co("side_color", "Side Color", 0.35, 0.3, 0.28), ly("back", "Back Layer"), pc("op", "Pieces Opacity", 100., 0., 100.),
        an("cam_x", "Camera X Rotation", 0.), an("cam_y", "Camera Y Rotation", 0.), an("cam_z", "Camera Z Rotation", 0.), n("focal", "Focal Length", 1.4, 0.2, 10.), pc("dolly", "Camera Distance", 100., 10., 1000.),
    ]),
    g("fx.roughen", "Roughen Edges", STY, &[
        ch("type", "Edge Type", 0, &["Roughen", "Rusty", "Cut"]), co("color", "Edge Color", 0.35, 0.16, 0.06),
        n("border", "Border", 12., 0., 500.), n("sharp", "Edge Sharpness", 1., 0.05, 10.), n("scale", "Scale", 24., 1., 2000.), n("complexity", "Complexity", 3., 1., 10.),
        an("evolution", "Evolution", 0.), xy("offset", "Offset", 0., 0.), n("seed", "Random Seed", 0., 0., 1000.),
        n("influence", "Fractal Influence", 1., 0., 2.), n("stretch", "Stretch Width or Height", 0., -5., 5.), ck("cycle", "Cycle Evolution", false), n("cycles", "Cycle (in Revolutions)", 1., 1., 100.),
    ]),
    g("fx.cards", "Card Wipe", TRA, &[
        pc("done", "Transition Completion", 50., 0., 100.), pc("width", "Transition Width", 50., 2., 100.), ly("back", "Back Layer"),
        n("rows", "Rows", 6., 1., 200.), n("cols", "Columns", 9., 1., 200.), pc("scale", "Card Scale", 90., 10., 200.),
        ch("axis", "Flip Axis", 0, &["X", "Y", "Random"]), ch("dir", "Flip Direction", 0, &["Positive", "Negative", "Random"]),
        ch("order", "Flip Order", 0, &["Left to Right", "Right to Left", "Top to Bottom", "Bottom to Top", "Diagonal", "From Center", "Random"]),
        pc("random", "Timing Randomness", 10., 0., 100.), pc("lift", "Lift", 6., -100., 100.), pc("light", "Shading", 60., 0., 100.), n("seed", "Random Seed", 0., 0., 1000.),
    ]),
    g("fx.degrain", "Remove Grain", NOI, &[
        pc("amount", "Noise Reduction", 80., 0., 200.), pc("chroma", "Color Noise Reduction", 100., 0., 200.),
        pc("temporal", "Temporal Filtering", 50., 0., 100.), pc("detail", "Keep Detail", 10., 0., 100.),
    ]),
    // --- Efek kreatif ---
    g("fx.deepglow", "Deep Glow", STY, &[n("radius", "Radius", 120., 0., 2000.), n("intensity", "Exposure", 0.8, 0., 20.), pc("threshold", "Threshold", 55., 0., 100.), n("falloff", "Falloff", 1., 0.05, 4.), pc("chroma", "Color Spread", 20., 0., 100.), ck("tint", "Use Glow Color", false), co("color", "Glow Color", 1., 0.55, 0.3)]),
    g("fx.energy", "Energy Outline", STY, &[ch("source", "Core From", 0, &["Layer Edge", "Masks"]), n("core", "Core Size", 4., 0.1, 200.), co("core_color", "Core Color", 1., 1., 1.), co("color", "Glow Color", 0.25, 0.55, 1.), n("glow", "Glow Spread", 60., 0., 1000.), n("intensity", "Glow Intensity", 1.2, 0., 20.), pc("start", "Start", 0., 0., 100.), pc("end", "End", 100., 0., 100.), an("offset", "Offset", 0.), n("distort", "Distortion", 4., 0., 300.), n("dsize", "Distortion Size", 40., 1., 1000.), pc("flicker", "Flicker", 20., 0., 100.), n("speed", "Speed", 1., 0., 20.), n("seed", "Random Seed", 0., 0., 1000.), ck("only", "Glow Only", false)]),
    g("fx.pixelsort", "Pixel Sorter", STY, &[pc("low", "Threshold Low", 25., 0., 100.), pc("high", "Threshold High", 80., 0., 100.), ch("dir", "Direction", 0, &["Horizontal", "Vertical"]), ch("by", "Sort By", 0, &["Luminance", "Hue", "Saturation"]), ck("reverse", "Reverse", false), n("length", "Maximum Length", 400., 1., 8000.), pc("random", "Length Randomness", 40., 0., 100.), n("speed", "Changes per Second", 0., 0., 60.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.dither", "Dither", STY, &[ch("type", "Pattern", 2, &["Bayer 2x2", "Bayer 4x4", "Bayer 8x8", "Noise", "Floyd-Steinberg", "Atkinson"]), n("size", "Pixel Size", 4., 1., 200.), ch("palette", "Palette", 1, &["Original Colors", "Two Colors", "Handheld Green", "Four-Color PC", "Home Computer 16", "Arcade 16", "Sunset 6"]), n("levels", "Levels per Channel", 3., 2., 32.), co("dark", "Dark Color", 0.08, 0.07, 0.14), co("light", "Light Color", 0.96, 0.9, 0.78), pc("amount", "Dither Amount", 100., 0., 100.), n("speed", "Noise Changes per Second", 0., 0., 60.)]),
    g("fx.lowpoly", "Low Poly", STY, &[n("size", "Triangle Size", 40., 4., 1000.), pc("edge", "Follow Edges", 90., 0., 100.), n("line", "Line Width", 0., 0., 50.), co("line_color", "Line Color", 0., 0., 0.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.quadmosaic", "Recursive Mosaic", STY, &[n("max", "Largest Block", 160., 4., 2000.), n("min", "Smallest Block", 8., 2., 500.), pc("detail", "Detail", 60., 0., 100.), n("gap", "Gap", 1., 0., 50.), co("gap_color", "Gap Color", 0.05, 0.05, 0.07), ck("round", "Round Blocks", false)]),
    g("fx.contour", "Contour Lines", STY, &[n("count", "Levels", 10., 1., 100.), n("width", "Line Width", 1.5, 0.2, 50.), n("smooth", "Smoothing", 4., 0., 100.), an("phase", "Phase", 0.), ch("mode", "Style", 0, &["Lines on Color", "Lines over Original", "Original Color Lines"]), co("color", "Line Color", 0.4, 0.95, 0.8), co("back", "Background Color", 0.04, 0.05, 0.09)]),
    g("fx.blockglitch", "Block Glitch", STY, &[pc("amount", "Amount", 50., 0., 100.), n("w", "Block Width", 120., 4., 2000.), n("h", "Block Height", 28., 2., 2000.), n("offset", "Displacement", 90., 0., 2000.), pc("smear", "Smear", 35., 0., 100.), n("split", "RGB Split", 14., 0., 300.), n("speed", "Changes per Second", 12., 0., 60.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.twitch", "Twitch", STY, &[
        pc("amount", "Amount", 100., 0., 200.), n("speed", "Twitches per Second", 6., 0.1, 60.), pc("chance", "Probability", 70., 0., 100.), ch("trigger", "Trigger", 0, &["Speed", "Composition Markers", "Manual"]), pc("pulse", "Twitch Now", 0., 0., 400.),
        n("attack", "Ease In", 0., 0., 1.), n("decay", "Ease Out", 0.8, 0.05, 1.), ch("border", "Border", 0, &["Transparent", "Repeat Edges", "Mirror Edges", "Wrap Around"]), n("seed", "Random Seed", 0., 0., 1000.),
        ck("on_blur", "Blur", true), ck("on_color", "Color", true), ck("on_light", "Light", true), ck("on_scale", "Scale", true), ck("on_slide", "Slide", true), ck("on_time", "Time", true),
        pc("speed_blur", "Blur Speed", 100., 1., 1000.), n("blur", "Blur Amount", 12., 0., 300.), ch("blur_dir", "Blur Direction", 0, &["Horizontal", "Vertical", "Both"]), ch("blur_mode", "Transfer Mode", 0, &["Normal", "Add", "Screen", "Lighten"]), pc("blur_op", "Blur Opacity", 100., 0., 100.), n("seed_blur", "Blur Seed", 0., 0., 1000.),
        pc("speed_color", "Color Speed", 100., 1., 1000.), pc("tint", "Color Amount", 0., 0., 100.), ch("color_mode", "Colorize", 0, &["Random Colors", "Use Color"]), co("tint_color", "Color", 1., 0.2, 0.3), n("seed_color", "Color Seed", 0., 0., 1000.),
        pc("speed_light", "Light Speed", 100., 1., 1000.), pc("light", "Light Amount", 60., 0., 200.), ch("light_dir", "Light Behavior", 0, &["Brighter and Darker", "Brighter Only", "Darker Only"]), n("seed_light", "Light Seed", 0., 0., 1000.),
        pc("speed_scale", "Scale Speed", 100., 1., 1000.), pc("zoom", "Scale Amount", 20., 0., 400.), an("rotate", "Rotation Amount", 4.), pc("anchor", "Random Anchor", 0., 0., 100.), ch("zoom_dir", "Scale Behavior", 0, &["Scale Up", "Scale Down", "Both"]), pc("mb_scale", "Scale Motion Blur", 0., 0., 400.), n("seed_scale", "Scale Seed", 0., 0., 1000.),
        pc("speed_slide", "Slide Speed", 100., 1., 1000.), n("slide", "Slide Amount", 60., 0., 2000.), ch("axis", "Slide Axis", 0, &["Both", "Horizontal", "Vertical"]), pc("tend_x", "Tendency X", 0., -100., 100.), pc("tend_y", "Tendency Y", 0., -100., 100.), pc("mb_slide", "Slide Motion Blur", 0., 0., 400.), n("split", "RGB Split", 14., 0., 300.), n("seed_slide", "Slide Seed", 0., 0., 1000.),
        pc("speed_time", "Time Speed", 100., 1., 1000.), n("slip", "Time Offset (sec)", 0., 0., 10.), ch("time_dir", "Time Direction", 0, &["Both", "Forward", "Backward"]), n("seed_time", "Time Seed", 0., 0., 1000.),
    ]),
    g("fx.film", "Film Look", COL, &[ch("look", "Look", 1, &["Warm Print", "Teal & Orange", "Faded Memory", "Bleach Bypass", "Cool Night", "Neon Street", "Silver Mono", "Blockbuster", "Thriller", "Desert", "Arctic", "Romance", "Horror", "Sixties", "Eighties", "Battlefield", "Sunrise", "Green Terminal", "Autumn", "Deep Ocean", "Cross Process", "Clean Commercial", "Sepia Print", "Hard Mono"]), pc("strength", "Strength", 80., 0., 100.), n("exposure", "Exposure (stops)", 0., -5., 5.), pc("contrast", "Contrast", 0., -100., 200.), pc("saturation", "Saturation", 0., -100., 200.), pc("diffusion", "Diffusion", 0., 0., 100.), pc("streak", "Anamorphic Streak", 0., 0., 100.), pc("leak", "Light Leak", 0., 0., 100.), pc("edge", "Edge Softness", 0., 0., 100.), pc("chroma", "Chromatic Aberration", 0., 0., 100.), pc("halation", "Halation", 30., 0., 100.), pc("grain", "Grain", 25., 0., 100.), n("grain_size", "Grain Size", 1.6, 0.5, 20.), pc("vignette", "Vignette", 25., 0., 100.)]),
    g("fx.clarity", "Clarity & Dehaze", COL, &[pc("clarity", "Clarity", 40., -100., 200.), pc("texture", "Texture", 20., -100., 200.), pc("dehaze", "Dehaze", 0., -100., 100.), n("radius", "Radius", 30., 1., 500.)]),
    g("fx.lumacolor", "Luminance Color", COL, &[co("color", "Color", 1., 0.35, 0.1), pc("vibrance", "Vibrance", 60., 0., 100.), n("gamma", "Gamma", 1., 0.1, 5.), pc("amount", "Amount", 100., 0., 100.)]),
    g("fx.match", "Color Match", COL, &[ly("layer", "Reference Layer"), pc("amount", "Amount", 100., 0., 100.), pc("luma", "Match Brightness", 70., 0., 100.)]),
    g("fx.deflicker", "Flicker Removal", COL, &[n("frames", "Frames to Analyze", 6., 1., 15.), pc("amount", "Amount", 100., 0., 100.)]),
    g("fx.colorrange", "Color Range", KEY, &[co("color", "Target Color", 0.8, 0.2, 0.2), pc("tolerance", "Tolerance", 14., 0., 100.), pc("soft", "Softness", 10., 0., 100.), pc("ignore", "Ignore Brightness", 70., 0., 100.), ch("view", "Result", 0, &["Keep Color", "Remove Color", "Replace Color", "Color Pop", "Matte"]), co("replace", "New Color", 0.2, 0.4, 0.9), ck("invert", "Invert", false)]),
    g("fx.lens", "Depth of Field", BLUR, &[ly("depth", "Depth Map Layer"), pc("focus", "Focus Depth", 100., 0., 100.), pc("range", "Focus Range", 15., 0., 100.), ck("invert", "Invert Depth", false), n("radius", "Maximum Radius", 16., 0., 200.), n("blades", "Iris Blades (0 = round)", 0., 0., 12.), an("rotate", "Iris Rotation", 0.), pc("ring", "Bubble Edge", 30., 0., 100.), n("bright", "Highlight Gain", 3., 0., 40.), pc("threshold", "Highlight Threshold", 75., 0., 100.)]),
    g("fx.vmblur", "Vector Motion Blur", BLUR, &[n("shutter", "Shutter Angle", 180., 0., 1440.), n("samples", "Samples", 16., 3., 64.), n("limit", "Maximum Length", 200., 1., 2000.)]),
    g("fx.splitblur", "Split Blur", BLUR, &[n("count", "Strips", 14., 1., 500.), n("amount", "Blur Length", 90., 0., 2000.), an("angle", "Direction", 0.), pc("random", "Randomness", 70., 0., 100.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.heat", "Heat Haze", DIS, &[n("amount", "Amount", 10., 0., 500.), n("size", "Size", 60., 2., 2000.), n("speed", "Rise Speed", 0.8, 0., 20.), n("blur", "Blur", 2., 0., 100.), ly("map", "Heat Area Layer"), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.pixstretch", "Pixel Stretch", DIS, &[pt("center", "Stretch Line", 0.6, 0.5), an("angle", "Direction", 0.), n("length", "Length", 200., 0., 4000.), an("fan", "Fan Sweep (0 = straight)", 0.), ck("both", "Both Sides", false)]),
    g("fx.bend", "Bend", DIS, &[an("amount", "Bend", 60.), pt("start", "Start", 0.25, 0.5), pt("end", "End", 0.75, 0.5)]),
    g("fx.cylinder", "Cylinder Wrap", PER, &[pc("radius", "Radius", 32., 1., 400.), an("rotate", "Rotation", 0.), an("tilt", "Tilt", -12.), n("repeat", "Repeat Around", 1., 0.1, 50.), ch("side", "Render", 0, &["Full", "Outside", "Inside"]), pc("shade", "Shading", 60., 0., 100.), p3("pos", "Position", 0., 0., 0.), an("roll", "Rotation Z", 0.), ck("lit", "Use Light", false), an("light", "Light Direction", -40.), pc("lheight", "Light Height", 50., -100., 100.), co("lcolor", "Light Color", 1., 1., 1.), pc("lint", "Light Intensity", 100., 0., 400.), pc("ambient", "Ambient", 30., 0., 200.), pc("diffuse", "Diffuse", 80., 0., 200.), pc("spec", "Specular", 30., 0., 200.), pc("rough", "Roughness", 20., 1., 100.), pc("metal", "Metal", 0., 0., 100.)]),
    g("fx.slice", "Slice", DIS, &[n("count", "Slices", 10., 1., 500.), an("angle", "Angle", 0.), n("shift", "Shift", 50., -4000., 4000.), n("gap", "Gap", 0., 0., 500.), pc("random", "Randomness", 100., 0., 100.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.slit", "Time Displacement", TIM, &[n("time", "Maximum Time (sec)", -1., -30., 30.), ch("dir", "Direction", 0, &["Top to Bottom", "Bottom to Top", "Left to Right", "Right to Left", "Layer Luminance", "Radial"]), ly("map", "Displacement Layer"), n("slices", "Time Resolution", 24., 2., 60.), ck("smooth", "Blend Slices", true)]),
    g("fx.loop", "Seamless Loop", TIM, &[n("length", "Loop Length (sec)", 2., 0.04, 600.), n("fade", "Crossfade (sec)", 0.5, 0., 60.)]),
    g("fx.nodes", "Node Network", GEN, &[n("count", "Points", 160., 2., 1500.), pt("center", "Center", 0.5, 0.5), sz("area", "Size", 1600., 900.), n("depth", "Depth", 600., 0., 10000.), n("dist", "Maximum Distance", 320., 1., 4000.), n("width", "Line Width", 2.5, 0., 50.), co("color", "Line Color", 0.3, 0.7, 1.), pc("opacity", "Line Opacity", 90., 0., 100.), n("dot", "Point Size", 7., 0., 200.), co("dot_color", "Point Color", 1., 1., 1.), n("speed", "Movement", 1., 0., 20.), n("spin", "Spin (degrees/sec)", 8., -360., 360.), an("angle", "Y Rotation", 0.), an("tilt", "X Rotation", 12.), n("seed", "Random Seed", 0., 0., 1000.), ck("over", "Composite On Original", true)]),
    g("fx.wavelines", "Wave Lines", GEN, &[ch("type", "Wave", 2, &["Sine", "Frequency Modulation", "Mountains"]), n("lines", "Lines", 40., 1., 200.), n("amp", "Amplitude", 160., -4000., 4000.), n("freq", "Frequency", 3., 0., 100.), n("speed", "Speed", 0.3, -20., 20.), an("phase", "Phase per Line", 20.), pc("envelope", "Center Envelope", 80., 0., 100.), n("width", "Line Width", 2., 0.1, 100.), co("color", "Top Color", 1., 1., 1.), co("color2", "Bottom Color", 1., 0.5, 0.3), ly("map", "Displace by Layer"), ck("hide", "Hide Lines Behind", true), co("back", "Background Color", 0.03, 0.03, 0.05), n("seed", "Random Seed", 0., 0., 1000.), ck("over", "Composite On Original", false)]),
    g("fx.nebula", "Nebula", GEN, &[n("size", "Scale", 420., 10., 10000.), pc("density", "Density", 60., 0., 100.), pc("bright", "Brightness", 100., 0., 400.), co("color1", "Color 1", 0.35, 0.1, 0.7), co("color2", "Color 2", 0.05, 0.4, 0.75), co("core", "Filament Color", 1., 0.6, 0.55), pc("stars", "Stars", 40., 0., 100.), n("speed", "Speed", 0.3, 0., 20.), an("evolution", "Evolution", 0.), n("seed", "Random Seed", 0., 0., 1000.), ck("over", "Composite On Original", false)]),
    g("fx.slime", "Slime Mold", GEN, &[n("agents", "Agents", 40000., 100., 120000.), n("speed", "Steps per Second", 60., 0., 240.), an("sense", "Sensor Angle", 45.), n("reach", "Sensor Distance", 12., 1., 60.), an("turn", "Turn Angle", 45.), pc("decay", "Trail Decay", 40., 1., 100.), ch("start", "Start Shape", 2, &["Disc", "Ring", "Everywhere"]), co("color", "Trail Color", 0.1, 0.5, 0.45), co("color2", "Dense Color", 0.95, 1., 0.7), n("seed", "Random Seed", 0., 0., 1000.), ck("over", "Composite On Original", false)]),
    g("fx.form", "Particle Grid", GEN, &[ch("source", "Color From", 0, &["Gradient", "This Layer"]), n("nx", "Columns", 120., 1., 400.), n("ny", "Rows", 70., 1., 400.), pt("center", "Center", 0.5, 0.5), sz("area", "Size", 1700., 950.), n("dot", "Particle Size", 4., 0.2, 200.), n("amp", "Displacement", 220., 0., 5000.), pc("freq", "Displacement Frequency", 30., 0., 500.), n("speed", "Flow Speed", 0.3, 0., 20.), n("scatter", "Scatter", 0., 0., 5000.), an("rx", "X Rotation", -50.), an("ry", "Y Rotation", 0.), n("spin", "Spin (degrees/sec)", 0., -360., 360.), co("color", "Far Color", 0.2, 0.5, 1.), co("color2", "Near Color", 1., 0.4, 0.6), ck("add", "Additive", true), n("seed", "Random Seed", 0., 0., 1000.), ck("over", "Composite On Original", false)]),
    g("fx.freegrad", "Free Gradient", GEN, &[n("count", "Colors", 5., 2., 6.), pt("p1", "Point 1", 0.1, 0.15), co("c1", "Color 1", 1., 0.45, 0.35), pt("p2", "Point 2", 0.9, 0.2), co("c2", "Color 2", 0.5, 0.25, 0.95), pt("p3", "Point 3", 0.5, 0.55), co("c3", "Color 3", 1., 0.75, 0.6), pt("p4", "Point 4", 0.15, 0.9), co("c4", "Color 4", 0.15, 0.3, 0.85), pt("p5", "Point 5", 0.9, 0.9), co("c5", "Color 5", 0.1, 0.75, 0.8), pt("p6", "Point 6", 0.5, 0.1), co("c6", "Color 6", 1., 0.9, 0.4), n("soft", "Hardness", 1.2, 0.2, 8.), n("drift", "Movement", 60., 0., 2000.), n("speed", "Speed", 1., 0., 20.), pc("amount", "Blend", 100., 0., 100.)]),
    g("fx.chart", "Line Chart", GEN, &[tx("data", "Data", "12, 19, 15, 27, 24, 38, 33, 46", false), ch("type", "Chart", 0, &["Line", "Bars"]), pc("done", "Progress", 100., 0., 100.), co("color", "Color", 1., 0.55, 0.3), n("width", "Line Width", 8., 0.2, 200.), n("dot", "Point Size", 20., 0., 300.), co("fill", "Fill Color", 1., 0.55, 0.3), pc("fill_opacity", "Fill Opacity", 35., 0., 100.), ck("smooth", "Smooth Line", true), ck("zero", "Start at Zero", true), ck("grid", "Grid", true), co("grid_color", "Grid Color", 0.5, 0.5, 0.55), pc("margin", "Margin", 12., 0., 45.), ck("over", "Composite On Original", false)]),
    g("fx.motiontrans", "Motion Transition", TRA, &[pc("done", "Transition Completion", 0., 0., 100.), ch("type", "Type", 0, &["Zoom In", "Zoom Out", "Whip Left", "Whip Right", "Whip Up", "Whip Down", "Spin"]), pc("strength", "Strength", 100., 0., 300.)]),
    g("fx.softshadow", "Soft Shadow", PER, &[an("angle", "Direction", 135.), n("length", "Length", 180., 0., 3000.), pc("soft", "Softness", 60., 0., 100.), pc("opacity", "Opacity", 75., 0., 100.), co("color", "Color", 0., 0., 0.02)]),
    // --- Efek unggulan ---
    g("fx.emitter", "Particle Studio", SIM, EMIT),
    g("part.system", "Particle System", "Particles", EMIT),
    g("fx.flares", "Flare Studio", GEN, &[
        ch("style", "Flare Preset", 0, &["Warm Sun", "Blue Anamorphic", "Cinema Star", "Cool Cross", "Golden Haze", "White Cross", "Prism", "Soft Glow", "Green Vertical", "Rose Star"]),
        ch("source", "Source Type", 0, &["2D Point", "3D Lights", "Bright Spots", "Masks"]), pt("center", "Position", 0.3, 0.32), pt("cpos", "Center Position", 0.5, 0.5), pc("spot_level", "Bright Spot Threshold", 90., 0., 100.), n("spots", "Maximum Spots", 4., 1., 24.),
        n("extra", "Additional Positions", 0., 0., 4.), pt("p2", "Position 2", 0.7, 0.3), pc("b2", "Brightness 2", 100., 0., 500.), pt("p3", "Position 3", 0.5, 0.7), pc("b3", "Brightness 3", 100., 0., 500.), pt("p4", "Position 4", 0.2, 0.7), pc("b4", "Brightness 4", 100., 0., 500.), pt("p5", "Position 5", 0.85, 0.75), pc("b5", "Brightness 5", 100., 0., 500.),
        pc("bright", "Brightness", 100., 0., 500.), pc("scale", "Scale", 100., 5., 500.), an("angle", "Rotation", 0.), co("color", "Tint", 1., 1., 1.),
        pc("glow", "Glow", 100., 0., 300.), pc("streak", "Streaks", 100., 0., 300.), pc("rays", "Rays", 100., 0., 300.), pc("ring", "Halo Ring", 100., 0., 300.), pc("ghosts", "Ghosts", 100., 0., 300.), n("blades", "Iris Sides (0 = preset)", 0., 0., 12.),
        pc("chroma", "Chromatic Spread", 100., 0., 300.), pc("dirt", "Lens Dirt", 0., 0., 200.), pc("flicker", "Flicker", 0., 0., 100.), n("speed", "Flicker Speed", 1., 0., 20.), pc("edge", "Edge Brightness Boost", 20., -100., 400.), pc("edge_scale", "Edge Scale Boost", 0., -100., 400.), pc("mid", "Center Brightness Boost", 0., -100., 400.), pc("mid_scale", "Center Scale Boost", 0., -100., 400.),
        ly("mask", "Obscuration Layer"), ck("only", "Flare Only", false), n("seed", "Random Seed", 0., 0., 1000.),
    ]),
    g("fx.retimer", "Motion Retime", TIM, &[
        ch("mode", "Time Remap Mode", 0, &["Speed", "Frame Number"]), pc("speed", "Speed", 50., 0., 1000.), n("frame", "Frame Number", 0., 0., 1000000.), n("source", "Input Frame Rate (0 = composition)", 0., 0., 240.),
        ch("interp", "Frame Interpolation", 2, &["Nearest", "Blend", "Motion Weighted Warp"]), pc("blur", "Motion Blur", 0., 0., 400.),
        ch("display", "Display", 0, &["Retimed Output", "Source", "Motion Vectors", "Confidence", "Foreground Matte"]),
        ch("quality", "Motion Vectors", 1, &["Fast", "Best"]), ch("prep", "Image Prep", 0, &["None", "Contrast/Edge Enhance"]), pc("sens", "Motion Sensitivity", 100., 0., 100.), ch("warp", "Warping", 0, &["Inverse", "Forward"]), ck("smart", "Smart Blend at Cuts", true), ly("track", "Alternate Motion Source"), ly("vectors", "Motion Vector Layer"), n("vec_scale", "Vector Displacement", 64., 0.1, 10000.), ck("vec_flip", "Vectors Point Up", true),
        ly("matte", "Foreground 1 Matte"), ch("matte_from", "Matte Uses", 0, &["Alpha", "Luma"]), ck("invert", "Invert Matte", false), ly("matte2", "Foreground 2 Matte"), ly("matte3", "Foreground 3 Matte"),
        n("guides", "Tracking Points Used", 0., 0., 8.), ck("splines", "Use Masks as Splines", false), n("reach", "Guide Radius", 120., 5., 5000.), pt("g1", "Point 1", 0.3, 0.3), pt("g2", "Point 2", 0.5, 0.3), pt("g3", "Point 3", 0.7, 0.3), pt("g4", "Point 4", 0.3, 0.5), pt("g5", "Point 5", 0.7, 0.5), pt("g6", "Point 6", 0.3, 0.7), pt("g7", "Point 7", 0.5, 0.7), pt("g8", "Point 8", 0.7, 0.7),
    ]),
    g("fx.starglow", "Star Glow", STY, &[
        n("points", "Points", 8., 2., 16.), n("length", "Streak Length", 160., 1., 2000.), n("intensity", "Intensity", 1., 0., 20.), pc("threshold", "Threshold", 88., 0., 100.), an("angle", "Rotation", 0.),
        pc("colorize", "Colorize", 60., 0., 100.), co("color1", "Inner Color", 1., 0.95, 0.8), co("color2", "Outer Color", 0.95, 0.35, 0.7), ck("only", "Glow Only", false),
    ]),
    g("fx.edgerays", "Edge Rays", STY, &[
        pt("center", "Source Point", 0.5, 0.35), ch("from", "Rays From", 0, &["Edges", "Bright Areas", "Alpha"]), pc("length", "Ray Length", 60., 0., 100.), n("intensity", "Intensity", 1.2, 0., 20.), pc("threshold", "Threshold", 40., 0., 100.),
        pc("shimmer", "Shimmer", 40., 0., 200.), n("speed", "Shimmer Speed", 0.6, 0., 20.), ck("tint", "Use Ray Color", false), co("color", "Ray Color", 1., 0.75, 0.35),
    ]),
    g("fx.spectral", "Spectral Warp", DIS, &[
        ch("type", "Warp", 0, &["Lens", "Zoom", "Direction", "Twist"]), pc("amount", "Color Separation", 40., -400., 400.), pt("center", "Center", 0.5, 0.5), an("angle", "Direction", 90.), n("samples", "Spectrum Steps", 16., 3., 48.),
    ]),
    g("fx.leak", "Light Leak", GEN, &[
        pc("intensity", "Intensity", 100., 0., 400.), n("speed", "Speed", 1., 0., 20.), co("color1", "Color 1", 1., 0.35, 0.1), co("color2", "Color 2", 1., 0.7, 0.25), co("color3", "Color 3", 0.9, 0.15, 0.35), ck("over", "Composite On Original", true), n("seed", "Random Seed", 0., 0., 1000.),
    ]),
    g("fx.lighttrans", "Light Transition", TRA, &[
        pc("done", "Transition Completion", 0., 0., 100.), ch("type", "Type", 0, &["Flash", "Glow Dissolve", "Film Burn", "Light Wipe"]), pc("intensity", "Intensity", 100., 0., 400.), co("color", "Light Color", 1., 0.75, 0.45), n("seed", "Random Seed", 0., 0., 1000.),
    ]),
    g("fx.skin", "Skin Retouch", COL, &[
        pc("amount", "Smoothing", 70., 0., 100.), n("radius", "Smoothing Radius", 9., 1., 100.), pc("texture", "Keep Texture", 25., 0., 100.), pc("shine", "Reduce Shine", 0., 0., 100.), co("tone", "Skin Color", 0.85, 0.62, 0.5), pc("range", "Skin Range", 35., 1., 100.), ck("matte", "View Skin Matte", false),
    ]),
    g("fx.replicate", "3D Replicator", D3, &[
        ch("mode", "Arrangement", 0, &["Grid", "Ring", "Sphere", "Spiral", "Scatter"]), n("nx", "Columns", 5., 1., 200.), n("ny", "Rows", 5., 1., 200.), n("nz", "Layers", 1., 1., 200.), p3("spacing", "Spacing", 500., 500., 500.),
        n("count", "Copies", 24., 1., 5000.), n("radius", "Radius", 900., 0., 50000.), ck("face", "Face Outward", true), p3("turn", "Rotation per Copy", 0., 0., 0.), pc("step", "Scale Change", 0., -100., 500.), pc("scale", "Copy Scale", 100., 0., 1000.),
        p3("rand_pos", "Random Position", 0., 0., 0.), pc("rand_rot", "Random Rotation", 0., 0., 100.), pc("rand_scale", "Random Scale", 0., 0., 100.), pc("done", "Reveal", 100., 0., 100.), n("seed", "Random Seed", 0., 0., 1000.),
    ]),
    g("fx.deform", "3D Deform", D3, &[
        an("twist", "Twist", 0.), pc("taper", "Taper", 0., -300., 100.), an("bend", "Bend", 0.), n("noise", "Noise Amount", 0., 0., 5000.), n("noise_size", "Noise Size", 200., 1., 10000.), an("evolution", "Noise Evolution", 0.),
        pc("explode", "Explode", 0., 0., 1000.), pc("fall", "Explode Gravity", 0., -500., 500.), n("seed", "Random Seed", 0., 0., 1000.),
    ]),
    g("fx.environ", "3D Environment", D3, &[ch("map", "Environment", 0, &["Panorama Layer", "Studio", "Daylight", "Sunset", "Neon City"]), ly("layer", "Panorama Layer"), pc("intensity", "Intensity", 100., 0., 1000.), an("rotate", "Rotation", 0.), pc("blur", "Blur", 0., 0., 100.)]),
    // --- Elemen Flare Studio ---
    g("flare.glow", "Glow", "Flare", &[pc("bright", "Brightness", 100., 0., 1000.), pc("scale", "Size", 100., 1., 1000.), co("c1", "Inner Color", 1., 0.85, 0.6), co("c2", "Outer Color", 1., 0.55, 0.3), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.streak", "Streak", "Flare", &[pc("bright", "Brightness", 100., 0., 1000.), n("count", "Count", 1., 1., 24.), pc("length", "Length", 120., 1., 1000.), n("width", "Thickness", 4., 0.2, 200.), an("angle", "Angle", 0.), co("c1", "Color", 0.2, 0.45, 1.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.rays", "Rays", "Flare", &[pc("bright", "Brightness", 60., 0., 1000.), n("count", "Density", 90., 4., 500.), pc("length", "Length", 100., 5., 1000.), co("c1", "Inner Color", 1., 0.85, 0.6), co("c2", "Outer Color", 1., 0.55, 0.3), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.spark", "Spikes", "Flare", &[pc("bright", "Brightness", 80., 0., 1000.), n("count", "Count", 14., 1., 60.), pc("length", "Length", 60., 1., 1000.), pc("random", "Length Random", 70., 0., 100.), n("width", "Thickness", 3., 0.2, 200.), an("angle", "Angle", 0.), co("c1", "Color", 1., 0.9, 0.8), n("seed", "Random Seed", 0., 0., 1000.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.ring", "Halo Ring", "Flare", &[pc("bright", "Brightness", 40., 0., 1000.), pc("radius", "Radius", 100., 1., 1000.), pc("width", "Thickness", 100., 5., 2000.), pc("chroma", "Chromatic Spread", 50., 0., 500.), co("c1", "Color", 1., 1., 1.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.hoop", "Rainbow Hoop", "Flare", &[pc("bright", "Brightness", 60., 0., 1000.), pc("distance", "Distance from Light", 200., -300., 500.), pc("radius", "Radius", 100., 1., 1000.), pc("width", "Thickness", 100., 5., 2000.), an("arc", "Arc", 140.), pc("chroma", "Chromatic Spread", 300., 0., 2000.), co("c1", "Color", 1., 1., 1.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.ghosts", "Iris Chain", "Flare", &[pc("bright", "Brightness", 100., 0., 1000.), n("count", "Count", 10., 1., 60.), pc("scale", "Size", 100., 1., 1000.), pc("spread", "Spread", 100., 5., 500.), n("blades", "Iris Sides (0 = round)", 6., 0., 12.), pc("chroma", "Chromatic Spread", 50., 0., 500.), co("c1", "Color 1", 0.4, 0.75, 1.), co("c2", "Color 2", 1., 0.6, 0.35), n("seed", "Random Seed", 0., 0., 1000.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.iris", "Single Iris", "Flare", &[pc("bright", "Brightness", 100., 0., 1000.), pc("distance", "Distance from Light", 160., -300., 500.), pc("scale", "Size", 100., 1., 1000.), n("blades", "Iris Sides (0 = round)", 6., 0., 12.), an("angle", "Rotation", 20.), pc("hollow", "Hollow", 40., 0., 100.), pc("chroma", "Chromatic Spread", 50., 0., 500.), co("c1", "Color", 0.4, 0.75, 1.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.image", "Image", "Flare", &[ly("layer", "Image Layer"), pc("bright", "Brightness", 100., 0., 1000.), pc("distance", "Distance from Light", 0., -300., 500.), pc("scale", "Size", 100., 1., 1000.), an("angle", "Rotation", 0.), ck("aim", "Aim at Light", false), co("c1", "Tint", 1., 1., 1.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.glint", "Glint", "Flare", &[pc("bright", "Brightness", 90., 0., 1000.), n("count", "Points", 6., 2., 60.), pc("length", "Length", 45., 1., 1000.), pc("random", "Length Random", 25., 0., 100.), n("width", "Thickness", 5., 0.2, 200.), an("angle", "Angle", 0.), pc("pulse", "Shimmer", 30., 0., 100.), co("c1", "Color", 1., 0.95, 0.85), n("seed", "Random Seed", 0., 0., 1000.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.spikes", "Spike Ball", "Flare", &[pc("bright", "Brightness", 70., 0., 1000.), n("count", "Complexity", 140., 8., 600.), pc("length", "Length", 45., 1., 1000.), pc("sharp", "Sharpness", 60., 0., 100.), co("c1", "Inner Color", 1., 0.95, 0.9), co("c2", "Outer Color", 0.6, 0.75, 1.), n("seed", "Random Seed", 0., 0., 1000.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.shimmer", "Shimmer", "Flare", &[pc("bright", "Brightness", 60., 0., 1000.), n("count", "Complexity", 24., 2., 200.), pc("length", "Length", 80., 1., 1000.), pc("speed", "Shimmer Speed", 100., 0., 1000.), co("c1", "Color", 1., 0.8, 0.6), n("seed", "Random Seed", 0., 0., 1000.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.caustic", "Caustic", "Flare", &[pc("bright", "Brightness", 90., 0., 1000.), pc("distance", "Distance from Light", 150., -300., 500.), pc("scale", "Size", 100., 1., 1000.), pc("arc", "Crescent", 60., 5., 100.), pc("chroma", "Chromatic Spread", 60., 0., 500.), co("c1", "Color", 1., 0.75, 0.45), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("flare.orbs", "Lens Orbs", "Flare", &[pc("bright", "Brightness", 100., 0., 1000.), n("count", "Count", 40., 1., 200.), pc("scale", "Size", 100., 1., 1000.), pc("random", "Size Random", 70., 0., 100.), pc("reach", "Light Reach", 60., 1., 500.), n("blades", "Iris Sides (0 = round)", 0., 0., 12.), co("c1", "Color 1", 1., 0.85, 0.65), co("c2", "Color 2", 0.6, 0.8, 1.), n("seed", "Random Seed", 0., 0., 1000.), ch("when", "Dynamic Trigger", 0, &["Off", "Near Edge", "Near Center", "Only Near Edge", "Only Near Center"]), pc("boost", "Trigger Amount", 100., 0., 1000.)]),
    g("fx.stack", "Effect Stack", STY, &[pc("mix", "Strength", 100., 0., 100.)]),
    g("fx.ao", "3D Ambient Occlusion", D3, &[pc("amount", "Amount", 100., 0., 200.), n("radius", "Radius", 160., 1., 10000.), n("samples", "Samples", 12., 4., 64.)]),
    g("fx.part", "3D Part Transform", D3, &[n("part", "Part Number", 1., 1., 10000.), p3("position", "Position", 0., 0., 0.), an("rotation_x", "X Rotation", 0.), an("rotation_y", "Y Rotation", 0.), an("rotation_z", "Z Rotation", 0.), pc("scale", "Scale", 100., 0., 10000.), p3("pivot", "Pivot Offset", 0., 0., 0.), ck("hide", "Hide Part", false)]),
    // --- Audio ---
    g("fx.a_eq", "Parametric EQ", AUD, &[
        n("lowcut", "Low Cut (Hz)", 10., 10., 2000.),
        n("low", "Low Shelf (dB)", 0., -24., 24.), n("f_low", "Low Frequency", 120., 20., 2000.),
        n("mid", "Mid (dB)", 0., -24., 24.), n("f_mid", "Mid Frequency", 1000., 40., 18000.), n("q", "Mid Bandwidth (Q)", 1., 0.1, 20.),
        n("high", "High Shelf (dB)", 0., -24., 24.), n("f_high", "High Frequency", 7000., 500., 20000.),
        n("highcut", "High Cut (Hz)", 20000., 200., 20000.),
    ]),
    g("fx.a_delay", "Delay", AUD, &[
        n("time", "Delay Time (ms)", 350., 1., 5000.), pc("feedback", "Feedback", 35., 0., 95.), pc("damp", "High Damping", 25., 0., 100.),
        ck("pingpong", "Ping-Pong", false), pc("mix", "Mix", 40., 0., 100.),
    ]),
    g("fx.a_reverb", "Reverb", AUD, &[
        n("decay", "Decay Time (sec)", 1.8, 0.1, 10.), pc("size", "Room Size", 50., 0., 100.), n("predelay", "Pre-Delay (ms)", 15., 0., 300.),
        pc("damp", "High Damping", 40., 0., 100.), pc("width", "Stereo Width", 100., 0., 100.), pc("mix", "Mix", 30., 0., 100.),
    ]),
    // --- Noise ---
    g("fx.fractal", "Fractal Noise", NOI, &[
        ch("type", "Fractal Type", 0, &["Basic", "Turbulent", "Ridged", "Turbulent Smooth", "Turbulent Sharp", "Dynamic", "Dynamic Progressive", "Dynamic Twist", "Max", "Smeary", "Swirly", "Rocky", "Cloudy", "Terrain", "Subscale", "Small Bumps", "Strings", "Threads"]),
        ck("invert", "Invert", false),
        n("contrast", "Contrast", 100., 0., 1000.),
        n("bright", "Brightness", 0., -200., 200.),
        n("size", "Scale", 100., 2., 10000.),
        sz("stretch", "Stretch", 100., 100.),
        an("rotation", "Rotation", 0.),
        xy("offset", "Offset Turbulence", 0., 0.),
        n("complexity", "Complexity", 6., 1., 12.),
        pc("sub", "Sub Influence", 60., 1., 100.),
        an("evolution", "Evolution", 0.),
        n("seed", "Random Seed", 0., 0., 1000.),
        pc("opacity", "Opacity", 100., 0., 100.),
        ch("noise", "Noise Type", 3, &["Block", "Linear", "Soft Linear", "Spline"]), ch("over", "Overflow", 0, &["Clip", "Soft Clamp", "Wrap Back", "Allow HDR Results"]),
        pc("sub_scale", "Sub Scaling", 49.26, 10., 400.), an("sub_rot", "Sub Rotation", 0.), xy("sub_off", "Sub Offset", 0., 0.), ck("persp", "Perspective Offset", false), ck("sub_center", "Center Subscale", false),
        ck("cycle", "Cycle Evolution", false), n("cycles", "Cycle (in Revolutions)", 1., 1., 88.), ch("mode", "Blending Mode", 1, &["None", "Normal", "Add", "Multiply", "Screen", "Overlay", "Soft Light", "Hard Light", "Difference", "Darken", "Lighten", "Color Dodge", "Color Burn", "Luminosity"]),
    ]),
    g("fx.noise", "Noise", NOI, &[pc("amount", "Amount of Noise", 10., 0., 100.), ck("color", "Use Color Noise", false), ck("animate", "Animate", true)]),
    g("fx.grain", "Add Grain", NOI, &[pc("amount", "Intensity", 15., 0., 100.), n("size", "Size", 1.6, 0.5, 20.)]),
    g("fx.median", "Median", NOI, &[n("radius", "Radius", 2., 0., 10.)]),
    // --- Simulation ---
    g("fx.particles", "Particle World", SIM, &[
        n("rate", "Birth Rate (per second)", 60., 0., 5000.),
        n("life", "Longevity (sec)", 2., 0.05, 60.),
        n("warm", "Pre-Roll (sec)", 0., 0., 60.),
        pt("pos", "Producer Position", 0.5, 0.6),
        sz("area", "Producer Radius", 20., 20.),
        an("dir", "Direction", 0.),
        n("spread", "Spread", 40., 0., 360.),
        n("speed", "Velocity", 250., 0., 5000.),
        pc("speed_var", "Velocity Random", 50., 0., 100.),
        n("gravity", "Gravity", 200., -5000., 5000.),
        n("drag", "Air Resistance", 0.2, 0., 10.),
        n("turb", "Turbulence", 30., 0., 2000.),
        ch("shape", "Particle Type", 0, &["Glow", "Disc", "Square", "Star", "Streak"]),
        n("size1", "Birth Size", 14., 0., 1000.),
        n("size2", "Death Size", 2., 0., 1000.),
        co("c1", "Birth Color", 1., 0.85, 0.4),
        co("c2", "Death Color", 0.95, 0.25, 0.2),
        pc("fade", "Fade In/Out", 30., 0., 100.),
        n("spin", "Spin", 90., -3600., 3600.),
        ck("add", "Additive", true),
        n("seed", "Random Seed", 0., 0., 1000.),
        ck("over", "Composite Over Original", true),
        ch("anim", "Physics Animation", 0, &["Direction", "Explosive", "Cone Axis", "Viscous", "Twirl", "Twirly", "Vortex", "Fire", "Jet", "Jet Sideways", "Fractal Omni", "Fractal Uni"]), n("extra", "Extra", 50., 0., 1000.), an("extra_ang", "Extra Angle", 0.),
        n("pz", "Producer Z", 0., -5000., 5000.), n("rz", "Producer Radius Z", 0., 0., 5000.), an("gdir", "Gravity Direction", 180.), pc("inherit", "Inherit Velocity", 0., -200., 200.), pc("resist", "Resistance", 0., 0., 100.),
        ck("floor", "Floor", false), pc("floor_y", "Floor Position", 90., -100., 200.), ch("floor_act", "Floor Action", 1, &["None", "Bounce", "Ice", "Glue"]), pc("bounce", "Bounciness", 50., 0., 100.), n("rbounce", "Random Bounciness", 20., 0., 100.),
        ly("tex", "Texture Layer"), ck("tex_color", "Tint Texture With Particle Color", false), pc("max_op", "Max Opacity", 100., 0., 100.), ch("opmap", "Opacity Map", 0, &["Fade In and Out", "Constant", "Fade Out", "Fade In", "Fade Out Sharp"]), pc("size_var", "Size Variation", 30., 0., 100.), ch("volume", "Volume Shade", 0, &["Off", "On"]),
        pc("depth", "Depth Cue", 0., 0., 100.), n("dist", "Effect Camera Distance", 1000., 50., 10000.), an("cam_y", "Effect Camera Rotation Y", 0.), an("cam_x", "Effect Camera Rotation X", 0.), ck("grid", "Show Motion Path and Floor", false),
    ]),
    g("fx.snow", "Snow & Rain", SIM, &[ch("type", "Type", 0, &["Snow", "Rain"]), n("amount", "Amount", 300., 0., 5000.), n("speed", "Speed", 1., 0., 20.), n("size", "Size", 6., 0.5, 100.), n("wind", "Wind", 20., -1000., 1000.), pc("opacity", "Opacity", 80., 0., 100.), n("seed", "Random Seed", 0., 0., 1000.)]),
    // --- Stylize ---
    g("fx.glow", "Glow", STY, &[pc("threshold", "Glow Threshold", 60., 0., 100.), n("radius", "Glow Radius", 25., 0., 1000.), n("intensity", "Glow Intensity", 1., 0., 20.), ck("tint", "Use Glow Color", false), co("color", "Glow Color", 1., 0.5, 0.25), ch("based", "Glow Based On", 0, &["Color Channels", "Alpha Channel"]), ch("comp", "Composite Original", 0, &["On Top", "Behind", "None"]), ch("op", "Glow Operation", 0, &["Add", "Normal", "Screen", "Lighten", "Overlay", "Soft Light", "Hard Light", "Color Dodge", "Difference", "Multiply", "Darken"]), ch("colors", "Glow Colors", 0, &["Original Colors", "A & B Colors"]), ch("loop", "Color Looping", 2, &["Sawtooth A>B", "Sawtooth B>A", "Triangle A>B>A", "Triangle B>A>B"]), n("loops", "Color Loops", 1., 1., 127.), an("phase", "Color Phase", 0.), pc("mid", "A & B Midpoint", 50., 1., 99.), co("ca", "Color A", 1., 1., 1.), co("cb", "Color B", 0.95, 0.45, 0.1), ch("dims", "Glow Dimensions", 0, &["Horizontal and Vertical", "Horizontal", "Vertical"])]),
    g("fx.rays", "Light Rays", STY, &[pt("center", "Source", 0.5, 0.2), n("length", "Ray Length", 60., 0., 100.), n("intensity", "Intensity", 1.2, 0., 10.), pc("threshold", "Threshold", 55., 0., 100.), ck("tint", "Use Ray Color", false), co("color", "Ray Color", 1., 0.8, 0.5)]),
    g("fx.longshadow", "Long Shadow", STY, &[an("angle", "Direction", 135.), n("length", "Length", 160., 0., 2000.), co("color", "Color", 0.1, 0.08, 0.1), pc("opacity", "Opacity", 60., 0., 100.), pc("fade", "Fade", 60., 0., 100.)]),
    g("fx.vhs", "Tape Look", STY, &[pc("amount", "Amount", 60., 0., 100.), n("bleed", "Color Bleed", 8., 0., 60.), pc("noise", "Noise", 18., 0., 100.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.shadow", "Drop Shadow", PER, &[co("color", "Shadow Color", 0., 0., 0.), pc("opacity", "Opacity", 50., 0., 100.), an("dir", "Direction", 135.), n("dist", "Distance", 12., 0., 4000.), n("soft", "Softness", 12., 0., 1000.), ck("only", "Shadow Only", false)]),
    g("fx.innershadow", "Inner Shadow", STY, &[co("color", "Shadow Color", 0., 0., 0.), pc("opacity", "Opacity", 75., 0., 100.), an("dir", "Direction", 135.), n("dist", "Distance", 8., 0., 4000.), n("soft", "Softness", 12., 0., 1000.)]),
    g("fx.innerglow", "Inner Glow", STY, &[co("color", "Color", 1., 0.95, 0.7), pc("opacity", "Opacity", 75., 0., 100.), n("soft", "Size", 24., 0., 1000.), pc("choke", "Choke", 0., 0., 100.)]),
    g("fx.outline", "Outline", STY, &[co("color", "Color", 1., 1., 1.), n("width", "Size", 6., 0., 200.), pc("opacity", "Opacity", 100., 0., 100.), ch("pos", "Position", 0, &["Outside", "Inside"])]),
    g("fx.bevel", "Bevel Alpha", PER, &[n("size", "Edge Thickness", 4., 0., 100.), an("angle", "Light Angle", -45.), n("intensity", "Light Intensity", 0.6, 0., 4.)]),
    g("fx.mosaic", "Mosaic", STY, &[n("h", "Horizontal Blocks", 40., 1., 4000.), n("v", "Vertical Blocks", 24., 1., 4000.), ck("sharp", "Sharp Colors", false)]),
    g("fx.edges", "Find Edges", STY, &[ck("invert", "Invert", false), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.emboss", "Emboss", STY, &[an("dir", "Direction", 45.), n("relief", "Relief", 2., 0., 50.), pc("contrast", "Contrast", 100., 0., 1000.), ck("color", "Keep Color", false)]),
    g("fx.halftone", "Halftone", STY, &[n("size", "Dot Size", 10., 2., 300.), an("angle", "Angle", 45.), ch("mode", "Mode", 0, &["Mono", "Color"]), co("ink", "Ink", 0.05, 0.05, 0.1), co("paper", "Paper", 0.97, 0.95, 0.9)]),
    g("fx.rgbsplit", "Chromatic Aberration", STY, &[n("amount", "Amount", 8., -500., 500.), an("angle", "Angle", 0.), ck("radial", "Radial", false)]),
    g("fx.glitch", "Glitch", STY, &[pc("amount", "Amount", 40., 0., 100.), n("block", "Block Size", 24., 2., 500.), n("speed", "Changes per Second", 12., 0., 60.), n("split", "RGB Split", 8., 0., 200.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.scan", "Scanlines / CRT", STY, &[n("size", "Line Size", 4., 1., 100.), pc("strength", "Strength", 40., 0., 100.), n("roll", "Roll Speed", 0., -100., 100.), pc("curve", "Screen Curvature", 0., 0., 100.)]),
    g("fx.vignette", "Vignette", STY, &[pc("amount", "Amount", 60., -100., 100.), pc("size", "Size", 60., 0., 200.), pc("feather", "Feather", 60., 1., 200.), pc("round", "Roundness", 0., 0., 100.)]),
    // --- Time ---
    g("fx.echo", "Echo", TIM, &[n("time", "Echo Time (seconds)", -0.05, -10., 10.), n("count", "Number of Echoes", 5., 1., 40.), n("start", "Starting Intensity", 1., 0., 1.), n("decay", "Decay", 0.7, 0., 1.), ch("op", "Echo Operator", 1, &["Add", "Composite in Back", "Composite in Front", "Maximum", "Screen"])]),
    g("fx.postime", "Posterize Time", TIM, &[n("fps", "Frame Rate", 12., 0.1, 120.)]),
    // --- Tracking ---
    g("fx.planar", "Planar Track", PER, &[
        dt("data", "Track"),
        ch("mode", "Use For", 0, &["Track Only", "Insert Layer", "Stabilize"]),
        ly("layer", "Insert Layer"),
        xy("tl", "Surface Upper Left", 0., 0.),
        xy("tr", "Surface Upper Right", 0., 0.),
        xy("br", "Surface Lower Right", 0., 0.),
        xy("bl", "Surface Lower Left", 0., 0.),
        pc("opacity", "Insert Opacity", 100., 0., 100.),
        ch("blend", "Insert Blend", 0, &["Normal", "Multiply", "Screen", "Add", "Overlay"]),
        n("feather", "Insert Feather", 1., 0., 200.),
        pc("zoom", "Stabilize Zoom", 100., 50., 300.),
    ]),
    g("fx.camtrack", "3D Camera Tracker", PER, &[dt("data", "Camera Data")]),
    // --- Transition ---
    g("fx.linwipe", "Linear Wipe", TRA, &[pc("done", "Transition Completion", 50., 0., 100.), an("angle", "Wipe Angle", 90.), n("feather", "Feather", 0., 0., 4000.)]),
    g("fx.radwipe", "Radial Wipe", TRA, &[pc("done", "Transition Completion", 50., 0., 100.), an("angle", "Start Angle", 0.), pt("center", "Wipe Center", 0.5, 0.5), ch("dir", "Wipe", 0, &["Clockwise", "Counterclockwise", "Both"]), n("feather", "Feather", 0., 0., 1000.)]),
    g("fx.iris", "Iris Wipe", TRA, &[pt("center", "Iris Center", 0.5, 0.5), n("points", "Points (0 = circle)", 0., 0., 32.), pc("done", "Transition Completion", 50., 0., 100.), an("rotation", "Rotation", 0.), n("feather", "Feather", 0., 0., 2000.), ck("use_inner", "Use Inner Radius", false), pc("inner", "Inner Radius (% of Outer)", 50., 2., 100.)]),
    g("fx.blinds", "Venetian Blinds", TRA, &[pc("done", "Transition Completion", 50., 0., 100.), an("angle", "Direction", 0.), n("width", "Width", 40., 1., 4000.), n("feather", "Feather", 0., 0., 1000.)]),
    g("fx.dissolve", "Block Dissolve", TRA, &[pc("done", "Transition Completion", 50., 0., 100.), n("size", "Block Size", 8., 1., 1000.), ck("soft", "Soft Edges", true), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.glasswipe", "Glass Wipe", TRA, &[pc("done", "Completion", 50., 0., 100.), ly("reveal", "Layer to Reveal"), ly("grad", "Gradient Layer"), pc("soft", "Softness", 25., 0., 100.), n("disp", "Displacement Amount", 30., 0., 1000.)]),
    g("fx.gwipe", "Gradient Wipe", TRA, &[pc("done", "Transition Completion", 50., 0., 100.), pc("soft", "Softness", 10., 0., 100.), ly("layer", "Gradient Layer"), ck("invert", "Invert Gradient", false)]),
    // --- Kontrol ekspresi ---
    // --- Efek bawaan klasik ---
    g("fx.chblur", "Channel Blur", BLUR, &[n("r", "Red Blurriness", 0., 0., 1000.), n("g", "Green Blurriness", 0., 0., 1000.), n("b", "Blue Blurriness", 0., 0., 1000.), n("a", "Alpha Blurriness", 0., 0., 1000.), ck("edge", "Repeat Edge Pixels", false)]),
    g("fx.crossblur", "Cross Blur", BLUR, &[n("x", "Radius X", 20., 0., 1000.), n("y", "Radius Y", 20., 0., 1000.), ch("mode", "Transfer Mode", 0, &["Blend", "Add", "Screen", "Lighten", "Darken"])]),
    g("fx.compblur", "Compound Blur", BLUR, &[ly("layer", "Blur Layer"), n("max", "Maximum Blur", 20., 0., 1000.), ck("invert", "Invert Blur", false)]),
    g("fx.arith", "Arithmetic", CHA, &[ch("op", "Operator", 2, &["And", "Or", "Xor", "Add", "Subtract", "Difference", "Min", "Max", "Block Above", "Block Below", "Slice", "Multiply", "Screen"]), n("r", "Red Value", 0., 0., 255.), n("g", "Green Value", 0., 0., 255.), n("b", "Blue Value", 0., 0., 255.), ck("clip", "Clip Result Values", true)]),
    g("fx.blendfx", "Blend", CHA, &[ly("layer", "Blend With Layer"), ch("mode", "Mode", 0, &["Crossfade", "Color Only", "Tint Only", "Darken Only", "Lighten Only"]), pc("amount", "Blend With Original", 50., 0., 100.)]),
    g("fx.calc", "Calculations", CHA, &[ch("in", "Input Channel", 0, &["RGB", "Red", "Green", "Blue", "Alpha", "Gray", "Hue", "Lightness", "Saturation"]), ck("inv", "Invert Input", false), ly("layer", "Second Layer"), ch("in2", "Second Layer Channel", 0, &["RGB", "Red", "Green", "Blue", "Alpha", "Gray", "Hue", "Lightness", "Saturation"]), ck("inv2", "Invert Second Layer", false), ch("op", "Blending Mode", 3, &["Normal", "Add", "Subtract", "Multiply", "Screen", "Difference", "Darken", "Lighten", "Overlay"]), pc("amount", "Second Layer Opacity", 100., 0., 100.), ck("alpha", "Preserve Transparency", true)]),
    g("fx.comparith", "Compound Arithmetic", CHA, &[ly("layer", "Second Source Layer"), ch("op", "Operator", 2, &["Add", "Subtract", "Multiply", "Difference", "Screen", "Min", "Max", "Overlay"]), ch("ch", "Operate on Channels", 0, &["RGB", "ARGB"]), ch("edge", "Overflow Behavior", 0, &["Clip", "Wrap", "Keep"]), pc("amount", "Amount", 100., 0., 100.)]),
    g("fx.chcombine", "Channel Combiner", CHA, &[ch("mode", "From", 4, &["RGB to HLS", "HLS to RGB", "RGB to YUV", "YUV to RGB", "Lightness", "Max RGB", "Min RGB", "Alpha", "Straight to Premultiplied", "Premultiplied to Straight"]), ck("invert", "Invert", false), ck("solid", "Solid Alpha", false)]),
    g("fx.minimax", "Minimax", CHA, &[ch("op", "Operation", 1, &["Minimum", "Maximum", "Minimum Then Maximum", "Maximum Then Minimum"]), n("radius", "Radius", 4., 0., 200.), ch("ch", "Channel", 1, &["Color", "Alpha and Color", "Alpha"]), ch("dir", "Direction", 0, &["Horizontal & Vertical", "Just Horizontal", "Just Vertical"])]),
    g("fx.unmat", "Remove Color Matting", CHA, &[co("color", "Background Color", 0., 0., 0.), ck("clip", "Clip HDR Results", true)]),
    g("fx.setch", "Set Channels", CHA, &[ly("l1", "Source Layer 1"), ch("c1", "Set Red To", 0, &["Red", "Green", "Blue", "Alpha", "Luminance", "Hue", "Lightness", "Saturation", "Full On", "Full Off"]), ly("l2", "Source Layer 2"), ch("c2", "Set Green To", 1, &["Red", "Green", "Blue", "Alpha", "Luminance", "Hue", "Lightness", "Saturation", "Full On", "Full Off"]), ly("l3", "Source Layer 3"), ch("c3", "Set Blue To", 2, &["Red", "Green", "Blue", "Alpha", "Luminance", "Hue", "Lightness", "Saturation", "Full On", "Full Off"]), ly("l4", "Source Layer 4"), ch("c4", "Set Alpha To", 3, &["Red", "Green", "Blue", "Alpha", "Luminance", "Hue", "Lightness", "Saturation", "Full On", "Full Off"])]),
    g("fx.shiftch", "Shift Channels", CHA, &[ch("a", "Take Alpha From", 3, &["Red", "Green", "Blue", "Alpha", "Luminance", "Hue", "Lightness", "Saturation", "Full On", "Full Off"]), ch("r", "Take Red From", 0, &["Red", "Green", "Blue", "Alpha", "Luminance", "Hue", "Lightness", "Saturation", "Full On", "Full Off"]), ch("g", "Take Green From", 1, &["Red", "Green", "Blue", "Alpha", "Luminance", "Hue", "Lightness", "Saturation", "Full On", "Full Off"]), ch("b", "Take Blue From", 2, &["Red", "Green", "Blue", "Alpha", "Luminance", "Hue", "Lightness", "Saturation", "Full On", "Full Off"])]),
    g("fx.solidcomp", "Solid Composite", CHA, &[pc("source", "Source Opacity", 100., 0., 100.), co("color", "Color", 0.1, 0.12, 0.16), pc("opacity", "Opacity", 100., 0., 100.), ch("mode", "Blending Mode", 0, &["Normal", "Multiply", "Screen", "Overlay", "Add"])]),
    g("fx.autolevels", "Auto Levels", COL, &[pc("black", "Black Clip", 0.1, 0., 10.), pc("white", "White Clip", 0.1, 0., 10.), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.autocontrast", "Auto Contrast", COL, &[pc("black", "Black Clip", 0.1, 0., 10.), pc("white", "White Clip", 0.1, 0., 10.), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.autocolor", "Auto Color", COL, &[pc("black", "Black Clip", 0.1, 0., 10.), pc("white", "White Clip", 0.1, 0., 10.), ck("snap", "Snap Neutral Midtones", true), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.broadcast", "Broadcast Colors", COL, &[ch("std", "Broadcast Locale", 1, &["NTSC", "PAL"]), ch("how", "How to Make Color Safe", 0, &["Reduce Luminance", "Reduce Saturation", "Key Out Unsafe", "Key Out Safe"]), n("max", "Maximum Signal (IRE)", 110., 90., 120.)]),
    g("fx.coloroffset", "Color Offset", COL, &[an("r", "Red Phase", 0.), an("g", "Green Phase", 0.), an("b", "Blue Phase", 0.), ch("over", "Overflow", 0, &["Wrap", "Solarize", "Polarize"])]),
    g("fx.kernel", "Convolution Kernel", COL, &[n("k1", "Line 1 Weight 1", 0.0, -100., 100.), n("k2", "Line 1 Weight 2", 0.0, -100., 100.), n("k3", "Line 1 Weight 3", 0.0, -100., 100.), n("k4", "Line 2 Weight 1", 0.0, -100., 100.), n("k5", "Line 2 Weight 2", 1.0, -100., 100.), n("k6", "Line 2 Weight 3", 0.0, -100., 100.), n("k7", "Line 3 Weight 1", 0.0, -100., 100.), n("k8", "Line 3 Weight 2", 0.0, -100., 100.), n("k9", "Line 3 Weight 3", 0.0, -100., 100.), n("div", "Divider", 1., -1000., 1000.), ck("abs", "Absolute Values", false), ck("alpha", "Process Alpha", false), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.toner", "Toner", COL, &[ch("tones", "Tones", 1, &["Duotone", "Tritone", "Pentone"]), co("high", "Highlights", 1., 0.97, 0.9), co("bright", "Brights", 0.95, 0.75, 0.5), co("mid", "Midtones", 0.55, 0.4, 0.35), co("dark", "Darktones", 0.25, 0.2, 0.3), co("shadow", "Shadows", 0.02, 0.03, 0.08), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.changecolor", "Change Color", COL, &[ck("view", "View Correction Mask", false), an("hue", "Hue Transform", 0.), n("light", "Lightness Transform", 0., -100., 100.), n("sat", "Saturation Transform", 0., -100., 100.), co("color", "Color to Change", 1., 0.1, 0.1), pc("tol", "Matching Tolerance", 15., 0., 100.), pc("soft", "Matching Softness", 10., 0., 100.), ch("match", "Match Colors", 1, &["Using RGB", "Using Hue", "Using Chroma"])]),
    g("fx.tocolor", "Change to Color", COL, &[co("from", "From", 1., 0.1, 0.1), co("to", "To", 0.1, 0.4, 1.), ch("change", "Change", 0, &["Hue", "Hue & Lightness", "Hue & Saturation", "Hue, Lightness & Saturation"]), pc("tol", "Tolerance", 12., 0., 100.), pc("soft", "Softness", 15., 0., 100.)]),
    g("fx.leavecolor", "Leave Color", COL, &[pc("amount", "Amount to Decolor", 100., 0., 100.), co("color", "Color to Leave", 1., 0.1, 0.1), pc("tol", "Tolerance", 15., 0., 100.), pc("soft", "Edge Softness", 10., 0., 100.), ch("match", "Match Colors", 1, &["Using RGB", "Using Hue", "Using Chroma"])]),
    g("fx.balancehls", "Color Balance (HLS)", COL, &[an("hue", "Hue", 0.), n("light", "Lightness", 0., -100., 100.), n("sat", "Saturation", 0., -100., 100.)]),
    g("fx.colorlink", "Color Link", COL, &[ly("layer", "Source Layer"), ch("sample", "Sample", 0, &["Average", "Brightest", "Darkest"]), ck("stencil", "Stencil Original Alpha", true), pc("opacity", "Opacity", 100., 0., 100.), ch("mode", "Blending Mode", 1, &["Normal", "Multiply", "Screen", "Overlay", "Add"])]),
    g("fx.equalize", "Equalize", COL, &[ch("how", "Equalize", 1, &["RGB", "Brightness"]), pc("amount", "Amount to Equalize", 100., 0., 100.)]),
    g("fx.gpg", "Gamma/Pedestal/Gain", COL, &[n("stretch", "Black Stretch", 1., 0.1, 4.), n("rg", "Red Gamma", 1., 0.05, 10.), n("rp", "Red Pedestal", 0., -2., 2.), n("rn", "Red Gain", 1., 0., 10.), n("gg", "Green Gamma", 1., 0.05, 10.), n("gp", "Green Pedestal", 0., -2., 2.), n("gn", "Green Gain", 1., 0., 10.), n("bg", "Blue Gamma", 1., 0.05, 10.), n("bp", "Blue Pedestal", 0., -2., 2.), n("bn", "Blue Gain", 1., 0., 10.), ]),
    g("fx.levelsind", "Levels (Individual Controls)", COL, &[n("m_ib", "RGB Input Black", 0., -255., 255.), n("m_iw", "RGB Input White", 255., 0., 510.), n("m_g", "RGB Gamma", 1., 0.05, 10.), n("m_ob", "RGB Output Black", 0., -255., 255.), n("m_ow", "RGB Output White", 255., 0., 510.), n("r_ib", "Red Input Black", 0., -255., 255.), n("r_iw", "Red Input White", 255., 0., 510.), n("r_g", "Red Gamma", 1., 0.05, 10.), n("r_ob", "Red Output Black", 0., -255., 255.), n("r_ow", "Red Output White", 255., 0., 510.), n("g_ib", "Green Input Black", 0., -255., 255.), n("g_iw", "Green Input White", 255., 0., 510.), n("g_g", "Green Gamma", 1., 0.05, 10.), n("g_ob", "Green Output Black", 0., -255., 255.), n("g_ow", "Green Output White", 255., 0., 510.), n("b_ib", "Blue Input Black", 0., -255., 255.), n("b_iw", "Blue Input White", 255., 0., 510.), n("b_g", "Blue Gamma", 1., 0.05, 10.), n("b_ob", "Blue Output Black", 0., -255., 255.), n("b_ow", "Blue Output White", 255., 0., 510.), n("a_ib", "Alpha Input Black", 0., -255., 255.), n("a_iw", "Alpha Input White", 255., 0., 510.), n("a_g", "Alpha Gamma", 1., 0.05, 10.), n("a_ob", "Alpha Output Black", 0., -255., 255.), n("a_ow", "Alpha Output White", 255., 0., 510.), ]),
    g("fx.videolimit", "Video Limiter", COL, &[pc("max", "Clip Level", 100., 50., 110.), pc("comp", "Compression Before Clipping", 10., 0., 50.)]),
    g("fx.bezwarp", "Bezier Warp", DIS, &[pt("p1", "Top Left Vertex", 0.0, 0.0), pt("p2", "Top Left Tangent", 0.3333333333333333, 0.0), pt("p3", "Top Right Tangent", 0.6666666666666666, 0.0), pt("p4", "Right Top Vertex", 1.0, 0.0), pt("p5", "Right Top Tangent", 1.0, 0.3333333333333333), pt("p6", "Right Bottom Tangent", 1.0, 0.6666666666666666), pt("p7", "Bottom Right Vertex", 1.0, 1.0), pt("p8", "Bottom Right Tangent", 0.6666666666666666, 1.0), pt("p9", "Bottom Left Tangent", 0.3333333333333333, 1.0), pt("p10", "Left Bottom Vertex", 0.0, 1.0), pt("p11", "Left Bottom Tangent", 0.0, 0.6666666666666666), pt("p12", "Left Top Tangent", 0.0, 0.3333333333333333)]),
    g("fx.warp", "Warp", DIS, &[ch("style", "Warp Style", 0, &["Arc", "Arc Lower", "Arc Upper", "Arch", "Bulge", "Flag", "Wave", "Fish", "Rise", "Fisheye", "Inflate", "Squeeze", "Twist"]), ch("axis", "Warp Axis", 0, &["Horizontal", "Vertical"]), n("bend", "Bend", 50., -100., 100.), n("h", "Horizontal Distortion", 0., -100., 100.), n("v", "Vertical Distortion", 0., -100., 100.)]),
    g("fx.griddler", "Grid Distort", DIS, &[pc("x", "Horizontal Scale", 50., -1000., 1000.), pc("y", "Vertical Scale", 50., -1000., 1000.), n("tile", "Tile Size", 80., 2., 2000.), an("rotation", "Rotation", 0.), ck("cut", "Cut Tiles", true)]),
    g("fx.lensball", "Lens Ball", DIS, &[pt("center", "Center", 0.5, 0.5), n("radius", "Size", 250., 1., 5000.), n("amount", "Convergence", 80., -100., 100.)]),
    g("fx.spherize", "Spherize", DIS, &[n("radius", "Radius", 250., 1., 5000.), pt("center", "Center of Sphere", 0.5, 0.5), n("amount", "Amount", 100., -100., 100.)]),
    g("fx.slant", "Slant", DIS, &[n("slant", "Slant", 25., -400., 400.), pc("height", "Height", 100., 1., 400.), n("floor", "Floor", 540., -10000., 10000.)]),
    g("fx.splitfx", "Split Open", DIS, &[pt("a", "Point A", 0.2, 0.5), pt("b", "Point B", 0.8, 0.5), n("open", "Split", 120., 0., 5000.)]),
    g("fx.repetile", "RepeTile", DIS, &[n("right", "Expand Right", 200., 0., 8000.), n("left", "Expand Left", 200., 0., 8000.), n("down", "Expand Down", 200., 0., 8000.), n("up", "Expand Up", 200., 0., 8000.), ch("tiling", "Tiling", 4, &["Repeat", "Checker Flip H", "Checker Flip V", "Twist", "Unfold", "Rotate", "Random", "Brick", "Slide"]), n("blend", "Blend Borders", 0., 0., 1000.)]),
    g("fx.tiler", "Tiler", DIS, &[pc("scale", "Scale", 50., 1., 1000.), pt("center", "Center", 0.5, 0.5), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.flomotion", "Pinch Flow", DIS, &[pt("k1", "Knot 1", 0.35, 0.5), n("a1", "Amount 1", 60., -200., 400.), pt("k2", "Knot 2", 0.65, 0.5), n("a2", "Amount 2", -30., -200., 400.), n("fall", "Falloff", 3., 0.1, 20.)]),
    g("fx.menu", "Dropdown Menu Control", CTL, &[tx("items", "Items (one per line)", "Item 1\nItem 2\nItem 3", false), n("menu", "Menu", 1., 1., 100.)]),
    g("fx.point3", "3D Point Control", CTL, &[p3("point", "3D Point", 960., 540., 0.)]),
    g("fx.ellipse", "Ellipse", GEN, &[pt("center", "Center", 0.5, 0.5), n("width", "Width", 500., 1., 20000.), n("height", "Height", 300., 1., 20000.), n("thick", "Thickness", 16., 0.5, 4000.), pc("soft", "Softness", 50., 0., 100.), co("inside", "Inside Color", 1., 1., 1.), co("outside", "Outside Color", 0.2, 0.5, 1.), ck("over", "Composite On Original", true)]),
    g("fx.eyefill", "Eyedropper Fill", GEN, &[pt("point", "Sample Point", 0.5, 0.5), n("radius", "Sample Radius", 10., 0.5, 200.), ch("alpha", "Maintain Original Alpha", 0, &["On", "Solid", "Sampled"]), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.fractalset", "Fractal", GEN, &[ch("set", "Set Choice", 0, &["Mandelbrot", "Julia"]), n("x", "X (Real)", -0.5, -4., 4.), n("y", "Y (Imaginary)", 0., -4., 4.), n("mag", "Magnification", 0., -2., 45.), n("iter", "Escape Limit", 200., 4., 1000.), n("jx", "Julia X", -0.72, -2., 2.), n("jy", "Julia Y", 0.27, -2., 2.), gr("grad", "Palette", "0:0a0c2a 0.3:2b5fd9 0.55:f2f4ff 0.75:ffb13c 1:3a0f1e"), n("cycle", "Cycle Steps", 1., 0.1, 50.), an("phase", "Palette Phase", 0.), co("inside", "Inside Color", 0., 0., 0.)]),
    g("fx.bucket", "Paint Bucket", GEN, &[pt("point", "Fill Point", 0.5, 0.5), ch("by", "Fill Selector", 0, &["Color & Alpha", "Transparency"]), pc("tol", "Tolerance", 10., 0., 100.), ck("invert", "Invert Fill", false), n("feather", "Feather", 0., 0., 500.), co("color", "Color", 1., 0.3, 0.2), pc("opacity", "Opacity", 100., 0., 100.)]),
    g("fx.radiowaves", "Radio Waves", GEN, &[pt("center", "Producer Point", 0.5, 0.5), n("sides", "Sides (0 = Circle)", 0., 0., 128.), pc("star", "Star Depth", 0., 0., 100.), n("freq", "Frequency", 2., 0.01, 60.), n("expand", "Expansion", 300., 0., 10000.), an("rotation", "Orientation", 0.), n("spin", "Spin", 0., -3600., 3600.), n("life", "Lifespan (sec)", 3., 0.05, 60.), co("color", "Color", 0.3, 0.7, 1.), pc("opacity", "Opacity", 100., 0., 100.), n("fade_in", "Fade-in Time", 0., 0., 60.), n("fade_out", "Fade-out Time", 1.5, 0., 60.), n("start_w", "Start Width", 4., 0., 1000.), n("end_w", "End Width", 14., 0., 1000.), ck("over", "Composite On Original", true)]),
    g("fx.scribble", "Scribble", GEN, &[co("color", "Color", 1., 1., 1.), pc("opacity", "Opacity", 100., 0., 100.), an("angle", "Angle", -35.), n("width", "Stroke Width", 4., 0.3, 500.), n("space", "Spacing", 10., 1., 1000.), pc("curve", "Curviness", 40., 0., 300.), pc("start", "Start", 0., 0., 100.), pc("end", "End", 100., 0., 100.), n("wiggle", "Wiggles/Second", 5., 0., 60.), n("seed", "Random Seed", 0., 0., 1000.), ch("mode", "Composite", 0, &["On Transparent", "On Original", "Reveal Original"])]),
    g("fx.writeon", "Write-on", GEN, &[pt("brush", "Brush Position", 0.5, 0.5), co("color", "Color", 1., 1., 1.), n("size", "Brush Size", 12., 0.5, 2000.), pc("hard", "Brush Hardness", 79., 0., 100.), pc("opacity", "Brush Opacity", 100., 0., 100.), n("length", "Stroke Length (secs, 0 = all)", 0., 0., 600.), n("spacing", "Brush Spacing (secs)", 0.005, 0.001, 1.), ch("mode", "Paint Style", 0, &["On Original Image", "On Transparent", "Reveal Original Image"])]),
    g("fx.lightsweep", "Light Sweep", GEN, &[pt("center", "Center", 0.35, 0.5), an("dir", "Direction", 20.), ch("shape", "Shape", 1, &["Linear", "Smooth", "Sharp"]), n("width", "Width", 80., 1., 5000.), pc("sweep", "Sweep Intensity", 50., 0., 1000.), pc("edge", "Edge Intensity", 100., 0., 1000.), n("thick", "Edge Thickness", 4., 0.5, 200.), co("color", "Light Color", 1., 1., 1.), ch("mode", "Light Reception", 0, &["Add", "Cutout"])]),
    g("fx.linkey", "Linear Color Key", KEY, &[co("color", "Key Color", 0.1, 0.8, 0.2), ch("match", "Match Colors", 0, &["Using RGB", "Using Hue", "Using Chroma"]), pc("tol", "Matching Tolerance", 10., 0., 100.), pc("soft", "Matching Softness", 10., 0., 100.), ch("how", "Key Operation", 0, &["Key Colors", "Keep Colors"])]),
    g("fx.diffmatte", "Difference Matte", KEY, &[ch("view", "View", 0, &["Final Output", "Matte Only"]), ly("layer", "Difference Layer"), pc("tol", "Matching Tolerance", 8., 0., 100.), pc("soft", "Matching Softness", 8., 0., 100.), n("blur", "Blur Before Difference", 0., 0., 100.)]),
    g("fx.extract", "Extract", KEY, &[ch("ch", "Channel", 0, &["Luminance", "Red", "Green", "Blue", "Alpha"]), n("black", "Black Point", 30., 0., 255.), n("white", "White Point", 255., 0., 255.), n("bsoft", "Black Softness", 10., 0., 255.), n("wsoft", "White Softness", 0., 0., 255.), ck("invert", "Invert", false)]),
    g("fx.wire", "Wire Removal", KEY, &[pt("a", "Point A", 0.2, 0.3), pt("b", "Point B", 0.8, 0.3), ch("how", "Removal Style", 0, &["Blend Sides", "Mirror", "Nearest Side"]), n("width", "Thickness", 10., 1., 500.), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.mattechoke", "Matte Choker", MAT, &[n("soft1", "Geometric Softness 1", 4., 0., 200.), n("choke1", "Choke 1", 75., -127., 127.), pc("gray1", "Gray Level Softness 1", 10., 0., 100.), n("soft2", "Geometric Softness 2", 0., 0., 200.), n("choke2", "Choke 2", 0., -127., 127.), pc("gray2", "Gray Level Softness 2", 100., 0., 100.), n("iter", "Iterations", 1., 1., 6.)]),
    g("fx.refmatte", "Refine Matte", MAT, &[n("smooth", "Smooth", 2., 0., 100.), n("feather", "Feather", 1., 0., 200.), pc("contrast", "Contrast", 20., 0., 100.), n("shift", "Shift Edge", 0., -100., 100.), pc("decon", "Decontaminate Edge Colors", 50., 0., 100.)]),
    g("fx.dust", "Dust & Scratches", NOI, &[n("radius", "Radius", 2., 0., 60.), n("threshold", "Threshold", 12., 0., 255.), ck("alpha", "Operate on Alpha", false)]),
    g("fx.noisealpha", "Noise Alpha", NOI, &[ch("type", "Noise", 0, &["Uniform Random", "Squared Random"]), pc("amount", "Amount", 30., 0., 100.), ch("where", "Original Alpha", 2, &["Add", "Edges Only", "Scale"]), ck("animate", "Animate", true), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.noisehls", "Noise HLS", NOI, &[ch("type", "Noise", 0, &["Uniform", "Squared", "Grain"]), pc("hue", "Hue", 0., 0., 1000.), pc("light", "Lightness", 20., 0., 1000.), pc("sat", "Saturation", 0., 0., 1000.), n("size", "Grain Size", 1.5, 0.1, 50.), n("speed", "Noise Animation Speed", 24., 0., 120.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.curl", "Curl Noise", NOI, &[n("amount", "Amount", 60., -5000., 5000.), n("size", "Size", 160., 1., 5000.), an("evolution", "Evolution", 0.), n("steps", "Quality", 8., 1., 24.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.glasses", "3D Glasses", PER, &[ly("left", "Left View"), ly("right", "Right View"), n("conv", "Scene Convergence", 0., -500., 500.), ck("swap", "Swap Left-Right", false), ch("view", "3D View", 1, &["Red Blue LR", "Color Anaglyph", "Green Magenta", "Side by Side", "Over Under", "Interlaced"])]),
    g("fx.beveledge", "Bevel Edges", PER, &[n("size", "Edge Thickness", 0.06, 0., 0.5), an("angle", "Light Angle", -45.), co("color", "Light Color", 1., 1., 1.), n("intensity", "Light Intensity", 0.5, 0., 1.)]),
    g("fx.spotlight", "Spotlight", PER, &[pt("from", "From", 0.1, 0.1), pt("to", "To", 0.5, 0.5), pc("height", "Height", 40., 1., 100.), n("cone", "Cone Radius", 260., 1., 10000.), pc("edge", "Edge Softness", 50., 0., 100.), co("color", "Color", 1., 0.95, 0.85), pc("intensity", "Intensity", 110., 0., 1000.), pc("ambient", "Ambient", 10., 0., 100.)]),
    g("fx.radshadow", "Radial Shadow", PER, &[co("color", "Shadow Color", 0., 0., 0.), pc("opacity", "Opacity", 50., 0., 100.), pt("light", "Light Source", 0.3, 0.1), n("dist", "Projection Distance", 8., 0., 2000.), n("soft", "Softness", 10., 0., 1000.), ck("only", "Shadow Only", false)]),
    g("fx.ballaction", "Ball Action", SIM, &[n("space", "Grid Spacing", 24., 2., 1000.), pc("ball", "Ball Size", 100., 1., 400.), n("scatter", "Scatter", 0., 0., 2000.), an("rotation", "Rotation", 0.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.drizzle", "Drizzle", SIM, &[n("rate", "Drip Rate", 12., 0., 400.), n("life", "Longevity (sec)", 1.6, 0.05, 20.), n("spread", "Spreading", 220., 1., 10000.), n("height", "Displacement", 30., 0., 1000.), pc("light", "Light", 40., 0., 400.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.burnfilm", "Burn Film", STY, &[pc("burn", "Burn", 35., 0., 100.), pt("center", "Center", 0.5, 0.5), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.hextile", "Hex Tile", STY, &[ch("render", "Render", 1, &["Fold", "Flat Color", "Kaleidoscope"]), n("radius", "Radius", 30., 2., 2000.), pt("center", "Center", 0.5, 0.5), an("rotation", "Rotate", 0.), pc("smear", "Smearing", 0., -100., 500.)]),
    g("fx.threshrgb", "Threshold RGB", STY, &[n("r", "Red Threshold", 127., 0., 255.), n("g", "Green Threshold", 127., 0., 255.), n("b", "Blue Threshold", 127., 0., 255.), ck("ri", "Invert Red", false), ck("gi", "Invert Green", false), ck("bi", "Invert Blue", false), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.colemboss", "Color Emboss", STY, &[an("dir", "Direction", 45.), n("relief", "Relief", 1.5, 0., 100.), pc("contrast", "Contrast", 100., 0., 1000.), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.scatter", "Scatter", STY, &[n("amount", "Scatter Amount", 12., 0., 1000.), ch("grain", "Grain", 0, &["Both", "Horizontal", "Vertical"]), ck("animate", "Randomize Every Frame", false), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.texturize", "Texturize", STY, &[ly("layer", "Texture Layer"), an("dir", "Light Direction", 45.), n("contrast", "Texture Contrast", 1., 0., 10.), ch("place", "Texture Placement", 0, &["Tile", "Center", "Stretch to Fit"])]),
    g("fx.blockload", "Block Load", STY, &[pc("complete", "Completion", 50., 0., 100.), n("scans", "Scans", 4., 1., 7.), ck("first", "Start Filled", true)]),
    g("fx.numbers", "Numbers", TXT, &[ch("type", "Type", 0, &["Number", "Timecode", "Zero-Padded", "Hexadecimal"]), n("value", "Value/Offset", 0., -1e12, 1e12), ck("random", "Randomize", false), n("decimals", "Decimal Places", 0., 0., 10.), ch("sep", "Thousands Separator", 1, &["None", "1.000", "1,000", "1 000"]), tx("prefix", "Prefix", "", false), tx("suffix", "Suffix", "", false), tx("font", "Font", "Poppins Bold", true), n("size", "Size", 120., 1., 2000.), ch("align", "Alignment", 1, &["Left", "Center", "Right"]), co("color", "Fill Color", 1., 1., 1.), pt("position", "Position", 0.5, 0.5), pc("opacity", "Opacity", 100., 0., 100.), ck("over", "Composite On Original", true)]),
    g("fx.timecode", "Timecode", TXT, &[ch("format", "Display Format", 0, &["HH:MM:SS:FF", "Frame Numbers", "Feet + Frames", "HH:MM:SS.mmm"]), ch("source", "Time Source", 0, &["Composition", "Layer Source"]), n("start", "Starting Frame", 0., -1e7, 1e7), tx("font", "Font", "Poppins Bold", true), n("size", "Text Size", 48., 1., 2000.), pt("position", "Text Position", 0.04, 0.95), co("color", "Text Color", 1., 1., 1.), ck("box", "Show Box", true), co("box_color", "Box Color", 0., 0., 0.), pc("opacity", "Opacity", 100., 0., 100.), ck("over", "Composite On Original", true)]),
    g("fx.timediff", "Time Difference", TIM, &[ly("layer", "Target (None = This Layer)"), n("offset", "Time Offset (sec)", -0.1, -60., 60.), pc("contrast", "Contrast", 0., 0., 100.), ck("abs", "Absolute Difference", true), ch("alpha", "Alpha Channel", 0, &["Original", "Target", "Max", "Full On", "Lightness of Result"])]),
    g("fx.widetime", "Wide Time", TIM, &[n("forward", "Forward Steps", 3., 0., 16.), n("backward", "Backward Steps", 3., 0., 16.)]),
    g("fx.gridwipe", "Grid Wipe", TRA, &[pc("complete", "Completion", 40., 0., 100.), pt("center", "Center", 0.5, 0.5), an("dir", "Rotation", 0.), n("border", "Border", 2., 0., 200.), n("tiles", "Tiles", 8., 1., 60.), ch("shape", "Shape", 1, &["Doors", "Radial", "Rectangular"])]),
    g("fx.jaws", "Jaws", TRA, &[pc("complete", "Completion", 30., 0., 100.), pt("center", "Center", 0.5, 0.5), an("dir", "Direction", 0.), pc("height", "Height", 25., 0., 150.), n("width", "Width", 120., 2., 4000.), ch("shape", "Shape", 0, &["Spikes", "Blunt", "Block", "Waves"])]),
    g("fx.lightwipe", "Light Wipe", TRA, &[pc("complete", "Completion", 40., 0., 100.), pt("center", "Center", 0.5, 0.5), pc("intensity", "Intensity", 100., 0., 400.), ch("shape", "Shape", 1, &["Doors", "Round", "Square"]), an("dir", "Direction", 0.), co("color", "Color", 1., 0.9, 0.7)]),
    g("fx.linesweep", "Line Sweep", TRA, &[pc("complete", "Completion", 40., 0., 100.), an("dir", "Direction", 0.), n("thick", "Thickness", 50., 1., 2000.), pc("slant", "Slant", 50., 0., 400.), ck("flip", "Alternate Direction", false)]),
    g("fx.radscale", "Radial Scale Wipe", TRA, &[pc("complete", "Completion", 40., 0., 100.), pt("center", "Center", 0.5, 0.5), ck("reverse", "Reverse Transition", false)]),
    g("fx.scalewipe", "Scale Wipe", TRA, &[pc("complete", "Completion", 40., 0., 100.), pt("center", "Center", 0.5, 0.5), an("dir", "Direction", 0.), n("stretch", "Stretch", 20., 0., 200.)]),
    g("fx.twister", "Twister", TRA, &[pc("complete", "Completion", 50., 0., 100.), ly("back", "Backside"), pt("center", "Center", 0.5, 0.5), an("axis", "Axis", 0.)]),
    g("fx.overbright", "Overbrights", UTI, &[ch("ch", "Channel", 1, &["Luminance", "Brightest Channel", "Red", "Green", "Blue"]), co("color", "Warning Color", 1., 0., 0.6)]),
    g("fx.cineon", "Cineon Converter", UTI, &[ch("mode", "Conversion Type", 1, &["Linear to Log", "Log to Linear", "Log to Log"]), n("black", "10 Bit Black Point", 95., 0., 1023.), n("white", "10 Bit White Point", 685., 1., 1023.), n("gamma", "Gamma", 1.7, 0.05, 10.), pc("roll", "Highlight Rolloff", 20., 0., 100.)]),
    g("fx.growbounds", "Grow Bounds", UTI, &[n("pixels", "Pixels", 100., 0., 1500.)]),
    g("fx.hdrcomp", "HDR Compander", UTI, &[ch("mode", "Mode", 0, &["Compress Range", "Expand Range"]), n("gain", "Gain", 4., 0.01, 100.), n("gamma", "Gamma", 1., 0.05, 10.)]),
    g("fx.hdrhl", "HDR Highlight Compression", UTI, &[pc("amount", "Amount", 100., 0., 100.)]),
    g("fx.a_bass", "Bass & Treble", AUD, &[n("bass", "Bass", 0., -24., 24.), n("treble", "Treble", 0., -24., 24.)]),
    g("fx.a_pass", "High-Low Pass", AUD, &[ch("type", "Filter Options", 1, &["High Pass", "Low Pass"]), n("freq", "Cutoff Frequency", 1000., 10., 20000.), pc("mix", "Wet Out", 100., 0., 100.)]),
    g("fx.a_flange", "Flange & Chorus", AUD, &[n("voices", "Voices", 2., 1., 6.), n("sep", "Voice Separation Time (ms)", 6., 0.1, 50.), n("rate", "Modulation Rate", 0.5, 0.01, 20.), pc("depth", "Modulation Depth", 60., 0., 100.), pc("mix", "Wet Out", 50., 0., 100.)]),
    g("fx.a_mod", "Modulator", AUD, &[ch("type", "Modulation Type", 0, &["Sine", "Triangle"]), n("rate", "Modulation Rate", 5., 0.01, 100.), pc("depth", "Modulation Depth", 2., 0., 100.), pc("amp", "Amplitude Modulation", 50., 0., 100.)]),
    g("fx.a_mixer", "Stereo Mixer", AUD, &[pc("left", "Left Level", 100., 0., 400.), pc("right", "Right Level", 100., 0., 400.), n("lpan", "Left Pan", -100., -100., 100.), n("rpan", "Right Pan", 100., -100., 100.), ck("invert", "Invert Phase", false)]),
    g("fx.a_tone", "Tone", AUD, &[ch("wave", "Waveform", 0, &["Sine", "Square", "Triangle", "Saw"]), n("f1", "Frequency 1", 440., 0., 20000.), n("f2", "Frequency 2", 0., 0., 20000.), n("f3", "Frequency 3", 0., 0., 20000.), pc("level", "Level", 20., 0., 100.), ck("over", "Add to Original", false)]),
    g("fx.a_dist", "Distortion", AUD, &[ch("type", "Type", 0, &["Soft", "Hard", "Foldback"]), n("drive", "Drive (dB)", 12., 0., 60.), n("out", "Output (dB)", -6., -60., 24.), pc("mix", "Mix", 100., 0., 100.)]),
    g("fx.a_comp", "Compressor", AUD, &[n("thresh", "Threshold (dB)", -18., -80., 0.), n("ratio", "Ratio", 4., 1., 50.), n("attack", "Attack (ms)", 10., 0.1, 500.), n("release", "Release (ms)", 120., 1., 3000.), n("gain", "Makeup Gain (dB)", 4., -24., 36.)]),
    g("fx.a_gate", "Gate", AUD, &[n("thresh", "Threshold (dB)", -45., -90., 0.), n("attack", "Attack (ms)", 2., 0.1, 500.), n("release", "Release (ms)", 150., 1., 3000.), n("range", "Reduction (dB)", -80., -90., 0.)]),
    g("fx.a_deess", "De-esser", AUD, &[n("freq", "Frequency", 6500., 2000., 16000.), n("thresh", "Threshold (dB)", -30., -80., 0.), pc("amount", "Reduction", 70., 0., 100.)]),
    // --- Kanal 3D dari OpenEXR ---
    g("fx.ch_extract", "3D Channel Extract", CH3, &[ch("channel", "3D Channel", 0, &["Z-Depth", "Object ID", "Texture UV", "Surface Normals", "Coverage", "Material ID"]), n("black", "Black Point", 0., -1e6, 1e6), n("white", "White Point", 100., -1e6, 1e6), ck("invert", "Invert", false)]),
    g("fx.ch_crypto", "Cryptomatte", CH3, &[n("layer", "Layer", 0., 0., 20.), tx("select", "Selection", "", false), ck("pick", "Pick From Point", false), pt("point", "Point", 0.5, 0.5), ch("output", "Output", 0, &["Colors", "Matted Color", "Matte Only"])]),
    g("fx.ch_depth", "Depth Matte", CH3, &[n("depth", "Depth", 10., -1e6, 1e6), n("feather", "Feather", 0., 0., 1e6), ck("invert", "Invert", false)]),
    g("fx.ch_exr", "EXtractoR", CH3, &[tx("r", "Red", "R", false), tx("g", "Green", "G", false), tx("b", "Blue", "B", false), tx("a", "Alpha", "", false), n("black", "Black Point", 0., -1e6, 1e6), n("white", "White Point", 1., -1e6, 1e6), ck("invert", "Invert", false)]),
    g("fx.ch_fog", "Fog 3D", CH3, &[co("color", "Fog Color", 0.7, 0.75, 0.8), n("start", "Fog Start Depth", 0., -1e6, 1e6), n("end", "Fog End Depth", 100., -1e6, 1e6), pc("opacity", "Fog Opacity", 100., 0., 100.), pc("scatter", "Scattering Density", 0., 0., 100.), ck("back", "Foggy Background", true), ly("layer", "Gradient Layer"), pc("contrib", "Layer Contribution", 0., 0., 100.)]),
    g("fx.ch_idmatte", "ID Matte", CH3, &[ch("aux", "Aux. Channel", 0, &["Object ID", "Material ID"]), n("id", "ID Selection", 1., 0., 1e6), n("feather", "Feather", 0., 0., 200.), ck("invert", "Invert", false)]),
    g("fx.ch_ident", "IDentifier", CH3, &[ch("aux", "Channel", 0, &["Object ID", "Material ID"]), ch("display", "Display", 0, &["Colors", "Luma Matte", "Alpha Matte", "Raw"]), n("id", "ID", 1., 0., 1e6)]),
    g("fx.a_back", "Backwards", AUD, &[ck("swap", "Swap Channels", false)]),
    g("fx.shakedeblur", "Camera-Shake Deblur", BLUR, &[pc("amount", "Blur Amount", 100., 0., 100.), ch("reach", "Blur Duration (frames)", 2, &["0", "1", "2"]), pc("sens", "Shake Sensitivity", 50., 0., 200.)]),
    g("fx.vectorblur", "Vector Blur", BLUR, &[ch("type", "Type", 1, &["Natural", "Perpendicular", "Direction Center", "Constant Length"]), n("amount", "Amount", 20., 0., 500.), an("angle", "Angle Offset", 0.), n("ridge", "Ridge Smoothness", 1., 0., 20.), ly("layer", "Vector Map"), ch("prop", "Property", 4, &["Red", "Green", "Blue", "Alpha", "Luminance", "Lightness"]), n("soft", "Map Softness", 15., 0., 200.)]),
    g("fx.psmap", "PS Arbitrary Map", COL, &[file("file", "Map File (.amp)", &["amp"]), an("phase", "Phase", 0.), ck("alpha", "Apply Phase Map To Alpha", false)]),
    g("fx.bender", "Bender", DIS, &[pc("amount", "Amount", 30., -400., 400.), ch("style", "Style", 0, &["Bend", "Marilyn", "Sharp", "Boxer"]), ck("adjust", "Adjust To Distance", false), pt("top", "Top", 0.5, 0.1), pt("base", "Base", 0.5, 0.9)]),
    g("fx.blobby", "Blobbylize", DIS, &[ly("layer", "Blob Layer"), ch("prop", "Property", 4, &["Red", "Green", "Blue", "Alpha", "Luminance", "Lightness"]), n("soft", "Softness", 10., 0., 200.), pc("cut", "Cut Away", 0., 0., 100.), co("light", "Light Color", 1., 1., 1.), an("light_dir", "Light Direction", -45.), pc("light_h", "Light Height", 60., 0., 100.), pc("ambient", "Ambient", 40., 0., 200.), pc("diffuse", "Diffuse", 70., 0., 200.), pc("specular", "Specular", 60., 0., 200.)]),
    g("fx.ripplepulse", "Ripple Pulse", DIS, &[pt("center", "Center", 0.5, 0.5), pc("pulse", "Pulse Level (Animate)", 0., -500., 500.), n("span", "Time Span (sec)", 1., 0.01, 60.), n("amp", "Amplitude", 100., 0., 2000.), ck("bump", "Render Bump Map", false)]),
    g("fx.pushsmear", "Push Smear", DIS, &[pt("from", "From", 0.4, 0.5), pt("to", "To", 0.6, 0.5), pc("reach", "Reach", 100., 0., 400.), n("radius", "Radius", 150., 1., 4000.)]),
    g("fx.upscale", "Detail-preserving Upscale", DIS, &[pc("scale", "Scale", 200., 100., 2000.), pc("noise", "Reduce Noise", 0., 0., 100.), pc("detail", "Detail", 50., 0., 100.)]),
    g("fx.liquify", "Liquify", DIS, &[pc("amount", "Distortion Percentage", 100., -200., 200.)]),
    g("liq.stroke", "Liquify Stroke", "Liquify", &[path("path", "Path"), ch("mode", "Tool", 0, &["Warp", "Twirl Clockwise", "Twirl Counterclockwise", "Pucker", "Bloat", "Shift Pixels", "Reconstruction"]), n("size", "Brush Size", 120., 2., 4000.), pc("pressure", "Brush Pressure", 50., 0., 100.), pc("start", "Start", 0., 0., 100.), pc("end", "End", 100., 0., 100.), n("from", "From (sec)", -1e5, -1e5, 1e5)]),
    g("fx.reshape", "Reshape", DIS, &[ch("src", "Source Mask", 1, &["None", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6", "Mask 7", "Mask 8"]), ch("dst", "Destination Mask", 2, &["None", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6", "Mask 7", "Mask 8"]), ch("bound", "Boundary Mask", 0, &["None", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6", "Mask 7", "Mask 8"]), pc("percent", "Percent", 0., -200., 200.)]),
    g("fx.smear", "Smear", DIS, &[ch("src", "Source Mask", 1, &["None", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6", "Mask 7", "Mask 8"]), ch("bound", "Boundary Mask", 2, &["None", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6", "Mask 7", "Mask 8"]), xy("offset", "Mask Offset", 0., 0.), an("rotation", "Mask Rotation", 0.), pc("scale", "Mask Scale", 100., 0., 1000.), pc("percent", "Percent", 100., -200., 200.)]),
    g("fx.rollshutter", "Rolling Shutter Repair", DIS, &[pc("rate", "Rolling Shutter Rate", 50., 0., 100.), ch("scan", "Scan Direction", 0, &["Top > Bottom", "Bottom > Top", "Left > Right", "Right > Left"])]),
    g("fx.warpstab", "Warp Stabilizer", DIS, &[pc("smooth", "Smoothness", 50., 1., 200.), ch("method", "Method", 1, &["Position", "Position, Scale, Rotation"]), ch("frame", "Framing", 0, &["Stabilize Only", "Stabilize, Repeat Edges", "Stabilize, Crop", "Stabilize, Crop, Auto-scale", "Stabilize, Synthesize Edges"]), pc("zoom", "Additional Scale", 108., 50., 400.), ch("result", "Result", 0, &["Smooth Motion", "No Motion"]), pc("max", "Maximum Scale", 150., 100., 400.), n("synth", "Synthesis Range (frames)", 12., 1., 60.), n("efeather", "Synthesis Edge Feather", 20., 0., 200.), pc("rolling", "Rolling Shutter Correction", 0., -100., 100.)]),
    g("fx.glue", "Glue Gun", GEN, &[pt("pos", "Brush Position", 0.5, 0.5), n("width", "Stroke Width", 80., 1., 2000.), pc("density", "Density", 60., 0., 100.), n("span", "Time Span (sec)", 2., 0.01, 60.), pc("wobble", "Wobble", 0., 0., 100.), pc("height", "Height", 60., 0., 400.), pc("reflect", "Reflection", 25., 0., 100.), pc("specular", "Specular", 70., 0., 200.), an("light_dir", "Light Direction", -45.), pc("light_h", "Light Height", 60., 0., 100.), ck("paint", "Composite On Original", false)]),
    g("fx.threads", "Threads", GEN, &[n("width", "Width", 40., 2., 1000.), n("height", "Height", 40., 2., 1000.), n("overlap", "Overlaps", 1., 1., 10.), an("angle", "Direction", 45.), pt("center", "Center", 0.5, 0.5), pc("coverage", "Coverage", 85., 1., 100.), pc("shadow", "Shadowing", 60., 0., 100.), pc("texture", "Texture", 30., 0., 100.)]),
    g("fx.vegas", "Vegas", GEN, &[ch("stroke", "Stroke", 0, &["Image Contours", "Mask/Path"]), ch("mask", "Path", 0, &["All Masks", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6"]), ly("layer", "Input Layer"), ch("channel", "Channel", 0, &["Intensity", "Alpha", "Red", "Green", "Blue"]), pc("thresh", "Threshold", 50., 0., 100.), n("preblur", "Pre-Blur", 2., 0., 100.), ck("invert", "Invert Input", false), ck("all", "All Contours", true), n("segments", "Segments", 8., 1., 200.), pc("length", "Length", 60., 0., 100.), ch("dist", "Segment Distribution", 1, &["Bunched", "Even"]), an("rotation", "Rotation", 0.), ck("random", "Random Phase", false), ch("mode", "Blend Mode", 1, &["Transparent", "Over", "Under", "Stencil"]), co("color", "Color", 1., 0.9, 0.2), n("width", "Width", 6., 0.5, 400.), pc("hard", "Hardness", 45., 0., 100.), pc("start", "Start Opacity", 0., 0., 100.), pc("mid", "Mid-point Opacity", 100., 0., 100.), n("midpos", "Mid-point Position", 0.9, 0.01, 0.99), pc("end", "End Opacity", 100., 0., 100.)]),
    g("fx.innerkey", "Inner/Outer Key", KEY, &[ch("fg", "Foreground (Inside)", 1, &["None", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6", "Mask 7", "Mask 8"]), ch("bg", "Background (Outside)", 2, &["None", "Mask 1", "Mask 2", "Mask 3", "Mask 4", "Mask 5", "Mask 6", "Mask 7", "Mask 8"]), n("single", "Single Mask Highlight Radius", 12., 1., 400.), pc("thin", "Edge Thin", 0., -100., 100.), n("feather", "Edge Feather", 0., 0., 100.), pc("thresh", "Edge Threshold", 5., 0., 45.), ck("invert", "Invert Extraction", false), pc("blend", "Blend With Original", 0., 0., 100.)]),
    g("fx.keyclean", "Key Cleaner", KEY, &[n("radius", "Additional Edge Radius", 6., 0., 100.), ck("chatter", "Reduce Chatter", false), pc("contrast", "Alpha Contrast", 30., 0., 200.), pc("strength", "Strength", 100., 0., 100.)]),
    g("fx.matchgrain", "Match Grain", NOI, &[ly("layer", "Noise Source Layer"), n("intensity", "Intensity", 1., 0., 10.), n("size", "Size", 1., 0.3, 20.), pc("sat", "Saturation", 60., 0., 100.), ck("animate", "Animate Smoothly", true), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.carddance", "Card Dance", SIM, &[n("rows", "Rows", 9., 1., 200.), n("cols", "Columns", 12., 1., 200.), ly("back", "Back Layer"), ly("g1", "Gradient Layer 1"), ly("g2", "Gradient Layer 2"), ch("px_src", "X Position: Source", 0, &["None", "Intensity 1", "Red 1", "Green 1", "Blue 1", "Alpha 1", "Intensity 2", "Red 2", "Green 2", "Blue 2", "Alpha 2"]), n("px_mul", "X Position: Multiplier", 1., -10., 10.), n("px_off", "X Position: Offset", 0., -10., 10.), ch("py_src", "Y Position: Source", 0, &["None", "Intensity 1", "Red 1", "Green 1", "Blue 1", "Alpha 1", "Intensity 2", "Red 2", "Green 2", "Blue 2", "Alpha 2"]), n("py_mul", "Y Position: Multiplier", 1., -10., 10.), n("py_off", "Y Position: Offset", 0., -10., 10.), ch("pz_src", "Z Position: Source", 0, &["None", "Intensity 1", "Red 1", "Green 1", "Blue 1", "Alpha 1", "Intensity 2", "Red 2", "Green 2", "Blue 2", "Alpha 2"]), n("pz_mul", "Z Position: Multiplier", 1., -10., 10.), n("pz_off", "Z Position: Offset", 0., -10., 10.), ch("rx_src", "X Rotation: Source", 0, &["None", "Intensity 1", "Red 1", "Green 1", "Blue 1", "Alpha 1", "Intensity 2", "Red 2", "Green 2", "Blue 2", "Alpha 2"]), n("rx_mul", "X Rotation: Multiplier", 1., -10., 10.), n("rx_off", "X Rotation: Offset", 0., -10., 10.), ch("ry_src", "Y Rotation: Source", 0, &["None", "Intensity 1", "Red 1", "Green 1", "Blue 1", "Alpha 1", "Intensity 2", "Red 2", "Green 2", "Blue 2", "Alpha 2"]), n("ry_mul", "Y Rotation: Multiplier", 1., -10., 10.), n("ry_off", "Y Rotation: Offset", 0., -10., 10.), ch("rz_src", "Z Rotation: Source", 0, &["None", "Intensity 1", "Red 1", "Green 1", "Blue 1", "Alpha 1", "Intensity 2", "Red 2", "Green 2", "Blue 2", "Alpha 2"]), n("rz_mul", "Z Rotation: Multiplier", 1., -10., 10.), n("rz_off", "Z Rotation: Offset", 0., -10., 10.), ch("sx_src", "X Scale: Source", 0, &["None", "Intensity 1", "Red 1", "Green 1", "Blue 1", "Alpha 1", "Intensity 2", "Red 2", "Green 2", "Blue 2", "Alpha 2"]), n("sx_mul", "X Scale: Multiplier", 0., -10., 10.), n("sx_off", "X Scale: Offset", 1., -10., 10.), ch("sy_src", "Y Scale: Source", 0, &["None", "Intensity 1", "Red 1", "Green 1", "Blue 1", "Alpha 1", "Intensity 2", "Red 2", "Green 2", "Blue 2", "Alpha 2"]), n("sy_mul", "Y Scale: Multiplier", 0., -10., 10.), n("sy_off", "Y Scale: Offset", 1., -10., 10.), an("cam_x", "Camera X Rotation", 0.), an("cam_y", "Camera Y Rotation", 0.), an("cam_z", "Camera Z Rotation", 0.), n("cam_dist", "Camera Distance", 1., 0.05, 20.), pc("shade", "Shading", 30., 0., 100.)]),
    g("fx.bubbles", "Bubbles", SIM, &[n("amount", "Bubble Amount", 200., 0., 4000.), n("speed", "Bubble Speed", 1., -20., 20.), n("wobble_amp", "Wobble Amplitude", 10., 0., 500.), n("wobble_freq", "Wobble Frequency", 1., 0., 20.), n("size", "Bubble Size", 14., 1., 400.), ck("reflect", "Color Follows Position", false), ch("shading", "Shading Type", 0, &["Soap", "Water", "Solid", "Iridescent"]), ck("source", "Composite With Original", false), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.foam", "Foam", SIM, &[pt("pos", "Producer Point", 0.5, 0.9), n("prod_x", "Producer X Size", 40., 0., 4000.), n("prod_y", "Producer Y Size", 20., 0., 4000.), n("rate", "Production Rate (per sec)", 30., 0.1, 400.), n("size", "Size", 60., 1., 1000.), pc("size_var", "Size Variance", 50., 0., 100.), n("life", "Lifespan (sec)", 5., 0.1, 120.), n("grow", "Bubble Growth Speed", 1., 0.01, 20.), pc("pop", "Strength", 50., 0., 100.), n("speed", "Initial Speed", 4., 0., 200.), an("dir", "Initial Direction", 0.), n("wind", "Wind Speed", 1., 0., 200.), an("wind_dir", "Wind Direction", 0.), n("turb", "Turbulence", 1., 0., 50.), pc("wobble", "Wobble Amount", 20., 0., 200.), n("repel", "Repulsion", 1., 0., 10.), n("visc", "Viscosity", 0.5, 0.01, 10.), ch("texture", "Bubble Texture", 0, &["Default Bubble", "Water Beads", "Solid Ball", "Spirit Bubble", "Texture Layer"]), ly("layer", "Bubble Texture Layer"), co("color", "Color", 0.85, 0.95, 1.), ck("source", "Composite With Original", true), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.mercury", "Liquid Mercury", SIM, &[pt("pos", "Producer", 0.5, 0.4), pc("radius_x", "Radius X", 5., 0., 200.), pc("radius_y", "Radius Y", 5., 0., 200.), an("direction", "Direction", 0.), n("velocity", "Velocity", 1., -20., 20.), n("rate", "Birth Rate", 1., 0.1, 60.), n("life", "Longevity (sec)", 2., 0.1, 30.), n("gravity", "Gravity", 1., -50., 50.), n("resist", "Resistance", 0., 0., 20.), ch("anim", "Animation", 0, &["Explosive", "Fire", "Twirl", "Direction"]), pc("influence", "Blob Influence", 100., 5., 400.), n("birth", "Blob Birth Size", 0.5, 0., 5.), n("death", "Blob Death Size", 0.2, 0., 5.), an("light_dir", "Light Direction", -45.), pc("light_h", "Light Height", 60., 0., 100.), pc("specular", "Specular", 80., 0., 200.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.hair", "Hair", SIM, &[n("length", "Length", 30., 1., 600.), n("thick", "Thickness", 1.5, 0.2, 40.), n("weight", "Weight", 0.5, -5., 5.), pc("density", "Density", 100., 0., 400.), ch("map", "Hairfall Map", 0, &["Lightness", "Alpha", "Red", "Green", "Blue"]), n("map_soft", "Map Softness", 10., 0., 200.), pc("falloff", "Tip Falloff", 80., 0., 100.), ck("inherit", "Hair Color From Layer", true), co("color", "Color", 0.45, 0.28, 0.15), pc("opacity", "Opacity", 100., 0., 100.), an("light_dir", "Light Direction", -45.), pc("light_h", "Light Height", 60., 0., 100.), ck("source", "Composite With Original", true), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.waveworld", "Wave World", SIM, &[ch("view", "View", 0, &["Height Map", "Lit Water"]), n("bright", "Brightness", 0.5, 0., 1.), n("contrast", "Contrast", 1., 0., 10.), n("speed", "Wave Speed", 0.5, 0.01, 10.), n("damp", "Damping", 0.3, 0., 10.), ck("reflect", "Reflect Edges", false), pt("p1", "Producer 1: Position", 0.5, 0.5), n("size1", "Producer 1: Size", 0.01, 0., 1.), n("amp1", "Producer 1: Amplitude", 0.5, 0., 5.), n("freq1", "Producer 1: Frequency", 1., 0.01, 15.), an("phase1", "Producer 1: Phase", 0.), pt("p2", "Producer 2: Position", 0.25, 0.5), n("size2", "Producer 2: Size", 0.01, 0., 1.), n("amp2", "Producer 2: Amplitude", 0., 0., 5.), n("freq2", "Producer 2: Frequency", 1., 0.01, 15.), an("phase2", "Producer 2: Phase", 0.), an("light_dir", "Light Direction", -45.), pc("light_h", "Light Height", 60., 0., 100.)]),
    g("fx.smoothie", "Color Smoothie", STY, &[ly("layer", "Flow Layer"), ch("prop", "Property", 4, &["Red", "Green", "Blue", "Alpha", "Luminance", "Lightness"]), n("soft", "Smoothness", 20., 0., 400.), pt("a", "Sample A", 0.1, 0.5), pt("b", "Sample B", 0.9, 0.5), an("phase", "Phase", 0.), ch("loop", "Color Loop", 0, &["ABA", "AB"])]),
    g("fx.warpo", "WarpoMatic", TRA, &[pc("done", "Completion", 50., 0., 100.), ly("layer", "Layer To Reveal"), ch("reactor", "Reactor", 0, &["Brightness", "Contrast Differences", "Local Layer", "Reveal Layer"]), n("smooth", "Smoothness", 10., 0., 200.), n("amount", "Warp Amount", 50., -1000., 1000.), ch("dir", "Warp Direction", 0, &["Joint", "Opposing", "Twisting"]), pc("span", "Blend Span", 50., 1., 100.)]),
    // --- Immersive Video ---
    g("fx.vr_blur", "VR Blur", VRV, &[ch("frame", "Frame Layout", 0, &["Monoscopic", "Stereoscopic - Over/Under", "Stereoscopic - Side by Side"]), n("amount", "Blurriness", 20., 0., 500.)]),
    g("fx.vr_chroma", "VR Chromatic Aberrations", VRV, &[ch("frame", "Frame Layout", 0, &["Monoscopic", "Stereoscopic - Over/Under", "Stereoscopic - Side by Side"]), pt("center", "Point of Interest", 0.5, 0.5), n("r", "Chromatic Aberration (Red)", 20., -500., 500.), n("g", "Chromatic Aberration (Green)", 0., -500., 500.), n("b", "Chromatic Aberration (Blue)", -20., -500., 500.), pc("falloff", "Falloff Distance", 50., 1., 100.), ck("invert", "Falloff Invert", false)]),
    g("fx.vr_grad", "VR Color Gradients", VRV, &[ch("frame", "Frame Layout", 0, &["Monoscopic", "Stereoscopic - Over/Under", "Stereoscopic - Side by Side"]), ch("count", "Number of Points", 2, &["2", "3", "4", "5"]), pc("blend", "Gradient Blend", 70., 0., 100.), pt("p1", "Point 1", 0.15, 0.3), co("c1", "Color 1", 0.95, 0.3, 0.4), pt("p2", "Point 2", 0.6, 0.25), co("c2", "Color 2", 0.3, 0.55, 1.), pt("p3", "Point 3", 0.4, 0.75), co("c3", "Color 3", 1., 0.8, 0.3), pt("p4", "Point 4", 0.85, 0.7), co("c4", "Color 4", 0.35, 0.9, 0.6), pt("p5", "Point 5", 0.5, 0.5), co("c5", "Color 5", 0.8, 0.4, 0.95), ch("mode", "Blending Mode", 0, &["Normal", "Add", "Multiply", "Screen", "Overlay", "Soft Light"]), pc("opacity", "Opacity", 100., 0., 100.)]),
    g("fx.vr_convert", "VR Converter", VRV, &[ch("input", "Input", 0, &["Equirectangular", "Cube-Map 4:3", "Cube-Map 6:1", "Fulldome", "Sphere Map"]), ch("output", "Output", 1, &["Equirectangular", "Cube-Map 4:3", "Cube-Map 6:1", "Fulldome", "Sphere Map"]), an("tilt", "Tilt (X)", 0.), an("pan", "Pan (Y)", 0.), an("roll", "Roll (Z)", 0.)]),
    g("fx.vr_denoise", "VR De-Noise", VRV, &[ch("frame", "Frame Layout", 0, &["Monoscopic", "Stereoscopic - Over/Under", "Stereoscopic - Side by Side"]), n("amount", "Noise Radius", 2., 0., 6.), pc("thresh", "Noise Level", 20., 0., 100.)]),
    g("fx.vr_glitch", "VR Digital Glitch", VRV, &[ch("frame", "Frame Layout", 0, &["Monoscopic", "Stereoscopic - Over/Under", "Stereoscopic - Side by Side"]), pc("amount", "Master Amplitude", 40., 0., 100.), n("rate", "Changes Per Second", 8., 0.1, 60.), pc("bw", "Block Width", 20., 0., 100.), pc("bh", "Block Height", 15., 0., 100.), pc("color", "Color Distortion", 40., 0., 100.), pc("scan", "Scan Lines", 20., 0., 100.), n("seed", "Random Seed", 0., 0., 1000.)]),
    g("fx.vr_noise", "VR Fractal Noise", VRV, &[ch("frame", "Frame Layout", 0, &["Monoscopic", "Stereoscopic - Over/Under", "Stereoscopic - Side by Side"]), ch("type", "Fractal Type", 0, &["Basic", "Turbulent"]), n("contrast", "Contrast", 100., 0., 500.), n("bright", "Brightness", 0., -200., 200.), ck("invert", "Invert", false), n("scale", "Scale", 100., 2., 2000.), n("complex", "Complexity", 5., 1., 10.), an("evolution", "Evolution", 0.), an("tilt", "Tilt (X)", 0.), an("pan", "Pan (Y)", 0.), an("roll", "Roll (Z)", 0.), n("seed", "Random Seed", 0., 0., 1000.), ch("mode", "Blending Mode", 0, &["Normal", "Add", "Multiply", "Screen", "Overlay", "Soft Light"]), pc("opacity", "Opacity", 100., 0., 100.)]),
    g("fx.vr_glow", "VR Glow", VRV, &[ch("frame", "Frame Layout", 0, &["Monoscopic", "Stereoscopic - Over/Under", "Stereoscopic - Side by Side"]), pc("thresh", "Luma Threshold", 60., 0., 100.), n("radius", "Glow Radius", 40., 0., 800.), n("bright", "Glow Brightness", 1., 0., 10.), pc("sat", "Glow Saturation", 100., 0., 300.), ck("tint", "Use Tint Color", false), co("color", "Tint Color", 1., 0.8, 0.5)]),
    g("fx.vr_tosphere", "VR Plane to Sphere", VRV, &[pc("scale", "Scale", 100., 1., 1000.), pc("feather", "Feather", 0., 0., 100.), an("tilt", "Tilt (X)", 0.), an("pan", "Pan (Y)", 0.), an("roll", "Roll (Z)", 0.)]),
    g("fx.vr_rotate", "VR Rotate Sphere", VRV, &[ch("frame", "Frame Layout", 0, &["Monoscopic", "Stereoscopic - Over/Under", "Stereoscopic - Side by Side"]), an("tilt", "Tilt (X)", 0.), an("pan", "Pan (Y)", 0.), an("roll", "Roll (Z)", 0.), ck("invert", "Invert Rotation", false)]),
    g("fx.vr_sharpen", "VR Sharpen", VRV, &[ch("frame", "Frame Layout", 0, &["Monoscopic", "Stereoscopic - Over/Under", "Stereoscopic - Side by Side"]), n("amount", "Sharpen Amount", 50., 0., 500.)]),
    g("fx.vr_toflat", "VR Sphere to Plane", VRV, &[n("fov", "Field of View", 90., 5., 170.), an("tilt", "Tilt (X)", 0.), an("pan", "Pan (Y)", 0.), an("roll", "Roll (Z)", 0.)]),
    g("fx.paint", "Paint", GEN, &[ck("trans", "Paint on Transparent", false)]),
    g("paint.stroke", "Brush", "Paint", &[path("path", "Path"), ch("mode", "Type", 0, &["Brush", "Eraser", "Clone Stamp"]), pc("start", "Start", 0., 0., 100.), pc("end", "End", 100., 0., 100.), co("color", "Color", 1., 1., 1.), n("size", "Diameter", 20., 0.5, 4000.), pc("hard", "Hardness", 80., 0., 100.), pc("opacity", "Opacity", 100., 0., 100.), xy("offset", "Source Offset", -100., 0.), n("shift", "Source Shift (s)", 0., -1e5, 1e5), ck("lock", "Lock Source", false), xy("position", "Position", 0., 0.), pc("scale", "Scale", 100., 0., 10000.), an("rotation", "Rotation", 0.), n("from", "From (sec)", -1e5, -1e5, 1e5), n("dur", "Duration (sec)", 0., 0., 1e5)]),
    g("fx.slider", "Slider Control", CTL, &[n("slider", "Slider", 0., -BIG, BIG)]),
    g("fx.angle", "Angle Control", CTL, &[an("angle", "Angle", 0.)]),
    g("fx.checkbox", "Checkbox Control", CTL, &[ck("checkbox", "Checkbox", false)]),
    g("fx.color", "Color Control", CTL, &[co("color", "Color", 1., 0.3, 0.2)]),
    g("fx.point", "Point Control", CTL, &[pt("point", "Point", 0.5, 0.5)]),
    g("fx.layerctl", "Layer Control", CTL, &[ly("layer", "Layer")]),
];

/// Seluruh grup bawaan.
pub fn all() -> impl Iterator<Item = &'static GSpec> {
    GROUPS.iter().chain(crate::extra::MORE)
}
fn index() -> &'static HashMap<&'static str, &'static GSpec> {
    static M: OnceLock<HashMap<&'static str, &'static GSpec>> = OnceLock::new();
    M.get_or_init(|| all().map(|g| (g.kind, g)).collect())
}
/// Efek dari plugin yang ditemukan saat aplikasi berjalan.
static PLUGINS: RwLock<Vec<&'static GSpec>> = RwLock::new(vec![]);
pub fn group_spec(kind: &str) -> Option<&'static GSpec> {
    index().get(kind).copied().or_else(|| outside(kind).then(|| PLUGINS.read().unwrap().iter().find(|g| g.kind == kind).copied()).flatten())
}
/// Kendali yang ditambahkan belakangan: dari kunci ini sampai akhir daftar. Selama semuanya bernilai bawaan, efek
/// dihitung seperti sebelumnya (termasuk di kartu grafis); selebihnya dikerjakan jalur lengkap di `fx16`.
pub const WIDE: &[(&str, &str)] = &[
    ("fx.wave", "pin"), ("fx.ripple", "conv"), ("fx.tile", "phase"), ("fx.kaleido", "mode"), ("fx.iris", "use_inner"), ("fx.mosaic", "sharp"), ("fx.balance", "keep"), ("fx.optics", "reverse"), ("fx.cylinder", "pos"), ("fx.globe", "lit"), ("fx.fill", "mask"), ("fx.roughen", "influence"), ("fx.displace", "behave"), ("fx.cells", "overflow"),
    ("fx.hue", "c_hue"), ("fx.glow", "based"), ("fx.fractal", "noise"), ("fx.turbulent", "disp"), ("fx.spectrum", "path"), ("fx.bw", "yy"), ("fx.mixer", "rc"), ("fx.brightness", "legacy"), ("fx.colorama", "grad"),
    ("fx.warpstab", "result"), ("fx.selective", "method"), ("fx.caustics", "water"), ("fx.transform", "uniform"), ("fx.shatter", "view"), ("fx.grade", "input"), ("fx.screen", "fg_sat"), ("fx.particles", "anim"),
];
pub fn wide(g: &Group) -> bool {
    let Some(w) = WIDE.iter().find(|w| w.0 == g.kind) else { return false };
    let Some(s) = group_spec(w.0) else { return false };
    // Pilihan baru pada kendali lama juga memakai jalur lengkap.
    let more = match w.0 { "fx.wave" => 5., "fx.cells" => 3., _ => f64::MAX };
    if more < f64::MAX && g.prop("type").is_some_and(|p| p.animated() || p.expr.is_some() || p.value.num() >= more) { return true }
    s.props.iter().skip_while(|p| p.key != w.1).any(|p| g.prop(p.key).is_some_and(|q| q.animated() || q.expr.is_some() || !matches!(p.def, Def::Rel(..)) && q.value != def_value(p, [1.; 2])))
}
/// Awalan jenis efek plugin.
pub const PLUGIN: &str = "fx.ofx:";
/// Efek dari luar aplikasi: plugin OpenFX atau buatan pengguna.
pub fn outside(kind: &str) -> bool {
    kind.starts_with(PLUGIN) || kind.starts_with(crate::plugin::PREFIX)
}
pub fn unregister(prefix: &str) {
    PLUGINS.write().unwrap().retain(|g| !g.kind.starts_with(prefix));
}
/// Daftarkan efek plugin; yang jenisnya sama digantikan.
pub fn register(v: Vec<GSpec>) {
    let mut p = PLUGINS.write().unwrap();
    for g in v {
        p.retain(|x| x.kind != g.kind);
        // Jumlahnya sebanyak plugin terpasang, jadi aman disimpan selama program hidup.
        p.push(Box::leak(Box::new(g)));
    }
    p.sort_by_key(|g| g.label.to_lowercase());
}
/// Kategori bawaan lalu kategori plugin yang ada.
pub fn categories() -> Vec<&'static str> {
    let mut v = CATEGORIES.to_vec();
    let mut q: Vec<&str> = PLUGINS.read().unwrap().iter().map(|g| g.cat).filter(|c| !CATEGORIES.contains(c)).collect();
    q.sort_by_key(|c| c.to_lowercase());
    q.dedup();
    v.extend(q);
    v
}
pub fn prop_spec(kind: &str, key: &str) -> Option<&'static PSpec> {
    if kind == crate::essential::KIND { return crate::essential::spec(key) }
    static XYZ: [PSpec; 3] = [n("position_x", "X Position", 0., -1e6, 1e6), n("position_y", "Y Position", 0., -1e6, 1e6), n("position_z", "Z Position", 0., -1e6, 1e6)];
    group_spec(kind)?.props.iter().find(|p| p.key == key).or_else(|| XYZ.iter().find(|p| p.key == key))
}
/// Sisi terpanjang layer dalam piksel, sama dengan batas After Effects.
pub const MAX_SIZE: f64 = 30000.;
/// Jaga nilai di dalam batas kendalinya. Ekspresi, keyframe yang melambung, dan berkas rusak
/// bisa menghasilkan angka yang tidak mungkin diketik di panel.
pub fn bounded(kind: &str, key: &str, mut v: Value) -> Value {
    const FAR: f64 = 1e7;
    let fix = |x: &mut f64, a: f64, b: f64, d: f64| if !(*x >= a && *x <= b) { *x = if x.is_nan() { d } else { x.clamp(a, b) } };
    match &mut v {
        Value::Num(x) => {
            let (a, b, d) = match prop_spec(kind, key) {
                Some(PSpec { kind: PKind::Num(a, b, _) | PKind::Percent(a, b), def: Def::N(d), .. }) => (*a, *b, *d),
                Some(PSpec { kind: PKind::Choice(c), .. }) => (0., c.len() as f64 - 1., 0.),
                Some(PSpec { kind: PKind::Layer, .. }) => (0., 9e15, 0.),
                _ => (-FAR, FAR, 0.),
            };
            fix(x, a, b, d);
        }
        Value::V2(c) => {
            let m = if matches!(prop_spec(kind, key), Some(PSpec { kind: PKind::Size, .. })) { MAX_SIZE } else { FAR };
            c.iter_mut().for_each(|x| fix(x, -m, m, 0.))
        }
        Value::V3(c) => c.iter_mut().for_each(|x| fix(x, -FAR, FAR, 0.)),
        Value::Color(c) => c.iter_mut().enumerate().for_each(|(i, x)| fix(x, 0., if i == 3 { 1. } else { 1000. }, 0.)),
        _ => {}
    }
    v
}
/// Betulkan properti yang jenis nilainya keliru atau waktunya mustahil (berkas proyek rusak).
pub fn repair(g: &mut Group, size: [f64; 2]) {
    let kind = g.kind.clone();
    fn path(v: &mut Value) {
        if let Value::Path(p) = v {
            for q in &mut p.pts { for x in q.p.iter_mut().chain(&mut q.i).chain(&mut q.o) { if !(x.abs() <= 1e7) { *x = if x.is_nan() { 0. } else { x.clamp(-1e7, 1e7) } } } }
        }
    }
    for it in &mut g.items {
        match it {
            Node::Group(c) => repair(c, size),
            Node::Prop(p) => {
                if let Some(s) = prop_spec(&kind, &p.key) {
                    let d = def_value(s, size);
                    // V2 dan V3 saling menggantikan antara layer 2D dan 3D.
                    let same = |v: &Value| std::mem::discriminant(v) == std::mem::discriminant(&d) || matches!((v, &d), (Value::V2(_) | Value::V3(_), Value::V2(_) | Value::V3(_)));
                    if !same(&p.value) { p.value = d.clone() }
                    p.keys.retain(|k| same(&k.v));
                }
                p.keys.retain(|k| k.t.abs() <= 1e6);
                path(&mut p.value);
                p.keys.iter_mut().for_each(|k| path(&mut k.v));
            }
        }
    }
}
/// Semua efek yang tersedia.
pub fn effects() -> impl Iterator<Item = &'static GSpec> {
    let p = PLUGINS.read().unwrap().clone();
    all().filter(|g| g.kind.starts_with("fx.") && g.kind != "fx.styles").chain(p)
}

/// Kata lain yang biasa dipakai orang untuk mencari efek ini.
pub fn aliases(kind: &str) -> &'static str {
    match kind {
        "fx.symbols" => "ascii huruf teks simbol karakter matrix",
        "fx.holo" => "hologram holomatrix fiksi ilmiah sci-fi proyeksi",
        "fx.hud" => "antarmuka progress bar loading radar bidikan progresso sci-fi",
        "fx.lightwrap" => "supercomp rembesan cahaya tepi composite menyatu",
        "fx.clone" => "spot clone tracker hapus noda tambal stempel stamp",
        "fx.unmult" => "hitam tembus hilangkan hitam alpha remove black",
        "fx.muzzle" => "tembakan pistol senjata api kilat",
        "fx.input" => "log slog s-log vlog clog hlg aces film kamera color space konversi",
        "fx.swarm" => "flock boids kawanan burung ikan trapcode tao",
        "fx.reflect3d" => "pantulan cermin raytrace reflection element 3d",
        "fx.formula" => "rumus kode shader pixel bender expression pixel plugin",
        "fx.gradexp" => "gradien langit nd filter",
        "fx.spotexp" => "terang lokal vignette",
        "fx.shadhigh" => "bayangan sorotan",
        "fx.diffusion" => "promist diffusion lembut glow",
        "fx.edgesoft" => "tepi buram",
        "fx.tiltshift" => "miniatur lens",
        "fx.haze" => "kabut flare veiling",
        "fx.anastreak" => "anamorphic flare garis biru",
        "fx.shutter" => "rana smear",
        "fx.twotone" => "mojo teal orange",
        "fx.wheels" => "color wheel colorista lift gamma gain roda warna 3 way",
        "fx.duotone" => "dua warna",
        "fx.scurve" => "kurva s curve film stock kontras",
        "fx.photofilter" => "warming cooling gel",
        "fx.halation" => "kodak merah pinggir film",
        "fx.bleach" => "bleach bypass",
        "fx.strip" => "technicolor two strip three strip",
        "fx.net" => "telecine stocking",
        "fx.selective" => "cosmo hsl sekunder",
        "fx.caustics" => "air kolam cahaya",
        "fx.starfield" => "bintang luar angkasa",
        "fx.aurora" => "cahaya utara",
        "fx.sparkles" => "kilau glitter",
        "fx.grunge" => "kotor noda debu",
        "fx.sky" => "awan clouds langit",
        "fx.bokehlights" => "bokeh lampu buram rack defocus",
        "fx.flashbulbs" => "kamera blitz",
        "fx.spotbeam" => "lampu sorot",
        "fx.fire" => "api",
        "fx.plasma" => "garis warna",
        "fx.sketch" => "pensil gambar tangan",
        "fx.etch" => "ukiran uang kertas",
        "fx.oil" => "cat minyak lukisan",
        "fx.cartoon" => "kartun komik",
        "fx.zebra" => "zebrafy",
        "fx.jpegdmg" => "glitch blok kompresi",
        "fx.mosh" => "datamosh",
        "fx.bandpass" => "detail frekuensi",
        "fx.prism" => "kaleidoskop prisma",
        "fx.stones" => "mozaik batu",
        "fx.filmdamage" => "film rusak goresan debu lama",
        "fx.solarize" => "negatif sebagian",
        "fx.relief" => "timbul kaca emboss",
        "fx.specglow" => "glow pelangi",
        "fx.darkglow" => "glow gelap",
        "fx.droplets" => "hujan tetes kaca",
        "fx.infzoom" => "zoom tanpa henti droste",
        "fx.parallax" => "geser strip",
        "fx.magnify" => "kaca pembesar",
        "fx.floor" => "pantulan lantai mirror",
        "fx.pageturn" => "balik halaman buku",
        "fx.globe" => "bola dunia",
        "fx.card3d" => "putar 3d kartu",
        "fx.patwipe" => "transisi pola",
        "fx.fxdissolve" => "transisi blur glow",
        "fx.strobe" => "kedip lampu",
        "fx.stroke3d" => "trapcode 3d stroke garis",
        "fx.surface" => "trapcode mir form permukaan",
        "fx.lux" => "trapcode lux lampu volumetrik",
        "fx.horizon" => "trapcode horizon langit panorama 360",
        "fx.screen" => "keylight chroma green screen blue screen keyer hair rambut layar hijau",
        "fx.chroma" => "green screen layar hijau",
        "fx.planar" => "mocha planar corner pin stabilizer",
        "fx.cafill" => "hapus objek object removal inpaint lubang isi latar clean plate",
        "fx.ocio" => "opencolorio aces acescg colorspace ruang warna exr",
        "fx.aimatte" => "ai hapus latar background removal matting potong orang subject",
        "fx.roto" => "rotobrush seleksi kuas rotoscope",
        "fx.puppet" => "boneka pin tool",
        "fx.grade" => "lumetri color grading warna look lut hsl",
        "fx.degrain" => "denoise bintik noise reduction",
        "fx.shatter" => "pecah kaca ledak",
        "fx.lightning" => "petir kilat listrik",
        "fx.mesh" => "warp lengkung liquify",
        "fx.cards" => "kartu balik flip",
        "fx.a_reverb" => "gema ruang echo",
        "fx.a_delay" => "gema echo",
        "fx.a_eq" => "equalizer bass treble ekualiser",
        "fx.emitter" => "particular partikel api asap salju percik particle emitter kembang api",
        "fx.flares" => "optical lens flare kilau matahari anamorphic lensa",
        "fx.retimer" => "twixtor slow motion lambat cepat optical flow speed ramp",
        "fx.starglow" => "starglow kilau bintang cahaya",
        "fx.edgerays" => "shine sinar rays volumetric god rays",
        "fx.spectral" => "chromatic aberration pelangi prisma warp",
        "fx.leak" => "bocoran cahaya film",
        "fx.lighttrans" => "flash burn kilat transisi dissolve",
        "fx.skin" => "beauty kulit wajah haluskan retouch",
        "fx.replicate" => "element 3d array duplikat susun salin cloner",
        "fx.deform" => "element 3d puntir pecah ledak twist bend",
        "fx.stack" => "looks builder magic bullet look rantai efek susun tumpuk designer",
        "fx.ao" => "element 3d bayangan celah ambient occlusion ssao",
        "fx.part" => "element 3d bagian grup animasi model part",
        "fx.environ" => "element 3d hdri pantulan refleksi environment map",
        "fx.deepglow" => "cahaya pendar bloom",
        "fx.energy" => "saber lightsaber neon pedang laser listrik",
        "fx.pixelsort" => "urut piksel",
        "fx.dither" => "retro gameboy pixel art 8bit",
        "fx.lowpoly" => "triangle segitiga poligon geometric",
        "fx.quadmosaic" => "quadtree kotak",
        "fx.contour" => "topografi garis peta",
        "fx.blockglitch" => "data swap rusak datamosh",
        "fx.twitch" => "hentak beat jitter goyang",
        "fx.film" => "lumetri looks sinematik cinematic lut stock",
        "fx.clarity" => "kabut tajam contrast haze",
        "fx.match" => "samakan warna",
        "fx.deflicker" => "kedip lampu timelapse",
        "fx.lens" => "bokeh lens blur fokus diopter",
        "fx.vmblur" => "rsmb optical flow gerak",
        "fx.heat" => "panas api udara distortion",
        "fx.slit" => "slitscan slit scan time bend waktu",
        "fx.loop" => "ulang mulus",
        "fx.nodes" => "plexus titik garis jaringan",
        "fx.wavelines" => "gelombang signal modulation joy",
        "fx.nebula" => "aura awan luar angkasa galaksi",
        "fx.slime" => "physarum jamur lendir organik",
        "fx.form" => "partikel titik wave grid",
        "fx.freegrad" => "mesh gradient gradasi",
        "fx.chart" => "grafik data infografis batang",
        "fx.motiontrans" => "whip pan zoom transisi",
        "fx.softshadow" => "bayangan studio",
        "fx.slice" => "potong iris hacksaw",
        "fx.camtrack" => "lacak kamera matchmove",
        _ => "",
    }
}
/// Apakah efek cocok dengan kata cari (huruf kecil).
pub fn matches(e: &GSpec, q: &str) -> bool {
    e.label.to_lowercase().contains(q) || e.cat.to_lowercase().contains(q) || (q.len() > 2 && aliases(e.kind).contains(q))
}
fn def_value(s: &PSpec, size: [f64; 2]) -> Value {
    match s.def {
        Def::N(v) => Value::Num(v),
        Def::P2(x, y) => Value::V2([x, y]),
        Def::P3(x, y, z) => Value::V3([x, y, z]),
        Def::Rel(x, y) => Value::V2([x * size[0], y * size[1]]),
        Def::C(r, g, b) => Value::Color([r, g, b, 1.]),
        Def::C4(r, g, b, a) => Value::Color([r, g, b, a]),
        Def::T(t) => Value::Text(t.into()),
        Def::Curve => Value::Curve(vec![[0., 0.], [1., 1.]]),
        Def::Flat => Value::Curve(vec![[0., 0.5], [1., 0.5]]),
        Def::Path => Value::Path(BPath::default()),
        Def::Data => Value::Data(crate::data::Blob::new(Default::default())),
    }
}

/// Buat grup baru dengan nilai bawaan. `size` = ukuran layer, untuk titik relatif.
pub fn new_group(kind: &str, size: [f64; 2]) -> Group {
    let s = group_spec(kind).unwrap_or_else(|| panic!("grup tidak dikenal: {kind}"));
    let mut g = Group { uid: next_id(), kind: kind.into(), name: s.label.into(), enabled: true, items: vec![] };
    for p in s.props {
        g.items.push(Node::Prop(Prop::new(next_id(), p.key, def_value(p, size))));
    }
    if kind.starts_with(crate::plugin::PREFIX) { crate::plugin::fill(&mut g) }
    g
}

/// Tambahkan properti yang belum ada (berkas proyek dari versi lama).
pub fn migrate(g: &mut Group, size: [f64; 2]) {
    if let Some(s) = group_spec(&g.kind) {
        for (i, p) in s.props.iter().enumerate() {
            if g.prop(p.key).is_none() {
                let at = i.min(g.items.len());
                g.items.insert(at, Node::Prop(Prop::new(next_id(), p.key, def_value(p, size))));
            }
        }
    }
    for it in &mut g.items {
        if let Node::Group(c) = it {
            migrate(c, size);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds_and_keys_are_unique() {
        assert_eq!(index().len(), all().count());
        for g in all() {
            let mut k: Vec<_> = g.props.iter().map(|p| p.key).collect();
            k.sort();
            k.dedup();
            assert_eq!(k.len(), g.props.len(), "{}", g.kind);
        }
        for e in effects() {
            assert!(CATEGORIES.contains(&e.cat), "{}", e.kind);
        }
    }
    #[test]
    fn migrate_restores_missing_props() {
        let mut g = new_group("fx.glow", [100., 100.]);
        g.items.remove(1);
        migrate(&mut g, [100., 100.]);
        assert_eq!(g.items.len(), group_spec("fx.glow").unwrap().props.len());
        assert!(g.prop("radius").is_some());
    }
}
