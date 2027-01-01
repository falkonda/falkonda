//! Breaks each part of boards once and lets the real program of their frames judge: `faults MOST BOARD...`.
use ecad_board::Board;
use ecad_compute::{Choice, Compute};
use ecad_jig::{Ask, Frame, Seen, Tester, Wants};
use ecad_library::Places;
use ecad_space::{Finder, Shelf, Space};
use std::path::Path;

#[path = "../tests/pico/mod.rs"]
mod pico;

fn main() {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let most: usize = words[0].parse().unwrap();
    for file in &words[1..] {
        let path = Path::new(file);
        let mut board = Board::open(path).unwrap();
        let ask = Ask::default();
        let mut wish = ask.wish();
        wish.add = Some(5_000_000);
        let plan = ecad_probes::plan(&board, &wish);
        ecad_probes::add(&mut board, &plan).unwrap();
        wish.add = None;
        let plan = ecad_probes::plan(&board, &wish);
        let space = Space::new(&board, &mut Finder::new(Places::of_user(path.parent().unwrap())));
        let mut shelf = Shelf::new(None, Compute::new(Choice::default()), || {});
        shelf.fetch(&board, &space);
        shelf.finish();
        let frame = Frame::new(&board, &space, &shelf, &plan, &ask).unwrap();
        let start = std::time::Instant::now();
        let t = match Tester::new(&board, None, &Default::default(), &frame, &Wants::default(), &|_, _| true) {
            Ok(t) => t,
            Err(e) => { println!("{file}: {e}"); continue }
        };
        let (found, all) = t.found();
        println!("{}: {} channels, {} judged, {:?}, finds {found} of {all}, {:.1} s", t.name, t.channels.len(), t.channels.iter().filter(|c| c.is_judged).count(), t.divider, start.elapsed().as_secs_f32());
        t.cautions.iter().for_each(|c| println!("  ! {c}"));
        if most == 0 { continue }
        let mut table = pico::Table::new(&t);
        let before = |c: &ecad_jig::Channel, is_short: bool| if is_short { 0.0 } else { c.before.map_or(0.0, |v| 20.0 * v) };
        let (good, says) = table.press(&|c, power, trickle| if power { c.good } else if trickle { before(c, false) } else { 0.0 });
        println!("  good board: {good}\n{says}");
        let (mut same, mut tried, mut bad) = (0, 0, 0);
        let all: Vec<_> = t.trials.all.iter().filter(|t| !t.reads.is_empty()).collect();
        let step = (all.len() / most).max(1);
        for trial in all.iter().step_by(step) {
            let (good, says) = table.press(&|c, power, trickle| if power { t.reads(trial, c.net) } else if trickle { before(c, t.is_shorted(trial, c)) } else { 0.0 });
            let is_seen = t.sees(trial) != Seen::No;
            tried += 1;
            bad += usize::from(!good);
            same += usize::from(is_seen != good);
            if is_seen == good { println!("  differs: {} {}: {:?}\n{says}", t.trials.parts[trial.part as usize], trial.what, t.sees(trial)); }
        }
        println!("  real program: {tried} faults, {bad} told as bad, {same} as worked out; {:.1} s", start.elapsed().as_secs_f32());
        for m in t.missed().iter().take(8) { println!("  missed: {} {}: {}", t.trials.parts[m.part as usize], m.what, m.happens); }
    }
}
