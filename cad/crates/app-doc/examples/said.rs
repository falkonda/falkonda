//! What STEP files say of sizes and tolerances, one line for each: to compare with another program.
use app_doc::pmi::{Is, read};

fn main() {
    for p in std::env::args().skip(1) {
        let t = match std::fs::read(&p) { Ok(b) => String::from_utf8_lossy(&b).into_owned(), Err(e) => { eprintln!("{p}: {e}"); continue } };
        let f = read(&t);
        println!("{p}\t{} said\t{} not understood\t{} only drawn\t{} solids", f.told.len(), f.left, f.drawn, f.counts.len());
        for t in &f.told {
            let what = match &t.is { Is::Frame { form, round, most, to } => format!("Frame {form:?} {}{}{}", if *round { "round " } else { "" }, if *most { "most " } else { "" }, to.iter().collect::<String>()), i => format!("{i:?}") };
            println!("  {what}\t{}\t{:?}\t{}+{} faces", t.value.map_or("-".into(), |v| format!("{v:.4}")), t.tolerance, t.a.len(), t.b.len());
        }
    }
}
