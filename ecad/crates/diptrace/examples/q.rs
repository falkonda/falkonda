use ecad_diptrace::binary::{board, bytes::Bytes, details};
use std::collections::BTreeMap;
fn main() {
    for f in std::env::args().skip(1) {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
        let d = board::read(&mut b).unwrap();
        let _e = details::read(&mut b, &d);
        println!("== {}", f.rsplit('/').next().unwrap());
        // last pads
        let mut last = BTreeMap::new();
        for p in &d.parts {
            for (n, q) in [("first", p.pads.first()), ("last", p.pads.last())] {
                let Some(q) = q else { continue };
                *last.entry(format!("{n} size {} net {} hole {} n {}", q.row.int(7) > 0, q.row.int(2) >= 0, q.row.int(9) > 0, p.pads.len() > 2)).or_insert(0) += 1;
            }
            if p.place.int(12) % 2 != 0 && p.pads.iter().any(|q| q.row.int(13) == 3 && q.corners.len() > 2) {
                println!("polygon with turned pattern {} {:?}", p.place.text(24), p.pads.iter().find(|q| q.row.int(13) == 3).map(|q| (&q.row, &q.corners)));
            }
        }
        println!("  {last:?}");
        // vias: flag, change of layer, end
        let mut v = BTreeMap::new();
        for n in &d.nets { for (r, t) in &n.traces { for (i, p) in t.iter().enumerate() {
            let change = i > 0 && i + 1 < t.len() && t[i].int(2) != t[i + 1].int(2);
            let end = if i == 0 { "start" } else if i + 1 == t.len() { "end" } else { "mid" };
            let kind = if i == 0 { r.int(6) } else if i + 1 == t.len() { r.int(7) } else { -1 };
            *v.entry(format!("{} change {} {} to {} f8 {} style {}", if p.flag(6) { "VIA" } else { "-" }, change, end, kind, p.flag(8), p.int(9))).or_insert(0) += 1;
        }}}
        for (k, n) in v { println!("   {n:5} {k}"); }
    }
}
