//! Which bodies a file says it has now, step by step or component by component, and where they stand: states FILE...
fn main() {
    for f in std::env::args().skip(1) {
        let Ok((_, d)) = std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| app_exchange::decode(&b).map_err(|e| e.to_string())) else { println!("{f}: not read"); continue };
        let ir = d.into_parts().0;
        println!("== {f}: {} bodies", ir.geometry.bodies.len());
        let of = |id: &cadmpeg_ir::ids::BodyId| ir.geometry.bodies.iter().find(|b| b.id == *id).map_or("gone".into(), |b| format!("{} {:?} {:?} shown {:?}", id.as_str().rsplit(':').next().unwrap_or(""), b.kind, b.name, b.visible));
        for s in &ir.design.scopes {
            for c in &s.current { println!(" {:?} {}", c.at, c.native_ref.as_ref().map_or("", |n| n.as_str())); for b in &c.bodies { println!("    {}", of(b)); } }
            for b in &s.unproduced { println!(" unproduced {}", of(b)); }
            for (b, at, path, hidden) in app_exchange::solid::places(&ir, &s.definition) { let r = at.affine_rows(); println!(" at {path:?} hidden {hidden} [{:.2} {:.2} {:.2}] {}", r[0][3], r[1][3], r[2][3], of(&b)); }
        }
    }
}
