//! The board without power, as a meter on ohms sees it: only what conducts both ways counts, as the meter gives too
//! little voltage to open a diode of silicon.
//!
//! What chips resist without power is in no data sheet. So there are two nets of resistors: one in which chips conduct
//! nothing, and one in which they conduct as much as they may. What a good board shows lies between the two.

use crate::element::{Curve, Does, Element, End};
use crate::view::View;
use crate::Bench;
use ecad_board::NetId;
use ecad_roles::{Kind, NetKind, PadRef};
use rayon::prelude::*;
use std::collections::HashMap;

/// Everything leaks a little, in siemens.
const LEAKS: f64 = 1e-8;
/// Nothing conducts better than this here, or the leaks would drown in it.
const MOST: f64 = 10.0;
/// What solder between two pads conducts.
pub(crate) const SOLDER: f64 = 10.0;
/// The most that a supply pin of a chip without power conducts to ground, if it takes little.
const CHIP: f64 = 1.0 / 300.0;
/// A pin of a chip that is no supply.
const PIN: f64 = 1e-5;
/// A diode of silicon, and one of Schottky's kind.
const SILICON: f64 = 1e-6;
const SCHOTTKY: f64 = 1e-3;

/// A place in the net: 0 is ground.
pub(crate) type Node = u32;

/// Something between two nodes that conducts more or less than on a good board, in the net where chips conduct
/// nothing and in the one where they conduct the most.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Bend {
    pub a: Node,
    pub b: Node,
    pub by: [f64; 2],
}

/// The inverse of the conductances of some nodes that hang together.
struct Piece {
    count: usize,
    /// By net.
    inverse: [Vec<f64>; 2],
}

pub(crate) struct Cold {
    nodes: HashMap<End, Node>,
    /// By net of the board.
    nets: Vec<Node>,
    /// By node: its piece, and its place in there.
    places: Vec<(u32, u32)>,
    pieces: Vec<Piece>,
}

/// Two ends of an element, and what conducts between them at least and at most.
type Path = (usize, usize, [f64; 2]);

/// What an element is without power.
fn paths(kind: Option<Kind>, e: &Element) -> Vec<Path> {
    let sure = |ohms: f64| [(1.0 / ohms.max(1.0 / MOST)).min(MOST); 2];
    let maybe = |most: f64| [0.0, most];
    match e.does {
        // What a chip or a transistor leads through is off without power.
        Does::Resistor { .. } | Does::Switch { .. } if matches!(kind, Some(Kind::Regulator | Kind::Transistor)) => vec![(0, 1, maybe(SILICON))],
        Does::Switch { .. } if kind == Some(Kind::Chip) => vec![(0, 1, maybe(SILICON))],
        Does::Resistor { ohms } | Does::Switch { ohms } | Does::Coil { ohms, .. } => vec![(0, 1, sure(ohms))],
        Does::Capacitor { .. } | Does::Source { .. } => Vec::new(),
        Does::Diode(Curve::Schottky) => vec![(0, 1, maybe(SCHOTTKY))],
        Does::Diode(Curve::Light(_)) => Vec::new(),
        Does::Diode(_) => vec![(0, 1, maybe(SILICON))],
        Does::Bipolar { .. } | Does::Field { .. } => vec![(0, 2, maybe(SILICON)), (1, 2, maybe(SILICON))],
        Does::Load { most, volts, .. } => vec![(0, 1, maybe(CHIP.max(0.3 * most / volts.max(0.5)).min(MOST)))],
        Does::Linear { .. } => vec![(0, 2, maybe(1e-3)), (1, 2, maybe(2e-3)), (0, 1, maybe(PIN))],
        Does::Switching { .. } => vec![(0, 2, maybe(1e-3)), (1, 2, maybe(5e-4)), (0, 1, maybe(PIN))],
        Does::Charger { .. } => vec![(0, 2, maybe(1e-4)), (1, 2, maybe(1e-4))],
        Does::Amplifier | Does::Comparator { .. } => vec![(3, 4, maybe(1e-3)), (2, 3, maybe(PIN)), (2, 4, maybe(PIN)), (0, 4, maybe(PIN / 10.0)), (1, 4, maybe(PIN / 10.0))],
        Does::Shunt { .. } => vec![(0, 1, maybe(1e-4))],
    }
}

impl Cold {
    pub fn of(bench: &Bench) -> Cold {
        let view = bench.view();
        let is_ground = |net: NetId| view.roles.kind(net) == NetKind::Ground;
        // Node 0 is ground.
        let mut nets: Vec<Node> = vec![0; bench.board.nets.len()];
        let mut count = 1;
        for (n, node) in nets.iter_mut().enumerate() {
            if !is_ground(NetId(n as u32)) {
                *node = count;
                count += 1;
            }
        }
        let mut cold = Cold { nodes: HashMap::new(), nets, places: Vec::new(), pieces: Vec::new() };
        for end in bench.elements.iter().flat_map(|e| &e.ends) {
            if end.net(&view).is_none() && *end != End::Ground && !cold.nodes.contains_key(end) {
                cold.nodes.insert(*end, count);
                count += 1;
            }
        }
        let mut all: Vec<(Node, Node, [f64; 2])> = Vec::new();
        for e in &bench.elements {
            let own = paths(view.part_kind_of(e.part), e).into_iter().filter(|p| p.0.max(p.1) < e.ends.len());
            all.extend(own.map(|(a, b, by)| (cold.node(&view, e.ends[a]), cold.node(&view, e.ends[b]), by)));
        }
        // Pins that no element stands for.
        for part in (0..bench.parts.len() as u32).filter(|p| view.part_kind(*p) == Kind::Chip && !view.is_absent(*p)) {
            let pins = view.pads(part).filter(|r| view.kind(*r) == NetKind::Signal);
            all.extend(pins.map(|r| (cold.net(view.net(r)), 0, [0.0, PIN])));
        }
        all.retain(|p| p.0 != p.1);
        cold.solve(count as usize, &all);
        cold
    }

    fn solve(&mut self, count: usize, all: &[(Node, Node, [f64; 2])]) {
        // What hangs together without ground.
        let mut root: Vec<u32> = (0..count as u32).collect();
        fn top(root: &mut [u32], mut i: u32) -> u32 {
            while root[i as usize] != i {
                root[i as usize] = root[root[i as usize] as usize];
                i = root[i as usize];
            }
            i
        }
        for &(a, b, _) in all.iter().filter(|p| p.0 != 0 && p.1 != 0) {
            let (a, b) = (top(&mut root, a), top(&mut root, b));
            root[a.max(b) as usize] = a.min(b);
        }
        let mut of: HashMap<u32, u32> = HashMap::new();
        let mut sizes: Vec<u32> = Vec::new();
        self.places = vec![(u32::MAX, 0); count];
        for i in 1..count as u32 {
            let piece = *of.entry(top(&mut root, i)).or_insert_with(|| {
                sizes.push(0);
                sizes.len() as u32 - 1
            });
            self.places[i as usize] = (piece, sizes[piece as usize]);
            sizes[piece as usize] += 1;
        }
        let mut pieces: Vec<[Vec<f64>; 2]> = sizes.iter().map(|n| {
            let n = *n as usize;
            let mut own = vec![0.0; n * n];
            (0..n).for_each(|i| own[i * n + i] = LEAKS);
            [own.clone(), own]
        }).collect();
        for &(a, b, by) in all {
            for (net, g) in by.into_iter().enumerate() {
                for (i, j) in [(a, b), (b, a)] {
                    if i == 0 {
                        continue;
                    }
                    let (piece, x) = self.places[i as usize];
                    let n = sizes[piece as usize] as usize;
                    let own = &mut pieces[piece as usize][net];
                    own[x as usize * n + x as usize] += g;
                    if j != 0 {
                        own[x as usize * n + self.places[j as usize].1 as usize] -= g;
                    }
                }
            }
        }
        self.pieces = pieces.into_par_iter().zip(&sizes).map(|(own, n)| {
            Piece { count: *n as usize, inverse: own.map(|m| inverse(m, *n as usize)) }
        }).collect();
    }

    pub fn net(&self, net: NetId) -> Node {
        self.nets.get(net.0 as usize).copied().unwrap_or(0)
    }

    pub fn node(&self, view: &View, end: End) -> Node {
        match end.net(view) {
            Some(net) => self.net(net),
            None => self.nodes.get(&end).copied().unwrap_or(0),
        }
    }

    /// What is gone if these elements are, or those ends of them that are at one pad.
    pub fn without(&self, bench: &Bench, own: impl Iterator<Item = usize>, at: Option<PadRef>) -> Vec<Bend> {
        let view = bench.view();
        let mut out = Vec::new();
        for e in own.map(|i| &bench.elements[i]) {
            for (a, b, by) in paths(view.part_kind_of(e.part), e) {
                let (Some(x), Some(y)) = (e.ends.get(a), e.ends.get(b)) else { continue };
                let is_here = at.is_none_or(|r| [x, y].contains(&&End::Pad(r)));
                let (a, b) = (self.node(&view, *x), self.node(&view, *y));
                if is_here && a != b && by[1] > 0.0 {
                    out.push(Bend { a, b, by: by.map(|g| -g) });
                }
            }
        }
        out
    }

    fn at(&self, net: usize, i: Node, j: Node) -> f64 {
        if i == 0 || j == 0 {
            return 0.0;
        }
        let ((p, x), (q, y)) = (self.places[i as usize], self.places[j as usize]);
        if p != q {
            return 0.0;
        }
        let piece = &self.pieces[p as usize];
        piece.inverse[net][x as usize * piece.count + y as usize]
    }

    /// How much the nodes `c` and `d` differ for an ampere from `a` to `b`.
    fn across(&self, net: usize, (a, b): (Node, Node), (c, d): (Node, Node)) -> f64 {
        self.at(net, a, c) - self.at(net, a, d) - self.at(net, b, c) + self.at(net, b, d)
    }

    /// What is changed, ready to be asked for many places.
    pub fn bent(&self, bends: &[Bend]) -> Bent {
        let of = |net: usize| {
            let own: Vec<(Node, Node, f64)> = bends.iter().filter(|b| b.by[net] != 0.0).map(|b| (b.a, b.b, b.by[net])).collect();
            let n = own.len();
            let mut matrix = vec![0.0; n * n];
            for (i, x) in own.iter().enumerate() {
                for (j, y) in own.iter().enumerate() {
                    matrix[i * n + j] = self.across(net, (x.0, x.1), (y.0, y.1)) + if i == j { 1.0 / x.2 } else { 0.0 };
                }
            }
            (own.into_iter().map(|b| (b.0, b.1)).collect(), turned(matrix, n))
        };
        Bent { nets: [of(0), of(1)] }
    }

    /// What a meter shows between two nodes, at least and at most, in ohms.
    pub fn ohms(&self, a: Node, b: Node, bent: &Bent) -> (f64, f64) {
        let [high, low] = [0, 1].map(|net| {
            let plain = self.across(net, (a, b), (a, b));
            let (own, matrix) = &bent.nets[net];
            let n = own.len();
            if n == 0 {
                return plain.max(0.0);
            }
            let w: Vec<f64> = own.iter().map(|o| self.across(net, *o, (a, b))).collect();
            if w.iter().all(|w| *w == 0.0) {
                return plain.max(0.0);
            }
            let less: f64 = (0..n).map(|i| w[i] * (0..n).map(|j| matrix[i * n + j] * w[j]).sum::<f64>()).sum();
            (plain - less).max(0.0)
        });
        (low.min(high), high.max(low))
    }

    /// Whether one of these nodes has to do with what is changed.
    pub fn is_near(&self, a: Node, bends: &[Bend]) -> bool {
        let piece = |n: Node| if n == 0 { None } else { Some(self.places[n as usize].0) };
        let own = piece(a);
        own.is_some() && bends.iter().any(|b| piece(b.a) == own || piece(b.b) == own)
    }
}

/// Changes between pairs of nodes, and the matrix that says what they do, for each of the two nets.
pub(crate) struct Bent {
    nets: [(Vec<(Node, Node)>, Vec<f64>); 2],
}

/// The inverse of a small matrix, by elimination with the largest in front.
fn turned(mut m: Vec<f64>, n: usize) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    (0..n).for_each(|i| out[i * n + i] = 1.0);
    for k in 0..n {
        let best = (k..n).max_by(|a, b| m[a * n + k].abs().total_cmp(&m[b * n + k].abs())).unwrap_or(k);
        for j in 0..n {
            m.swap(k * n + j, best * n + j);
            out.swap(k * n + j, best * n + j);
        }
        let own = m[k * n + k];
        let own = if own.abs() < 1e-12 { 1e-12 } else { own };
        for i in (0..n).filter(|i| *i != k) {
            let f = m[i * n + k] / own;
            if f != 0.0 {
                for j in 0..n {
                    m[i * n + j] -= f * m[k * n + j];
                    out[i * n + j] -= f * out[k * n + j];
                }
            }
        }
        for j in 0..n {
            m[k * n + j] /= own;
            out[k * n + j] /= own;
        }
    }
    out
}

/// The inverse of a matrix that is symmetric and positive, by Cholesky's way.
fn inverse(mut m: Vec<f64>, n: usize) -> Vec<f64> {
    if n == 1 {
        return vec![1.0 / m[0]];
    }
    // Most nodes have few neighbours, so most rows are empty for a long way.
    let mut first = vec![0; n];
    for i in 0..n {
        first[i] = (0..i).find(|j| m[i * n + j] != 0.0).unwrap_or(i);
        for j in first[i]..=i {
            let from = first[i].max(first[j]);
            let (above, own) = m.split_at_mut(i * n);
            let sum: f64 = if i == j {
                own[from..j].iter().map(|v| v * v).sum()
            } else {
                own[from..j].iter().zip(&above[j * n + from..j * n + j]).map(|(a, b)| a * b).sum()
            };
            let value = own[j] - sum;
            own[j] = if i == j { value.max(1e-14).sqrt() } else { value / above[j * n + j] };
        }
    }
    let columns: Vec<Vec<f64>> = (0..n).into_par_iter().map(|k| {
        let mut x = vec![0.0; n];
        for i in k..n {
            let from = first[i].max(k);
            let sum: f64 = if from < i { m[i * n + from..i * n + i].iter().zip(&x[from..i]).map(|(a, b)| a * b).sum() } else { 0.0 };
            x[i] = (if i == k { 1.0 } else { 0.0 } - sum) / m[i * n + i];
        }
        for i in (0..n).rev() {
            x[i] /= m[i * n + i];
            let own = x[i];
            for j in first[i]..i {
                x[j] -= m[i * n + j] * own;
            }
        }
        x
    }).collect();
    columns.concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ladder of three resistors to ground, with one of them gone or joined.
    #[test]
    fn a_ladder() {
        let mut cold = Cold { nodes: HashMap::new(), nets: vec![0, 1, 2, 3], places: Vec::new(), pieces: Vec::new() };
        let all = [(1, 2, [1e-3; 2]), (2, 0, [1e-3; 2]), (2, 3, [1e-4; 2]), (3, 0, [0.0, 1e-3])];
        cold.solve(4, &all);
        let none = cold.bent(&[]);
        let near = |a: f64, b: f64| assert!((a / b - 1.0).abs() < 1e-2, "{a} {b}");
        near(cold.ohms(1, 0, &none).1, 2000.0);
        near(cold.ohms(1, 2, &none).1, 1000.0);
        // 10 k and 1 k beside the lower one.
        near(cold.ohms(2, 0, &none).0, 1000.0 * 11.0 / 12.0);
        let open = cold.bent(&[Bend { a: 2, b: 0, by: [-1e-3; 2] }]);
        assert!(cold.ohms(1, 0, &open).1 > 2e7);
        near(cold.ohms(1, 0, &open).0, 12000.0);
        let joined = cold.bent(&[Bend { a: 1, b: 0, by: [SOLDER; 2] }]);
        near(cold.ohms(1, 0, &joined).1, 0.1);
        near(cold.ohms(2, 0, &joined).1, 500.0);
        let both = cold.bent(&[Bend { a: 2, b: 0, by: [-1e-3; 2] }, Bend { a: 1, b: 2, by: [9e-3; 2] }]);
        near(cold.ohms(1, 2, &both).1, 100.0);
    }
}
