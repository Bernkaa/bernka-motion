use crate::value::Value;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Interp {
    Linear,
    Bezier,
    Hold,
}

/// Gagang easing dalam ruang segmen ternormalisasi.
/// `x` = influence (0..1), `y` = porsi perubahan nilai (boleh di luar 0..1 untuk overshoot).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Handle {
    pub x: f64,
    pub y: f64,
}
/// Langkah ukur panjang lintasan per segmen.
const ARC: usize = 32;
pub const EASE: Handle = Handle { x: 1. / 3., y: 0. };

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// Waktu lokal layer (detik).
    pub t: f64,
    pub v: Value,
    /// Interpolasi menuju keyframe berikutnya.
    pub interp: Interp,
    pub hin: Handle,
    pub hout: Handle,
    /// Lintasan spasial melengkung otomatis (khusus posisi).
    #[serde(default)]
    pub smooth: bool,
    /// Tangen spasial manual (relatif terhadap nilai), masuk dan keluar; mengalahkan `smooth`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ti: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<[f64; 3]>,
    /// Waktu keyframe mengikuti kecepatan lintasan di antara tetangganya (roving).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rove: bool,
}
impl Key {
    pub fn new(t: f64, v: Value) -> Self {
        Key { t, v, interp: Interp::Linear, hin: EASE, hout: EASE, smooth: false, ti: None, to: None, rove: false }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prop {
    pub uid: u64,
    /// Kunci tetap, misalnya "position".
    pub key: String,
    pub value: Value,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Key>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expr: Option<String>,
    #[serde(default = "yes")]
    pub expr_on: bool,
    /// Dimensi terpisah: X, Y, Z masing-masing dengan keyframe dan ekspresi sendiri.
    /// Bila ada, `keys` dan `value` properti ini tidak dipakai.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split: Option<Box<[Prop; 3]>>,
    /// Essential Property yang masih mengikuti nilai komposisi sumbernya.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow: bool,
}
/// Kunci properti anak hasil Separate Dimensions.
pub const SPLIT: [&str; 3] = ["position_x", "position_y", "position_z"];
fn yes() -> bool {
    true
}

/// Dua waktu dianggap keyframe yang sama bila selisihnya di bawah ini.
pub const KEY_EPS: f64 = 1e-4;

fn solve_bezier(x: f64, x1: f64, x2: f64) -> f64 {
    let (mut lo, mut hi) = (0., 1.);
    let mut u = x;
    for _ in 0..32 {
        let v = 1. - u;
        let bx = 3. * v * v * u * x1 + 3. * v * u * u * x2 + u * u * u;
        if (bx - x).abs() < 1e-9 {
            break;
        }
        if bx < x { lo = u } else { hi = u }
        let d = 3. * v * v * x1 + 6. * v * u * (x2 - x1) + 3. * u * u * (1. - x2);
        let n = u - (bx - x) / d;
        u = if d.abs() > 1e-6 && n > lo && n < hi { n } else { (lo + hi) / 2. };
    }
    u
}

/// Progres nilai (0..1) pada waktu ternormalisasi `x` di antara dua keyframe.
pub fn ease_progress(a: &Key, b: &Key, x: f64) -> f64 {
    match a.interp {
        Interp::Hold => 0.,
        Interp::Linear => x,
        Interp::Bezier => {
            let (x1, y1) = (a.hout.x.clamp(0., 1.), a.hout.y);
            let (x2, y2) = (1. - b.hin.x.clamp(0., 1.), 1. - b.hin.y);
            let u = solve_bezier(x, x1, x2);
            let v = 1. - u;
            3. * v * v * u * y1 + 3. * v * u * u * y2 + u * u * u
        }
    }
}

/// Lintasan posisi baru melengkung sendiri (Auto Bezier); bawaannya lurus.
pub static CURVED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
impl Prop {
    pub fn new(uid: u64, key: &str, value: Value) -> Self {
        Prop { uid, key: key.into(), value, keys: vec![], expr: None, expr_on: true, split: None, follow: false }
    }
    pub fn animated(&self) -> bool {
        !self.keys.is_empty() || self.split.as_ref().is_some_and(|s| s.iter().any(|p| p.animated()))
    }
    /// Properti yang benar-benar menyimpan keyframe: diri sendiri, atau X, Y, Z bila dipisah.
    pub fn parts(&self) -> Vec<&Prop> {
        self.split.as_ref().map_or_else(|| vec![self], |s| s.iter().collect())
    }
    pub fn parts_mut(&mut self) -> Vec<&mut Prop> {
        if self.split.is_some() {
            return self.split.iter_mut().flat_map(|s| s.iter_mut()).collect();
        }
        vec![self]
    }
    /// Separate Dimensions. `ids` = uid baru untuk X, Y, Z.
    pub fn separate(&mut self, ids: [u64; 3]) {
        if self.split.is_some() {
            return;
        }
        self.retime();
        let v = std::mem::replace(&mut self.value, Value::V3([0.; 3])).v3();
        let keys = std::mem::take(&mut self.keys);
        self.expr = None;
        let one = |i: usize| {
            let mut p = Prop::new(ids[i], SPLIT[i], Value::Num(v[i]));
            // Lintasan lengkung tidak punya padanan persis per sumbu; waktunya tetap sama.
            p.keys = keys.iter().map(|k| Key { v: Value::Num(k.v.v3()[i]), smooth: false, ti: None, to: None, rove: false, ..k.clone() }).collect();
            if p.keys.windows(2).all(|w| w[0].v == w[1].v) {
                if let Some(k) = p.keys.first() {
                    p.value = k.v.clone();
                }
                p.keys.clear();
            }
            p
        };
        self.split = Some(Box::new([one(0), one(1), one(2)]));
    }
    /// Gabungkan lagi X, Y, Z menjadi satu; keyframe dibuat di setiap waktu yang punya keyframe.
    pub fn join(&mut self) {
        let Some(s) = self.split.take() else { return };
        let mut ts: Vec<(f64, Key)> = s.iter().flat_map(|p| p.keys.iter().map(|k| (k.t, k.clone()))).collect();
        ts.sort_by(|a, b| a.0.total_cmp(&b.0));
        ts.dedup_by(|b, a| (a.0 - b.0).abs() < KEY_EPS);
        let at = |t: f64| Value::V3(std::array::from_fn(|i| s[i].at(t).num()));
        self.value = at(0.);
        self.keys = ts.into_iter().map(|(t, k)| Key { v: at(t), ..k }).collect();
    }
    pub fn key_at(&self, t: f64) -> Option<usize> {
        self.keys.iter().position(|k| (k.t - t).abs() < KEY_EPS)
    }
    /// Pasang nilai: membuat/memperbarui keyframe bila beranimasi, selain itu nilai statis.
    pub fn set(&mut self, t: f64, v: Value) {
        if let Some(s) = &mut self.split {
            let v = v.v3();
            for (i, p) in s.iter_mut().enumerate() {
                // Sumbu yang tidak berubah tidak mendapat keyframe baru.
                if (p.at(t).num() - v[i]).abs() > 1e-9 {
                    p.set(t, Value::Num(v[i]));
                }
            }
        } else if self.keys.is_empty() {
            self.value = v;
        } else {
            self.set_key(t, v);
        }
    }
    pub fn set_key(&mut self, t: f64, v: Value) -> usize {
        if let Some(s) = &mut self.split {
            let v = v.v3();
            s.iter_mut().zip(v).for_each(|(p, x)| {
                p.set_key(t, Value::Num(x));
            });
            return 0;
        }
        if let Some(i) = self.key_at(t) {
            self.keys[i].v = v;
            self.retime();
            return i;
        }
        let i = self.keys.partition_point(|k| k.t < t);
        let mut k = Key::new(t, v);
        k.smooth = self.spatial() && CURVED.load(std::sync::atomic::Ordering::Relaxed);
        // Warisi gaya interpolasi tetangga supaya easing tidak patah di tengah.
        if let Some(p) = i.checked_sub(1).and_then(|p| self.keys.get(p)) {
            k.interp = p.interp;
            k.smooth = p.smooth;
        }
        self.keys.insert(i, k);
        self.retime();
        i
    }
    pub fn sort_keys(&mut self) {
        self.keys.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.keys.dedup_by(|b, a| (a.t - b.t).abs() < KEY_EPS);
        self.retime();
    }
    /// Keyframe jangkar di kedua sisi segmen `i`; di antaranya hanya keyframe roving.
    fn run(&self, i: usize) -> (usize, usize) {
        let (mut a, mut b) = (i, i + 1);
        while a > 0 && self.keys[a].rove {
            a -= 1;
        }
        while b + 1 < self.keys.len() && self.keys[b].rove {
            b += 1;
        }
        (a, b)
    }
    fn arc_len(&self, i: usize) -> f64 {
        if !self.is_curved(i) {
            return self.keys[i].v.dist(&self.keys[i + 1].v);
        }
        self.arc(i)[ARC]
    }
    /// Hitung ulang waktu keyframe roving supaya sesuai dengan kecepatan lintasan.
    pub fn retime(&mut self) {
        if !self.keys.iter().any(|k| k.rove) {
            return;
        }
        let n = self.keys.len();
        // Ujung selalu menjadi jangkar.
        self.keys[0].rove = false;
        self.keys[n - 1].rove = false;
        let mut i = 0;
        while i + 1 < n {
            let (a, b) = self.run(i);
            if b - a > 1 {
                let len: Vec<f64> = (a..b).map(|k| self.arc_len(k)).collect();
                let total: f64 = len.iter().sum();
                let (t0, t1) = (self.keys[a].t, self.keys[b].t);
                let mut d = 0.;
                let ts: Vec<f64> = (a + 1..b).map(|k| {
                    d += len[k - a - 1];
                    let want = if total > 1e-9 { d / total } else { (k - a) as f64 / (b - a) as f64 };
                    let (mut lo, mut hi) = (0., 1.);
                    for _ in 0..40 {
                        let m = (lo + hi) / 2.;
                        if ease_progress(&self.keys[a], &self.keys[b], m) < want { lo = m } else { hi = m }
                    }
                    lo
                }).collect();
                for (k, x) in ts.into_iter().enumerate() {
                    // Tetap berurutan walau dua titik berimpit.
                    let x = x.clamp((k + 1) as f64 * 1e-3, 1. - (b - a - 1 - k) as f64 * 1e-3);
                    self.keys[a + 1 + k].t = t0 + (t1 - t0) * x;
                }
            }
            i = b;
        }
    }
    /// Tangen spasial keyframe ke-`i`: manual bila ada, Catmull-Rom bila otomatis.
    pub fn tangent(&self, i: usize, out: bool) -> [f64; 3] {
        let n = self.keys.len();
        if let Some(t) = if out { self.keys[i].to } else { self.keys[i].ti } {
            return t;
        }
        if !self.keys[i].smooth || i == 0 || i + 1 >= n {
            return [0.; 3];
        }
        let (a, b) = (self.keys[i - 1].v.v3(), self.keys[i + 1].v.v3());
        let k = if out { 1. / 6. } else { -1. / 6. };
        [(b[0] - a[0]) * k, (b[1] - a[1]) * k, (b[2] - a[2]) * k]
    }
    /// Apakah properti ini punya lintasan di ruang komposisi.
    pub fn spatial(&self) -> bool {
        matches!(self.key.as_str(), "position" | "target" | "anchor") && !matches!(self.value, Value::Num(_)) && self.split.is_none()
    }
    fn is_curved(&self, i: usize) -> bool {
        let (a, b) = (&self.keys[i], &self.keys[i + 1]);
        self.spatial() && (a.smooth || b.smooth || a.to.is_some() || b.ti.is_some())
    }
    fn arc_pt(&self, i: usize, u: f64) -> [f64; 3] {
        let (pa, pb, ta, tb) = (self.keys[i].v.v3(), self.keys[i + 1].v.v3(), self.tangent(i, true), self.tangent(i + 1, false));
        let v = 1. - u;
        let w = [v * v * v, 3. * v * v * u, 3. * v * u * u, u * u * u];
        std::array::from_fn(|k| w[0] * pa[k] + w[1] * (pa[k] + ta[k]) + w[2] * (pb[k] + tb[k]) + w[3] * pb[k])
    }
    /// Panjang kumulatif lintasan segmen `i`.
    fn arc(&self, i: usize) -> [f64; ARC + 1] {
        let mut len = [0.; ARC + 1];
        let mut prev = self.arc_pt(i, 0.);
        for k in 1..=ARC {
            let c = self.arc_pt(i, k as f64 / ARC as f64);
            len[k] = len[k - 1] + ((c[0] - prev[0]).powi(2) + (c[1] - prev[1]).powi(2) + (c[2] - prev[2]).powi(2)).sqrt();
            prev = c;
        }
        len
    }
    /// Nilai pada segmen `i` untuk progres `p`; lintasan melengkung diparameterkan panjang busur.
    pub fn segment(&self, i: usize, p: f64) -> Value {
        let (a, b) = (&self.keys[i], &self.keys[i + 1]);
        if !self.is_curved(i) {
            return a.v.lerp(&b.v, p);
        }
        let len = self.arc(i);
        if !(0. ..=1.).contains(&p) || len[ARC] < 1e-9 {
            return a.v.lerp(&b.v, p);
        }
        let want = p * len[ARC];
        let k = len.partition_point(|l| *l < want).clamp(1, ARC);
        let f = (want - len[k - 1]) / (len[k] - len[k - 1]).max(1e-12);
        a.v.with_comps(&self.arc_pt(i, (k as f64 - 1. + f) / ARC as f64))
    }
    /// Nilai keyframe pada waktu lokal `t`, tanpa ekspresi.
    pub fn at(&self, t: f64) -> Value {
        if let Some(s) = &self.split {
            return Value::V3(std::array::from_fn(|i| s[i].at(t).num()));
        }
        match self.keys.len() {
            0 => self.value.clone(),
            _ if t <= self.keys[0].t => self.keys[0].v.clone(),
            n if t >= self.keys[n - 1].t => self.keys[n - 1].v.clone(),
            _ => {
                let i = self.keys.partition_point(|k| k.t <= t) - 1;
                let (j, e) = self.run(i);
                if e - j > 1 {
                    // Rangkaian roving: satu easing untuk seluruh lintasan.
                    let (a, b) = (&self.keys[j], &self.keys[e]);
                    let len: Vec<f64> = (j..e).map(|k| self.arc_len(k)).collect();
                    let mut d = ease_progress(a, b, (t - a.t) / (b.t - a.t).max(1e-9)) * len.iter().sum::<f64>();
                    for (k, l) in len.iter().enumerate() {
                        if d <= *l || k + 1 == len.len() {
                            return self.segment(j + k, if *l > 1e-9 { d / l } else { 0. });
                        }
                        d -= l;
                    }
                }
                let (a, b) = (&self.keys[i], &self.keys[i + 1]);
                let p = ease_progress(a, b, (t - a.t) / (b.t - a.t).max(1e-9));
                self.segment(i, p)
            }
        }
    }
    pub fn speed(&self, t: f64) -> f64 {
        let h = 1e-3;
        self.at(t + h).dist(&self.at(t - h)) / (2. * h)
    }
}

#[cfg(test)]
mod tests {
    fn path() -> Prop {
        let mut p = Prop::new(1, "position", Value::V3([0.; 3]));
        for (t, x, y) in [(0., 0., 0.), (0.2, 100., 0.), (0.4, 100., 300.), (2., 400., 300.)] {
            p.set_key(t, Value::V3([x, y, 0.]));
        }
        p
    }
    #[test]
    fn manual_tangents_bend_the_path() {
        let mut p = path();
        p.keys[0].to = Some([0., -120., 0.]);
        p.keys[1].ti = Some([0., -120., 0.]);
        let m = p.at(0.1).v2();
        assert!((m[0] - 50.).abs() < 1. && (m[1] + 90.).abs() < 1., "{m:?}");
        assert_eq!(p.at(0.2).v2(), [100., 0.]);
        // Berkas lama tanpa bidang baru tetap terbaca.
        let k: Key = serde_json::from_str(r#"{"t":1.0,"v":{"Num":2.0},"interp":"Linear","hin":{"x":0.3,"y":0.0},"hout":{"x":0.3,"y":0.0}}"#).unwrap();
        assert!(k.ti.is_none() && !k.rove);
    }
    #[test]
    fn roving_gives_even_speed_and_eases_as_one() {
        let mut p = path();
        p.keys[1].rove = true;
        p.keys[2].rove = true;
        p.retime();
        // Panjang 100 + 300 + 300 selama 2 detik.
        assert!((p.keys[1].t - 2. * 100. / 700.).abs() < 1e-3 && (p.keys[2].t - 2. * 400. / 700.).abs() < 1e-3);
        let v: Vec<f64> = [0.1, 0.6, 1.5].iter().map(|t| p.speed(*t)).collect();
        assert!(v.iter().all(|x| (x - 350.).abs() < 1.), "{v:?}");
        assert!(p.at(p.keys[1].t).dist(&p.keys[1].v) < 0.5);
        p.keys[0].interp = Interp::Bezier;
        p.retime();
        assert!(p.speed(0.05) < 60. && p.speed(1.) > 400.);
        assert!(p.at(p.keys[2].t).dist(&p.keys[2].v) < 0.5, "keyframe tetap dilewati");
    }
    #[test]
    fn separate_dimensions_round_trip() {
        let mut p = path();
        let v = |p: &Prop| [0., 0.1, 0.3, 1.1, 2.].map(|t| p.at(t).v3());
        let a = v(&p);
        p.separate([7, 8, 9]);
        assert_eq!(v(&p), a);
        assert!(p.animated() && p.keys.is_empty());
        let s = p.split.as_ref().unwrap();
        assert!(s[0].keys.len() == 4 && s[2].keys.is_empty());
        p.set(1., Value::V3([999., p.at(1.).v3()[1], 0.]));
        assert_eq!(p.split.as_ref().unwrap()[1].keys.len(), 4, "sumbu Y tidak ikut berubah");
        assert_eq!(p.at(1.).v2()[0], 999.);
        let b = v(&p);
        p.join();
        assert!(p.split.is_none());
        assert!(v(&p).iter().zip(&b).all(|(a, b)| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6)));
    }
    use super::*;
    fn prop(interp: Interp) -> Prop {
        let mut p = Prop::new(1, "opacity", Value::Num(0.));
        p.set_key(0., Value::Num(0.));
        p.set_key(1., Value::Num(100.));
        p.keys.iter_mut().for_each(|k| k.interp = interp);
        p
    }
    #[test]
    fn linear_hold_and_clamp() {
        assert!((prop(Interp::Linear).at(0.25).num() - 25.).abs() < 1e-9);
        assert_eq!(prop(Interp::Hold).at(0.99).num(), 0.);
        assert_eq!(prop(Interp::Linear).at(-1.).num(), 0.);
        assert_eq!(prop(Interp::Linear).at(9.).num(), 100.);
    }
    #[test]
    fn bezier_is_symmetric_and_monotonic() {
        let p = prop(Interp::Bezier);
        assert!((p.at(0.5).num() - 50.).abs() < 1e-6);
        assert!(p.at(0.1).num() < 5.);
        let mut last = -1.;
        for i in 0..=100 {
            let v = p.at(i as f64 / 100.).num();
            assert!(v >= last - 1e-9);
            last = v;
        }
    }
    #[test]
    fn extreme_influence_is_stable() {
        let mut p = prop(Interp::Bezier);
        p.keys[0].hout.x = 1.;
        p.keys[1].hin.x = 1.;
        for i in 0..=1000 {
            let v = p.at(i as f64 / 1000.).num();
            assert!((-1e-6..=100. + 1e-6).contains(&v), "{v}");
        }
    }
    #[test]
    fn smooth_path_has_constant_speed() {
        let mut p = Prop::new(1, "position", Value::V3([0.; 3]));
        for (t, x, y) in [(0., 0., 0.), (1., 100., 100.), (2., 200., 0.)] {
            p.set_key(t, Value::V3([x, y, 0.]));
        }
        p.keys.iter_mut().for_each(|k| k.smooth = true);
        let (a, b) = (p.speed(0.3), p.speed(0.7));
        assert!((a - b).abs() / a < 0.05, "{a} {b}");
        assert_eq!(p.at(1.).v2(), [100., 100.]);
    }
    #[test]
    fn set_key_replaces_same_time() {
        let mut p = prop(Interp::Linear);
        p.set(1., Value::Num(7.));
        assert_eq!(p.keys.len(), 2);
        assert_eq!(p.keys[1].v.num(), 7.);
    }
}
