use bm_core::*;
fn main(){
 let mut p=Project::default(); let mut c=Comp::new(640,360,25.,4.);
 c.markers.push(Marker::at(1.0,"m"));
 let mk=|n:&str,k:LayerKind|{let mut l=Layer::new(n,k,4.,[640.,360.]); l.three_d=matches!(l.kind,LayerKind::Solid); l};
 let mut s=mk("S",LayerKind::Solid);
 if let Some(m)=s.root.child_mut("masks"){ let mut g=new_group("mask",[640.,360.]); g.name="Mask 1".into(); m.items.push(Node::Group(g)); }
 if let Some(m)=s.root.child_mut("effects"){ let mut g=new_group("fx.gaussian",[640.,360.]); g.name="Gaussian Blur".into(); m.items.push(Node::Group(g)); }
 s.markers.push(Marker::at(1.0,"m"));
 c.layers.push(s); c.layers.push(mk("C",LayerKind::Camera)); c.layers.push(mk("L",LayerKind::Light)); c.layers.push(mk("T",LayerKind::Text)); c.layers.push(mk("N",LayerKind::Null));
 { let q=c.layers[0].tr_mut("rotation"); q.set_key(0.,Value::Num(0.)); q.set_key(2.,Value::Num(90.)); }
 let id=p.add("c",ItemKind::Comp(c),None);
 let src=std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
 for l in src.lines().filter(|l|!l.trim().is_empty()) {
  let (grp,e)=l.split_once('|').unwrap();
  let txt=grp.starts_with("Teks"); let mut q=p.clone();
  let (li,key)=if txt {(3,"text")} else {(0,"rotation")};
  { let l=&mut q.comp_mut(id).unwrap().layers[li]; let pr= if txt { l.root.child_mut("text").unwrap().prop_mut(key).unwrap() } else { l.tr_mut(key) }; pr.expr=Some(if txt {e.into()} else {format!("var q=({e}); typeof q=='undefined' ? nope_undefined : 1")}); pr.expr_on=true; }
  let cc=q.comp(id).unwrap(); let l=&cc.layers[li]; let pr= if txt { l.root.child("text").unwrap().prop(key).unwrap() } else { l.tr(key) };
  let r=eval::eval_prop_result(&q,cc,l,pr,1.0);
  println!("{}|{}|{}",grp,e,match r {Ok(_)=>"OK".into(),Err(e)=>format!("GAGAL {}",e.replace('\n'," "))});
 }}
