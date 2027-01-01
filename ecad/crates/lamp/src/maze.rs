//! Finds ways for all nets on one layer. A way goes along circles and spokes, or along rows and columns, with few bends,
//! and keeps away from others where there is room, as copper is to fill all of it later.

use crate::grid::Grid;
use ecad_geom::Vec2;
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::f64::consts::{PI, TAU};

/// Copper, or something that copper keeps away from.
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// A rectangle: its middle, half its sides, and the direction of the first of them.
    Box { at: Vec2, half: [f64; 2], way: Vec2 },
    /// A line with round ends.
    Line { a: Vec2, b: Vec2, half: f64 },
}

impl Shape {
    /// How far a point is from it, 0 inside.
    pub fn away(&self, p: Vec2) -> f64 {
        match *self {
            Shape::Box { at, half, way } => {
                let d = p - at;
                let (x, y) = ((d.dot(way).abs() - half[0]).max(0.0), (d.cross(way).abs() - half[1]).max(0.0));
                x.hypot(y)
            }
            Shape::Line { a, b, half } => {
                let (d, long) = (b - a, (b - a).dot(b - a));
                let t = if long > 0.0 { ((p - a).dot(d) / long).clamp(0.0, 1.0) } else { 0.0 };
                ((p - a - d.scaled(t)).length() - half).max(0.0)
            }
        }
    }

    pub fn middle(&self) -> Vec2 {
        match *self {
            Shape::Box { at, .. } => at,
            Shape::Line { a, b, .. } => (a + b).scaled(0.5),
        }
    }

    fn reach(&self) -> f64 {
        match *self {
            Shape::Box { half, .. } => half[0].hypot(half[1]),
            Shape::Line { a, b, half } => (b - a).length() / 2.0 + half,
        }
    }
}

/// So far from others a way feels them, and this far it would like to be.
const FEELS: f64 = 2.2;
const LIKES: f64 = 1.3;
/// How many times as long a way may be to keep that distance, and what a bend is worth.
const TIGHT: f64 = 3.0;
const BEND: f64 = 1.5;

/// Who is nearest to each place, how far that is, and how far the nearest of all others is.
#[derive(Clone)]
struct Near {
    net: Vec<u32>,
    first: Vec<f32>,
    other: Vec<f32>,
}

impl Near {
    fn new(len: usize) -> Near {
        Near { net: vec![u32::MAX; len], first: vec![f32::MAX; len], other: vec![f32::MAX; len] }
    }

    fn add(&mut self, grid: &Grid, shape: &Shape, net: u32) {
        grid.around(shape.middle(), shape.reach() + FEELS, |i| {
            let d = shape.away(grid.at(i)) as f32;
            if d as f64 > FEELS {
            } else if self.net[i] == net {
                self.first[i] = self.first[i].min(d);
            } else if d < self.first[i] {
                self.other[i] = self.first[i];
                (self.net[i], self.first[i]) = (net, d);
            } else {
                self.other[i] = self.other[i].min(d);
            }
        });
    }

    fn foreign(&self, i: usize, net: u32) -> f64 {
        f64::from(if self.net[i] == net { self.other[i] } else { self.first[i] })
    }
}

/// What has to be joined.
#[derive(Clone, Debug)]
pub struct Task {
    pub grid: Grid,
    /// Pads with their nets.
    pub pins: Vec<(u32, Shape)>,
    /// What no net may come near to: the edge, holes, pads without a net, the gap between the pads of a light.
    pub blocks: Vec<Shape>,
    pub clearance: f64,
    /// The least width of a track.
    pub width: f64,
    /// The nets in the order in which they are laid at first. Those before `firm` never give way.
    pub nets: Vec<u32>,
    pub firm: usize,
    /// How many times as much each place costs for those that are not firm.
    pub price: Vec<f32>,
}

/// A way of a net, as places of the grid's frame where it bends.
#[derive(Clone, Debug)]
pub struct Way {
    pub net: u32,
    pub points: Vec<[f64; 2]>,
    pub width: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    pub ways: Vec<Way>,
    /// Nets of which something is left open.
    pub open: Vec<u32>,
    pub cost: f64,
}

impl Found {
    pub fn rank(&self) -> (usize, f64) {
        (self.open.len(), self.cost)
    }
}

/// How often the order of the nets is changed.
const TRIES: usize = 8;

impl Task {
    pub fn solve(&self) -> Found {
        let mut near = Near::new(self.grid.len());
        for (k, b) in self.blocks.iter().enumerate() {
            near.add(&self.grid, b, u32::MAX - 1 - k as u32);
        }
        self.pins.iter().for_each(|(net, s)| near.add(&self.grid, s, *net));
        let mut search = Search::new(self.grid.len());
        let mut firm = Found::default();
        for &net in &self.nets[..self.firm] {
            self.join(net, &mut near, &mut search, &mut firm);
        }
        let mut order = self.nets[self.firm..].to_vec();
        let mut best: Option<Found> = None;
        for _ in 0..TRIES {
            let (mut near, mut found) = (near.clone(), firm.clone());
            for &net in &order {
                self.join(net, &mut near, &mut search, &mut found);
                if best.as_ref().is_some_and(|b| found.rank() >= b.rank()) {
                    break;
                }
            }
            // Whoever found no way goes first the next time.
            let stuck: Vec<u32> = found.open.iter().copied().filter(|n| order.contains(n)).collect();
            if best.as_ref().is_none_or(|b| found.rank() < b.rank()) {
                best = Some(found);
            }
            match stuck.first() {
                Some(_) if order.starts_with(&stuck) => order.rotate_left(1),
                Some(_) => {
                    order.retain(|n| !stuck.contains(n));
                    order.splice(0..0, stuck);
                }
                None => break,
            }
        }
        best.unwrap_or(firm)
    }

    /// Joins all pins of a net, always the nearest one next.
    fn join(&self, net: u32, near: &mut Near, search: &mut Search, found: &mut Found) {
        let pins: Vec<&Shape> = self.pins.iter().filter(|p| p.0 == net).map(|p| &p.1).collect();
        let mut left: Vec<&Shape> = pins[1.min(pins.len())..].to_vec();
        let mut tree: Vec<usize> = pins.first().map(|p| self.grid.nearest(p.middle())).into_iter().collect();
        while !left.is_empty() {
            // Pads of a net that lie on each other or on the way are there already.
            let goals: Vec<usize> = left.iter().map(|p| self.grid.nearest(p.middle())).collect();
            let need = self.clearance + self.width / 2.0;
            let is_firm = self.nets[..self.firm].contains(&net);
            let times = |i: usize| if is_firm { 1.0 } else { f64::from(self.price[i]) };
            let Some((path, cost)) = search.run(&self.grid, &tree, &goals, |i| {
                let free = near.foreign(i, net);
                (free >= need).then(|| times(i) + TIGHT * ((LIKES - free) / LIKES).max(0.0).powi(2))
            }) else {
                found.open.push(net);
                return;
            };
            let end = path[path.len() - 1];
            left = left.into_iter().zip(&goals).filter(|(_, g)| **g != end).map(|(p, _)| p).collect();
            found.cost += cost;
            if path.len() > 1 {
                let room = path.iter().map(|&i| near.foreign(i, net)).fold(f64::INFINITY, f64::min);
                let way = self.way(net, &path, room);
                for piece in self.pieces(&way) {
                    near.add(&self.grid, &piece, net);
                }
                found.ways.push(way);
            }
            tree.extend(path);
        }
    }

    /// Only the places where it bends, and as wide as it can be all along.
    fn way(&self, net: u32, path: &[usize], room: f64) -> Way {
        const WIDEST: f64 = 0.6;
        let is_along = |a: usize, b: usize| a / self.grid.count[1] == b / self.grid.count[1];
        // The way around may pass the place where the angles begin anew.
        let mut places: Vec<[f64; 2]> = path.iter().map(|&i| self.grid.place(i)).collect();
        for k in 1..places.len().min(if self.grid.is_round() { usize::MAX } else { 0 }) {
            let by = (places[k][1] - places[k - 1][1] + PI).rem_euclid(TAU) - PI;
            places[k][1] = places[k - 1][1] + by;
        }
        let last = path.len() - 1;
        let is_bend = |k: &usize| *k == 0 || *k == last || is_along(path[k - 1], path[*k]) != is_along(path[*k], path[k + 1]);
        let points = (0..=last).filter(is_bend).map(|k| places[k]).collect();
        let width = (2.0 * (room - self.clearance)).min(WIDEST).max(self.width);
        Way { net, points, width: (width * 20.0 + 1e-6).floor() / 20.0 }
    }

    /// The lines of a way, short enough to stand for its arcs.
    pub fn pieces(&self, way: &Way) -> Vec<Shape> {
        way.dots(&self.grid, 0.6).windows(2).map(|w| Shape::Line { a: w[0], b: w[1], half: way.width / 2.0 }).collect()
    }
}

impl Way {
    /// Points on it that are no further apart than this.
    pub fn dots(&self, grid: &Grid, step: f64) -> Vec<Vec2> {
        let mut out = Vec::new();
        for w in self.points.windows(2) {
            let long = if grid.is_round() { (w[1][0] - w[0][0]).abs().max((w[1][1] - w[0][1]).abs() * w[0][0]) } else { (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]) };
            let n = (long / step).ceil().max(1.0) as usize;
            let at = |k: usize| {
                let t = k as f64 / n as f64;
                grid.frame.at([w[0][0] + (w[1][0] - w[0][0]) * t, w[0][1] + (w[1][1] - w[0][1]) * t])
            };
            out.extend((0..n).map(at));
        }
        out.extend(self.points.last().map(|p| grid.frame.at(*p)));
        out
    }
}

/// Looks for the cheapest way. Kept between searches, so that nothing has to be cleared.
struct Search {
    /// The round in which a place got its cost, that cost, and where it came from.
    seen: Vec<u32>,
    cost: Vec<f32>,
    from: Vec<u8>,
    round: u32,
}

impl Search {
    fn new(len: usize) -> Search {
        Search { seen: vec![0; 2 * len], cost: vec![0.0; 2 * len], from: vec![0; 2 * len], round: 0 }
    }

    /// From any of `starts` to the nearest of `goals`. `price` says how many times as much a place costs, or that nobody
    /// can go there.
    fn run(&mut self, grid: &Grid, starts: &[usize], goals: &[usize], price: impl Fn(usize) -> Option<f64>) -> Option<(Vec<usize>, f64)> {
        self.round += 1;
        let mut open: BinaryHeap<Reverse<(u64, u32)>> = BinaryHeap::new();
        const FINE: f64 = 10_000.0;
        // Each place is there twice: come to along a spoke, and along a circle.
        for &s in starts {
            for side in 0..2 {
                let k = 2 * s + side;
                (self.seen[k], self.cost[k], self.from[k]) = (self.round, 0.0, 4);
                open.push(Reverse((0, k as u32)));
            }
        }
        while let Some(Reverse((c, k))) = open.pop() {
            let k = k as usize;
            let (i, side) = (k / 2, k % 2);
            if c > (f64::from(self.cost[k]) * FINE).ceil() as u64 {
                continue;
            }
            if goals.contains(&i) {
                return Some((self.back(grid, k), f64::from(self.cost[k])));
            }
            for way in 0..4 {
                let Some((to, long)) = grid.next(i, way) else { continue };
                let Some(times) = price(to).or_else(|| goals.contains(&to).then_some(1.0)) else { continue };
                let turn = if way / 2 == side || self.from[k] == 4 { 0.0 } else { BEND };
                let cost = self.cost[k] + (long * times + turn) as f32;
                let t = 2 * to + way / 2;
                if self.seen[t] != self.round || cost < self.cost[t] {
                    (self.seen[t], self.cost[t]) = (self.round, cost);
                    self.from[t] = way as u8 | ((side as u8) << 4);
                    open.push(Reverse(((f64::from(cost) * FINE) as u64, t as u32)));
                }
            }
        }
        None
    }

    fn back(&self, grid: &Grid, end: usize) -> Vec<usize> {
        let (mut k, mut out) = (end, vec![end / 2]);
        while self.from[k] != 4 {
            let (way, side) = (usize::from(self.from[k] & 15), usize::from(self.from[k] >> 4));
            let Some((before, _)) = grid.next(k / 2, way ^ 1) else { break };
            out.push(before);
            k = 2 * before + side;
        }
        out.reverse();
        out
    }
}
