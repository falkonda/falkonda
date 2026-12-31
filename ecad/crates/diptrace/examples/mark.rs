use ecad_diptrace::binary::{board, bytes::Bytes};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let data = std::fs::read(&a[0]).unwrap();
    let mut b = Bytes { data: &data, at: 1 + data[0] as usize, wide: true };
    let d = board::read(&mut b).unwrap();
    for p in d.parts.iter().filter(|p| p.row.int(2) < 14) {
        println!("{:14} ori {} own {} back {} wh {} {} mark {} {} {} {} off {} {} {} {} at {} {} pat {} kind {} extra {} {}", p.place.text(24), p.row.int(5), p.place.int(12), p.row.flag(18), p.place.int(15), p.place.int(16), p.row.int(10), p.row.int(11), p.row.int(12), p.row.int(13), p.row.int(14), p.row.int(15), p.row.int(16), p.row.int(17), p.place.int(4), p.place.int(5), p.place.text(14), p.row.int(2), p.row.int(22), p.row.int(23));
    }
}
