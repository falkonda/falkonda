//! Lists the variables of a program: `cargo run -p ecad-debug --example variables -- lamp.elf`.
fn main() {
    for path in std::env::args().skip(1) {
        let all = ecad_debug::variables(path.as_ref());
        println!("{path}: {}, {} of its own", all.len(), all.iter().filter(|v| v.is_own).count());
        for v in all.iter().take(25) {
            println!("  {:#010x} {} {} ({}) {}", v.at, v.name, v.kind.name(), v.file, v.is_own);
        }
    }
}
