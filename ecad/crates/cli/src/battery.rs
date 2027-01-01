//! `ecad battery`: how long a battery lasts while a board runs its real program, and what empties it.

use crate::bench::{Options, table};
use crate::live::Names;
use ecad_bench::trust::{Kind, says};
use ecad_bench::{Bench, Drain, Drains, Rhythm, amps, three};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

/// So many are listed without `--all`.
const FEW: usize = 12;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let board = ecad_bench::filled(crate::variants::board(Path::new(file), variant)?)?;
    let (roles, intent) = crate::bench::known(file, &board);
    let (mut rest, mut programs) = (Vec::new(), Vec::new());
    let mut asks = Drains::default();
    let mut options = &options[..];
    loop {
        options = match options {
            ["--from", name, more @ ..] => {
                asks.from = Some((*name).to_owned());
                more
            }
            ["--battery", text, more @ ..] => {
                asks.battery = Some((*text).to_owned());
                more
            }
            ["--program", program, more @ ..] => {
                programs.push(*program);
                more
            }
            ["--run", seconds, more @ ..] => {
                let number = ecad_roles::value::number(seconds.trim_end_matches('s')).filter(|s| *s > 0.0);
                asks.looks.seconds = number.ok_or_else(|| format!("`{seconds}` should be so many seconds"))?;
                // Whoever wants more waits for it too.
                asks.looks.patience = asks.looks.patience.max(Duration::from_secs_f64(asks.looks.seconds.min(3600.0) * 3.0));
                more
            }
            ["--wifi", name, more @ ..] => {
                asks.wifi.name = Some((*name).to_owned());
                more
            }
            ["--password", text, more @ ..] => {
                asks.wifi.password = Some((*text).to_owned());
                more
            }
            ["--internet", more @ ..] => {
                asks.wifi.has_internet = true;
                more
            }
            [option @ ("--supply" | "--load" | "--around" | "--table"), value, more @ ..] => {
                rest.extend([*option, *value]);
                more
            }
            ["--all", more @ ..] => {
                rest.push("--all");
                more
            }
            [] => break,
            [other, ..] => return Err(format!("unknown or incomplete option {other} for `ecad battery`").into()),
        };
    }
    let options = Options::read(&rest)?;
    let settings = options.settings(&board, &roles)?;
    asks.programs = programs.iter().map(|p| match p.split_once('=') {
        Some((part, path)) => (Some(part.to_owned()), path.into()),
        None => (None, p.into()),
    }).collect();
    asks.folder = Some(Path::new(file).parent().unwrap_or(Path::new("")).to_owned());
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let names = Names { board: &board, roles: &roles };
    let told = bench.lasts(&asks, &mut |_| true)?;
    let drain = &told.drain;
    for (part, path) in &told.ran {
        println!("{} runs {}", names.part(*part), path.display());
    }
    show(&names, drain, options.all);
    if !told.others.is_empty() {
        println!("\nIt can run from others, too");
        table(&told.others.iter().map(|(name, what)| vec![format!("--from {name}"), what.clone()]).collect::<Vec<_>>());
    }
    if let Some(file) = options.table {
        ecad_save::write(file, drain.csv()).map_err(|e| format!("{file}: {e}"))?;
        println!("\nThe whole list is in {file}.");
    }
    Ok(ExitCode::SUCCESS)
}

fn show(names: &Names, d: &Drain, is_all: bool) {
    let at = names.board.nets[d.battery.net.0 as usize].as_str();
    let place = d.battery.part.map_or(String::new(), |p| format!("{} at ", names.part(p)));
    println!("\nRuns from {place}{at}: {}", d.battery.says());
    if d.battery.is_instead {
        println!("Nothing on the board looks like a battery, or another place was asked for. A battery takes the place of that supply, as --battery 3xAA.");
    }
    println!("{}", d.sums_up());
    if d.battery.ah.is_none() {
        println!("Tell what is in it for the time that it lasts, as --battery \"LiPo 1200 mAh\", or in its field Capacity.");
    }
    if let Some((left, below)) = d.left {
        println!("Below {} V the first supply gets too low, with about {} % still in the battery. That part isn't counted.", three(below), three(100.0 * left));
    }
    if let Some((charge, seconds)) = d.start.filter(|s| s.1 > 0.0) {
        let charge = match charge / 3.6 {
            few if few < 0.1 => format!("{} µAh", three(1e3 * few)),
            mah => format!("{} mAh", three(mah)),
        };
        println!("Until it slept for the first time it took {} s and {charge}.", three(seconds));
    }
    if d.stages.len() > 1 || !matches!(d.rhythm, Rhythm::Plain) {
        println!("\nThe whole board, by what its processor is at");
        table(&d.stages.iter().map(|s| vec![s.says().to_owned(), amps(s.amps), format!("{} % of the time", three(100.0 * s.share))]).collect::<Vec<_>>());
    }
    println!("\nWhat empties the battery");
    let mut rows = vec![["", "on average", "share", "awake", "asleep", ""].map(str::to_owned).to_vec()];
    let shown = if is_all { d.eaters.len() } else { FEW };
    rows.extend(d.eaters.iter().take(shown).map(|e| {
        let name = if e.parts.is_empty() { "other things".to_owned() } else { d.named(&e.parts) };
        let share = format!("{:.1} %", 100.0 * e.mean / d.mean);
        let own = |k: usize| if d.seconds[k] > 0.0 { amps(e.amps[k]) } else { "-".to_owned() };
        vec![name, amps(e.mean), share, own(0), own(1), e.says.clone()]
    }));
    table(&rows);
    if d.eaters.len() > shown {
        println!("  {} more with --all.", d.eaters.len() - shown);
    }
    if !d.helps.is_empty() {
        println!("\nWhat would help most, each for itself");
        for help in &d.helps {
            let lasts = match d.with(help).zip(d.lasts()) {
                Some((then, now)) => format!("{} instead of {}", Drain::time(then), Drain::time(now)),
                None => format!("{} instead of {}", amps(help.amps), amps(d.mean)),
            };
            println!("  {}: {lasts}", help.says);
        }
    }
    if !d.unknown.is_empty() {
        println!("\nNot known");
        table(&d.unknown.iter().map(|(p, why)| vec![names.part(*p), why.clone()]).collect::<Vec<_>>());
        if let Some((lasts, more)) = d.lasts().zip(d.lasts_with(10e-6)).map(|(a, b)| (Drain::time(a), Drain::time(b))).filter(|t| t.0 != t.1) {
            println!("  Each 10 uA more than counted here would make it {} instead of {}.", more, lasts);
        }
    }
    for (part, source) in &d.open {
        println!("\n{}: its figure was written down from memory ({source}). Look into its data sheet.", names.part(*part));
    }
    println!("\nHow far off such numbers were where others measured real boards");
    for kind in [Kind::Asleep, Kind::Awake] {
        println!("  {}", says(kind));
    }
    println!("  With the real program in it a board came within a quarter: docs/notes/battery-life.md.");
}
