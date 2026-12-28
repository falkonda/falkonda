//! What the joints of a file say, to look at: `cargo run -p app-exchange --example joints -- file.f3z`.
use cadmpeg_ir::design::feature::FeatureOperation as Op;
fn main() {
    for f in std::env::args().skip(1) {
        let (_, d) = app_exchange::decode(&std::fs::read(&f).expect("a file")).expect("it can be read");
        let ir = d.ir();
        for o in &ir.model.occurrences { println!("{:?} of {:?} at {:?}", o.id, o.prototype, o.transform); }
        for q in &ir.design.features { if matches!(q.definition.operation, Op::Joint(_) | Op::RigidGroup(_)) { println!("{q:#?}"); } }
    }
}
