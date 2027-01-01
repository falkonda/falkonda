//! `ecad exact`: how exactly a board measures a voltage, a current, a temperature or a weight, and what would make it
//! better.

use crate::bench::{Options, table};
use ecad_bench::{Asked, Bench, Exact, Moment as When, OffBy as Cause, Sensor, Work};
use std::path::Path;
use std::process::ExitCode;

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let board = ecad_bench::filled(crate::variants::board(Path::new(file), variant)?)?;
    let (roles, intent) = crate::bench::known(file, &board);
    let mut ask = Asked::default();
    let (mut rest, mut wanted, mut from, mut is_quiet) = (Vec::new(), Vec::new(), None, false);
    let part = |name: &str| {
        let found = roles.parts.iter().position(|p| p.reference.eq_ignore_ascii_case(name));
        found.map(|p| p as u32).ok_or_else(|| format!("there is no part {name}"))
    };
    let number = |text: &str| ecad_roles::value::number(text).ok_or_else(|| format!("`{text}` is no number"));
    let two = |text: &str| text.split_once("..").and_then(|(a, b)| Some((a.parse::<f64>().ok()?, b.parse::<f64>().ok()?)));
    let mut options = &options[..];
    loop {
        options = match options {
            ["--sensor", text, more @ ..] => {
                let wrong = || format!("`{text}` should look like J3=\"ntc 10k 3950 1%\", J3=pt1000, J3=\"bridge 2mV/V 5kg\", J3=volts, amps or ohms");
                let (name, own) = text.split_once('=').ok_or_else(wrong)?;
                ask.sensors.push((part(name)?, Sensor::read(own.trim_matches('"')).ok_or_else(wrong)?));
                more
            }
            ["--from", name, more @ ..] => {
                from = Some(part(name)?);
                more
            }
            ["--warm", text, more @ ..] => {
                ask.warm = two(text).filter(|w| w.0 <= w.1).ok_or_else(|| format!("`{text}` should be like -20..60, in °C"))?;
                more
            }
            ["--years", text, more @ ..] => {
                ask.years = number(text)?.max(0.0);
                more
            }
            ["--samples", text, more @ ..] => {
                ask.samples = text.parse::<u32>().ok().filter(|n| *n > 0).ok_or_else(|| format!("`{text}` should be how many samples the program takes the mean of"))?;
                more
            }
            ["--rate", text, more @ ..] => {
                ask.rate = Some(number(text)?).filter(|r| *r > 0.0);
                more
            }
            ["--band", text, more @ ..] => {
                let own = text.split_once("..").and_then(|(a, b)| Some((ecad_roles::value::number(a)?, ecad_roles::value::number(b)?)));
                ask.band = Some(own.filter(|b| b.0 > 0.0 && b.0 < b.1).ok_or_else(|| format!("`{text}` should be like 0.1..10k, in Hz"))?);
                more
            }
            ["--at", text, more @ ..] => {
                ask.at = Some(text.parse().or_else(|_| number(text)).ok().filter(|v: &f64| v.is_finite()).ok_or_else(|| format!("`{text}` is no number"))?);
                more
            }
            ["--gain", text, more @ ..] => {
                ask.range = Some(text.parse::<usize>().ok().filter(|n| *n > 0).ok_or_else(|| format!("`{text}` should be which range of the converter, from 1"))? - 1);
                more
            }
            ["--quiet", more @ ..] => {
                is_quiet = true;
                more
            }
            [option @ ("--supply" | "--load" | "--around" | "--wind" | "--table"), value, more @ ..] => {
                rest.extend([*option, *value]);
                more
            }
            [] => break,
            [other, ..] if other.starts_with("--") => return Err(format!("unknown or incomplete option {other} for `ecad exact`").into()),
            [name, more @ ..] => {
                wanted.push(*name);
                more
            }
        };
    }
    let options = Options::read(&rest)?;
    let settings = options.settings(&board, &roles)?;
    let bench = Bench::new(&board, &roles, &intent, &settings);
    let state = bench.run(Work::Normal)?;
    let noise = if is_quiet { None } else { Some(bench.noise(&bench.run(Work::Most)?)) };
    let mut all = Vec::new();
    for name in &wanted {
        all.extend(bench.named(&state, name)?);
    }
    if wanted.is_empty() {
        all = bench.measured(&state);
    }
    all.iter_mut().for_each(|e| e.from = from);
    let told: Vec<(String, Option<Exact>)> = all.iter().map(|e| {
        let own = bench.exact(&state, e, noise.as_ref(), &ask);
        let reads = bench.reads(e);
        (if own.is_some() { reads } else { format!("{reads} at {}", bench.read_net(e)) }, own)
    }).collect();
    let same: Vec<String> = all.iter().zip(&told).filter(|(e, t)| t.1.is_none() && bench.goes_by_itself(&state, e)).map(|(_, t)| t.0.clone()).collect();
    type Told = (String, Option<Exact>);
    let (known, open): (Vec<&Told>, Vec<&Told>) = told.iter().filter(|t| !same.contains(&t.0)).partition(|t| t.1.is_some());
    match &known[..] {
        [] if open.is_empty() && same.is_empty() => {
            println!("Nothing on this board seems to measure. Name a pin where you want to know it, as `ecad exact {file} U1.PA0`.");
        }
        [] => {}
        [(reads, Some(own))] => show(&bench, reads, own, &ask),
        all if !wanted.is_empty() => all.iter().enumerate().for_each(|(i, (reads, own))| {
            if i > 0 {
                println!();
            }
            own.iter().for_each(|own| show(&bench, reads, own, &ask));
        }),
        all => {
            println!("What this board measures, from {} to {} °C and over {} years\n", ask.warm.0, ask.warm.1, ask.years);
            let rows = all.iter().filter_map(|(reads, own)| {
                let own = own.as_ref()?;
                Some(vec![reads.clone(), bench.what(own), bench.sums_up(own, When::Always)])
            });
            table(&rows.collect::<Vec<_>>());
            println!("\nAll about one of them: `ecad exact {file} {}`.", all[0].0.split(" and ").next().unwrap_or("").replacen(' ', ".", 1));
        }
    }
    if !same.is_empty() {
        println!("\nAlways the same number: {}. What comes in there is a part of the supply that the converter goes by. A reference of its own would tell them apart.", same.join(", "));
    }
    if !open.is_empty() {
        let names: Vec<&str> = open.iter().map(|o| &*o.0).collect();
        println!("\nNot understood: {}. What comes in there doesn't reach the converter in a way that is known. --from J1 tells where it begins.", names.join(", "));
    }
    if let (Some(file), [(_, Some(own))]) = (options.table, &known[..]) {
        ecad_save::write(file, own.csv(&bench)).map_err(|e| format!("{file}: {e}"))?;
        println!("\nThe whole list is in {file}.");
    } else if options.table.is_some() {
        return Err("--table needs one measurement: name its pin, as U1.PA0".into());
    }
    Ok(ExitCode::SUCCESS)
}

fn show(bench: &Bench, reads: &str, own: &Exact, ask: &Asked) {
    let text = |v: f64| own.unit.text(v);
    let what = bench.what(own);
    let by = if own.converter.is_some() { "read by" } else { "looked at" };
    println!("{}{}, {by} {reads}", what[..1].to_uppercase(), &what[1..]);
    println!("  {}", bench.sums_up(own, When::Always));
    println!("  That is at {}, from {} to {} °C and over {} years, for 997 of 1,000 boards. No board is off by more than {}.",
        text(own.at), ask.warm.0, ask.warm.1, ask.years, text(own.worst(When::Always)));
    println!("  Fresh at 25 °C          ±{}", text(own.likely(When::New)));
    println!("  Set right at two points ±{}, at {} and {}", text(own.likely(When::Set)), text(own.marks[0]), text(own.marks[1]));
    println!("  Measures                from {} to {}", text(own.range.0), text(own.range.1));
    if let Some(step) = own.step {
        println!("  One step                {}", text(step));
    }
    if own.noise() > 0.0 {
        let of = if ask.samples > 1 { format!(", mean of {} samples", ask.samples) } else { String::new() };
        println!("  Noise                   {} rms, so it jumps by about {}{of}", text(own.noise()), text(6.6 * own.noise()));
    }
    if own.converter.is_some() && let Some(formula) = bench.formula(own) {
        println!("  In the program          {formula}");
    }
    println!("\n  What it is off by");
    let mut rows = vec![["", "", "fresh", "warmth", "age", "set right"].map(str::to_owned).to_vec()];
    let all = own.first(When::Always);
    let most = own.likely(When::Always);
    let (shown, small): (Vec<&Cause>, Vec<&Cause>) = all.iter().copied().partition(|c| c.size(When::Always) > 0.005 * most || c.set > 0.05 * own.likely(When::Set));
    let none = |v: f64| if v <= 1e-4 * most { "-".to_owned() } else { text(v) };
    for c in &shown {
        let usual = if c.is_usual { ", as usual" } else { "" };
        rows.push(vec![bench.blames(c), format!("{}{usual}", c.told), none(c.new), none(c.warm), none(c.aged), none(c.set)]);
    }
    table(&rows);
    if !small.is_empty() {
        println!("  {} more are too small to matter.", small.len());
    }
    let loud: Vec<_> = own.hiss.iter().filter(|h| h.rms > 0.1 * own.noise()).take(6).collect();
    if !loud.is_empty() {
        println!("\n  What makes the noise");
        let name = |p: Option<u32>| p.map_or(String::new(), |p| format!(" {}", bench.name_of(p)));
        table(&loud.iter().map(|h| vec![format!("{}{}", h.why.says(), name(h.part)), h.told.clone(), text(h.rms)]).collect::<Vec<_>>());
    }
    let better = own.better(When::Always);
    if !better.is_empty() {
        println!("\n  What a better part brings");
        table(&better.iter().map(|b| vec![format!("{} {}", b.part.map_or("The supply as".to_owned(), |p| format!("{} as", bench.name_of(p))), b.says), format!("±{}", text(b.likely))]).collect::<Vec<_>>());
    }
    if !own.lacks.is_empty() {
        println!("\n  Not known, so not counted. Write it into the field `Figures` of the part");
        table(&own.lacks.iter().map(|(p, l)| vec![bench.name_of(*p).to_owned(), l.says().to_owned(), if l.key().is_empty() { String::new() } else { format!("as {}", l.key()) }]).collect::<Vec<_>>());
    }
    if !own.unread.is_empty() {
        let names: Vec<&str> = own.unread.iter().map(|p| bench.name_of(*p)).collect();
        println!("\n  What these do to it isn't followed: {}.", names.join(", "));
    }
    if !own.remembered.is_empty() {
        let names: Vec<&str> = own.remembered.iter().map(|p| bench.name_of(*p)).collect();
        println!("\n  The figures of {} are not compared with the data sheet yet. Look them up before you rely on this.", names.join(", "));
    }
}
