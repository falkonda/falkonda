//! `ecad slot`: long holes through the board.

use crate::track::{place, spot};
use ecad_board::Board;
use ecad_draft::{NARROW, Slot};
use ecad_geom::{Nm, format_mm, parse_mm};
use std::path::Path;
use std::process::ExitCode;

/// `ecad slot BOARD [FROM TO] [--width MM] [--plated NET] [-o OUT]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let (mut out, mut width, mut plated, mut ends): (_, Nm, _, _) = (file, 1_000_000, None, Vec::new());
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        match word {
            "-o" => out = value()?,
            "--width" => {
                let v = value()?;
                width = parse_mm(v).filter(|w| *w > 0).ok_or(format!("{v} is no width in mm"))?;
            }
            "--plated" => {
                let net = value()?;
                if !board.nets.iter().any(|n| n == net) {
                    return Err(format!("there is no net {net}").into());
                }
                plated = Some(net.to_owned());
            }
            _ if word.starts_with("--") => return Err(format!("ecad slot does not know {word}").into()),
            _ => ends.push(place(word).map_or_else(|| spot(&board, word), Ok)?),
        }
    }
    let [a, b] = match ends[..] {
        [] => {
            list(&board);
            return Ok(ExitCode::SUCCESS);
        }
        [a, b] if a != b => [a, b],
        _ => return Err("name where the middle of the mill goes in and where it comes out, such as 100,80 100,95".into()),
    };
    if width < NARROW {
        println!("Few factories mill less than {} mm wide", format_mm(NARROW));
    }
    let slot = Slot { ends: [a, b], width, plated };
    board.edit("Slot", |e| slot.add(e))?;
    println!("A slot of {}", size(&slot));
    crate::track::save(&mut board, out)
}

fn size(s: &Slot) -> String {
    let long = (s.ends[1].vec() - s.ends[0].vec()).length() + f64::from(s.width);
    let inside = s.plated.as_ref().map_or(String::new(), |n| format!(", metal inside, on {n}"));
    format!("{} × {} mm{inside}", format_mm((long / 1e3).round() as Nm * 1_000), format_mm(s.width))
}

fn list(board: &Board) {
    let all: Vec<Slot> = board.footprints.iter().filter_map(|f| Slot::of(board, f)).collect();
    for s in &all {
        let [a, b] = s.ends.map(crate::track::point);
        println!("{a} to {b}\t{}", size(s));
    }
    if all.is_empty() {
        println!("The board has no slots of its own. Name two places to cut one, such as 100,80 100,95");
    }
}
