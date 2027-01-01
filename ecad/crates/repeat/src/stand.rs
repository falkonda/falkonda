//! Which of the circuits that repeat stand alike: turned, mirrored or on the other side, but with each pad where
//! that of the first one comes to lie. Then the tracks of one fit the others.
//!
//! It goes by the places of the pads and not by their numbers, so a resistor that is turned round and has its nets
//! the other way counts as the same.

use crate::circuits;
use crate::wiring::{Circuit, Wiring};
use ecad_board::{Board, Footprint, Layer, NetId};
use ecad_geom::{Pt, Vec2};
use rayon::prelude::*;
use std::collections::{BTreeMap, HashMap, HashSet};

/// Pads this close to their place are in it, in nanometres.
const NEAR: f64 = 3_000.0;
/// Two parts that are closer say too little about how a circuit is turned.
const APART: f64 = 500_000.0;
/// From so many parts it is tried how the others lie.
const STARTS: usize = 4;
const OTHERS: usize = 8;
/// So many circuits are tried as the first one of those that stand alike.
const FIRSTS: usize = 6;
/// So much of a circuit has to stand alike.
const SHARE: (usize, usize) = (1, 2);

/// The way from one circuit to another: mirrored if so, then turned, then moved.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Way {
    /// The first and the second line of the matrix.
    turn: [f64; 4],
    from: Vec2,
    to: Vec2,
    /// What is on the front there is on the back here.
    pub swaps_sides: bool,
}

impl Way {
    pub const NONE: Way = Way { turn: [1.0, 0.0, 0.0, 1.0], from: Vec2 { x: 0.0, y: 0.0 }, to: Vec2 { x: 0.0, y: 0.0 }, swaps_sides: false };

    /// The one that takes two places to two others that are as far from each other.
    fn between(from: [Vec2; 2], to: [Vec2; 2], is_mirrored: bool, swaps_sides: bool) -> Way {
        let mut a = from[1] - from[0];
        if is_mirrored {
            a.x = -a.x;
        }
        let b = to[1] - to[0];
        let long = a.length() * b.length();
        Way::turned(a.x.mul_add(b.x, a.y * b.y) / long, a.cross(b) / long, from[0], to[0], is_mirrored, swaps_sides)
    }

    fn turned(cos: f64, sin: f64, from: Vec2, to: Vec2, is_mirrored: bool, swaps_sides: bool) -> Way {
        // Places are whole nanometres, so quarter turns come out a tiny bit off.
        const EXACT: f64 = 1e-6;
        let exact = |v: f64| if v.abs() < EXACT { 0.0 } else if (v.abs() - 1.0).abs() < EXACT * EXACT { v.signum() } else { v };
        let (cos, sin) = (exact(cos), exact(sin));
        let (cos, sin) = if sin == 0.0 { (cos.signum(), 0.0) } else if cos == 0.0 { (0.0, sin.signum()) } else { (cos, sin) };
        let x = if is_mirrored { -1.0 } else { 1.0 };
        Way { turn: [cos * x, -sin, sin * x, cos], from, to, swaps_sides }
    }

    pub fn is_mirrored(&self) -> bool {
        self.turn[0].mul_add(self.turn[3], -self.turn[1] * self.turn[2]) < 0.0
    }

    pub fn place(&self, p: Vec2) -> Vec2 {
        let ([a, b, c, d], p) = (self.turn, p - self.from);
        Vec2::new(a.mul_add(p.x, b * p.y), c.mul_add(p.x, d * p.y)) + self.to
    }

    pub fn point(&self, p: Pt) -> Pt {
        self.place(p.vec()).round()
    }

    pub fn back(&self) -> Way {
        // The matrix of a turn is its own inverse once its lines are its columns.
        let [a, b, c, d] = self.turn;
        Way { turn: [a, c, b, d], from: self.to, to: self.from, swaps_sides: self.swaps_sides }
    }

    /// This one, and then another.
    pub fn then(&self, o: &Way) -> Way {
        let ([a, b, c, d], [e, f, g, h]) = (self.turn, o.turn);
        let turn = [e.mul_add(a, f * c), e.mul_add(b, f * d), g.mul_add(a, h * c), g.mul_add(b, h * d)];
        Way { turn, from: self.from, to: o.place(self.to), swaps_sides: self.swaps_sides != o.swaps_sides }
    }

    /// In words, or nothing if it is only moved.
    pub fn words(&self) -> String {
        let mut out = Vec::new();
        if self.swaps_sides {
            out.push("on the other side".to_owned());
        }
        if self.is_mirrored() != self.swaps_sides {
            out.push("mirrored".to_owned());
        } else {
            let x = if self.is_mirrored() { -1.0 } else { 1.0 };
            let turn = -self.turn[2].atan2(self.turn[0] * x).to_degrees();
            let turn = turn.rem_euclid(360.0);
            if (0.05..359.95).contains(&turn) {
                out.push(format!("turned by {}°", (turn * 10.0).round() / 10.0));
            }
        }
        out.join(", ")
    }

    /// The layer that something comes to. Inner layers stay what they are, as planes do.
    pub fn layer(&self, l: Layer) -> Layer {
        match l {
            Layer::F_CU if self.swaps_sides => Layer::B_CU,
            Layer::B_CU if self.swaps_sides => Layer::F_CU,
            l => l,
        }
    }
}

/// One of several circuits that stand alike.
#[derive(Clone, Debug)]
pub struct Twin {
    pub name: String,
    /// The way from the first one.
    pub way: Way,
    /// Its parts in the order of the first one. `None` where one is missing or stands in another way.
    pub parts: Vec<Option<usize>>,
    /// Those that stand in another way, also in that order.
    pub others: Vec<usize>,
    /// For each net of the first one the net here.
    pub nets: HashMap<NetId, NetId>,
    /// Nets of the first one whose pads are on several nets here.
    pub other_wiring: Vec<NetId>,
}

impl Twin {
    pub fn all(&self) -> impl Iterator<Item = usize> {
        self.parts.iter().flatten().copied()
    }

    /// Another one of the same group, seen from this one.
    pub fn to(&self, board: &Board, other: &Twin) -> Twin {
        let circuit = |t: &Twin| Circuit { name: t.name.clone(), parts: t.parts.clone(), is_sheet: false };
        let mut out = twin(board, &circuit(self), &circuit(other), self.way.back().then(&other.way));
        out.others.extend(&other.others);
        out
    }
}

/// Circuits that stand alike, the first with the most in common with the others.
pub type Twins = Vec<Twin>;

/// The pad that lies where one of the other part comes to, for all of them. Nothing if one has none.
fn pads(way: &Way, from: &Footprint, to: &Footprint) -> Option<Vec<usize>> {
    if (from.side != to.side) != way.swaps_sides || from.pads.len() != to.pads.len() {
        return None;
    }
    let find = |k: usize| {
        let pad = &from.pads[k];
        let at = way.place(pad.position.vec());
        let is_there = |q: usize| (to.pads[q].position.vec() - at).length() <= NEAR;
        // Pads can lie on each other.
        let same = |q: &usize| is_there(*q) && to.pads[*q].number == pad.number;
        Some(k).filter(same).or_else(|| (0..to.pads.len()).find(same)).or_else(|| (0..to.pads.len()).find(|&q| is_there(q)))
    };
    // Most parts are somewhere else altogether.
    let count = from.pads.len();
    find(count.checked_sub(1)?)?;
    (0..count).map(find).collect()
}

/// How a circuit lies compared with another one, if enough of it lies like that: the way, and how many parts do.
fn way(board: &Board, from: &Circuit, to: &Circuit) -> Option<(usize, Way)> {
    let parts = |s: usize| Some((&board.footprints[from.parts[s]?], &board.footprints[to.parts[s]?]));
    let at = |f: &Footprint| f.transform.translate.vec();
    let mut slots: Vec<usize> = (0..from.parts.len()).filter(|&s| parts(s).is_some_and(|p| !p.0.pads.is_empty())).collect();
    slots.sort_by_key(|&s| (std::cmp::Reverse(parts(s).map_or(0, |p| p.0.pads.len())), s));
    let count = |way: &Way| slots.iter().filter_map(|&s| parts(s)).filter(|(f, t)| pads(way, f, t).is_some()).count();
    let mut best: Option<(usize, Way)> = None;
    let mut look = |way: Way| {
        let n = count(&way);
        if best.is_none_or(|b| n > b.0) {
            best = Some((n, way));
        }
        n == slots.len()
    };
    'all: for &s in slots.iter().take(STARTS) {
        let (f, t) = parts(s)?;
        let swaps = f.side != t.side;
        // As its largest parts are turned. On the other side they are drawn mirrored.
        let turned = if swaps { 180.0 - f.transform.rotate.0 } else { f.transform.rotate.0 };
        // Angles count against the clock, and y goes down.
        let (sin, cos) = (turned - t.transform.rotate.0).to_radians().sin_cos();
        if look(Way::turned(cos, sin, at(f), at(t), swaps, swaps)) {
            break 'all;
        }
        // Parts that look the same both ways may lie otherwise.
        let mut others: Vec<usize> = slots.iter().copied().filter(|&o| o != s).collect();
        let far = |o: usize| parts(o).map_or(0.0, |p| (at(p.0) - at(f)).length());
        others.sort_by(|&a, &b| far(b).total_cmp(&far(a)).then(a.cmp(&b)));
        for o in others.into_iter().take(OTHERS) {
            let Some((f2, t2)) = parts(o) else { continue };
            let (a, b) = ((at(f2) - at(f)).length(), (at(t2) - at(t)).length());
            if a < APART || (a - b).abs() > NEAR {
                continue;
            }
            for is_mirrored in [swaps, !swaps] {
                if look(Way::between([at(f), at(f2)], [at(t), at(t2)], is_mirrored, swaps)) {
                    break 'all;
                }
            }
        }
    }
    best.filter(|b| b.0 >= 2 && b.0 * SHARE.1 >= slots.len() * SHARE.0)
}

/// What is known about one that lies like another.
fn twin(board: &Board, from: &Circuit, to: &Circuit, way: Way) -> Twin {
    let mut out = Twin { name: to.name.clone(), way, parts: Vec::new(), others: Vec::new(), nets: HashMap::new(), other_wiring: Vec::new() };
    let mut nets: BTreeMap<NetId, HashSet<NetId>> = BTreeMap::new();
    for (f, t) in from.parts.iter().zip(&to.parts) {
        let found = f.zip(*t).and_then(|(f, t)| pads(&way, &board.footprints[f], &board.footprints[t]));
        if let (Some(f), Some(t), Some(pads)) = (f, t, &found) {
            for (pad, &q) in board.footprints[*f].pads.iter().zip(pads) {
                nets.entry(pad.net).or_default().insert(board.footprints[*t].pads[q].net);
            }
        }
        out.parts.push(t.filter(|_| found.is_some()));
        out.others.extend(t.filter(|_| found.is_none()));
    }
    for (net, there) in nets.into_iter().filter(|n| n.0 != NetId::NONE) {
        match there.into_iter().collect::<Vec<_>>()[..] {
            [one] if one != NetId::NONE => _ = out.nets.insert(net, one),
            _ => out.other_wiring.push(net),
        }
    }
    out
}

/// All circuits that repeat and stand alike. One that is a part of another one comes before it.
pub fn standing_alike(w: &Wiring) -> Vec<Twins> {
    let mut groups = circuits(w);
    let largest = |g: &Vec<Circuit>| g.iter().map(|c| c.all().count()).max().unwrap_or(0);
    groups.sort_by_key(largest);
    groups.par_iter().flat_map_iter(|group| of_group(w.board, group)).collect()
}

fn of_group(board: &Board, group: &[Circuit]) -> Vec<Twins> {
    let mut left: Vec<&Circuit> = group.iter().filter(|c| c.all().count() > 1).collect();
    let mut out = Vec::new();
    while left.len() > 1 {
        let look = |i: usize| -> Vec<Option<(usize, Way)>> { left.iter().map(|c| way(board, left[i], c)).collect() };
        let all: Vec<_> = (0..left.len().min(FIRSTS)).map(look).collect();
        let worth = |ways: &Vec<Option<(usize, Way)>>| ways.iter().flatten().map(|w| w.0).sum::<usize>();
        let Some((first, ways)) = all.into_iter().enumerate().max_by_key(|(i, ways)| (worth(ways), std::cmp::Reverse(*i))) else { break };
        let model = left[first];
        let mut twins = vec![twin(board, model, model, Way::NONE)];
        let is_other = |i: &usize| *i != first;
        twins.extend((0..left.len()).filter(is_other).filter_map(|i| Some(twin(board, model, left[i], ways[i]?.1))));
        if twins.len() == 1 {
            // Perhaps others are more alike.
            left.drain(..left.len().min(FIRSTS));
            continue;
        }
        let mut i = 0..;
        left.retain(|_| i.next().is_none_or(|i| i != first && ways[i].is_none()));
        out.push(twins);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64) -> Vec2 {
        Vec2::new(x * 1e6, y * 1e6)
    }

    #[test]
    fn ways_lead_there_and_back() {
        let from = [at(1.0, 2.0), at(4.0, 6.0)];
        for (to, is_mirrored, words) in [
            ([at(11.0, 2.0), at(14.0, 6.0)], false, ""),
            ([at(11.0, 2.0), at(8.0, 6.0)], true, "mirrored"),
            ([at(11.0, 2.0), at(8.0, -2.0)], false, "turned by 180°"),
            // Up on the screen is less.
            ([at(11.0, 2.0), at(15.0, -1.0)], false, "turned by 90°"),
        ] {
            let way = Way::between(from, to, is_mirrored, false);
            for (a, b) in from.into_iter().zip(to) {
                assert_eq!(way.place(a), b);
                assert_eq!(way.back().place(b), a);
                assert_eq!(way.then(&way.back()).place(a), a);
            }
            assert_eq!((way.is_mirrored(), way.words().as_str()), (is_mirrored, words));
        }
        let over = Way::between(from, [at(11.0, 2.0), at(8.0, 6.0)], true, true);
        assert_eq!((over.words().as_str(), over.layer(Layer::F_CU)), ("on the other side", Layer::B_CU));
    }
}
