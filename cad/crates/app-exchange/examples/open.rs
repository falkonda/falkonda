//! Opens Fusion files and says what became of every step.
fn main() {
    for f in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        match std::fs::read(&f).map_err(|e| app_exchange::bad(e.to_string())).and_then(|b| app_exchange::open(&b, "Part")) {
            Ok(o) => println!("{f} ({:.1?})\n{}", t.elapsed(), o.report),
            Err(e) => println!("{f}: {e}"),
        }
    }
}
