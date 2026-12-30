//! Bodies that are only triangles, such as an STL file that was brought in. Those of Fusion come from cadmpeg. A SolidWorks file has them in blocks of their own,
//! `MeshData/Config-0-Mesh-74`: the number of corners, each with 44 bytes, a few more numbers, and the number of triangles, each
//! with 120 bytes and three numbers of corners. Everything is in metres.
//!
//! The app only knows solids. So triangles that lie in one plane become one flat face, with straight edges and holes, and all of them together
//! are a solid that can be cut, joined and measured like any other.
use crate::solid::Solid;
use crate::unread::blocks;
use cadmpeg_ir::CadIr;
use cadmpeg_ir::ids::{BodyId, TessellationId};
use cadmpeg_ir::math::Point3;
use cadmpeg_ir::tessellation::{Meshed, Tessellation, TessellationMesh};
use kern_math::Vec3;
use kern_occt::Occt;
use kern_script::{Kernel, kernel::Ctx};
use rayon::prelude::*;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::fmt::Write;

const NAME: &str = "MeshData/";
/// Before every corner and before the direction of every triangle stands the same, but for the fourth number. The last one is
/// how many numbers follow.
const CORNER: [i32; 5] = [2, -2, -2, 1, 3];
const TRIANGLE: [i32; 5] = [2, -2, -2, 2, 3];
const CORNER_LEN: usize = 44;
const TRIANGLE_LEN: usize = 120;
/// Triangles lie in one plane if none of their corners is farther from it, in millimetres.
const FLAT: f64 = 1e-4;
/// Gaps with no more sides than this are closed.
const GAP: usize = 16;
/// A mesh with more faces than this is made coarser, step by step up to the last of these distances in millimetres. Every face costs the
/// kernel about as much as one of a real part.
const MANY: usize = 2500;
const COARSER: [f64; 4] = [0.005, 0.01, 0.02, 0.05];
/// Edges are one if the corners between them lie no farther beside it.
const STRAIGHT: f64 = 1e-5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh { pub corners: Vec<Vec3>, pub triangles: Vec<[u32; 3]> }

/// All meshes in a file.
pub fn all(bytes: &[u8]) -> Vec<Mesh> { blocks(bytes).filter(|b| b.name().starts_with(NAME)).filter_map(|b| read(&b.open()?)).collect() }

fn read(b: &[u8]) -> Option<Mesh> {
    let int = |at: usize| Some(i32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?));
    let real = |at: usize| Some(f64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?)).filter(|v| v.is_finite());
    let starts = |at: usize, what: &[i32; 5]| (0..5).all(|i| int(at + 4 * i) == Some(what[i]));
    let find = |from: usize, what: &[i32; 5]| (from..from + 1024).find(|at| starts(*at, what));
    let first = find(4, &CORNER)?;
    let n = usize::try_from(int(first - 4)?).ok()?;
    let mut m = Mesh::default();
    for i in 0..n {
        let at = first + CORNER_LEN * i;
        if !starts(at, &CORNER) { return None; }
        m.corners.push(Vec3::new(real(at + 20)?, real(at + 28)?, real(at + 36)?) * 1000.0);
    }
    let first = find(first + CORNER_LEN * n, &TRIANGLE)?;
    for i in 0..usize::try_from(int(first - 8)?).ok()? {
        let at = first + TRIANGLE_LEN * i;
        if !starts(at, &TRIANGLE) { return None; }
        let of = |k: usize| u32::try_from(int(at + 44 + 24 * k)?).ok().filter(|c| (*c as usize) < n);
        m.triangles.push([of(0)?, of(1)?, of(2)?]);
    }
    Some(m)
}

const ID: &str = "exchange:mesh:body#";
/// A mesh as one of the records of a file, for [`bodies`] to find it there.
pub fn kept(number: usize, m: &Mesh) -> Option<Tessellation> {
    let corners = m.corners.iter().map(|c| Point3 { x: c.x, y: c.y, z: c.z }).collect();
    Tessellation::new(TessellationId::mint(format!("{ID}{number}")).ok()?, TessellationMesh::List { vertices: corners, triangles: m.triangles.clone() }, vec![]).ok()
}
/// Whether it is a body by itself: one of these, or a mesh of Fusion as it is now. All others only show what a solid looks like.
fn own(t: &Tessellation) -> bool { t.state.is_none() && (t.id.as_str().starts_with(ID) || matches!(t.of, Meshed::Definition { .. })) }
/// Whether a file has such a mesh.
pub fn any(ir: &CadIr) -> bool { ir.model.tessellations.iter().any(own) }
/// The solids of one mesh, how many small gaps were closed in it, and how far it was made coarser. A mesh with large gaps is only a skin.
pub type Body = Result<(Vec<Solid>, usize, Option<f64>), Made>;
/// What the meshes of a file are here.
pub fn bodies(ir: &CadIr) -> Vec<Body> {
    let all: Vec<_> = ir.model.tessellations.iter().filter(|t| own(t)).collect();
    all.into_par_iter().enumerate().filter_map(|(n, t)| {
        let d = made(&Mesh { corners: t.mesh().vertices().iter().map(|p| { let p = p.get(); Vec3::new(p.x, p.y, p.z) }).collect(), triangles: t.mesh().triangles() })?;
        let l = if d.closed { Occt.read(&Ctx::new(0, Default::default()), d.text.as_bytes()).ok() } else { None };
        let Some(l) = l.filter(|l| !l.is_empty() && l.iter().all(|b| !b.sheet)) else { return Some(Err(d)) };
        let (name, hidden) = match &t.of { Meshed::Definition { name, visible, .. } => (name.as_ref().map(|n| n.as_str().to_string()), *visible == Some(false)), _ => (None, false) };
        Some(Ok((l.into_iter().enumerate().filter_map(|(i, body)| Some(Solid { id: BodyId::mint(format!("exchange:mesh:solid#{n}-{i}")).ok()?, name: name.clone(), hidden, body })).collect(), d.gaps, d.off)))
    }).collect()
}

/// What became of a mesh: a STEP text, whether it is closed, how many faces it has, and how many small gaps were closed.
pub struct Made { pub text: String, pub closed: bool, pub faces: usize, pub gaps: usize, /** How far the faces may lie beside the triangles, if there were too many of them. */ pub off: Option<f64> }

/// The side of a triangle: three to each, one after the other.
type Side = usize;
struct Net { p: Vec<Vec3>, t: Vec<[u32; 3]>, /** The same side as its neighbour has it. */ twin: Vec<Option<Side>> }
impl Net {
    fn new(m: &Mesh) -> Self {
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
    fn ends(&self, s: Side) -> (u32, u32) { let t = self.t[s / 3]; (t[s % 3], t[(s + 1) % 3]) }
    fn at(&self, c: u32) -> Vec3 { self.p[c as usize] }
    /// Across a triangle, as long as twice its area.
    fn across(&self, t: usize) -> Vec3 { let [a, b, c] = self.t[t].map(|c| self.at(c)); (b - a).cross(c - a) }
    /// How far it is through the inside from the triangle of one side to that of another one.
    fn turn(&self, s: Side, o: Side) -> f64 {
        let (a, b) = self.ends(s);
        let Some(e) = (self.at(b) - self.at(a)).normalized() else { return 0.0 };
        let off = |s: Side| { let v = self.at(self.t[s / 3][(s + 2) % 3]) - self.at(a); v - e * v.dot(e) };
        let (x, y) = (off(s), e.cross(off(s)));
        let v = off(o);
        // The triangle runs against the clock seen from outside, so the inside is on the other side of `y`'s turn.
        let turn = (-v.dot(y)).atan2(v.dot(x));
        if turn <= 0.0 { turn + std::f64::consts::TAU } else { turn }
    }
    /// Triangles for the small gaps, and how many gaps that are. Of a large one nobody knows what belongs there.
    fn gaps(&self) -> (Vec<[u32; 3]>, usize) {
        let mut to: HashMap<u32, Vec<u32>> = HashMap::new();
        // Around a gap it goes the other way than around the triangles beside it.
        for s in (0..self.twin.len()).filter(|s| self.twin[*s].is_none()) { let (a, b) = self.ends(s); to.entry(b).or_default().push(a); }
        let mut starts: Vec<u32> = to.keys().copied().collect();
        starts.sort_unstable();
        let (mut out, mut count) = (vec![], 0);
        for first in starts {
            while let Some(mut at) = to.get_mut(&first).and_then(Vec::pop) {
                let mut ring = vec![first];
                while at != first { ring.push(at); let Some(n) = to.get_mut(&at).and_then(Vec::pop) else { ring.clear(); break }; at = n; }
                if !(3..=GAP).contains(&ring.len()) { continue; }
                count += 1;
                out.extend((1..ring.len() - 1).map(|i| [ring[0], ring[i], ring[i + 1]]));
            }
        }
        (out, count)
    }
    /// The side after this one around the same triangle.
    fn next(s: Side) -> Side { if s % 3 == 2 { s - 2 } else { s + 1 } }

    /// The flat face that each triangle belongs to, and the plane of each face.
    fn faces(&self) -> (Vec<usize>, Vec<(Vec3, Vec3)>) {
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
    fn rings(&self, of: &[usize], count: usize) -> Vec<Vec<Vec<Side>>> {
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
    fn pieces(&self) -> (Vec<usize>, usize) {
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
fn beside(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let (d, v) = (b - a, p - a);
    let k = if d.dot(d) > 0.0 { (v.dot(d) / d.dot(d)).clamp(0.0, 1.0) } else { 0.0 };
    (v - d * k).norm()
}
/// Keeps the corners of a line of points that it cannot do without.
fn needed(l: &[(u32, Vec3)], keep: &mut [bool]) {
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
    fn of(n: Vec3, d: f64) -> Self { Self([n.x * n.x, n.x * n.y, n.x * n.z, n.x * d, n.y * n.y, n.y * n.z, n.y * d, n.z * n.z, n.z * d, d * d]) }
    fn add(&mut self, o: &Self) { for (a, b) in self.0.iter_mut().zip(o.0) { *a += b; } }
    /// No smaller than the distance to the farthest one.
    fn far(&self, p: Vec3) -> f64 {
        let [xx, xy, xz, xd, yy, yz, yd, zz, zd, dd] = self.0;
        (xx * p.x * p.x + yy * p.y * p.y + zz * p.z * p.z + 2.0 * (xy * p.x * p.y + xz * p.x * p.z + yz * p.y * p.z + xd * p.x + yd * p.y + zd * p.z) + dd).max(0.0).sqrt()
    }
}
/// The same closed skin with fewer triangles. A corner is drawn onto one beside it as long as it stays within `off` of all the planes
/// that met in both, and as long as no triangle turns over.
fn coarser(p: &[Vec3], t: &[[u32; 3]], off: f64) -> Vec<[u32; 3]> {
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

/// Makes flat faces out of the triangles.
pub fn made(m: &Mesh) -> Option<Made> {
    let mut net = Net::new(m);
    if net.t.is_empty() { return None; }
    let (more, gaps) = net.gaps();
    if gaps > 0 { net = Net::new(&Mesh { corners: net.p, triangles: net.t.into_iter().chain(more).collect() }); }
    let closed = net.twin.iter().all(Option::is_some);
    let (mut of, mut planes) = net.faces();
    let (mut off, before) = (None, (net.p.clone(), net.t.clone()));
    for d in COARSER {
        if planes.len() <= MANY || !closed { break; }
        let new = Net::new(&Mesh { corners: before.0.clone(), triangles: coarser(&before.0, &before.1, d) });
        if new.t.is_empty() || new.twin.iter().any(Option::is_none) { break; }
        ((of, planes), net, off) = (new.faces(), new, Some(d));
    }
    let mut rings = net.rings(&of, planes.len());
    // A face whose rim comes back to a corner it had before is none for the kernel. Its triangles are.
    let pinched: Vec<bool> = rings.iter().map(|l| l.iter().any(|r| { let mut c: Vec<u32> = r.iter().map(|s| net.ends(*s).0).collect(); c.sort_unstable(); c.windows(2).any(|w| w[0] == w[1]) })).collect();
    if pinched.contains(&true) {
        for (t, f) in of.iter_mut().enumerate() { if pinched[*f] { *f = planes.len(); planes.push((net.at(net.t[t][0]), net.across(t).normalized().unwrap_or(Vec3::Z))); } }
        rings = net.rings(&of, planes.len());
    }
    // A corner goes if only two faces meet there and the edge runs on straight.
    let mut out: Vec<Vec<Side>> = vec![vec![]; net.p.len()];
    for s in rings.iter().flatten().flatten() { out[net.ends(*s).0 as usize].push(*s); }
    let other = |s: Side| net.twin[s].map(|o| of[o / 3]);
    let plain = |c: u32| match out[c as usize][..] { [a, b] => other(a) == Some(of[b / 3]) && other(b) == Some(of[a / 3]), _ => false };
    let mut keep: Vec<bool> = (0..net.p.len() as u32).map(|c| !plain(c)).collect();
    for r in rings.iter().flatten() {
        let p = |i: usize| { let c = net.ends(r[i % r.len()]).0; (c, net.at(c)) };
        let first = match (0..r.len()).find(|i| keep[p(*i).0 as usize]) { Some(i) => i, None => {
            // A ring without a corner gets two, as far apart as they can be.
            let far = (0..r.len()).max_by(|a, b| p(*a).1.dist(p(0).1).total_cmp(&p(*b).1.dist(p(0).1))).unwrap_or(0);
            keep[p(0).0 as usize] = true;
            keep[p(far).0 as usize] = true;
            0
        } };
        let mut line = vec![p(first)];
        for i in first + 1..=first + r.len() { line.push(p(i)); if keep[p(i).0 as usize] { needed(&line, &mut keep); line = vec![p(i)]; } }
    }
    // A face needs three corners. A thin one may have lost some.
    loop {
        let thin: Vec<u32> = rings.iter().flatten().filter(|r| r.iter().filter(|s| keep[net.ends(**s).0 as usize]).count() < 3).flatten().map(|s| net.ends(*s).0).filter(|c| !keep[*c as usize]).collect();
        if thin.is_empty() { break; }
        for c in thin { keep[c as usize] = true; }
    }
    let (piece, count) = net.pieces();
    Some(Made { text: Text::default().whole(&net, &planes, &rings, &keep, &piece, count, closed), closed, faces: rings.iter().filter(|r| !r.is_empty()).count(), gaps, off })
}

/// Whether a point lies inside a group of triangles: a line from it goes through them an odd number of times.
fn inside(net: &Net, p: Vec3, of: impl Fn(usize) -> bool) -> bool {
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

#[derive(Default)]
struct Text { out: String, last: usize }
impl Text {
    fn put(&mut self, what: std::fmt::Arguments<'_>) -> usize { self.last += 1; let _ = writeln!(self.out, "#{}={what};", self.last); self.last }
    fn triple(&mut self, what: &str, v: Vec3) -> usize { self.put(format_args!("{what}('',({:?},{:?},{:?}))", v.x, v.y, v.z)) }
    #[allow(clippy::too_many_arguments)]
    fn whole(mut self, net: &Net, planes: &[(Vec3, Vec3)], rings: &[Vec<Vec<Side>>], keep: &[bool], piece: &[usize], count: usize, closed: bool) -> String {
        let (mut points, mut edges): (HashMap<u32, usize>, HashMap<Side, usize>) = Default::default();
        let mut shells: Vec<Vec<usize>> = vec![vec![]; count];
        for ((o, n), rings) in planes.iter().zip(rings) {
            let Some(first) = rings.first().and_then(|r| r.first()) else { continue };
            let mut bounds = vec![];
            for r in rings {
                let Some(from) = r.iter().position(|s| keep[net.ends(*s).0 as usize]) else { continue };
                let (mut ring, mut i, mut area) = (vec![], 0, Vec3::ZERO);
                while i < r.len() {
                    let at = |i: usize| r[(from + i) % r.len()];
                    let a = net.ends(at(i)).0;
                    // The edge is told by the first of all sides along it: the face on the other side finds the same one.
                    let mut id = usize::MAX;
                    loop { let s = at(i); id = id.min(net.twin[s].map_or(s, |o| o.min(s))); i += 1; if keep[net.ends(s).1 as usize] || i >= r.len() { break; } }
                    let b = net.ends(at(i - 1)).1;
                    area = area + (net.at(a) - *o).cross(net.at(b) - *o);
                    let e = if let Some(e) = edges.get(&id) { *e } else {
                        let [x, y] = [a.min(b), a.max(b)];
                        let ends = [x, y].map(|c| *points.entry(c).or_insert_with(|| { let p = self.triple("CARTESIAN_POINT", net.at(c)); self.put(format_args!("VERTEX_POINT('',#{p})")) }));
                        let way = net.at(y) - net.at(x);
                        let (p, d) = (self.triple("CARTESIAN_POINT", net.at(x)), self.triple("DIRECTION", way.normalized().unwrap_or(Vec3::X)));
                        let v = self.put(format_args!("VECTOR('',#{d},1.)"));
                        let l = self.put(format_args!("LINE('',#{p},#{v})"));
                        let e = self.put(format_args!("EDGE_CURVE('',#{},#{},#{l},.T.)", ends[0], ends[1]));
                        edges.insert(id, e);
                        e
                    };
                    ring.push(self.put(format_args!("ORIENTED_EDGE('',*,*,#{e},{})", if a < b { ".T." } else { ".F." })));
                }
                let l = self.put(format_args!("EDGE_LOOP('',({}))", list(&ring)));
                bounds.push((area.dot(*n), l));
            }
            bounds.sort_by(|a, b| b.0.total_cmp(&a.0));
            let bounds: Vec<usize> = bounds.iter().enumerate().map(|(i, b)| self.put(format_args!("{}('',#{},.T.)", if i == 0 { "FACE_OUTER_BOUND" } else { "FACE_BOUND" }, b.1))).collect();
            let (p, z) = (self.triple("CARTESIAN_POINT", *o), self.triple("DIRECTION", *n));
            let x = self.triple("DIRECTION", n.cross(if n.x.abs() < 0.9 { Vec3::X } else { Vec3::Y }).normalized().unwrap_or(Vec3::X));
            let a = self.put(format_args!("AXIS2_PLACEMENT_3D('',#{p},#{z},#{x})"));
            let s = self.put(format_args!("PLANE('',#{a})"));
            shells[piece[first / 3]].push(self.put(format_args!("ADVANCED_FACE('',({}),#{s},.T.)", list(&bounds))));
        }
        let kind = if closed { "CLOSED_SHELL" } else { "OPEN_SHELL" };
        let whole: Vec<usize> = shells.iter().map(|f| self.put(format_args!("{kind}('',({}))", list(f)))).collect();
        let items = if closed { self.solids(net, piece, &whole) } else { let l = list(&whole); vec![self.put(format_args!("SHELL_BASED_SURFACE_MODEL('',({l}))"))] };
        self.end(&items, closed)
    }
    /// A solid for every skin, and the hollows in the solid around them.
    fn solids(&mut self, net: &Net, piece: &[usize], shells: &[usize]) -> Vec<usize> {
        let mut volume = vec![0.0; shells.len()];
        let mut first = vec![0; shells.len()];
        for t in (0..net.t.len()).rev() { let [a, b, c] = net.t[t].map(|c| net.at(c)); volume[piece[t]] += a.dot(b.cross(c)) / 6.0; first[piece[t]] = t; }
        // What has no volume is a scrap of the program that made the triangles.
        for v in &mut volume { if v.abs() < 1e-6 { *v = 0.0; } }
        let mut hollows: Vec<Vec<usize>> = vec![vec![]; shells.len()];
        for (i, v) in volume.iter().enumerate().filter(|v| *v.1 < 0.0) {
            let p = net.at(net.t[first[i]][0]);
            let around = (0..shells.len()).filter(|j| volume[*j] > v.abs() && inside(net, p, |t| piece[t] == *j)).min_by(|a, b| volume[*a].total_cmp(&volume[*b]));
            if let Some(j) = around { hollows[j].push(i); }
        }
        let mut out = vec![];
        for i in 0..shells.len() {
            // A hollow in nothing is a solid that was turned inside out.
            if volume[i] < 0.0 && !hollows.iter().any(|h| h.contains(&i)) { let s = self.put(format_args!("ORIENTED_CLOSED_SHELL('',*,#{},.F.)", shells[i])); out.push(self.put(format_args!("MANIFOLD_SOLID_BREP('',#{s})"))); }
            if volume[i] <= 0.0 { continue; }
            if hollows[i].is_empty() { out.push(self.put(format_args!("MANIFOLD_SOLID_BREP('',#{})", shells[i]))); continue; }
            let inner: Vec<usize> = hollows[i].iter().map(|h| self.put(format_args!("ORIENTED_CLOSED_SHELL('',*,#{},.T.)", shells[*h]))).collect();
            out.push(self.put(format_args!("BREP_WITH_VOIDS('',#{},({}))", shells[i], list(&inner))));
        }
        out
    }
    fn end(mut self, items: &[usize], closed: bool) -> String {
        let l = self.put(format_args!("(LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.))"));
        let a = self.put(format_args!("(NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.))"));
        let s = self.put(format_args!("(NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT())"));
        let u = self.put(format_args!("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-04),#{l},'distance_accuracy_value','')"));
        let c = self.put(format_args!("(GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{u})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{l},#{a},#{s})) REPRESENTATION_CONTEXT('',''))"));
        let shape = self.put(format_args!("{}('',({}),#{c})", if closed { "ADVANCED_BREP_SHAPE_REPRESENTATION" } else { "MANIFOLD_SURFACE_SHAPE_REPRESENTATION" }, list(items)));
        let app = self.put(format_args!("APPLICATION_CONTEXT('automotive design')"));
        let pc = self.put(format_args!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
        let p = self.put(format_args!("PRODUCT('Mesh','Mesh','',(#{pc}))"));
        let f = self.put(format_args!("PRODUCT_DEFINITION_FORMATION('','',#{p})"));
        let dc = self.put(format_args!("PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"));
        let d = self.put(format_args!("PRODUCT_DEFINITION('design','',#{f},#{dc})"));
        let ds = self.put(format_args!("PRODUCT_DEFINITION_SHAPE('','',#{d})"));
        self.put(format_args!("SHAPE_DEFINITION_REPRESENTATION(#{ds},#{shape})"));
        format!("ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\nFILE_NAME('','',(''),(''),'','','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 1 1 1 1 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n", self.out)
    }
}
fn list(l: &[usize]) -> String { l.iter().map(|i| format!("#{i}")).collect::<Vec<_>>().join(",") }

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::Measure;

    /// A box as twelve triangles, with its corners outwards or inwards.
    fn cube(low: f64, high: f64, inwards: bool, m: &mut Mesh) {
        let first = m.corners.len() as u32;
        for i in 0..8 { let c = |b: u32| if i >> b & 1 == 1 { high } else { low }; m.corners.push(Vec3::new(c(0), c(1), c(2))); }
        for [a, b, c, d] in [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]] { for t in [[a, b, c], [a, c, d]] { let t = t.map(|c| c + first); m.triangles.push(if inwards { [t[0], t[2], t[1]] } else { t }); } }
    }
    fn solid(m: &Mesh) -> (Made, Vec<Measure>) {
        let d = made(m).unwrap();
        let l = Occt.read(&Ctx::new(0, Default::default()), d.text.as_bytes()).unwrap();
        for b in &l { assert_eq!(Occt.check(b).unwrap(), Vec::<String>::new()); }
        let l = l.iter().map(|b| Measure::of(b).unwrap()).collect();
        (d, l)
    }

    #[test]
    fn it_is_read_as_it_is_kept() {
        let mut m = Mesh::default();
        cube(0.0, 10.0, false, &mut m);
        let ints = |b: &mut Vec<u8>, l: &[i32]| for i in l { b.extend(i.to_le_bytes()); };
        let mut b = vec![0; 180];
        ints(&mut b, &[m.corners.len() as i32]);
        for c in &m.corners { ints(&mut b, &CORNER); for v in [c.x, c.y, c.z] { b.extend((v / 1000.0).to_le_bytes()); } }
        ints(&mut b, &[0, 0, 0, -1, 0, -1, 0, 0, 0, 0, m.triangles.len() as i32, 0]);
        for t in &m.triangles { ints(&mut b, &TRIANGLE); b.extend([0; 24]); for c in t { ints(&mut b, &[*c as i32, 2, -2, -2, 0, 0]); } ints(&mut b, &[0]); }
        let got = read(&b).unwrap();
        assert_eq!(got.triangles, m.triangles);
        assert!(got.corners.iter().zip(&m.corners).all(|(a, b)| a.dist(*b) < 1e-9));
        for cut in [0, 100, 200, 600, b.len() - 30] { assert!(read(&b[..cut]).is_none(), "{cut}"); }
        // A number of a corner that is not there.
        b.truncate(b.len() - 28);
        ints(&mut b, &[8, 2, -2, -2, 0, 0, 0]);
        assert!(read(&b).is_none());
    }
    #[test]
    fn a_box_of_triangles_has_six_faces() {
        let mut m = Mesh::default();
        cube(0.0, 10.0, false, &mut m);
        let (d, l) = solid(&m);
        assert!(d.closed && d.faces == 6 && l.len() == 1);
        assert!((l[0].volume - 1000.0).abs() < 1e-9 && (l[0].area - 600.0).abs() < 1e-9);
    }
    #[test]
    fn a_hollow_belongs_to_the_solid_around_it() {
        let mut m = Mesh::default();
        cube(0.0, 10.0, false, &mut m);
        cube(4.0, 6.0, true, &mut m);
        cube(20.0, 21.0, false, &mut m);
        let (d, mut l) = solid(&m);
        l.sort_by(|a, b| a.volume.total_cmp(&b.volume));
        assert!(d.closed && l.len() == 2, "{}", l.len());
        assert!((l[0].volume - 1.0).abs() < 1e-9 && (l[1].volume - 992.0).abs() < 1e-9, "{l:?}");
    }
    #[test]
    fn a_ball_of_many_triangles_is_made_coarser() {
        // Rings of corners around an axis, and one at each end.
        let (n, r) = (120u32, 20.0);
        let mut m = Mesh { corners: vec![Vec3::new(0.0, 0.0, -r), Vec3::new(0.0, 0.0, r)], triangles: vec![] };
        for i in 1..n { let a = std::f64::consts::PI * f64::from(i) / f64::from(n); for j in 0..n { let b = std::f64::consts::TAU * f64::from(j) / f64::from(n); m.corners.push(Vec3::new(r * a.sin() * b.cos(), r * a.sin() * b.sin(), -r * a.cos())); } }
        let at = |i: u32, j: u32| 2 + (i - 1) * n + j % n;
        for j in 0..n {
            m.triangles.push([0, at(1, j + 1), at(1, j)]);
            m.triangles.push([1, at(n - 1, j), at(n - 1, j + 1)]);
            for i in 1..n - 1 { m.triangles.push([at(i, j), at(i, j + 1), at(i + 1, j + 1)]); m.triangles.push([at(i, j), at(i + 1, j + 1), at(i + 1, j)]); }
        }
        let volume = |m: &Mesh| m.triangles.iter().map(|t| { let [a, b, c] = t.map(|c| m.corners[c as usize]); a.dot(b.cross(c)) / 6.0 }).sum::<f64>();
        let whole = volume(&m);
        assert!(whole > 0.0);
        let (d, l) = solid(&m);
        let off = d.off.unwrap();
        assert!(d.closed && l.len() == 1 && d.faces < 11000, "{} faces", d.faces);
        assert!((l[0].volume - whole).abs() < off * l[0].area, "{} instead of {whole}", l[0].volume);
        for k in 0..3 { assert!((l[0].low[k] + r).abs() < 2.0 * off + 1e-3 && (l[0].high[k] - r).abs() < 2.0 * off + 1e-3); }
    }
    #[test]
    fn small_gaps_are_closed() {
        let mut m = Mesh::default();
        cube(0.0, 10.0, false, &mut m);
        // A small gap is closed again, a large one is not.
        m.triangles.pop();
        let (d, l) = solid(&m);
        assert!(d.closed && d.gaps == 1 && (l[0].volume - 1000.0).abs() < 1e-9);
        let round = |i: u32| { let a = f64::from(i) * std::f64::consts::TAU / 40.0; Vec3::new(a.cos(), a.sin(), 0.0) };
        let cup = Mesh { corners: (0..40).map(round).chain([Vec3::new(0.0, 0.0, -1.0)]).collect(), triangles: (0..40).map(|i| [(i + 1) % 40, i, 40]).collect() };
        let d = made(&cup).unwrap();
        assert!(!d.closed && d.gaps == 0);
    }
}
