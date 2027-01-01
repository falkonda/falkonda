//! `ecad misuse`: what people do wrong at the plugs of a board, how it ends, and which small circuit saves it.

use crate::bench::Options;
use crate::shocks::wrapped;
use ecad_bench::{Bench, Ending, Misuses, Offer, Tries, three};
use ecad_board::Board;
use ecad_schematic::Design;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let path = Path::new(file);
    let board = ecad_bench::filled(crate::variants::board(path, variant)?)?;
    let (roles, intent) = crate::bench::known(file, &board);
    let mut ask = Tries::default();
    let (mut draw, mut into) = (None, None);
    let mut rest = Vec::new();
    let mut options = &options[..];
    let above = |text: &str, unit: char, what: &str| {
        let number = ecad_roles::value::number(text.trim_end_matches([unit, unit.to_ascii_lowercase()])).filter(|a| *a > 0.0);
        number.ok_or_else(|| format!("`{text}` should be a number of {what}"))
    };
    loop {
        options = match options {
            ["--volts", volts, more @ ..] => {
                let volts = above(volts, 'V', "volts")?;
                if volts > 60.0 {
                    return Err("more than 60 V is dangerous to touch, and only for somebody who is trained. This tries no more than 60 V".into());
                }
                ask.volts = Some(volts);
                more
            }
            ["--limit", most, more @ ..] => {
                ask.gives = Some(above(most, 'A', "amperes")?);
                more
            }
            ["--draw", more @ ..] => {
                let number = more.first().and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0);
                draw = Some(number);
                if number.is_some() { &more[1..] } else { more }
            }
            ["--into", file, more @ ..] => {
                into = Some(PathBuf::from(file));
                more
            }
            [option @ ("--supply" | "--around" | "--table"), value, more @ ..] => {
                rest.extend([*option, *value]);
                more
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
            [other, ..] => return Err(format!("unknown or incomplete option {other} for `ecad misuse`").into()),
        };
    }
    let options = Options::read(&rest)?;
    let settings = options.settings(&board, &roles)?;
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let body = bench.warm_body().ok_or("this board has no size")?;
    let is_watched = std::io::stderr().is_terminal();
    let goes_on = |now: usize, all: usize| {
        if is_watched && now.is_multiple_of(5) {
            eprint!("\r{now} of {all} tries");
        }
        true
    };
    let found = bench.misuses(&body, &ask, &goes_on);
    if is_watched {
        eprint!("\r{:30}\r", "");
    }
    let found = found?;
    for part in &ask.parts {
        if !found.plugs.iter().any(|p| p.part == *part) && !found.skipped.iter().any(|s| s.0 == *part) {
            return Err(format!("{} is no connector that somebody plugs something into", roles.parts[*part as usize].reference).into());
        }
    }
    show(&board, &found, options.all);
    if let Some(file) = options.table {
        ecad_save::write(file, found.csv(&board)).map_err(|e| format!("{file}: {e}"))?;
        println!("\nThe whole list is in {file}.");
    }
    if let Some(number) = draw {
        let own: Vec<&Offer> = match number {
            Some(n) => vec![found.offers.get(n - 1).ok_or_else(|| format!("there is no circuit {n} in this list"))?],
            None => found.offers.iter().filter(|o| o.is_best).collect(),
        };
        if own.is_empty() {
            return Err("there is no circuit to draw".into());
        }
        let top = into.unwrap_or_else(|| path.with_extension("kicad_sch"));
        let mut design = Design::load(&top).map_err(|e| format!("{}: {e}. Name the schematic with --into", top.display()))?;
        let old = crate::around::texts(&design);
        println!();
        let mut is_drawn = false;
        for offer in own {
            let plug = &found.plugs[offer.plug];
            let name = &roles.parts[plug.part as usize].reference;
            let put = ecad_finish::add_protection(&mut design, plug, name, &offer.fix)?;
            match put.left {
                Some(why) => println!("Not drawn at {name}: {why}."),
                None => {
                    is_drawn = true;
                    println!("Drawn at {name}: {}.", put.parts.join(", "));
                }
            }
        }
        if !is_drawn {
            return Ok(ExitCode::FAILURE);
        }
        crate::around::save(&design, &old)?;
        println!("Next: bring the board up to date, and place these parts right at their plugs.");
    }
    Ok(ExitCode::SUCCESS)
}

fn show(board: &Board, found: &Misuses, is_all: bool) {
    let part = |p: u32| board.footprints[p as usize].reference();
    found.cautions.iter().for_each(|c| wrapped(c, "! "));
    println!("\nTaken for granted");
    found.assumes.iter().for_each(|a| wrapped(a, "  "));
    for (i, plug) in found.plugs.iter().enumerate() {
        let all: Vec<_> = found.at(i).map(|m| m.1).collect();
        if all.is_empty() {
            continue;
        }
        println!("\n{} {}, {}", part(plug.part), board.footprints[plug.part as usize].value(), plug.sort.says());
        if let Some(volts) = found.bears[i] {
            println!("  Bears up to {} V at its supply, of the voltages that were tried", three(volts));
        }
        let (bad, well): (Vec<_>, Vec<_>) = all.into_iter().partition(|m| is_all || !matches!(m.fate, Ending::Lives));
        for m in bad {
            let says = m.fate.says();
            println!("  {}{}: {}", says[..1].to_uppercase(), &says[1..], m.what);
            wrapped(&m.happens, "      ");
        }
        if !well.is_empty() {
            let names: Vec<&str> = well.iter().map(|m| m.what.as_str()).collect();
            wrapped(&format!("Survives: {}", names.join("; ")), "  ");
        }
        for (k, o) in found.offers.iter().enumerate().filter(|(_, o)| o.plug == i) {
            let what: Vec<&str> = o.saves.iter().map(|m| found.all[*m].what.as_str()).collect();
            println!("  {}. {}, about {} ct{}", k + 1, o.fix.says(), three(o.fix.cents()), if o.is_best { ", the best here" } else { "" });
            wrapped(&format!("saves it from: {}", what.join("; ")), "      ");
        }
    }
    if !found.skipped.is_empty() {
        println!("\nNot tried");
        found.skipped.iter().for_each(|(p, why)| wrapped(&format!("{} {why}", part(*p)), "  "));
    }
    let counts: Vec<String> = Ending::ALL.iter().filter(|e| found.count(**e) > 0).map(|e| format!("{} {}", found.count(*e), e.says())).collect();
    println!("\n{} mistakes at {} plugs: {}.", found.all.len(), found.plugs.len(), counts.join(", "));
    if !found.offers.is_empty() {
        println!("--draw puts the best circuits into the schematic, --draw 2 the second of this list.");
    }
}
