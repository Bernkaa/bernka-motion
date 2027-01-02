//! Collapse Transformations: isi komposisi bersarang dipindah ke komposisi induknya untuk satu saat.
//! Hasilnya dipakai sekali gambar, jadi ekspresi boleh diganti nilainya di sekitar saat itu.
use crate::anim::Key;
use crate::eval::{eval_prop, Params};
use crate::model::*;
use crate::noise::hash;
use crate::registry::{prop_spec, PKind};
use crate::value::Value;
use std::collections::{HashMap, HashSet};

const MAX_LAYERS: usize = 4000;

/// Apakah isi layer ini digambar langsung di komposisi induk. Efek, mask, matte, dan mode blend
/// butuh gambar utuh, jadi layer seperti itu digambar biasa.
pub fn collapses(p: &Project, c: &Comp, l: &Layer) -> bool {
    l.collapse
        && matches!(l.kind, LayerKind::Item(i) if p.comp(i).is_some())
        && l.blend == Blend::Normal
        && l.matte.is_none()
        && !l.adjustment
        && !(l.fx_on && l.effects().any(|e| e.enabled))
        && !l.masks().any(|m| m.enabled)
        && !c.layers.iter().any(|x| x.matte.is_some_and(|m| m.layer == l.id))
}
/// Komposisi datar untuk waktu `t`, atau `None` bila tidak ada yang perlu dibuka.
pub fn flatten(p: &Project, c: &Comp, t: f64) -> Option<Comp> {
    c.layers.iter().any(|l| l.visible && l.active(t) && collapses(p, c, l)).then(|| open(p, c, t, 0))
}
fn open(p: &Project, c: &Comp, t: f64, depth: u32) -> Comp {
    let mut out = Comp { layers: vec![], ..c.clone() };
    let solo = c.layers.iter().any(|l| l.solo);
    let need = needed(c, t);
    for l in c.layers.iter().filter(|l| need.contains(&l.id) && !(depth > 0 && l.guide)) {
        let inner = if let LayerKind::Item(i) = l.kind { p.comp(i) } else { None };
        let (Some(inner), true) = (inner.filter(|_| depth < 12 && l.visible && l.active(t)), collapses(p, c, l)) else {
            out.layers.push(bake(p, c, l, t));
            continue;
        };
        let mut hub = bake(p, c, l, t);
        let g = |k: &str, d: f64| l.root.child(k.split('.').next().unwrap_or("")).map_or(d, |g| Params { proj: p, comp: c, layer: l, group: g, t }.n(k.split('.').nth(1).unwrap_or("")));
        let op = g("transform.opacity", 100.) / 100.;
        let speed = if l.stretch.abs() < 1e-6 { 1. } else { l.stretch / 100. };
        let (ti, k) = if l.remap { (g("remap.time", 0.), 1.) } else if l.stretch < 0. { (inner.dur + l.local(t), speed) } else { (l.local(t), speed) };
        // Waktu induk = geser + waktu dalam * k.
        let move_by = t - ti * k;
        let own = crate::essential::apply(p, c, l, inner, t);
        let f = open(p, own.as_ref().unwrap_or(inner), ti, depth + 1);
        if out.layers.len() + f.layers.len() > MAX_LAYERS {
            out.layers.push(hub);
            continue;
        }
        let any_solo = f.layers.iter().any(|x| x.solo);
        let id = |i: u64| hash(l.id ^ hash(i)) & ((1 << 50) - 1) | 1 << 50;
        let ids: HashMap<u64, u64> = f.layers.iter().map(|x| (x.id, id(x.id))).collect();
        for mut x in f.layers {
            // Kamera di dalam tidak berlaku lagi; yang dipakai kamera induk.
            if x.kind == LayerKind::Camera { continue }
            x.id = ids[&x.id];
            x.visible &= !any_solo || x.solo;
            x.solo = l.solo;
            x.parent = Some(x.parent.and_then(|p| ids.get(&p).copied()).unwrap_or(l.id));
            x.matte = x.matte.and_then(|m| ids.get(&m.layer).map(|i| Matte { layer: *i, ..m }));
            x.three_d |= l.three_d;
            let (a, b) = (move_by + x.tin * k, move_by + x.tout * k);
            (x.tin, x.tout) = (a.min(b).max(l.tin), a.max(b).min(l.tout));
            x.start = move_by + x.start * k;
            x.stretch *= k;
            // Layer yang terpotong habis tetap ada sebagai induk, tetapi tidak tampil.
            if x.tout <= x.tin { (x.tin, x.tout, x.visible) = (l.tin, l.tout, false) }
            if op != 1. { dim(&mut x, op) }
            relink(&mut x.root, &ids);
            out.layers.push(x);
        }
        // Wadahnya tinggal sebagai induk gerak. Ukurannya tidak lagi dipakai karena jangkarnya sudah berupa angka.
        hub.kind = LayerKind::Null;
        (hub.visible, hub.solo, hub.collapse) = (false, false, false);
        out.layers.push(hub);
    }
    if solo { for l in &mut out.layers { if l.kind == LayerKind::Null { l.solo = false } } }
    out
}
/// Layer yang ikut menentukan gambar saat ini: yang aktif, beserta induk, matte, dan layer yang dirujuk efeknya.
fn needed(c: &Comp, t: f64) -> HashSet<u64> {
    fn refs(g: &Group, out: &mut Vec<u64>) {
        for n in &g.items {
            match n {
                Node::Group(g) => refs(g, out),
                Node::Prop(p) => if let (Value::Num(v), Some(PKind::Layer)) = (&p.value, prop_spec(&g.kind, &p.key).map(|s| &s.kind)) { if *v > 0. { out.push(*v as u64) } },
            }
        }
    }
    let by: HashMap<u64, &Layer> = c.layers.iter().map(|l| (l.id, l)).collect();
    let mut todo: Vec<u64> = c.layers.iter().filter(|l| l.active(t)).map(|l| l.id).collect();
    let mut seen = HashSet::new();
    while let Some(i) = todo.pop() {
        let Some(l) = by.get(&i).filter(|_| seen.insert(i)) else { continue };
        todo.extend(l.parent);
        todo.extend(l.matte.map(|m| m.layer));
        // Model 3D dan efek bisa merujuk layer lain dari grup mana pun.
        refs(&l.root, &mut todo);
    }
    seen
}
fn dim(l: &mut Layer, k: f64) {
    if !l.is_visual() { return }
    let p = l.tr_mut("opacity");
    let m = |v: &Value| Value::Num(v.num() * k);
    p.value = m(&p.value);
    for q in &mut p.keys { q.v = m(&q.v) }
}
/// Sambungkan rujukan antarlayer di dalam efek ke nomor yang baru.
fn relink(g: &mut Group, ids: &HashMap<u64, u64>) {
    let kind = g.kind.clone();
    for n in &mut g.items {
        match n {
            Node::Group(g) => relink(g, ids),
            Node::Prop(p) => if let (Value::Num(v), Some(PKind::Layer)) = (&p.value, prop_spec(&kind, &p.key).map(|s| &s.kind)) {
                if let Some(i) = ids.get(&(*v as u64)) { p.value = Value::Num(*i as f64) }
            },
        }
    }
}
/// Ganti ekspresi dengan nilainya: tiga keyframe di sekitar `t`, cukup untuk motion blur.
fn bake(p: &Project, c: &Comp, l: &Layer, t: f64) -> Layer {
    fn busy(g: &Group) -> bool {
        g.items.iter().any(|n| match n { Node::Prop(p) => p.expr.is_some() && p.expr_on || p.split.as_ref().is_some_and(|s| s.iter().any(|p| p.expr.is_some() && p.expr_on)), Node::Group(g) => busy(g) })
    }
    fn walk(s: &Group, d: &mut Group, x: (&Project, &Comp, &Layer, f64)) {
        let (p, c, l, t) = x;
        let styled = s.kind == "text" && s.prop("text").is_some_and(|q| q.expr_on && q.expr.as_ref().is_some_and(|e| e.contains("tyle")));
        for (a, b) in s.items.iter().zip(&mut d.items) {
            match (a, b) {
                (Node::Group(a), Node::Group(b)) => walk(a, b, x),
                (Node::Prop(a), Node::Prop(b)) => {
                    if styled && a.key != "text" { b.value = Params { proj: p, comp: c, layer: l, group: s, t }.get(&a.key); b.keys.clear(); b.expr = None; continue }
                    let parts: Vec<(&crate::Prop, &mut crate::Prop)> = match (&a.split, &mut b.split) { (Some(a), Some(b)) => a.iter().zip(b.iter_mut()).collect(), _ => vec![(a, b)] };
                    for (a, b) in parts {
                        let Some(e) = a.expr.as_ref().filter(|_| a.expr_on) else { continue };
                        // Ekspresi per huruf dihitung saat hurufnya digambar.
                        if ["textIndex", "textTotal", "selectorValue"].iter().any(|k| e.contains(k)) { continue }
                        let h = 0.5 / c.fps.max(1.);
                        let v = |t: f64| eval_prop(p, c, l, a, t);
                        b.value = v(t);
                        b.expr = None;
                        b.keys = if matches!(b.value, Value::Num(_) | Value::V2(_) | Value::V3(_)) {
                            let mut k: Vec<Key> = [-h, 0., h].iter().map(|d| Key::new(l.local(t + d), v(t + d))).collect();
                            k.sort_by(|a, b| a.t.total_cmp(&b.t));
                            k
                        } else { vec![] };
                    }
                }
                _ => {}
            }
        }
    }
    let mut o = l.clone();
    if busy(&l.root) { walk(&l.root, &mut o.root, (p, c, l, t)) }
    o
}
