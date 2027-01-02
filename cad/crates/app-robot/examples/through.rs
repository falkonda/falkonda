//! Takes robots through the program: a file becomes an assembly, that is written, read and becomes a robot again. Says what is different
//! then, and how far the links of the assembly are from where they should be: `cargo run --release -p app-robot --example through -- 100 robots/*.urdf`
use app_doc::app_joint::{self, Kind as Way, Place};
use app_doc::steps::MESH;
use app_doc::{Does, Project, What};
use app_mesh::Mesh;
use app_robot::asm::{How, Skin, into, out};
use app_robot::{Kind, Robot, read};
use kern_occt::kern_mesh::unpack;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

/// Only triangles, as the simple shapes need the kernel.
fn skins(p: &Project, a: &app_doc::Assembly) -> Vec<Skin> {
    let mut known: HashMap<u32, Vec<Arc<Mesh>>> = HashMap::new();
    let mut v = vec![];
    for (c, k) in &a.comps {
        let app_doc::assembly::Of::Part(of) = k.of else { continue };
        let l = known.entry(of).or_insert_with(|| p.item(of).and_then(|i| i.part()).map_or(vec![], |p| p.steps.iter().filter_map(|s| if let Does::File(f) = &s.does { f.data.strip_prefix(MESH) } else { None }).flat_map(|d| d.lines().filter_map(unpack).map(|m| Arc::new(Mesh { corners: m.p, triangles: m.t })).collect::<Vec<_>>()).collect()));
        v.extend(l.iter().map(|m| Skin { comp: *c, name: String::new(), color: [1.0; 4], mesh: m.clone() }));
    }
    v
}
fn moves(r: &Robot) -> usize { r.joints.iter().filter(|j| j.free() > 0).count() }
fn one(f: &str, poses: usize) -> Result<String, String> {
    let r = read(f.as_ref())?;
    let t = std::time::Instant::now();
    let c = into(&r)?;
    let secs = t.elapsed().as_secs_f64();
    let text = c.project.write();
    let back = Project::read(&text)?;
    if back != c.project { return Err("BAD the project is another one after writing".into()); }
    let Some(What::Assembly(a)) = back.item(c.asm).map(|i| &i.what) else { return Err("no assembly".into()) };
    let o = out(a, &skins(&back, a), &[], &How::default())?;
    let mut bad = vec![];
    for (w, x, y) in [("links", r.links.len(), o.links.len()), ("joints", moves(&r), moves(&o)), ("motors", r.motors.len(), o.motors.len()), ("loops", r.loops.len(), o.loops.len()), ("loose", r.loose.len(), o.loose.len()), ("stances", r.stances.len(), o.stances.len()), ("apart", r.apart.len(), o.apart.len()), ("hits", r.links.iter().map(|l| l.hits.len()).sum(), o.links.iter().map(|l| l.hits.len()).sum()), ("follow", r.joints.iter().filter(|j| j.follows.is_some()).count(), o.joints.iter().filter(|j| j.follows.is_some()).count())] { if x != y { bad.push(format!("{w} {x} -> {y}")); } }
    if (r.mass() - o.mass()).abs() > 1e-9 * r.mass() { bad.push(format!("mass {} -> {}", r.mass(), o.mass())); }
    let same = |x: Option<f64>, y: Option<f64>| match (x, y) { (Some(x), Some(y)) => (x - y).abs() < 1e-9 * (1.0 + x.abs()), (None, None) => true, _ => false };
    let of: Vec<Option<usize>> = r.joints.iter().map(|j| o.joint(&j.name)).collect();
    for (j, k) in r.joints.iter().zip(&of).filter(|j| j.0.free() > 0) { let Some(k) = k else { bad.push(format!("{} is gone", j.name)); continue }; let k = &o.joints[*k]; if !same(j.lo, k.lo) && !(j.lo > j.hi) || !same(j.hi, k.hi) && !(j.lo > j.hi) || !same(j.force, k.force) || !same(Some(j.damping), Some(k.damping)) || j.kind != k.kind && !matches!(j.kind, Kind::Screw { .. }) { bad.push(format!("{} is another: {:?} {:?} {:?} -> {:?} {:?} {:?}", j.name, j.kind, j.lo, j.hi, k.kind, k.lo, k.hi)); } }
    for (l, k) in r.links.iter().zip(&o.links) { if let (Some(a), Some(b)) = (l.heavy, k.heavy) && (a.middle - b.middle).norm() + a.about.iter().zip(b.about).map(|(a, b)| (a - b).abs()).sum::<f64>() / a.mass > 1e-9 { bad.push(format!("{} is heavy in another way", l.name)); } }
    // everywhere the same?
    let mut s = 11u64;
    let mut next = |lo: f64, hi: f64| { s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407); lo + (s >> 33) as f64 / (1u64 << 31) as f64 * (hi - lo) };
    let (mut far, mut asm) = (0f64, 0f64);
    let mut m = a.mech.clone();
    let tree = r.loops.is_empty() && r.joints.iter().all(|j| j.free() < 2);
    let mut refused = 0;
    for _ in 0..poses {
        let mut q = r.zero();
        for (q, j) in q.iter_mut().zip(&r.joints) { let n = q.len(); for v in q.iter_mut() { *v = if n == 1 && !(j.lo > j.hi) { let lo = j.lo.unwrap_or(-1.0); next(lo, j.hi.unwrap_or(lo + 2.0)) } else { next(-1.0, 1.0) }; } }
        r.along(&mut q);
        let mut p = o.zero();
        for (q, k) in q.iter().zip(&of) { if let Some(k) = k && p[*k].len() == q.len() { p[*k] = q.clone(); } }
        let (x, y) = (r.places(&q), o.places(&p));
        for (i, l) in r.links.iter().enumerate() { if let Some(k) = o.link(&l.name) { far = far.max((x[i].at - y[k].at).norm() * 1000.0); } }
        if !tree { continue; }
        let mut ok = true;
        for (q, j) in q.iter().zip(&r.joints) { if let ([v], None) = (&q[..], j.follows) { let id = m.joints().iter().find(|k| k.name == j.name).map(|k| k.id); if let Some(id) = id { let v = if j.kind == Kind::Slide { v * 1000.0 } else { v.to_degrees() }; if let Err(e) = m.go(id, v) { ok = false; if refused == 0 { bad.push(e.why.into()); } refused += 1; break; } } } }
        if !ok { continue; }
        for (i, l) in r.links.iter().enumerate() { if let Some(c) = m.components().iter().find(|c| c.name == l.name) { let w: Place = m.world(c.id); asm = asm.max((x[i].at * 1000.0 - w.at).norm()); } }
    }
    // loops have to hold as they came
    let mut m = a.mech.clone();
    let held = m.solve();
    if !held.ok { bad.push(format!("the joints do not hold: {:?}", a.mech.off())); }
    let _ = (Way::Rigid, app_joint::CompId::GROUND);
    if far > 0.001 || asm > 0.001 { bad.push("places".into()); }
    Ok(format!("{} {}: {} links, {} joints, {:.4} kg, places off by {far:.0e} mm, the assembly by {asm:.0e} mm, {} parts, {:.1} MB, {secs:.1} s{}", if bad.is_empty() { "ok " } else { "BAD" }, f.rsplit('/').take(2).collect::<Vec<_>>().join(" < "), r.links.len(), moves(&r), r.mass(), back.items.len() - 1, text.len() as f64 / 1e6, if bad.is_empty() { String::new() } else { format!("  [{}]", bad.iter().take(3).cloned().collect::<Vec<_>>().join("; ")) }))
}
fn main() {
    let mut a = std::env::args().skip(1);
    let n = a.next().and_then(|n| n.parse().ok()).unwrap_or(10);
    let all: Vec<String> = a.collect();
    let l: Vec<String> = all.par_iter().map(|f| one(f, n).unwrap_or_else(|e| format!("NO  {f}: {e}"))).collect();
    for s in &l { println!("{s}"); }
    println!("{} of {} are the same", l.iter().filter(|s| s.starts_with("ok")).count(), l.len());
}
