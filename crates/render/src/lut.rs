//! Menyimpan warna sebuah layer sebagai tabel 3D `.cube` untuk aplikasi lain.
use crate::{fx, Buf, Renderer};
use bm_core::Node;

pub struct Lut {
    pub n: usize,
    pub v: Vec<[f32; 3]>,
    /// Efek yang tidak bisa menjadi tabel karena bergantung pada letak atau piksel sekitarnya.
    pub skipped: Vec<String>,
}
impl Lut {
    pub fn text(&self, title: &str) -> String {
        let mut s = format!("TITLE \"{}\"\nLUT_3D_SIZE {}\nDOMAIN_MIN 0.0 0.0 0.0\nDOMAIN_MAX 1.0 1.0 1.0\n", title.replace(['"', '\n'], " "), self.n);
        for c in &self.v { s += &format!("{:.6} {:.6} {:.6}\n", c[0], c[1], c[2]) }
        s
    }
}
impl Renderer<'_> {
    /// Setiap efek dicoba pada dua susunan titik warna yang berbeda; hanya yang hasilnya sama di keduanya yang masuk tabel.
    pub fn look_lut(&self, comp: u64, layer: u64, t: f64, n: usize) -> Option<Lut> {
        let c = self.proj.comp(comp)?;
        let l = c.layer(layer)?;
        let (w, h) = (n * n, n);
        let len = w * h;
        // Langkah yang relatif prima terhadap jumlah titik membentuk permutasi.
        let gcd = |mut a: usize, mut b: usize| { while b > 0 { (a, b) = (b, a % b) } a };
        let step = ((len * 5 / 13)..).find(|s| gcd(*s, len) == 1)?;
        let mut a: Vec<[f32; 4]> = (0..len).map(|i| [(i % n) as f32 / (n - 1) as f32, (i / n % n) as f32 / (n - 1) as f32, (i / n / n) as f32 / (n - 1) as f32, 1.]).collect();
        let mut skipped = vec![];
        let run = |g: &bm_core::Group, v: &[[f32; 4]], mix: bool, i: usize| -> Option<Vec<[f32; 4]>> {
            let mut b = Buf::new(w, h, 1.);
            for (k, q) in v.iter().enumerate() { b.px[if mix { (k * step + 7) % len } else { k }] = *q }
            let mut own = l.clone();
            own.root.child_mut("effects")?.items = vec![Node::Group(g.clone())];
            let o = fx::apply(b, &self.params(c, &own, g, t), &fx::Ctx { r: self, comp: c, layer: &own, t, size: [w as f64, h as f64], depth: 0, index: i });
            if (o.w, o.h) != (w, h) { return None }
            Some((0..len).map(|k| o.px[if mix { (k * step + 7) % len } else { k }]).collect())
        };
        let mut one = |g: &bm_core::Group, i: usize| {
            let ok = run(g, &a, false, i).zip(run(g, &a, true, i)).filter(|(x, y)| x.iter().zip(y).all(|(x, y)| x[3] > 0.999 && (0..4).all(|c| x[c].is_finite() && (x[c] - y[c]).abs() < 2e-3)));
            match ok { Some((x, _)) => a = x, None => skipped.push(g.name.clone()) }
        };
        for (i, g) in l.effects().enumerate().filter(|(_, g)| g.enabled) {
            // Alat di dalam satu look dinilai sendiri-sendiri supaya vignette tidak menggugurkan warnanya.
            if g.kind == "fx.stack" { for x in g.groups().filter(|x| x.enabled && x.kind.starts_with("fx.")) { one(x, i) } } else { one(g, i) }
        }
        Some(Lut { n, v: a.iter().map(|q| [q[0].clamp(0., 1.), q[1].clamp(0., 1.), q[2].clamp(0., 1.)]).collect(), skipped })
    }
}
