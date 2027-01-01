//! Simulates a schematic with and without the copper of its board: `on_board SCHEMATIC [VIEW [SIGNAL...]]`, where a
//! view is `rest`, `time`, `frequencies` or `sweep`. `BOARD` names a board that is not beside the schematic.

use ecad_advice::Advisor;
use ecad_board::Board;
use ecad_rules::Rules;
use ecad_schematic::{Design, Nets};
use ecad_shape::Places;
use ecad_simulate::{Ask, Found, Laid, View};
use std::path::Path;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let design = Design::load(Path::new(&args[0])).unwrap();
    let nets = Nets::new(&design);
    let view = match args.get(1).map(String::as_str) {
        Some("time") => Some(View::Time),
        Some("frequencies") => Some(View::Frequencies),
        Some("sweep") => Some(View::Sweep),
        Some("rest") => Some(View::Rest),
        _ => None,
    };
    let signals = (args.len() > 2).then(|| args[2..].to_vec());
    let ask = Ask { view, signals, ..Ask::default() };
    let start = Instant::now();
    let mut found = Found::of(&design, &nets, &ask, &[], ecad_intent::volts, &|_| true).unwrap();
    println!("{} in {:.2?}; {} parts left out", found.command, start.elapsed(), found.left_out.len());
    found.left_out.iter().for_each(|l| println!("  {}: {}", l.0, l.1.english()));
    if let Some(why) = &found.trouble {
        println!("trouble: {}", why.english());
    }
    let start = Instant::now();
    let board = Board::open(&std::env::var_os("BOARD").map_or(Path::new(&args[0]).with_extension("kicad_pcb"), Into::into)).unwrap();
    let rules = Rules::load(&board, &Places::new(&board));
    let advisor = Advisor::new(&board, &rules);
    println!("advisor {:.2?}", start.elapsed());
    let start = Instant::now();
    let laid = Laid::of(&board, &advisor, found.feet());
    println!("copper of {} nets in {:.2?}", laid.count(), start.elapsed());
    let start = Instant::now();
    if view == Some(View::Rest) {
        found.signals = found.all.clone();
    }
    found.lay(&design, &laid, &[], &|_| true);
    println!("run in {:.2?}", start.elapsed());
    let axis = (found.runs.base.axis.len() > 1).then_some(found.runs.base.unit);
    match found.on_board.as_ref() {
        Some(Ok(b)) => {
            b.problems.iter().chain(&b.record.problems).for_each(|p| println!("  problem: {}", p.english()));
            println!("  {} points, {} on the board", found.runs.base.axis.len(), b.record.axis.len());
            if let Some(why) = &b.record.stopped {
                println!("  stopped: {}", why.english());
            }
            for a in b.apart.iter().filter(|a| a.signal.starts_with("V(")) {
                let top = found.curve(&a.signal).map_or(0.0, |c| c.top());
                println!("{:<20} {}  {}", a.signal, if a.is_nothing(top) { "same".to_owned() } else { a.says(axis, ecad_simulate::Unit::write).into() }, a.why(ecad_simulate::Unit::write).unwrap_or_default().english());
            }
        }
        Some(Err(why)) => println!("on the board: {}", why.english()),
        None => println!("nothing"),
    }
}
