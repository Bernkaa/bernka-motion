//! Create Nulls From Paths serta Group dan Ungroup Shapes.
use crate::cmds::Cmd;
use crate::state::*;
use bm_core::*;

/// Ekspresi yang menunjuk path, misalnya `thisComp.layer("Shape").content("Path 1").path`.
fn find_link(l: &Layer, prop: u64) -> Option<String> {
    fn rec<'a>(g: &'a Group, prop: u64) -> Option<(&'a Group, &'a Prop)> {
        for n in &g.items { match n { Node::Prop(p) if p.uid == prop => return Some((g, p)), Node::Group(x) => if let Some(v) = rec(x, prop) { return Some(v) }, _ => {} } }
        None
    }
    rec(&l.root, prop).map(|(g, p)| crate::timeline::link(l, g, p))
}
/// Nama yang belum dipakai layer mana pun, karena ekspresi mencari layer menurut namanya.
fn fresh(c: &Comp, n: &str) -> String {
    let n = n.replace(['"', '\\'], "'");
    (1..).map(|i| if i == 1 { n.clone() } else { format!("{n} ({i})") }).find(|x| c.layers.iter().all(|l| l.name != *x)).unwrap_or(n)
}
/// Buat null untuk path `prop` di layer `id`. `off` = geseran grup path di ruang layer.
pub fn nulls(c: &mut Comp, id: u64, prop: u64, path: &BPath, off: [f64; 2], mode: Cmd, pos: &[[f64; 3]]) -> Result<Vec<u64>, String> {
    let l = c.layer(id).ok_or("Layer tidak ada")?;
    let src = find_link(l, prop).ok_or("Path tidak ditemukan")?;
    let (lname, t3, dur, size) = (l.name.replace(['"', '\\'], "'"), l.three_d, c.dur, [c.w as f64, c.h as f64]);
    if c.layers.iter().filter(|l| l.name == lname).count() != 1 { return Err(format!("Nama layer \"{lname}\" dipakai lebih dari sekali atau memuat tanda kutip. Ganti namanya dulu supaya ekspresinya tidak salah alamat")) }
    let o = format!("[{:.3}, {:.3}]", off[0], off[1]);
    let host = format!("thisComp.layer(\"{lname}\")");
    let mut new = vec![];
    let make = |c: &Comp, n: &str, p: [f64; 3]| {
        let mut k = Layer::new(&fresh(c, n), LayerKind::Null, dur, size);
        k.tr_mut("anchor").value = Value::V3([50., 50., 0.]);
        k.three_d = t3;
        k.tr_mut("position").value = Value::V3(p);
        k
    };
    let at = c.layers.iter().position(|l| l.id == id).unwrap_or(0);
    if mode == Cmd::NullTrace {
        let mut k = make(c, &format!("Trace {lname}"), pos.first().copied().unwrap_or([0.; 3]));
        k.root.child_mut("effects").ok_or("Layer rusak")?.items.push(Node::Group({ let mut g = new_group("fx.slider", size); g.name = "Progress".into(); let p = g.prop_mut("slider").ok_or("Slider tidak ada")?; p.set_key(0., Value::Num(0.)); p.set_key(4f64.min(dur), Value::Num(100.)); p.expr = Some("loopOut(\"cycle\")".into()); g }));
        k.tr_mut("position").expr = Some(format!("var l = {host};\nvar k = effect(\"Progress\")(\"Slider\") / 100;\nl.toComp({src}.pointOnPath(k) + {o});"));
        k.tr_mut("rotation").expr = Some(format!("var l = {host};\nvar k = effect(\"Progress\")(\"Slider\") / 100;\nvar v = {src}.tangentOnPath(k);\nvar a = l.toComp([0, 0]), b = l.toComp(v);\nradiansToDegrees(Math.atan2(b[1] - a[1], b[0] - a[0]));"));
        new.push(k.id);
        c.layers.insert(at, k);
        return Ok(new);
    }
    let mut names = vec![];
    for (i, _) in path.pts.iter().enumerate() {
        let mut k = make(c, &format!("{lname} [{i}]"), pos.get(i).copied().unwrap_or([0.; 3]));
        if mode == Cmd::NullPoints { k.tr_mut("position").expr = Some(format!("var l = {host};\nl.toComp({src}.points()[{i}] + {o});")) }
        names.push(k.name.clone());
        new.push(k.id);
        c.layers.insert(at + i, k);
    }
    if mode == Cmd::PointNulls {
        let list = names.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
        let e = format!("var n = [{list}];\nvar p = points();\nfor (var i = 0; i < n.length && i < p.length; i++) {{\n  var q = thisComp.layer(n[i]);\n  p[i] = fromCompToSurface(q.toComp(q.transform.anchorPoint)) - {o};\n}}\ncreatePath(p, inTangents(), outTangents(), isClosed());");
        if let Some(p) = c.layer_mut(id).and_then(|l| l.root.find_prop_mut(prop)) { p.expr = Some(e); p.expr_on = true }
    }
    Ok(new)
}
/// Bungkus satu isi (atau semuanya) ke dalam grup baru.
pub fn group(l: &mut Layer, pick: Option<u64>) -> Option<u64> {
    fn rec(g: &mut Group, pick: u64) -> Option<u64> {
        if let Some(i) = g.items.iter().position(|n| matches!(n, Node::Group(x) if x.uid == pick && x.kind != "shape.transform")) {
            let Node::Group(x) = g.items.remove(i) else { return None };
            let mut w = new_group("shape.group", [1.; 2]);
            w.name = format!("Group: {}", x.name);
            w.items = vec![Node::Group(x), Node::Group(new_group("shape.transform", [1.; 2]))];
            let u = w.uid;
            g.items.insert(i, Node::Group(w));
            return Some(u);
        }
        g.items.iter_mut().find_map(|n| if let Node::Group(x) = n { rec(x, pick) } else { None })
    }
    let c = l.root.child_mut("contents")?;
    if let Some(u) = pick.and_then(|p| rec(c, p)) { return Some(u) }
    if c.items.is_empty() { return None }
    let mut w = new_group("shape.group", [1.; 2]);
    w.items = std::mem::take(&mut c.items);
    w.items.push(Node::Group(new_group("shape.transform", [1.; 2])));
    let u = w.uid;
    c.items.push(Node::Group(w));
    Some(u)
}
/// Buka grup; ditolak bila Transform grupnya sudah diubah, karena isinya akan bergeser.
pub fn ungroup(l: &mut Layer, pick: u64) -> Result<(), String> {
    fn rec(g: &mut Group, pick: u64) -> Option<Result<(), String>> {
        if let Some(i) = g.items.iter().position(|n| matches!(n, Node::Group(x) if x.uid == pick && x.kind == "shape.group")) {
            let Node::Group(x) = &g.items[i] else { return None };
            let base = new_group("shape.transform", [1.; 2]);
            if x.groups().filter(|t| t.kind == "shape.transform").any(|t| t.items.iter().any(|n| matches!(n, Node::Prop(p) if p.animated() || p.expr.is_some() || base.prop(&p.key).is_some_and(|q| q.value != p.value)))) { return Some(Err("Transform grup ini sudah diubah. Kembalikan dulu ke bawaan supaya isinya tidak bergeser".into())) }
            let v: Vec<Node> = x.items.iter().filter(|n| !matches!(n, Node::Group(t) if t.kind == "shape.transform")).cloned().collect();
            g.items.splice(i..=i, v);
            return Some(Ok(()));
        }
        g.items.iter_mut().find_map(|n| if let Node::Group(x) = n { rec(x, pick) } else { None })
    }
    l.root.child_mut("contents").and_then(|c| rec(c, pick)).unwrap_or(Err("Pilih grup shape di Timeline dulu".into()))
}
impl App {
    pub fn null_cmd(&mut self, c: Cmd) {
        let p = self.proj.clone();
        let Some(k) = self.comp.and_then(|i| p.comp(i)) else { return };
        // Path aktif, atau satu-satunya path di layer terpilih.
        let hit = self.act(&p, k).map(|a| (a.layer, a.prop, a.path, a.off)).or_else(|| { let l = self.sel.first().and_then(|i| k.layer(*i))?; let mut v: Vec<_> = self.paths_of(l).into_iter().map(|x| (l.id, x.0, x.1, (x.3)([0.; 2]))).collect(); (v.len() == 1).then(|| v.remove(0)) });
        let Some((id, prop, path, off)) = hit else { return self.err("Pilih path atau mask di Timeline dulu. Rectangle dan Ellipse perlu Convert To Bezier Path") };
        if path.pts.is_empty() || path.pts.len() > 200 { return self.err("Path ini kosong atau titiknya lebih dari 200") }
        let Some(l) = k.layer(id) else { return };
        let m = eval::layer_matrix(&p, k, l, self.time);
        let pos: Vec<[f64; 3]> = path.pts.iter().map(|q| { let (x, y) = (q.p[0] + off[0], q.p[1] + off[1]); if l.three_d { let w = m.transform_point3([x, y, 0.].into()); [w.x, w.y, w.z] } else { let w = eval::layer_to_comp(&p, k, l, self.time, [x, y, 0.]).unwrap_or([x, y]); [w[0], w[1], 0.] } }).collect();
        let mut r = Ok(vec![]);
        self.edit_comp("Create Nulls From Paths", false, |k| r = nulls(k, id, prop, &path, off, c, &pos));
        match r { Ok(v) => { self.say(match c { Cmd::PointNulls => "Gerakkan null untuk mengubah bentuk path", Cmd::NullPoints => "Jadikan null sebagai parent supaya layer lain mengikuti titiknya", _ => "Ubah keyframe Progress pada null untuk mengatur lajunya" }); self.sel = v; } Err(e) => self.err(e) }
    }
    pub fn shape_group(&mut self, c: Cmd) {
        let (ids, pick) = (self.sel.clone(), self.group);
        let Some(id) = ids.first().copied() else { return };
        let mut r = Ok(None);
        self.edit_layers("Group Shapes", false, &[id], |l| r = if c == Cmd::GroupShapes { Ok(group(l, pick)) } else { pick.map_or(Err("Pilih grup shape di Timeline dulu".to_string()), |p| ungroup(l, p)).map(|_| None) });
        match r { Ok(u) => self.group = u, Err(e) => self.err(e) }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn proj() -> (Project, u64, u64, u64, BPath) {
        let mut p = Project::default();
        let mut c = Comp::new(400, 300, 25., 4.);
        let mut l = Layer::new("Garis", LayerKind::Shape, 4., [400., 300.]);
        l.tr_mut("position").value = Value::V3([100., 50., 0.]);
        let b = BPath { pts: vec![BPt::corner(0., 0.), BPt::corner(100., 0.), BPt::corner(100., 80.)], closed: false };
        let g = new_group("shape.path", [1.; 2]).with("path", Value::Path(b.clone()));
        let u = g.prop("path").unwrap().uid;
        l.root.child_mut("contents").unwrap().items.push(Node::Group(g));
        let id = l.id;
        c.layers.push(l);
        let k = p.add("c", ItemKind::Comp(c), None);
        (p, k, id, u, b)
    }
    fn pos(p: &Project, k: u64, l: u64, t: f64) -> [f64; 3] { let c = p.comp(k).unwrap(); let l = c.layer(l).unwrap(); eval::Params { proj: p, comp: c, layer: l, group: l.root.child("transform").unwrap(), t }.get("position").v3() }
    #[test]
    fn null_mengikuti_titik_dan_sebaliknya() {
        let (mut p, k, id, u, b) = proj();
        let v = nulls(p.comp_mut(k).unwrap(), id, u, &b, [0.; 2], Cmd::NullPoints, &[]).unwrap();
        assert_eq!(v.len(), 3);
        let q = pos(&p, k, v[2], 1.);
        assert!((q[0] - 200.).abs() < 1e-6 && (q[1] - 130.).abs() < 1e-6, "{q:?}");
        let (mut p, k, id, u, b) = proj();
        let v = nulls(p.comp_mut(k).unwrap(), id, u, &b, [0.; 2], Cmd::PointNulls, &[[100., 50., 0.], [260., 90., 0.], [200., 130., 0.]]).unwrap();
        let c = p.comp(k).unwrap();
        let l = c.layer(id).unwrap();
        let g = l.root.child("contents").unwrap().groups().next().unwrap();
        let x = eval::Params { proj: &p, comp: c, layer: l, group: g, t: 0. }.get("path");
        let Value::Path(x) = x else { panic!() };
        assert!((x.pts[1].p[0] - 160.).abs() < 1e-6 && (x.pts[1].p[1] - 40.).abs() < 1e-6 && v.len() == 3, "{x:?}");
        let (mut p, k, id, u, b) = proj();
        let v = nulls(p.comp_mut(k).unwrap(), id, u, &b, [0.; 2], Cmd::NullTrace, &[]).unwrap();
        let (a, z) = (pos(&p, k, v[0], 0.), pos(&p, k, v[0], 2.));
        assert!((a[0] - 100.).abs() < 0.5 && z[0] > 180., "{a:?} {z:?}");
    }
    #[test]
    fn grup_dibungkus_dan_dibuka() {
        let (mut p, k, id, ..) = proj();
        let l = p.comp_mut(k).unwrap().layer_mut(id).unwrap();
        let was = l.root.child("contents").unwrap().clone();
        let u = group(l, None).unwrap();
        let inner = l.root.find_group(u).unwrap().groups().next().unwrap().uid;
        let w = group(l, Some(inner)).unwrap();
        ungroup(l, w).unwrap();
        ungroup(l, u).unwrap();
        assert_eq!(l.root.child("contents").unwrap(), &was);
        let u = group(l, None).unwrap();
        if let Some(Node::Group(t)) = l.root.find_group_mut(u).unwrap().items.last_mut() { t.prop_mut("rotation").unwrap().value = Value::Num(5.) }
        assert!(ungroup(l, u).is_err() && ungroup(l, 1).is_err());
    }
}
