//! Equal parts that are spread evenly, such as the LEDs of a lamp: `ecad pattern`.

use crate::Outcome;
use ecad_arrange::spreading::{Spreading, as_it_is, spread_anew};
use ecad_arrange::{Options, Spread, arrange};
use ecad_board::Board;
use ecad_compute::{Compute, Watch};
use ecad_pattern::{Beam, Pattern};
use ecad_roles::Roles;
use ecad_sexpr::NodeId;
use serde_json::json;
use std::collections::HashSet;
use std::path::Path;
use std::process::ExitCode;

/// `ecad pattern BOARD [PARTS] [PATTERN] [--beam DEGREES] [--wall MM] [--route] [-o OUT] [--json]`
pub fn run(file: &str, words: &[&str]) -> Outcome {
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let (mut beam, mut wall, mut routes, mut is_json, mut out) = (Beam::default(), None, false, false, None);
    let (mut parts, mut said) = (HashSet::new(), Vec::new());
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut number = |least: f64, most: f64| {
            let v = words.next().and_then(|v| v.parse::<f64>().ok()).filter(|v| (least..=most).contains(v));
            v.ok_or(format!("after {word} comes a number from {least} to {most}"))
        };
        match word {
            "--beam" => beam = Beam(number(5.0, 85.0)?),
            "--wall" => wall = Some(number(1.0, 100_000.0)?),
            "--route" => routes = true,
            "--json" => is_json = true,
            "-o" => out = Some(words.next().ok_or("expected a file after -o")?),
            _ if word.starts_with("--") => return Err(format!("ecad pattern does not know {word}").into()),
            _ => match named(&board, word) {
                found if said.is_empty() && !found.is_empty() => parts.extend(found),
                _ => said.push(word),
            },
        }
    }
    let pattern = (!said.is_empty()).then(|| said.join(" ").parse::<Pattern>()).transpose()?;
    if parts.is_empty() && pattern.is_none() && !routes {
        let all = as_it_is(&board);
        if all.is_empty() {
            return Err("no parts are spread evenly here; name them and the pattern, as in: ecad pattern BOARD D1-D12 ring".into());
        }
        tell(&board, &all, beam, wall, is_json);
        return Ok(ExitCode::SUCCESS);
    }
    let found = spread_anew(&board, (!parts.is_empty()).then_some(&parts), pattern.as_ref())?;
    if let Some(n) = pattern.as_ref().and_then(Pattern::places).filter(|n| *n != found.moves.len() && !is_json) {
        println!("this pattern is counted for {n} parts and there are {}: spread as {}", found.moves.len(), found.spreads[0].pattern);
    }
    let before = board.clone();
    let old = found.old_tracks(&board);
    board.edit("Pattern", |e| found.apply(e))?;
    let mut moved: HashSet<NodeId> = found.moves.iter().map(|m| m.0).collect();
    if !is_json && !old.is_empty() {
        println!("{} old tracks, vias and heat areas of these parts are gone{}", old.len(), if routes { "" } else { "; --route lays new ones" });
    }
    make_way(&mut board, &found, &mut moved, is_json)?;
    if routes {
        let compute = Compute::new(Default::default());
        let (done, _) = ecad_finish::complete(board, &before, &moved, true, &compute, &Watch::default())?;
        board = done;
    }
    tell(&board, &as_it_is(&board), beam, wall, is_json);
    let to = out.unwrap_or(file);
    crate::files::save(&board, to)?;
    ecad_finish::keep(&mut board, Path::new(to))?;
    let doubts = if routes { ecad_finish::doubts(&board, false) } else { Vec::new() };
    if !is_json {
        println!("wrote {to}");
        crate::fab::tell(&doubts);
    }
    Ok(if doubts.is_empty() { ExitCode::SUCCESS } else { ExitCode::FAILURE })
}

/// Parts outside of the pattern that would lie under it get another place.
fn make_way(board: &mut Board, found: &Spreading, moved: &mut HashSet<NodeId>, is_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    if found.in_way.is_empty() {
        return Ok(());
    }
    let names = names(board, &found.in_way);
    let only: HashSet<NodeId> = found.in_way.iter().copied().collect();
    let options = Options { only: Some(only.clone()), move_connectors: true, count: 1, ..Options::default() };
    let best = arrange(board, Roles::of(board), &options, &|_| true).into_iter().next();
    let Some(best) = best.filter(|b| b.no_room.is_empty()) else {
        println!("in the way and without another place: {names}");
        return Ok(());
    };
    let old = ecad_arrange::old_tracks(board, &best);
    board.edit("Pattern", |e| {
        e.delete(&old)?;
        best.apply(e)
    })?;
    moved.extend(only);
    if !is_json {
        println!("made way for it: {names}");
    }
    Ok(())
}

/// The parts that a word such as "D3" or "D1-D12" means.
fn named(board: &Board, word: &str) -> Vec<NodeId> {
    let split = |t: &str| {
        let at = t.find(|c: char| c.is_ascii_digit())?;
        Some((t[..at].to_uppercase(), t[at..].parse::<u32>().ok()?))
    };
    let (from, to) = word.split_once('-').unwrap_or((word, word));
    let (Some((kind, from)), Some((other, to))) = (split(from), split(to)) else { return Vec::new() };
    if kind.is_empty() || kind != other {
        return Vec::new();
    }
    let is_one = |f: &&ecad_board::Footprint| split(f.reference()).is_some_and(|(k, n)| k == kind && (from..=to).contains(&n));
    board.footprints.iter().filter(is_one).map(|f| f.node).collect()
}

fn names(board: &Board, nodes: &[NodeId]) -> String {
    let mut all: Vec<&str> = board.footprints.iter().filter(|f| nodes.contains(&f.node)).map(|f| f.reference()).collect();
    all.sort_by(|a, b| ecad_schematic::natural_order(a, b));
    all.join(", ")
}

/// How even it is, in numbers.
fn tell(board: &Board, all: &[Spread], beam: Beam, wall: Option<f64>, is_json: bool) {
    let mut said = Vec::new();
    for s in all {
        let at: Vec<_> = s.spots.iter().map(|s| s.at).collect();
        let [near, far] = s.even.next;
        // From where on nobody sees single lights: the eye doesn't notice a tenth less.
        let smooth = beam.smooth_from(&at, 0.1);
        let light = wall.map(|w| beam.dots(&at, w));
        let crossings = ecad_pattern::crossings(&s.spots, &s.strings);
        if is_json {
            said.push(json!({
                "parts": names(board, &s.parts), "strings": s.strings, "pattern": s.pattern.to_string(), "nearest": [near, far],
                "smooth_from": smooth.is_finite().then_some(smooth), "between": light, "crossings": crossings,
            }));
            continue;
        }
        println!("{} parts ({}), pattern: {}", s.parts.len(), names(board, &s.parts), s.pattern);
        println!("  from each to the next one: {near:.2} to {far:.2} mm");
        if s.strings.iter().any(|&n| n > 1) {
            println!("  {} strings of {}; they cross each other {crossings} times", s.strings.len(), s.strings.iter().map(usize::to_string).collect::<Vec<_>>().join(", "));
        }
        if smooth.is_finite() {
            println!("  LEDs with half their light at {} degrees: a wall from {smooth:.0} mm on shows no single lights (less than 10 % darker between them)", beam.0);
        }
        if let (Some(w), Some(l)) = (wall, light) {
            println!("  at {w} mm it is {:.0} % darker between them than in front of them", l * 100.0);
        }
    }
    if is_json {
        println!("{}", json!(said));
    }
}
