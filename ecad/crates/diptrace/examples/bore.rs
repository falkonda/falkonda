use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() {
    for f in std::env::args().skip(1) {
        let data = std::fs::read(&f).unwrap();
        let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
        let d = board::read(&mut b).unwrap();
        println!("== {}", f.rsplit('/').next().unwrap());
        for p in &d.parts { let h: Vec<_> = p.holes.iter().filter(|h| h.int(4) > 0).collect(); if !h.is_empty() { println!("  {} ori {} kind {} at {} {} wh {} {} back {} {:?} pads {:?}", p.place.text(24), p.row.int(5), p.row.int(2), p.place.int(4), p.place.int(5), p.place.int(15), p.place.int(16), p.row.flag(18), h, p.pads.iter().skip(1).take(2).map(|q| (q.row.int(3), q.row.int(4))).collect::<Vec<_>>()); } }
    }
}
