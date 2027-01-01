//! A supply comes to the board with its layout: everything is joined, and the loop that is switched is short.

use ecad_blocks::Layouts;
use ecad_blocks::ready::{AREA, Supply, add, offer_with};
use ecad_board::{BLANK, Board, Footprint, Pad};
use ecad_library::Libraries;
use ecad_schematic::{Audience, Design, Nets, Page};
use ecad_bench::{Bench, Settings, Work};
use ecad_geom::Rect;
use ecad_intent::Intent;
use ecad_roles::Roles;
use ecad_rules::{NoShapes, Rules};
use rayon::prelude::*;
use std::path::Path;

fn laid(chip: &str, input: f64, output: f64, current: f64) -> Board {
    let offer = offer_with(Supply { input: (input, input), output, current, ambient: 40.0 }, chip).unwrap();
    let mut design = Design::new(Path::new("none/a.kicad_sch"), Page::parse(ecad_schematic::BLANK).unwrap());
    add(&mut design, 0, &offer.ready, None).unwrap();
    let mut board = Board::parse(BLANK).unwrap();
    let components = design.components(&Nets::new(&design), Audience::Board);
    let libraries = Libraries::for_project(Path::new("none"));
    let done = ecad_update::apply(&mut board, &components, &design.variants(), &libraries, &ecad_update::Options::default()).unwrap();
    let new = done.added.iter().copied().collect();
    let fresh = Layouts::of(&design, Path::new("none/a.kicad_pcb"), None).lay_out(&mut board, &new, ecad_repeat::Wish::Beside).unwrap();
    assert_eq!(fresh.len(), 1, "{chip}");
    assert!(fresh[0].open.is_empty(), "{chip}: {:?}", fresh[0].open);
    let poured = ecad_fill::refill(board.clone());
    board.edit("Fill zones", |e| poured.store(e)).unwrap();
    board
}

fn open(board: &Board) -> usize {
    let nets = ecad_connect::anchors(board, 5_000, None);
    nets.values().map(|all| ecad_connect::missing(&all.iter().map(|a| a.place()).collect::<Vec<_>>()).len()).sum()
}

/// Millimetres between the copper of the closest pads of these two parts that share a net.
fn between(a: &Footprint, b: &Footprint, net: &dyn Fn(&Pad) -> bool) -> f64 {
    let copper = |f: &Footprint, p: &Pad| ecad_shape::item::pad_copper(p, p.stack.on(f.side), 5_000).iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds()));
    let gap = |r: Rect, s: Rect| {
        let (x, y) = ((s.min.x - r.max.x).max(r.min.x - s.max.x).max(0), (s.min.y - r.max.y).max(r.min.y - s.max.y).max(0));
        (x as f64).hypot(y as f64) / 1e6
    };
    let pairs = a.pads.iter().filter(|p| net(p)).flat_map(|p| b.pads.iter().filter(move |q| q.net == p.net).map(move |q| gap(copper(a, p), copper(b, q))));
    pairs.fold(f64::MAX, f64::min)
}

#[test]
fn supplies_are_laid_as_their_makers_want() {
    let all = [("AP63203WU", 12.0, 3.3, 1.0), ("SGM61137A", 12.0, 3.3, 3.0), ("SGM61430", 12.0, 5.0, 3.0), ("SGM61630A", 12.0, 5.0, 3.0), ("SGM66051-ADJ", 3.6, 5.0, 1.0), ("AP2112K-3.3", 5.0, 3.3, 0.3), ("SGM61060", 5.0, 1.2, 6.0), ("SGM61162", 12.0, 3.3, 4.0), ("SGM62112-ADJ", 3.6, 3.3, 0.8)];
    for (chip, input, output, current) in all {
        let board = laid(chip, input, output, current);
        assert_eq!(open(&board), 0, "{chip}");
        assert!(board.zones.iter().all(|z| z.name == AREA) && board.zones.len() >= 3, "{chip}");
        let body = board.footprints.iter().find(|f| f.value() == chip).unwrap();
        // The capacitor in the loop is the closest one at both ends together. With a diode the loop closes there.
        let diode = board.footprints.iter().find(|f| f.reference().starts_with('D'));
        let shares = |f: &Footprint| {
            let to = |other: &Footprint, q: &Pad| between(f, other, &|p| p.net == q.net);
            let ends: Vec<f64> = f.pads.iter().map(|q| to(body, q).min(diode.map_or(f64::MAX, |d| to(d, q)))).collect();
            ends.iter().copied().fold(0.0, f64::max)
        };
        let is_grounded = |f: &&Footprint| f.pads.iter().any(|p| board.nets[p.net.0 as usize] == "GND");
        let capacitors = board.footprints.iter().filter(|f| f.reference().starts_with('C')).filter(is_grounded);
        let nearest = capacitors.map(shares).fold(f64::MAX, f64::min);
        println!("{chip}: both ends of the closest capacitor are {nearest:.1} mm or less from the pins of the switches, copper to copper");
        assert!(nearest < 4.0, "{chip}: {nearest}");
        // No part lies on another.
        for (i, a) in board.footprints.iter().enumerate() {
            for b in &board.footprints[i + 1..] {
                let (r, s) = (ecad_repeat::extent(a), ecad_repeat::extent(b));
                let is_apart = r.max.x <= s.min.x || s.max.x <= r.min.x || r.max.y <= s.min.y || s.max.y <= r.min.y;
                assert!(is_apart, "{chip}: {} and {}", a.reference(), b.reference());
            }
        }
    }
}

/// Each of those in `references.rs`, on its board, plugged in with its whole load: the output comes up, stays up, goes
/// hardly over, and rests at what was asked for.
#[test]
fn all_start_up() {
    let all = [
        ("SGM61137A", 12.0, 3.3, 3.0),
        ("SGM61137A", 12.0, 5.0, 3.0),
        ("SGM61032A", 5.0, 1.8, 3.0),
        ("SGM61032A", 5.0, 3.3, 3.0),
        ("SGM61430", 12.0, 5.0, 3.0),
        ("SGM61410", 24.0, 5.0, 0.6),
        ("SGM61410", 18.0, 12.0, 0.6),
        ("SGM61630A", 12.0, 5.0, 3.0),
        ("SGM6603-ADJ", 2.4, 3.3, 0.1),
        ("SGM66051-ADJ", 3.6, 5.0, 0.5),
        ("SGM61060", 5.0, 1.2, 6.0),
        ("SGM61162", 12.0, 3.3, 6.0),
        ("SGM62112-ADJ", 4.2, 3.3, 0.5),
    ];
    let lines: Vec<(String, bool)> = all
        .par_iter()
        .map(|&(chip, input, output, current)| {
            let board = laid(chip, input, output, current);
            let net = |end: &str| {
                // The output goes by the name of its voltage once the supply stands on a page.
                let is_it = |n: &str| n.rsplit('/').next() == Some(end) || end == "VOUT" && n.starts_with('+');
                let at = board.nets.iter().position(|n| is_it(n));
                ecad_board::NetId(at.unwrap_or_else(|| panic!("{end} in {:?}", board.nets)) as u32)
            };
            let (from, to) = (net("VIN"), net("VOUT"));
            let roles = Roles::of(&board);
            let intent = Intent::of(&board, &roles, &Rules::load(&board, &NoShapes));
            let settings = Settings { volts: vec![(from, input)], loads: vec![(to, current)], ..Settings::default() };
            let bench = Bench::new(&board, &roles, &intent, &settings);
            let story = bench.story(&bench.run(Work::Normal).unwrap(), &bench.run(Work::Most).unwrap()).unwrap();
            let Some(course) = story.courses.iter().find(|c| c.net == to) else { return (format!("{chip}: no course of the output"), false) };
            let is_well = course.up.is_some() && (course.rest / output - 1.0).abs() < 0.03 && course.peak < 1.05 * course.rest && course.sag > 0.95 * output;
            let up = course.up.map_or("never".into(), |s| format!("after {:.2} ms", 1e3 * s));
            (format!("{chip}, {input} V to {output} V at {current} A: up {up}, rests at {:.3} V, highest {:.3} V, lowest under load {:.3} V", course.rest, course.peak, course.dip), is_well)
        })
        .collect();
    lines.iter().for_each(|(line, is_well)| println!("{}{line}", if *is_well { "" } else { "BAD " }));
    assert!(lines.iter().all(|l| l.1));
}
