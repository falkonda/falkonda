use ecad_diptrace::binary::{board, bytes::Bytes, details};
fn main() {
    for f in std::env::args().skip(1) {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 8, wide: false };
        let Some(d) = board::read(&mut b) else { println!("{f} no"); continue };
        let e = details::read(&mut b, &d);
        println!("== {} v{} layers {} widths {:?}", f.rsplit('/').next().unwrap(), d.version, d.layers.len(), e.widths);
        for l in &d.layers { println!("  L {l:?}"); }
        for c in &d.classes { println!("  C {:?} {:?} vias {:?}", c.row, c.layers.first(), c.vias); }
        for v in &d.vias { println!("  V {v:?}"); }
        for c in e.clearances.iter().take(1) { println!("  K {c:?}"); }
        for c in e.sizes.iter().take(1) { println!("  S {c:?}"); }
        for c in &e.stack { println!("  T {c:?}"); }
        for p in &d.pours { println!("  P {:?} {:?} {:?} lines {} regions {} spokes {}", p.row, p.width, p.tail, p.lines.len(), p.regions.len(), p.spokes.len()); }
    }
}
