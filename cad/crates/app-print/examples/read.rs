//! Reads G-code back, of any program, and says what it does: `cargo run --release -p app-print --example read -- part.gcode …`
use app_print::{Corner, back::read};
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(s) = std::fs::read_to_string(&f) else { continue };
        let r = read(&s, 5000.0, Corner::Jump(8.0), false);
        println!("{f}: {} layers, {:.0} min, {:.2} g of PETG, {} pulls", r.layers, r.time / 60.0, r.vol * 1.27 / 1000.0, r.pulls);
        for (k, v) in &r.by { println!("  {k}: {:.1} m, {:.2} g, {:.1} min", v[0] / 1000.0, v[1] * 1.27 / 1000.0, v[2] / 60.0); }
    }
}
