//! Files for a factory: what is in them, and what differs between two versions, or from a board.

use ecad_board::Board;
use ecad_geom::{MM, Pt, Rect};
use ecad_gerber::compare::{FINE, compare, of_board, offset};
use ecad_gerber::names::{Level, Role};
use ecad_gerber::open;
use ecad_gerber::set::Set;
use std::fmt::Write;
use std::path::Path;
use std::process::ExitCode;

/// Whether something holds files for a factory. Folders count, as nothing else is told by them.
pub fn is_one(path: &Path) -> bool {
    path.is_dir() || path.extension().is_none_or(|e| e != "kicad_pcb") && matches!(open::kind(path), Ok(Some(_)))
}

fn boards(path: &Path) -> Result<Vec<Set>, String> {
    let say = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    open::open(path).map_err(|e| say(&e))?.ok_or_else(|| say(&"there are no Gerber files, drill files or ODB++ here"))
}

/// The layers, and where the zero of its places lies in the numbers that people know.
fn one(path: &Path) -> Result<(Set, Option<Pt>), String> {
    if path.is_file() && !is_one(path) {
        let board = Board::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        return Ok((of_board(&board, &name), Some(ecad_fab::origin(&board))));
    }
    let mut all = boards(path)?;
    if let [_, _, ..] = all[..] {
        let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
        return Err(format!("{} has {} boards: {}. Name the files of one", path.display(), all.len(), names.join(", ")));
    }
    all.pop().map(|s| (s, None)).ok_or_else(|| format!("{}: nothing is in it", path.display()))
}

fn mm(n: impl Into<i64>) -> f64 {
    n.into() as f64 / MM as f64
}

/// `ecad diff OLD NEW` where one of them is for a factory.
pub fn diff(old: &Path, new: &Path, all: bool, json: bool) -> crate::Outcome {
    let ((a, home), (b, other)) = (one(old)?, one(new)?);
    let found = compare(&a, &b, FINE);
    // Places are told as on the board, if one is there, else as in the first files, where y goes up.
    let known = home.or(other.map(|o| o - offset(&a, &b)));
    let place = |r: &Rect| {
        let c = ecad_geom::pt((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2);
        match known {
            Some(o) => (mm(c.x + o.x), mm(c.y + o.y)),
            None => (mm(c.x), -mm(c.y)),
        }
    };
    let area = |p: &ecad_poly::PolySet| p.area().abs() / (MM as f64 * MM as f64);
    let differ: Vec<_> = found.iter().filter(|d| !d.is_none()).collect();
    if json {
        let one = |d: &&ecad_gerber::compare::Difference| {
            let places: Vec<_> = d.places().iter().map(|r| (place(r), r.size())).collect();
            let places: Vec<String> = places.iter().map(|((x, y), s)| format!("{{\"x\": {x}, \"y\": {y}, \"width\": {}, \"height\": {}}}", mm(s.0), mm(s.1))).collect();
            let missing = match d.missing {
                [true, _] => "\"old\"",
                [_, true] => "\"new\"",
                _ => "null",
            };
            format!(
                "{{\"layer\": \"{}\", \"missing_in\": {missing}, \"only_old_mm2\": {}, \"only_new_mm2\": {}, \"places\": [{}]}}",
                d.name, area(&d.only[0]), area(&d.only[1]), places.join(", ")
            )
        };
        println!("[{}]", differ.iter().map(one).collect::<Vec<_>>().join(",\n"));
        return Ok(ExitCode::SUCCESS);
    }
    for d in &differ {
        match d.missing {
            [true, _] => {
                println!("{}: only in the new one", d.name);
                continue;
            }
            [_, true] => {
                println!("{}: only in the old one", d.name);
                continue;
            }
            _ => {}
        }
        let places = d.places();
        let mut line = format!("{}: ", d.name);
        if d.layer.is_none() {
            _ = write!(line, "{} only in the old one, {} only in the new one", d.only[0].polygons.len(), d.only[1].polygons.len());
        } else {
            let word = if places.len() == 1 { "place" } else { "places" };
            _ = write!(line, "{} {word}, {:.3} mm² only in the old one, {:.3} mm² only in the new one", places.len(), area(&d.only[0]), area(&d.only[1]));
        }
        println!("{line}");
        let most = if all { places.len() } else { 8 };
        for r in places.iter().take(most) {
            let ((x, y), size) = (place(r), r.size());
            println!("  at {x:.3}, {y:.3} mm, {:.3} x {:.3} mm", mm(size.0), mm(size.1));
        }
        if places.len() > most {
            println!("  and {} more: --all shows them", places.len() - most);
        }
    }
    match differ.len() {
        0 => println!("The same on all {} layers, holes included", found.len()),
        n => println!("{n} of {} layers differ", found.len()),
    }
    Ok(ExitCode::SUCCESS)
}

fn told(role: Option<Role>) -> String {
    let side = |back: bool| if back { "back" } else { "front" };
    match role {
        Some(Role::Copper(Level::Front)) => "copper, front".to_owned(),
        Some(Role::Copper(Level::Back)) => "copper, back".to_owned(),
        Some(Role::Copper(_)) => "copper, inside".to_owned(),
        Some(Role::Mask(b)) => format!("solder mask, {}", side(b)),
        Some(Role::Paste(b)) => format!("solder paste, {}", side(b)),
        Some(Role::Silk(b)) => format!("printing, {}", side(b)),
        Some(Role::Outline) => "outline".to_owned(),
        Some(_) => "drawing".to_owned(),
        None => "not known".to_owned(),
    }
}

/// `ecad info` of such files.
pub fn info(path: &Path) -> crate::Outcome {
    let start = std::time::Instant::now();
    let all = boards(path)?;
    println!("{} (read in {:.1?})", path.display(), start.elapsed());
    for set in &all {
        println!("{}", set.name);
        for s in &set.sheets {
            println!("  {:<22} {}, {} things", told(s.role), s.file, s.plot.objects.len());
        }
        for b in &set.bores {
            let holes = &b.drills.holes;
            let sizes = holes.iter().map(|h| h.size).filter(|s| *s > 0);
            let (least, most) = (sizes.clone().min().unwrap_or(0), sizes.max().unwrap_or(0));
            println!("  {:<22} {}, {} holes of {:.3} to {:.3} mm", "holes", b.file, holes.len(), mm(least), mm(most));
        }
        let made = ecad_gerber::build::import(set);
        if let Some(board) = &made.board {
            println!("  {} parts, {} tracks, {} vias, {} areas", board.footprints.len(), board.tracks.len(), board.vias.len(), board.zones.len());
        }
        print!("{}", made.report);
    }
    Ok(ExitCode::SUCCESS)
}
