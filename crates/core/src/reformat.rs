//! Ubah format: salin komposisi ke ukuran kanvas lain dan tata ulang isinya.
use crate::anim::Prop;
use crate::eval::layer_matrix;
use crate::model::*;
use crate::ops::clone_layers;
use crate::registry::{prop_spec, Def};
use crate::value::Value;

/// `bounds` memberi kotak isi layer dalam ruang layer.
pub fn reformat(p: &mut Project, cid: u64, w: u32, h: u32, name: &str, bounds: &dyn Fn(&Layer) -> Option<[f64; 4]>) -> Option<u64> {
    let folder = p.item(cid)?.folder;
    let c = p.comp(cid)?.clone();
    // Komposisi bersarang yang memenuhi kanvas ikut ditata ulang, bukan dipotong.
    let mut nested: Vec<(u64, u64)> = vec![];
    for l in &c.layers {
        let LayerKind::Item(i) = l.kind else { continue };
        if nested.iter().any(|x| x.0 == i) || !p.comp(i).is_some_and(|x| (x.w, x.h) == (c.w, c.h)) { continue }
        let nm = format!("{} {w}x{h}", p.item(i).map_or("", |x| &x.name));
        if let Some(n) = reformat(p, i, w, h, &nm, bounds) { nested.push((i, n)) }
    }
    let (o, n) = ([c.w as f64, c.h as f64], [w as f64, h as f64]);
    let r = [n[0] / o[0], n[1] / o[1]];
    let mut out = c.clone();
    (out.w, out.h) = (w, h);
    let shift = [(n[0] - o[0]) / 2., (n[1] - o[1]) / 2.];
    let each = |q: &mut Prop, f: &dyn Fn([f64; 3]) -> [f64; 3]| {
        if let Some(s) = &mut q.split {
            // Pengubahannya terpisah per sumbu, jadi cukup diterapkan ke tiap anak.
            for (i, p) in s.iter_mut().enumerate() {
                let g = |v: &Value| { let mut a = [0.; 3]; a[i] = v.num(); Value::Num(f(a)[i]) };
                p.value = g(&p.value);
                p.keys.iter_mut().for_each(|k| k.v = g(&k.v));
            }
            return;
        }
        let g = |v: &Value| { let k = f(v.v3()); v.with_comps(&k) };
        let o = f([0.; 3]);
        for h in q.keys.iter_mut().flat_map(|k| [&mut k.ti, &mut k.to]).flatten() {
            let e = f(*h);
            *h = std::array::from_fn(|i| e[i] - o[i]);
        }
        q.value = g(&q.value);
        q.keys.iter_mut().for_each(|k| k.v = g(&k.v));
    };
    for (l, src) in out.layers.iter_mut().zip(&c.layers) {
        // Anak ikut induknya.
        if l.parent.is_some() {
            continue;
        }
        if l.is_3d() {
            each(l.tr_mut("position"), &|v| [v[0] + shift[0], v[1] + shift[1], v[2]]);
            for g in ["camera", "light"] {
                if let Some(g) = l.root.child_mut(g) {
                    if let Some(q) = g.prop_mut("target") { each(q, &|v| [v[0] + shift[0], v[1] + shift[1], v[2]]) }
                    // Bidang pandang melebar secukupnya supaya adegan tetap muat.
                    if let Some(q) = g.prop_mut("zoom") { each(q, &|v| [v[0] * r[0].min(1.).max(r[1].min(1.) * 0.4), v[1], v[2]]) }
                }
            }
            continue;
        }
        let t = (src.tin + src.tout) / 2.;
        let m = layer_matrix(p, &c, src, t);
        let quad: Vec<[f64; 2]> = bounds(src).map_or(vec![], |b| [[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]].iter().map(|q| { let v = m.transform_point3([q[0], q[1], 0.].into()); [v.x, v.y] }).collect());
        let span = |i: usize| quad.iter().map(|q| q[i]).fold((f64::MAX, f64::MIN), |a, v| (a.0.min(v), a.1.max(v)));
        let (bx, by) = if quad.is_empty() { ((0., 0.), (0., 0.)) } else { (span(0), span(1)) };
        let size = [bx.1 - bx.0, by.1 - by.0];
        let full = size[0] >= o[0] * 0.97 && size[1] >= o[1] * 0.97;
        if let (true, Some(n)) = (full, match l.kind { LayerKind::Item(i) => nested.iter().find(|x| x.0 == i).map(|x| x.1), _ => None }) {
            l.kind = LayerKind::Item(n);
            for k in ["anchor", "position"] { each(l.tr_mut(k), &|v| [v[0] * r[0], v[1] * r[1], v[2]]) }
            continue;
        }
        if full && l.kind == LayerKind::Solid {
            // Latar dan adjustment: kanvasnya sendiri yang diganti ukuran.
            let mut old = o;
            if let Some(q) = l.root.child_mut("source").and_then(|g| g.prop_mut("size")) { old = q.value.v2(); q.keys.clear(); q.value = Value::V2([old[0] * r[0], old[1] * r[1]]) }
            let _ = old;
            for k in ["anchor", "position"] { each(l.tr_mut(k), &|v| [v[0] * r[0], v[1] * r[1], v[2]]) }
            if let Some(fx) = l.root.child_mut("effects") {
                for e in &mut fx.items {
                    let Node::Group(g) = e else { continue };
                    let kind = g.kind.clone();
                    for q in &mut g.items {
                        if let Node::Prop(q) = q { if matches!(prop_spec(&kind, &q.key).map(|s| s.def), Some(Def::Rel(..))) { each(q, &|v| [v[0] * r[0], v[1] * r[1], v[2]]) } }
                    }
                }
            }
            continue;
        }
        let k = if full {
            // Foto dan video latar menutup seluruh kanvas.
            r[0].max(r[1]) / (size[0] / o[0]).min(size[1] / o[1]).max(1.)
        } else {
            let base = (r[0] * r[1]).sqrt();
            base.min(n[0] * 0.9 / size[0].max(1.)).min(n[1] * 0.9 / size[1].max(1.))
        };
        each(l.tr_mut("scale"), &|v| [v[0] * k, v[1] * k, v[2]]);
        // Setelah dipetakan, isi yang semula utuh di kanvas dijaga tetap utuh.
        let mut push = [0.; 2];
        if !full && !quad.is_empty() {
            let pos = src.tr("position").at(src.local(t)).v3();
            for (i, b) in [bx, by].into_iter().enumerate() {
                if b.0 < -1. || b.1 > o[i] + 1. { continue }
                let c = pos[i] * r[i];
                let (a, z) = (c + (b.0 - pos[i]) * k, c + (b.1 - pos[i]) * k);
                let pad = n[i] * 0.03;
                push[i] = if a < pad { pad - a } else if z > n[i] - pad { n[i] - pad - z } else { 0. };
            }
        }
        each(l.tr_mut("position"), &|v| [v[0] * r[0] + push[0], v[1] * r[1] + push[1], v[2]]);
    }
    out.layers = clone_layers(&out.layers);
    Some(p.add(name, ItemKind::Comp(out), folder))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn landscape_to_vertical_keeps_everything_visible() {
        let mut p = Project::default();
        let mut c = Comp::new(1920, 1080, 30., 4.);
        let solid = |n: &str, w: f64, h: f64, x: f64, y: f64| {
            let mut l = Layer::new(n, LayerKind::Solid, 4., [1920., 1080.]);
            l.root.child_mut("source").unwrap().prop_mut("size").unwrap().value = Value::V2([w, h]);
            l.tr_mut("anchor").value = Value::V3([w / 2., h / 2., 0.]);
            l.tr_mut("position").value = Value::V3([x, y, 0.]);
            l
        };
        c.layers = vec![solid("lebar", 1600., 200., 960., 200.), solid("pojok", 300., 300., 1750., 900.), solid("latar", 1920., 1080., 960., 540.)];
        let id = p.add("A", ItemKind::Comp(c), None);
        let b = |l: &Layer| { let s = l.root.child("source")?.prop("size")?.value.v2(); Some([0., 0., s[0], s[1]]) };
        let n = reformat(&mut p, id, 1080, 1920, "B", &b).unwrap();
        let c = p.comp(n).unwrap();
        for l in &c.layers {
            let (q, m) = (b(l).unwrap(), layer_matrix(&p, c, l, 1.));
            let (a, z) = (m.transform_point3([q[0], q[1], 0.].into()), m.transform_point3([q[2], q[3], 0.].into()));
            assert!(a.x >= -0.01 && a.y >= -0.01 && z.x <= 1080.01 && z.y <= 1920.01, "{} {a:?} {z:?}", l.name);
            if l.name == "latar" { assert!((z.x - 1080.).abs() < 0.01 && (z.y - 1920.).abs() < 0.01) }
        }
        assert_ne!(c.layers[0].id, p.comp(id).unwrap().layers[0].id);
    }
}
