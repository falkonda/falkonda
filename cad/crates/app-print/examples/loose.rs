//! Where walls of a printer's file have nothing below them: `loose FILE.gcode...`.
use app_print::{Corner, back::{air, read}};
fn main() {
    for f in std::env::args().skip(1) {
        let Ok(s) = std::fs::read_to_string(&f) else { println!("{f}: cannot be read"); continue };
        let r = read(&s, 5000.0, Corner::Jump(8.0), true);
        let a = air(&r);
        println!("{f}: {:.1} mm of walls, {:.0} mm of support", a.loose, a.prop);
        for (p, q, l) in a.spots { println!("  z {:.2} from {:.2} {:.2} to {:.2} {:.2}, {l:.2} mm", p[2], p[0], p[1], q[0], q[1]); }
    }
}
