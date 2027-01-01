//! `ecad cycle`: a board that is switched on slowly, quickly and with a long cable, loses its supply for a moment,
//! is unplugged, and plugged in again at once.

use crate::bench::{Options, seconds, table, volts};
use ecad_bench::{Bench, Cycles, Work};
use ecad_board::Board;
use ecad_roles::Roles;
use std::path::Path;
use std::process::ExitCode;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let board = crate::variants::board(Path::new(file), variant)?;
    let (roles, intent) = crate::bench::known(file, &board);
    let (mut programs, mut rest, mut is_without) = (Vec::new(), Vec::new(), false);
    let mut options = &options[..];
    loop {
        options = match options {
            ["--program", name, more @ ..] => {
                programs.push(*name);
                more
            }
            ["--no-program", more @ ..] => {
                is_without = true;
                more
            }
            [option @ ("--supply" | "--load" | "--table"), value, more @ ..] => {
                rest.extend([*option, *value]);
                more
            }
            ["--all", more @ ..] => {
                rest.push("--all");
                more
            }
            [] => break,
            [other, ..] => return Err(format!("unknown or incomplete option {other} for `ecad cycle`").into()),
        };
    }
    let options = Options::read(&rest)?;
    let bench = Bench::new(&board, &roles, &intent, &options.settings(&board, &roles)?);
    let mut cycles = bench.cycles(&|_, _| true)?;
    if !is_without {
        let (rest, most) = (bench.run(Work::Normal)?, bench.run(Work::Most)?);
        let story = bench.story(&rest, &most).ok();
        // A board that can't be run here still has all the rest.
        match bench.live(&rest, &most, story.as_ref()) {
            Ok(mut live) => {
                crate::live::load_programs(&mut live, &board, &roles, file, &programs)?;
                if let Err(why) = bench.programs_after(&mut live, &mut cycles) {
                    println!("! The program could not be run through the breaks: {why}");
                }
            }
            Err(why) if !programs.is_empty() => return Err(why.into()),
            Err(_) => {}
        }
    }
    show(&board, &roles, &cycles, options.all);
    if let Some(file) = options.table {
        ecad_save::write(file, cycles.csv()).map_err(|e| format!("{file}: {e}"))?;
        println!("\nAll curves are in {file}.");
    }
    Ok(ExitCode::SUCCESS)
}

fn show(board: &Board, roles: &Roles, cycles: &Cycles, is_all: bool) {
    println!("Taken for granted");
    cycles.assumes.iter().for_each(|a| println!("  {a}"));
    for (scene, why) in &cycles.failed {
        println!("! \"{}\" could not be worked out: {why}", scene.says());
    }
    println!("\nSupplies, in the order in which they come");
    let mut rows = vec![["net", "at rest", "up after", "highest, long cable", "least in 10 ms without supply", "below 0.5 V after"].map(str::to_owned).to_vec()];
    rows.extend(cycles.supplies.iter().map(|s| {
        vec![
            cycles.name(s.net).to_owned(),
            volts(s.rest),
            s.up.map_or("never".into(), |t| seconds(t.max(0.0))),
            volts(s.peak),
            volts(s.dip),
            s.empty.map_or("more than 20 s".into(), seconds),
        ]
    }));
    table(&rows);
    for (title, weight) in [("To repair", ecad_bench::Weight::Bad), ("To look at", ecad_bench::Weight::Look)] {
        let own: Vec<_> = cycles.finds.iter().filter(|f| f.weight == weight).collect();
        if own.is_empty() {
            continue;
        }
        println!("\n{title}: {}", own.len());
        for f in own {
            let scenes: Vec<&str> = f.scenes.iter().map(|s| s.says()).collect();
            let when = if scenes.is_empty() { String::new() } else { format!(" ({})", scenes.join(", ")) };
            println!("  {}{when}\n      {}", f.about.says(), f.text);
            if !f.cure.is_empty() {
                println!("      What helps: {}", f.cure);
            }
            if !f.source.is_empty() {
                println!("      Written in: {}", f.source);
            }
        }
    }
    if cycles.finds.is_empty() {
        println!("\nNothing to repair was found.");
    }
    if !cycles.fine.is_empty() {
        println!("\nLooked at, and fine");
        cycles.fine.iter().for_each(|f| println!("  {f}"));
    }
    if !cycles.unknown.is_empty() {
        let names = cycles.unknown.iter().map(|p| {
            format!("{} ({})", roles.parts[*p as usize].reference, board.footprints[*p as usize].value())
        });
        let names: Vec<String> = names.collect();
        let few = if is_all { names.len() } else { 6 };
        let more = if names.len() > few { format!(" and {} more", names.len() - few) } else { String::new() };
        println!("\nNot known here: what {}{more} ask of their supply, and whether their reset works after a short break.", names[..few.min(names.len())].join(", "));
    }
}
