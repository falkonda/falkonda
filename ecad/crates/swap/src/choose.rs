//! Which swaps make the tracks short and keep them from crossing.

use crate::find::{Found, What};
use ecad_board::{Board, NetId};
use ecad_geom::Pt;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// So many nanometres of track is a crossing worth, which costs two vias and room on another layer.
const CROSSING: f64 = 5e6;
/// What each pin that changes has to bring at least.
const MOVED: f64 = 7e5;
const STARTS: u64 = 4;
/// Nets with more pads are laid as areas or in long rows, and no swap helps them.
pub(crate) const MANY: usize = 12;

/// How far nets have to go, as straight lines from pad to pad, and how often they cross others.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Reach {
    /// In nanometres. All nets of a large board together have more than an `Nm` holds.
    pub length: i64,
    pub crossings: usize,
}

type Line = [Pt; 2];

fn crosses(a: Line, b: Line) -> bool {
    let [p, q] = [a, b].map(|[s, e]| (s.x.min(e.x), s.x.max(e.x), s.y.min(e.y), s.y.max(e.y)));
    if p.0 > q.1 || q.0 > p.1 || p.2 > q.3 || q.2 > p.3 {
        return false;
    }
    let side = |p: Pt, q: Pt, r: Pt| {
        let (u, v) = (q - p, r - p);
        (i128::from(u.x) * i128::from(v.y) - i128::from(u.y) * i128::from(v.x)).signum()
    };
    side(a[0], a[1], b[0]) * side(a[0], a[1], b[1]) < 0 && side(b[0], b[1], a[0]) * side(b[0], b[1], a[1]) < 0
}

/// The shortest straight lines that join all of these.
fn tree(pads: &[Pt]) -> Vec<Line> {
    let mut left: Vec<(Pt, i128, Pt)> = Vec::with_capacity(pads.len());
    let Some((first, rest)) = pads.split_first() else { return Vec::new() };
    left.extend(rest.iter().map(|p| (*p, p.distance_sq(*first), *first)));
    let mut out = Vec::with_capacity(rest.len());
    while let Some(i) = (0..left.len()).min_by_key(|i| left[*i].1) {
        let (p, _, from) = left.swap_remove(i);
        out.push([from, p]);
        for l in &mut left {
            let d = l.0.distance_sq(p);
            if d < l.1 {
                (l.1, l.2) = (d, p);
            }
        }
    }
    out
}

/// The nets by what is on each pin. A place in here is one of those that something can happen to, or that is in
/// their way.
pub(crate) struct Field<'a> {
    found: &'a Found,
    /// The nets that count, and the place of each net of the board among them.
    nets: Vec<NetId>,
    place: HashMap<NetId, usize>,
    /// Pads that no swap touches.
    fixed: Vec<Vec<Pt>>,
    /// Pins that can be on another net afterwards.
    loose: BTreeSet<usize>,
    /// Whether a swap can change the net.
    is_ours: Vec<bool>,
}

#[derive(Clone)]
pub(crate) struct State {
    /// The pin that what is on each pin now was on at first.
    pub origin: Vec<usize>,
    /// The pins on each net.
    on: Vec<Vec<usize>>,
    lines: Vec<Vec<Line>>,
    cost: f64,
}

impl<'a> Field<'a> {
    pub fn new(found: &'a Found, board: &Board, is_signal: impl Fn(NetId) -> bool) -> Field<'a> {
        let loose: BTreeSet<usize> = found.groups.iter().flat_map(|g| &g.members).flat_map(|m| &m.pins).copied().collect();
        let mut pads: BTreeMap<NetId, Vec<(Pt, bool)>> = BTreeMap::new();
        let ours: BTreeSet<(&str, &str)> =
            loose.iter().map(|i| (found.pins[*i].reference.as_str(), found.pins[*i].spot.pad.as_str())).collect();
        for f in &board.footprints {
            for p in f.pads.iter().filter(|p| p.net != NetId::NONE) {
                let is_loose = ours.contains(&(f.reference(), p.number.as_str()));
                pads.entry(p.net).or_default().push((p.position, is_loose));
            }
        }
        pads.retain(|n, p| (2..=MANY).contains(&p.len()) && is_signal(*n));
        let nets: Vec<NetId> = pads.keys().copied().collect();
        Field {
            place: nets.iter().enumerate().map(|(i, n)| (*n, i)).collect(),
            fixed: pads.values().map(|p| p.iter().filter(|p| !p.1).map(|p| p.0).collect()).collect(),
            is_ours: pads.values().map(|p| p.iter().any(|p| p.1)).collect(),
            nets,
            found,
            loose,
        }
    }

    fn net(&self, origin: usize) -> Option<usize> {
        self.place.get(&self.found.pins[origin].net).copied()
    }

    fn tree(&self, net: usize, on: &[usize]) -> Vec<Line> {
        let mut pads = self.fixed[net].clone();
        pads.extend(on.iter().filter_map(|p| self.found.pins[*p].at));
        tree(&pads)
    }

    pub fn start(&self) -> State {
        self.state((0..self.found.pins.len()).collect())
    }

    pub fn state(&self, origin: Vec<usize>) -> State {
        let mut on = vec![Vec::new(); self.nets.len()];
        for &p in &self.loose {
            if let Some(n) = self.net(origin[p]) {
                on[n].push(p);
            }
        }
        let lines: Vec<_> = (0..self.nets.len()).map(|n| self.tree(n, &on[n])).collect();
        let mut state = State { origin, on, lines, cost: 0.0 };
        let reach = self.reach(&state);
        let moved = state.origin.iter().enumerate().filter(|(p, o)| p != *o).count();
        state.cost = reach.length as f64 + reach.crossings as f64 * CROSSING + moved as f64 * MOVED;
        state
    }

    /// Of the nets that swaps can change.
    pub fn reach(&self, state: &State) -> Reach {
        let ours: Vec<usize> = (0..self.nets.len()).filter(|n| self.is_ours[*n]).collect();
        let (length, crossings) = self.part(&state.lines, &ours);
        Reach { length: length as i64, crossings }
    }

    /// Length and crossings of these nets with all others and each other.
    fn part(&self, lines: &[Vec<Line>], nets: &[usize]) -> (f64, usize) {
        let mut length = 0.0;
        let mut crossings = 0;
        for (i, &n) in nets.iter().enumerate() {
            length += lines[n].iter().map(|l| l[0].distance(l[1])).sum::<f64>();
            for (o, others) in lines.iter().enumerate() {
                if o == n || nets[..i].contains(&o) {
                    continue;
                }
                crossings += others.iter().map(|b| lines[n].iter().filter(|a| crosses(**a, *b)).count()).sum::<usize>();
            }
        }
        (length, crossings)
    }

    /// Whether the two may change places as things are now.
    fn fits(&self, state: &State, what: What, a: &[usize], b: &[usize]) -> bool {
        // Half of a pair does not go alone.
        let is_paired = |p: &usize| self.found.pins[state.origin[*p]].paired;
        what != What::Pins || !(is_paired(&a[0]) || is_paired(&b[0]))
    }

    /// Puts what is on one member on another, and the other way round.
    fn swap(&self, state: &mut State, a: &[usize], b: &[usize]) -> Option<f64> {
        let mut nets: Vec<usize> = Vec::new();
        for (&p, &q) in a.iter().zip(b) {
            let (m, n) = (self.net(state.origin[p]), self.net(state.origin[q]));
            if m != n {
                nets.extend([m, n].into_iter().flatten());
            }
        }
        nets.sort_unstable();
        nets.dedup();
        if nets.is_empty() {
            return None;
        }
        let moved = |s: &State| a.iter().chain(b).filter(|p| s.origin[**p] != **p).count() as f64 * MOVED;
        let (length, crossings) = self.part(&state.lines, &nets);
        let old = length + crossings as f64 * CROSSING + moved(state);
        for (&p, &q) in a.iter().zip(b) {
            let (m, n) = (self.net(state.origin[p]), self.net(state.origin[q]));
            state.origin.swap(p, q);
            if m == n {
                continue;
            }
            for (net, from, to) in [(m, p, q), (n, q, p)] {
                if let Some(at) = net.and_then(|n| state.on[n].iter().position(|x| *x == from).map(|i| (n, i))) {
                    state.on[at.0][at.1] = to;
                }
            }
        }
        for &n in &nets {
            state.lines[n] = self.tree(n, &state.on[n]);
        }
        let (length, crossings) = self.part(&state.lines, &nets);
        let change = length + crossings as f64 * CROSSING + moved(state) - old;
        state.cost += change;
        Some(change)
    }

    pub fn best(&self) -> State {
        let groups = &self.found.groups;
        let start = self.start();
        let all: Vec<usize> = groups.iter().enumerate().flat_map(|(g, x)| std::iter::repeat_n(g, x.members.len())).collect();
        if all.is_empty() {
            return start;
        }
        let rounds = (all.len() * 500).clamp(4_000, 60_000);
        let try_from = |seed: u64| {
            let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
            let mut now = start.clone();
            let mut best = (now.cost, now.origin.clone());
            for round in 0..rounds {
                let heat = 8e6 * (1.0 - round as f64 / rounds as f64).powi(2) + 1.0;
                let group = &groups[all[dice.below(all.len())]];
                let (a, b) = (dice.below(group.members.len()), dice.below(group.members.len()));
                let [a, b] = [a, b].map(|i| &group.members[i].pins[..]);
                if a == b || !self.fits(&now, group.what, a, b) {
                    continue;
                }
                let Some(change) = self.swap(&mut now, a, b) else { continue };
                if change > 0.0 && dice.share() >= (-change / heat).exp() {
                    self.swap(&mut now, a, b);
                } else if now.cost < best.0 - 1.0 {
                    best = (now.cost, now.origin.clone());
                }
            }
            best
        };
        let tried: Vec<_> = (1..=STARTS).into_par_iter().map(try_from).collect();
        let best = tried.into_iter().min_by(|a, b| a.0.total_cmp(&b.0));
        let mut now = best.map_or(start.clone(), |b| self.state(b.1));
        // What is left to gain, or to take back, one swap at a time.
        let mut goes_on = true;
        while goes_on {
            goes_on = false;
            for g in groups {
                for i in 0..g.members.len() {
                    for j in 0..i {
                        let (a, b) = (&g.members[i].pins, &g.members[j].pins);
                        if !self.fits(&now, g.what, a, b) {
                            continue;
                        }
                        match self.swap(&mut now, a, b) {
                            Some(change) if change < -1.0 => goes_on = true,
                            Some(_) => _ = self.swap(&mut now, a, b),
                            None => {}
                        }
                    }
                }
            }
        }
        self.state(now.origin)
    }

    /// The straight lines of each net that a swap can change, now and before.
    pub fn lines(&self, before: &State, after: &State) -> Vec<Lines> {
        let ours = (0..self.nets.len()).filter(|n| self.is_ours[*n]);
        ours.map(|n| {
            let is_moved = self.loose.iter().any(|&p| self.net(after.origin[p]) != self.net(p) && self.net(after.origin[p]) == Some(n));
            Lines { net: self.nets[n], now: before.lines[n].clone(), then: after.lines[n].clone(), is_moved }
        })
        .collect()
    }
}

/// How the straight lines of a net change.
#[derive(Clone, PartialEq, Debug)]
pub struct Lines {
    pub net: NetId,
    pub now: Vec<Line>,
    pub then: Vec<Line>,
    pub is_moved: bool,
}

/// Numbers that look random and are the same each time.
struct Dice(u64);

impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % n.max(1)
    }

    fn share(&mut self) -> f64 {
        self.below(1 << 30) as f64 / (1u64 << 30) as f64
    }
}
