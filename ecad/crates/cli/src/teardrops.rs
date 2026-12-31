//! `ecad teardrops`: where tracks get wider towards pads and vias.

use ecad_board::Board;
use ecad_geom::parse_mm;
use ecad_rules::Settings;
use ecad_sexpr::NodeId;
use ecad_teardrop::are_made;
use ecad_teardrop::switch::{Kinds, Shape, Switch, counts, switch};
use std::collections::HashSet;
use std::path::Path;
use std::process::ExitCode;

const LABEL: &str = "Teardrops";

/// `ecad teardrops BOARD [on|off [PART|PART.PAD|NET...]] [options]`
pub fn run(file: &str, words: &[&str]) -> crate::Outcome {
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    let on = match words.first() {
        None => {
            tell(&board);
            return Ok(ExitCode::SUCCESS);
        }
        Some(&"on") => true,
        Some(&"off") => false,
        Some(other) => return Err(format!("teardrops go on or off, not {other}").into()),
    };
    let (mut out, mut kinds, mut shape) = (file, None, Shape::default());
    let mut only = HashSet::new();
    let mut words = words[1..].iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        match word {
            "-o" => out = value()?,
            "--only" => {
                let all = kinds.get_or_insert(Kinds { pads: false, vias: false, track_ends: false });
                for kind in value()?.split(',') {
                    match kind {
                        "pads" => all.pads = true,
                        "vias" => all.vias = true,
                        "tracks" => all.track_ends = true,
                        _ => return Err(format!("teardrops are at pads, vias or tracks, not at {kind}").into()),
                    }
                }
            }
            "--curved" => shape.curved = Some(true),
            "--straight" => shape.curved = Some(false),
            "--length" => shape.length = Some(part(value()?)?),
            "--width" => shape.width = Some(part(value()?)?),
            "--longest" => shape.longest = Some(limit(value()?)?),
            "--widest" => shape.widest = Some(limit(value()?)?),
            _ if word.starts_with('-') => return Err(format!("what is {word}?").into()),
            _ => only.extend(named(&board, word)?),
        }
    }
    let kinds = kinds.unwrap_or(Kinds::ALL);
    let only = (!only.is_empty()).then_some(only);
    if only.is_some() && !kinds.pads && !kinds.vias {
        return Err("teardrops between tracks go on and off for the whole board only".into());
    }
    let done = switch(&mut board, &Switch { on, kinds, shape, only }, LABEL)?;
    let new = ecad_fill::refill(board.clone());
    board.edit_along(LABEL, |e| new.store(e))?;
    crate::files::save(&board, out)?;
    ecad_finish::keep_sizes(&board, Path::new(out))?;
    println!("{} for {} pads and {} vias", if on { "On" } else { "Off" }, done.pads, done.vias);
    if done.replaced > 0 {
        println!("{} teardrops of an older program made place for new ones", done.replaced);
    }
    tell(&board);
    Ok(ExitCode::SUCCESS)
}

fn part(word: &str) -> Result<f64, String> {
    let number = word.trim_end_matches('%').parse().ok().filter(|p: &f64| (1.0..=1000.0).contains(p));
    number.map(|p| p / 100.0).ok_or(format!("{word} is no part of the size in %"))
}

fn limit(word: &str) -> Result<ecad_geom::Nm, String> {
    parse_mm(word).filter(|l| *l >= 0).ok_or(format!("{word} is no length in mm; 0 is no limit"))
}

/// A part, one of its pads, or all pads and vias of a net.
fn named(board: &Board, name: &str) -> Result<Vec<NodeId>, String> {
    let part = |name: &str| board.footprints.iter().find(|f| f.reference() == name);
    if let Some(f) = part(name) {
        return Ok(vec![f.node]);
    }
    if let Some((f, pad)) = name.split_once('.').and_then(|(f, pad)| Some((part(f)?, pad))) {
        let pads: Vec<NodeId> = f.pads.iter().filter(|p| p.number == pad).map(|p| p.node).collect();
        return if pads.is_empty() { Err(format!("{} has no pad {pad}", f.reference())) } else { Ok(pads) };
    }
    let is_it = |n: &&String| *n == name || n.rsplit('/').next() == Some(name);
    let is_net = |i: u32| board.nets.get(i as usize).is_some_and(|n| is_it(&n));
    if name.is_empty() || !board.nets.iter().any(|n| is_it(&n)) {
        return Err(format!("there is no part, pad or net {name} on the board"));
    }
    let pads = board.footprints.iter().flat_map(|f| &f.pads).filter(|p| is_net(p.net.0)).map(|p| p.node);
    Ok(pads.chain(board.vias.iter().filter(|v| is_net(v.net.0)).map(|v| v.node)).collect())
}

fn tell(board: &Board) {
    let drops = board.zones.iter().filter(|z| z.teardrop.is_some() && z.layers.iter().any(|l| l.is_copper())).count();
    if !are_made(board) {
        println!("{drops} teardrops, drawn by an older program. `on` replaces them");
        return;
    }
    let all = counts(board);
    let ends = if Settings::of(board).teardrops.track_ends.enabled { "on" } else { "off" };
    let [[pads, of_pads], [vias, of_vias]] = [all.pads, all.vias];
    println!("{drops} teardrops. On for {pads} of {of_pads} pads and {vias} of {of_vias} vias; where tracks get wider: {ends}");
}
