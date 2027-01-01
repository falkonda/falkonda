//! What the reader of a file without steps finds, before and after its edges are joined, and what it says it could not take: losses FILE...
//! With `RINGS=1` every border with its edges.
use cadmpeg_ir::brep::Topology;
use std::collections::BTreeMap;
fn told(g: &Topology) {
    let mut kinds: BTreeMap<String, usize> = BTreeMap::new();
    for b in &g.bodies { *kinds.entry(format!("{:?}", b.kind)).or_default() += 1; }
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for c in &g.coedges { *uses.entry(c.edge.as_str()).or_default() += 1; }
    println!("bodies {kinds:?}, faces {}, loops {}, edges {}, open {}, surfaces {}, curves {}", g.faces.len(), g.loops.len(), g.edges.len(), uses.values().filter(|n| **n == 1).count(), g.surfaces.len(), g.curves.len());
    if std::env::var_os("RINGS").is_none() { return; }
    let short = |s: String| s.chars().take(150).collect::<String>();
    for f in &g.faces {
        println!(" face {} {:?} {}", f.id.as_str(), f.sense, g.surfaces.iter().find(|s| s.id == f.surface).map_or(String::new(), |s| short(format!("{:?}", s.geometry))));
        for l in g.loops.iter().filter(|l| l.face == f.id) {
            println!("  loop {}", l.id.as_str());
            for c in l.coedges() {
                let Some(c) = g.coedges.iter().find(|x| x.id == *c) else { continue };
                let Some(e) = g.edges.iter().find(|e| e.id == c.edge) else { continue };
                let at = |v: &cadmpeg_ir::ids::VertexId| g.vertices.iter().find(|x| x.id == *v).and_then(|v| g.points.iter().find(|p| p.id == v.point)).map_or(String::new(), |p| { let p = p.position(); format!("{:.4},{:.4},{:.4}", p.x, p.y, p.z) });
                let kind = e.curve().and_then(|c| g.curves.iter().find(|x| x.id == *c)).map_or("none".into(), |c| short(format!("{:?}", c.geometry)).split(['{', ' ']).take(1).collect::<String>() + &short(format!("{:?}", c.geometry)).chars().skip(7).take(30).collect::<String>());
                println!("   {} {:?} {} -> {}  {} {:?}", e.id.as_str(), c.sense, e.ends.as_ref().map_or("-".into(), |n| at(&n.start)), e.ends.as_ref().map_or("-".into(), |n| at(&n.end)), kind, match &e.carrier { cadmpeg_ir::topology::EdgeCarrier::Bounded(_, r) => Some(r.endpoints()), _ => None });
            }
        }
    }
}
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(b) = std::fs::read(&f) else { continue };
        println!("== {f}");
        match app_exchange::decode(&b) {
            Err(e) => println!("{e}"),
            Ok((_, d)) => {
                let mut l: BTreeMap<String, usize> = BTreeMap::new();
                for n in &d.report().losses { *l.entry(format!("{:?} {}", n.severity, n.message.chars().take(260).collect::<String>())).or_default() += 1; }
                for (m, n) in l.iter().take(25) { println!("  {n}x {m}"); }
                let mut ir = d.into_parts().0;
                told(&ir.geometry);
                let gap = app_exchange::join::join(&mut ir);
                println!("joined with {gap}");
                told(&ir.geometry);
            }
        }
    }
}
