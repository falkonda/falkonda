//! `ecad probes`: where needles touch a finished board to test it, and new spots for nets that they don't reach.

use crate::{Outcome, track};
use ecad_board::Board;
use ecad_geom::{Nm, format_mm, parse_mm};
use ecad_probes::{Machine, On, Plan, Sides, Wish, add, list, plan};
use std::path::Path;
use std::process::ExitCode;

/// `ecad probes BOARD [--flying] [--side back|front|both] [--pad MM] ... [--write] [--list FILE]`
pub fn run(file: &str, words: &[&str]) -> Outcome {
    let machine = if words.contains(&"--flying") { Machine::Flying } else { Machine::Bed };
    let mut wish = Wish::new(machine);
    let (mut write, mut out, mut table) = (false, file, None);
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        let mm = |w: &str| parse_mm(w).filter(|l| *l >= 0).ok_or(format!("{w} is no length in mm"));
        match word {
            "--flying" => {}
            "--write" => write = true,
            "-o" => (out, write) = (value()?, true),
            "--list" => table = Some(value()?),
            "--side" => {
                wish.sides = match value()? {
                    "back" => Sides::Back,
                    "front" => Sides::Front,
                    "both" => Sides::Both,
                    other => return Err(format!("the sides are back, front and both, not {other}").into()),
                }
            }
            "--pad" => wish.smallest = mm(value()?)?,
            "--new" => wish.new = mm(value()?)?,
            "--apart" => wish.apart = mm(value()?)?,
            "--to-part" => wish.to_part = mm(value()?)?,
            "--to-edge" => wish.to_edge = mm(value()?)?,
            "--track" => wish.add = Some(mm(value()?)?),
            "--none-new" => wish.add = None,
            "--without" => wish.without.extend(value()?.split(',').map(|n| n.trim().to_owned())),
            _ => return Err(format!("what is {word}?").into()),
        }
    }
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let found = plan(&board, &wish);
    show(&board, &found, &wish);
    if let Some(path) = table {
        ecad_save::write(path, list(&board, &found, ecad_fab::origin(&board))).map_err(|e| format!("{path}: {e}"))?;
        println!("wrote {path}");
    }
    if !write || found.new_spots() == 0 {
        return Ok(ExitCode::SUCCESS);
    }
    add(&mut board, &found)?;
    track::save(&mut board, out)
}

fn show(board: &Board, plan: &Plan, wish: &Wish) {
    println!("{}", plan.says().english());
    let count = |is_it: &dyn Fn(&On) -> bool| plan.probes.iter().filter(|p| is_it(&p.on)).count();
    let kinds = [
        (count(&|o| matches!(o, On::Spot(_))), "on test points"),
        (count(&|o| matches!(o, On::Pin(_))), "on pins"),
        (count(&|o| matches!(o, On::Via)), "on vias"),
        (count(&|o| matches!(o, On::New(_))), "on new spots"),
    ];
    let kinds: Vec<String> = kinds.iter().filter(|k| k.0 > 0).map(|(n, w)| format!("{n} {w}")).collect();
    if !kinds.is_empty() {
        println!("  {} needles: {}", plan.probes.len(), kinds.join(", "));
    }
    let sizes = plan.sizes();
    if !sizes.is_empty() {
        println!("  {}", sizes.iter().map(|s| s.english()).collect::<Vec<_>>().join(", "));
    }
    let new: Vec<_> = plan.probes.iter().filter_map(|p| if let On::New(n) = &p.on { Some(n) } else { None }).collect();
    let longest = new.iter().filter_map(|n| n.track).map(|([a, b], ..)| (b - a).vec().length() as Nm).max();
    if let Some(l) = longest {
        println!("  new tracks to them are up to {} mm long", format_mm(l / 10_000 * 10_000));
    }
    let vias = new.iter().filter(|n| n.via.is_some()).count();
    if vias > 0 {
        println!("  {vias} of them get a via, as their nets are not on this side");
    }
    let name = |n: ecad_board::NetId| board.nets[n.0 as usize].as_str();
    for (net, has, wants) in &plan.few {
        println!("  {} has {has} of {wants} needles, as it carries the current", name(*net));
    }
    for (why, nets) in plan.missed_by_reason() {
        println!("  {} not reached, {}: {}", nets.len(), why.words().english(), nets.iter().map(|n| name(*n)).collect::<Vec<_>>().join(", "));
    }
    for (part, mm) in &plan.tall {
        println!("  {part} is {mm:.1} mm tall on this side, so the frame has to be milled out for it");
    }
    if wish.machine == Machine::Bed && plan.holes < 2 {
        println!("  the frame needs two holes of 3 mm without copper, in opposite corners; there are {}", plan.holes);
    }
}