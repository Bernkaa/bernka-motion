use serde::{Deserialize, Serialize};

/// Titik Bézier; `i` dan `o` adalah tangen masuk/keluar relatif terhadap `p`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BPt {
    pub p: [f64; 2],
    pub i: [f64; 2],
    pub o: [f64; 2],
}
impl BPt {
    pub fn corner(x: f64, y: f64) -> Self {
        BPt { p: [x, y], i: [0.; 2], o: [0.; 2] }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BPath {
    pub pts: Vec<BPt>,
    pub closed: bool,
}

/// Konstanta pendekatan lingkaran dengan empat kurva kubik.
pub const KAPPA: f64 = 0.552_284_749_8;

impl BPath {
    pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Self {
        BPath {
            pts: vec![BPt::corner(x, y), BPt::corner(x + w, y), BPt::corner(x + w, y + h), BPt::corner(x, y + h)],
            closed: true,
        }
    }
    pub fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Self {
        let (kx, ky) = (rx * KAPPA, ry * KAPPA);
        let p = |x, y, ix, iy| BPt { p: [x, y], i: [ix, iy], o: [-ix, -iy] };
        BPath {
            pts: vec![p(cx, cy - ry, -kx, 0.), p(cx + rx, cy, 0., -ky), p(cx, cy + ry, kx, 0.), p(cx - rx, cy, 0., ky)],
            closed: true,
        }
    }
    /// Segmen kubik absolut (p0, c0, c1, p1).
    pub fn segments(&self) -> Vec<[[f64; 2]; 4]> {
        let n = self.pts.len();
        if n < 2 {
            return vec![];
        }
        let m = if self.closed { n } else { n - 1 };
        (0..m)
            .map(|k| {
                let (a, b) = (&self.pts[k], &self.pts[(k + 1) % n]);
                [a.p, [a.p[0] + a.o[0], a.p[1] + a.o[1]], [b.p[0] + b.i[0], b.p[1] + b.i[1]], b.p]
            })
            .collect()
    }
    pub fn flatten(&self, steps: usize) -> Vec<[f64; 2]> {
        let mut out = vec![];
        for s in self.segments() {
            for k in 0..steps {
                out.push(cubic(&s, k as f64 / steps as f64));
            }
        }
        if !self.closed {
            if let Some(l) = self.pts.last() {
                out.push(l.p);
            }
        }
        out
    }
    pub fn lerp(&self, o: &BPath, t: f64) -> BPath {
        if self.pts.len() != o.pts.len() {
            return if t < 0.5 { self.clone() } else { o.clone() };
        }
        let l = |a: [f64; 2], b: [f64; 2]| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        BPath {
            pts: self.pts.iter().zip(&o.pts).map(|(a, b)| BPt { p: l(a.p, b.p), i: l(a.i, b.i), o: l(a.o, b.o) }).collect(),
            closed: self.closed,
        }
    }
}

pub fn cubic(s: &[[f64; 2]; 4], t: f64) -> [f64; 2] {
    let u = 1. - t;
    let w = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
    let mut r = [0.; 2];
    for k in 0..4 {
        r[0] += w[k] * s[k][0];
        r[1] += w[k] * s[k][1];
    }
    r
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Value {
    Num(f64),
    V2([f64; 2]),
    V3([f64; 3]),
    Color([f64; 4]),
    Path(BPath),
    Text(String),
    /// Titik kurva (0..1) untuk efek Curves.
    Curve(Vec<[f64; 2]>),
    /// Hasil pelacakan atau seleksi.
    Data(crate::data::Blob),
}

impl Value {
    pub fn num(&self) -> f64 {
        self.comps().first().copied().unwrap_or(0.)
    }
    pub fn v2(&self) -> [f64; 2] {
        let c = self.v3();
        [c[0], c[1]]
    }
    pub fn v3(&self) -> [f64; 3] {
        match self {
            Value::Num(n) => [*n; 3],
            Value::V2(v) => [v[0], v[1], 0.],
            Value::V3(v) => *v,
            Value::Color(c) => [c[0], c[1], c[2]],
            _ => [0.; 3],
        }
    }
    pub fn color(&self) -> [f64; 4] {
        match self {
            Value::Color(c) => *c,
            v => {
                let c = v.v3();
                [c[0], c[1], c[2], 1.]
            }
        }
    }
    pub fn text(&self) -> &str {
        if let Value::Text(s) = self { s } else { "" }
    }
    pub fn data(&self) -> Option<&crate::data::Blob> {
        if let Value::Data(d) = self { Some(d) } else { None }
    }
    pub fn path(&self) -> Option<&BPath> {
        if let Value::Path(p) = self { Some(p) } else { None }
    }
    pub fn comps(&self) -> Vec<f64> {
        match self {
            Value::Num(n) => vec![*n],
            Value::V2(v) => v.to_vec(),
            Value::V3(v) => v.to_vec(),
            Value::Color(v) => v.to_vec(),
            _ => vec![],
        }
    }
    /// Bangun nilai bertipe sama dengan `self` dari komponen angka.
    pub fn with_comps(&self, c: &[f64]) -> Value {
        let g = |i: usize| c.get(i).copied();
        match self {
            Value::Num(n) => Value::Num(g(0).unwrap_or(*n)),
            Value::V2(v) => Value::V2([g(0).unwrap_or(v[0]), g(1).unwrap_or(v[1])]),
            Value::V3(v) => Value::V3([g(0).unwrap_or(v[0]), g(1).unwrap_or(v[1]), g(2).unwrap_or(v[2])]),
            Value::Color(v) => Value::Color([g(0).unwrap_or(v[0]), g(1).unwrap_or(v[1]), g(2).unwrap_or(v[2]), g(3).unwrap_or(v[3])]),
            v => v.clone(),
        }
    }
    pub fn lerp(&self, o: &Value, t: f64) -> Value {
        match (self, o) {
            (Value::Path(a), Value::Path(b)) => Value::Path(a.lerp(b, t)),
            (Value::Text(_), _) => self.clone(),
            (Value::Curve(a), Value::Curve(b)) if a.len() == b.len() => {
                Value::Curve(a.iter().zip(b).map(|(a, b)| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]).collect())
            }
            _ => {
                let (a, b) = (self.comps(), o.comps());
                if a.is_empty() {
                    return self.clone();
                }
                self.with_comps(&a.iter().zip(&b).map(|(a, b)| a + (b - a) * t).collect::<Vec<_>>())
            }
        }
    }
    pub fn dist(&self, o: &Value) -> f64 {
        self.comps().iter().zip(o.comps()).map(|(a, b)| (a - b) * (a - b)).sum::<f64>().sqrt()
    }
}

/// Gradasi `posisi:rrggbb` menjadi daftar berurutan; teks rusak dilewati.
pub fn gradient(s: &str) -> Vec<(f32, [f32; 3])> {
    let mut v: Vec<(f32, [f32; 3])> = s.split_whitespace().filter_map(|q| {
        let (p, h) = q.split_once(':')?;
        let h = u32::from_str_radix(h, 16).ok().filter(|_| h.len() == 6)?;
        Some((p.parse::<f32>().ok()?.clamp(0., 1.), [16, 8, 0].map(|k| (h >> k & 255) as f32 / 255.)))
    }).collect();
    v.sort_by(|a, b| a.0.total_cmp(&b.0));
    if v.is_empty() { v.push((0., [1.; 3])) }
    v
}
pub fn gradient_text(v: &[(f32, [f32; 3])]) -> String {
    v.iter().map(|(p, c)| format!("{:.3}:{}", p, c.map(|c| format!("{:02x}", (c.clamp(0., 1.) * 255.).round() as u8)).concat())).collect::<Vec<_>>().join(" ")
}
pub fn gradient_at(v: &[(f32, [f32; 3])], t: f32) -> [f32; 3] {
    let i = v.partition_point(|q| q.0 <= t);
    if i == 0 { return v[0].1 }
    if i >= v.len() { return v[v.len() - 1].1 }
    let ((a, x), (b, y)) = (v[i - 1], v[i]);
    let f = (t - a) / (b - a).max(1e-6);
    std::array::from_fn(|k| x[k] + (y[k] - x[k]) * f)
}
