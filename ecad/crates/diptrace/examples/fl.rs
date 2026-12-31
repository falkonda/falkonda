use ecad_diptrace::binary::{board, bytes::Bytes};
use std::collections::BTreeMap;
fn main() {
    for f in std::env::args().skip(1) {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
        let d = board::read(&mut b).unwrap();
        println!("== {}", f.rsplit('/').next().unwrap());
        let mut v: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for p in &d.parts { let n = p.pads.len(); for q in p.pads.iter().take(n.max(1) - 1).skip(1) {
            let e = v.entry(format!("smd {} hole {} end {:?}", q.row.flag(12), q.row.int(9) > 0, q.end)).or_default(); e.0 += 1;
            if e.1.len() < 90 && !e.1.contains(p.place.text(24)) { e.1 += &format!("{} ", p.place.text(24)); }
        } }
        for (k, e) in v { println!("  {:4} {k} {}", e.0, e.1); }
    }
}
