//! `ecad broken`: each part of a board broken once, and what happens then.

use crate::bench::Options;
use ecad_bench::{Ask, Bench, Found, Level, Trials, degrees};
use ecad_board::{Board, NetId};
use std::io::IsTerminal;
use std::path::Path;
use std::process::ExitCode;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let board = ecad_bench::filled(crate::variants::board(Path::new(file), variant)?).map_err(String::from)?;
    let (roles, intent) = crate::bench::known(file, &board);
    let mut ask = Ask::default();
    let mut rest = Vec::new();
    let mut options = &options[..];
    loop {
        options = match options {
            ["--test", nets, more @ ..] => {
                for name in nets.split(',').filter(|n| !n.is_empty()) {
                    let is_it = |n: &String| !n.is_empty() && (n == name || n.rsplit('/').next() == Some(name));
                    let net = board.nets.iter().position(is_it).ok_or_else(|| format!("there is no net {name}"))?;
                    ask.test.push(NetId(net as u32));
                }
                more
            }
            ["--limit", most, more @ ..] => {
                let number = ecad_roles::value::number(most.trim_end_matches(['A', 'a'])).filter(|a| *a > 0.0);
                ask.gives = Some(number.ok_or_else(|| format!("`{most}` should be a number of amperes"))?);
                more
            }
            [option @ ("--supply" | "--load" | "--around" | "--wind" | "--table"), value, more @ ..] => {
                rest.extend([*option, *value]);
                more
            }
            ["--case", more @ ..] => {
                rest.push("--case");
                match more {
                    [file, more @ ..] if file.to_ascii_lowercase().ends_with(".step") || file.to_ascii_lowercase().ends_with(".stp") => {
                        rest.push(file);
                        more
                    }
                    _ => more,
                }
            }
            ["--all", more @ ..] => {
                rest.push("--all");
                more
            }
            [name, more @ ..] if !name.starts_with('-') => {
                let is_it = |p: &ecad_roles::Part| p.reference.eq_ignore_ascii_case(name);
                let part = roles.parts.iter().position(is_it).ok_or_else(|| format!("there is no part {name}"))?;
                ask.parts.push(part as u32);
                more
            }
            [] => break,
            [other, ..] => return Err(format!("unknown or incomplete option {other} for `ecad broken`").into()),
        };
    }
    let options = Options::read(&rest)?;
    let mut settings = options.settings(&board, &roles)?;
    if let Some(case) = options.case {
        crate::case::into(&mut settings, file, case, &board, &roles)?;
    }
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let body = bench.warm_body().ok_or("this board has no size")?;
    let runs = bench.run_all(&body).map_err(String::from)?;
    // Large boards take minutes, so somebody who waits sees how far it is.
    let is_watched = std::io::stderr().is_terminal();
    let goes_on = |now: usize, all: usize| {
        if is_watched && now.is_multiple_of(20) {
            eprint!("\r{now} of {all} faults");
        }
        true
    };
    let trials = bench.trials(&runs, &body, &bench.first(&runs).map_err(String::from)?, &ask, &goes_on);
    if is_watched {
        eprint!("\r{:30}\r", "");
    }
    let trials = trials.map_err(String::from)?;
    show(&board, &trials, options.all || !ask.parts.is_empty());
    if let Some(file) = options.table {
        ecad_save::write(file, trials.csv(&board)).map_err(|e| format!("{file}: {e}"))?;
        println!("\nThe whole list is in {file}, with an empty column for the name of who has checked each line.");
    }
    Ok(ExitCode::SUCCESS)
}

fn show(board: &Board, trials: &Trials, is_all: bool) {
    /// So many parts of a row are named.
    const FEW: usize = 8;
    let part = |p: u32| board.footprints[p as usize].reference();
    trials.cautions.iter().for_each(|c| println!("! {}", c.english()));
    println!("\nTaken for granted");
    trials.assumes.iter().for_each(|a| println!("  {}", a.english()));
    for level in Level::ALL {
        let rows: Vec<_> = trials.rows.iter().filter(|r| trials.all[r.trials[0]].level == level).collect();
        if rows.is_empty() {
            continue;
        }
        println!("\n{}: {}", level.says().large().english(), trials.count(level));
        if level == Level::Hidden && !is_all {
            println!("  --all lists them. A fault that nobody sees waits for a second one.");
            continue;
        }
        for row in rows {
            let t = &trials.all[row.trials[0]];
            let mut names: Vec<&str> = row.trials.iter().map(|i| part(trials.all[*i].part)).collect();
            let count = names.len();
            names.truncate(FEW);
            let more = if count > FEW { format!(" and {} more", count - FEW) } else { String::new() };
            println!("  {}{more}, {}", names.join(", "), t.what.english());
            let whose = if row.is_same { String::new() } else { format!("With {}: ", names[0]) };
            println!("      {whose}{}", t.happens.english());
            let warmest = row.trials.iter().filter_map(|i| trials.all[*i].hottest).max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((p, celsius, heat)) = warmest {
                let from = if heat > 0.0 { format!(", from {}", ecad_bench::watts(heat)) } else { String::new() };
                println!("      Warmest: {} at {}{from}", part(p), degrees(celsius).english());
            }
            println!("      Found by the test? {}", trials.finds(t).english());
            if let Some((p, pin)) = t.noticed.as_ref().filter(|_| !matches!(t.found, Found::Volts { .. })) {
                println!("      {} could notice it at pin {pin}", part(*p));
            }
        }
    }
    if !trials.skipped.is_empty() {
        println!("\nNot tried");
        let mut whys: Vec<&str> = trials.skipped.iter().map(|s| s.1.english()).collect();
        whys.sort_unstable();
        whys.dedup();
        for why in whys {
            let names: Vec<&str> = trials.skipped.iter().filter(|s| s.1 == why).map(|s| part(s.0)).collect();
            println!("  {}: {why}", names.join(", "));
        }
    }
    println!("\n{}.", trials.tests().english());
    let ((bad, bads), (found, all)) = (trials.found(true), trials.found(false));
    println!("It finds {found} of {all} faults that change something, and {bad} of {bads} that can burn, burst or kill other parts.");
    if !trials.more.is_empty() {
        println!("It would find more if it measured, one after the other:");
        trials.more.iter().for_each(|(net, count)| println!("  {}: {count} more", trials.name(*net)));
    }

}