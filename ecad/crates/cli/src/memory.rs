use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use crate::track::save;
use ecad_memory::{Bus, Line, Options, Repaired, check, give, repair};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::path::Path;
use std::process::ExitCode;

/// Lines that are shown if nobody asks for more.
const FEW: usize = 5;

/// `ecad memory BOARD [NET...] [options]`
pub fn run(path: &str, words: &[&str]) -> crate::Outcome {
    let (mut nets, mut options, mut all) = (Vec::new(), Options::default(), false);
    let (mut mends, mut out, mut case) = (false, None, None);
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        match word {
            "--all" => all = true,
            "--repair" => mends = true,
            "--case" => case = Some(*words.next().ok_or("expected a table after --case")?),
            "-o" => out = Some(*words.next().ok_or("expected something after -o")?),
            "--speed" => {
                let value = words.next().and_then(|v| v.parse::<f64>().ok()).filter(|v| (100.0..20_000.0).contains(v));
                options.speed = Some(value.ok_or("--speed needs the Mbit/s of each data line, such as 1600")?);
            }
            "--volts" => {
                let value = words.next().and_then(|v| v.parse::<f64>().ok()).filter(|v| (0.3..2.0).contains(v));
                options.volts = Some(value.ok_or("--volts needs the supply of the lines, such as 1.35")?);
            }
            w if w.starts_with("--") => return Err(format!("unknown option {w}").into()),
            net => nets.push(net),
        }
    }
    let mut board = Board::open(Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
    if let Some(t) = nets.iter().find(|t| !board.nets.iter().any(|n| n.contains(**t))) {
        return Err(format!("no net of this board has {t} in its name").into());
    }
    let mut advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
    crate::widths::about_stack(&advisor.lines.stack);
    if let Some(file) = case {
        let table = std::fs::read(file).map_err(|e| format!("{file}: {e}"))?;
        let given = give(&mut board, &advisor, &String::from_utf8_lossy(&table)).map_err(|e| format!("{file}: {e}"))?;
        println!("{} pads of {} have a length to the die now", given.pads, board.footprints[given.part as usize].reference());
        advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
        if !mends {
            let _ = save(&mut board, out.unwrap_or(path))?;
        }
    }
    let models = crate::ibis::models(&advisor, &board, Path::new(path));
    if mends {
        let is_named = |n: &NetId| nets.iter().any(|t| board.nets[n.0 as usize].contains(t));
        let named: Vec<NetId> = (0..board.nets.len() as u32).map(NetId).filter(is_named).collect();
        let done = repair(&mut board, &options, &named, Some(&models), case.is_some(), |_| {})?;
        tell_repaired(&board, &done);
        for bus in &done.after {
            tell(&board, bus, &nets, all);
        }
        if done.has_changed() || case.is_some() {
            println!();
            let _ = save(&mut board, out.unwrap_or(path))?;
        }
        return Ok(verdict(&done.after));
    }
    let found = check(&advisor, &board, &options, Some(&models));
    if found.is_empty() {
        println!("No memory with a strobe is on this board, such as DDR3, DDR4 or LPDDR4");
    }
    for bus in &found {
        tell(&board, bus, &nets, all);
    }
    Ok(verdict(&found))
}

fn verdict(all: &[Bus]) -> ExitCode {
    if all.iter().all(Bus::is_good) { ExitCode::SUCCESS } else { ExitCode::from(2) }
}

fn tell_repaired(board: &Board, done: &Repaired) {
    for &(net, by) in &done.changed {
        println!("{} is {:.2} mm {} now", name(board, net), by.abs(), if by > 0.0 { "longer" } else { "shorter" });
    }
    for (net, why) in &done.left {
        println!("{} stays red: {why}", name(board, *net));
    }
    if done.changed.is_empty() && done.left.is_empty() {
        println!("Nothing is to be repaired");
    }
}

fn name(board: &Board, net: NetId) -> &str {
    board.nets[net.0 as usize].trim_start_matches('/')
}

fn tell(board: &Board, bus: &Bus, nets: &[&str], all: bool) {
    let part = |p: u32| &board.footprints[p as usize];
    println!("\n{}", bus.head(|p| (part(p).reference().to_owned(), part(p).value().to_owned())));
    for line in bus.about() {
        println!("  {line}");
    }
    let is_named = |l: &&Line| nets.is_empty() || l.nets.iter().any(|&n| nets.iter().any(|t| name(board, n).contains(t)));
    let lines: Vec<&Line> = bus.lines.iter().filter(is_named).collect();
    let bad = lines.iter().filter(|l| !l.is_good()).count();
    println!("  {}", bus.verdict());
    let shown = if all || !nets.is_empty() { lines.len() } else { bad.max(FEW).min(lines.len()) };
    for l in &lines[..shown] {
        println!("  {:>6.0} ps  {:22} {}", l.spare(), name(board, l.nets[0]), l.head(|p| part(p).reference().to_owned()));
        println!("             {}", l.sum());
        if let Some((n, volts)) = l.loudest.filter(|_| !l.is_good()) {
            println!("             the loudest line beside it is {}, {:.0} mV", name(board, n), volts * 1e3);
        }
    }
    if shown < lines.len() {
        println!("  and {} more with more time to spare. --all shows them, or the name of a net", lines.len() - shown);
    }
    for &(n, count) in &bus.blind {
        println!("  {} is not connected all the way yet, so nothing can be told of the {count} lines read with it", name(board, n));
    }
    for &n in bus.open.iter().filter(|_| nets.is_empty()) {
        println!("  {} is not connected all the way yet", name(board, n));
    }
}
