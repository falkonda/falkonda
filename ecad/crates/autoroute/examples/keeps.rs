//! Holds the tracks and vias that a board has against the distances that the router would keep there: BOARD. If the engineers did
//! not keep them either, a rule is wrong or was read wrong, and no router can finish the board with it. With a second word, the
//! first nets of each kind that has it in its name.
use ecad_autoroute::{strip, task::Task, world::{Piece, World}};
use ecad_board::Board;
use ecad_rules::Rules;
use ecad_shape::Places;
use rayon::prelude::*;
use std::collections::BTreeMap;

fn main() {
    let path = std::env::args().nth(1).expect("BOARD");
    let board = Board::open(path.as_ref()).unwrap();
    let mut bare = board.clone();
    strip(&mut bare).unwrap();
    let places = Places::new(&bare);
    let rules = Rules::load(&bare, &places);
    let task = Task::new(&bare, &rules, &places);
    let number = |l: ecad_board::Layer| task.layers.iter().position(|&o| o == l);
    // By their numbers, as they are in the log.
    let numbers: Vec<usize> = std::env::args().skip(2).filter_map(|n| n.parse().ok()).collect();
    for &n in &numbers {
        let pins = task.nets[n].pins.iter().map(|&p| &task.pins[p as usize]);
        let at = pins.map(|p| format!("{:.2} {:.2} on {:b}", p.center.x / 1e6, p.center.y / 1e6, p.copper.iter().fold(0, |all, c| all | c.0))).collect::<Vec<_>>();
        println!("{n}: {} {:?}, pins {}", board.nets[n], task.classes[task.nets[n].class].name, at.join("; "));
    }
    if let Some(only) = std::env::args().nth(2).filter(|n| board.nets.iter().any(|b| b == n)) {
        let n = &task.nets[board.nets.iter().position(|b| *b == only).unwrap()];
        let of = task.pairs.iter().find(|p| p.nets.iter().any(|&o| board.nets[o as usize] == only));
        return println!("{:?}\n{:?}\n{of:?}\nbarred {:b}, whole {:b}, alone {:b}, dear {:?}, prices {:?}", task.classes[n.class].name, n.partner, n.barred, n.whole, n.alone, n.dear, task.prices);
    }
    let mut world = World::new(&task);
    let mut all: Vec<Piece> = Vec::new();
    for t in board.tracks.iter().filter(|t| t.net.0 != 0) {
        let Some(layer) = number(t.layer) else { continue };
        let line = t.mid.map_or(vec![t.start, t.end], |mid| std::iter::once(t.start).chain(ecad_geom::Arc { start: t.start, mid, end: t.end }.points(2_000.0)).collect());
        all.extend(line.windows(2).map(|l| Piece { net: t.net.0, layers: 1 << layer, a: l[0].vec(), b: l[1].vec(), half: f64::from(t.width) / 2.0, drill: 0.0 }));
    }
    for v in board.vias.iter().filter(|v| v.net.0 != 0) {
        let (Some(top), Some(bottom)) = (number(v.top), number(v.bottom)) else { continue };
        let layers = (top..=bottom).fold(0, |m, l| m | 1 << l);
        all.push(Piece { net: v.net.0, layers, a: v.position.vec(), b: v.position.vec(), half: f64::from(v.largest_size()) / 2.0, drill: f64::from(v.drill) });
    }
    let handles: Vec<_> = all.iter().map(|p| world.add(*p)).collect();
    // What is missing, in micrometres.
    const STEPS: [f64; 5] = [1.0, 10.0, 50.0, 100.0, 1e9];
    let look = |(p, &h): (&Piece, &u32)| (world.missing_but(p, true, Some(h)) / 1e3, world.say_beside(p, Some(h)));
    let found: Vec<(f64, String)> = all.par_iter().zip(&handles).map(look).collect();
    let only = std::env::args().nth(2);
    let mut nets: BTreeMap<String, (usize, f64, f64, (f64, f64))> = BTreeMap::new();
    let mut of: BTreeMap<(String, String), ([usize; 5], f64, usize)> = BTreeMap::new();
    for &n in &numbers {
        for (p, (missing, beside)) in all.iter().zip(&found).filter(|(p, _)| p.net as usize == n) {
            let kind = if p.drill > 0.0 { format!("via {:.3}/{:.3}", 2e-6 * p.half, p.drill / 1e6) } else { format!("track {:.3}", 2e-6 * p.half) };
            let beside = if *missing > STEPS[0] { beside.as_str() } else { "" };
            println!("{n} {kind} on {:b}: {:.3} {:.3} to {:.3} {:.3}, {missing:.0} um missing {beside}", p.layers, p.a.x / 1e6, p.a.y / 1e6, p.b.x / 1e6, p.b.y / 1e6);
        }
    }
    if !numbers.is_empty() {
        return;
    }
    let class = |net: u32| task.classes[task.nets[net as usize].class].name.clone();
    for (p, (missing, beside)) in all.iter().zip(&found) {
        let what = match beside.split_once("net: ").or_else(|| beside.split_once("of net ")).map(|r| r.1.split(|c: char| !c.is_ascii_digit()).next().unwrap_or("").parse::<u32>()) {
            _ if *missing <= STEPS[0] => "kept".to_string(),
            Some(Ok(net)) => format!("{} {}", if beside.starts_with("a thing") { "pad or edge of" } else if beside.contains("drill: 0.0") { "track of" } else { "via of" }, if net == 0 { "nobody".into() } else { class(net) }),
            _ => beside.split(',').next().unwrap_or("").chars().take(20).collect(),
        };
        if let Some(only) = &only && *missing > STEPS[0] && format!("{} | {what}", class(p.net)).contains(only.as_str()) {
            let other = beside.split_once("net: ").map_or("", |r| r.1).split(',').next().unwrap_or("").parse::<usize>().map_or(beside.clone(), |n| board.nets[n].clone());
            let row = nets.entry(format!("{} | {other} on {}", board.nets[p.net as usize], p.layers.trailing_zeros())).or_default();
            row.0 += 1;
            row.1 += (p.b - p.a).length() / 1e6;
            row.2 = row.2.max(*missing);
            row.3 = (p.a.x / 1e6, p.a.y / 1e6);
        }
        let row = of.entry((format!("{} {}", if p.drill > 0.0 { "via" } else { "track" }, class(p.net)), what)).or_default();
        row.0[STEPS.iter().position(|s| *missing <= *s).unwrap_or(4)] += 1;
        row.1 += (p.b - p.a).length() / 1e6;
        row.2 = p.layers.trailing_zeros() as usize;
    }
    let mut nets: Vec<_> = nets.into_iter().collect();
    nets.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
    nets.iter().take(60).for_each(|(n, r)| println!("{n}: {} pieces, {:.1} mm, {:.0} um missing, at {:.2}, {:.2}", r.0, r.1, r.2, r.3.0, r.3.1));
    println!("pieces with nothing, up to 10, 50, 100 um, and more missing; millimetres of track; a layer");
    let mut rows: Vec<_> = of.into_iter().collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.1.0[1..].iter().sum::<usize>()));
    rows.iter().for_each(|((own, other), (counts, long, layer))| println!("{counts:?} {long:.0} mm, {layer}: {own} | {other}"));
}
