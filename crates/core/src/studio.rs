//! Bahan untuk Flare Designer dan Effect Stack: elemen yang bisa disusun dan resep awalnya.
use crate::model::{Group, Node};
use crate::registry::new_group;
use crate::value::Value;

/// Elemen flare yang bisa ditambahkan.
pub const FLARE: &[&str] = &["flare.glow", "flare.streak", "flare.rays", "flare.spark", "flare.ring", "flare.hoop", "flare.ghosts", "flare.iris", "flare.glint", "flare.spikes", "flare.shimmer", "flare.caustic", "flare.orbs", "flare.image"];

/// Laci alat look: kelompok dan urutan pasangnya di rantai (cahaya masuk → lensa → film → pascaproduksi).
pub const TOOLS: &[(&str, u32, &[&str])] = &[
    ("Input", 0, &["fx.input", "fx.degrain", "fx.deflicker"]),
    ("Selective", 1, &["fx.exposure", "fx.brightness", "fx.shadhigh", "fx.gradexp", "fx.spotexp", "fx.skin", "fx.selective", "fx.colorrange"]),
    ("Camera", 2, &["fx.diffusion", "fx.starglow", "fx.rgbsplit", "fx.vignette", "fx.optics", "fx.edgesoft", "fx.tiltshift", "fx.haze", "fx.anastreak", "fx.shutter", "fx.lens", "fx.bokeh"]),
    ("Film", 3, &["fx.film", "fx.halation", "fx.bleach", "fx.strip", "fx.net", "fx.scurve", "fx.grain", "fx.filmdamage", "fx.leak"]),
    ("Color", 4, &["fx.grade", "fx.wheels", "fx.clarity", "fx.hue", "fx.twotone", "fx.lut", "fx.curves", "fx.mixer", "fx.photofilter", "fx.duotone", "fx.tritone", "fx.bw", "fx.vibrance", "fx.temperature", "fx.levels", "fx.unsharp"]),
];
/// Tempat bawaan sebuah alat di rantai; efek lain selalu di ujung.
pub fn rank(kind: &str) -> u32 {
    TOOLS.iter().find(|t| t.2.contains(&kind)).map_or(9, |t| t.1)
}

/// Cahaya, pita (jumlah, panjang, tebal, sudut), sinar, cincin, hantu, sisi iris, pelangi, warna.
struct Rig {
    glow: f64,
    streaks: (f64, f64, f64, f64),
    rays: (f64, f64),
    ring: f64,
    ghosts: (f64, f64),
    blades: f64,
    chroma: f64,
    tint: [[f64; 3]; 3],
}
const RIGS: [Rig; 10] = [
    Rig { glow: 1., streaks: (0., 0., 0., 0.), rays: (90., 0.5), ring: 0.35, ghosts: (12., 1.), blades: 6., chroma: 0.5, tint: [[1., 0.85, 0.6], [1., 0.55, 0.3], [0.4, 0.75, 1.]] },
    Rig { glow: 0.7, streaks: (1., 1.5, 0.0022, 0.), rays: (30., 0.18), ring: 0.05, ghosts: (9., 0.7), blades: 0., chroma: 0.35, tint: [[0.65, 0.82, 1.], [0.2, 0.45, 1.], [0.3, 0.6, 1.]] },
    Rig { glow: 1.1, streaks: (6., 0.35, 0.003, 15.), rays: (160., 0.75), ring: 0.5, ghosts: (16., 1.1), blades: 6., chroma: 0.8, tint: [[1., 0.92, 0.8], [1., 0.75, 0.5], [0.6, 0.9, 0.7]] },
    Rig { glow: 0.8, streaks: (3., 0.6, 0.0016, 0.), rays: (24., 0.3), ring: 0.2, ghosts: (7., 0.8), blades: 8., chroma: 0.6, tint: [[0.8, 0.95, 1.], [0.2, 0.8, 0.9], [0.9, 0.3, 0.8]] },
    Rig { glow: 1.4, streaks: (0., 0., 0., 0.), rays: (50., 0.25), ring: 0.15, ghosts: (5., 0.5), blades: 0., chroma: 0.2, tint: [[1., 0.7, 0.35], [1., 0.4, 0.12], [1., 0.6, 0.3]] },
    Rig { glow: 0.5, streaks: (4., 0.5, 0.0025, 45.), rays: (12., 0.5), ring: 0., ghosts: (0., 0.), blades: 4., chroma: 0.3, tint: [[1., 1., 1.], [0.7, 0.85, 1.], [1., 1., 1.]] },
    Rig { glow: 0.9, streaks: (2., 1.2, 0.0018, 0.), rays: (220., 0.9), ring: 0.8, ghosts: (20., 0.9), blades: 7., chroma: 1., tint: [[1., 0.95, 1.], [0.75, 0.5, 1.], [0.5, 1., 0.9]] },
    Rig { glow: 1.2, streaks: (0., 0., 0., 0.), rays: (0., 0.), ring: 0., ghosts: (0., 0.), blades: 0., chroma: 0., tint: [[1., 0.9, 0.75], [1., 0.6, 0.35], [1., 1., 1.]] },
    Rig { glow: 0.6, streaks: (1., 0.9, 0.006, 90.), rays: (40., 0.3), ring: 0.1, ghosts: (6., 0.9), blades: 5., chroma: 0.4, tint: [[0.7, 1., 0.8], [0.15, 0.9, 0.5], [0.4, 1., 0.6]] },
    Rig { glow: 0.9, streaks: (8., 0.28, 0.0022, 0.), rays: (64., 0.4), ring: 0.25, ghosts: (10., 0.9), blades: 8., chroma: 0.7, tint: [[1., 0.8, 0.85], [1., 0.3, 0.45], [1., 0.6, 0.8]] },
];
pub fn is_flare(k: &str) -> bool {
    k.starts_with("flare.")
}
fn set(mut g: Group, v: &[(&str, f64)], c: &[(&str, [f64; 3])]) -> Node {
    for (k, x) in v { if let Some(p) = g.prop_mut(k) { p.value = Value::Num(*x) } }
    for (k, x) in c { if let Some(p) = g.prop_mut(k) { p.value = Value::Color([x[0], x[1], x[2], 1.]) } }
    Node::Group(g)
}
/// Uraikan gaya bawaan menjadi elemen yang bisa disunting satu per satu.
pub fn flare(style: usize) -> Vec<Node> {
    let r = &RIGS[style.min(RIGS.len() - 1)];
    let n = |k: &str| new_group(k, [1920., 1080.]);
    let mut v = vec![set(n("flare.glow"), &[("bright", r.glow * 100.)], &[("c1", r.tint[0]), ("c2", r.tint[1])])];
    if r.rays.0 > 0. { v.push(set(n("flare.rays"), &[("bright", r.rays.1 * 100.), ("count", r.rays.0)], &[("c1", r.tint[0]), ("c2", r.tint[1])])) }
    if r.streaks.0 > 0. { v.push(set(n("flare.streak"), &[("count", r.streaks.0), ("length", r.streaks.1 * 100.), ("width", r.streaks.2 * 1920.), ("angle", r.streaks.3)], &[("c1", r.tint[1])])) }
    if r.ring > 0. { v.push(set(n("flare.ring"), &[("bright", r.ring * 100.), ("chroma", r.chroma * 100.)], &[])) }
    if r.ghosts.0 > 0. { v.push(set(n("flare.ghosts"), &[("bright", r.ghosts.1 * 100.), ("count", r.ghosts.0), ("blades", r.blades), ("chroma", r.chroma * 100.)], &[("c1", r.tint[2])])) }
    v
}
/// Resep Effect Stack: nama dan urutan efek beserta nilainya.
type Recipe = (&'static str, &'static [(&'static str, &'static [(&'static str, f64)])]);
pub const RECIPES: &[Recipe] = &[
    ("Cinematic Base", &[("fx.exposure", &[]), ("fx.curves", &[]), ("fx.balance", &[]), ("fx.film", &[("look", 0.), ("strength", 60.)]), ("fx.vignette", &[])]),
    ("Night Neon", &[("fx.film", &[("look", 5.), ("strength", 90.), ("diffusion", 30.)]), ("fx.starglow", &[("points", 4.), ("length", 220.)]), ("fx.rgbsplit", &[])]),
    ("Dream Glow", &[("fx.deepglow", &[]), ("fx.film", &[("look", 11.), ("diffusion", 60.), ("halation", 40.)]), ("fx.leak", &[("intensity", 45.)])]),
    ("Old Tape", &[("fx.vhs", &[]), ("fx.film", &[("look", 14.), ("strength", 70.)]), ("fx.grain", &[])]),
    ("Comic Print", &[("fx.posterize", &[]), ("fx.edges", &[]), ("fx.halftone", &[])]),
    ("Anamorphic", &[("fx.film", &[("look", 7.), ("streak", 90.), ("edge", 35.), ("chroma", 25.)]), ("fx.flares", &[("style", 1.), ("bright", 70.)])]),
    ("Clean Skin", &[("fx.skin", &[]), ("fx.clarity", &[("clarity", 12.)]), ("fx.film", &[("look", 21.), ("strength", 70.)])]),
    ("Glitch Title", &[("fx.blockglitch", &[]), ("fx.rgbsplit", &[]), ("fx.scan", &[])]),
];
pub fn recipe(i: usize, size: [f64; 2]) -> Vec<Node> {
    RECIPES.get(i).map_or(vec![], |r| r.1.iter().map(|(k, v)| set(new_group(k, size), v, &[])).collect())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recipes_and_styles_only_use_known_settings() {
        for (n, v) in RECIPES { for (k, p) in *v { let g = new_group(k, [1., 1.]); for (q, _) in *p { assert!(g.prop(q).is_some(), "{n}: {k}.{q}") } } }
        for i in 0..RIGS.len() { assert!(!flare(i).is_empty()) }
        for k in FLARE { new_group(k, [1., 1.]); }
        for t in TOOLS { for k in t.2 { new_group(k, [1., 1.]); } }
    }
}
