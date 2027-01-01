//! Short ways from chips to their capacitors.
//!
//! The current that a chip suddenly wants comes out of the capacitor beside it, however the two are joined. Each may well
//! have its own way to the supply, and then that current goes all around: on one board a regulator got it from 48 mm away,
//! with its capacitor 1.7 mm beside it. Such two get a track of their own.

use crate::task::{Pin, Task};
use crate::tidy::{Tidy, elbows};
use crate::world::Piece;
use ecad_board::{Board, NetId};
use ecad_geom::{MM, Vec2};
use ecad_roles::{Bond, BondKind, Kind, NetKind, PadRef, Roles};
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap, HashMap, HashSet};

/// Capacitors further away do their work badly anyway.
const FAR: f64 = 12.0 * MM as f64;
/// A way is a detour if it is longer than this many times the straight one, and by so much more in millimetres.
const TIMES: f64 = 1.5;
const MORE: f64 = 2.0;

/// The pads of chips with those of their capacitors on the same supply: each capacitor with the pin that it is for, and for each
/// supply of a chip the nearest one, even if that is for another chip.
pub fn find(board: &Board, roles: &Roles) -> Vec<[PadRef; 2]> {
    use BondKind::{Bulk, Decoupling, HotLoop};
    let pad = |r: PadRef| &board.footprints[r.part as usize].pads[r.pad as usize];
    let far = |p: &[PadRef; 2]| pad(p[0]).position.distance(pad(p[1]).position);
    let is_loop = |b: &&Bond| matches!(b.kind, Decoupling | HotLoop | Bulk);
    let bonds = roles.bonds.iter().filter(is_loop).map(|b| [b.to, b.from]).filter(|p| pad(p[0]).net == pad(p[1]).net);
    let kind = |r: PadRef| roles.parts[r.part as usize].kind;
    let to_ground = |r: PadRef| {
        let pads = &board.footprints[r.part as usize].pads;
        kind(r) == Kind::Capacitor && pads.len() == 2 && roles.kind(pads[1 - r.pad as usize].net) == NetKind::Ground
    };
    let supplies = roles.nets.iter().enumerate().filter(|(i, _)| roles.kind(NetId(*i as u32)) == NetKind::Supply);
    let nearest = supplies.flat_map(|(_, net)| {
        let capacitors: Vec<PadRef> = net.pads.iter().copied().filter(|&r| to_ground(r)).collect();
        let mut best: BTreeMap<u32, [PadRef; 2]> = BTreeMap::new();
        for &pin in net.pads.iter().filter(|&&r| kind(r).is_chip()) {
            for two in capacitors.iter().map(|&c| [pin, c]) {
                best.entry(pin.part).and_modify(|b| if far(&two) < far(b) { *b = two }).or_insert(two);
            }
        }
        best.into_values()
    });
    let mut all: Vec<[PadRef; 2]> = bonds.chain(nearest).filter(|p| far(p) <= FAR).collect();
    all.sort_unstable();
    all.dedup();
    all
}

/// Tracks for those that are joined by a detour on a board whose areas are filled.
pub fn shortcuts(task: &Task, board: &Board, tidy: &Tidy<'_>) -> Vec<Piece> {
    let mut nets: BTreeMap<NetId, Vec<[PadRef; 2]>> = BTreeMap::new();
    let pad = |r: PadRef| &board.footprints[r.part as usize].pads[r.pad as usize];
    for &two in &task.loops {
        nets.entry(pad(two[0]).net).or_default().push(two);
    }
    let of_net = |(&net, pairs): (&NetId, &Vec<[PadRef; 2]>)| {
        let pads: Vec<PadRef> = pairs.iter().flatten().copied().collect();
        let ways = ecad_ways::Ways::of(board, net, &pads);
        let is_detour = |p: &&[PadRef; 2]| {
            let straight = pad(p[0]).position.distance(pad(p[1]).position) / f64::from(MM);
            ways.between(&p[..1], &p[1..])[0].is_none_or(|way| way > TIMES * straight + MORE)
        };
        pairs.iter().filter(is_detour).flat_map(|&p| shortcut(task, tidy, p.map(|r| pad(r).node))).collect::<Vec<_>>()
    };
    nets.par_iter().map(of_net).collect::<Vec<_>>().into_iter().flatten().collect()
}

/// The widest track between two pads that fits: straight, with one corner, or around what is there.
fn shortcut(task: &Task, tidy: &Tidy<'_>, nodes: [ecad_sexpr::NodeId; 2]) -> Vec<Piece> {
    let pin = |node| task.pins.iter().find(|p| p.node == Some(node));
    let [Some(a), Some(b)] = nodes.map(pin) else { return Vec::new() };
    let net = &task.nets[a.net as usize];
    // Nobody asked for tracks of nets without pins.
    if net.pins.is_empty() {
        return Vec::new();
    }
    let on = |p: &Pin, l: usize| p.on(l).is_some();
    for l in (0..task.layers.len()).filter(|&l| net.barred >> l & 1 == 0 && on(a, l) && on(b, l)) {
        let thin = net.neck[l];
        let wide = net.width[l].min(a.width).min(b.width).max(thin);
        for width in [wide, (wide + thin) / 2.0, thin] {
            let piece = |from: Vec2, to: Vec2| Piece { net: a.net, layers: 1 << l, a: from, b: to, half: width / 2.0, drill: 0.0 };
            let ways = [vec![a.center, b.center]].into_iter().chain(elbows(a.center, b.center).map(|c| vec![a.center, c, b.center]));
            let mut pieces = ways.map(|way| way.windows(2).filter(|w| w[0] != w[1]).map(|w| piece(w[0], w[1])).collect::<Vec<_>>());
            let fits = |a: Vec2, b: Vec2| tidy.world.fits(&piece(a, b));
            if let Some(found) = pieces.find(|all| all.iter().all(|p| tidy.world.fits(p))) {
                return found;
            }
            if let Some(way) = around(a.center, b.center, &fits) {
                return way.windows(2).map(|w| piece(w[0], w[1])).collect();
            }
        }
    }
    Vec::new()
}

/// The shortest way on a fine grid if it is no detour itself, pulled tight.
fn around(a: Vec2, b: Vec2, fits: &impl Fn(Vec2, Vec2) -> bool) -> Option<Vec<Vec2>> {
    const STEP: f64 = 0.15 * MM as f64;
    let straight = (b - a).length();
    let most = TIMES * straight + MORE * f64::from(MM);
    let at = |(x, y): (i32, i32)| (a + Vec2::new(f64::from(x) * STEP, f64::from(y) * STEP)).round().vec();
    let mut open = BinaryHeap::from([(Reverse(straight as u64), (0, 0))]);
    let mut best: HashMap<(i32, i32), (f64, (i32, i32))> = HashMap::from([((0, 0), (0.0, (0, 0)))]);
    let mut done: HashSet<(i32, i32)> = HashSet::new();
    while let Some((_, here)) = open.pop() {
        if !done.insert(here) {
            continue;
        }
        let so_far = best[&here].0;
        let last = elbows(at(here), b).into_iter().find(|&c| (b - at(here)).length() < 4.0 * STEP && fits(at(here), c) && fits(c, b));
        if let Some(corner) = last {
            let mut way = vec![b, corner, at(here)];
            let mut p = here;
            while best[&p].1 != p {
                p = best[&p].1;
                way.push(at(p));
            }
            way.reverse();
            return Some(tight(&way, fits));
        }
        for (dx, dy) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))).filter(|&d| d != (0, 0)) {
            let next = (here.0 + dx, here.1 + dy);
            let long = so_far + f64::from(dx * dx + dy * dy).sqrt() * STEP;
            let whole = long + (b - at(next)).length();
            let is_better = whole <= most && best.get(&next).is_none_or(|o| long < o.0 - 1.0);
            if is_better && !done.contains(&next) && fits(at(here), at(next)) {
                best.insert(next, (long, here));
                open.push((Reverse(whole as u64), next));
            }
        }
    }
    None
}

/// The same way with as few corners as fit.
fn tight(way: &[Vec2], fits: &impl Fn(Vec2, Vec2) -> bool) -> Vec<Vec2> {
    let mut out = vec![way[0]];
    let mut i = 0;
    while i + 1 < way.len() {
        let from = way[i];
        let straight = |j: usize| elbows(from, way[j]).into_iter().find(|&c| fits(from, c) && fits(c, way[j])).map(|c| (j, c));
        let (j, corner) = (i + 2..way.len()).rev().find_map(straight).unwrap_or((i + 1, way[i + 1]));
        out.extend([corner, way[j]]);
        i = j;
    }
    out.dedup();
    out
}
