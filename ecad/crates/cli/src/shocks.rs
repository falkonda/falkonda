//! `ecad shocks`: sparks from hands and cables at plugs and buttons, and the kick of coils that are switched off.

use ecad_bench::{Bench, Fails, NO_LAB, Reach, Says, Settings, USUAL, Work, amps, three};
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};
use std::fmt::Write;
use std::path::Path;
use std::process::ExitCode;

/// Twice what the standard asks for in air, in kilovolts.
const HIGHEST: f64 = 30.0;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let path = Path::new(file);
    let board = crate::variants::board(path, variant)?;
    let (mut kilovolts, mut settings) = (USUAL, Settings::default());
    let (mut at, mut table, mut netlist, mut all) = (None, None, false, false);
    let mut options = &options[..];
    loop {
        options = match options {
            ["--kv", kv, rest @ ..] => {
                let own = kv.trim_end_matches("kV").trim_end_matches("kv").parse().ok();
                kilovolts = own.filter(|v| (0.5..=HIGHEST).contains(v)).ok_or_else(|| format!("`{kv}`: write 0.5 to {HIGHEST}, such as 8"))?;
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
            ["--netlist", rest @ ..] => {
                netlist = true;
                rest
            }
            ["--all", rest @ ..] => {
                all = true;
                rest
            }
            [] => break,
            [other, ..] => return Err(format!("`{other}`: `ecad help` lists what `ecad shocks` takes").into()),
        };
    }
    let roles = Roles::of(&board);
    let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let rest = bench.run(Work::Normal)?;
    let name = |part: u32| roles.parts[part as usize].reference.as_str();
    let sparks = bench.sparks(&rest, kilovolts);
    let kicks = bench.kicks(&rest);
    if let Some(wanted) = at {
        // `J1`, or one of its pins as `J1.2`.
        let (part, pin) = wanted.rsplit_once('.').map_or((wanted, None), |(a, b)| (a, Some(b)));
        let is_it = |s: &&ecad_bench::Spark| name(s.pad.part) == part && pin.is_none_or(|p| roles.pad(s.pad).number == p);
        if let Some(spark) = sparks.all.iter().find(is_it) {
            let flash = bench.flash(&rest, spark, kilovolts).map_err(String::from)?;
            if netlist {
                print!("{}", bench.spark_as_spice(&rest, spark, kilovolts));
                return Ok(ExitCode::SUCCESS);
            }
            let rows = (0..flash.times.len()).map(|i| {
                let at = |v: &[f64]| v.get(i).copied().unwrap_or(0.0);
                [flash.times[i] * 1e9, at(&flash.gun), at(&flash.standard), at(&flash.entry), at(&flash.chip), at(&flash.amps)]
            });
            let head = "ns,gun A,standard A,plug V,chip V,chip A";
            if let Some(file) = table {
                write_table(file, head, rows)?;
            }
            let own = sparks.pins().into_iter().filter(|p| p.sparks.iter().any(|&i| sparks.all[i].pad == spark.pad));
            for mut pins in own {
                pins.sparks = sparks.all.iter().position(|s| s == spark).into_iter().collect();
                say(&bench.spark_says(&rest, &sparks, &pins));
            }
            println!("\nWho gets how much of it");
            let rows: Vec<Vec<String>> = spark.hits.iter().map(|h| vec![
                format!("{}.{}", name(h.pad.part), roles.pad(h.pad).number),
                format!("{} V", three(h.volts)),
                amps(h.amps),
                format!("{:.0} % of what it bears", 100.0 * h.share),
            ]).collect();
            crate::bench::table(&rows);
            println!();
    wrapped(NO_LAB, "");
            return Ok(ExitCode::SUCCESS);
        }
        let Some(kick) = kicks.all.iter().find(|k| name(k.part) == part || name(k.switch) == part) else {
            let why = sparks.left_out.iter().find(|l| name(l.0.part) == part).map(|l| l.1.clone());
            let why = why.or_else(|| kicks.left_out.iter().find(|l| name(l.0) == part).map(|l| l.1.clone()));
            return Err(why.map_or_else(|| format!("{wanted} is no plug, no button and no coil"), |why| format!("{wanted}: {}", why.english())).into());
        };
        if netlist {
            print!("{}", bench.kick_as_spice(&rest, kick).ok_or("the chip that switches it catches it by itself, so there is no circuit")?);
            return Ok(ExitCode::SUCCESS);
        }
        say(&bench.kick_says(kick));
        if let (Some(file), Some(jump)) = (table, bench.jump(&rest, kick).map_err(String::from)?) {
            write_table(file, "ms,switch V,coil A", (0..jump.times.len()).map(|i| [jump.times[i] * 1e3, jump.volts[i], jump.amps[i]]))?;
        }
        println!();
    wrapped(NO_LAB, "");
        return Ok(ExitCode::SUCCESS);
    }
    if table.is_some() || netlist {
        return Err("say which one, such as --at J1".into());
    }
    let pins = sparks.pins();
    let [outside, others] = sparks.failing();
    println!("Sparks of {} kV, as in the test of IEC 61000-4-2 at metal: {} got one of each sign", three(kilovolts), pins_of(sparks.all.len()));
    for reach in [Reach::Outside, Reach::Finger, Reach::Inside] {
        let own: Vec<_> = pins.iter().filter(|p| p.reach == reach && p.fails.is_some()).collect();
        if !own.is_empty() {
            println!("\n{}", capital(&bench.reach_says(reach).english()));
        }
        // Plugs inside are told in short: there may be many, and most never see a hand.
        for p in own {
            let says = bench.spark_says(&rest, &sparks, p);
            if reach == Reach::Inside && !all {
                println!("  {} ({})", says.head.english(), pins_of(p.sparks.len()));
            } else {
                say(&says);
            }
        }
    }
    let good = pins.iter().filter(|p| p.fails.is_none());
    match all {
        true => good.for_each(|p| say(&bench.spark_says(&rest, &sparks, p))),
        false if outside + others == 0 => println!("\nAll of them bear it."),
        false => match sparks.all.len() - outside - others {
            0 => println!("\nNone of them bears it."),
            1 => println!("\n1 pin bears it."),
            n => println!("\n{n} pins bear it."),
        },
    }
    let far = sparks.all.iter().filter(|s| s.fails == Some(Fails::TooFar)).count();
    if far > 0 {
        println!("{far} have a protection that would be enough right beside the plug.");
    }
    if !kicks.all.is_empty() || !kicks.bare.is_empty() || !kicks.left_out.is_empty() {
        println!("\nCoils that are switched off");
    }
    for k in &kicks.all {
        say(&bench.kick_says(k));
    }
    kicks.bare.iter().for_each(|b| say(&bench.bare_says(b)));
    for (part, why) in &kicks.left_out {
        println!("  {} was not looked at: {}", name(*part), why.english());
    }
    // The same reason only once for each part.
    let mut told: Vec<(u32, &str, usize)> = Vec::new();
    for (pad, why) in &sparks.left_out {
        match told.iter_mut().find(|t| t.0 == pad.part && t.1 == why.english()) {
            Some(own) => own.2 += 1,
            None => told.push((pad.part, why.english(), 1)),
        }
    }
    if !told.is_empty() {
        println!("\nNot looked at");
        told.iter().for_each(|(part, why, count)| println!("  {} of {}: {why}", pins_of(*count), name(*part)));
    }
    println!();
    wrapped(NO_LAB, "");
    println!("More about one: ecad shocks {file} --at {}", pins.first().map_or("J1", |p| name(p.part)));
    Ok(ExitCode::SUCCESS)
}

fn pins_of(count: usize) -> String {
    if count == 1 { "1 pin".to_owned() } else { format!("{count} pins") }
}

pub(crate) fn say(says: &Says) {
    println!("  {}", says.head.english());
    wrapped(&says.what.english(), "    ");
    if !says.cure.is_empty() {
        wrapped(&format!("-> {}", says.cure.english()), "    ");
    }
}

pub(crate) fn wrapped(text: &str, before: &str) {
    let mut line = String::new();
    for word in text.split(' ') {
        if !line.is_empty() && line.chars().count() + word.chars().count() > 100 {
            println!("{before}{line}");
            line.clear();
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    println!("{before}{line}");
}

fn write_table<const N: usize>(file: &str, head: &str, rows: impl Iterator<Item = [f64; N]>) -> Result<(), std::io::Error> {
    let mut text = format!("{head}\n");
    for row in rows {
        let row: Vec<String> = row.iter().map(|v| format!("{v:.6}")).collect();
        let _ = writeln!(text, "{}", row.join(","));
    }
    ecad_save::write(file, text)?;
    println!("Saved {file}\n");
    Ok(())
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}