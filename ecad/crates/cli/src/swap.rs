use crate::{Outcome, around, files};
use ecad_board::Board;
use ecad_library::Libraries;
use ecad_schematic::{Audience, Design, Nets};
use ecad_swap::{KEPT, Plan, ROUTED, Reach, Wish, by_hand, plan};
use ecad_update::Options;
use std::path::Path;
use std::process::ExitCode;

/// `ecad swap BOARD [A B] [--write] [--routed-too] [--keep U3,U4] [--same U5:1,2,3]...`
pub fn run(path: &str, words: &[&str]) -> Outcome {
    let (mut wish, mut write, mut both) = (Wish::default(), false, Vec::new());
    let mut words = words.iter();
    while let Some(&word) = words.next() {
        match word {
            "--write" => write = true,
            "--routed-too" => wish.routed_too = true,
            "--keep" => {
                let parts = words.next().ok_or("--keep needs parts, such as U3,U4")?;
                wish.keep.extend(parts.split(',').map(|p| p.trim().to_owned()));
            }
            "--same" => {
                let pins = words.next().and_then(|w| w.split_once(':'));
                let (part, pins) = pins.ok_or("--same needs a part and its pins, such as U5:1,2,3")?;
                wish.told.push((part.to_owned(), pins.split(',').map(|p| p.trim().to_owned()).collect()));
            }
            _ if word.starts_with("--") => return Err(format!("unknown option {word}").into()),
            _ => both.push(word),
        }
    }
    let path = Path::new(path);
    let top = path.with_extension("kicad_sch");
    let mut board = Board::open(path)?;
    let mut design = Design::load(&top).map_err(|e| format!("{}: {e}", top.display()))?;
    let found = match both[..] {
        [] if ecad_update::wait(&board) => {
            return Err("place the parts first: where they are decides which swaps help".into());
        }
        [] => plan(&design, &board, &wish),
        [a, b] => by_hand(&design, &board, a, b, &wish).map_err(String::from)?,
        _ => return Err("name two things that change places, such as U3A U3C, or U5.3 U5.4".into()),
    };
    show(&found);
    if !write || found.swaps.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    let old = around::texts(&design);
    let gone = found.old_tracks(&board);
    let code = found.code(&Nets::new(&design));
    found.apply(&mut design)?;
    if !gone.is_empty() {
        board.edit("Remove tracks to old pins", |e| e.delete(&gone))?;
        println!("took {} tracks and vias of these nets away, lay them again", gone.len());
    }
    let mut libraries = Libraries::for_project(path.parent().unwrap_or(Path::new("")));
    ecad_update::lend(&mut libraries, &board);
    let options = Options { replace_footprints: false, ..Options::default().for_design(&design) };
    let components = design.components(&Nets::new(&design), Audience::Board);
    ecad_update::apply(&mut board, &components, &design.variants(), &libraries, &options)?;
    if board.zones.iter().any(|z| !z.fills.is_empty()) {
        let poured = ecad_fill::refill(board.clone());
        board.edit_along("Fill zones", |e| poured.store(e))?;
    }
    around::save(&design, &old)?;
    files::save(&board, path)?;
    if !code.is_empty() {
        let folder = path.parent().unwrap_or(Path::new("")).join("program-pins");
        std::fs::create_dir_all(&folder)?;
        for file in code {
            let path = folder.join(file.name);
            ecad_save::write(&path, file.text)?;
            println!("wrote {}", path.display());
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn show(plan: &Plan) {
    for (part, what) in plan.alike() {
        println!("{part}: {} can change places", what.english());
    }
    let (routed, stays): (Vec<_>, Vec<_>) = plan.stays.iter().partition(|s| s.1 == ROUTED);
    for (what, why) in stays.into_iter().filter(|s| s.1 != KEPT) {
        println!("  {} stays: {why}", what.english());
    }
    if !routed.is_empty() {
        println!("  {} more stay, as their nets have tracks already (--routed-too lets them move)", routed.len());
    }
    for s in &plan.swaps {
        println!("  {}: {}", s.words().english(), s.nets.join(", "));
    }
    let mm = |r: Reach| format!("{:.0} mm with {} crossings", r.length as f64 / 1e6, r.crossings);
    match plan.swaps.len() {
        0 if plan.groups.is_empty() => println!("nothing here does the same as something else and is free to move"),
        0 => println!("nothing to gain: {} in straight lines", mm(plan.before)),
        1 => println!("1 swap: {} instead of {} in straight lines", mm(plan.after), mm(plan.before)),
        n => println!("{n} swaps: {} instead of {} in straight lines", mm(plan.after), mm(plan.before)),
    }
}