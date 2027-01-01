//! `ecad conducted`: what converters send back into the supply cable, and the filter against it.

use crate::shocks::{say, wrapped};
use ecad_bench::trust::{Kind, says};
use ecad_bench::conducted::{Entry, Filter, NO_LAB, Rule, Tried, hertz};
use ecad_bench::{Bench, Settings, Work};
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};
use ecad_schematic::Design;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// So far below the limit a filter has to bring it, if nobody says otherwise, in decibels.
const ROOM: f64 = 6.0;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let path = Path::new(file);
    let board = crate::variants::board(path, variant)?;
    let (mut rule, mut room, mut settings) = (Rule::Home, ROOM, Settings::default());
    let (mut at, mut table, mut draw, mut into, mut all) = (None, None, None, None, false);
    let mut options = &options[..];
    loop {
        options = match options {
            ["--limit", limit, rest @ ..] => {
                let known = "b for homes, a for offices and factories, or 25-1 to 25-5 for cars, 5 being the strictest";
                rule = Rule::read(limit).ok_or_else(|| format!("`{limit}`: write {known}"))?;
                rest
            }
            ["--room", decibels, rest @ ..] => {
                let own = decibels.trim_end_matches("dB").trim().parse().ok();
                room = own.filter(|v| (0.0..=30.0).contains(v)).ok_or_else(|| format!("`{decibels}`: write 0 to 30, such as 6"))?;
                rest
            }
            ["--supply", supply, rest @ ..] => {
                let (name, volts) = crate::bench::pair(supply)?;
                let is_it = |n: &String| !n.is_empty() && (n == name || n.rsplit('/').next() == Some(name));
                let net = board.nets.iter().position(is_it).ok_or_else(|| format!("there is no net {name}"))?;
                settings.volts.push((ecad_board::NetId(net as u32), volts));
                rest
            }
            ["--at", part, rest @ ..] => {
                at = Some(*part);
                rest
            }
            ["--table", file, rest @ ..] => {
                table = Some(*file);
                rest
            }
            ["--draw", rest @ ..] => {
                let number = rest.first().and_then(|n| n.parse::<usize>().ok()).filter(|n| *n > 0);
                draw = Some(number.unwrap_or(1));
                if number.is_some() { &rest[1..] } else { rest }
            }
            ["--into", file, rest @ ..] => {
                into = Some(PathBuf::from(file));
                rest
            }
            ["--all", rest @ ..] => {
                all = true;
                rest
            }
            [] => break,
            [other, ..] => return Err(format!("`{other}`: `ecad help` lists what `ecad conducted` takes").into()),
        };
    }
    let roles = Roles::of(&board);
    let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let found = bench.conducted(&bench.run(Work::Most)?);
    let name = |part: u32| roles.parts[part as usize].reference.as_str();
    let entries: Vec<&Entry> = found.entries.iter().filter(|e| at.is_none_or(|a| name(e.part) == a)).collect();
    if let (Some(at), true) = (at, entries.is_empty()) {
        return Err(format!("{at} brings in no supply that a switching converter runs from").into());
    }
    if entries.is_empty() {
        println!("No switching converter that hangs on a cable was found here, so nothing goes back into one.");
    } else {
        println!("Noise on the supply cable, 150 kHz to 30 MHz, against {}, {}", rule.name(), rule.used());
    }
    // The filter that is drawn, with its place.
    let mut chosen: Vec<(&Entry, Tried)> = Vec::new();
    for entry in &entries {
        println!();
        say(&bench.entry_says(entry, rule));
        if let Some(says) = bench.restless_says(entry) {
            say(&says);
        }
        if all {
            println!("\n  All tones as they are: dBµV, the limit for the mean, and what is over it");
            let rows = entry.heard(&rule.bench(), &Filter::default()).into_iter().filter_map(|l| {
                let limit = rule.at(l.hertz)?.mean;
                let over = l.level - limit;
                let over = if over > 0.0 { format!("+{over:.0}") } else { String::new() };
                Some(vec![hertz(l.hertz), name(l.part).to_owned(), format!("{:.0}", l.level), format!("{limit:.0}"), over])
            });
            crate::bench::table(&rows.collect::<Vec<_>>());
        }
        let Some((_, over)) = entry.loudest(rule, &Filter::default()) else { continue };
        if over <= -room && draw.is_none() {
            println!("  No filter is needed for this limit, with {} dB of room.", ecad_bench::three(room));
            continue;
        }
        let filters = entry.filters(rule, room);
        if filters.is_empty() {
            wrapped(&bench.none_says(entry, rule, room), "  ");
            continue;
        }
        println!("\n  Filters at the plug, the smallest first, with {} dB of room", ecad_bench::three(room));
        for (i, tried) in filters.iter().enumerate() {
            let mut says = bench.filter_says(entry, tried);
            says.head = format!("{}. {}", i + 1, says.head);
            say(&says);
            for b in tried.filter.bought(entry.volts) {
                println!("      {:<22} {}", b.value, if b.footprint.is_empty() { "footprint by its data sheet" } else { b.footprint });
            }
        }
        if let Some(number) = draw {
            let own = filters.into_iter().nth(number - 1).ok_or_else(|| format!("there is no filter {number} for {}", name(entry.part)))?;
            chosen.push((entry, own));
        }
    }
    let left_out = bench.conducted_left_out(&found);
    if !left_out.is_empty() {
        println!("\nNot in it");
        left_out.iter().for_each(|l| wrapped(l, "  "));
    }
    if let Some(file) = table {
        let entry = entries.first().ok_or("there is nothing for a table")?;
        let filter = match chosen.first() {
            Some((_, tried)) => Some(tried.filter),
            None => entry.filters(rule, room).first().map(|t| t.filter),
        };
        write_table(file, entry, rule, filter)?;
    }
    if draw.is_some() {
        let [(entry, tried)] = &chosen[..] else {
            return Err(match chosen.is_empty() {
                true => "there is no filter to draw",
                false => "say for which plug, such as --at J1",
            }
            .into());
        };
        let top = into.unwrap_or_else(|| path.with_extension("kicad_sch"));
        let mut design = Design::load(&top).map_err(|e| format!("{}: {e}. Name the schematic with --into", top.display()))?;
        let old = crate::around::texts(&design);
        let put = ecad_finish::add_emi_filter(&mut design, &board, &roles, entry, &tried.filter)?;
        if let Some(why) = put.left {
            return Err(format!("not drawn: {why}").into());
        }
        crate::around::save(&design, &old)?;
        println!("\nDrawn before what {} feeds: {}. Its supply pin is on the net {} now.", name(entry.part), put.parts.join(", "), put.name);
        println!("Next: bring the board up to date, and place these parts right at {}.", name(entry.part));
    }
    println!();
    wrapped(NO_LAB, "");
    wrapped(&says(Kind::Conducted), "");
    Ok(ExitCode::SUCCESS)
}

fn write_table(file: &str, entry: &Entry, rule: Rule, filter: Option<Filter>) -> Result<(), std::io::Error> {
    let setup = rule.bench();
    let before = entry.heard(&setup, &Filter::default());
    let after = filter.map(|f| entry.heard(&setup, &f));
    let mut text = "MHz,without a filter dBuV,in one wire and back dBuV,the same way in both dBuV,with the filter dBuV,limit for the mean dBuV\n".to_owned();
    for (i, l) in before.iter().enumerate() {
        let after = after.as_ref().map_or(String::new(), |a| format!("{:.1}", a[i].level));
        let limit = rule.at(l.hertz).map_or(String::new(), |l| format!("{:.1}", l.mean));
        let _ = writeln!(text, "{:.4},{:.1},{:.1},{:.1},{after},{limit}", l.hertz / 1e6, l.level, l.apart, l.alike);
    }
    ecad_save::write(file, text)?;
    println!("\nSaved {file}");
    Ok(())
}
