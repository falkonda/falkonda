use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() { for f in std::env::args().skip(1) { let data = std::fs::read(&f).unwrap(); let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true }; let d = board::read(&mut b).unwrap();
  for s in &d.shapes { println!("{} {:?} {}", s.row, s.points, s.text); } } }
