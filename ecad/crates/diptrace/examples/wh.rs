use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() { for f in std::env::args().skip(1) { let data = std::fs::read(&f).unwrap(); let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true }; let d = board::read(&mut b).unwrap();
  let mut out = Vec::new(); let mut from = d.end; let mut miss = 0;
  for c in &d.parts { let (w, h) = (c.place.int(15), c.place.int(16)); let mut k = Vec::new(); for v in [w, h] { k.extend(((v + 1_000_000_000) as u32).to_be_bytes()); }
    match data[from..].windows(8).position(|x| x == k) { Some(p) => { from += p; let mut b = Bytes { data: &data, at: from + 8, wide: true }; out.push((from, b.real().unwrap_or(-1), c.row.int(5))); from += 8; } None => miss += 1 } }
  println!("{} v{} end {} of {} miss {miss} found {:?} .. {:?}  angles {:?}", f.rsplit('/').next().unwrap(), d.version, d.end, data.len(), &out[..out.len().min(3)], out.last(), out.iter().filter(|o| o.1 % 15708 != 0 && o.1 != 15707 && o.1 != 47123).take(5).collect::<Vec<_>>()); } }
