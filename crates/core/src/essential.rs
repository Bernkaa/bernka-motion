//! Essential Graphics: properti sebuah komposisi yang boleh diisi ulang di tiap pemakaiannya (Essential Properties).
//!
//! Komposisi menyimpan daftar properti pilihan. Layer yang memakai komposisi itu memiliki grup `essential` berisi
//! salinannya. Selama `follow` menyala, nilainya mengikuti komposisi sumber; begitu diubah, nilai layer yang dipakai.
use crate::eval::eval_prop;
use crate::model::*;
use crate::registry::{prop_spec, PSpec};
use crate::{Prop, Value};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Essential {
    pub name: String,
    /// uid properti di dalam komposisi.
    pub prop: u64,
}
pub const KIND: &str = "essential";
/// Kunci properti di grup `essential`: uid, jenis grup dan kunci aslinya, lalu nama tampilan.
fn key(u: u64, kind: &str, k: &str, name: &str) -> String { format!("{u}|{kind}|{k}|{name}") }
/// uid properti sumber dari sebuah kunci.
pub fn source(key: &str) -> Option<u64> { key.split('|').next()?.parse().ok() }
/// Spesifikasi kendali untuk kunci seperti itu: jenisnya dari properti asli, namanya dari panel Essential Graphics.
pub fn spec(k: &str) -> Option<&'static PSpec> {
    static C: OnceLock<Mutex<HashMap<String, Option<&'static PSpec>>>> = OnceLock::new();
    let mut m = C.get_or_init(Default::default).lock().unwrap();
    if let Some(s) = m.get(k) { return *s }
    let mut it = k.splitn(4, '|');
    let s = (|| {
        it.next()?.parse::<u64>().ok()?;
        let s = prop_spec(it.next().filter(|k| *k != KIND)?, it.next()?)?;
        let name = it.next()?;
        // Jumlahnya sebanyak nama yang pernah dipakai, jadi aman disimpan selama program hidup.
        Some(&*Box::leak(Box::new(PSpec { key: Box::leak(k.to_string().into_boxed_str()), label: Box::leak(name.to_string().into_boxed_str()), kind: s.kind.clone(), def: s.def.clone() })))
    })();
    if m.len() > 20_000 { m.clear() }
    m.insert(k.into(), s);
    s
}
fn find(c: &Comp, u: u64) -> Option<(&Group, &Prop)> { c.layers.iter().find_map(|l| l.root.find_prop(u)) }
/// Properti yang bisa ditambahkan: yang punya kendali dan nilainya bukan data atau path.
pub fn can(g: &Group, p: &Prop) -> bool { p.split.is_none() && g.kind != KIND && prop_spec(&g.kind, &p.key).is_some() && !matches!(p.value, Value::Data(_) | Value::Path(_)) }
/// Selaraskan semua layer dengan daftar properti komposisi sumbernya. `old` = proyek sebelum perubahan.
pub fn sync(old: Option<&Project>, p: &mut Project) {
    let any = |p: &Project| p.items.iter().any(|i| matches!(&i.kind, ItemKind::Comp(c) if !c.essential.is_empty() || c.layers.iter().any(|l| l.root.child(KIND).is_some())));
    if !any(p) { return }
    // Properti yang layernya dihapus, atau terbawa saat pengaturan komposisi disalin, keluar dari daftar.
    for it in &mut p.items {
        let lost = matches!(&it.kind, ItemKind::Comp(c) if c.essential.iter().any(|e| find(c, e.prop).is_none()));
        if lost { if let ItemKind::Comp(c) = &mut Arc::make_mut(it).kind { let keep: Vec<_> = c.essential.iter().filter(|e| find(c, e.prop).is_some()).cloned().collect(); c.essential = keep } }
    }
    // Nama, jenis, dan isi sumber tiap properti; yang propertinya sudah dihapus dilewati.
    type Row = (u64, String, Prop);
    let src: HashMap<u64, Vec<Row>> = p.items.iter().filter_map(|i| match &i.kind {
        ItemKind::Comp(c) if !c.essential.is_empty() => Some((i.id, c.essential.iter().filter_map(|e| { let (g, q) = find(c, e.prop)?; Some((e.prop, key(e.prop, &g.kind, &q.key, &e.name), q.clone())) }).collect())),
        _ => None,
    }).collect();
    let before = |cid: u64, lid: u64, u: u64| old?.comp(cid)?.layer(lid)?.root.child(KIND)?.items.iter().find_map(|n| match n { Node::Prop(q) if q.uid == u => Some(q), _ => None });
    for it in &mut p.items {
        let ItemKind::Comp(c) = &it.kind else { continue };
        let mut new: Vec<(usize, Option<Group>)> = vec![];
        for (i, l) in c.layers.iter().enumerate() {
            let rows = match l.kind { LayerKind::Item(x) => src.get(&x), _ => None };
            let have = l.root.child(KIND);
            let Some(rows) = rows.filter(|r| !r.is_empty()) else { if have.is_some() { new.push((i, None)) } continue };
            let mut g = crate::registry::new_group(KIND, [1.; 2]);
            if let Some(h) = have { g.uid = h.uid }
            for (u, k, s) in rows {
                let was = have.and_then(|h| h.items.iter().find_map(|n| match n { Node::Prop(q) if source(&q.key) == Some(*u) => Some(q), _ => None }));
                let mut q = match was { Some(q) => q.clone(), None => Prop { follow: true, ..Prop::new(crate::next_id(), k, s.value.clone()) } };
                q.key = k.clone();
                // Diubah tangan sejak proyek sebelumnya: mulai memakai nilainya sendiri.
                if q.follow { if let Some(b) = before(it.id, l.id, q.uid) { if b.value != q.value || b.keys != q.keys || b.expr != q.expr { q.follow = false } } }
                if q.follow { (q.value, q.keys, q.expr) = (s.keys.first().map_or(s.value.clone(), |k| k.v.clone()), vec![], None) }
                if std::mem::discriminant(&q.value) != std::mem::discriminant(&s.value) && !matches!((&q.value, &s.value), (Value::V2(_) | Value::V3(_), Value::V2(_) | Value::V3(_))) { q = Prop { follow: true, ..Prop::new(q.uid, k, s.value.clone()) } }
                g.items.push(Node::Prop(q));
            }
            if have != Some(&g) { new.push((i, Some(g))) }
        }
        if new.is_empty() { continue }
        let ItemKind::Comp(c) = &mut Arc::make_mut(it).kind else { continue };
        for (i, g) in new {
            let r = &mut c.layers[i].root;
            let at = r.items.iter().position(|n| matches!(n, Node::Group(x) if x.kind == KIND));
            match (at, g) {
                (Some(a), Some(g)) => r.items[a] = Node::Group(g),
                (Some(a), None) => { r.items.remove(a); }
                (None, Some(g)) => r.items.insert(0, Node::Group(g)),
                _ => {}
            }
        }
    }
}
/// Isi komposisi `inner` untuk layer `l` pada waktu `t` bila ada nilai yang diganti.
pub fn apply(p: &Project, c: &Comp, l: &Layer, inner: &Comp, t: f64) -> Option<Comp> {
    let g = l.root.child(KIND)?;
    let set: Vec<(u64, Value)> = g.items.iter().filter_map(|n| match n { Node::Prop(q) if !q.follow => Some((source(&q.key)?, eval_prop(p, c, l, q, t))), _ => None }).collect();
    if set.is_empty() { return None }
    let mut x = inner.clone();
    for (u, v) in set {
        for l in &mut x.layers {
            let Some(q) = l.root.find_prop_mut(u) else { continue };
            // Ukuran nilainya mengikuti sumber (2D atau 3D).
            q.value = match (&q.value, v) { (Value::V3(o), Value::V2(n)) => Value::V3([n[0], n[1], o[2]]), (Value::V2(_), Value::V3(n)) => Value::V2([n[0], n[1]]), (_, v) => v };
            q.keys.clear();
            q.expr = None;
            break;
        }
    }
    Some(x)
}
/// Pull: nilai layer kembali mengikuti sumber.
pub fn pull(l: &mut Layer, u: Option<u64>) {
    if let Some(g) = l.root.child_mut(KIND) { for n in &mut g.items { if let Node::Prop(q) = n { if u.is_none_or(|u| u == q.uid) { q.follow = true } } } }
}
/// Push: nilai layer pada `t` dituliskan ke komposisi sumber, lalu layer mengikutinya lagi.
pub fn push(p: &mut Project, cid: u64, lid: u64, u: Option<u64>, t: f64) {
    let Some((src, set)) = p.comp(cid).and_then(|c| {
        let l = c.layer(lid)?;
        let LayerKind::Item(i) = l.kind else { return None };
        let v: Vec<(u64, Value)> = l.root.child(KIND)?.items.iter().filter_map(|n| match n { Node::Prop(q) if !q.follow && u.is_none_or(|u| u == q.uid) => Some((source(&q.key)?, eval_prop(p, c, l, q, t))), _ => None }).collect();
        Some((i, v))
    }) else { return };
    if let Some(c) = p.comp_mut(src) { for (u, v) in set { for l in &mut c.layers { if let Some(q) = l.root.find_prop_mut(u) { q.value = v.clone(); q.keys.clear(); break } } } }
    if let Some(l) = p.comp_mut(cid).and_then(|c| c.layer_mut(lid)) { pull(l, u) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn proj() -> (Project, u64, u64, u64, u64) {
        let mut p = Project::default();
        let mut a = Comp::new(100, 100, 25., 2.);
        let s = Layer::new("warna", LayerKind::Solid, 2., [100.; 2]);
        let u = s.root.child("source").unwrap().prop("color").unwrap().uid;
        a.layers.push(s);
        a.essential.push(Essential { name: "Warna Utama".into(), prop: u });
        let ia = p.add("a", ItemKind::Comp(a), None);
        let mut b = Comp::new(100, 100, 25., 2.);
        let l = Layer::new("pakai", LayerKind::Item(ia), 2., [100.; 2]);
        let lid = l.id;
        b.layers.push(l);
        let ib = p.add("b", ItemKind::Comp(b), None);
        sync(None, &mut p);
        (p, ia, ib, lid, u)
    }
    fn prop(p: &Project, ib: u64, lid: u64) -> Prop { match &p.comp(ib).unwrap().layer(lid).unwrap().root.child(KIND).unwrap().items[0] { Node::Prop(q) => q.clone(), _ => panic!() } }
    #[test]
    fn override_follow_push_and_roundtrip() {
        let (p, ia, ib, lid, u) = proj();
        let q = prop(&p, ib, lid);
        assert!(q.follow && spec(&q.key).unwrap().label == "Warna Utama");
        let red = Value::Color([1., 0., 0., 1.]);
        // Sumber berubah: yang mengikuti ikut berubah.
        let mut n = p.clone();
        n.comp_mut(ia).unwrap().layers[0].root.find_prop_mut(u).unwrap().value = red.clone();
        sync(Some(&p), &mut n);
        assert!(prop(&n, ib, lid).follow && prop(&n, ib, lid).value == red);
        // Diganti di layer: komposisi sumber tetap, hasil `apply` berbeda.
        let blue = Value::Color([0., 0., 1., 1.]);
        let mut m = n.clone();
        m.comp_mut(ib).unwrap().layer_mut(lid).unwrap().root.find_prop_mut(q.uid).unwrap().value = blue.clone();
        sync(Some(&n), &mut m);
        assert!(!prop(&m, ib, lid).follow);
        let m = Project::from_json(&m.to_json()).unwrap();
        let (c, a) = (m.comp(ib).unwrap(), m.comp(ia).unwrap());
        let x = apply(&m, c, c.layer(lid).unwrap(), a, 0.).unwrap();
        assert_eq!(x.layers[0].root.find_prop(u).unwrap().1.value, blue);
        assert_eq!(a.layers[0].root.find_prop(u).unwrap().1.value, red);
        // Push memindahkan nilainya ke sumber.
        let mut k = m.clone();
        push(&mut k, ib, lid, None, 0.);
        sync(Some(&m), &mut k);
        assert!(prop(&k, ib, lid).follow && k.comp(ia).unwrap().layers[0].root.find_prop(u).unwrap().1.value == blue);
        // Layer asalnya dihapus: daftarnya dan grupnya ikut hilang.
        k.comp_mut(ia).unwrap().layers.clear();
        sync(None, &mut k);
        assert!(k.comp(ia).unwrap().essential.is_empty());
        assert!(k.comp(ib).unwrap().layer(lid).unwrap().root.child(KIND).is_none());
    }
}
