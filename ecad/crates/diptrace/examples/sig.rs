use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() { for f in std::env::args().skip(1) { let data = std::fs::read(&f).unwrap(); let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true }; let d = board::read(&mut b).unwrap();
  let r = |v: i64| ((v + 1_000_000_000) as u32).to_be_bytes().to_vec(); let k = [r(500000), r(9000), r(6000), r(30000)].concat(); let k2 = [r(9000), r(6000), r(30000)].concat();
  let at: Vec<usize> = data.windows(16).enumerate().filter(|w| w.1 == k).map(|w| w.0).collect(); let at2 = data.windows(12).filter(|w| *w == k2).count();
  let pads: usize = d.parts.iter().map(|p| p.pads.len()).sum();
  println!("{} v{} size {} parts {} pads {pads} sum {} sig {} ({at2}) first {:?} last {:?} stack {:?}", f.rsplit('/').next().unwrap(), d.version, data.len(), d.parts.len(), pads + d.parts.len(), at.len(), at.first(), at.last(), data.windows(12).position(|w| w == b"\0S\0t\0a\0c\0k\0u")); } }
