//! Operasi edit tingkat tinggi. Semua murni terhadap model sehingga bisa diuji tanpa GUI.
use crate::anim::{Handle, Interp, Prop, EASE};
use crate::eval::layer_matrix;
use crate::model::*;
use crate::registry::new_group;
use crate::value::Value;
use glam::{DVec3, EulerRot};
use std::collections::HashMap;

/// Salinan layer dengan id baru; tautan parent/matte antar salinan ikut dipetakan.
pub fn clone_layers(src: &[Layer]) -> Vec<Layer> {
    let map: HashMap<u64, u64> = src.iter().map(|l| (l.id, next_id())).collect();
    src.iter()
        .map(|l| {
            let mut n = l.clone();
            n.id = map[&l.id];
            n.root.renew();
            n.parent = l.parent.map(|p| *map.get(&p).unwrap_or(&p));
            if let Some(m) = &mut n.matte {
                m.layer = *map.get(&m.layer).unwrap_or(&m.layer);
            }
            // Efek yang menunjuk layer lain (Set Matte, Audio Spectrum) mengikuti salinannya.
            relink(&mut n.root, &map);
            n
        })
        .collect()
}
fn relink(g: &mut Group, map: &HashMap<u64, u64>) {
    let kind = g.kind.clone();
    for n in &mut g.items {
        match n {
            Node::Group(g) => relink(g, map),
            Node::Prop(p) if crate::registry::prop_spec(&kind, &p.key).is_some_and(|s| s.kind == crate::registry::PKind::Layer) => {
                let f = |v: &mut Value| if let Some(i) = map.get(&(v.num() as u64)) { *v = Value::Num(*i as f64) };
                f(&mut p.value);
                p.keys.iter_mut().for_each(|k| f(&mut k.v));
            }
            _ => {}
        }
    }
}
pub fn duplicate(c: &mut Comp, ids: &[u64]) -> Vec<u64> {
    let src: Vec<Layer> = c.layers.iter().filter(|l| ids.contains(&l.id)).cloned().collect();
    let new = clone_layers(&src);
    let out = new.iter().map(|l| l.id).collect();
    for (old, mut n) in src.iter().zip(new) {
        n.name = bump_name(&old.name, c);
        let i = c.index_of(old.id).unwrap_or(0);
        c.layers.insert(i, n);
    }
    out
}
fn bump_name(n: &str, c: &Comp) -> String {
    let (base, mut k) = match n.rsplit_once(' ') { Some((b, d)) if d.parse::<u32>().is_ok() => (b, d.parse::<u32>().unwrap_or(1)), _ => (n, 1) };
    loop {
        k += 1;
        let s = format!("{base} {k}");
        if !c.layers.iter().any(|l| l.name == s) {
            return s;
        }
    }
}
/// Hapus layer dan bersihkan tautan yang menunjuk kepadanya.
pub fn delete_layers(c: &mut Comp, ids: &[u64]) {
    c.layers.retain(|l| !ids.contains(&l.id));
    for l in &mut c.layers {
        if l.parent.is_some_and(|p| ids.contains(&p)) {
            l.parent = None;
        }
        if l.matte.is_some_and(|m| ids.contains(&m.layer)) {
            l.matte = None;
        }
    }
}
/// Belah layer pada `t`; bagian kedua diletakkan di atas.
pub fn split(c: &mut Comp, id: u64, t: f64) -> Option<u64> {
    let i = c.index_of(id)?;
    let l = &c.layers[i];
    if t <= l.tin + 1e-6 || t >= l.tout - 1e-6 {
        return None;
    }
    let mut b = clone_layers(std::slice::from_ref(l)).remove(0);
    b.tin = t;
    c.layers[i].tout = t;
    let nid = b.id;
    c.layers.insert(i, b);
    Some(nid)
}
/// Geser urutan tumpukan layer terpilih sebanyak `d` (negatif = ke atas).
pub fn reorder(c: &mut Comp, ids: &[u64], d: i32) {
    let mut idx: Vec<usize> = ids.iter().filter_map(|i| c.index_of(*i)).collect();
    idx.sort();
    if d > 0 {
        idx.reverse();
    }
    for i in idx {
        let j = i as i64 + d as i64;
        if j >= 0 && (j as usize) < c.layers.len() && !ids.contains(&c.layers[j as usize].id) {
            c.layers.swap(i, j as usize);
        }
    }
}
/// Pindahkan layer terpilih ke dalam komposisi baru, digantikan satu layer.
pub fn precompose(p: &mut Project, cid: u64, ids: &[u64], name: &str) -> Option<(u64, u64)> {
    let folder = p.item(cid)?.folder;
    let c = p.comp(cid)?;
    let top = c.layers.iter().position(|l| ids.contains(&l.id))?;
    let moved: Vec<Layer> = c.layers.iter().filter(|l| ids.contains(&l.id)).cloned().collect();
    let mut nc = Comp { layers: moved, markers: vec![], ..c.clone() };
    for l in &mut nc.layers {
        l.parent = l.parent.filter(|p| ids.contains(p));
        l.matte = l.matte.filter(|m| ids.contains(&m.layer));
    }
    nc.bg = [0.; 3];
    let (dur, size) = (nc.dur, [nc.w as f64, nc.h as f64]);
    let nid = p.add(name, ItemKind::Comp(nc), folder);
    let mut l = Layer::new(name, LayerKind::Item(nid), dur, size);
    l.tr_mut("anchor").value = Value::V3([size[0] / 2., size[1] / 2., 0.]);
    let lid = l.id;
    let c = p.comp_mut(cid)?;
    delete_layers(c, ids);
    c.layers.insert(top.min(c.layers.len()), l);
    Some((nid, lid))
}
/// Ganti isi sebuah layer: animasi, mask, efek, dan waktunya tetap.
pub fn replace_source(p: &mut Project, cid: u64, id: u64, item: u64) -> bool {
    if p.contains(item, cid) { return false }
    let Some(size) = p.item_size(item).map(|s| s.0) else { return false };
    let Some(c) = p.comp(cid) else { return false };
    let Some(old) = c.layer(id) else { return false };
    let (was, name) = (p.layer_size(c, old), match old.kind { LayerKind::Item(i) => p.item(i).map(|i| i.name.clone()), _ => None });
    let new = p.item(item).map_or(String::new(), |i| i.name.clone());
    let Some(l) = p.comp_mut(cid).and_then(|c| c.layer_mut(id)) else { return false };
    if !matches!(l.kind, LayerKind::Item(_)) {
        // Kerangka grupnya mengikuti jenis layer baru; grup yang sama dipindahkan utuh.
        let mut n = Layer::new("", LayerKind::Item(item), 1., size);
        for k in ["transform", "masks", "effects", "material", "audio", "remap"] { if let (Some(a), Some(b)) = (n.root.child_mut(k), l.root.child(k)) { *a = b.clone() } }
        l.root = n.root;
    }
    l.kind = LayerKind::Item(item);
    if name.is_none_or(|n| n == l.name) { l.name = new }
    // Titik jangkar di tengah tetap di tengah isi yang baru.
    let a = l.tr_mut("anchor");
    let v = a.value.v3();
    if !a.animated() && (v[0] - was[0] / 2.).abs() < 0.6 && (v[1] - was[1] / 2.).abs() < 0.6 && size[0] > 0. { a.value = Value::V3([size[0] / 2., size[1] / 2., v[2]]) }
    true
}
/// Pre-compose "Leave all attributes": hanya isi layernya yang pindah ke komposisi baru.
pub fn precompose_leave(p: &mut Project, cid: u64, id: u64, name: &str) -> Option<u64> {
    let folder = p.item(cid)?.folder;
    let c = p.comp(cid)?;
    let l = c.layer(id)?;
    if !matches!(l.kind, LayerKind::Item(_) | LayerKind::Solid) { return None }
    let size = p.layer_size(c, l);
    let dur = match l.kind { LayerKind::Item(i) => p.item_size(i).map(|s| s.1).filter(|d| *d > 0.), _ => None }.unwrap_or(c.dur.max(l.local(l.tout)));
    let mut n = Layer::new(&l.name, l.kind.clone(), dur, size);
    if let (Some(a), Some(b)) = (n.root.child_mut("source"), l.root.child("source")) { *a = b.clone() }
    n.tr_mut("anchor").value = Value::V3([size[0] / 2., size[1] / 2., 0.]);
    n.tr_mut("position").value = Value::V3([size[0] / 2., size[1] / 2., 0.]);
    n.frame_blend = l.frame_blend;
    let mut nc = Comp::new(size[0].round().clamp(1., 30000.) as u32, size[1].round().clamp(1., 30000.) as u32, c.fps, dur);
    (nc.shutter, nc.mb_samples) = (c.shutter, c.mb_samples);
    nc.layers.push(n);
    let keep = l.name.clone();
    let nid = p.add(name, ItemKind::Comp(nc), folder);
    replace_source(p, cid, id, nid);
    if let Some(l) = p.comp_mut(cid).and_then(|c| c.layer_mut(id)) { l.name = if name.is_empty() { keep } else { name.into() } }
    Some(nid)
}
/// Pangkas komposisi hasil pre-compose ke rentang layer yang dipindahkan, tanpa mengubah hasilnya.
pub fn precomp_span(p: &mut Project, cid: u64, nid: u64, lid: u64) {
    let Some(c) = p.comp(nid) else { return };
    let (a, z) = c.layers.iter().fold((f64::MAX, f64::MIN), |r, l| (r.0.min(l.tin), r.1.max(l.tout)));
    let (a, z) = (c.snap(a.max(0.)), c.snap(z.min(c.dur)));
    if z <= a { return }
    if let Some(c) = p.comp_mut(nid) { for l in &mut c.layers { l.shift(-a) } c.dur = z - a; c.work = (0., z - a); }
    if let Some(l) = p.comp_mut(cid).and_then(|c| c.layer_mut(lid)) { (l.start, l.tin, l.tout) = (a, a, z) }
}
/// Hapus item proyek beserta semua layer yang memakainya.
pub fn delete_items(p: &mut Project, ids: &[u64]) {
    let mut all = ids.to_vec();
    loop {
        let more: Vec<u64> = p.items.iter().filter(|i| i.folder.is_some_and(|f| all.contains(&f)) && !all.contains(&i.id)).map(|i| i.id).collect();
        if more.is_empty() {
            break;
        }
        all.extend(more);
    }
    p.items.retain(|i| !all.contains(&i.id));
    for id in p.comps().map(|c| c.0).collect::<Vec<_>>() {
        let used: Vec<u64> = p.comp(id).map_or(vec![], |c| c.layers.iter().filter(|l| matches!(l.kind, LayerKind::Item(i) if all.contains(&i))).map(|l| l.id).collect());
        if !used.is_empty() {
            if let Some(c) = p.comp_mut(id) {
                delete_layers(c, &used);
            }
        }
    }
}

/// Apakah `b` menggambar persis seperti `a` di setiap komposisi yang ada di keduanya. Marker, garis bantu, work area,
/// label, kunci, shy, nama, dan susunan panel Project tidak mengubah gambar, kecuali ada ekspresi atau efek yang membacanya.
pub fn same_look(a: &Project, b: &Project) -> bool {
    if a.color != b.color { return false }
    let old: HashMap<u64, &std::sync::Arc<Item>> = a.items.iter().map(|i| (i.id, i)).collect();
    let new: HashMap<u64, ()> = b.items.iter().map(|i| (i.id, ())).collect();
    let mut reads: Option<(bool, bool)> = None;
    // (ada ekspresi, ada yang membaca marker)
    let mut read = || *reads.get_or_insert_with(|| {
        let (mut e, mut m) = (false, false);
        for c in b.comps() {
            for l in &c.2.layers { l.root.visit(&mut |_, p| {
                if let Some(x) = &p.expr { e = true; m |= x.contains("marker") }
                m |= p.key == "trigger" && p.value.num() == 1.;
            }) }
        }
        (e, m)
    });
    for i in &b.items {
        let Some(o) = old.get(&i.id) else { continue };
        if std::sync::Arc::ptr_eq(o, i) { continue }
        if o.name != i.name && read().0 { return false }
        match (&o.kind, &i.kind) {
            (ItemKind::Comp(x), ItemKind::Comp(y)) => {
                if (x.w, x.h, x.fps, x.dur, x.bg, x.motion_blur, x.shutter, x.mb_samples, x.layers.len()) != (y.w, y.h, y.fps, y.dur, y.bg, y.motion_blur, y.shutter, y.mb_samples, y.layers.len()) { return false }
                if x.markers != y.markers && read().1 { return false }
                for (p, q) in x.layers.iter().zip(&y.layers) {
                    if p == q { continue }
                    if p.markers != q.markers && read().1 || p.name != q.name && read().0 { return false }
                    let k = Layer { name: q.name.clone(), markers: q.markers.clone(), color: q.color, lock: q.lock, shy: q.shy, ..p.clone() };
                    if k != *q { return false }
                }
            }
            (x, y) => if x != y { return false },
        }
    }
    // Item yang hilang hanya berpengaruh bila masih dirujuk.
    !a.items.iter().any(|i| !new.contains_key(&i.id) && b.comps().any(|c| c.2.layers.iter().any(|l| l.kind == LayerKind::Item(i.id))))
}
/// Buang isi work area dari layer `ids` (semua bila kosong). `close` menutup celahnya.
pub fn cut_range(c: &mut Comp, ids: &[u64], close: bool) {
    let (a, b) = c.work;
    let all: Vec<u64> = c.layers.iter().filter(|l| !l.lock && (ids.is_empty() || ids.contains(&l.id))).map(|l| l.id).collect();
    let mut gone = vec![];
    for id in all {
        let Some(l) = c.layer(id) else { continue };
        let (i, o) = (l.tin, l.tout);
        if o <= a + 1e-9 { continue }
        if i >= b - 1e-9 { if close { if let Some(l) = c.layer_mut(id) { l.shift(a - b) } } continue }
        let tail = if o > b + 1e-9 { if i < a - 1e-9 { split(c, id, b) } else { if let Some(l) = c.layer_mut(id) { l.tin = b } Some(id) } } else { None };
        if i < a - 1e-9 { if let Some(l) = c.layer_mut(id) { l.tout = a } } else if tail != Some(id) { gone.push(id) }
        if let (Some(t), true) = (tail.and_then(|t| c.layer_mut(t)), close) { t.shift(a - b) }
    }
    delete_layers(c, &gone);
}
/// Item yang tidak dipakai oleh komposisi `keep` (atau komposisi mana pun bila kosong); folder kosong ikut.
pub fn unused(p: &Project, keep: &[u64]) -> Vec<u64> {
    let mut used: Vec<u64> = if keep.is_empty() { p.comps().map(|c| c.0).collect() } else { keep.to_vec() };
    let mut i = 0;
    while i < used.len() {
        if let Some(c) = p.comp(used[i]) { for l in &c.layers { if let LayerKind::Item(x) = l.kind { if !used.contains(&x) { used.push(x) } } } }
        i += 1;
    }
    let mut up: Vec<u64> = vec![];
    for it in p.items.iter().filter(|i| used.contains(&i.id)) { let mut f = it.folder; while let Some(x) = f { if up.contains(&x) { break } up.push(x); f = p.item(x).and_then(|i| i.folder); } }
    p.items.iter().filter(|i| if i.kind == ItemKind::Folder { !keep.is_empty() && !up.contains(&i.id) } else { !used.contains(&i.id) }).map(|i| i.id).collect()
}
/// Satukan footage yang berkas dan pengaturannya sama; kembaliannya jumlah yang dibuang.
pub fn consolidate(p: &mut Project) -> usize {
    let mut map: Vec<(u64, u64)> = vec![];
    let list: Vec<(u64, Footage)> = p.items.iter().filter_map(|i| if let ItemKind::Footage(f) = &i.kind { Some((i.id, f.clone())) } else { None }).collect();
    for (n, (id, f)) in list.iter().enumerate() { if let Some(o) = list[..n].iter().find(|o| o.1 == *f) { map.push((*id, o.0)) } }
    if map.is_empty() { return 0 }
    for c in p.comps().map(|c| c.0).collect::<Vec<_>>() {
        if let Some(c) = p.comp_mut(c) { for l in &mut c.layers { if let LayerKind::Item(i) = &mut l.kind { if let Some(m) = map.iter().find(|m| m.0 == *i) { *i = m.1 } } } }
    }
    p.items.retain(|i| !map.iter().any(|m| m.0 == i.id));
    map.len()
}
/// Ganti skala terpilih menjadi pertumbuhan eksponensial: terasa berkecepatan tetap.
pub fn exponential(p: &mut Prop, sel: &[usize], fps: f64) {
    for w in sel.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>().into_iter().rev() {
        let (Some(a), Some(b)) = (p.keys.get(w.0).cloned(), p.keys.get(w.1).cloned()) else { continue };
        let (x, y) = (a.v.comps(), b.v.comps());
        let n = ((b.t - a.t) * fps).round() as usize;
        if n < 2 || x.iter().zip(&y).any(|(a, b)| a * b <= 0.) { continue }
        for i in 1..n {
            let u = i as f64 / n as f64;
            let v: Vec<f64> = x.iter().zip(&y).map(|(a, b)| a * (b / a).powf(u)).collect();
            p.set_key(a.t + (b.t - a.t) * u, a.v.with_comps(&v));
        }
        for k in p.keys.iter_mut().filter(|k| k.t >= a.t - 1e-9 && k.t <= b.t + 1e-9) { k.interp = Interp::Linear }
    }
}
/// Bekukan sumber layer pada waktu lokal `t` (waktu sumber sekarang).
pub fn freeze(l: &mut Layer, source: f64, dur: f64) {
    enable_remap(l, dur, true);
    if let Some(p) = l.root.child_mut("remap").and_then(|g| g.prop_mut("time")) { p.keys.clear(); p.expr = None; p.set_key(0., Value::Num(source)); p.keys[0].interp = Interp::Hold; p.value = Value::Num(source) }
}

/// Setel induk sambil mempertahankan posisi visual pada waktu `t`.
pub fn set_parent(p: &mut Project, cid: u64, child: u64, parent: Option<u64>, t: f64) -> bool {
    let Some(c) = p.comp(cid) else { return false };
    if parent.is_some_and(|x| !c.can_parent(child, x)) {
        return false;
    }
    let Some(l) = c.layer(child) else { return false };
    let three_d = l.is_3d();
    let world = |tt: f64| layer_matrix(p, c, l, tt);
    let pm = |tt: f64| parent.and_then(|x| c.layer(x)).map_or(glam::DMat4::IDENTITY, |x| layer_matrix(p, c, x, tt));
    let old = |tt: f64| l.parent.and_then(|x| c.layer(x)).map_or(glam::DMat4::IDENTITY, |x| layer_matrix(p, c, x, tt));
    let fix = |tt: f64, v: [f64; 3]| (pm(tt).inverse() * old(tt)).transform_point3(DVec3::from_array(v)).to_array();
    let mut pos = l.tr("position").clone();
    pos.join();
    pos.value = Value::V3(fix(t, pos.value.v3()));
    for k in &mut pos.keys {
        let (t, v) = (l.to_comp(k.t), k.v.v3());
        let o = fix(t, v);
        // Tangen ikut diputar dan diskalakan ke ruang induk baru.
        for h in [&mut k.ti, &mut k.to].into_iter().flatten() {
            let e = fix(t, std::array::from_fn(|i| v[i] + h[i]));
            *h = std::array::from_fn(|i| e[i] - o[i]);
        }
        k.v = Value::V3(o);
    }
    let rel = pm(t).inverse() * world(t);
    let (s, q, _) = rel.to_scale_rotation_translation();
    let l = p.comp_mut(cid).and_then(|c| c.layer_mut(child)).expect("layer sudah dicek");
    l.parent = parent;
    *l.tr_mut("position") = pos;
    let mut put = |k: &str, v: Value| {
        let x = l.tr_mut(k);
        if !x.animated() && x.expr.is_none() {
            x.value = v;
        }
    };
    if three_d {
        let (x, y, z) = q.to_euler(EulerRot::XYZ);
        put("orientation", Value::V3([x.to_degrees(), y.to_degrees(), z.to_degrees()]));
        for k in ["rotation_x", "rotation_y", "rotation"] {
            put(k, Value::Num(0.));
        }
    } else {
        put("rotation", Value::Num(rel.x_axis.y.atan2(rel.x_axis.x).to_degrees()));
    }
    if !matches!(l.kind, LayerKind::Camera | LayerKind::Light) {
        let sy = if three_d { s.y } else { (rel.x_axis.x * rel.y_axis.y - rel.x_axis.y * rel.y_axis.x) / rel.x_axis.truncate().length().max(1e-9) };
        let v = [rel.x_axis.truncate().length() * 100., sy * 100., s.z * 100.];
        let x = l.tr_mut("scale");
        if !x.animated() && x.expr.is_none() {
            x.value = Value::V3(v);
        }
    }
    true
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EaseKind {
    Linear,
    Easy,
    In,
    Out,
    Hold,
    Overshoot,
    Expo,
}
/// Terapkan easing pada keyframe terpilih.
pub fn apply_ease(p: &mut Prop, sel: &[usize], e: EaseKind) {
    let lin = Handle { x: 1. / 3., y: 1. / 3. };
    for &i in sel {
        if i >= p.keys.len() {
            continue;
        }
        // Segmen sebelumnya ikut menjadi bezier supaya handle masuk berlaku.
        if e != EaseKind::Hold && i > 0 && p.keys[i - 1].interp == Interp::Linear && e != EaseKind::Linear {
            p.keys[i - 1].interp = Interp::Bezier;
            if !sel.contains(&(i - 1)) {
                p.keys[i - 1].hout = lin;
            }
        }
        if e != EaseKind::Hold && e != EaseKind::Linear && p.keys[i].interp == Interp::Linear && i + 1 < p.keys.len() && !sel.contains(&(i + 1)) {
            p.keys[i + 1].hin = lin;
        }
        let k = &mut p.keys[i];
        match e {
            EaseKind::Linear => { k.interp = Interp::Linear; k.hin = lin; k.hout = lin; }
            EaseKind::Hold => k.interp = Interp::Hold,
            EaseKind::Easy => { k.interp = Interp::Bezier; k.hin = EASE; k.hout = EASE; }
            EaseKind::In => { k.interp = Interp::Bezier; k.hin = EASE; k.hout = lin; }
            EaseKind::Out => { k.interp = Interp::Bezier; k.hin = lin; k.hout = EASE; }
            EaseKind::Overshoot => { k.interp = Interp::Bezier; k.hin = Handle { x: 0.45, y: -0.45 }; k.hout = EASE; }
            EaseKind::Expo => { k.interp = Interp::Bezier; k.hin = Handle { x: 0.85, y: 0. }; k.hout = Handle { x: 0.85, y: 0. }; }
        }
    }
}
/// Balik urutan keyframe terpilih dalam rentang waktunya.
pub fn reverse_keys(p: &mut Prop, sel: &[usize]) {
    let ts: Vec<f64> = sel.iter().filter_map(|i| p.keys.get(*i)).map(|k| k.t).collect();
    let (Some(a), Some(b)) = (ts.iter().copied().reduce(f64::min), ts.iter().copied().reduce(f64::max)) else { return };
    let interp: Vec<Interp> = p.keys.iter().map(|k| k.interp).collect();
    for &i in sel {
        let prev = i.checked_sub(1).filter(|j| sel.contains(j)).map(|j| interp[j]);
        if let Some(k) = p.keys.get_mut(i) {
            k.t = a + b - k.t;
            std::mem::swap(&mut k.hin, &mut k.hout);
            std::mem::swap(&mut k.ti, &mut k.to);
            k.interp = prev.unwrap_or(k.interp);
        }
    }
    p.sort_keys();
}
/// Nyalakan time remap dengan dua keyframe identitas.
pub fn enable_remap(l: &mut Layer, dur: f64, on: bool) {
    l.remap = on;
    if let Some(p) = l.root.child_mut("remap").and_then(|g| g.prop_mut("time")) {
        if on && p.keys.is_empty() {
            p.set_key(0., Value::Num(0.));
            p.set_key(dur, Value::Num(dur));
        }
    }
}

// ---------- Preset ----------
pub const PRESETS: &[(&str, &str, bool)] = &[
    // id, nama, khusus teks
    ("fade_in", "Fade In", false),
    ("fade_out", "Fade Out", false),
    ("pop", "Pop In (Overshoot)", false),
    ("slide_up", "Slide Up", false),
    ("slide_left", "Slide From Right", false),
    ("spin_in", "Spin In", false),
    ("float", "Float (Expression)", false),
    ("wiggle", "Wiggle Position (Expression)", false),
    ("spin", "Spin Forever (Expression)", false),
    ("pulse", "Pulse Scale (Expression)", false),
    ("glow_flicker", "Neon Flicker", false),
    ("cam_push", "Slow Push In", false),
    ("slide_down", "Slide Down", false),
    ("slide_right", "Slide From Left", false),
    ("zoom_in", "Zoom In Soft", false),
    ("zoom_punch", "Zoom Punch", false),
    ("drop", "Drop and Settle", false),
    ("blur_in", "Focus In", false),
    ("blur_out", "Focus Out", false),
    ("wipe_right", "Wipe Right", false),
    ("wipe_up", "Wipe Up", false),
    ("iris_open", "Iris Close In", false),
    ("blinds_in", "Blinds In", false),
    ("pixels_in", "Pixel Dissolve In", false),
    ("glitch_in", "Glitch In", false),
    ("flip_x", "Flip Up (3D)", false),
    ("flip_y", "Card Turn (3D)", false),
    ("shrink_out", "Shrink Out", false),
    ("fly_out", "Fly Out Up", false),
    ("swing", "Swing (Expression)", false),
    ("shake", "Handheld Camera", false),
    ("heartbeat", "Heartbeat (Expression)", false),
    ("hover3d", "Hover Tilt (3D)", false),
    ("beat_pulse", "Beat: Pulse", false),
    ("beat_shake", "Beat: Shake", false),
    ("beat_flash", "Beat: Flash", false),
    ("beat_turn", "Beat: Quarter Turn", false),
    ("beat_zoom", "Beat: Zoom Step", false),
    ("look_film", "Look: Warm Film", false),
    ("look_teal", "Look: Teal and Amber", false),
    ("look_dream", "Look: Dreamy Glow", false),
    ("look_tape", "Look: Old Tape", false),
    ("look_mono", "Look: Mono Contrast", false),
    ("look_neon", "Look: Neon Sign", false),
    ("look_print", "Look: Comic Print", false),
    ("tx_type", "Typewriter", true),
    ("tx_drop", "Letters Drop", true),
    ("tx_pop", "Pop by Word", true),
    ("tx_flip", "Spin Letters", true),
    ("tx_scatter", "Scatter In", true),
    ("tx_left", "Words From Left", true),
    ("tx_lines", "Line by Line", true),
    ("tx_paint", "Color Sweep", true),
    ("tx_jitter", "Nervous Jitter", true),
    ("tx_circle", "Text on Circle", true),
    ("tx_tag", "Label Box", true),
    ("tx_rise", "Rise by Character", true),
    ("tx_words", "Fade Up Words", true),
    ("tx_bounce", "Bounce Drop", true),
    ("tx_random", "Random Fade", true),
    ("tx_blur", "Blur In", true),
    ("tx_track", "Tracking Expand", true),
    ("tx_wave", "Wave", true),
];
/// Terapkan preset animasi mulai waktu komposisi `t`.
pub fn apply_preset(l: &mut Layer, id: &str, t: f64, size: [f64; 2]) -> bool {
    if let Some(r) = crate::presets::apply(l, id, t, size) {
        return r;
    }
    let s = l.local(t);
    let e = l.local(l.tout);
    let anim = |p: &mut Prop, ks: &[(f64, Value)], ez: EaseKind| {
        p.join();
        for (t, v) in ks {
            p.set_key(*t, v.clone());
        }
        let ix: Vec<usize> = ks.iter().filter_map(|k| p.key_at(k.0)).collect();
        apply_ease(p, &ix, ez);
    };
    let n = Value::Num;
    if id.starts_with("tx_") {
        if l.kind != LayerKind::Text {
            return false;
        }
        let mut g = new_group("animator", size);
        g.name = PRESETS.iter().find(|p| p.0 == id).map_or("Animator", |p| p.1).into();
        let mut d = 1.2;
        let g = match id {
            "tx_type" => g.with("opacity", n(0.)),
            "tx_rise" => g.with("opacity", n(0.)).with("position", Value::V2([0., 80.])).with("shape", n(1.)),
            "tx_words" => g.with("opacity", n(0.)).with("position", Value::V2([0., 40.])).with("shape", n(1.)).with("based", n(2.)),
            "tx_bounce" => { d = 1.6; g.with("opacity", n(0.)).with("position", Value::V2([0., -220.])).with("rotation", n(-25.)).with("shape", n(1.)) }
            "tx_random" => g.with("opacity", n(0.)).with("shape", n(1.)).with("random", n(1.)),
            "tx_blur" => g.with("opacity", n(0.)).with("blur", n(30.)).with("scale", Value::V2([160., 160.])).with("shape", n(1.)),
            "tx_track" => { d = 2.; g.with("tracking", n(300.)).with("opacity", n(0.)) }
            "tx_drop" => g.with("opacity", n(0.)).with("position", Value::V2([0., -160.])).with("shape", n(1.)),
            "tx_pop" => { d = 1.5; g.with("opacity", n(0.)).with("scale", Value::V2([20., 20.])).with("shape", n(1.)).with("based", n(2.)) }
            "tx_flip" => g.with("opacity", n(0.)).with("rotation", n(180.)).with("scale", Value::V2([0., 0.])).with("shape", n(1.)),
            "tx_scatter" => { d = 1.6; g.with("opacity", n(0.)).with("position", Value::V2([260., -180.])).with("rotation", n(90.)).with("shape", n(1.)).with("random", n(1.)) }
            "tx_left" => g.with("opacity", n(0.)).with("position", Value::V2([-140., 0.])).with("shape", n(1.)).with("based", n(2.)),
            "tx_lines" => g.with("opacity", n(0.)).with("position", Value::V2([0., 60.])).with("shape", n(1.)).with("based", n(3.)),
            "tx_paint" => { d = 1.5; g.with("color_on", n(1.)) }
            "tx_jitter" => g.with("position", Value::V2([0., 14.])).with("rotation", n(6.)).with("wiggle", n(9.)),
            "tx_circle" | "tx_tag" => {
                // Dua preset ini mengatur teksnya sendiri, tanpa animator.
                let fs = l.root.child("text").and_then(|g| g.prop("size")).map_or(96., |p| p.at(s).num());
                let mut path = None;
                if id == "tx_circle" {
                    let r = size[0].min(size[1]) * 0.3;
                    let mut m = new_group("mask", size).with("mode", n(4.)).with("path", Value::Path(crate::value::BPath::ellipse(0., 0., r, r)));
                    m.name = "Lintasan teks".into();
                    path = Some(m);
                }
                if let Some(g) = l.root.child_mut("text") {
                    let v: &[(&str, f64)] = if path.is_some() { &[("on_path", 1.)] } else { &[("box_on", 1.), ("box_pad", fs * 0.3), ("box_round", fs * 0.22)] };
                    for (k, x) in v { if let Some(p) = g.prop_mut(k) { p.value = n(*x) } }
                    if path.is_some() { if let Some(p) = g.prop_mut("path_offset") { p.expr = Some("value + time * 6".into()) } }
                }
                if let (Some(m), Some(g)) = (path, l.root.child_mut("masks")) { g.items.insert(0, Node::Group(m)) }
                return true;
            }
            _ => g.with("position", Value::V2([0., -40.])).with("shape", n(5.)).with("end", n(30.)),
        };
        let mut g = g;
        match id {
            "tx_type" => anim(g.prop_mut("start").expect("start"), &[(s, n(0.)), (s + d, n(100.))], EaseKind::Linear),
            "tx_track" => anim(g.prop_mut("amount").expect("amount"), &[(s, n(100.)), (s + d, n(0.))], EaseKind::Expo),
            "tx_jitter" => {}
            "tx_paint" => anim(g.prop_mut("end").expect("end"), &[(s, n(0.)), (s + d, n(100.))], EaseKind::Easy),
            "tx_wave" => g.prop_mut("offset").expect("offset").expr = Some("(time * 60) % 160 - 30".into()),
            _ => anim(g.prop_mut("offset").expect("offset"), &[(s, n(-100.)), (s + d, n(100.))], if matches!(id, "tx_bounce" | "tx_drop" | "tx_pop") { EaseKind::Overshoot } else { EaseKind::Easy }),
        }
        // Ramp Up dengan offset -100→100: seleksi menyapu keluar dari teks.
        if let Some(a) = l.root.child_mut("animators") {
            a.items.push(Node::Group(g));
        }
        return true;
    }
    // Efek dengan satu parameter beranimasi.
    let fx = |l: &mut Layer, kind: &str, set: &[(&str, f64)], key: Option<(&str, f64, f64, f64, f64)>| {
        let mut g = new_group(kind, size);
        for (k, v) in set { if let Some(p) = g.prop_mut(k) { p.value = n(*v) } }
        if let Some((k, a, va, b, vb)) = key { if let Some(p) = g.prop_mut(k) { anim(p, &[(a, n(va)), (b, n(vb))], EaseKind::Easy) } }
        if let Some(f) = l.root.child_mut("effects") { f.items.push(Node::Group(g)) }
    };
    const BEAT: &str = "var m = thisComp.marker, d = 9;\nif (m.numKeys > 0) {\n  var k = m.nearestKey(time);\n  if (k.time > time && k.index > 1) k = m.key(k.index - 1);\n  if (k.time <= time) d = time - k.time;\n}\n";
    match id {
        "slide_down" | "slide_right" => {
            let v = l.tr("position").at(s).v3();
            let from = if id == "slide_down" { [v[0], v[1] - size[1] * 0.6, v[2]] } else { [v[0] - size[0] * 0.8, v[1], v[2]] };
            anim(l.tr_mut("position"), &[(s, Value::V3(from)), (s + 0.8, Value::V3(v))], EaseKind::Expo);
            anim(l.tr_mut("opacity"), &[(s, n(0.)), (s + 0.4, n(100.))], EaseKind::Easy);
        }
        "zoom_in" | "zoom_punch" | "shrink_out" => {
            let v = l.tr("scale").at(s).v3();
            let k = |f: f64| Value::V3([v[0] * f, v[1] * f, v[2]]);
            match id {
                "zoom_in" => { anim(l.tr_mut("scale"), &[(s, k(0.7)), (s + 0.7, k(1.))], EaseKind::Easy); anim(l.tr_mut("opacity"), &[(s, n(0.)), (s + 0.5, n(100.))], EaseKind::Easy) }
                "zoom_punch" => { anim(l.tr_mut("scale"), &[(s, k(1.6)), (s + 0.35, k(1.))], EaseKind::Expo); l.motion_blur = true }
                _ => anim(l.tr_mut("scale"), &[((e - 0.5).max(s), k(1.)), (e, k(0.))], EaseKind::Expo),
            }
        }
        "drop" => {
            let v = l.tr("position").at(s).v3();
            let y = |d: f64| Value::V3([v[0], v[1] + d, v[2]]);
            anim(l.tr_mut("position"), &[(s, y(-size[1])), (s + 0.4, y(0.)), (s + 0.55, y(-size[1] * 0.05)), (s + 0.7, y(0.))], EaseKind::Easy);
            l.motion_blur = true;
        }
        "fly_out" => { let v = l.tr("position").at(e).v3(); anim(l.tr_mut("position"), &[((e - 0.6).max(s), Value::V3(v)), (e, Value::V3([v[0], v[1] - size[1], v[2]]))], EaseKind::Expo); l.motion_blur = true }
        "blur_in" => { fx(l, "fx.gaussian", &[], Some(("radius", s, 80., s + 0.8, 0.))); anim(l.tr_mut("opacity"), &[(s, n(0.)), (s + 0.5, n(100.))], EaseKind::Easy) }
        "blur_out" => { let a = (e - 0.8).max(s); fx(l, "fx.gaussian", &[], Some(("radius", a, 0., e, 80.))); anim(l.tr_mut("opacity"), &[(a + 0.3, n(100.)), (e, n(0.))], EaseKind::Easy) }
        "wipe_right" => fx(l, "fx.linwipe", &[("angle", 270.), ("feather", 30.)], Some(("done", s, 100., s + 0.8, 0.))),
        "wipe_up" => fx(l, "fx.linwipe", &[("angle", 180.), ("feather", 30.)], Some(("done", s, 100., s + 0.8, 0.))),
        "iris_open" => fx(l, "fx.iris", &[("feather", 10.)], Some(("done", s, 100., s + 0.9, 0.))),
        "blinds_in" => fx(l, "fx.blinds", &[("angle", 30.)], Some(("done", s, 100., s + 0.8, 0.))),
        "pixels_in" => fx(l, "fx.dissolve", &[("size", 14.)], Some(("done", s, 100., s + 0.9, 0.))),
        "glitch_in" => { fx(l, "fx.glitch", &[], Some(("amount", s, 100., s + 0.7, 0.))); anim(l.tr_mut("opacity"), &[(s, n(0.)), (s + 0.12, n(100.))], EaseKind::Hold) }
        "flip_x" | "flip_y" => {
            l.three_d = true;
            let k = if id == "flip_x" { "rotation_x" } else { "rotation_y" };
            let v = l.tr(k).at(s).num();
            anim(l.tr_mut(k), &[(s, n(v + if id == "flip_x" { -95. } else { 95. })), (s + 0.9, n(v))], EaseKind::Overshoot);
            anim(l.tr_mut("opacity"), &[(s, n(0.)), (s + 0.2, n(100.))], EaseKind::Easy);
        }
        "swing" => l.tr_mut("rotation").expr = Some("value + Math.sin(time * 3) * 8".into()),
        "shake" => fx(l, "fx.shake", &[("amp", 14.), ("freq", 1.6), ("rot", 0.7)], None),
        "heartbeat" => l.tr_mut("scale").expr = Some("var p = (time * 1.2) % 1;\nvar b = Math.exp(-14 * p) + 0.6 * Math.exp(-60 * Math.pow(p - 0.24, 2));\nmul(value, 1 + 0.14 * b)".into()),
        "hover3d" => { l.three_d = true; l.tr_mut("rotation_y").expr = Some("value + Math.sin(time * 1.1) * 16".into()); l.tr_mut("rotation_x").expr = Some("value + Math.cos(time * 0.9) * 9".into()) }
        "beat_pulse" => l.tr_mut("scale").expr = Some(format!("{BEAT}mul(value, 1 + 0.16 * Math.exp(-7 * d))")),
        "beat_shake" => l.tr_mut("position").expr = Some(format!("{BEAT}var a = 34 * Math.exp(-6 * d);\n[value[0] + Math.sin(time * 71) * a, value[1] + Math.cos(time * 57) * a]")),
        "beat_flash" => l.tr_mut("opacity").expr = Some(format!("{BEAT}value * Math.exp(-5 * d)")),
        "beat_turn" => l.tr_mut("rotation").expr = Some("var m = thisComp.marker, i = 0, d = 9;\nif (m.numKeys > 0) {\n  var k = m.nearestKey(time);\n  if (k.time > time && k.index > 1) k = m.key(k.index - 1);\n  if (k.time <= time) { i = k.index; d = time - k.time }\n}\nvalue + 90 * (i - 1 + ease(d, 0, 0.25, 0, 1)) * (i > 0 ? 1 : 0)".into()),
        "beat_zoom" => l.tr_mut("scale").expr = Some("var m = thisComp.marker, i = 0;\nif (m.numKeys > 0) {\n  var k = m.nearestKey(time);\n  if (k.time > time && k.index > 1) k = m.key(k.index - 1);\n  if (k.time <= time) i = k.index;\n}\nmul(value, [1, 1.12, 1.24, 1.06][i % 4])".into()),
        "look_film" => { fx(l, "fx.temperature", &[("temp", 28.), ("tint", -6.)], None); fx(l, "fx.levels", &[("out_black", 14.), ("out_white", 246.), ("gamma", 1.06)], None); fx(l, "fx.grain", &[("amount", 12.)], None); fx(l, "fx.vignette", &[("amount", 35.)], None) }
        "look_teal" => { fx(l, "fx.balance", &[("sr", -35.), ("sb", 30.), ("hr", 30.), ("hb", -30.)], None); fx(l, "fx.vibrance", &[("vibrance", 25.)], None); fx(l, "fx.brightness", &[("contrast", 12.)], None) }
        "look_dream" => { fx(l, "fx.glow", &[("threshold", 35.), ("radius", 60.), ("intensity", 0.7)], None); fx(l, "fx.exposure", &[("exposure", 0.2)], None) }
        "look_tape" => { fx(l, "fx.vhs", &[], None); fx(l, "fx.scan", &[("strength", 18.)], None) }
        "look_mono" => { fx(l, "fx.bw", &[], None); fx(l, "fx.brightness", &[("contrast", 35.)], None); fx(l, "fx.grain", &[("amount", 14.)], None) }
        "look_neon" => { fx(l, "fx.glow", &[("threshold", 10.), ("radius", 14.), ("intensity", 1.1)], None); fx(l, "fx.glow", &[("threshold", 10.), ("radius", 70.), ("intensity", 0.8), ("tint", 1.)], None) }
        "look_print" => { fx(l, "fx.posterize", &[("levels", 6.)], None); fx(l, "fx.halftone", &[("mode", 1.), ("size", 9.)], None) }
        "fade_in" => anim(l.tr_mut("opacity"), &[(s, n(0.)), (s + 0.6, n(100.))], EaseKind::Easy),
        "fade_out" => anim(l.tr_mut("opacity"), &[((e - 0.6).max(s), n(100.)), (e, n(0.))], EaseKind::Easy),
        "pop" => {
            let v = l.tr("scale").at(s).v3();
            anim(l.tr_mut("scale"), &[(s, Value::V3([0., 0., v[2]])), (s + 0.5, Value::V3(v))], EaseKind::Overshoot);
        }
        "slide_up" | "slide_left" => {
            let v = l.tr("position").at(s).v3();
            let from = if id == "slide_up" { [v[0], v[1] + size[1] * 0.6, v[2]] } else { [v[0] + size[0] * 0.8, v[1], v[2]] };
            anim(l.tr_mut("position"), &[(s, Value::V3(from)), (s + 0.8, Value::V3(v))], EaseKind::Expo);
            anim(l.tr_mut("opacity"), &[(s, n(0.)), (s + 0.4, n(100.))], EaseKind::Easy);
        }
        "spin_in" => {
            let (r, v) = (l.tr("rotation").at(s).num(), l.tr("scale").at(s).v3());
            anim(l.tr_mut("rotation"), &[(s, n(r - 180.)), (s + 0.8, n(r))], EaseKind::Expo);
            anim(l.tr_mut("scale"), &[(s, Value::V3([0., 0., v[2]])), (s + 0.8, Value::V3(v))], EaseKind::Expo);
        }
        "float" => l.tr_mut("position").expr = Some("value + [Math.sin(time * 1.3) * 12, Math.sin(time * 2) * 18]".into()),
        "wiggle" => l.tr_mut("position").expr = Some("wiggle(2, 25)".into()),
        "spin" => l.tr_mut("rotation").expr = Some("value + time * 90".into()),
        "pulse" => l.tr_mut("scale").expr = Some("var s = 1 + 0.08 * Math.sin(time * 5);\nmul(value, s)".into()),
        "glow_flicker" => {
            l.tr_mut("opacity").expr = Some("seedRandom(Math.floor(time * 18), true);\nrandom() > 0.15 ? value : value * 0.25".into());
            if let Some(f) = l.root.child_mut("effects") {
                f.items.push(Node::Group(new_group("fx.glow", size).with("threshold", n(20.)).with("intensity", n(1.6))));
            }
        }
        "cam_push" => {
            let v = l.tr("scale").at(s).v3();
            anim(l.tr_mut("scale"), &[(s, Value::V3(v)), (e, Value::V3([v[0] * 1.12, v[1] * 1.12, v[2]]))], EaseKind::Linear);
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn comp() -> (Project, u64, Vec<u64>) {
        let mut p = Project::default();
        let mut c = Comp::new(800, 600, 25., 4.);
        for n in ["A", "B", "C"] {
            c.layers.push(Layer::new(n, LayerKind::Solid, 4., [800., 600.]));
        }
        let ids = c.layers.iter().map(|l| l.id).collect();
        let id = p.add("C1", ItemKind::Comp(c), None);
        (p, id, ids)
    }
    #[test]
    fn duplicate_remaps_links() {
        let (mut p, id, l) = comp();
        let c = p.comp_mut(id).unwrap();
        c.layer_mut(l[0]).unwrap().parent = Some(l[1]);
        let n = duplicate(c, &[l[0], l[1]]);
        assert_eq!(c.layers.len(), 5);
        assert_eq!(c.layer(n[0]).unwrap().parent, Some(n[1]));
        assert_eq!(c.layer(n[0]).unwrap().name, "A 2");
    }
    #[test]
    fn split_and_delete() {
        let (mut p, id, l) = comp();
        let c = p.comp_mut(id).unwrap();
        let b = split(c, l[1], 2.).unwrap();
        assert_eq!((c.layer(l[1]).unwrap().tout, c.layer(b).unwrap().tin), (2., 2.));
        assert!(split(c, l[1], 3.).is_none());
        c.layer_mut(l[0]).unwrap().parent = Some(b);
        delete_layers(c, &[b]);
        assert_eq!(c.layer(l[0]).unwrap().parent, None);
    }
    #[test]
    fn precompose_moves_layers() {
        let (mut p, id, l) = comp();
        let (n, nl) = precompose(&mut p, id, &[l[1], l[2]], "Pre").unwrap();
        assert_eq!(p.comp(n).unwrap().layers.len(), 2);
        let c = p.comp(id).unwrap();
        assert_eq!(c.layers.len(), 2);
        assert_eq!(c.index_of(nl), Some(1));
        assert!(p.contains(id, n) && !p.contains(n, id));
        delete_items(&mut p, &[n]);
        assert_eq!(p.comp(id).unwrap().layers.len(), 1);
    }
    #[test]
    fn parenting_keeps_world_transform() {
        let (mut p, id, l) = comp();
        {
            let c = p.comp_mut(id).unwrap();
            let a = c.layer_mut(l[0]).unwrap();
            a.tr_mut("rotation").value = Value::Num(30.);
            a.tr_mut("scale").value = Value::V3([50., 50., 100.]);
            let b = c.layer_mut(l[1]).unwrap();
            b.tr_mut("position").value = Value::V3([100., 50., 0.]);
            b.tr_mut("rotation").value = Value::Num(-70.);
        }
        let w = |p: &Project| { let c = p.comp(id).unwrap(); layer_matrix(p, c, c.layer(l[1]).unwrap(), 0.) };
        let before = w(&p);
        assert!(set_parent(&mut p, id, l[1], Some(l[0]), 0.));
        assert!(before.abs_diff_eq(w(&p), 1e-6));
        assert!(!set_parent(&mut p, id, l[0], Some(l[1]), 0.), "siklus harus ditolak");
        assert!(set_parent(&mut p, id, l[1], None, 0.));
        assert!(before.abs_diff_eq(w(&p), 1e-6));
    }
    #[test]
    fn presets_apply_and_project_roundtrips() {
        let (mut p, id, _) = comp();
        let c = p.comp_mut(id).unwrap();
        for (k, _, text) in PRESETS {
            let mut l = Layer::new("x", if *text { LayerKind::Text } else { LayerKind::Solid }, 4., [800., 600.]);
            assert!(apply_preset(&mut l, k, 0.5, [800., 600.]), "{k}");
            c.layers.push(l);
        }
        let q = Project::from_json(&p.to_json()).unwrap();
        assert_eq!(p, q);
        assert!(Project::from_json("{\"format\":99,\"items\":[]}").is_err());
        assert!(Project::from_json("bukan json").is_err());
    }
    #[test]
    fn reverse_keys_swaps_values() {
        let mut p = Prop::new(1, "opacity", Value::Num(0.));
        for (t, v) in [(0., 0.), (1., 10.), (4., 40.)] {
            p.set_key(t, Value::Num(v));
        }
        reverse_keys(&mut p, &[0, 1, 2]);
        assert_eq!(p.keys.iter().map(|k| (k.t, k.v.num())).collect::<Vec<_>>(), [(0., 40.), (3., 10.), (4., 0.)]);
    }
}
