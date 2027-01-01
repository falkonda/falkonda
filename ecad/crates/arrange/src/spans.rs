//! Connections that a rule of the board allows only so much track, such as the commands of a processor to its
//! memory. Tracks can be made longer after routing, but never shorter than the way from pin to pin, so the
//! parts have to stand near enough, and in the order that the rules name them in.

use crate::problem::Part;
use crate::through::{Through, Way};
use ecad_board::{Board, NetId, Pad};
use ecad_geom::{MM, Pt};
use ecad_rules::{Item, Kind, Rules, Severity, Shapes, matches_ignoring_case as matches};
use std::collections::{BTreeMap, HashMap};

/// How much longer a track gets than the shortest way between two pins with corners of 45 degrees, among many
/// others, and how much more for its way down to an inner layer and up again, in millimetres.
const DETOUR: f64 = 1.2;
const DOWN_AND_UP: f64 = 1.5;
/// What a millimetre beyond that costs, in millimetres of track, and how many of them do. From there on it is
/// one, as for any other track: else a search that begins with parts anywhere knows nothing but these rules, and
/// ends worse (one start of vme-wren: 124 instead of 98 m).
const TOO_FAR: f64 = 4.0;
const STEEP: f64 = 8.0;
/// All connections with rules between two parts pull at least like so many tracks, or a few of them would lose against the other
/// wires of a part.
const AT_LEAST: f64 = 12.0;
/// What a millimetre costs that a track gets too short and has to go to and fro for. It is there either way, so to be nearer
/// gains nothing, and takes the room beside the chips.
const TOO_NEAR: f64 = 3.0;
/// What it costs for each millimetre that a part is nearer to the first one of its line than the one before it.
const OUT_OF_LINE: f64 = 2.0;
/// Nets with more pins than this have no two ends that a rule for the whole net could mean.
const MANY: usize = 8;
/// How long a signal takes for a millimetre, in picoseconds.
const DELAY: f64 = 6.7;

/// Two pins, as places in [`Part::pads`], and how much track there has to be and may be between them, in millimetres.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span {
    pub pins: [u32; 2],
    pub least: f64,
    pub most: f64,
}

/// How long a track with corners of 45 degrees is at least, in millimetres.
pub(crate) fn way(a: Pt, b: Pt) -> f64 {
    let (x, y) = ((f64::from(a.x) - f64::from(b.x)).abs(), (f64::from(a.y) - f64::from(b.y)).abs());
    (x.max(y) + (std::f64::consts::SQRT_2 - 1.0) * x.min(y)) / f64::from(MM)
}

impl Span {
    /// What it costs with the two pins there. `count` is how many of these there are between the same two parts.
    pub(crate) fn cost(&self, a: Pt, b: Pt, count: usize) -> f64 {
        let length = way(a, b) * DETOUR + DOWN_AND_UP;
        let far = (length - self.most).max(0.0);
        let all = (AT_LEAST / count as f64).max(1.0);
        all * far + (TOO_FAR - all).max(0.0) * far.min(STEEP) + TOO_NEAR * (self.least - length).max(0.0)
    }
}

/// What it costs if the second of three pins in a line is not between the others: then the third one gets its track
/// from the first one, and the second one from there.
pub(crate) fn out_of_line([a, b, c]: [Pt; 3]) -> f64 {
    OUT_OF_LINE * (way(a, b).max(way(b, c)) - way(a, c)).max(0.0)
}

/// A pad, as places of its part and in it.
type At = (usize, usize);

/// Knows between which pads there is going to be a way, before there are tracks.
struct Ends<'a> {
    board: &'a Board,
    by_net: HashMap<NetId, Vec<At>>,
}

impl<'a> Ends<'a> {
    fn new(board: &'a Board) -> Ends<'a> {
        let mut by_net: HashMap<NetId, Vec<At>> = HashMap::new();
        for (i, f) in board.footprints.iter().enumerate() {
            for (k, p) in f.pads.iter().enumerate().filter(|(_, p)| p.net != NetId::NONE) {
                by_net.entry(p.net).or_default().push((i, k));
            }
        }
        Ends { board, by_net }
    }

    fn pad(&self, at: At) -> &'a Pad {
        &self.board.footprints[at.0].pads[at.1]
    }

    fn fits(&self, at: At, name: &str) -> bool {
        let part = self.board.footprints[at.0].reference();
        matches(name, part) || matches(name, &format!("{part}-{}", self.pad(at).number))
    }
}

impl Shapes for Ends<'_> {
    /// As for finished tracks, there has to be only one pad to go to.
    fn on_path(&self, item: Item<'_>, from: &str, to: &str) -> bool {
        let Item::Pad(_, own) = item else { return false };
        let Some(all) = self.by_net.get(&own.net) else { return false };
        let goals: Vec<At> = all.iter().copied().filter(|&p| self.fits(p, to)).collect();
        all.iter().filter(|&&p| self.fits(p, from)).any(|&start| {
            let mut others = goals.iter().filter(|&&g| g != start);
            let goal = others.next().filter(|_| others.next().is_none());
            goal.is_some_and(|&g| [start, g].iter().any(|&p| self.pad(p).node == own.node))
        })
    }
}

/// How much track the rules ask for at least and allow at most between pads, in millimetres. Of several rules the
/// last one counts, as everywhere.
fn limits(board: &Board, rules: &Rules) -> Vec<([At; 2], [f64; 2])> {
    let of = |r: &'_ ecad_rules::Rule| {
        let length = r.constraints.iter().find(|c| c.kind == Kind::Length)?;
        let most = f64::from(length.range.max.filter(|_| r.severity != Severity::Ignore && r.layers.is_none())?) / f64::from(MM);
        let least = f64::from(length.range.min.unwrap_or(0)) / f64::from(MM);
        Some([least, most].map(|l| if length.options.is_time { l / DELAY } else { l }))
    };
    let ruled: Vec<_> = rules.all().iter().filter_map(|r| Some((r, of(r)?))).collect();
    if ruled.is_empty() {
        return Vec::new();
    }
    let ends = Ends::new(board);
    let check = rules.on(board, &ends);
    let mut out: BTreeMap<[At; 2], [f64; 2]> = BTreeMap::new();
    for (rule, range) in ruled {
        let holds = |&(i, k): &At| {
            let f = &board.footprints[i];
            let item = Item::Pad(f, &f.pads[k]);
            rule.condition.as_ref().is_none_or(|c| check.test(c, Kind::Length, item, None, item.main_layer(board)))
        };
        for all in ends.by_net.values() {
            let pads: Vec<At> = all.iter().copied().filter(holds).take(MANY + 1).collect();
            if pads.len() > MANY {
                continue;
            }
            for (n, &a) in pads.iter().enumerate() {
                out.extend(pads[n + 1..].iter().filter(|b| b.0 != a.0).map(|&b| ([a, b], range)));
            }
        }
    }
    out.into_iter().collect()
}

/// What the rules about lengths ask of the places of parts.
pub(crate) fn spans(board: &Board, rules: &Rules, parts: &[Part]) -> Vec<Through> {
    // Parts that ride on others count for these.
    let pin = |(i, k): At| {
        let ride = parts[i].ride;
        let lead = ride.map_or(i, |r| r.on as usize);
        let pad = ride.map_or(0, |r| r.first_pad) + k as u32;
        Some((lead as u32, parts[lead].pads.iter().position(|&p| p == pad)? as u32))
    };
    let all: Vec<_> = limits(board, rules).into_iter().filter_map(|([a, b], range)| Some(([pin(a)?, pin(b)?], range))).collect();
    let is_free = |of: &[u32]| of.iter().any(|&i| !parts[i as usize].is_fixed);
    let mut near: BTreeMap<[u32; 2], Vec<Span>> = BTreeMap::new();
    let mut next: HashMap<(u32, u32), Vec<(u32, u32)>> = HashMap::new();
    for &([a, b], [least, most]) in all.iter().filter(|([a, b], _)| a.0 != b.0) {
        near.entry([a.0, b.0]).or_default().push(Span { pins: [a.1, b.1], least, most });
        next.entry(a).or_default().push(b);
        next.entry(b).or_default().push(a);
    }
    // The middle one of three has a rule with each of the others, which have none with each other.
    let mut lines: BTreeMap<[u32; 3], Vec<[u32; 3]>> = BTreeMap::new();
    for (b, others) in &next {
        if let [a, c] = others[..]
            && a.0 != c.0
            && !next[&a].contains(&c)
        {
            let [a, c] = if a < c { [a, c] } else { [c, a] };
            lines.entry([a.0, b.0, c.0]).or_default().push([a.1, b.1, c.1]);
        }
    }
    let near = near.into_iter().map(|(p, all)| Through { parts: p, kind: Way::Spans(all) });
    let lines = lines.into_iter().map(|([a, b, c], mut pins)| {
        pins.sort_unstable();
        Through { parts: [a, b], kind: Way::Line(c, pins) }
    });
    near.chain(lines).filter(|t| is_free(&t.all_parts().collect::<Vec<_>>())).collect()
}

/// Two pins that a rule allows less track than there is at least between them.
#[derive(Clone, PartialEq, Debug)]
pub struct TooFar {
    /// Such as `U1-A7`.
    pub pins: [String; 2],
    pub net: NetId,
    /// The shortest track there can be with corners of 45 degrees, and what the rules allow, in millimetres.
    pub least: f64,
    pub most: f64,
}

/// All connections with a rule about their length: where their pins are now.
pub fn ruled(board: &Board) -> Vec<TooFar> {
    let rules = Rules::load(board, &ecad_rules::NoShapes);
    let name = |(i, k): At| format!("{}-{}", board.footprints[i].reference(), board.footprints[i].pads[k].number);
    let pad = |(i, k): At| &board.footprints[i].pads[k];
    let all = limits(board, &rules).into_iter();
    all.map(|(ends, [_, most])| TooFar { pins: ends.map(name), net: pad(ends[0]).net, least: way(pad(ends[0]).position, pad(ends[1]).position), most }).collect()
}
