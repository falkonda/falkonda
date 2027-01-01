//! How much of the copper of two circuits that stand alike is the same.

use crate::stand::{Twin, Way};
use crate::take::Layout;
use ecad_board::{Board, Layer, NetId};
use ecad_connect::Network;
use ecad_geom::Vec2;
use ecad_sexpr::NodeId;
use std::collections::{BTreeMap, HashMap};

/// Places on a track that are looked at are so far from each other, in nanometres.
const STEP: f64 = 50_000.0;
/// So far off the middle of a track, a width or the place of a via may be.
const OFF: f64 = 5_000.0;
/// So much of a track may be different, as its ends are cut where the circuit ends.
const LITTLE: f64 = 4.0 * STEP;

/// Lengths in nanometres.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Same {
    /// Of the tracks of both, and what of it the other one has at the same place.
    pub length: f64,
    pub same_length: f64,
    pub vias: usize,
    pub same_vias: usize,
}

impl Same {
    pub fn is_all(&self) -> bool {
        self.same_vias == self.vias && self.length - self.same_length < LITTLE
    }

    /// From 0 to 1, where a via counts as much as so many nanometres of track.
    pub fn share(&self, via: f64) -> f64 {
        let all = self.length + self.vias as f64 * via;
        if all > 0.0 { (self.same_length + self.same_vias as f64 * via) / all } else { 1.0 }
    }

    pub fn add(&mut self, o: &Same) {
        self.length += o.length;
        self.same_length += o.same_length;
        self.vias += o.vias;
        self.same_vias += o.same_vias;
    }
}

struct Line {
    net: NetId,
    layer: Layer,
    a: Vec2,
    b: Vec2,
    width: f64,
}

struct Drawn {
    lines: Vec<Line>,
    vias: Vec<(NetId, (Layer, Layer), Vec2)>,
}

/// The copper of a layout, somewhere else. Bows count as straight lines between their ends.
fn drawn(board: &Board, layout: &Layout, way: &Way, net: impl Fn(NetId) -> Option<NetId>) -> Drawn {
    let cuts: HashMap<NodeId, _> = layout.runs.iter().flat_map(|r| &r.copper).map(|c| (c.node, c.cut)).collect();
    let mut out = Drawn { lines: Vec::new(), vias: Vec::new() };
    for t in &board.tracks {
        if let (Some(cut), Some(net)) = (cuts.get(&t.node), net(t.net)) {
            let (a, b) = cut.unwrap_or((t.start, t.end));
            out.lines.push(Line { net, layer: way.layer(t.layer), a: way.place(a.vec()), b: way.place(b.vec()), width: f64::from(t.width) });
        }
    }
    for v in board.vias.iter().filter(|v| cuts.contains_key(&v.node)) {
        if let Some(net) = net(v.net) {
            let (top, bottom) = (way.layer(v.top), way.layer(v.bottom));
            out.vias.push((net, (top.min(bottom), top.max(bottom)), way.place(v.position.vec())));
        }
    }
    out
}

impl Drawn {
    fn has(&self, l: &Line, p: Vec2) -> bool {
        self.lines.iter().any(|o| {
            let (d, v) = (o.b - o.a, p - o.a);
            let square = d.dot(d);
            let at = if square > 0.0 { (d.dot(v) / square).clamp(0.0, 1.0) } else { 0.0 };
            o.net == l.net && o.layer == l.layer && (o.width - l.width).abs() <= OFF && (o.a + d.scaled(at) - p).length() <= OFF
        })
    }

    /// Adds what is the same, and the nets that have something else.
    fn compare(&self, other: &Drawn, out: &mut Same, nets: &mut BTreeMap<NetId, f64>) {
        for l in &self.lines {
            let long = (l.b - l.a).length();
            let steps = (long / STEP).ceil().max(1.0) as usize;
            let same = (0..steps).filter(|&k| other.has(l, l.a + (l.b - l.a).scaled((k as f64 + 0.5) / steps as f64))).count();
            out.length += long;
            out.same_length += long * same as f64 / steps as f64;
            *nets.entry(l.net).or_default() += long * (steps - same) as f64 / steps as f64;
        }
        let is_there = |v: &&(NetId, (Layer, Layer), Vec2)| other.vias.iter().any(|o| (o.0, o.1) == (v.0, v.1) && (o.2 - v.2).length() <= OFF);
        out.vias += self.vias.len();
        out.same_vias += self.vias.iter().filter(is_there).count();
        self.vias.iter().filter(|v| !is_there(v)).for_each(|v| _ = nets.insert(v.0, f64::INFINITY));
    }
}

/// Compares the tracks and vias between the parts of a circuit with those of the one that it stands like. Also gives its nets
/// that are not the same, and whether these have all that the first one has and only more.
pub fn same_copper(network: &Network, first: &Twin, twin: &Twin) -> (Same, Vec<(NetId, bool)>) {
    let board = network.contacts.outlines.board;
    let both: Vec<(usize, usize)> = first.parts.iter().zip(&twin.parts).filter_map(|(a, b)| (*a).zip(*b)).collect();
    let layout = |parts: Vec<usize>| Layout::of(network, &parts);
    let model = drawn(board, &layout(both.iter().map(|b| b.0).collect()), &twin.way, |n| twin.nets.get(&n).copied());
    let there: std::collections::HashSet<NetId> = twin.nets.values().copied().collect();
    let copy = drawn(board, &layout(both.iter().map(|b| b.1).collect()), &Way::NONE, |n| there.contains(&n).then_some(n));
    let (mut out, mut less, mut more) = (Same::default(), BTreeMap::new(), BTreeMap::new());
    model.compare(&copy, &mut out, &mut less);
    copy.compare(&model, &mut out, &mut more);
    let is_less = |n: &NetId| less.get(n).copied().unwrap_or(0.0);
    let nets: std::collections::BTreeSet<NetId> = less.keys().chain(more.keys()).copied().collect();
    let differs = nets.into_iter().filter(|n| is_less(n) + more.get(n).copied().unwrap_or(0.0) >= LITTLE);
    (out, differs.map(|n| (n, is_less(&n) < LITTLE)).collect())
}
