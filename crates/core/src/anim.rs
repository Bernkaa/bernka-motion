use crate::value::{cubic, Value};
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
}
impl Key {
    pub fn new(t: f64, v: Value) -> Self {
        Key { t, v, interp: Interp::Linear, hin: EASE, hout: EASE, smooth: false }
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
}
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

impl Prop {
    pub fn new(uid: u64, key: &str, value: Value) -> Self {
        Prop { uid, key: key.into(), value, keys: vec![], expr: None, expr_on: true }
    }
    pub fn animated(&self) -> bool {
        !self.keys.is_empty()
    }
    pub fn key_at(&self, t: f64) -> Option<usize> {
        self.keys.iter().position(|k| (k.t - t).abs() < KEY_EPS)
    }
    /// Pasang nilai: membuat/memperbarui keyframe bila beranimasi, selain itu nilai statis.
    pub fn set(&mut self, t: f64, v: Value) {
        if self.keys.is_empty() {
            self.value = v;
        } else {
            self.set_key(t, v);
        }
    }
    pub fn set_key(&mut self, t: f64, v: Value) -> usize {
        if let Some(i) = self.key_at(t) {
            self.keys[i].v = v;
            return i;
        }
        let i = self.keys.partition_point(|k| k.t < t);
        let mut k = Key::new(t, v);
        // Warisi gaya interpolasi tetangga supaya easing tidak patah di tengah.
        if let Some(p) = i.checked_sub(1).and_then(|p| self.keys.get(p)) {
            k.interp = p.interp;
            k.smooth = p.smooth;
        }
        self.keys.insert(i, k);
        i
    }
    pub fn sort_keys(&mut self) {
        self.keys.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.keys.dedup_by(|b, a| (a.t - b.t).abs() < KEY_EPS);
    }
    /// Tangen spasial Catmull-Rom untuk keyframe ke-`i`.
    fn tangent(&self, i: usize) -> [f64; 3] {
        let n = self.keys.len();
        if !self.keys[i].smooth || i == 0 || i + 1 >= n {
            return [0.; 3];
        }
        let (a, b) = (self.keys[i - 1].v.v3(), self.keys[i + 1].v.v3());
        [(b[0] - a[0]) / 6., (b[1] - a[1]) / 6., (b[2] - a[2]) / 6.]
    }
    fn is_curved(&self, i: usize) -> bool {
        self.key.contains("position") && (self.keys[i].smooth || self.keys[i + 1].smooth) && !matches!(self.keys[i].v, Value::Num(_))
    }
    /// Nilai pada segmen `i` untuk progres `p`; lintasan melengkung diparameterkan panjang busur.
    pub fn segment(&self, i: usize, p: f64) -> Value {
        let (a, b) = (&self.keys[i], &self.keys[i + 1]);
        if !self.is_curved(i) {
            return a.v.lerp(&b.v, p);
        }
        let (pa, pb, ta, tb) = (a.v.v3(), b.v.v3(), self.tangent(i), self.tangent(i + 1));
        let at = |u: f64| {
            let xy = cubic(&[[pa[0], pa[1]], [pa[0] + ta[0], pa[1] + ta[1]], [pb[0] - tb[0], pb[1] - tb[1]], [pb[0], pb[1]]], u);
            let z = cubic(&[[pa[2], 0.], [pa[2] + ta[2], 0.], [pb[2] - tb[2], 0.], [pb[2], 0.]], u)[0];
            [xy[0], xy[1], z]
        };
        const N: usize = 32;
        let mut len = [0.; N + 1];
        let mut prev = at(0.);
        for k in 1..=N {
            let c = at(k as f64 / N as f64);
            len[k] = len[k - 1] + ((c[0] - prev[0]).powi(2) + (c[1] - prev[1]).powi(2) + (c[2] - prev[2]).powi(2)).sqrt();
            prev = c;
        }
        if !(0. ..=1.).contains(&p) || len[N] < 1e-9 {
            return a.v.lerp(&b.v, p);
        }
        let want = p * len[N];
        let k = len.partition_point(|l| *l < want).clamp(1, N);
        let f = (want - len[k - 1]) / (len[k] - len[k - 1]).max(1e-12);
        a.v.with_comps(&at((k as f64 - 1. + f) / N as f64))
    }
    /// Nilai keyframe pada waktu lokal `t`, tanpa ekspresi.
    pub fn at(&self, t: f64) -> Value {
        match self.keys.len() {
            0 => self.value.clone(),
            _ if t <= self.keys[0].t => self.keys[0].v.clone(),
            n if t >= self.keys[n - 1].t => self.keys[n - 1].v.clone(),
            _ => {
                let i = self.keys.partition_point(|k| k.t <= t) - 1;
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
