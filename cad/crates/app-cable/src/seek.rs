//! Finds a way from one place to another that keeps clear of everything: the shortest over a grid, then pulled straight.
use crate::world::Stand;
use kern_math::{Aabb3, Point3, Vec3};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// A place where the way begins or ends: where, and which way it goes away from there if that is fixed.
#[derive(Clone, Copy, Debug)]
pub struct Gate { pub p: Point3, pub out: Option<Vec3> }

/// What a way has to keep: the clearance, and how far it goes straight before it may turn.
#[derive(Clone, Copy, Debug)]
pub struct Room { pub clear: f64, pub straight: f64 }

struct Ask<'a> { stand: &'a Stand<'a>, clear: f64, gates: [(Point3, f64); 2] }
impl Ask<'_> {
    /// Near the ends less is asked for, since a plug is always close to something.
    fn need(&self, p: Point3) -> f64 { self.gates.iter().fold(self.clear, |n, (g, low)| n.min(low + 0.7 * p.dist(*g))) }
    fn free(&self, p: Point3) -> bool { let n = self.need(p); n <= 0.0 || self.stand.nearest(p, n).is_none_or(|w| w.d >= n) }
    fn straight(&self, a: Point3, b: Point3) -> bool {
        let n = (a.dist(b) / (0.6 * self.clear)).ceil().max(1.0) as usize;
        (0..=n).all(|i| self.free(a.lerp(b, i as f64 / n as f64)))
    }
}

#[derive(PartialEq)]
struct Open { f: f64, at: [i32; 3] }
impl Eq for Open {}
impl PartialOrd for Open { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for Open { fn cmp(&self, o: &Self) -> Ordering { o.f.total_cmp(&self.f).then_with(|| o.at.cmp(&self.at)) } }

/// The corners of a way from `a` to `b`, both included. `None` if there is none, or none that could be found.
pub fn seek(a: Gate, b: Gate, stand: &Stand, around: Aabb3, room: Room) -> Option<Vec<Point3>> {
    let low = |g: &Gate| stand.nearest(g.p, room.clear).map_or(room.clear, |w| w.d.min(room.clear)) - 1e-3;
    let ask = Ask { stand, clear: room.clear, gates: [(a.p, low(&a)), (b.p, low(&b))] };
    // straight out of the plug, as far as there is room
    let step = |g: &Gate| { let Some(d) = g.out else { return g.p }; [1.0, 0.7, 0.45, 0.25, 0.1].iter().map(|k| g.p + d * (room.straight * k)).find(|p| ask.straight(g.p, *p)).unwrap_or(g.p) };
    let (p, q) = (step(&a), step(&b));
    let whole = |mid: Vec<Point3>| { let mut out = vec![a.p]; out.extend(mid); out.push(b.p); out.dedup_by(|x, y| x.dist(*y) < 1e-6); out };
    if ask.straight(p, q) { return Some(whole(vec![p, q])); }
    let around = around.union(Aabb3::from_points([p, q])).inflate(2.0 * room.clear + 0.5 * room.straight);
    let long = around.size().norm();
    let mut size = (0.9 * room.clear).max(long / 110.0);
    for _ in 0..3 {
        if let Some(w) = grid(&ask, p, q, around, size) { return Some(whole(pulled(&ask, w))); }
        size *= 0.5;
    }
    None
}

fn grid(ask: &Ask, p: Point3, q: Point3, around: Aabb3, s: f64) -> Option<Vec<Point3>> {
    let at = |c: [i32; 3]| Point3::new(p.x + f64::from(c[0]) * s, p.y + f64::from(c[1]) * s, p.z + f64::from(c[2]) * s);
    let mut seen: HashMap<[i32; 3], (f64, [i32; 3])> = HashMap::from([([0; 3], (0.0, [0; 3]))]);
    let mut free: HashMap<[i32; 3], bool> = HashMap::new();
    let mut open = BinaryHeap::from([Open { f: p.dist(q), at: [0; 3] }]);
    let mut looked = 0;
    while let Some(Open { f, at: c }) = open.pop() {
        let here = at(c);
        let (g, _) = seen[&c];
        if f > g + here.dist(q) + 1e-6 { continue; }
        if here.dist(q) < 1.8 * s && ask.straight(here, q) {
            let (mut out, mut c) = (vec![q], c);
            while c != [0; 3] { out.push(at(c)); c = seen[&c].1; }
            out.push(p);
            out.reverse();
            return Some(out);
        }
        looked += 1;
        if looked > 250_000 { return None; }
        // it takes long: perhaps the other end is shut in, and then a look from there tells sooner
        if (looked == 3_000 || looked == 30_000) && shut(ask, q, p, around, s, looked) { return None; }
        for i in 0..27 {
            let d = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1];
            if d == [0; 3] { continue; }
            let n = [c[0] + d[0], c[1] + d[1], c[2] + d[2]];
            let to = at(n);
            if !around.contains(to) { continue; }
            let g = g + here.dist(to);
            if seen.get(&n).is_some_and(|o| o.0 <= g + 1e-9) { continue; }
            if !*free.entry(n).or_insert_with(|| ask.free(to)) { continue; }
            // between two free places there can still be a thin wall
            if s > 0.9 * ask.clear && !ask.straight(here, to) { continue; }
            seen.insert(n, (g, c));
            open.push(Open { f: g + to.dist(q), at: n });
        }
    }
    None
}

/// Whether nothing leads away from `p`: all that can be reached was seen within `most` places, and `q` was not among it.
fn shut(ask: &Ask, p: Point3, q: Point3, around: Aabb3, s: f64, most: usize) -> bool {
    let at = |c: [i32; 3]| Point3::new(p.x + f64::from(c[0]) * s, p.y + f64::from(c[1]) * s, p.z + f64::from(c[2]) * s);
    let mut seen: HashMap<[i32; 3], bool> = HashMap::from([([0; 3], true)]);
    let mut open = vec![[0; 3]];
    let mut looked = 0;
    while let Some(c) = open.pop() {
        looked += 1;
        if looked > most || at(c).dist(q) < 1.8 * s { return false; }
        for i in 0..27 {
            let n = [c[0] + i % 3 - 1, c[1] + i / 3 % 3 - 1, c[2] + i / 9 - 1];
            let to = at(n);
            if seen.contains_key(&n) || !around.contains(to) { continue; }
            let free = ask.free(to);
            // seen from here a wall may be between, from beside it not
            if free && s > 0.9 * ask.clear && !ask.straight(at(c), to) { continue; }
            seen.insert(n, free);
            if free { open.push(n); }
        }
    }
    true
}

/// Leaves out every corner that is not needed.
fn pulled(ask: &Ask, w: Vec<Point3>) -> Vec<Point3> {
    let (mut out, mut i) = (vec![w[0]], 0);
    while i + 1 < w.len() {
        // the farthest one that can be seen from here
        let j = (i + 2..w.len()).rev().find(|j| ask.straight(w[i], w[*j])).unwrap_or(i + 1);
        out.push(w[j]);
        i = j;
    }
    out
}
