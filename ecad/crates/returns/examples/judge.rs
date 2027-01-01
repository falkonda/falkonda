//! What is said about the ways back on finished boards, beside what the field says by itself. On good boards
//! nothing should be warned of. `judge BOARD...`

use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_returns::Back;
use ecad_rules::Rules;
use ecad_shape::Places;
use std::time::Instant;

fn main() {
    for path in std::env::args().skip(1) {
        let start = Instant::now();
        let board = Board::open(std::path::Path::new(&path)).unwrap();
        let advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
        let fast = (0..board.nets.len() as u32).map(NetId).filter(|&n| advisor.intent.net(n).bus.is_fast());
        let (mut done, mut all): (Vec<NetId>, Vec<(NetId, Back)>) = (Vec::new(), Vec::new());
        let mut open = 0;
        let ready = start.elapsed();
        for net in fast {
            if done.contains(&net) {
                continue;
            }
            match Back::of(&advisor, &board, net) {
                Ok(back) => {
                    done.extend(back.ways.iter().flat_map(|w| &w.nets));
                    all.push((net, back));
                }
                Err(_) => open += 1,
            }
        }
        let name = path.rsplit('/').next().unwrap();
        let flaws = all.iter().filter(|a| a.1.is_flaw()).count();
        let places: usize = all.iter().map(|a| a.1.troubles.iter().filter(|t| !t.is_flaw()).count()).sum();
        let took = start.elapsed() - ready;
        println!("{name}: {} signals, {flaws} warned of, {places} harmless places, {open} without a way, {:.1} s", all.len(), took.as_secs_f64());
        for (net, back) in &all {
            // What the coil of the whole way would throw back beyond that over whole copper.
            let needs = advisor.intent.net(*net).bus.needs();
            let more = back.quick.coil - back.least_coil;
            let part = more * 1000.0 / (2.0 * 50.0 * needs.edge);
            let worst = back.troubles.first();
            let limit = worst.map_or(0.1, |t| t.bearable);
            let is_seen = back.ways.len() == 1 && part > limit;
            if back.is_flaw() || is_seen {
                println!(
                    "    {} ({}, {:.0} mm): {}{:.1} nH more than {:.1}, {:.0} % back; {:.1} mm aside, {:.0} % near",
                    board.nets[net.0 as usize],
                    needs.name,
                    back.ways[0].length(),
                    if back.is_flaw() { format!("{} ({:.0} %). ", back.words().head.english(), 100.0 * worst.unwrap().part) } else { "only by the field: ".to_owned() },
                    more,
                    back.least_coil,
                    100.0 * part,
                    back.quick.aside,
                    100.0 * back.quick.near,
                );
            }
        }
    }
}
