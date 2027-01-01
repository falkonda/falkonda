//! `ecad backdrill`: ends of plated holes that harm fast signals, and drilling them out from outside.

use crate::{Outcome, track};
use ecad_backdrill::{LABEL, Plan, Verdict, Wish, clear, plan, put, stands};
use ecad_balance::title;
use ecad_board::Board;
use ecad_geom::{format_mm, parse_mm};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::process::ExitCode;

/// `ecad backdrill BOARD [NET...] [--speed GBIT] [--wider MM] [--apart MM] [--spare MM] [--all] [--none] [--write]`
pub fn run(file: &str, words: &[&str]) -> Outcome {
    let mut wish = Wish::default();
    let (mut write, mut out, mut none, mut named) = (false, file, false, Vec::new());
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        let mut value = || words.next().ok_or(format!("expected something after {word}"));
        let mm = |w: &str| parse_mm(w).filter(|l| *l > 0).ok_or(format!("{w} is no length in mm"));
        match word {
            "--write" => write = true,
            "-o" => (out, write) = (value()?, true),
            "--none" => none = true,
            "--all" => wish.only_gains = false,
            "--speed" => {
                let speed = value()?.parse::<f64>().ok().filter(|v| *v > 0.0);
                wish.speed = Some(speed.ok_or("--speed needs a number, in Gbit/s")? * 1e9);
            }
            "--wider" => wish.wider = mm(value()?)?,
            "--apart" => wish.apart = mm(value()?)?,
            "--spare" => wish.spare = mm(value()?)?,
            _ if word.starts_with("--") => return Err(format!("what is {word}?").into()),
            net => named.push(net),
        }
    }
    let mut board = Board::open(Path::new(file)).map_err(|e| format!("{file}: {e}"))?;
    if none {
        let mut gone = 0;
        board.edit(LABEL, |e| clear(e).map(|n| gone = n))?;
        println!("{gone} holes are no longer drilled back");
        return if write && gone > 0 { track::save(&mut board, out) } else { Ok(ExitCode::SUCCESS) };
    }
    if !named.is_empty() {
        let nets: HashSet<String> = board.nets.iter().filter(|n| named.iter().any(|p| n.contains(p))).cloned().collect();
        if nets.is_empty() {
            return Err(format!("there is no net called {}", named.join(" or ")).into());
        }
        wish.nets = Some(nets);
    }
    let found = plan(&board, &wish);
    tell(&board, &found);
    if !write || found.drilled().next().is_none() {
        return Ok(ExitCode::SUCCESS);
    }
    if found.raises {
        println!("The file becomes one of KiCad 10. Older ones don't know holes that are drilled back");
    }
    board.edit(LABEL, |e| put(e, &found))?;
    track::save(&mut board, out)
}

fn tell(board: &Board, plan: &Plan) {
    if plan.now > 0 {
        println!("{} holes are drilled back already, which this would replace", plan.now);
    }
    if plan.stubs.is_empty() {
        println!("no hole of a fast signal goes on beyond its last layer");
        return;
    }
    let layer = |l| title(board, l);
    for (from, to, size, count) in plan.runs() {
        println!("{count} holes drilled from {} to {}, {} mm wide", layer(from), layer(to), format_mm(size));
    }
    // One line for each net, with its worst.
    let mut nets: BTreeMap<&str, Vec<_>> = BTreeMap::new();
    for s in &plan.stubs {
        nets.entry(&board.nets[s.net.0 as usize]).or_default().push(s);
    }
    let mut short = 0;
    for (net, stubs) in nets {
        let all: Vec<_> = stubs.iter().filter(|s| s.verdict != Verdict::Short).collect();
        if all.is_empty() {
            short += 1;
            continue;
        }
        let limit = match stubs[0].speed {
            Some(s) => format!("at {:.1} Gbit/s it stands {} mm", s / 1e9, mm(stands(s))),
            None => "its speed is not known".to_owned(),
        };
        println!("{net}: {limit}");
        for s in all {
            let what = match &s.verdict {
                Verdict::NoRoom(l, what) => format!("stays, as {} is in the way on {}", what.english(), layer(*l)),
                Verdict::Pair(other) => format!("stays, as its pair {other} has no room for the drill there"),
                Verdict::NoGain(now, then) => {
                    format!("stays, as the receiver would see {:.0} mV instead of {:.0}", 1e3 * then, 1e3 * now)
                }
                Verdict::NoDepth => format!("stays, as no layer beyond {} is far enough for a drill to stop", layer(s.keep)),
                _ => format!("{} mm at most after drilling to {}", mm(s.rest), layer(s.to)),
            };
            println!("  {},{}  {} mm beyond {}: {what}", format_mm(s.at.x), format_mm(s.at.y), mm(s.long), layer(s.keep));
        }
    }
    if short > 0 {
        println!("{short} more fast nets don't mind the ends of their holes");
    }
}

fn mm(l: i32) -> String {
    format!("{:.2}", f64::from(l) / 1e6)
}
