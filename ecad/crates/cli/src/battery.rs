//! `ecad battery`: how long a battery lasts while a board runs its real program, and what empties it.

use crate::bench::{Options, table};
use crate::live::{Names, load};
use ecad_bench::{Battery, Bench, Drain, Looks, Rhythm, Wifi, Work, amps, three};
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

/// So many are listed without `--all`.
const FEW: usize = 12;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let board = ecad_bench::filled(crate::variants::board(Path::new(file), variant)?)?;
    let (roles, intent) = crate::bench::known(file, &board);
    let (mut rest, mut programs, mut from, mut told) = (Vec::new(), Vec::new(), None, None);
    let mut looks = Looks::default();
    let mut wifi = Wifi::default();
    let mut options = &options[..];
    loop {
        options = match options {
            ["--from", name, more @ ..] => {
                from = Some(*name);
                more
            }
            ["--battery", text, more @ ..] => {
                told = Some(*text);
                more
            }
            ["--program", program, more @ ..] => {
                programs.push(*program);
                more
            }
            ["--run", seconds, more @ ..] => {
                let number = ecad_roles::value::number(seconds.trim_end_matches('s')).filter(|s| *s > 0.0);
                looks.seconds = number.ok_or_else(|| format!("`{seconds}` should be so many seconds"))?;
                // Whoever wants more waits for it too.
                looks.patience = looks.patience.max(Duration::from_secs_f64(looks.seconds.min(3600.0) * 3.0));
                more
            }
            ["--wifi", name, more @ ..] => {
                wifi.name = Some((*name).to_owned());
                more
            }
            ["--password", text, more @ ..] => {
                wifi.password = Some((*text).to_owned());
                more
            }
            ["--internet", more @ ..] => {
                wifi.has_internet = true;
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
    let mut bench = Bench::new(&board, &roles, &intent, &settings);
    let names = Names { board: &board, roles: &roles };
    let mut battery = pick(&bench, &names, from)?;
    if let Some(text) = told {
        battery.told(text)?;
    }
    bench.runs_from(&battery);
    let (normal, most) = (bench.run(Work::Normal)?, bench.run(Work::Most)?);
    let story = bench.story(&normal, &most).ok();
    let mut live = bench.live(&normal, &most, story.as_ref())?;
    live.set_wifi(wifi);
    load(&mut live, &names, file, &programs)?;
    let seen = live.watch_drain(looks, &mut |_| true)?;
    let drain = bench.drain(&seen, &battery, &most)?;
    show(&names, &drain, options.all);
    if let Some(file) = options.table {
        std::fs::write(file, drain.csv()).map_err(|e| format!("{file}: {e}"))?;
        println!("\nThe whole list is in {file}.");
    }
    Ok(ExitCode::SUCCESS)
}

fn pick(bench: &Bench, names: &Names, from: Option<&str>) -> Result<Battery, String> {
    let all = bench.batteries();
    let part = |b: &Battery| b.part.map(|p| names.roles.parts[p as usize].reference.as_str());
    match from {
        Some(name) => {
            let found = all.iter().find(|b| part(b).is_some_and(|r| r.eq_ignore_ascii_case(name)));
            match (found, names.net(name)) {
                (Some(b), _) => Ok(b.clone()),
                (None, Ok(net)) => Ok(all.into_iter().find(|b| b.net == net).unwrap_or_else(|| bench.battery_at(net))),
                (None, Err(_)) => Err(format!("{name} is no battery, no plug for one and no net of this board")),
            }
        }
        None => all.first().cloned().ok_or_else(|| {
            "nothing on this board looks like a battery or a plug for one. Tell where it goes, as --from VIN --battery 3xAA".to_owned()
        }),
    }
}

fn show(names: &Names, d: &Drain, is_all: bool) {
    let at = names.board.nets[d.battery.net.0 as usize].as_str();
    let place = d.battery.part.map_or(String::new(), |p| format!("{} at ", names.part(p)));
    println!("\nRuns from {place}{at}: {}", d.battery.says());
    println!("{}", d.sums_up());
    if d.battery.ah.is_none() {
        println!("Tell what is in it for the time that it lasts, as --battery \"LiPo 1200 mAh\", or in its field Capacity.");
    }
    if let Some((left, below)) = d.left {
        println!("Below {} V the first supply gets too low, with about {} % still in the battery. That part isn't counted.", three(below), three(100.0 * left));
    }
    if let Some((charge, seconds)) = d.start.filter(|s| s.1 > 0.0) {
        println!("Until it slept for the first time it took {} s and {} mAh.", three(seconds), three(charge / 3.6));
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
        if let Some((lasts, more)) = d.lasts().zip(d.lasts_with(10e-6)) {
            println!("  Each 10 uA more than counted here would make it {} instead of {}.", Drain::time(more), Drain::time(lasts));
        }
    }
    for (part, source) in &d.open {
        println!("\n{}: its figure was written down from memory ({source}). Look into its data sheet.", names.part(*part));
    }
    println!("\nHow this is worked out and how far off it was for measured boards: docs/notes/battery-life.md.");
}
