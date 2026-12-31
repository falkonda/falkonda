use ecad_board::Board;
use ecad_compute::Watch;
use ecad_mend::Mender;
use ecad_solder::{Fault, Look, Memory, Oven};
use std::path::Path;
use std::process::ExitCode;

const ABOUT: &str = "\
How sure this is: the warmth is worked out from the copper, vias, areas and parts of this board, for an oven with hot air.
Ovens and pastes differ, so the numbers can be off by half. The limits for each size are what an assembly house tells
(atlaspcb.com/blog/pcb-tombstoning-prevention-smt). Nothing found is no promise: how the parts are put on counts, too.";

/// `ecad solder BOARD [--ramp N] [--all] [--fix PART...|all] [-o FILE]`
pub fn run(path: &str, options: &[&str]) -> crate::Outcome {
    let (mut oven, mut all, mut fix, mut out) = (Oven::default(), false, None::<Vec<&str>>, path);
    let mut options = options.iter().peekable();
    while let Some(&o) = options.next() {
        match o {
            "--all" => all = true,
            "--ramp" => {
                let number = options.next().and_then(|n| n.parse().ok()).filter(|n| (0.1..=10.0).contains(n));
                oven.ramp = number.ok_or("--ramp wants the degrees a second at which the oven warms up, such as 2")?;
            }
            "--fix" => {
                let mut parts = Vec::new();
                while let Some(part) = options.next_if(|o| !o.starts_with('-')) {
                    parts.push(*part);
                }
                if parts.is_empty() {
                    return Err("--fix wants the names of parts, such as C3, or all".into());
                }
                fix = Some(parts);
            }
            "-o" => out = options.next().ok_or("expected a file after -o")?,
            _ => return Err(format!("unknown option {o}").into()),
        }
    }
    let mut board = Board::open(Path::new(path)).map_err(|e| format!("{path}: {e}"))?;
    // Without its copper areas a pad looks as if it hung on nothing.
    if board.zones.iter().any(|z| z.keepout.is_none() && z.fills.is_empty()) {
        let poured = ecad_fill::refill(board.clone());
        board.edit("Fill zones", |e| poured.store(e))?;
    }
    let look = Look::of(&board, &oven, &Memory::default());
    let name = |f: &Fault| board.footprints[f.small.part as usize].reference().to_owned();
    if let Some(wanted) = &fix {
        let has = |w: &&str| board.footprints.iter().any(|f| f.reference() == *w);
        if let Some(w) = wanted.iter().find(|w| **w != "all" && !has(w)) {
            return Err(format!("no part is called {w}").into());
        }
        let is_wanted = |f: &&Fault| wanted.iter().any(|w| *w == "all" || *w == name(f));
        let faults: Vec<Fault> = look.faults.iter().filter(is_wanted).cloned().collect();
        return repair(&board, &faults, &name, &oven, out);
    }

    for f in &look.faults {
        println!("{}: {}. {}", name(f), f.kind.title(), f.text);
    }
    if all {
        println!("{}The parts, the most endangered first:", if look.faults.is_empty() { "" } else { "\n" });
        for s in &look.parts {
            let f = &board.footprints[s.small.part as usize];
            let late = &s.small.ends(&board)[s.ends.late()].number;
            println!(
                "  {:<8} {:<5} ends {:.1} °C apart, pad {late} last; up to {} °C a second",
                f.reference(),
                s.small.size.name(),
                s.ends.apart(),
                fast(s.fastest)
            );
        }
        for h in &look.holes {
            println!("  {}: {}", name(h), h.text);
        }
    }
    println!("{}", summary(&look, &oven));
    if !look.holes.is_empty() && !all {
        let some: Vec<String> = look.holes.iter().take(5).map(name).collect();
        println!(
            "{} parts have a via in only one of their pads, such as {}. Have those filled and capped, or solder runs \
             into them. If they are ordered like that, all is well.",
            look.holes.len(),
            some.join(", ")
        );
    }
    if !look.parts.is_empty() {
        println!("{ABOUT}");
    }
    Ok(if look.faults.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

fn fast(ramp: f64) -> String {
    if ramp >= 10.0 { "10 and more".to_owned() } else { format!("{:.1}", (ramp * 10.0).floor() / 10.0) }
}

fn summary(look: &Look, oven: &Oven) -> String {
    let Some(fastest) = look.fastest() else {
        return "No chips from 01005 to 0805 are soldered in the oven on this board, and larger ones stay down.".to_owned();
    };
    let count = look.parts.len();
    if look.faults.is_empty() {
        return format!(
            "{count} small parts, and all should stay where they are if the oven warms the board by {} °C a second. \
             They would up to {}.",
            oven.ramp,
            fast(fastest)
        );
    }
    let n = look.faults.len();
    let safe = if look.parts[0].is_over(oven) {
        format!(" Without changes, all would hold at up to {} °C a second.", fast(fastest))
    } else {
        String::new()
    };
    format!("{n} of {count} small parts may not stay where they are.{safe} `--fix all` changes what can be.")
}

fn repair(board: &Board, faults: &[Fault], name: &dyn Fn(&Fault) -> String, oven: &Oven, out: &str) -> crate::Outcome {
    if faults.is_empty() {
        println!("Nothing to change: these parts should stay where they are");
        return Ok(ExitCode::SUCCESS);
    }
    let (mender, done, left) = Mender::new(board.clone()).level_all(faults, oven, &Watch::default());
    for d in &done {
        println!("{}: {}", name(&d.fault), d.words);
    }
    for (f, why) in &left {
        println!("{} stays as it is. {}", name(f), why.words());
    }
    println!("{} of {} parts settled. All design checks ran again, and nothing new is wrong.", done.len(), faults.len());
    if !done.is_empty() {
        crate::files::save(mender.board(), out)?;
    }
    Ok(if left.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}
