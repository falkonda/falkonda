//! What the solids of a file are like for the kernel: geo FILE...  With OUT=folder they are written there as STEP files.
use kern_script::{Kernel, kernel::Ctx};
fn main() {
    for f in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        let step = match std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| app_exchange::as_step_file(&b).map_err(|e| e.to_string())) { Ok(s) => s, Err(e) => { println!("{f}: {e}"); continue; } };
        println!("{f}: {} bytes of STEP ({:.1?})", step.len(), t.elapsed());
        if let Ok(p) = std::env::var("OUT") && let Some(n) = std::path::Path::new(&f).file_stem() { if let Err(e) = std::fs::write(std::path::Path::new(&p).join(n).with_extension("step"), &step) { println!("   {e}"); } }
        match kern_occt::Occt.read(&Ctx::new(1, Default::default()), &step) {
            Ok(l) => for b in &l { println!("   volume {:?}, {}", b.mass().map(|m| m.volume), kern_occt::Occt.check(b).map_or_else(|e| format!("{e:?}"), |c| if c.is_empty() { "sound".into() } else { c.join("; ") })); },
            Err(e) => println!("   {e:?}"),
        }
    }
}
