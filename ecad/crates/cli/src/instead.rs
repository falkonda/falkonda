//! Parts that can stand in for another one.

use crate::{Outcome, around, files};
use ecad_bench::Settings;
use ecad_board::Board;
use ecad_compute::{Choice, Compute, Watch};
use ecad_instead::{Shelf, StandIn, Unknown, Way};
use ecad_library::Libraries;
use ecad_shops::{Memory, memory, table};
use ecad_trade::{Offer, Taken, Trade, Weight, said, sold};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

/// How many are listed.
const SHOWN: usize = 12;

/// `ecad parts instead PART`, or with a schematic or board and a reference.
pub fn instead(words: &[&str]) -> Outcome {
    let (mut named, mut package, mut take, mut all, mut why) = (Vec::new(), None, None, false, false);
    let mut lists = Vec::new();
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        let mut next = || words.next().copied().ok_or(format!("{word} needs a value"));
        match word {
            "--package" => package = Some(next()?),
            "--take" => take = Some(next()?),
            "--prices" => lists.push(next()?),
            "--all" => all = true,
            "--refused" => why = true,
            w if w.starts_with("--") => return Err(format!("unknown option {w}").into()),
            w => named.push(w),
        }
    }
    let is_file = |f: &str| Path::new(f).extension().is_some_and(|e| e == "kicad_sch" || e == "kicad_pcb");
    let (file, part) = match *named {
        [file, part] if is_file(file) => (Some(file), part),
        [part] if !is_file(part) => (None, part),
        _ => return Err("say: ecad parts instead 2N7002, or: ecad parts instead SCHEMATIC U3".into()),
    };
    let mut memory = Memory::open(ecad_shops::folder());
    for list in &lists {
        let bytes = std::fs::read(list).map_err(|e| format!("{list}: {e}"))?;
        let name = Path::new(list).file_name().unwrap_or_default().to_string_lossy();
        memory.take(table::read(&name, &bytes, memory::now())?.offers);
    }
    if !lists.is_empty() {
        memory.save()?;
    }
    let count = if all { usize::MAX } else { SHOWN };
    let Some(file) = file else {
        if take.is_some() {
            return Err("--take changes a schematic: name it, too".into());
        }
        return on_paper(part, package, count, &memory);
    };
    if package.is_some() {
        return Err("a part of a design has its footprint there: leave --package out".into());
    }
    on_board(Path::new(file), part, take, count, why, &memory)
}

/// Without a design, only figures can be compared.
fn on_paper(part: &str, package: Option<&str>, count: usize, memory: &Memory) -> Outcome {
    let shelf = Shelf::new(Libraries::for_project(Path::new(".")));
    let mut original = shelf.original(part).map_err(|e| format!("{part}: {e}"))?;
    if let Some(package) = package {
        original = original.in_package(package);
    }
    let found = shelf.find(&original).map_err(|e| match e {
        Unknown::NoPackage => format!("{part} comes in several packages: name its footprint with --package"),
        e => format!("{part}: {e}"),
    })?;
    if found.is_empty() {
        println!("no library has another part that does the same");
        return Ok(ExitCode::FAILURE);
    }
    let mut last = None;
    for s in found.iter().take(count) {
        head(s, &mut last, memory);
        for note in &s.notes {
            println!("    {}: {}", if note.is_less { "worse" } else { "other" }, note.text);
        }
    }
    if found.len() > count {
        println!("and {} more: --all", found.len() - count);
    }
    println!("\nCompare in the data sheets: {}.", original.to_compare());
    println!("With a schematic and a reference, each one is judged on that board.");
    Ok(ExitCode::SUCCESS)
}

fn head(s: &StandIn, last: &mut Option<Way>, memory: &Memory) {
    if *last != Some(s.way) {
        println!("{}", match s.way {
            Way::Same => "The same pins and the same land:",
            Way::Pins => "The same land, with other pins:",
            Way::Package => "Another package, its tracks are laid anew:",
        });
        *last = Some(s.way);
    }
    println!("  {}\t{}", s.name, s.description);
    if s.way == Way::Package {
        println!("    in {}", s.footprint);
    }
    if let Some(named) = s.named_by {
        println!("    {} names it as a replacement: {}", named.maker, named.source);
    }
    if let Some(offer) = sold(memory, &s.name) {
        println!("    {}", said(offer));
    }
}

fn show(offer: &Offer, last: &mut Option<Way>, memory: &Memory) {
    head(&offer.part, last, memory);
    for v in &offer.verdicts {
        println!("    {}{}", if v.weight == Weight::Look { "look: " } else { "" }, v.text);
    }
    if offer.is_fine() && offer.verdicts.is_empty() {
        println!("    nothing differs that matters here");
    }
}

fn on_board(file: &Path, part: &str, take: Option<&str>, count: usize, why: bool, memory: &Memory) -> Outcome {
    let (top, pcb) = (file.with_extension("kicad_sch"), file.with_extension("kicad_pcb"));
    let design = crate::variants::design(&top.to_string_lossy(), None)?;
    let board = if pcb.exists() { Some(Board::open(&pcb)?) } else { None };
    let mut libraries = Libraries::for_project(file.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")));
    if let Some(board) = &board {
        ecad_update::lend(&mut libraries, board);
    }
    let old = around::texts(&design);
    let references: Vec<String> = part.split(',').map(|r| r.trim().to_owned()).collect();
    let shelf = Arc::new(Shelf::new(libraries));
    let trade = Trade::new(shelf, design, board.as_ref(), &references, Settings::default()).map_err(|e| format!("{part}: {e}"))?;
    if let Some(why) = trade.is_blind() {
        println!("The board could not be powered up, so only figures are compared: {why}\n");
    }
    let Some(wanted) = take else {
        let found = trade.offers(count).map_err(|e| format!("{part}: {e}"))?;
        let mut last = None;
        found.good.iter().for_each(|o| show(o, &mut last, memory));
        if found.good.is_empty() {
            println!("no library has another part that does the same on this board");
        }
        if found.more > 0 {
            println!("and {} more that were not tried: --all", found.more);
        }
        if !found.refused.is_empty() {
            println!("\n{} fit on paper, but not on this board{}", found.refused.len(), if why { ":" } else { ": --refused tells why" });
            if why {
                found.refused.iter().for_each(|(s, no)| println!("  {}: {no}", s.name));
            }
        }
        if !found.good.is_empty() {
            println!("\nCompare in the data sheets: {}.", trade.original().to_compare());
        }
        return Ok(if found.good.is_empty() { ExitCode::FAILURE } else { ExitCode::SUCCESS });
    };
    let offer = trade.named(wanted).map_err(|why| format!("{wanted} can't stand in for {part}: {why}"))?;
    let compute = Compute::new(Choice::default());
    let done = trade.take(&offer, &compute, &Watch::default())?;
    show(&offer, &mut None, memory);
    around::save(&done.design, &old)?;
    let saved: Option<PathBuf> = done.board.as_ref().map(|b| files::save(b, &pcb).map(|()| pcb)).transpose()?;
    println!("\n{part} is {} now.", offer.part.name);
    for c in &offer.changes {
        println!("{} is {} instead of {}.", c.reference, c.to, c.from);
    }
    told(&done, saved.is_some(), trade.is_blind().is_none());
    Ok(ExitCode::SUCCESS)
}

/// What the checks say after it was taken.
fn told(done: &Taken, has_board: bool, is_powered: bool) {
    let laid = &done.laid;
    if laid.gone + laid.new > 0 {
        println!("{} pieces of track went, {} came.", laid.gone, laid.new);
    }
    if !laid.moved.is_empty() {
        println!("{} moved to make room.", laid.moved.join(", "));
    }
    match laid.open {
        0 => {}
        1 => println!("1 connection found no way: lay it by hand, or route the board."),
        n => println!("{n} connections found no way: lay them by hand, or route the board."),
    }
    for m in done.mistakes.iter().chain(&laid.mistakes) {
        println!("new mistake: {m}");
    }
    for h in &done.harms {
        println!("the simulation says: {h}");
    }
    if done.mistakes.is_empty() && laid.mistakes.is_empty() && laid.open == 0 {
        println!("The checks find nothing new in the schematic{}.", if has_board { " and on the board" } else { "" });
    }
    if has_board && is_powered && done.harms.is_empty() {
        println!("The simulation finds nothing worse than before.");
    }
}
