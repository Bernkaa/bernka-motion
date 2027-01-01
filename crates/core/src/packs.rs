//! Paket plugin bawaan: pengelompokan efek menurut plugin yang alurnya ditiru.
use crate::registry;

pub struct Pack {
    pub id: &'static str,
    pub name: &'static str,
    /// Plugin yang biasa dipakai orang untuk pekerjaan ini; hanya sebagai penunjuk, bukan isi paketnya.
    pub like: &'static str,
    pub about: &'static str,
    pub fx: &'static [&'static str],
}
const fn p(id: &'static str, name: &'static str, like: &'static str, about: &'static str, fx: &'static [&'static str]) -> Pack {
    Pack { id, name, like, about, fx }
}
/// Delapan yang pertama mengikuti daftar plugin acuan.
pub const MAIN: usize = 8;
pub const PACKS: &[Pack] = &[
    p("looks", "Look Designer", "Magic Bullet Looks", "Look sinematik siap pakai, rantai alat kamera sampai film, dan scope.", &["stack", "input", "ocio", "film", "wheels", "grade", "twotone", "scurve", "selective", "photofilter", "strip", "bleach", "halation", "diffusion", "haze", "anastreak", "edgesoft", "tiltshift", "gradexp", "spotexp", "shadhigh", "shutter", "net", "duotone", "skin", "lut"]),
    p("twitch", "Twitch", "Twitch", "Hentakan acak pada blur, warna, cahaya, skala, geseran, dan waktu. Bisa mengikuti musik.", &["twitch", "strobe", "flashbulbs", "shake"]),
    p("particles", "Particle & Form Suite", "Trapcode Suite", "Partikel 3D berlapis, grid, permukaan, garis 3D, sinar, dan cahaya volumetrik.", &["emitter", "swarm", "form", "surface", "stroke3d", "starglow", "edgerays", "lux", "horizon", "nodes", "wavelines", "sparkles", "spectrum"]),
    p("flares", "Flare Designer", "Optical Flares", "Flare lensa dari elemen yang bisa disusun, menempel pada cahaya 3D.", &["flares", "flare", "leak", "bokehlights", "spotbeam"]),
    p("scene3d", "3D Scene & Objects", "Element 3D", "Banyak objek, teks tebal, bahan, penggandaan, dan pantulan di layer 3D.", &["replicate", "deform", "environ", "reflect3d", "ao", "part"]),
    p("retime", "Motion Retime", "Twixtor", "Gerak lambat dan cepat dengan frame antara dari gerakan gambarnya, titik pemandu, dan matte.", &["retimer", "vmblur", "echo", "postime", "slit", "loop"]),
    p("light", "Light & Style Collection", "Sapphire", "Cahaya, glow, gaya gambar, distorsi, dan transisi bergaya film.", &["deepglow", "glow", "specglow", "darkglow", "rays", "caustics", "aurora", "sky", "starfield", "fire", "plasma", "sketch", "etch", "oil", "cartoon", "zebra", "solarize", "symbols", "holo", "hud", "muzzle", "prism", "spectral", "kaleido", "infzoom", "droplets", "heat", "mosh", "jpegdmg", "bandpass", "grunge", "fxdissolve", "lighttrans", "bokeh", "lens", "lumacolor"]),
    p("complete", "Complete Toolkit", "Continuum (BCC)", "Perbaikan gambar, film, glitch, perspektif, dan transisi untuk pekerjaan sehari-hari.", &["filmdamage", "clone", "cafill", "lightwrap", "unmult", "vhs", "scan", "glitch", "blockglitch", "rgbsplit", "stones", "relief", "magnify", "parallax", "pageturn", "globe", "card3d", "floor", "cylinder", "patwipe", "motiontrans", "cards", "shatter", "lightning", "snow", "particles", "degrain", "deflicker", "match", "clarity", "bilateral", "softshadow", "longshadow", "outline", "bevel", "beam"]),
    p("keying", "Keying & Matte", "Keylight, Primatte", "Green screen, seleksi objek, dan perapian tepi.", &["screen", "chroma", "luma", "colorrange", "spill", "choker", "lightwrap", "unmult", "aimatte", "roto", "setmatte"]),
    p("tracking", "Tracking & Warp", "Mocha, Puppet", "Pelacak bidang dan kamera, boneka, dan pelengkung gambar.", &["planar", "camtrack", "puppet", "mesh", "corner"]),
    p("energy", "Energy & Glitch", "Saber, Datamosh, Pixel Sorter", "Garis energi, urutan piksel, dan gaya digital.", &["energy", "pixelsort", "dither", "lowpoly", "quadmosaic", "contour", "splitblur", "slice", "pixstretch", "bend", "halftone", "mosaic"]),
    p("organic", "Organic & Data", "Plexus, Stardust", "Jaringan, nebula, jamur lendir, gradasi bebas, dan grafik data.", &["nebula", "slime", "freegrad", "chart", "waveform", "fractal", "cells", "nodes", "wavelines", "form"]),
    p("audio", "Audio", "", "Efek untuk layer bersuara.", &["a_eq", "a_delay", "a_reverb", "a_bass", "a_pass", "a_flange", "a_mod", "a_mixer", "a_tone", "a_dist", "a_comp", "a_gate", "a_deess", "a_back"]),
    p("classic", "Classic Effects", "", "Efek dasar yang biasa dipakai: kanal, koreksi warna, distorsi, generator, teks angka, transisi, dan utilitas.", &["paint", "shakedeblur", "vectorblur", "psmap", "bender", "blobby", "ripplepulse", "pushsmear", "upscale", "liquify", "reshape", "smear", "rollshutter", "warpstab", "glue", "threads", "vegas", "innerkey", "keyclean", "matchgrain", "carddance", "bubbles", "foam", "mercury", "hair", "waveworld", "smoothie", "warpo", "chblur", "crossblur", "compblur", "arith", "blendfx", "calc", "comparith", "chcombine", "minimax", "unmat", "setch", "shiftch", "solidcomp", "autolevels", "autocontrast", "autocolor", "broadcast", "coloroffset", "kernel", "toner", "changecolor", "tocolor", "leavecolor", "balancehls", "colorlink", "equalize", "gpg", "levelsind", "videolimit", "bezwarp", "warp", "griddler", "lensball", "spherize", "slant", "splitfx", "tiler", "flomotion", "menu", "point3", "ellipse", "eyefill", "fractalset", "bucket", "radiowaves", "scribble", "writeon", "lightsweep", "linkey", "diffmatte", "extract", "wire", "mattechoke", "refmatte", "dust", "noisealpha", "noisehls", "curl", "glasses", "beveledge", "spotlight", "radshadow", "ballaction", "drizzle", "burnfilm", "hextile", "threshrgb", "colemboss", "scatter", "texturize", "blockload", "numbers", "timecode", "timediff", "widetime", "gridwipe", "jaws", "lightwipe", "linesweep", "radscale", "scalewipe", "twister", "overbright", "cineon", "growbounds", "hdrcomp", "hdrhl"]),
    p("immersive", "Immersive Video", "", "Efek untuk video 360 derajat yang menyambung di tepi dan kutubnya.", &["vr_blur", "vr_chroma", "vr_grad", "vr_convert", "vr_denoise", "vr_glitch", "vr_noise", "vr_glow", "vr_tosphere", "vr_rotate", "vr_sharpen", "vr_toflat"]),
    p("channel3d", "3D Channel", "EXtractoR, IDentifier", "Kedalaman, ID objek, dan Cryptomatte dari berkas OpenEXR.", &["ch_extract", "ch_crypto", "ch_depth", "ch_exr", "ch_fog", "ch_idmatte", "ch_ident"]),
    p("make", "Pixel Formula", "Pixel Bender", "Tulis efek sendiri dengan rumus per piksel, lalu jadikan plugin.", &["formula"]),
];
/// Sisanya: efek dasar yang tidak masuk paket mana pun.
pub const BASIC: Pack = p("basic", "Essentials", "", "Warna, blur, distorsi, pembangkit, dan transisi dasar. Selalu tersedia.", &[]);

pub fn all() -> impl Iterator<Item = &'static Pack> {
    PACKS.iter().chain(std::iter::once(&BASIC))
}
/// Efek di dalam paket, berupa jenis lengkap (`fx.` di depannya).
pub fn kinds(p: &Pack) -> Vec<&'static str> {
    if p.id == BASIC.id { return registry::all().map(|g| g.kind).filter(|k| k.starts_with("fx.") && !PACKS.iter().any(|p| holds(p, k))).collect() }
    p.fx.iter().filter_map(|k| registry::all().find(|g| g.kind.strip_prefix("fx.") == Some(k)).map(|g| g.kind)).collect()
}
pub fn holds(p: &Pack, kind: &str) -> bool {
    kind.strip_prefix("fx.").is_some_and(|k| p.fx.contains(&k))
}
/// Efek disembunyikan bila semua paket bawaan yang memuatnya dimatikan.
pub fn hidden(off: &[String], kind: &str) -> bool {
    if off.is_empty() { return false }
    let mut v = PACKS.iter().filter(|p| holds(p, kind)).peekable();
    v.peek().is_some() && v.all(|p| off.iter().any(|o| o == p.id))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packs_name_real_effects_and_cover_everything() {
        for p in PACKS { for k in p.fx { assert!(registry::group_spec(&format!("fx.{k}")).is_some(), "{}: {k}", p.id) } }
        for g in registry::all().filter(|g| g.kind.starts_with("fx.")) { assert!(all().any(|p| kinds(p).contains(&g.kind)), "{}", g.kind) }
        let off = vec!["organic".to_string()];
        assert!(hidden(&off, "fx.slime") && !hidden(&off, "fx.nodes") && !hidden(&off, "fx.levels"));
    }
}
