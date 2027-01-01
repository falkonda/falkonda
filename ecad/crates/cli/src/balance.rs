//! `ecad balance`: how evenly the copper lies on a board, and dots of copper where it is missing.

use crate::{Outcome, track};
use ecad_balance::{Added, LOTS, Look, Plan, Way, Wish, look, plan, put, title};
use ecad_board::Board;
use ecad_geom::{format_mm, parse_mm};
use std::path::Path;
use std::process::ExitCode;

/// `ecad balance BOARD [--layers F.Cu,B.Cu] [--goal 45] [--apart MM] [--size MM] [--drawn] [--write]`
pub fn run(file: &str, words: &[&str]) -> Outcome {
    let mut wish = Wish::default();
    let (mut write, mut out, mut names) = (false, file, None);
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        let mm = |w: &str| parse_mm(w).filter(|l| *l > 0).ok_or(format!("{w} is no length in mm"));
        match word {
            "--write" => write = true,
            "-o" => (out, write) = (value()?, true),
            "--layers" => names = Some(value()?),
            "--goal" => {
                let goal: f64 = value()?.trim_end_matches('%').parse()?;
                if !(5.0..=100.0 * LOTS).contains(&goal) {
                    return Err(format!("the goal is a part of the board between 5 and {:.0} %", 100.0 * LOTS).into());
                }
                wish.goal = Some(goal / 100.0);
            }
            "--apart" => wish.apart = mm(value()?)?,
            "--size" => wish.size = mm(value()?)?,
            "--drawn" => wish.way = Some(Way::Drawn),
            _ => return Err(format!("what is {word}?").into()),
        }
    }
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    if let Some(names) = names {
        let layer = |name: &str| {
            let found = board.layers.iter().filter(|l| l.layer.is_copper());
            let mut found = found.filter(|l| l.layer.name() == name || title(&board, l.layer) == name);
            found.next().map(|l| l.layer).ok_or(format!("there is no copper layer {name}"))
        };
        wish.layers = Some(names.split(',').map(|n| layer(n.trim())).collect::<Result<_, _>>()?);
    }
    show(&board, &look(&board));
    let found = plan(&board, &wish).ok_or("the edge of the board is not closed")?;
    tell(&board, &found);
    if !write || found.dots() == 0 {
        return Ok(ExitCode::SUCCESS);
    }
    board.edit(ecad_balance::LABEL, |e| put(e, &found))?;
    if found.way == Way::Areas {
        // They may be the first areas on this board.
        let poured = ecad_fill::refill(board.clone());
        board.edit("Fill zones", |e| poured.store(e))?;
    }
    let code = track::save(&mut board, out)?;
    println!("now:");
    show(&board, &look(&board));
    Ok(code)
}

fn show(board: &Board, look: &Look) {
    for s in &look.sheets {
        let need = s.says(|l| title(board, l).into()).map_or(String::new(), |n| format!(", {}", n.english()));
        println!("  {:<10} {:>3.0} % copper{need}", title(board, s.layer), 100.0 * s.share);
    }
}

fn tell(board: &Board, plan: &Plan) {
    if plan.added.is_empty() && plan.full.is_empty() {
        println!("no layer needs more copper");
    }
    if plan.now.is_some() {
        println!("It has dots already, which these would replace:");
    }
    for a in &plan.added {
        let Added { before, after, .. } = a;
        println!(
            "{}: {} {} of {} mm, {} mm apart, bring it from {:.0} to about {:.0} %",
            title(board, a.layer),
            a.dots.len(),
            if a.is_square { "squares" } else { "dots" },
            format_mm(a.size),
            format_mm(a.gap),
            100.0 * before,
            100.0 * after
        );
    }
    for l in &plan.full {
        println!("{}: no room for dots", title(board, *l));
    }
}
