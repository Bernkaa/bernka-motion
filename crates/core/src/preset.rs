//! Preset buatan pengguna: efek, animator teks, dan animasi transform sebuah layer, tersimpan sebagai satu berkas.
use crate::anim::Prop;
use crate::model::*;
use crate::registry::{prop_spec, Def, PKind};
use crate::value::Value;
use serde::{Deserialize, Serialize};

pub const EXT: &str = "bmpreset";
#[derive(Clone, Copy, Debug)]
pub struct Parts {
    pub effects: bool,
    pub animators: bool,
    pub transform: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub format: u32,
    pub name: String,
    /// Ukuran layer asal; titik efek diskalakan ke layer tujuan.
    pub size: [f64; 2],
    #[serde(default)]
    pub effects: Vec<Group>,
    #[serde(default)]
    pub animators: Vec<Group>,
    /// Properti transform beranimasi atau berekspresi, beserta nilai diamnya di layer asal.
    #[serde(default)]
    pub transform: Vec<(Prop, Value)>,
    #[serde(default)]
    pub three_d: bool,
    #[serde(default)]
    pub motion_blur: bool,
}
/// Efek yang menyimpan hasil hitungan untuk satu klip tertentu.
fn personal(kind: &str) -> bool {
    matches!(kind, "fx.roto" | "fx.planar" | "fx.camtrack")
}
/// Kunjungi properti beserta jenis grup pemiliknya, termasuk elemen dan efek di dalam efek.
fn each_in(g: &mut Group, f: &mut dyn FnMut(&str, &mut Prop)) {
    let k = g.kind.clone();
    for n in &mut g.items {
        match n {
            Node::Prop(p) => p.parts_mut().into_iter().for_each(|p| f(&k, p)),
            Node::Group(g) => each_in(g, f),
        }
    }
}
fn times(p: &mut Prop, f: &mut dyn FnMut(&mut f64)) {
    p.keys.iter_mut().for_each(|k| f(&mut k.t));
    if let Some(s) = &mut p.split {
        s.iter_mut().for_each(|p| p.keys.iter_mut().for_each(|k| f(&mut k.t)));
    }
}
impl Preset {
    /// Bagian apa saja yang bisa disimpan dari layer ini.
    pub fn available(l: &Layer) -> Parts {
        Parts {
            effects: l.effects().any(|e| !personal(&e.kind)),
            animators: l.root.child("animators").is_some_and(|g| g.groups().next().is_some()),
            transform: l.transform().items.iter().any(|n| matches!(n, Node::Prop(p) if p.animated() || p.expr.is_some())),
        }
    }
    /// `t` = waktu komposisi sekarang; posisi dan rotasi pada saat itu dianggap posisi diam.
    pub fn capture(l: &Layer, name: &str, t: f64, size: [f64; 2], what: Parts) -> Preset {
        let mut p = Preset { format: FORMAT, name: name.into(), size, effects: vec![], animators: vec![], transform: vec![], three_d: l.three_d, motion_blur: l.motion_blur };
        if what.effects { p.effects = l.effects().filter(|e| !personal(&e.kind)).cloned().collect() }
        if what.animators { p.animators = l.root.child("animators").into_iter().flat_map(|g| g.groups()).cloned().collect() }
        if what.transform {
            let now = l.local(t);
            p.transform = l.transform().items.iter().filter_map(|n| if let Node::Prop(q) = n { (q.animated() || q.expr.is_some()).then(|| (q.clone(), q.at(now))) } else { None }).collect();
        }
        // Waktu dihitung dari keyframe paling awal, sehingga preset selalu mulai di playhead.
        let mut first = f64::MAX;
        p.each(&mut |t| first = first.min(*t));
        if first < f64::MAX { p.each(&mut |t| *t -= first) }
        // Rujukan ke layer lain tidak berlaku di proyek lain.
        for g in &mut p.effects {
            each_in(g, &mut |k, q| if prop_spec(k, &q.key).is_some_and(|s| s.kind == PKind::Layer) { q.value = Value::Num(0.); q.keys.clear(); });
        }
        p
    }
    fn each(&mut self, f: &mut dyn FnMut(&mut f64)) {
        for g in self.effects.iter_mut().chain(&mut self.animators) { g.visit_mut(&mut |p| times(p, f)) }
        for (p, _) in &mut self.transform { times(p, f) }
    }
    /// Pasang ke `l` mulai waktu komposisi `t`. Salah bila tidak ada yang cocok.
    pub fn apply(&self, l: &mut Layer, t: f64, size: [f64; 2]) -> bool {
        let s = l.local(t);
        let k = [0, 1].map(|i| if self.size[i] > 0. { size[i] / self.size[i] } else { 1. });
        let mut c = self.clone();
        c.each(&mut |t| *t += s);
        let mut done = false;
        if let Some(e) = l.root.child_mut("effects").filter(|_| !c.effects.is_empty()) {
            for mut g in c.effects {
                // Titik relatif seperti pusat efek mengikuti ukuran layer baru.
                each_in(&mut g, &mut |kind, p| if prop_spec(kind, &p.key).is_some_and(|s| matches!(s.def, Def::Rel(..))) { map(p, &|v| { let q = v.v2(); Value::V2([q[0] * k[0], q[1] * k[1]]) }) });
                crate::registry::migrate(&mut g, size);
                g.renew();
                e.items.push(Node::Group(g));
            }
            done = true;
        }
        if let Some(a) = l.root.child_mut("animators").filter(|_| !c.animators.is_empty()) {
            for mut g in c.animators {
                crate::registry::migrate(&mut g, size);
                g.renew();
                a.items.push(Node::Group(g));
            }
            done = true;
        }
        for (mut p, rest) in c.transform {
            let Some(q) = l.root.child_mut("transform").and_then(|g| g.prop_mut(&p.key)) else { continue };
            q.join();
            let now = q.at(s);
            if p.split.is_none() {
                match p.key.as_str() {
                    // Gerak dipindahkan relatif terhadap tempat layer tujuan.
                    "position" => { let (a, b) = (rest.v3(), now.v3()); map(&mut p, &|v| { let v = v.v3(); Value::V3([b[0] + (v[0] - a[0]) * k[0], b[1] + (v[1] - a[1]) * k[1], b[2] + v[2] - a[2]]) }) }
                    "anchor" => continue,
                    "scale" => { let (a, b) = (rest.v3(), now.v3()); map(&mut p, &|v| { let v = v.v3(); Value::V3(std::array::from_fn(|i| if a[i].abs() > 1e-6 { b[i] * v[i] / a[i] } else { v[i] })) }) }
                    "rotation" | "rotation_x" | "rotation_y" => { let d = now.num() - rest.num(); map(&mut p, &|v| Value::Num(v.num() + d)) }
                    _ => {}
                }
            } else {
                p.join();
                let (a, b) = (rest.v3(), now.v3());
                map(&mut p, &|v| { let v = v.v3(); Value::V3([b[0] + (v[0] - a[0]) * k[0], b[1] + (v[1] - a[1]) * k[1], b[2] + v[2] - a[2]]) });
            }
            p.uid = q.uid;
            *q = p;
            done = true;
        }
        if done {
            l.motion_blur |= self.motion_blur;
            if self.three_d && !self.transform.is_empty() { l.three_d = true }
        }
        done
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("preset selalu bisa ditulis")
    }
    pub fn from_json(s: &str) -> Result<Preset, String> {
        let p: Preset = serde_json::from_str(s).map_err(|e| format!("Berkas preset rusak: {e}"))?;
        if p.format > FORMAT { return Err(format!("Preset dibuat dengan versi yang lebih baru (format {}).", p.format)) }
        if p.effects.iter().chain(&p.animators).any(|g| crate::registry::group_spec(&g.kind).is_none()) { return Err("Preset memakai efek yang tidak dikenal versi ini.".into()) }
        Ok(p)
    }
}
fn map(p: &mut Prop, f: &dyn Fn(&Value) -> Value) {
    p.value = f(&p.value);
    // Tangen lintasan bersifat relatif, jadi hanya nilainya yang dipetakan.
    p.keys.iter_mut().for_each(|k| k.v = f(&k.v));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::new_group;
    #[test]
    fn preset_moves_between_layers() {
        let s = [1920., 1080.];
        let mut a = Layer::new("A", LayerKind::Solid, 5., s);
        a.tr_mut("position").set_key(1., Value::V3([100., 540., 0.]));
        a.tr_mut("position").set_key(2., Value::V3([960., 540., 0.]));
        a.root.child_mut("effects").unwrap().items.push(Node::Group(new_group("fx.radial", s).with("center", Value::V2([960., 270.]))));
        let p = Preset::capture(&a, "Masuk", 3., s, Preset::available(&a));
        let p = Preset::from_json(&p.to_json()).unwrap();
        let mut b = Layer::new("B", LayerKind::Solid, 5., [1080., 1920.]);
        b.tr_mut("position").value = Value::V3([540., 1500., 0.]);
        assert!(p.apply(&mut b, 0.5, [1080., 1920.]));
        let q = b.tr("position");
        assert_eq!((q.keys[0].t, q.keys[1].t), (0.5, 1.5), "mulai di playhead");
        assert_eq!(q.keys[1].v.v3(), [540., 1500., 0.], "berakhir di tempat layer tujuan");
        assert!((q.keys[0].v.v3()[0] - (540. - 860. * 1080. / 1920.)).abs() < 1e-9);
        let c = b.effects().next().unwrap().prop("center").unwrap().value.v2();
        assert_eq!(c, [540., 480.]);
        assert!(Preset::from_json("{}").is_err());
        // Efek di dalam Effect Stack diperlakukan sama: rujukan layer dilepas, titik ikut ukuran baru.
        let mut st = new_group("fx.stack", s);
        st.items.push(Node::Group(new_group("fx.setmatte", s).with("layer", Value::Num(77.))));
        st.items.push(Node::Group(new_group("fx.radial", s).with("center", Value::V2([960., 270.]))));
        let mut a = Layer::new("A", LayerKind::Solid, 5., s);
        a.root.child_mut("effects").unwrap().items.push(Node::Group(st));
        let p = Preset::capture(&a, "Tumpuk", 0., s, Preset::available(&a));
        let mut b = Layer::new("B", LayerKind::Solid, 5., [1080., 1920.]);
        assert!(p.apply(&mut b, 0., [1080., 1920.]));
        let g = b.effects().next().unwrap();
        assert_eq!(g.child("fx.setmatte").unwrap().prop("layer").unwrap().value.num(), 0.);
        assert_eq!(g.child("fx.radial").unwrap().prop("center").unwrap().value.v2(), [540., 480.]);
    }
}
