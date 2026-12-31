use ecad_diptrace::binary::{board, bytes::Bytes};
use std::collections::BTreeMap;
fn main() { let mut m: BTreeMap<String, (usize, String)> = BTreeMap::new(); let mut l = m.clone(); let mut p = m.clone(); let mut mk = m.clone();
 for f in std::env::args().skip(1) { let data = std::fs::read(&f).unwrap(); let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true }; let d = board::read(&mut b).unwrap(); let n = f.rsplit('/').next().unwrap().chars().take(12).collect::<String>();
  for s in &d.shapes { let e = m.entry(format!("free type {} pts {} layer {}", s.row.int(6), s.points.len().min(5), s.row.int(4))).or_default(); e.0 += 1; e.1 = format!("{n} {} {:?} {}", s.row, &s.points[..s.points.len().min(4)], s.text);
    let e = l.entry(format!("layer {} {}", s.row.int(4), s.row.int(5))).or_default(); e.0 += 1; e.1 = format!("{n} {} {}", s.row, s.text); }
  for c in &d.parts { for (r, q) in &c.shapes { let e = p.entry(format!("pattern type {} pts {} layer {}", r.int(0), q.len().min(5), r.int(8))).or_default(); e.0 += 1; e.1 = format!("{n} {} {} {:?}", c.place.text(23), r, &q[..q.len().min(3)]); }
    let e = mk.entry(format!("{n} {}: {} {} {} {} b{}", &d.settings.0[..6].iter().map(|v| format!("{v:?}")).collect::<String>().replace("Int", ""), c.row.int(10), c.row.int(11), c.row.int(12), c.row.int(13), c.row.flag(18))).or_default(); e.0 += 1; e.1 = format!("{} {} {} {} | {} {}", c.row.int(14), c.row.int(15), c.row.int(16), c.row.int(17), c.place.text(23), c.source); } }
 for x in [m, l, p, mk] { for (k, v) in x { println!("{k}: {} e.g. {}", v.0, v.1.chars().take(230).collect::<String>()); } println!(); } }
