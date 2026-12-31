use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() {
    for f in std::env::args().skip(1) {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
        let Some(d) = board::read(&mut b) else { continue };
        println!("== {}", f.rsplit('/').next().unwrap());
        for s in d.shapes.iter().filter(|s| s.row.int(6) == 6) {
            let w: Vec<_> = s.points.iter().map(|p| (p.int(0), p.int(1))).collect();
            let (dx, dy) = if w.len() > 1 { (w[1].0 - w[0].0, w[1].1 - w[0].1) } else { (0, 0) };
            println!("  {:?} {:?} box {dx} {dy} n {}", s.row, s.text, w.len());
        }
    }
}
