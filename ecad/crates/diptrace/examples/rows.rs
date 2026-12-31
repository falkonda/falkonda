use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() {
    for f in std::env::args().skip(1) {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
        let Some(d) = board::read(&mut b) else { println!("{f} FAIL"); continue };
        println!("== {} v{} head {} settings {}", f.rsplit('/').next().unwrap(), d.version, d.head, d.settings);
        for c in &d.parts { println!("part {} | {} | {:?}", c.row, c.place, c.fields); for p in &c.pads { println!("  pad {} | {} | {:?}", p.row, p.end, p.corners); } for s in &c.shapes { println!("  shape {} {:?}", s.0, s.1); } for h in &c.holes { println!("  hole {h}"); } println!("  model {}", c.model); }
    }
}
