//! How many chips of many boards do their work on the running board, and which don't:
//! `marks [--each] LIST`. The list has a path of a board on each line. `--each` prints every chip.

use ecad_bench::{Bench, Grade, Likeness, Settings, Work, all_pins, drawn_beside};
use ecad_board::Board;
use ecad_intent::Intent;
use ecad_roles::{Drawn, Kind, Roles};
use ecad_rules::{NoShapes, Rules};
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A chip of a board.
struct Chip {
    name: String,
    library: String,
    how: How,
    says: String,
    /// What it was compared with.
    with: String,
    /// Its pins with their nets.
    pins: String,
}

/// The best first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum How {
    Program,
    /// Its figures were compared with its data sheet.
    Sheet,
    Typical,
    Near,
    /// A model stands in for it, and what it is was guessed.
    Guess,
    Not,
}

fn chips(file: &str) -> Result<Vec<Chip>, String> {
    let board = Board::open(file.as_ref()).map_err(|e| e.to_string())?;
    let design = drawn_beside(&board, Path::new(file));
    let roles = Roles::with_pins(&board, &Drawn::default(), &all_pins(&board, design.as_ref()));
    let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
    let bench = Bench::new(&board, &roles, &intent, &Settings::default());
    let (rest, most) = (bench.run(Work::Normal)?, bench.run(Work::Most)?);
    let live = bench.live(&rest, &most, bench.story(&rest, &most).ok().as_ref())?;
    let marks = live.marks();
    let programs: BTreeSet<u32> = live.processors().iter().map(|p| p.part).collect();
    let of = |(part, role): (usize, &ecad_roles::Part)| {
        let mark = marks.iter().find(|m| m.part == part as u32)?;
        let is_guess = bench.parts[part].grade == Grade::Guess && role.kind == Kind::Regulator;
        let how = match mark.like {
            _ if programs.contains(&mark.part) => How::Program,
            Likeness::Program => How::Program,
            Likeness::Not => How::Not,
            _ if is_guess => How::Guess,
            Likeness::Sheet => How::Sheet,
            Likeness::Typical => How::Typical,
            Likeness::Near => How::Near,
        };
        let f = &board.footprints[part];
        let field = |n: &str| f.field(n).unwrap_or_default().to_owned();
        let name = [f.value().to_owned(), field("MPN"), field("Sim.Name")].join(" ");
        let library = f.lib_id.clone();
        let pin = |p: &ecad_roles::Pad| format!("{}={}:{}", p.number, p.function, board.nets.get(p.net.0 as usize).map_or("", |n| n));
        let pins = role.pads.iter().map(pin).collect::<Vec<_>>().join(" ");
        let part = mark.partly.as_ref().map(|c| format!("in part: {}", c.with));
        let with = mark.sheet.clone().or(part).unwrap_or_else(|| "not checked".to_owned());
        // Some boards only show parts, such as those for stencils.
        let is_wired = role.pads.iter().any(|p| p.net != ecad_board::NetId::NONE);
        (role.kind.is_chip() && is_wired).then(|| Chip { name: name.trim().to_owned(), library, how, says: mark.says.clone().into(), with, pins })
    };
    Ok(roles.parts.iter().enumerate().filter_map(of).collect())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let is_each = args.iter().any(|a| a == "--each");
    let list = args.iter().find(|a| !a.starts_with("--")).ok_or("marks [--each] LIST")?;
    let list = std::fs::read_to_string(list)?;
    let files: Vec<&str> = list.lines().filter(|l| !l.is_empty()).collect();
    let all: Vec<_> = files.par_iter().map(|f| (f, chips(f))).collect();
    let mut sums: BTreeMap<How, usize> = BTreeMap::new();
    let mut unknown: BTreeMap<String, (usize, BTreeSet<&str>)> = BTreeMap::new();
    let mut with = [0; 3];
    let mut boards = 0;
    for (file, own) in &all {
        let own = match own {
            Ok(own) => own,
            Err(why) => {
                println!("FAILED {file}: {why}");
                continue;
            }
        };
        boards += 1;
        for chip in own {
            *sums.entry(chip.how).or_default() += 1;
            if chip.how < How::Not {
                with[usize::from(chip.with.starts_with("in part")) + 2 * usize::from(chip.with == "not checked")] += 1;
            }
            if is_each {
                println!("{:?}\t{}\t{}\t{}\t{file}\t{}\t{}", chip.how, chip.name, chip.library, chip.says, chip.pins, chip.with);
            }
            if chip.how >= How::Guess {
                let entry = unknown.entry(chip.name.to_uppercase()).or_default();
                entry.0 += 1;
                entry.1.insert(file);
            }
        }
    }
    if !is_each {
        let mut unknown: Vec<_> = unknown.into_iter().collect();
        unknown.sort_by_key(|(_, (count, on))| std::cmp::Reverse((on.len(), *count)));
        for (name, (count, on)) in unknown {
            println!("{count:4} on {:3} boards  {name}", on.len());
        }
    }
    let sum: usize = sums.values().sum();
    println!("{boards} boards, {sum} chips: {sums:?}");
    let known: usize = sums.iter().filter(|s| *s.0 < How::Guess).map(|s| s.1).sum();
    println!("Of those that do something {} were compared with a sheet, {} in part with something else, {} with nothing", with[0], with[1], with[2]);
    println!("{:.1} % do their work", 100.0 * known as f64 / sum.max(1) as f64);
    Ok(())
}
