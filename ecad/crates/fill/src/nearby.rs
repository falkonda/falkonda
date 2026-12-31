// Made from KiCad's source and changed, 2026. Copyright The KiCad Developers, GPL-3.0-or-later; see NOTICES.txt.
//! Joins corners of copper that nearly touch, so that they grow back together.
//!
//! Which corners those are depends on the order in which they are visited, so this follows
//! KiCad's `VERTEX_CONNECTOR` step by step.

use ecad_geom::{Nm, Pt, Rect, pt, round};
use ecad_poly::{Fit, PolySet, Ring, circle, resized};
use ecad_shape::Area;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// Corners closer together than this count once. In square nanometres.
const SAME_CORNER: i64 = 50 * 50;

/// Room that must be left at a neck.
pub(crate) struct Necks<'a> {
    /// What must stay free of copper. Gets a round hole for every neck that would be too thin.
    pub holes: &'a mut PolySet,
    pub min_width: Nm,
    pub max_error: Nm,
}

/// Adds a cut of zero width between corners that are closer than `distance`. All holes must be
/// cut open already.
pub(crate) fn connect(set: &mut PolySet, distance: Nm, necks: Option<Necks>) {
    if set.is_empty() {
        return;
    }
    let found = Corners::new(set, distance).pairs();
    if found.is_empty() {
        return;
    }
    let mut necks = necks.map(|n| (crate::DRC_EPSILON, n)).and_then(|(epsilon, n)| {
        let half = round(distance as f64 / 2.0) - epsilon - n.max_error - crate::EXTRA_CLEARANCE;
        (half > 0).then(|| (half, Area::from(n.holes.clone()), n))
    });
    let mut added: BTreeMap<u32, Vec<(u32, Pt)>> = BTreeMap::new();
    for Pair { ring, other_ring, corner, other } in found {
        let a = set.polygons[ring as usize].outline[corner as usize];
        let b = set.polygons[other_ring as usize].outline[other as usize];
        if let Some((half, blocked, necks)) = &mut necks {
            let way = b - a;
            let middle = a + way.vec().scaled(0.5).round();
            let across = resized(pt(-way.y, way.x), *half);
            if blocked.contains(middle + across) && blocked.contains(middle - across) {
                let radius = (distance + necks.min_width) / 2;
                necks.holes.push(circle(middle, radius, necks.max_error, Fit::Outside));
                continue;
            }
        }
        added.entry(ring).or_default().extend([(corner, a), (corner, b)]);
    }
    for (ring, mut points) in added {
        // From the last corner to the first, but in the order in which they were found.
        points.sort_by_key(|p| std::cmp::Reverse(p.0));
        insert(&mut set.polygons[ring as usize].outline, &points);
    }
}

fn insert(ring: &mut Ring, points: &[(u32, Pt)]) {
    let mut out = Ring::with_capacity(ring.len() + points.len());
    let mut next = points.iter().rev().peekable();
    let last = ring.len() - 1;
    for (i, &p) in ring.iter().enumerate() {
        out.push(p);
        while i < last && let Some(n) = next.next_if(|n| n.0 as usize == i) {
            out.push(n.1);
        }
    }
    // KiCad puts points after the last one differently.
    let end = out.len();
    let rest = next.count();
    for &(_, p) in &points[..rest] {
        if out.len() > end {
            out.insert(end, p);
        } else if out.last() != Some(&p) {
            out.push(p);
        }
    }
    *ring = out;
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Pair {
    ring: u32,
    other_ring: u32,
    corner: u32,
    other: u32,
}

const NONE: u32 = u32::MAX;
/// The digits of a place on the curve that say how far it is across. The others say how far up.
const ACROSS: u32 = 0x5555_5555;
/// So many corners outside of the box are looked at one by one before the rest of them is skipped.
const PATIENCE: u32 = 6;

/// Where the curve comes back into the box from `min` to `max` after a place outside of it.
fn after(z: u32, mut min: u32, mut max: u32) -> Option<u32> {
    let mut found = None;
    for digit in (0..32).rev() {
        let (own, lower) = (1u32 << digit, below(digit));
        match (z & own != 0, min & own != 0, max & own != 0) {
            (false, false, true) => {
                found = Some((min & !lower) | own);
                max = (max & !own) | lower;
            }
            (false, true, true) => return Some(min),
            (true, false, false) => return found,
            (true, false, true) => min = (min & !lower) | own,
            _ => {}
        }
    }
    found
}

/// Where the curve was in the box from `min` to `max` for the last time before a place outside of it.
fn before(z: u32, mut min: u32, mut max: u32) -> Option<u32> {
    let mut found = None;
    for digit in (0..32).rev() {
        let (own, lower) = (1u32 << digit, below(digit));
        match (z & own != 0, min & own != 0, max & own != 0) {
            (false, false, true) => max = (max & !own) | lower,
            (false, true, true) => return found,
            (true, false, false) => return Some(max),
            (true, false, true) => {
                found = Some((max & !own) | lower);
                min = (min & !lower) | own;
            }
            _ => {}
        }
    }
    found
}

/// The digits below this one that belong to the same direction.
fn below(digit: u32) -> u32 {
    let axis = if digit.is_multiple_of(2) { ACROSS } else { !ACROSS };
    axis & ((1u32 << digit) - 1)
}

#[derive(Clone, Copy)]
struct Corner {
    /// Its place in its ring.
    index: u32,
    ring: u32,
    x: f64,
    y: f64,
    previous: u32,
    next: u32,
    /// Its place in the order along the curve.
    rank: u32,
}

/// The corners of all rings in one circle, so that the last of a ring is followed by the first
/// of the next.
struct Corners {
    all: Vec<Corner>,
    bounds: Rect,
    distance: Nm,
    /// The way along each ring to each of its points, and all around.
    along: Vec<Vec<f64>>,
    /// First and last corner of each ring.
    ends: Vec<(u32, u32)>,
    first: Option<u32>,
    /// All corners along a curve that keeps near points together, and where they are on it.
    order: Vec<u32>,
    places: Vec<u32>,
}

impl Corners {
    fn new(set: &PolySet, distance: Nm) -> Corners {
        let mut c = Corners {
            all: Vec::new(),
            bounds: set.bounds(),
            distance,
            along: Vec::new(),
            ends: vec![(NONE, NONE); set.polygons.len()],
            first: None,
            order: Vec::new(),
            places: Vec::new(),
        };
        let mut tail = NONE;
        for (i, p) in set.polygons.iter().enumerate() {
            let ring = &p.outline;
            let mut way = 0.0;
            let mut along = vec![0.0];
            along.extend((0..ring.len()).map(|i| {
                let to = ring[(i + 1) % ring.len()];
                way += (to - ring[i]).vec().length();
                way
            }));
            c.along.push(along);
            tail = c.add_ring(ring, i as u32, tail);
        }
        if tail == NONE {
            return c;
        }
        c.drop_repeats(tail);
        c.sort(tail);
        c.first = Some(c.all[tail as usize].next);
        let mut p = tail;
        loop {
            let Corner { ring, previous, next, .. } = c.all[p as usize];
            if c.all[previous as usize].ring != ring {
                c.ends[ring as usize].0 = p;
            }
            if c.all[next as usize].ring != ring {
                c.ends[ring as usize].1 = p;
            }
            p = next;
            if p == tail {
                return c;
            }
        }
    }

    /// Adds a ring's corners after `tail`, always in the same direction. Returns the last one.
    fn add_ring(&mut self, ring: &Ring, id: u32, mut tail: u32) -> u32 {
        let n = ring.len();
        let mut sum = 0.0;
        for i in 0..n {
            let (a, b) = (ring[i].vec(), ring[(i + 1) % n].vec());
            sum += (b.x - a.x) * (b.y + a.y);
        }
        let started = tail != NONE;
        let mut last: Option<Pt> = None;
        for i in 0..n {
            let i = if sum > 0.0 { n - 1 - i } else { i };
            let p = ring[i];
            if last.is_none_or(|l| l.distance_sq(p) > SAME_CORNER as i128) {
                tail = self.insert(i as u32, id, p, tail);
                last = Some(p);
            }
        }
        if tail != NONE && !started {
            let next = self.all[tail as usize].next;
            if next != tail && self.same_place(tail, next) {
                self.remove(next);
            }
        }
        tail
    }

    fn insert(&mut self, index: u32, ring: u32, p: Pt, last: u32) -> u32 {
        let new = self.all.len() as u32;
        let (previous, next) = if last == NONE { (new, new) } else { (last, self.all[last as usize].next) };
        let (x, y) = (p.x as f64, p.y as f64);
        self.all.push(Corner { index, ring, x, y, previous, next, rank: NONE });
        self.all[next as usize].previous = new;
        self.all[previous as usize].next = new;
        new
    }

    fn remove(&mut self, p: u32) {
        let Corner { previous, next, .. } = self.all[p as usize];
        self.all[next as usize].previous = previous;
        self.all[previous as usize].next = next;
    }

    fn same_place(&self, a: u32, b: u32) -> bool {
        let (a, b) = (&self.all[a as usize], &self.all[b as usize]);
        a.x == b.x && a.y == b.y
    }

    fn drop_repeats(&mut self, start: u32) {
        let mut p = self.all[start as usize].next;
        while p != start {
            let next = self.all[p as usize].next;
            if self.same_place(p, next) {
                let gone = p;
                p = self.all[p as usize].previous;
                self.remove(gone);
                if p == self.all[p as usize].next {
                    break;
                }
            }
            p = self.all[p as usize].next;
        }
    }

    fn sort(&mut self, start: u32) {
        let mut order = Vec::new();
        let mut p = start;
        loop {
            let c = self.all[p as usize];
            order.push((self.curve(c.x, c.y), p));
            p = c.next;
            if p == start {
                break;
            }
        }
        order.sort_by(|&(za, a), &(zb, b)| {
            let (a, b) = (&self.all[a as usize], &self.all[b as usize]);
            za.cmp(&zb).then(a.x.total_cmp(&b.x)).then(a.y.total_cmp(&b.y)).then(a.index.cmp(&b.index))
        });
        for (rank, &(_, p)) in order.iter().enumerate() {
            self.all[p as usize].rank = rank as u32;
        }
        (self.places, self.order) = order.into_iter().unzip();
    }

    /// The place of a point along a Z-order curve.
    fn curve(&self, x: f64, y: f64) -> u32 {
        let part = |v: f64, min: Nm, max: Nm| {
            let part = (v - min as f64) / (max - min) as f64;
            // As in KiCad, an empty box gives "not a number", which ends up as 0.
            let mut v = (part.clamp(0.0, 1.0) * 32767.0) as u32;
            v = (v | (v << 8)) & 0x00FF_00FF;
            v = (v | (v << 4)) & 0x0F0F_0F0F;
            v = (v | (v << 2)) & 0x3333_3333;
            (v | (v << 1)) & 0x5555_5555
        };
        let Rect { min, max } = self.bounds;
        part(x, min.x, max.x) | (part(y, min.y, max.y) << 1)
    }

    fn area(&self, a: u32, b: u32, c: u32) -> f64 {
        let [a, b, c] = [a, b, c].map(|i| &self.all[i as usize]);
        (b.y - a.y) * (c.x - b.x) - (b.x - a.x) * (c.y - b.y)
    }

    /// Whether a corner sticks out and nothing lies in the triangle that it makes with its
    /// neighbours `a` and `c`.
    fn is_ear(&self, a: u32, b: u32, c: u32, own_ring: bool) -> bool {
        if self.area(a, b, c) >= 0.0 {
            return false;
        }
        let [pa, pb, pc] = [a, b, c].map(|i| self.all[i as usize]);
        let blocks = |i: u32| {
            let p = &self.all[i as usize];
            let side = |a: &Corner, b: &Corner| (a.x - p.x) * (b.y - p.y) - (b.x - p.x) * (a.y - p.y) >= 0.0;
            (!own_ring || p.ring == pb.ring)
                && i != a
                && i != c
                && side(&pc, &pa)
                && side(&pa, &pb)
                && side(&pb, &pc)
                && self.area(p.previous, i, p.next) >= 0.0
        };
        let min = self.curve(pa.x.min(pb.x.min(pc.x)), pa.y.min(pb.y.min(pc.y)));
        let max = self.curve(pa.x.max(pb.x.max(pc.x)), pa.y.max(pb.y.max(pc.y)));
        !self.near(b, min, max, blocks)
    }

    /// Goes through the corners in the box between two places on the curve until `f` is true, first those after `p`
    /// and then those before it. Says if it was true for one.
    fn near(&self, p: u32, min: u32, max: u32, mut f: impl FnMut(u32) -> bool) -> bool {
        let places = &self.places[..];
        let is_inside = |z: u32| {
            let within = |axis: u32| (min & axis..=max & axis).contains(&(z & axis));
            within(ACROSS) && within(!ACROSS)
        };
        let rank = self.all[p as usize].rank as usize;
        let (mut at, mut missed) = (rank + 1, 0);
        while at < places.len() && places[at] <= max {
            if is_inside(places[at]) {
                if f(self.order[at]) {
                    return true;
                }
                missed = 0;
            } else if missed < PATIENCE {
                missed += 1;
            } else {
                let Some(z) = after(places[at], min, max) else { break };
                at += places[at..].partition_point(|&p| p < z);
                missed = 0;
                continue;
            }
            at += 1;
        }
        let (mut end, mut missed) = (rank, 0);
        while end > 0 && places[end - 1] >= min {
            if is_inside(places[end - 1]) {
                if f(self.order[end - 1]) {
                    return true;
                }
                missed = 0;
            } else if missed < PATIENCE {
                missed += 1;
            } else {
                let Some(z) = before(places[end - 1], min, max) else { break };
                end = places[..end].partition_point(|&p| p <= z);
                missed = 0;
                continue;
            }
            end -= 1;
        }
        false
    }

    fn is_ear_of_ring(&self, p: u32) -> bool {
        let Corner { ring, previous, next, .. } = self.all[p as usize];
        let (first, last) = self.ends[ring as usize];
        let a = if self.all[previous as usize].ring == ring { previous } else { last };
        let c = if self.all[next as usize].ring == ring { next } else { first };
        self.is_ear(a, p, c, true)
    }

    /// The nearest corner that sticks out and is not just a few steps along the same ring.
    fn nearest(&self, p: u32) -> Option<u32> {
        let own = &self.all[p as usize];
        let reach = self.distance as f64;
        let max = self.curve(own.x + reach, own.y + reach);
        let min = self.curve(own.x - reach, own.y - reach);
        let limit = self.distance as i64 * self.distance as i64;
        let (mut best, mut nearest) = (i64::MAX, None);
        self.near(p, min, max, |i| {
            let c = &self.all[i as usize];
            if c.ring == own.ring {
                let along = &self.along[c.ring as usize];
                let direct = (along[c.index as usize] - along[own.index as usize]).abs();
                if direct.min(along[along.len() - 1] - direct) < reach {
                    return false;
                }
            }
            let (dx, dy) = (c.x - own.x, c.y - own.y);
            let distance = (dx * dx + dy * dy) as i64;
            if distance > 0 && distance < limit && distance < best && self.is_ear_of_ring(i) {
                (best, nearest) = (distance, Some(i));
            }
            false
        });
        nearest
    }

    fn pairs(&self) -> BTreeSet<Pair> {
        let mut found = BTreeSet::new();
        let Some(first) = self.first else { return found };
        let mut seen: HashSet<u32> = HashSet::new();
        let mut at = self.all[first as usize].next;
        while at != first {
            let p = at;
            let Corner { previous, next, ring, index, .. } = self.all[p as usize];
            at = next;
            if !self.is_ear(previous, p, next, false) || seen.contains(&p) {
                continue;
            }
            let Some(q) = self.nearest(p) else { continue };
            seen.insert(p);
            let other = &self.all[q as usize];
            let pair = Pair { ring, other_ring: other.ring, corner: index, other: other.index };
            if !seen.contains(&q) && found.insert(pair) {
                // Two corners on each side of both are near enough to be joined too.
                for i in [p, q] {
                    let c = &self.all[i as usize];
                    let further = [self.all[c.previous as usize].previous, self.all[c.next as usize].next];
                    seen.extend([c.previous, c.next, i]);
                    seen.extend(further);
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Both ways of the curve against looking at each place of a small one.
    #[test]
    fn the_curve_comes_back_where_it_should() {
        let place = |x: u32, y: u32| (0..3).fold(0, |z, d| z | (x >> d & 1) << (2 * d) | (y >> d & 1) << (2 * d + 1));
        for corner in 0..64u32 * 64 {
            let (a, b) = (corner % 64, corner / 64);
            let (low, high) = ([a % 8, a / 8], [b % 8, b / 8]);
            if low[0] > high[0] || low[1] > high[1] {
                continue;
            }
            let mut inside: Vec<u32> =
                (low[0]..=high[0]).flat_map(|x| (low[1]..=high[1]).map(move |y| place(x, y))).collect();
            inside.sort_unstable();
            let (min, max) = (place(low[0], low[1]), place(high[0], high[1]));
            for z in (0..64).filter(|z| !inside.contains(z)) {
                assert_eq!(after(z, min, max), inside.iter().copied().find(|&i| i > z), "{z} {min} {max}");
                assert_eq!(before(z, min, max), inside.iter().rev().copied().find(|&i| i < z), "{z} {min} {max}");
            }
        }
    }
}
