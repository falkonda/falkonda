use ecad_advice::Advisor;
use ecad_board::{Board, NetId};
use ecad_memory::{Bus, Line, Options, check};
use ecad_rules::Rules;
use ecad_shape::Places;
use std::path::Path;
use std::process::ExitCode;

/// Lines that are shown if nobody asks for more.
const FEW: usize = 5;

/// `ecad memory BOARD [NET...] [options]`
pub fn run(path: &str, words: &[&str]) -> crate::Outcome {
    let (mut nets, mut options, mut all) = (Vec::new(), Options::default(), false);
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        match word {
            "--all" => all = true,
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
    let board = Board::open(Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
    let advisor = Advisor::new(&board, &Rules::load(&board, &Places::new(&board)));
    crate::widths::about_stack(&advisor.lines.stack);
    let models = crate::ibis::models(&advisor, &board, Path::new(path));
    let found = check(&advisor, &board, &options, Some(&models));
    if found.is_empty() {
        println!("No memory with a strobe is on this board, such as DDR3, DDR4 or LPDDR4");
        return Ok(ExitCode::SUCCESS);
    }
    for bus in &found {
        tell(&board, bus, &nets, all);
    }
    Ok(if found.iter().all(Bus::is_good) { ExitCode::SUCCESS } else { ExitCode::from(2) })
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
    for &n in bus.open.iter().filter(|_| nets.is_empty()) {
        println!("  {} is not connected all the way yet", name(board, n));
    }
}
