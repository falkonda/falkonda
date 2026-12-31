//! Triangles as a net: what lies beside what, which of them lie in one plane, and where the net has gaps.
use crate::Mesh;
use kern_math::Vec3;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

/// Triangles lie in one plane if none of their corners is farther from it, in millimetres.
const FLAT: f64 = 1e-4;
/// Gaps with no more sides than this are closed.
const GAP: usize = 16;
/// Edges are one if the corners between them lie no farther beside it.
const STRAIGHT: f64 = 1e-5;

/// The side of a triangle: three to each, one after the other.
pub type Side = usize;
pub struct Net { pub p: Vec<Vec3>, pub t: Vec<[u32; 3]>, /** The same side as its neighbour has it. */ pub twin: Vec<Option<Side>> }
impl Net {
    pub fn new(m: &Mesh) -> Self {
        // Corners in the same place are one.
        let mut known: HashMap<[i64; 3], u32> = HashMap::new();
        let mut p = vec![];
        let to: Vec<u32> = m.corners.iter().map(|c| *known.entry([c.x, c.y, c.z].map(|v| (v * 1e6).round() as i64)).or_insert_with(|| { p.push(*c); p.len() as u32 - 1 })).collect();
        let t: Vec<[u32; 3]> = m.triangles.iter().map(|t| t.map(|c| to[c as usize])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
        let mut n = Self { p, twin: vec![None; 3 * t.len()], t };
        let mut at: HashMap<(u32, u32), Vec<Side>> = HashMap::new();
        for s in 0..n.twin.len() { at.entry(n.ends(s)).or_default().push(s); }
        for s in 0..n.twin.len() {
            let (a, b) = n.ends(s);
            if n.twin[s].is_some() || a > b { continue; }
            let Some(l) = at.get(&(b, a)) else { continue };
            // Where more than two triangles meet, the neighbour is the first one through the inside.
            let best = l.iter().copied().filter(|o| n.twin[*o].is_none()).min_by(|x, y| n.turn(s, *x).total_cmp(&n.turn(s, *y)));
            if let Some(o) = best { (n.twin[s], n.twin[o]) = (Some(o), Some(s)); }
        }
        n
    }
    pub fn ends(&self, s: Side) -> (u32, u32) { let t = self.t[s / 3]; (t[s % 3], t[(s + 1) % 3]) }
    pub fn at(&self, c: u32) -> Vec3 { self.p[c as usize] }
    /// Across a triangle, as long as twice its area.
    pub fn across(&self, t: usize) -> Vec3 { let [a, b, c] = self.t[t].map(|c| self.at(c)); (b - a).cross(c - a) }
    /// How far it is through the inside from the triangle of one side to that of another one.
    pub fn turn(&self, s: Side, o: Side) -> f64 {
        let (a, b) = self.ends(s);
        let Some(e) = (self.at(b) - self.at(a)).normalized() else { return 0.0 };
        let off = |s: Side| { let v = self.at(self.t[s / 3][(s + 2) % 3]) - self.at(a); v - e * v.dot(e) };
        let (x, y) = (off(s), e.cross(off(s)));
        let v = off(o);
        // The triangle runs against the clock seen from outside, so the inside is on the other side of `y`'s turn.
        let turn = (-v.dot(y)).atan2(v.dot(x));
        if turn <= 0.0 { turn + std::f64::consts::TAU } else { turn }
    }
    /// Triangles for the small gaps, or for `all` of them, and how many gaps that are.
    pub fn gaps(&self, all: bool) -> (Vec<[u32; 3]>, usize) {
        let mut to: HashMap<u32, Vec<u32>> = HashMap::new();
        // Around a gap it goes the other way than around the triangles beside it.
        for s in (0..self.twin.len()).filter(|s| self.twin[*s].is_none()) { let (a, b) = self.ends(s); to.entry(b).or_default().push(a); }
        let mut starts: Vec<u32> = to.keys().copied().collect();
        starts.sort_unstable();
        let (mut out, mut count) = (vec![], 0);
        for first in starts {
            while let Some(mut at) = to.get_mut(&first).and_then(Vec::pop) {
                let mut ring = vec![first];
                while at != first {
                    // a rim that touches itself is two
                    if all && let Some(k) = ring.iter().position(|c| *c == at) { let l = ring.split_off(k); if l.len() > 2 { count += 1; out.extend(self.filled(&l).unwrap_or_else(|| self.stretched(&l))); } }
                    ring.push(at); let Some(n) = to.get_mut(&at).and_then(Vec::pop) else { ring.clear(); break }; at = n; }
                if all && ring.len() > 3 { count += 1; out.extend(self.filled(&ring).unwrap_or_else(|| self.stretched(&ring))); continue; }
                if !(3..=GAP).contains(&ring.len()) { continue; }
                count += 1;
                out.extend((1..ring.len() - 1).map(|i| [ring[0], ring[i], ring[i + 1]]));
            }
        }
        (out, count)
    }
    /// Triangles over a gap that is flat from nowhere: always the shortest way across.
    fn stretched(&self, ring: &[u32]) -> Vec<[u32; 3]> {
        let mut left = ring.to_vec();
        let mut out = vec![];
        while left.len() > 3 {
            let k = left.len();
            let across = |i: usize| self.at(left[(i + k - 1) % k]).dist(self.at(left[(i + 1) % k]));
            let i = (0..k).min_by(|a, b| across(*a).total_cmp(&across(*b))).unwrap_or(0);
            out.push([left[(i + k - 1) % k], left[i], left[(i + 1) % k]]);
            left.remove(i);
        }
        if let [a, b, c] = left[..] { out.push([a, b, c]); }
        out
    }
    /// Triangles over a gap, seen from the side from which it is widest: one ear after the other is cut off. None if its rim crosses itself there.
    fn filled(&self, ring: &[u32]) -> Option<Vec<[u32; 3]>> {
        let p: Vec<Vec3> = ring.iter().map(|c| self.at(*c)).collect();
        let n = (1..p.len() - 1).fold(Vec3::ZERO, |s, i| s + (p[i] - p[0]).cross(p[i + 1] - p[0])).normalized()?;
        let x = n.cross(if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }).normalized()?;
        let y = n.cross(x);
        let q: Vec<[f64; 2]> = p.iter().map(|v| [v.dot(x), v.dot(y)]).collect();
        let turn = |a: usize, b: usize, c: usize| (q[b][0] - q[a][0]) * (q[c][1] - q[a][1]) - (q[b][1] - q[a][1]) * (q[c][0] - q[a][0]);
        let mut left: Vec<usize> = (0..q.len()).collect();
        let mut out = vec![];
        while left.len() > 3 {
            let k = left.len();
            // the best ear: no other corner in it, and as little pointed as there is
            let ear = (0..k).filter_map(|i| {
                let (a, b, c) = (left[(i + k - 1) % k], left[i], left[(i + 1) % k]);
                let t = turn(a, b, c);
                if t <= 0.0 || left.iter().any(|j| *j != a && *j != b && *j != c && turn(a, b, *j) >= 0.0 && turn(b, c, *j) >= 0.0 && turn(c, a, *j) >= 0.0) { return None; }
                let long = p[a].dist(p[b]).max(p[b].dist(p[c])).max(p[c].dist(p[a]));
                Some((t / (long * long), i))
            }).max_by(|a, b| a.0.total_cmp(&b.0))?.1;
            out.push([ring[left[(ear + k - 1) % k]], ring[left[ear]], ring[left[(ear + 1) % k]]]);
            left.remove(ear);
        }
        out.push([ring[left[0]], ring[left[1]], ring[left[2]]]);
        Some(out)
    }
    /// The side after this one around the same triangle.
    pub fn next(s: Side) -> Side { if s % 3 == 2 { s - 2 } else { s + 1 } }

    /// The flat face that each triangle belongs to, and the plane of each face.
    pub fn faces(&self) -> (Vec<usize>, Vec<(Vec3, Vec3)>) {
        let mut order: Vec<(f64, usize)> = (0..self.t.len()).map(|t| (self.across(t).norm(), t)).collect();
        order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let (mut of, mut planes) = (vec![usize::MAX; self.t.len()], vec![]);
        for (_, seed) in order {
            if of[seed] != usize::MAX { continue; }
            let (o, n) = (self.at(self.t[seed][0]), self.across(seed).normalized().unwrap_or(Vec3::Z));
            let mut open = vec![seed];
            of[seed] = planes.len();
            while let Some(t) = open.pop() {
                for s in 3 * t..3 * t + 3 {
                    let Some(q) = self.twin[s].map(|o| o / 3) else { continue };
                    if of[q] != usize::MAX || self.across(q).dot(n) <= 0.0 || self.t[q].iter().any(|c| (self.at(*c) - o).dot(n).abs() > FLAT) { continue; }
                    of[q] = planes.len();
                    open.push(q);
                }
            }
            planes.push((o, n));
        }
        (of, planes)
    }
    /// The rims of every face, from side to side.
    pub fn rings(&self, of: &[usize], count: usize) -> Vec<Vec<Vec<Side>>> {
        let edge = |s: Side| self.twin[s].is_none_or(|o| of[o / 3] != of[s / 3]);
        // Around a face it goes through its triangles at each corner.
        let after = |s: Side| { let mut n = Self::next(s); let mut left = self.twin.len(); while !edge(n) && left > 0 { n = Self::next(self.twin[n].unwrap_or(n)); left -= 1; } n };
        let mut rings: Vec<Vec<Vec<Side>>> = vec![vec![]; count];
        let mut seen = vec![false; self.twin.len()];
        for s in (0..seen.len()).filter(|s| edge(*s)) {
            let (mut ring, mut at) = (vec![], s);
            while !seen[at] { seen[at] = true; ring.push(at); at = after(at); }
            if !ring.is_empty() { rings[of[s / 3]].push(ring); }
        }
        rings
    }
    /// The groups of triangles that hang together: one number for each triangle.
    pub fn pieces(&self) -> (Vec<usize>, usize) {
        let (mut of, mut count) = (vec![usize::MAX; self.t.len()], 0);
        for seed in 0..self.t.len() {
            if of[seed] != usize::MAX { continue; }
            let mut open = vec![seed];
            of[seed] = count;
            while let Some(t) = open.pop() { for s in 3 * t..3 * t + 3 { if let Some(q) = self.twin[s].map(|o| o / 3) && of[q] == usize::MAX { of[q] = count; open.push(q); } } }
            count += 1;
        }
        (of, count)
    }
}

/// How far a point lies beside a line.
pub fn beside(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let (d, v) = (b - a, p - a);
    let k = if d.dot(d) > 0.0 { (v.dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
    (v - d * k).norm()
}
/// Keeps the corners of a line of points that it cannot do without.
pub fn needed(l: &[(u32, Vec3)], keep: &mut [bool]) {
    let (Some(a), Some(b)) = (l.first(), l.last()) else { return };
    let Some((i, far)) = l.iter().enumerate().map(|(i, p)| (i, beside(p.1, a.1, b.1))).max_by(|x, y| x.1.total_cmp(&y.1)) else { return };
    if far <= STRAIGHT || i == 0 || i + 1 == l.len() { return; }
    keep[l[i].0 as usize] = true;
    needed(&l[..=i], keep);
    needed(&l[i..], keep);
}

/// Planes that a corner belongs to, as the sum of the squares of the distances to all of them.
#[derive(Clone, Copy, Default)]
struct Planes([f64; 10]);
impl Planes {
    pub fn of(n: Vec3, d: f64) -> Self { Self([n.x * n.x, n.x * n.y, n.x * n.z, n.x * d, n.y * n.y, n.y * n.z, n.y * d, n.z * n.z, n.z * d, d * d]) }
    pub fn add(&mut self, o: &Self) { for (a, b) in self.0.iter_mut().zip(o.0) { *a += b; } }
    /// No smaller than the distance to the farthest one.
    pub fn far(&self, p: Vec3) -> f64 {
        let [xx, xy, xz, xd, yy, yz, yd, zz, zd, dd] = self.0;
        (xx * p.x * p.x + yy * p.y * p.y + zz * p.z * p.z + 2.0 * (xy * p.x * p.y + xz * p.x * p.z + yz * p.y * p.z + xd * p.x + yd * p.y + zd * p.z) + dd).max(0.0).sqrt()
    }
}
/// The same closed skin with fewer triangles. A corner is drawn onto one beside it as long as it stays within `off` of all the planes
/// that met in both, and as long as no triangle turns over.
pub fn coarser(p: &[Vec3], t: &[[u32; 3]], off: f64) -> Vec<[u32; 3]> {
    // Near the middle, so that the squares keep their last digits.
    let mid = p.iter().fold(Vec3::ZERO, |a, b| a + *b) * (1.0 / p.len().max(1) as f64);
    let at = |c: u32| p[c as usize] - mid;
    let across = |t: [u32; 3]| { let [a, b, c] = t.map(at); (b - a).cross(c - a) };
    let mut t: Vec<Option<[u32; 3]>> = t.iter().copied().map(Some).collect();
    let (mut round, mut planes) = (vec![vec![]; p.len()], vec![Planes::default(); p.len()]);
    for (i, q) in t.iter().flatten().enumerate() {
        let n = across(*q).normalized();
        for c in q { round[*c as usize].push(i); if let Some(n) = n { planes[*c as usize].add(&Planes::of(n, -n.dot(at(*c)))); } }
    }
    let cost = |planes: &[Planes], a: u32, b: u32| { let mut s = planes[a as usize]; s.add(&planes[b as usize]); s.far(at(b)) };
    let mut heap: BinaryHeap<Reverse<(u64, u32, u32)>> = BinaryHeap::new();
    // Distances are never negative, and then their bits stand in the same order as they do.
    let push = |heap: &mut BinaryHeap<_>, planes: &[Planes], a: u32, b: u32| { let c = cost(planes, a, b); if c <= off { heap.push(Reverse((c.to_bits(), a, b))); } };
    for q in t.iter().flatten() { for i in 0..3 { let (a, b) = (q[i], q[(i + 1) % 3]); push(&mut heap, &planes, a, b); push(&mut heap, &planes, b, a); } }
    while let Some(Reverse((c, a, b))) = heap.pop() {
        if cost(&planes, a, b).to_bits() != c || round[a as usize].is_empty() || round[b as usize].is_empty() { continue; }
        let beside = |c: u32| { let mut l: Vec<u32> = round[c as usize].iter().filter_map(|i| t[*i]).flatten().filter(|o| *o != c).collect(); l.sort_unstable(); l.dedup(); l };
        let (na, nb) = (beside(a), beside(b));
        // One fan of triangles around each, which share two others: only then it stays a skin.
        if na.len() != round[a as usize].len() || nb.len() != round[b as usize].len() || na.binary_search(&b).is_err() || na.iter().filter(|c| nb.binary_search(c).is_ok()).count() != 2 { continue; }
        let moved = |q: [u32; 3]| q.map(|c| if c == a { b } else { c });
        let fine = round[a as usize].iter().filter_map(|i| t[*i]).filter(|q| !q.contains(&b)).all(|q| {
            let (was, is) = (across(q), across(moved(q)));
            is.norm() > 1e-9 && was.dot(is) > 0.5 * was.norm() * is.norm()
        });
        if !fine { continue; }
        for i in std::mem::take(&mut round[a as usize]) {
            let Some(q) = t[i] else { continue };
            if q.contains(&b) { t[i] = None; for c in q { round[c as usize].retain(|j| *j != i); } } else { t[i] = Some(moved(q)); round[b as usize].push(i); }
        }
        let s = planes[a as usize];
        planes[b as usize].add(&s);
        let next: Vec<u32> = nb.into_iter().chain(na).filter(|c| *c != a && *c != b).collect();
        for c in next { push(&mut heap, &planes, b, c); push(&mut heap, &planes, c, b); }
    }
    t.into_iter().flatten().collect()
}

/// Whether a point lies inside a group of triangles: a line from it goes through them an odd number of times.
pub fn inside(net: &Net, p: Vec3, of: impl Fn(usize) -> bool) -> bool {
    let d = Vec3::new(0.5377, 0.2861, 0.7931);
    (0..net.t.len()).filter(|t| of(*t)).filter(|t| {
        let [a, b, c] = net.t[*t].map(|c| net.at(c));
        let (u, v) = (b - a, c - a);
        let h = d.cross(v);
        let k = u.dot(h);
        if k.abs() < 1e-14 { return false; }
        let s = p - a;
        let x = s.dot(h) / k;
        let q = s.cross(u);
        let y = d.dot(q) / k;
        x >= 0.0 && y >= 0.0 && x + y <= 1.0 && v.dot(q) / k > 0.0
    }).count() % 2 == 1
}
