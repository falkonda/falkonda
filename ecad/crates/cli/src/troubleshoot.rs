//! `ecad troubleshoot`: a real board doesn't work. Asks for one measurement after the other, always the one that tells the
//! most, and names the likeliest faults.

use ecad_bench::{Hunt, Outcome, Seen, Settings, Take, ohms, reading, three};
use ecad_board::{Board, NetId};
use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;
use std::process::ExitCode;

/// How many suspects are named.
const FEW: usize = 5;
/// So many measurements are taken to practise.
const MOST: usize = 8;

/// What is known so far.
#[derive(Default)]
struct Known {
    seen: Vec<Seen>,
    /// By the places of the hunt.
    read: Vec<(usize, f64)>,
    skips: Vec<usize>,
}

pub fn run(file: &str, options: &[&str]) -> crate::Outcome {
    let (variant, options) = crate::variants::taken(options)?;
    let board = crate::variants::board(Path::new(file), variant)?;
    let mut settings = Settings::default();
    let (mut told, mut practice, mut count) = (Vec::new(), None, None);
    let mut options = &options[..];
    loop {
        options = match options {
            ["--supply", supply, rest @ ..] => {
                let (name, volts) = crate::bench::pair(supply)?;
                let is_it = |n: &String| !n.is_empty() && (n == name || n.rsplit('/').next() == Some(name));
                let net = board.nets.iter().position(is_it).ok_or_else(|| format!("there is no net {name}"))?;
                settings.volts.push((NetId(net as u32), volts));
                rest
            }
            ["--practice", number, rest @ ..] if number.parse::<u64>().is_ok() => {
                practice = number.parse().ok();
                rest
            }
            ["--practice", rest @ ..] => {
                practice = Some(1);
                rest
            }
            ["--try", number, rest @ ..] => {
                count = Some(number.parse::<usize>().ok().filter(|n| (1..=1000).contains(n)).ok_or("--try needs a number up to 1000")?);
                rest
            }
            [word, rest @ ..] if !word.starts_with('-') || word.contains('=') => {
                told.push(*word);
                rest
            }
            [] => break,
            [other, ..] => return Err(format!("`{other}` is not known. What you measured goes like +3V3=0.1, GND:SDA=47k or U3.5=OL").into()),
        };
    }
    let design = ecad_bench::drawn_beside(&board, Path::new(file));
    let is_shown = std::io::stderr().is_terminal();
    let goes_on = |done: usize, all: usize| {
        if is_shown && done.is_multiple_of(50) {
            eprint!("\r{done} of {all} faults tried ");
        }
        true
    };
    let hunt = Hunt::of(board.clone(), design.as_ref(), &settings, &goes_on)?;
    if is_shown {
        eprint!("\r{:40}\r", "");
    }
    if let Some(count) = count {
        return tries(&board, design.as_ref(), &settings, &hunt, count);
    }
    if let Some(seed) = practice {
        return practise(&board, design.as_ref(), &settings, &hunt, seed);
    }
    let mut known = Known::default();
    for word in &told {
        tell(&board, &hunt, &mut known, word)?;
    }
    if told.is_empty() && std::io::stdin().is_terminal() {
        ask(&board, &hunt, &mut known)?;
        return Ok(ExitCode::SUCCESS);
    }
    if told.is_empty() {
        begin(&hunt);
    }
    let now = hunt.judge(&known.seen, &known.read, &known.skips);
    so_far(&board, &hunt, &known, &now);
    if now.next.is_some_and(|n| hunt.places[n].take.has_power()) && !known.read.iter().any(|r| hunt.places[r.0].take.has_power()) {
        println!();
        hunt.feeds.iter().for_each(|f| println!("{f}"));
    }
    question(&board, &hunt, &known, &now, true);
    Ok(ExitCode::SUCCESS)
}

/// A net as it is written here: short, if no other ends the same.
fn net(board: &Board, n: NetId) -> String {
    let full = &board.nets[n.0 as usize];
    let short = full.rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or(full);
    let count = board.nets.iter().filter(|o| o.rsplit('/').next() == Some(short)).count();
    if count > 1 { full.clone() } else { short.to_owned() }
}

/// What stands before the `=` for a place.
fn key(board: &Board, take: Take) -> String {
    let part = |p: u32| board.footprints[p as usize].reference().to_owned();
    match take {
        Take::Volts(n) => net(board, n),
        Take::Ohms(a, b) => format!("{}:{}", net(board, a), net(board, b)),
        Take::Diode(p) => part(p),
        Take::Clamp(n) => format!("diode:{}", net(board, n)),
        Take::Joint(r) => format!("{}.{}", part(r.part), board.footprints[r.part as usize].pads[r.pad as usize].number),
    }
}

/// Takes one word: what somebody sees, or what a meter shows.
fn tell(board: &Board, hunt: &Hunt, known: &mut Known, word: &str) -> Result<(), String> {
    let part = |name: &str| {
        let reference = |p: u32| board.footprints[p as usize].reference();
        if let Some(one) = hunt.can_fail.iter().copied().find(|p| reference(*p).eq_ignore_ascii_case(name)) {
            return Ok(one);
        }
        let some: Vec<&str> = hunt.can_fail.iter().take(12).map(|p| reference(*p)).collect();
        let is_there = board.footprints.iter().any(|f| f.reference().eq_ignore_ascii_case(name));
        let why = if is_there { "nobody sees without a meter whether it works" } else { "there is no such part" };
        Err(format!("{name}: {why}. Name what doesn't do its job, such as {}", some.join(", ")))
    };
    if word.eq_ignore_ascii_case("nothing") {
        known.seen.push(Seen::Nothing);
        return Ok(());
    }
    let (name, value) = word.rsplit_once('=').ok_or_else(|| format!("`{word}`: write PLACE=VALUE, such as +3V3=0.1, or fails=U3, or nothing"))?;
    match name.to_lowercase().as_str() {
        "fails" => known.seen.push(Seen::Fails(part(value)?)),
        "works" => known.seen.push(Seen::Works(part(value)?)),
        _ => {
            let turned = name.split_once(':').map(|(a, b)| format!("{b}:{a}"));
            let is_it = |p: &ecad_bench::Place| {
                let own = key(board, p.take);
                own == name || Some(&own) == turned.as_ref()
            };
            let place = hunt.places.iter().position(is_it).ok_or_else(|| format!("nothing is to be learned at {name}, or there is no such place"))?;
            let take = hunt.places[place].take;
            let value = if value.eq_ignore_ascii_case("skip") { None } else { Some(reading(value, take).ok_or_else(|| format!("`{value}` is not what a meter shows there. Write 3.3, 120m, 47k or OL"))?) };
            match value {
                Some(v) => known.read.push((place, v)),
                None => known.skips.push(place),
            }
        }
    }
    Ok(())
}

fn begin(hunt: &Hunt) {
    println!("Before you begin");
    hunt.cautions.iter().for_each(|c| println!("  ! {c}"));
    if hunt.is_cold {
        println!("  This board is made for the mains. You only measure while it is unplugged.");
    }
    if hunt.left_out > 0 {
        println!("  {} faults are only known roughly, as working them all out would take too long.", hunt.left_out);
    }
}

/// A reading with its unit.
fn shown(take: Take, value: f64) -> String {
    match take {
        Take::Volts(_) => format!("{} V", three(value)),
        Take::Diode(_) | Take::Clamp(_) if value > 2.9 => "OL".to_owned(),
        Take::Diode(_) | Take::Clamp(_) => format!("{} V", three(value.max(0.0))),
        _ => ohms(value),
    }
}

fn range(take: Take, (low, high): (f64, f64)) -> String {
    let (a, b) = (shown(take, low), shown(take, high));
    if a == b { a } else { format!("{a} to {b}") }
}

fn so_far(board: &Board, hunt: &Hunt, known: &Known, now: &Outcome) {
    if !known.read.is_empty() {
        println!("Measured");
        let rows: Vec<Vec<String>> = known.read.iter().enumerate().map(|(i, &(place, value))| {
            let p = &hunt.places[place];
            let good = hunt.range(place).map_or("anything, a program decides".to_owned(), |r| range(p.take, r));
            let doubt = if now.doubted.contains(&i) { "doesn't fit the rest: measure again" } else { "" };
            vec![p.title.clone(), shown(p.take, value), format!("on a good board {good}"), doubt.to_owned()]
        }).collect();
        crate::bench::table(&rows);
        println!();
    }
    if known.read.is_empty() && known.seen.is_empty() {
        return;
    }
    println!("{}", if now.is_found { "Found, as far as a meter can tell" } else { "Likeliest so far" });
    suspects(board, hunt, now, if now.is_found { 1 } else { FEW });
}

fn suspects(board: &Board, hunt: &Hunt, now: &Outcome, most: usize) {
    if let Some((part, share)) = hunt.around(now) {
        let name = board.footprints[part as usize].reference();
        println!("  {:.0} % of all that fits is at {name}. Look at each of its joints with a magnifier, and go over them with fresh solder.", 100.0 * share);
    }
    for (i, line) in now.lines.iter().filter(|l| l.share > 0.005).take(most).enumerate() {
        let Some(&first) = line.entries.first() else { continue };
        let entry = &hunt.entries[first];
        println!("  {}. {}. {:.0} %", i + 1, capital(&entry.says), 100.0 * line.share);
        for other in line.entries[1..].iter().take(2) {
            println!("     Or {}.", hunt.entries[*other].says);
        }
        if i == 0 {
            println!("     {}", entry.cure);
            let at: Vec<String> = entry.parts.iter().take(3).map(|p| {
                let f = &board.footprints[*p as usize];
                format!("{} at {:.1}, {:.1}{}", f.reference(), f64::from(f.transform.translate.x) * 1e-6, f64::from(f.transform.translate.y) * 1e-6, if f.side == ecad_board::Layer::B_CU { ", back" } else { "" })
            }).collect();
            if !at.is_empty() {
                println!("     {}.", at.join("; "));
            }
        }
    }
}

/// What to measure next. `is_word`: whether to say how to go on from the command line.
fn question(board: &Board, hunt: &Hunt, known: &Known, now: &Outcome, is_word: bool) {
    let Some(next) = now.next else {
        println!("\nNo other measurement would tell much more.");
        return;
    };
    let p = &hunt.places[next];
    println!("\nMeasure {}{}", lower(&p.title), if now.is_found { ", to be sure" } else { "" });
    if known.read.iter().any(|r| r.0 == next) {
        println!("  Once more, to be sure that the first reading was no slip.");
    }
    println!("  {}", how(p.take));
    println!("  {}", crate::first::places(board, &p.tips));
    if let Some(r) = hunt.range(next) {
        println!("  A good board shows {}.", range(p.take, r));
    }
    if is_word {
        println!("\nThen add what you read: {}=VALUE, or {0}=skip if you can't get at it.", key(board, p.take));
    }
}

/// How to set the meter.
fn how(take: Take) -> &'static str {
    match take {
        Take::Volts(_) => "Power on, meter on direct volts.",
        Take::Ohms(..) => "Power off, meter on ohms. Wait until the value stands still.",
        Take::Diode(_) | Take::Clamp(_) => "Power off, meter on the range for diodes. OL means that nothing conducts.",
        Take::Joint(_) => "Power off, meter on ohms. Press the tips on the legs themselves, not on the solder.",
    }
}

fn lower(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().into_iter().flat_map(char::to_lowercase).chain(letters).collect()
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect()
}

fn is_end(words: &str) -> bool {
    matches!(words.to_lowercase().as_str(), "end" | "quit" | "exit" | "q")
}

/// Asks one question after the other.
fn ask(board: &Board, hunt: &Hunt, known: &mut Known) -> Result<(), String> {
    let mut lines = std::io::stdin().lock().lines();
    let mut answer = |words: &str| -> Option<String> {
        print!("{words} ");
        let _ = std::io::stdout().flush();
        lines.next()?.ok().map(|l| l.trim().to_owned())
    };
    begin(hunt);
    loop {
        let Some(words) = answer("What doesn't work? A part such as U3 or D1, `nothing` if nothing works at all, or Enter:") else { return Ok(()) };
        if words.is_empty() {
            break;
        }
        if is_end(&words) {
            return Ok(());
        }
        let word = if words.eq_ignore_ascii_case("nothing") { words } else { format!("fails={words}") };
        match tell(board, hunt, known, &word) {
            Ok(()) => break,
            Err(e) => println!("{e}"),
        }
    }
    let mut has_power = None;
    loop {
        let now = hunt.judge(&known.seen, &known.read, &known.skips);
        println!();
        if let Some(&(place, value)) = known.read.last() {
            let p = &hunt.places[place];
            println!("{}: {}", p.title, shown(p.take, value));
        }
        if !known.read.is_empty() || !known.seen.is_empty() {
            println!("{}", if now.is_found { "Found, as far as a meter can tell" } else { "Likeliest so far" });
            suspects(board, hunt, &now, 3);
        }
        let Some(next) = now.next else {
            question(board, hunt, known, &now, false);
            return Ok(());
        };
        let wants = hunt.places[next].take.has_power();
        if has_power != Some(wants) {
            println!();
            match wants {
                true => hunt.feeds.iter().for_each(|f| println!("Power on. {f}")),
                false => println!("Power off, and pull its plug."),
            }
            has_power = Some(wants);
        }
        question(board, hunt, known, &now, false);
        loop {
            let Some(words) = answer("It shows (or skip, back, end):") else { return Ok(()) };
            match words.to_lowercase().as_str() {
                _ if is_end(&words) => return Ok(()),
                "skip" | "s" => known.skips.push(next),
                "back" | "b" => drop(known.read.pop()),
                _ => match reading(&words, hunt.places[next].take) {
                    Some(v) => known.read.push((next, v)),
                    None => {
                        println!("Write what the meter shows, such as 3.3, 120m, 47k or OL.");
                        continue;
                    }
                },
            }
            break;
        }
    }
}

/// Hides a fault, and shows how it is found.
fn practise(board: &Board, design: Option<&ecad_schematic::Design>, settings: &Settings, hunt: &Hunt, seed: u64) -> crate::Outcome {
    let hidden = hunt.hide(board, design, settings, 1, seed)?;
    let hidden = hidden.first().ok_or("no fault could be hidden")?;
    let mut known = Known { seen: hidden.seen.into_iter().collect(), ..Known::default() };
    match hidden.seen {
        Some(Seen::Nothing) => println!("A fault is hidden in this board. Nothing works at all.\n"),
        Some(Seen::Fails(p)) => println!("A fault is hidden in this board. {} doesn't do its job.\n", board.footprints[p as usize].reference()),
        _ => println!("A fault is hidden in this board.\n"),
    }
    let mut now = hunt.judge(&known.seen, &[], &[]);
    while let Some(next) = now.next.filter(|_| known.read.len() < MOST && !now.is_found) {
        let value = hidden.read(hunt, next, known.read.len(), None);
        known.read.push((next, value));
        now = hunt.judge(&known.seen, &known.read, &[]);
    }
    so_far(board, hunt, &known, &now);
    let entry = &hunt.entries[hidden.entry];
    println!("\nIt was: {}.{}", entry.says, if hidden.more.is_empty() { String::new() } else { format!(" {}.", capital(&hidden.more)) });
    Ok(ExitCode::SUCCESS)
}

/// Hides many faults and counts how many are found.
fn tries(board: &Board, design: Option<&ecad_schematic::Design>, settings: &Settings, hunt: &Hunt, count: usize) -> crate::Outcome {
    let hidden = hunt.hide(board, design, settings, count, 1)?;
    let mut first = 0;
    let mut three = 0;
    for h in &hidden {
        let seen: Vec<Seen> = h.seen.into_iter().collect();
        let Some(end) = hunt.seek(h, &seen, MOST, None).pop() else { continue };
        let place = end.lines.iter().position(|l| l.entries.contains(&h.entry));
        first += usize::from(place == Some(0));
        three += usize::from(place.is_some_and(|p| p < 3));
    }
    println!("{count} faults hidden in this board by chance, one after the other, each looked for with {MOST} measurements:");
    println!("  {first} came out first, {three} among the first three.");
    Ok(ExitCode::SUCCESS)
}
