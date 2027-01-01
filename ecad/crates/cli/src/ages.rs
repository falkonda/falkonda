//! `ecad ages`: what on a board wears out or gets empty, how long it lasts, and what goes first.

use crate::bench::{Options, table};
use ecad_bench::{Age, Bench, Habits, Often, Until, Work, often, rate};
use ecad_board::Board;
use std::path::Path;
use std::process::ExitCode;

/// So many are listed without `--all`.
const FEW: usize = 15;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let board = ecad_bench::filled(crate::variants::board(Path::new(file), variant)?).map_err(String::from)?;
    let (roles, intent) = crate::bench::known(file, &board);
    let mut habits = Habits::default();
    let (mut rest, mut programs, mut runs_for) = (Vec::new(), Vec::new(), None);
    let mut options = &options[..];
    loop {
        options = match options {
            ["--on", hours, more @ ..] => {
                let number = hours.trim_end_matches('h').parse::<f64>().ok().filter(|h| *h > 0.0 && *h <= 24.0);
                habits.hours = number.ok_or_else(|| format!("`{hours}` should be the hours a day that it is on, up to 24"))?;
                more
            }
            ["--often", text, more @ ..] => {
                let wrong = || format!("`{text}` should look like K1=20/day, or 3/hour, 1/week, 2/month");
                let (name, own) = text.split_once('=').ok_or_else(wrong)?;
                let is_it = |p: &ecad_roles::Part| p.reference.eq_ignore_ascii_case(name);
                let part = roles.parts.iter().position(is_it).ok_or_else(|| format!("there is no part {name}"))?;
                habits.often.push((part as u32, often(own).ok_or_else(wrong)?));
                more
            }
            ["--run", seconds, more @ ..] => {
                let number = ecad_roles::value::number(seconds.trim_end_matches('s')).filter(|s| *s > 0.0);
                runs_for = Some(number.ok_or_else(|| format!("`{seconds}` should be so many seconds"))?);
                more
            }
            ["--program", program, more @ ..] => {
                programs.push(*program);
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
            [other, ..] => return Err(format!("unknown or incomplete option {other} for `ecad ages`").into()),
        };
    }
    if runs_for.is_none() && !programs.is_empty() {
        return Err("--program needs --run too, with the seconds that it should run".into());
    }
    let options = Options::read(&rest)?;
    let mut settings = options.settings(&board, &roles)?;
    if let Some(case) = options.case {
        crate::case::into(&mut settings, file, case, &board, &roles)?;
    }
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let body = bench.warm_body().ok_or("this board has no outline yet")?;
    if let Some(seconds) = runs_for {
        let (rest, most) = (bench.run(Work::Normal)?, bench.run(Work::Most)?);
        let counted = crate::live::counted(&bench, &board, &roles, file, &programs, &rest, &most, seconds)?;
        // What a person tells counts more.
        habits.often.splice(0..0, counted.into_iter().map(|(part, an_hour)| (part, Often::AnHour(an_hour))));
    }
    let runs = bench.run_all(&body).map_err(String::from)?;
    let ages = bench.ages(&runs, &bench.lives(&runs));
    println!("{}", ages.sums_up(&habits).english());
    show(&board, &ages, &habits, options.all);
    if let Some(file) = options.table {
        ecad_save::write(file, ages.csv(&habits)).map_err(|e| format!("{file}: {e}"))?;
        println!("\nThe whole list is in {file}.");
    }
    Ok(ExitCode::SUCCESS)
}

fn show(board: &Board, ages: &ecad_bench::Ages, habits: &Habits, is_all: bool) {
    let part = |p: u32| board.footprints[p as usize].reference();
    let first = ages.first(habits);
    let shown = if is_all { first.len() } else { FEW };
    let (sure, open): (Vec<_>, Vec<_>) = first.iter().partition(|(_, u)| !matches!(u[0], Until::Times(_)));
    let row = |(age, [normal, most]): &(&Age, [Until; 2])| {
        let Ok(known) = &age.known else { return };
        let often = age.often(habits).zip(age.wears.use_says()).map(|(n, says)| format!("{} {}", says.english(), n.says().english()));
        let under = [often.unwrap_or_default(), known.under.english().to_owned()].into_iter().filter(|t| !t.is_empty());
        println!("  {}  {}", part(age.part), age.wears.says().english());
        let at_most = if most == normal { String::new() } else { format!(", with all chips at their most {}", most.says().english()) };
        println!("      Lasts     {}{at_most}", normal.says().english());
        if let Some((a_day, says)) = normal.a_day().zip(age.wears.use_says()) {
            println!("                Ten years, if {} {}", says.english(), rate(a_day).english());
        }
        println!("      Promised  {}", known.told.english());
        let under: Vec<String> = under.collect();
        if !under.is_empty() {
            println!("      Here      {}", under.join(", "));
        }
        println!("      Helps     {}", known.helps.english());
    };
    let on = if habits.hours >= 24.0 { "all day".to_owned() } else { format!("{} hours a day", habits.hours) };
    if !sure.is_empty() {
        println!("\nWhat goes first, if the board is on {on}");
        sure.iter().copied().take(shown).for_each(row);
    }
    if !open.is_empty() {
        println!("\nHow often these can be used. Tell how often they are, as --often {}=20/day, for a time", part(open[0].0.part));
        open.iter().copied().take(shown).for_each(row);
    }
    if sure.len() > shown || open.len() > shown {
        println!("  {} more with --all.", sure.len().saturating_sub(shown) + open.len().saturating_sub(shown));
    }
    let unknown = ages.unknown();
    if !unknown.is_empty() {
        println!("\nNot known, so without a number");
        let rows: Vec<Vec<String>> = unknown.iter().map(|(wears, why, parts)| {
            let mut names: Vec<&str> = parts.iter().map(|p| part(*p)).collect();
            let more = names.len().saturating_sub(shown);
            names.truncate(shown);
            let more = if more > 0 { format!(" and {more} more") } else { String::new() };
            vec![format!("{}{more}", names.join(", ")), wears.says().english().to_owned(), why.english().to_owned()]
        }).collect();
        table(&rows);
    }
    println!("\nThese are times that most parts reach, not a promise for each one. The rules and their sources: docs/notes/ageing.md.");
}