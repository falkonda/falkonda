//! What the reader of a file has to say about it: said FILE...  Its bodies, how they stand in each other, and what was lost.
fn main() {
    for f in std::env::args().skip(1) {
        println!("== {f}");
        let (_, d) = match std::fs::read(&f).map_err(|e| app_exchange::bad(e.to_string())).and_then(|b| app_exchange::decode(&b)) { Ok(d) => d, Err(e) => { println!("   {e}"); continue } };
        let ir = d.ir();
        for b in &ir.geometry.bodies { println!("   body {:?} {:?} {:?}", b.kind, b.name, b.id); }
        println!("   {} designs, {} copies, {} scopes, {} features", ir.model.product_definitions.len(), ir.model.occurrences.len(), ir.design.scopes.len(), ir.design.features.len());
        for f in ir.design.features.iter() { println!("   op {} \"{}\" {}", format!("{:?}", f.definition.operation).split(['(', ' ', '{']).next().unwrap_or(""), f.name.as_deref().unwrap_or(""), if std::env::var_os("ALL").is_some() { format!("{:?}", f.definition.operation) } else { String::new() }); }
        for l in d.report().losses.iter() { println!("   lost {l:?}"); }
    }
}
