//! `ecad cracks`: which solder joints crack first, from warm and cold, from shaking and in a fall, and what helps.

use crate::bench::{Options, table};
use ecad_bench::Bench;
use ecad_bench::cracks::rules::{Solder, WITH_LEAD, WITHOUT_LEAD};
use ecad_bench::cracks::{Cause, Joints, MOST_FALLS, MOST_YEARS, Row, Use, times, years};
use std::path::Path;
use std::process::ExitCode;

/// So many are listed without `--all`.
const FEW: usize = 8;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let board = ecad_bench::filled(crate::variants::board(Path::new(file), variant)?)?;
    let (roles, intent) = crate::bench::known(file, &board);
    let (mut rest, mut told, mut how, mut solder) = (Vec::new(), Vec::new(), None, WITHOUT_LEAD);
    let mut options = &options[..];
    loop {
        options = match options {
            ["--use", text, more @ ..] => {
                let found = Use::named(text).ok_or_else(|| {
                    let all: Vec<String> = Use::all().iter().map(|u| format!("  {:<9}{}", u.key, u.says)).collect();
                    format!("where is `{text}`? Known are:\n{}", all.join("\n"))
                });
                how = Some(found?);
                more
            }
            [option @ ("--warm" | "--shake" | "--fall"), value, more @ ..] => {
                told.push((*option, *value));
                more
            }
            ["--leaded", more @ ..] => {
                solder = WITH_LEAD;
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
            [] => break,
            [other, ..] => return Err(format!("unknown or incomplete option {other} for `ecad cracks`").into()),
        };
    }
    if !told.is_empty() {
        let own = how.get_or_insert_with(Use::nothing);
        for (option, value) in told {
            match option {
                "--warm" => own.warm(value),
                "--shake" => own.shaken(value),
                _ => own.falls(value),
            }?;
        }
    }
    let options = Options::read(&rest)?;
    if options.table.is_some() && how.is_none() {
        return Err("--table needs --use too, as one list is for one use".into());
    }
    let mut settings = options.settings(&board, &roles)?;
    if let Some(case) = options.case {
        crate::case::into(&mut settings, file, case, &board, &roles)?;
    }
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let body = bench.warm_body().ok_or("this board has no outline yet")?;
    let runs = bench.run_all(&body);
    let joints = bench.joints(&body, runs.as_ref().map_err(|e| e.to_string()))?;
    match &how {
        None => overview(&joints, solder),
        Some(how) => {
            let rows = joints.under(how, solder);
            show(&joints, &rows, how, solder, options.all);
            if let Some(file) = options.table {
                ecad_save::write(file, joints.csv(&rows)).map_err(|e| format!("{file}: {e}"))?;
                println!("\nThe whole list is in {file}.");
            }
        }
    }
    unknown(&joints, options.all);
    let beyond = joints.beyond();
    if !beyond.is_empty() {
        println!("\nLarger than any that was tested, so less sure: {}.", names(&joints, &beyond, options.all));
    }
    println!("\n{}", ecad_bench::cracks::HOW_SURE);
    Ok(ExitCode::SUCCESS)
}

/// How the board is held and swings.
fn held(joints: &Joints) {
    let first = joints.plate.modes.first().map_or(0.0, |m| m.hertz);
    println!("The board is {}. It weighs {:.0} g with its parts and swings at {first:.0} Hz.", joints.held.says(), joints.plate.grams);
    if let Some(why) = &joints.is_cold {
        println!("The warmth that its parts make by themselves is left out: {why}.");
    }
}

fn overview(joints: &Joints, solder: Solder) {
    println!("What cracks first, by where the board is used: on 1 of 100 boards after\n");
    let mut rows = vec![["", "", "", "in falls", ""].map(str::to_owned).to_vec()];
    for how in Use::all() {
        let all = joints.under(&how, solder);
        let name = |r: &Row| joints.name(joints.all[r.joint].part).to_owned();
        let first = all.iter().find_map(|r| Some((r, r.years?[0])));
        let falls = Joints::by_falls(&all).first().and_then(|r| Some((name(r), r.falls?[0])));
        rows.push(vec![
            how.says.to_owned(),
            first.map_or(String::new(), |(_, y)| years(y)),
            first.filter(|f| f.1 < MOST_YEARS).map_or(String::new(), |(r, _)| format!("{}, {}", name(r), r.cause.says())),
            falls.map_or(String::new(), |(n, f)| if f < MOST_FALLS { format!("{}, {n}", times(f)) } else { times(f) }),
            format!("--use {}", how.key),
        ]);
    }
    table(&rows);
    println!();
    held(joints);
}

fn show(joints: &Joints, rows: &[Row], how: &Use, solder: Solder, is_all: bool) {
    println!("{}\n", joints.sums_up(rows, how));
    held(joints);
    println!("Taken {}: {}.\n  From {}.", how.says, how.sums_up(), how.from);
    let shown = if is_all { usize::MAX } else { FEW };
    let cells = |r: &Row| {
        let j = &joints.all[r.joint];
        vec![joints.name(j.part).to_owned(), joints.value(j.part).chars().take(24).collect(), j.hung.says().to_owned()]
    };
    let helps = |r: &Row, cause: Cause| {
        let all = joints.helps(r, cause, how, solder);
        for h in all.iter().take(5) {
            let gain = h.gain.map_or(String::new(), |g| if g > 20.0 { ", more than 20 times as long".into() } else { format!(", {g:.1} times as long") });
            println!("    {}{}", h.what.says(), if cause == Cause::Bent { gain.replace("as long", "as safe") } else { gain });
        }
        if all.is_empty() {
            println!("    nothing that was tried");
        }
    };
    let rest = |all: usize| {
        if all > shown {
            println!("  {} more with --all.", all - shown);
        }
    };
    let broken = Joints::broken(rows);
    if !broken.is_empty() {
        println!("\nCeramic capacitors that may break when the board is bent, before anything wears out");
        let lines: Vec<Vec<String>> = broken.iter().take(shown).map(|r| {
            let b = r.bent.unwrap_or_default();
            let (bent, by) = if b[0] >= b[1] { (b[0], "when a bent board is screwed flat") } else { (b[1], "in a fall") };
            [cells(r), vec![format!("bent {bent:.1} times as much as 99 of 100 bear, {by}")]].concat()
        }).collect();
        table(&lines);
        rest(broken.len());
        println!("  What helps {}:", joints.name(joints.all[broken[0].joint].part));
        helps(&broken[0], Cause::Bent);
    }
    let timed: Vec<&Row> = rows.iter().filter(|r| r.years.is_some()).collect();
    if let Some(first) = timed.first() {
        println!("\nWhat cracks first in the years");
        let mut lines = vec![["", "", "", "1 of 100", "half", "mostly from"].map(str::to_owned).to_vec()];
        lines.extend(timed.iter().take(shown).map(|r| {
            let y = r.years.unwrap_or_default();
            [cells(r), vec![years(y[0]), years(y[1]), r.cause.says().to_owned()]].concat()
        }));
        table(&lines);
        rest(timed.len());
        if first.years.is_some_and(|y| y[0] < MOST_YEARS) {
            println!("  What helps {} against {}:", joints.name(joints.all[first.joint].part), first.cause.says());
            helps(first, first.cause);
        }
    }
    let falls = Joints::by_falls(rows);
    if let (Some(first), Some(metres)) = (falls.first(), how.fall) {
        println!("\nWhat cracks first when it falls from {metres} m, flat on a hard floor");
        let mut lines = vec![["", "", "", "1 of 100", "half"].map(str::to_owned).to_vec()];
        lines.extend(falls.iter().take(shown).map(|r| {
            let f = r.falls.unwrap_or_default();
            [cells(r), vec![times(f[0]), times(f[1])]].concat()
        }));
        table(&lines);
        rest(falls.len());
        if first.falls.is_some_and(|f| f[0] < MOST_FALLS) {
            println!("  What helps {} against falls:", joints.name(joints.all[first.joint].part));
            helps(first, Cause::Fall);
        }
    }
}

fn unknown(joints: &Joints, is_all: bool) {
    if joints.unknown.is_empty() {
        return;
    }
    println!("\nWithout a number");
    for (why, parts) in &joints.unknown {
        println!("  {}: {}.", names(joints, parts, is_all), why.says());
    }
}

fn names(joints: &Joints, parts: &[u32], is_all: bool) -> String {
    let shown = if is_all { parts.len() } else { FEW };
    let names: Vec<&str> = parts.iter().take(shown).map(|p| joints.name(*p)).collect();
    let more = if parts.len() > shown { format!(" and {} more", parts.len() - shown) } else { String::new() };
    names.join(", ") + &more
}
