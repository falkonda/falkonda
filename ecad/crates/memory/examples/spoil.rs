//! Makes one line of a board longer on purpose: `spoil BOARD NET MM OUT`.

use ecad_board::{Board, NetId};
use ecad_tune::{Ask, Options, tune, wants};

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [path, net, by, out] = &words[..] else { panic!("spoil BOARD NET MM OUT") };
    let mut board = Board::open(path.as_ref()).unwrap();
    let net = NetId(board.nets.iter().position(|n| n.trim_start_matches('/') == net).expect("no such net") as u32);
    let by = (by.parse::<f64>().unwrap() * 1e6) as i64;
    let now = wants(&board, &Ask::Nets { nets: vec![net], to: None })[0].length;
    let goal = [now + by - 50_000, now + by, now + by + 50_000];
    let done = tune(&mut board, &Ask::Each(vec![(net, goal)]), &Options::default()).unwrap();
    println!("{:.2} mm before, {:.2} now", now as f64 / 1e6, done.all[0].length as f64 / 1e6);
    std::fs::write(out, board.doc.write(Default::default())).unwrap();
}
