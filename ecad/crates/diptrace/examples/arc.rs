use ecad_diptrace::binary::{board, bytes::Bytes};
use std::collections::BTreeMap;
fn main() { let mut m: BTreeMap<String, (usize, String)> = BTreeMap::new();
 for f in std::env::args().skip(1) { let data = std::fs::read(&f).unwrap(); let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true }; let d = board::read(&mut b).unwrap(); let n = f.rsplit('/').next().unwrap().chars().take(12).collect::<String>();
  println!("{n} v{} outline {} {:?}", d.version, d.outline.len(), &d.outline[..d.outline.len().min(9)]);
  println!("   vias {:?}", d.vias); println!("   layers {:?}", d.layers);
  for n2 in &d.nets { for (t, p) in &n2.traces { for (i, q) in p.iter().enumerate() { let k = format!("pt via{} i{} b{} style{} lays {} {} last{} dir{}", q.flag(6), q.int(7), q.flag(8), q.int(9).min(1), q.int(11), q.int(12), q.flag(13), q.int(3)>3); let e = m.entry(k).or_default(); e.0 += 1; e.1 = format!("{n} {t} #{i} {:?}", &p[i.saturating_sub(1)..(i+2).min(p.len())]); }
    let k = format!("trace k{} {} {} {} {} b{}{}{} i{}", t.int(6), t.int(7), t.int(2) >= 0, t.int(5)>=0, "", t.flag(8), t.flag(9), t.flag(10), t.int(11)); let e = m.entry(k).or_default(); e.0 += 1; e.1 = format!("{n} {t}"); } } }
 for (k, v) in m { println!("{k}: {} e.g. {}", v.0, v.1.chars().take(260).collect::<String>()); } }
