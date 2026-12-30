//! Plugin buatan pengguna: rangkaian efek dengan kendali pilihan, dibagikan sebagai satu berkas `.bmplugin`.
//! Isinya hanya data, tidak ada kode mesin, jadi aman dipasang dari orang lain.
use crate::model::*;
use crate::registry::{self, group_spec, prop_spec, Def, GSpec, PKind, PSpec, AUD, D3};
use crate::value::Value;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

pub const EXT: &str = "bmplugin";
/// Awalan jenis efek buatan pengguna.
pub const PREFIX: &str = "fx.my:";
pub const FORMAT: u32 = 1;

/// Satu berkas: paket berisi satu atau beberapa efek.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pack {
    pub format: u32,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub about: String,
    pub effects: Vec<Effect>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    /// Pengenal tetap; proyek merujuk ke sini.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// Ukuran layer saat dibuat; titik diskalakan ke layer tujuan.
    pub size: [f64; 2],
    pub chain: Vec<Group>,
    pub controls: Vec<Control>,
}
/// Satu kendali yang terlihat pemakai; bisa menggerakkan beberapa pengaturan sekaligus.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub key: String,
    pub label: String,
    pub to: Vec<Target>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Target {
    /// Urutan grup di setiap tingkat, dari rangkaian ke dalam.
    pub at: Vec<usize>,
    pub prop: String,
}

static DEFS: RwLock<Option<HashMap<String, Arc<Effect>>>> = RwLock::new(None);

/// Efek yang masuk akal di dalam plugin.
pub fn usable(kind: &str) -> bool {
    kind.starts_with("fx.") && !kind.starts_with(PREFIX) && !matches!(kind, "fx.roto" | "fx.planar" | "fx.puppet" | "fx.camtrack")
        && group_spec(kind).is_some_and(|s| s.cat != D3 && s.cat != AUD && s.cat != registry::CTL)
}
/// Pengaturan yang bisa dijadikan kendali.
pub fn exposable(kind: &str, key: &str) -> bool {
    prop_spec(kind, key).is_some_and(|s| !matches!(s.kind, PKind::Data | PKind::Button | PKind::Path))
}
fn walk<'a>(v: &'a [Group], at: &[usize]) -> Option<&'a Group> {
    let (i, rest) = at.split_first()?;
    let mut g = v.get(*i)?;
    for i in rest { g = g.groups().nth(*i)? }
    Some(g)
}
fn walk_mut<'a>(v: &'a mut [Group], at: &[usize]) -> Option<&'a mut Group> {
    let (i, rest) = at.split_first()?;
    let mut g = v.get_mut(*i)?;
    for i in rest { g = g.items.iter_mut().filter_map(|n| match n { Node::Group(g) => Some(g), _ => None }).nth(*i)? }
    Some(g)
}
fn has(g: &Group, u: u64) -> bool {
    g.items.iter().any(|n| match n { Node::Prop(p) => p.uid == u, Node::Group(g) => has(g, u) })
}
fn each(g: &mut Group, f: &mut dyn FnMut(&str, &mut crate::Prop)) {
    let k = g.kind.clone();
    for n in &mut g.items { match n { Node::Prop(p) => f(&k, p), Node::Group(g) => each(g, f) } }
}
fn relative(kind: &str, key: &str) -> bool {
    prop_spec(kind, key).is_some_and(|s| matches!(s.def, Def::Rel(..)))
}
fn stretch(v: &Value, k: [f64; 2]) -> Value {
    let q = v.v2();
    Value::V2([q[0] * k[0], q[1] * k[1]])
}
impl Effect {
    pub fn kind(&self) -> String { format!("{PREFIX}{}", self.id) }
    pub fn target(&self, c: &Control) -> Option<(&Group, &crate::Prop)> {
        c.to.iter().find_map(|t| { let g = walk(&self.chain, &t.at)?; Some((g, g.prop(&t.prop)?)) })
    }
    /// Rangkaian siap pakai untuk layer berukuran `size`; `set` memberi nilai tiap kendali.
    pub fn build(&self, size: [f64; 2], set: &dyn Fn(&str) -> Option<Value>) -> Vec<Group> {
        let mut v = self.chain.clone();
        let k = [size[0] / self.size[0].max(1.), size[1] / self.size[1].max(1.)];
        if k != [1., 1.] {
            for g in &mut v { each(g, &mut |kind, p| if relative(kind, &p.key) { p.value = stretch(&p.value, k); for q in &mut p.keys { q.v = stretch(&q.v, k) } }) }
        }
        for c in &self.controls {
            let Some(x) = set(&c.key) else { continue };
            for t in &c.to { if let Some(p) = walk_mut(&mut v, &t.at).and_then(|g| g.prop_mut(&t.prop)) { p.value = x.clone(); p.keys.clear(); p.split = None } }
        }
        v
    }
    /// Apakah hasilnya bergantung pada waktu.
    pub fn moving(&self, f: &dyn Fn(&str) -> bool) -> bool {
        fn any(g: &Group, f: &dyn Fn(&str) -> bool) -> bool { f(&g.kind) || g.items.iter().any(|n| match n { Node::Prop(p) => p.animated() || p.expr.is_some(), Node::Group(g) => any(g, f) }) }
        self.chain.iter().any(|g| any(g, f))
    }
    fn check(&mut self) -> Result<(), String> {
        if self.id.is_empty() || self.id.len() > 80 || !self.id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') { return Err("Pengenal efek tidak sah".into()) }
        if self.name.trim().is_empty() || self.chain.is_empty() { return Err("Efeknya tidak punya nama atau isi".into()) }
        if self.chain.len() > 60 || self.controls.len() > 120 { return Err("Isinya terlalu banyak".into()) }
        if !self.size.iter().all(|v| v.is_finite() && *v >= 1.) { return Err("Ukuran asal tidak sah".into()) }
        for g in &mut self.chain {
            if !g.kind.starts_with(registry::PLUGIN) && !usable(&g.kind) { return Err(format!("{} tidak bisa dipakai di dalam plugin, atau butuh Bernka Motion versi lebih baru", g.name)) }
            registry::migrate(g, self.size);
        }
        let mut c = std::mem::take(&mut self.controls);
        c.iter_mut().for_each(|c| c.to.retain(|t| walk(&self.chain, &t.at).is_some_and(|g| g.prop(&t.prop).is_some() && exposable(&g.kind, &t.prop))));
        c.retain(|c| !c.to.is_empty() && c.key != "mix");
        self.controls = c;
        Ok(())
    }
    fn spec(&self, pack: &str) -> GSpec {
        let s = |t: &str| -> &'static str { Box::leak(t.to_string().into_boxed_str()) };
        let mut v: Vec<PSpec> = self.controls.iter().filter_map(|c| {
            let (g, p) = self.target(c)?;
            let o = prop_spec(&g.kind, &p.key)?;
            let def = match (&p.value, o.def) {
                (Value::Num(v), _) => Def::N(*v),
                (Value::V2(v), Def::Rel(..)) => Def::Rel(v[0] / self.size[0], v[1] / self.size[1]),
                (Value::V2(v), _) => Def::P2(v[0], v[1]),
                (Value::V3(v), _) => Def::P3(v[0], v[1], v[2]),
                (Value::Color(v), _) => Def::C4(v[0], v[1], v[2], v[3]),
                (Value::Text(t), _) => Def::T(s(t)),
                (_, d) => d,
            };
            Some(PSpec { key: s(&c.key), label: s(&c.label), kind: o.kind, def })
        }).collect();
        v.push(PSpec { key: "mix", label: "Strength", kind: PKind::Percent(0., 100.), def: Def::N(100.) });
        GSpec { kind: s(&self.kind()), label: s(&self.name), cat: s(pack), props: Box::leak(v.into_boxed_slice()) }
    }
}
impl Pack {
    pub fn from_json(s: &str) -> Result<Pack, String> {
        let mut p: Pack = serde_json::from_str(s).map_err(|e| format!("Berkas plugin rusak: {e}"))?;
        if p.format > FORMAT { return Err("Plugin ini dibuat dengan Bernka Motion versi lebih baru".into()) }
        if p.name.trim().is_empty() || p.effects.is_empty() || p.effects.len() > 400 { return Err("Paket plugin kosong atau tidak sah".into()) }
        for e in &mut p.effects { e.check().map_err(|m| format!("{}: {m}", e.name))? }
        Ok(p)
    }
    pub fn to_json(&self) -> String { serde_json::to_string_pretty(self).unwrap_or_default() }
}
pub fn read(f: &Path) -> Result<Pack, String> {
    if std::fs::metadata(f).map_err(|e| e.to_string())?.len() > 16 << 20 { return Err("Berkas plugin terlalu besar".into()) }
    Pack::from_json(&std::fs::read_to_string(f).map_err(|e| e.to_string())?)
}
/// Daftarkan ulang semua paket di folder; yang rusak dilaporkan tanpa mengganggu yang lain.
pub fn load(dir: &Path) -> Vec<(PathBuf, Result<Pack, String>)> {
    let mut f: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXT))).collect();
    f.sort();
    let v: Vec<_> = f.into_iter().map(|f| { let r = read(&f); (f, r) }).collect();
    install(v.iter().filter_map(|x| x.1.as_ref().ok()));
    v
}
/// Ganti seluruh efek buatan pengguna yang terdaftar.
pub fn install<'a>(packs: impl Iterator<Item = &'a Pack>) {
    let (mut m, mut s) = (HashMap::new(), vec![]);
    for p in packs { for e in &p.effects { if !m.contains_key(&e.kind()) { s.push(e.spec(&p.name)); m.insert(e.kind(), Arc::new(e.clone())); } } }
    *DEFS.write().unwrap() = Some(m);
    registry::unregister(PREFIX);
    registry::register(s);
}
pub fn find(kind: &str) -> Option<Arc<Effect>> {
    DEFS.read().unwrap().as_ref()?.get(kind).cloned()
}
/// Sidik isi plugin yang dipakai, supaya cache frame lama tidak terpakai setelah plugin diubah.
pub fn mark(kind: &str) -> String {
    find(kind).and_then(|e| serde_json::to_string(&*e).ok()).unwrap_or_default()
}
/// Nilai awal yang tidak bisa ditulis di spesifikasi, misalnya kurva.
pub(crate) fn fill(g: &mut Group) {
    let Some(e) = find(&g.kind) else { return };
    for c in &e.controls { if let Some((_, p)) = e.target(c) { if matches!(p.value, Value::Curve(_)) { let v = p.value.clone(); if let Some(q) = g.prop_mut(&c.key) { q.value = v } } } }
}
/// Bahan untuk membuat satu efek: efek terpilih dan pengaturan (uid) yang ditampilkan beserta namanya.
pub fn make(id: &str, name: &str, about: &str, size: [f64; 2], fx: &[Group], show: &[(u64, String)], at: f64) -> Result<Effect, String> {
    if fx.is_empty() { return Err("Pilih minimal satu efek".into()) }
    let mut chain: Vec<Group> = vec![];
    // Plugin di dalam plugin diuraikan supaya berkasnya berdiri sendiri.
    for g in fx {
        if let Some(e) = find(&g.kind) {
            if show.iter().any(|s| has(g, s.0)) { return Err(format!("Uraikan {} dulu (Edit di tab Installed) supaya pengaturannya bisa dipilih", g.name)) }
            chain.extend(e.build(size, &|k| g.prop(k).map(|p| p.at(at))));
        } else { chain.push(g.clone()) }
    }
    let mut controls: Vec<Control> = vec![];
    fn seek(g: &Group, u: u64, at: &mut Vec<usize>) -> Option<(String, String)> {
        for n in &g.items { if let Node::Prop(p) = n { if p.uid == u { return Some((g.kind.clone(), p.key.clone())) } } }
        for (i, x) in g.groups().enumerate() { at.push(i); if let Some(r) = seek(x, u, at) { return Some(r) } at.pop(); }
        None
    }
    for (u, label) in show {
        let Some((path, kind, prop)) = chain.iter().enumerate().find_map(|(i, g)| { let mut p = vec![i]; seek(g, *u, &mut p).map(|r| (p, r.0, r.1)) }) else { continue };
        if !exposable(&kind, &prop) { continue }
        let label = if label.trim().is_empty() { prop_spec(&kind, &prop).map_or(prop.clone(), |s| s.label.to_string()) } else { label.trim().to_string() };
        let t = Target { at: path, prop };
        // Nama kendali yang sama pada jenis yang sama berarti satu kendali untuk semuanya.
        let same = |c: &Control| c.label == label && c.to.first().and_then(|q| { let g = walk(&chain, &q.at)?; prop_spec(&g.kind, &q.prop) }).map(|s| s.kind) == prop_spec(&kind, &t.prop).map(|s| s.kind);
        match controls.iter_mut().find(|c| same(c)) { Some(c) => c.to.push(t), None => controls.push(Control { key: format!("k{}", controls.len() + 1), label, to: vec![t] }) }
    }
    // Rujukan ke layer dan ekspresi hanya berlaku di proyek asal.
    for g in &mut chain { each(g, &mut |k, p| { p.expr = None; if prop_spec(k, &p.key).is_some_and(|s| s.kind == PKind::Layer) { p.value = Value::Num(0.); p.keys.clear() } }) }
    for c in &controls { for t in &c.to { if let Some(p) = walk_mut(&mut chain, &t.at).and_then(|g| g.prop_mut(&t.prop)) { p.value = p.at(at); p.keys.clear(); p.split = None } } }
    let mut e = Effect { id: id.into(), name: name.trim().into(), about: about.trim().into(), size, chain, controls };
    e.check()?;
    Ok(e)
}
/// Pengenal baru dari nama; akhiran acak membedakan karya orang lain yang bernama sama.
pub fn new_id(name: &str) -> String {
    let s: String = name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).take(40).collect();
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64);
    format!("{}-{:08x}", s.trim_matches('-'), (t ^ (t >> 29)) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::new_group;
    #[test]
    fn a_plugin_survives_its_file_and_scales_to_the_layer() {
        let s = [1000., 500.];
        let (mut a, mut b) = (new_group("fx.gaussian", s), new_group("fx.bulge", s));
        a.prop_mut("radius").unwrap().value = Value::Num(12.);
        let pt = b.items.iter().find_map(|n| match n { Node::Prop(p) if relative("fx.bulge", &p.key) => Some(p.uid), _ => None }).unwrap();
        b.items.iter_mut().for_each(|n| if let Node::Prop(p) = n { if p.uid == pt { p.value = Value::V2([250., 250.]) } });
        let c = new_group("fx.gaussian", s);
        let show = vec![(a.prop("radius").unwrap().uid, "Lembut".into()), (c.prop("radius").unwrap().uid, "Lembut".into()), (pt, "Pusat".into())];
        let e = make("uji-1", "Uji", "", s, &[a, b, c], &show, 0.).unwrap();
        assert_eq!(e.controls.len(), 2, "nama yang sama digabung");
        let p = Pack { format: 1, name: "Paket Uji".into(), author: String::new(), about: String::new(), effects: vec![e] };
        let q = Pack::from_json(&p.to_json()).unwrap();
        assert_eq!(p, q);
        install([q].iter());
        let g = new_group("fx.my:uji-1", [2000., 1000.]);
        assert_eq!(g.name, "Uji");
        assert_eq!(g.prop("k1").unwrap().value.num(), 12.);
        assert_eq!(g.prop("k2").unwrap().value.v2(), [500., 500.]);
        let v = find(&g.kind).unwrap().build([2000., 1000.], &|k| if k == "k1" { Some(Value::Num(7.)) } else { None });
        assert!(v[0].prop("radius").unwrap().value.num() == 7. && v[2].prop("radius").unwrap().value.num() == 7.);
        assert!(registry::categories().contains(&"Paket Uji"));
        install(std::iter::empty());
        assert!(group_spec("fx.my:uji-1").is_none());
    }
    #[test]
    fn bad_files_are_refused() {
        for t in ["", "{}", r#"{"format":1,"name":"x","effects":[]}"#, r#"{"format":99,"name":"x","effects":[]}"#, r#"{"format":1,"name":"x","effects":[{"id":"a","name":"a","size":[10,10],"chain":[{"uid":1,"kind":"fx.tidakada","name":"z","items":[]}],"controls":[]}]}"#, r#"{"format":1,"name":"x","effects":[{"id":"../a","name":"a","size":[10,10],"chain":[],"controls":[]}]}"#] { assert!(Pack::from_json(t).is_err(), "{t}") }
        assert!(!usable("fx.my:a") && !usable("fx.replicate") && usable("fx.stack"));
    }
}
