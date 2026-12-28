//! Template orisinal. Semua ukuran relatif terhadap kanvas, jadi satu template cocok untuk semua format.
use crate::anim::Prop;
use crate::model::*;
use crate::ops::{apply_ease, apply_preset, EaseKind};
use crate::registry::new_group;
use crate::value::Value::{Color, Num as N, Text as T, V2, V3};
use crate::value::*;

/// id, nama, keterangan, butuh musik
pub const TEMPLATES: &[(&str, &str, &str, bool)] = &[
    ("judul", "Judul Tegas", "Pembuka dengan blok warna", false),
    ("lower", "Nama Narasumber", "Lower third transparan", false),
    ("musik", "Musik Batang", "Spektrum mengikuti lagu", true),
    ("musik2", "Musik Lingkaran", "Spektrum melingkar", true),
    ("promo", "Promo Harga", "Produk, harga, dan ajakan", false),
    ("kutipan", "Kutipan", "Teks tenang per kata", false),
    ("mundur", "Hitung Mundur", "Angka otomatis 5 ke 0", false),
    ("poin", "Tiga Poin", "Daftar muncul bergantian", false),
    ("foto", "Slideshow Foto", "Lima bingkai dengan gerak halus", false),
    ("tutup", "Penutup", "Ajakan mengikuti akun", false),
];
struct K {
    s: [f64; 2],
    /// Satuan dasar: sisi pendek / 1080.
    u: f64,
    d: f64,
    tall: bool,
}
fn hex(h: u32) -> Value {
    Color([(h >> 16 & 255) as f64 / 255., (h >> 8 & 255) as f64 / 255., (h & 255) as f64 / 255., 1.])
}
fn keys(p: &mut Prop, k: &[(f64, Value)], e: EaseKind) {
    k.iter().for_each(|(t, v)| { p.set_key(*t, v.clone()); });
    let i: Vec<usize> = (0..p.keys.len()).collect();
    apply_ease(p, &i, e);
}
fn fx(l: &mut Layer, g: Group) {
    if let Some(e) = l.root.child_mut("effects") { e.items.push(Node::Group(g)) }
}
fn put(g: Option<&mut Group>, v: &[(&str, Value)]) {
    if let Some(g) = g { for (k, x) in v { if let Some(p) = g.prop_mut(k) { p.value = x.clone() } } }
}
impl K {
    fn solid(&self, n: &str, c: u32) -> Layer {
        let mut l = Layer::new(n, LayerKind::Solid, self.d, self.s);
        put(l.root.child_mut("source"), &[("size", V2(self.s)), ("color", hex(c))]);
        l.tr_mut("anchor").value = V3([self.s[0] / 2., self.s[1] / 2., 0.]);
        l
    }
    /// Posisi dalam pecahan kanvas; ukuran font dalam satuan dasar.
    fn text(&self, n: &str, s: &str, font: &str, z: f64, c: u32, x: f64, y: f64) -> Layer {
        let mut l = Layer::new(n, LayerKind::Text, self.d, self.s);
        put(l.root.child_mut("text"), &[("text", T(s.into())), ("font", T(font.into())), ("size", N(z * self.u)), ("fill", hex(c)), ("leading", N(112.))]);
        l.tr_mut("position").value = V3([x * self.s[0], y * self.s[1], 0.]);
        l
    }
    fn rect(&self, n: &str, w: f64, h: f64, r: f64, c: u32, x: f64, y: f64) -> Layer {
        let g = new_group("shape.group", self.s).push(new_group("shape.rect", self.s).with("size", V2([w, h])).with("round", N(r))).push(new_group("shape.fill", self.s).with("color", hex(c))).push(new_group("shape.transform", self.s));
        let mut l = Layer::new(n, LayerKind::Shape, self.d, self.s);
        if let Some(k) = l.root.child_mut("contents") { k.items.push(Node::Group(g)) }
        l.tr_mut("position").value = V3([x * self.s[0], y * self.s[1], 0.]);
        l
    }
    fn grow_x(&self, l: &mut Layer, a: f64, b: f64) {
        keys(l.tr_mut("scale"), &[(a, V3([0., 100., 100.])), (b, V3([100., 100., 100.]))], EaseKind::Expo);
    }
}
fn at(mut l: Layer, id: &str, t: f64, s: [f64; 2]) -> Layer {
    apply_preset(&mut l, id, t, s);
    l
}
/// Bangun komposisi template. `music` = id footage audio bila ada.
pub fn build(id: &str, w: u32, h: u32, fps: f64, music: Option<(u64, f64)>) -> Option<Comp> {
    let d = match id { "musik" | "musik2" => music.map_or(8., |m| m.1.min(600.)), "foto" => 10., "poin" | "mundur" => 7., _ => 5. };
    let s = [w as f64, h as f64];
    let k = K { s, u: s[0].min(s[1]) / 1080., d, tall: h > w };
    let (u, bold, cond, med) = (k.u, "Poppins Bold", "Anton Regular", "Poppins Medium");
    let mut c = Comp::new(w, h, fps, d);
    let wide = if k.tall { 0.62 } else { 1. };
    c.layers = match id {
        "judul" => {
            let mut v = vec![
                at(k.text("Judul", "JUDUL\nANDA", cond, if k.tall { 300. } else { 260. }, 0xf6efe2, 0.5, if k.tall { 0.43 } else { 0.44 }), "tx_rise", 0.5, s),
                at(k.text("Subjudul", "Kalimat singkat di sini", med, 44., 0x1b1e22, 0.5, 0.845), "tx_words", 1.3, s),
            ];
            let mut pita = k.rect("Pita", 700. * u, 96. * u, 14. * u, 0xffb347, 0.5, 0.83);
            k.grow_x(&mut pita, 0.9, 1.5);
            v.push(pita);
            for (i, col) in [0xd9515e, 0x1f6f78].into_iter().enumerate() {
                let mut b = k.rect(&format!("Blok {}", i + 1), s[0].max(s[1]) * 2.4, s[1] * 1.6, 0., col, 0.5, 0.5);
                let a = i as f64 * 0.12;
                b.tr_mut("rotation").value = N(-14.);
                keys(b.tr_mut("position"), &[(a, V3([s[0] * 0.5, s[1] * 2.1, 0.])), (a + 0.8, V3([s[0] * 0.5, s[1] * (0.5 + 0.62 * i as f64), 0.]))], EaseKind::Expo);
                v.push(b);
            }
            // Blok kedua menutupi yang pertama.
            let n = v.len();
            v.swap(n - 1, n - 2);
            v.push(k.solid("Latar", 0x15181c));
            v
        }
        "lower" => {
            let (x, y) = (0.07, if k.tall { 0.72 } else { 0.82 });
            let mut a = k.text("Nama", "Nama Lengkap", bold, 58., 0xffffff, x, y);
            let mut b = k.text("Jabatan", "Peran atau keterangan", med, 34., 0xffcf87, x, y + 0.045 * wide);
            for l in [&mut a, &mut b] { put(l.root.child_mut("text"), &[("align", N(0.))]); }
            for (l, t) in [(&mut a, 0.4), (&mut b, 0.6)] { apply_preset(l, "tx_left", t, s); apply_preset(l, "fade_out", t, s); }
            let mut g = k.rect("Garis", 8. * u, 118. * u, 4. * u, 0xff8a4c, x - 0.022, y + 0.002);
            keys(g.tr_mut("scale"), &[(0.1, V3([100., 0., 100.])), (0.6, V3([100., 100., 100.]))], EaseKind::Expo);
            apply_preset(&mut g, "fade_out", 0., s);
            vec![a, b, g]
        }
        "musik" | "musik2" => {
            let mut v = vec![at(k.text("Judul Lagu", "Judul Lagu", bold, 66., 0xffffff, 0.5, if id == "musik" { 0.8 } else { 0.5 }), "tx_words", 0.2, s), at(k.text("Artis", "Nama Artis", med, 38., 0xf0c9a0, 0.5, if id == "musik" { 0.86 } else { 0.555 }), "tx_words", 0.5, s)];
            let mut sp = k.solid("Spektrum", 0);
            let mid = music.map(|(i, _)| Layer::new("Musik", LayerKind::Item(i), d, s));
            let mut g = new_group("fx.spectrum", s).with("layer", N(mid.as_ref().map_or(0., |l| l.id as f64))).with("over", N(0.)).with("width", N(if id == "musik" { 11. * u } else { 9. * u })).with("c1", hex(0xffd27a)).with("c2", hex(0xe4574f));
            if id == "musik" {
                g = g.with("bands", N(56.)).with("height", N(s[1] * 0.34)).with("start", V2([s[0] * 0.08, s[1] * 0.68])).with("end", V2([s[0] * 0.92, s[1] * 0.68]));
                fx(&mut sp, g);
                fx(&mut sp, new_group("fx.glow", s).with("threshold", N(20.)).with("intensity", N(0.5)).with("radius", N(30. * u)));
            } else {
                // Spektrum lurus dilipat menjadi lingkaran lewat koordinat polar.
                let q = s[0].min(s[1]);
                put(sp.root.child_mut("source"), &[("size", V2([q, q]))]);
                sp.tr_mut("anchor").value = V3([q / 2., q / 2., 0.]);
                g = g.with("bands", N(72.)).with("height", N(-q * 0.34)).with("start", V2([q * 0.007, q * 0.52])).with("end", V2([q * 0.993, q * 0.52]));
                fx(&mut sp, g);
                fx(&mut sp, new_group("fx.polar", [q, q]));
                fx(&mut sp, new_group("fx.glow", [q, q]).with("threshold", N(20.)).with("intensity", N(0.6)).with("radius", N(34. * u)));
                sp.tr_mut("rotation").expr = Some("time * 6".into());
            }
            v.push(sp);
            let mut p = k.solid("Debu", 0);
            p.blend = Blend::Screen;
            fx(&mut p, new_group("fx.particles", s).with("over", N(0.)).with("pos", V2([s[0] / 2., s[1] / 2.])).with("area", V2([s[0] * 0.6, s[1] * 0.6])).with("rate", N(22.)).with("life", N(5.)).with("speed", N(40.)).with("gravity", N(-8.)).with("size1", N(9. * u)).with("size2", N(3. * u)));
            v.push(p);
            let mut b = k.solid("Latar", 0x201318);
            fx(&mut b, new_group("fx.four", s).with("c1", hex(0x3a1c2c)).with("c2", hex(0x5a2a1f)).with("c3", hex(0x120d14)).with("c4", hex(0x2a1320)));
            fx(&mut b, new_group("fx.vignette", s));
            v.push(b);
            v.extend(mid);
            v
        }
        "promo" => {
            let mut h = at(k.text("Harga", "Rp99.000", cond, 190., 0x1b1e22, 0.5, 0.79), "pop", 1.2, s);
            h.tr_mut("rotation").value = N(-4.);
            let mut kotak = at(k.rect("Label Harga", 760. * u, 250. * u, 34. * u, 0xffcf3f, 0.5, 0.757), "pop", 1., s);
            kotak.tr_mut("rotation").value = N(-4.);
            let mut foto = k.rect("Tempat Produk", 620. * u * if k.tall { 1.25 } else { 0.8 }, 620. * u * if k.tall { 1.25 } else { 0.8 }, 48. * u, 0xf3e3cf, 0.5, if k.tall { 0.44 } else { 0.4 });
            apply_preset(&mut foto, "slide_up", 0.3, s);
            foto.tr_mut("rotation").expr = Some("Math.sin(time * 1.6) * 1.6".into());
            fx(&mut foto, new_group("fx.shadow", s).with("dist", N(26. * u)).with("soft", N(60. * u)));
            let mut b = k.solid("Latar", 0xd9515e);
            fx(&mut b, new_group("fx.checker", s).with("size", V2([70. * u, 70. * u])).with("opacity", N(5.)));
            vec![at(k.text("Ajakan", "Pesan sekarang", bold, 50., 0xffffff, 0.5, 0.93), "tx_words", 1.8, s), h, kotak, at(k.text("Nama Produk", "Nama Produk", bold, 84., 0xffffff, 0.5, if k.tall { 0.17 } else { 0.115 }), "tx_pop", 0.1, s), foto, b]
        }
        "kutipan" => {
            let t = if k.tall { "Tulis kalimat\nyang ingin\ndiingat orang\ndi sini." } else { "Tulis kalimat yang\ningin diingat orang\ndi sini." };
            let mut q = k.text("Kutipan", t, med, 84., 0xf4eee4, 0.5, 0.4);
            apply_preset(&mut q, "tx_words", 0.4, s);
            let mut g = k.rect("Garis", 120. * u, 6. * u, 3. * u, 0xffb347, 0.5, 0.75);
            k.grow_x(&mut g, 1.6, 2.2);
            let mut b = k.solid("Latar", 0x22343a);
            fx(&mut b, new_group("fx.fractal", s).with("size", N(520. * u)).with("contrast", N(60.)).with("complexity", N(3.)).with("opacity", N(12.)));
            b.root.visit_mut(&mut |p| if p.key == "evolution" { p.expr = Some("time * 18".into()) });
            fx(&mut b, new_group("fx.vignette", s).with("amount", N(45.)));
            vec![q, g, at(k.text("Sumber", "Nama Tokoh", med, 40., 0xffcf87, 0.5, 0.81), "tx_words", 2., s), b]
        }
        "mundur" => {
            let mut a = k.text("Angka", "5", cond, 560., 0xffffff, 0.5, if k.tall { 0.565 } else { 0.68 });
            if let Some(p) = a.root.child_mut("text").and_then(|g| g.prop_mut("text")) { p.expr = Some("String(Math.max(0, 5 - Math.floor(time)))".into()) }
            a.tr_mut("scale").expr = Some("mul(value, 1 + 0.35 * Math.exp(-9 * (time % 1)))".into());
            let mut r = Layer::new("Cincin", LayerKind::Shape, d, s);
            let mut trim = new_group("shape.trim", s);
            if let Some(p) = trim.prop_mut("end") { p.expr = Some("100 - (time % 1) * 100".into()) }
            let g = new_group("shape.group", s).push(new_group("shape.ellipse", s).with("size", V2([820. * u; 2]))).push(trim).push(new_group("shape.stroke", s).with("width", N(26. * u)).with("color", hex(0xff8a4c))).push(new_group("shape.transform", s));
            if let Some(x) = r.root.child_mut("contents") { x.items.push(Node::Group(g)) }
            vec![a, r, k.solid("Latar", 0x1c2430)]
        }
        "poin" => {
            let mut v = vec![at(k.text("Judul", "3 HAL PENTING", cond, 130., 0xffcf3f, 0.5, 0.2), "tx_rise", 0.2, s)];
            for i in 0..3 {
                let (y, t) = (0.42 + 0.19 * i as f64, 1. + 1.2 * i as f64);
                let wd = if k.tall { 0.86 } else { 0.66 } * s[0];
                let mut no = k.text(&format!("Nomor {}", i + 1), &(i + 1).to_string(), cond, 92., 0x1b1e22, 0.5, y);
                no.tr_mut("position").value = V3([s[0] / 2. - wd / 2. + 80. * u, y * s[1] + 36. * u, 0.]);
                let mut x = k.text(&format!("Poin {}", i + 1), &format!("Isi poin {}", i + 1), bold, 54., 0xffffff, 0.5, y);
                put(x.root.child_mut("text"), &[("align", N(0.))]);
                x.tr_mut("position").value = V3([s[0] / 2. - wd / 2. + 180. * u, y * s[1] + 20. * u, 0.]);
                let mut bl = k.rect(&format!("Angka {}", i + 1), 120. * u, 130. * u, 24. * u, 0xffcf3f, 0.5, y);
                bl.tr_mut("position").value = V3([s[0] / 2. - wd / 2. + 80. * u, y * s[1], 0.]);
                let bg = k.rect(&format!("Kartu {}", i + 1), wd, 160. * u, 30. * u, 0x2f5d62, 0.5, y);
                v.extend([no, x, bl, bg].into_iter().map(|l| at(l, "slide_left", t, s)));
            }
            v.push(k.solid("Latar", 0x17252a));
            v
        }
        "foto" => {
            let mut v = vec![];
            for (i, col) in [0xe08e6d, 0x5b9a8b, 0xd6b25e, 0x7a6f9b, 0xb85c5c].into_iter().enumerate() {
                let a = i as f64 * 2.;
                let mut l = k.solid(&format!("Foto {}", i + 1), col);
                fx(&mut l, new_group("fx.vignette", s).with("amount", N(30.)));
                (l.tin, l.tout) = (a, (a + 2.6).min(d));
                let z = |f: f64| V3([f, f, 100.]);
                let (p, q) = if i % 2 == 0 { (104., 118.) } else { (118., 104.) };
                keys(l.tr_mut("scale"), &[(a, z(p)), (a + 2.6, z(q))], EaseKind::Linear);
                if i > 0 { keys(l.tr_mut("opacity"), &[(a, N(0.)), (a + 0.6, N(100.))], EaseKind::Easy) }
                v.insert(0, l);
            }
            v.insert(0, at(k.text("Judul", "Cerita Kami", bold, 100., 0xffffff, 0.5, 0.52), "tx_blur", 0.4, s));
            v[0].tout = 3.;
            v
        }
        "tutup" => {
            let mut b = at(k.rect("Tombol", 460. * u, 130. * u, 65. * u, 0xffcf3f, 0.5, 0.655), "pop", 1.2, s);
            b.tr_mut("scale").expr = Some("mul(value, 1 + 0.04 * Math.sin(time * 6))".into());
            let mut l = k.solid("Latar", 0x274c5a);
            fx(&mut l, new_group("fx.ramp", s).with("c1", hex(0x1c3540)).with("c2", hex(0x3f7a7a)));
            let mut o = k.rect("Foto Profil", 280. * u, 280. * u, 140. * u, 0xf3e3cf, 0.5, if k.tall { 0.32 } else { 0.25 });
            apply_preset(&mut o, "spin_in", 0.2, s);
            vec![at(k.text("Teks Tombol", "Ikuti", bold, 58., 0x1b1e22, 0.5, 0.67), "pop", 1.3, s), b, at(k.text("Akun", "@akunanda", bold, 92., 0xffffff, 0.5, if k.tall { 0.47 } else { 0.5 }), "tx_rise", 0.6, s), at(k.text("Pesan", "Terima kasih sudah menonton", med, 40., 0xd8e8e6, 0.5, if k.tall { 0.52 } else { 0.56 }), "tx_words", 1., s), o, l]
        }
        _ => return None,
    };
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_build_in_every_format() {
        for (id, ..) in TEMPLATES {
            for (w, h) in [(1920, 1080), (1080, 1920), (1080, 1080)] {
                let c = build(id, w, h, 30., None).unwrap_or_else(|| panic!("{id}"));
                let mut n: Vec<_> = c.layers.iter().map(|l| &l.name).collect();
                n.sort();
                n.dedup();
                assert_eq!(n.len(), c.layers.len(), "{id}: nama layer harus unik untuk CSV");
            }
        }
    }
}
