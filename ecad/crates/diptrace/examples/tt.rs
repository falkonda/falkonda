use ecad_diptrace::binary::{board, bytes::Bytes};
use std::collections::BTreeMap;
fn main() {
    let mut v: BTreeMap<String, (usize, usize, usize, usize, String)> = BTreeMap::new();
    for f in std::env::args().skip(1) {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
        let d = board::read(&mut b).unwrap();
        for p in &d.parts {
            let n = p.pads.len(); if n < 4 { continue }
            let pads = &p.pads[1..n - 1];
            for q in pads {
                let r = &q.row;
                let (w, h) = (r.int(7), r.int(8));
                if (w - h).abs() < 100 { continue }
                // overlap with any other pad when both are turned or not
                let hit = |turn: bool| pads.iter().any(|o| { if std::ptr::eq(o, q) { return false }
                    let (a, b) = if turn { (h, w) } else { (w, h) };
                    let (c, e) = (o.row.int(7).min(o.row.int(8)), o.row.int(7).min(o.row.int(8)));
                    (r.int(3) - o.row.int(3)).abs() * 2 < a + c && (r.int(4) - o.row.int(4)).abs() * 2 < b + e });
                let k = format!("kind {} default {} turn {} form {} side {}", p.row.int(2), r.flag(0), p.place.int(12), r.int(13), if p.row.int(2) == 6 { (r.int(3).abs() > r.int(4).abs()).to_string() } else { "".into() });
                let e = v.entry(k).or_default();
                match (hit(false), hit(true)) { (false, true) => e.0 += 1, (true, false) => { e.1 += 1; }, (true, true) => e.2 += 1, _ => e.3 += 1 }
                if e.4.len() < 60 && !e.4.contains(p.place.text(24)) { e.4 += &format!("{}:{} ", f.rsplit('/').next().unwrap().chars().take(5).collect::<String>(), p.place.text(24)); }
            }
        }
    }
    println!("{:60} straight turned both unclear", "");
    for (k, e) in v { println!("{k:60} {:5} {:5} {:5} {:5} {}", e.0, e.1, e.2, e.3, e.4); }
}
