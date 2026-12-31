//! What drilling back does to the signals of a board, worked out before and after: `gain BOARD GBIT`.

use ecad_advice::Advisor;
use ecad_backdrill::{Wish, plan, put};
use ecad_board::{Board, NetId};
use ecad_channel::Eyes;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::collections::{BTreeMap, HashSet};

type Heights = BTreeMap<(Vec<NetId>, u32, u32), f64>;

fn heights(board: &Board, nets: &HashSet<NetId>, speed: f64) -> Heights {
    let rules = Rules::load(board, &Places::new(board));
    let advisor = Advisor::new(board, &rules);
    let eyes = Eyes::alone(&advisor, board, |_| Some(speed), nets);
    eyes.sights(|_| true).into_iter().map(|s| ((s.nets.clone(), s.from, s.to), 1e3 * s.height())).collect()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let (Some(path), Some(speed)) = (args.next(), args.next().and_then(|s| s.parse::<f64>().ok())) else {
        return eprintln!("gain BOARD GBIT");
    };
    let speed = speed * 1e9;
    let mut board = Board::open(std::path::Path::new(&path)).expect("a board");
    let plan = plan(&board, &Wish { speed: Some(speed), ..Wish::default() });
    let nets: HashSet<NetId> = plan.drilled().map(|s| s.net).collect();
    let old = heights(&board, &nets, speed);
    board.edit("drill", |e| put(e, &plan)).expect("drilled");
    let new = heights(&board, &nets, speed);
    let mut all = Vec::new();
    for (key, was) in &old {
        let Some(is) = new.get(key) else { continue };
        println!("{:40} {was:7.0} mV before {is:7.0} after", board.nets[key.0[0].0 as usize]);
        all.push(is - was);
    }
    all.sort_by(f64::total_cmp);
    let better = all.iter().filter(|d| **d > 0.5).count();
    let worse = all.iter().filter(|d| **d < -0.5).count();
    let middle = all.get(all.len() / 2).copied().unwrap_or_default();
    println!("{} ways: {better} better, {worse} worse, {middle:.0} mV in the middle", all.len());
}
