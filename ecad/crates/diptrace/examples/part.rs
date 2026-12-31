use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let data = std::fs::read(&a[0]).unwrap();
    let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
    let d = board::read(&mut b).unwrap();
    println!("head {:?} sheet {:?} blocks {}", d.head, d.sheet, d.blocks.len());
    for p in d.parts.iter().filter(|p| a[1..].contains(&p.place.text(24).to_string())) {
        println!("{:?}\n  {:?}", p.row, p.place);
        for q in p.pads.iter().take(6) { println!("    {:?} {:?} {:?} {:?}", q.row, q.corners, q.spokes, q.end); }
    }
    for n in d.nets.iter().filter(|n| a[1..].contains(&n.row.text(9).to_string())) {
        println!("NET {:?}", n.row);
        for (r, t) in n.traces.iter().take(40) { println!("  T {r:?}"); for q in t.iter().take(12) { println!("      {q:?}"); } }
    }
}
