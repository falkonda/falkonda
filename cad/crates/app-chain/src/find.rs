//! Finds the chain between two faces: from part to part over what really touches, by the shortest way.
//!
//! Everything is measured along one direction, that of the gap. A flat face that looks that way has a place on it, and so has the axis of a
//! hole or a pin that stands across. Inside of a part two such faces are a size; between two parts they touch, or a pin has play in its hole.
//! The shortest way is the one with the fewest sizes, as it is taught: every further size makes the gap less sure.

use app_joint::{Assembly, CompId, JointId, Kind, Taken, Vec3};
use ecad_say::{Said, say};
use kern_math::Aabb3;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape { Flat, Round { r: f64, hollow: bool }, Ball { r: f64, hollow: bool } }
/// A face of a part as it stands. `n` points out of the material, or along the axis.
#[derive(Clone, Debug)]
pub struct Face { pub shape: Shape, pub o: Vec3, pub n: Vec3, pub tri: Vec<[Vec3; 3]>, pub bounds: Aabb3 }
impl Face {
    pub fn new(shape: Shape, o: Vec3, n: Vec3, tri: Vec<[Vec3; 3]>) -> Self { let bounds = Aabb3::from_points(tri.iter().flatten().copied()); Self { shape, o, n, tri, bounds } }
    fn round(&self) -> Option<(f64, bool)> { match self.shape { Shape::Round { r, hollow } | Shape::Ball { r, hollow } => Some((r, hollow)), Shape::Flat => None } }
    fn is_ball(&self) -> bool { matches!(self.shape, Shape::Ball { .. }) }
    /// Whether it has a place along a direction.
    fn has(&self, u: Vec3) -> bool { match self.shape { Shape::Flat => self.n.dot(u).abs() > 1.0 - LEAN, Shape::Round { .. } => self.n.dot(u).abs() < 1e-5, Shape::Ball { .. } => true } }
}
/// A part: all that is one piece of material, or is never taken apart.
#[derive(Clone, Debug)]
pub struct Unit { pub comp: CompId, pub faces: Vec<Face>, /** Directions in which its sizes are drawn. */ pub axes: [Vec3; 3], pub bounds: Aabb3 }
impl Unit { pub fn new(comp: CompId, faces: Vec<Face>, axes: [Vec3; 3]) -> Self { let bounds = faces.iter().fold(Aabb3::EMPTY, |b, f| b.union(f.bounds)); Self { comp, faces, axes, bounds } } }

/// A face: of which part, and which one of it.
pub type At = (usize, usize);

/// Something of a part that a size is measured from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot { Face(usize), /** Where a joint takes hold of it, and no face is known there. */ Joint(JointId) }
impl Spot { pub fn face(self) -> Option<usize> { if let Self::Face(f) = self { Some(f) } else { None } } }

#[derive(Clone, Debug, PartialEq)]
pub enum Hop {
    /// A size of a part. Without a second face it is the diameter of the first one.
    Size { unit: usize, a: Spot, b: Option<Spot>, /** In which direction it is measured. */ dir: Vec3, size: f64, slope: f64, /** Two axes that should be one: a size of 0. */ aligned: bool },
    /// A pin in a hole. `hole` and `pin` are faces; the diameters are theirs.
    Play { hole: At, pin: At, slope: f64, dir: Vec3 },
    /// Two parts touch here.
    Touch { a: At, b: At },
    /// Nothing touches, but a joint holds them.
    Joint { id: JointId, a: usize, b: usize, /** A distance that the joint keeps. */ gap: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// The direction of the gap, from the first face to the second.
    pub dir: Vec3,
    /// How large it is as all stands now.
    pub now: f64,
    /// Where it is measured, for a line on the stage.
    pub ends: (Vec3, Vec3),
    pub hops: Vec<Hop>,
    /// The room of a pin in its hole: it runs out at both sides.
    pub sides: bool,
}

/// What two faces are to each other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Between { pub dir: Vec3, pub now: f64, pub ends: (Vec3, Vec3), /** How the two radii count, for a round face. */ pub radii: [f64; 2], pub sides: bool }

/// Faces of one plane may be off by this much, in mm: files of other programs round their numbers.
const NEAR: f64 = 2e-3;
/// And by this angle.
const LEAN: f64 = 1e-6;

/// How the distance of two faces is measured, or why it can't be.
pub fn between(a: &Face, b: &Face) -> Result<Between, Said> {
    let on = |f: &Face| f.tri.iter().flatten().fold(Vec3::ZERO, |s, p| s + *p) * (1.0 / (3 * f.tri.len().max(1)) as f64);
    match (a.shape, b.shape) {
        (Shape::Flat, Shape::Flat) => {
            if a.n.dot(b.n).abs() < 1.0 - LEAN { return Err(say!("These two faces are not parallel, so there is no one distance between them. Pick two that are.")); }
            let now = (b.o - a.o).dot(a.n);
            // the gap between two faces that look at each other is never below zero in thought: then they stand in each other
            let facing = a.n.dot(b.n) < 0.0;
            let dir = if now < 0.0 && !(facing && now > -NEAR.max(0.05 * a.bounds.size().norm().min(b.bounds.size().norm()))) { -a.n } else { a.n };
            let p = middle(a, b, dir).unwrap_or_else(|| on(a));
            Ok(Between { dir, now: (b.o - a.o).dot(dir), ends: (p, p + dir * (b.o - p).dot(dir)), radii: [0.0; 2], sides: false })
        }
        (Shape::Flat, _) => {
            let (r, _) = b.round().unwrap_or_default();
            if !b.is_ball() && a.n.dot(b.n).abs() > 1e-5 { return Err(say!("The round face is not parallel to the flat one, so there is no one distance between them.")); }
            let c = mid(b);
            let at = (c - a.o).dot(a.n);
            let dir = if at < 0.0 { -a.n } else { a.n };
            let now = at.abs() - r;
            Ok(Between { dir, now, ends: (c - dir * at.abs(), c - dir * r), radii: [0.0, -1.0], sides: false })
        }
        (_, Shape::Flat) => { let m = between(b, a)?; Ok(Between { dir: -m.dir, now: m.now, ends: (m.ends.1, m.ends.0), radii: [-1.0, 0.0], sides: false }) }
        _ => {
            let ((ra, ha), (rb, hb)) = (a.round().unwrap_or_default(), b.round().unwrap_or_default());
            let axis = match (a.is_ball(), b.is_ball()) { (true, true) => None, (true, false) => Some(b.n), _ => Some(a.n) };
            if !a.is_ball() && !b.is_ball() && a.n.cross(b.n).norm() > 1e-5 { return Err(say!("The two axes are not parallel, so there is no one distance between them.")); }
            let (ca, cb) = (mid(a), mid(b));
            let flat = |v: Vec3| axis.map_or(v, |x| v - x * v.dot(x));
            let d = flat(cb - ca);
            let l = d.norm();
            let inside = ha != hb && { let (h, p) = if ha { (ra, rb) } else { (rb, ra) }; l + p <= h + 0.25 * h };
            if inside {
                let (h, p) = if ha { (ra, rb) } else { (rb, ra) };
                // pin in its hole: the side to which it lies already is the tighter one. In the middle every side is
                let out = if l > NEAR { d * (if ha { 1.0 } else { -1.0 } / l) } else { Vec3::ZERO };
                let c = if ha { cb } else { ca };
                let (pin, hole) = (c + out * p, (if ha { ca } else { cb }) + out * h);
                let radii = if ha { [1.0, -1.0] } else { [-1.0, 1.0] };
                return Ok(Between { dir: if ha { -out } else { out }, now: h - p - l, ends: if ha { (hole, pin) } else { (pin, hole) }, radii, sides: l <= NEAR });
            }
            if l < NEAR { return Err(say!("Both lie on the same axis. Pick a hole and the pin in it, or two faces beside each other.")); }
            let dir = d * (1.0 / l);
            Ok(Between { dir, now: l - ra - rb, ends: (ca + dir * ra, ca + d - dir * rb), radii: [-1.0, -1.0], sides: false })
        }
    }
}
/// The middle of a round face on its axis.
fn mid(f: &Face) -> Vec3 {
    if !matches!(f.shape, Shape::Round { .. }) { return f.o; }
    let (lo, hi) = reach(f, f.n);
    f.o + f.n * (0.5 * (lo + hi) - f.o.dot(f.n))
}
fn reach(f: &Face, d: Vec3) -> (f64, f64) { f.tri.iter().flatten().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| { let t = p.dot(d); (lo.min(t), hi.max(t)) }) }
/// A place of the first face from where one sees the second one straight ahead.
fn middle(a: &Face, b: &Face, dir: Vec3) -> Option<Vec3> {
    let mut best: Option<(f64, Vec3)> = None;
    for t in &a.tri {
        let c = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
        let area = (t[1] - t[0]).cross(t[2] - t[0]).norm();
        for (p, w) in [(c, 1.0), (c.lerp(t[0], 0.6), 0.5), (c.lerp(t[1], 0.6), 0.5), (c.lerp(t[2], 0.6), 0.5)] { if best.is_none_or(|q| area * w > q.0) && b.tri.iter().any(|q| holds(q, p, dir)) { best = Some((area * w, p)); } }
    }
    best.map(|b| b.1)
}
fn holds(t: &[Vec3; 3], p: Vec3, dir: Vec3) -> bool { let s = |i: usize| (t[(i + 1) % 3] - t[i]).cross(p - t[i]).dot(dir); let (a, b, c) = (s(0), s(1), s(2)); (a >= 0.0 && b >= 0.0 && c >= 0.0) || (a <= 0.0 && b <= 0.0 && c <= 0.0) }

/// Two faces that touch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact { pub a: At, pub b: At, /** A pin in a hole: the hole is `a`. */ pub round: bool, /** The pin is as thick as the hole or thicker: a thread, or pressed in. */ pub firm: bool }

/// Everything that touches, for all directions. Worked out once for an assembly that stands still.
pub fn contacts(units: &[Unit], stop: &dyn Fn() -> bool) -> Vec<Contact> {
    let near = |a: &Aabb3, b: &Aabb3, by: f64| a.min.x - by <= b.max.x && b.min.x - by <= a.max.x && a.min.y - by <= b.max.y && b.min.y - by <= a.max.y && a.min.z - by <= b.max.z && b.min.z - by <= a.max.z;
    let mut out = vec![];
    for i in 0..units.len() {
        if stop() { return out; }
        for j in i + 1..units.len() {
            let (p, q) = (&units[i], &units[j]);
            if !near(&p.bounds, &q.bounds, 0.01) { continue; }
            let l: Vec<usize> = (0..q.faces.len()).filter(|k| near(&q.faces[*k].bounds, &p.bounds, 0.01)).collect();
            for (k, f) in p.faces.iter().enumerate() {
                if !near(&f.bounds, &q.bounds, 0.01) { continue; }
                for &m in &l { let g = &q.faces[m]; if near(&f.bounds, &g.bounds, 0.01) && let Some(c) = touch((i, k), f, (j, m), g) { out.push(c); } }
            }
        }
    }
    out
}
fn touch(a: At, f: &Face, b: At, g: &Face) -> Option<Contact> {
    match (f.shape, g.shape) {
        (Shape::Flat, Shape::Flat) => {
            if f.n.dot(g.n) > -1.0 + LEAN || (g.o - f.o).dot(f.n).abs() > NEAR { return None; }
            let (x, y) = { let x = f.n.any_perp()?.normalized()?; (x, f.n.cross(x)) };
            let flat = |t: &[Vec3; 3]| t.map(|p| (p.dot(x), p.dot(y)));
            let other: Vec<_> = g.tri.iter().map(flat).collect();
            f.tri.iter().map(flat).any(|t| other.iter().any(|q| overlap(&t, q))).then_some(Contact { a, b, round: false, firm: false })
        }
        (Shape::Round { r, hollow }, Shape::Round { r: s, hollow: h }) | (Shape::Ball { r, hollow }, Shape::Ball { r: s, hollow: h }) => {
            if hollow == h { return None; }
            let ball = f.is_ball();
            if !ball && f.n.cross(g.n).norm() > 1e-5 { return None; }
            let (hole, pin) = if hollow { (r, s) } else { (s, r) };
            let d = g.o - f.o;
            let off = if ball { d.norm() } else { (d - f.n * d.dot(f.n)).norm() };
            // wider than that it is no seat any more, and a screw that is this much thicker than its hole cuts its thread there
            if hole - pin > (0.13 * hole).clamp(0.3, 1.5) || pin - hole > 0.13 * pin || off > (hole - pin).max(0.0) + NEAR { return None; }
            if !ball { let (p, q) = (reach(f, f.n), reach(g, f.n)); if p.1.min(q.1) - p.0.max(q.0) < 1e-3 { return None; } }
            let (a, b) = if hollow { (a, b) } else { (b, a) };
            Some(Contact { a, b, round: true, firm: pin - hole > 0.02 })
        }
        _ => None,
    }
}
/// Whether two triangles of one plane lie over each other, and not only at a rim.
fn overlap(a: &[(f64, f64); 3], b: &[(f64, f64); 3]) -> bool {
    for t in [a, b] {
        for i in 0..3 {
            let ((x, y), (u, v)) = (t[i], t[(i + 1) % 3]);
            let (nx, ny) = (v - y, x - u);
            let l = nx.hypot(ny);
            if l < 1e-12 { return false; }
            let span = |q: &[(f64, f64); 3]| q.iter().map(|p| (p.0 * nx + p.1 * ny) / l).fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| (lo.min(v), hi.max(v)));
            let (p, q) = (span(a), span(b));
            if p.1.min(q.1) - p.0.max(q.0) < 1e-4 { return false; }
        }
    }
    true
}

/// A node of the search: a face, or one side of a joint.
#[derive(Clone, Copy, Debug)]
struct Node { unit: usize, spot: Spot, at: Vec3, n: Vec3, flat: bool, r: f64 }
#[derive(Clone, Copy, PartialEq)]
struct Next(f64, usize);
impl Eq for Next {}
impl PartialOrd for Next { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for Next { fn cmp(&self, o: &Self) -> Ordering { o.0.total_cmp(&self.0).then(o.1.cmp(&self.1)) } }

/// Finds the chain from one face to the other. `skip` are contacts that somebody has ruled out.
pub fn find(units: &[Unit], touching: &[Contact], mech: &Assembly, a: At, b: At, skip: &[(At, At)]) -> Result<Found, Said> {
    let (fa, fb) = (&units[a.0].faces[a.1], &units[b.0].faces[b.1]);
    let m = between(fa, fb)?;
    if m.dir.norm() > 0.5 { return along(units, touching, mech, a, b, skip, &m, m.dir); }
    // a pin in the middle of its hole may get near to any side: the one where most comes together is told
    let x = fa.n.any_perp().and_then(|x| x.normalized()).unwrap_or(Vec3::X);
    let mut dirs = vec![];
    for c in touching.iter().filter(|c| c.round && c.a.0.min(c.b.0) == a.0.min(b.0) && c.a.0.max(c.b.0) == a.0.max(b.0)) { let o = units[c.a.0].faces[c.a.1].o - fa.o; let o = o - fa.n * o.dot(fa.n); if o.norm() > NEAR && let Some(o) = o.normalized() { dirs.extend([o, fa.n.cross(o)]); } }
    for v in units[a.0].axes.into_iter().chain([x]) { let v = v - fa.n * v.dot(fa.n); if v.norm() > 0.9 && let Some(v) = v.normalized() { dirs.extend([v, fa.n.cross(v)]); } }
    dirs.dedup_by(|p, q| p.dot(*q).abs() > 1.0 - 1e-9);
    let weigh = |f: &Found| f.hops.iter().map(|h| match h { Hop::Size { size, slope, .. } => slope.abs() * (0.1 + size.abs().cbrt()), Hop::Play { .. } => 1.0, _ => 0.0 }).sum::<f64>();
    let mut best: Option<Found> = None;
    let mut why = None;
    for d in dirs.into_iter().take(8) { match along(units, touching, mech, a, b, skip, &m, d) { Ok(f) => if best.as_ref().is_none_or(|q| weigh(&f) > weigh(q) + 1e-9) { best = Some(f); }, Err(e) => why = Some(e) } }
    best.ok_or_else(|| why.unwrap_or_else(|| no_way()))
}
fn no_way() -> Said { say!("Nothing leads from one to the other: no faces that touch, and no joint. Join the parts, or move them to where they belong.") }

#[allow(clippy::too_many_arguments)]
fn along(units: &[Unit], touching: &[Contact], mech: &Assembly, a: At, b: At, skip: &[(At, At)], m: &Between, u: Vec3) -> Result<Found, Said> {
    let mut nodes: Vec<Node> = vec![];
    let mut by_face: HashMap<At, usize> = HashMap::new();
    let mut of_unit: Vec<Vec<usize>> = vec![vec![]; units.len()];
    let mut face = |at: At, nodes: &mut Vec<Node>, of_unit: &mut Vec<Vec<usize>>| *by_face.entry(at).or_insert_with(|| {
        let f = &units[at.0].faces[at.1];
        of_unit[at.0].push(nodes.len());
        nodes.push(Node { unit: at.0, spot: Spot::Face(at.1), at: if f.round().is_some() { mid(f) } else { f.o }, n: f.n, flat: f.shape == Shape::Flat, r: f.round().map_or(0.0, |r| r.0) });
        nodes.len() - 1
    });
    let (na, nb) = (face(a, &mut nodes, &mut of_unit), face(b, &mut nodes, &mut of_unit));
    // what it costs to go from one part to the next; a size costs 1
    let mut links: HashMap<usize, Vec<(usize, f64, Hop)>> = HashMap::new();
    let ruled = |p: At, q: At| skip.contains(&(p, q)) || skip.contains(&(q, p)) || (p, q) == (a, b) || (q, p) == (a, b);
    for c in touching {
        let (f, g) = (&units[c.a.0].faces[c.a.1], &units[c.b.0].faces[c.b.1]);
        if !f.has(u) || !g.has(u) || ruled(c.a, c.b) { continue; }
        // the pin and the hole that are asked about do not hold each other, with whichever pieces of their faces
        if m.sides && c.round && [(c.a.0, c.b.0), (c.b.0, c.a.0)].contains(&(a.0, b.0)) && { let d = g.o - units[a.0].faces[a.1].o; (d - g.n * d.dot(g.n)).norm() < NEAR } { continue; }
        let (x, y) = (face(c.a, &mut nodes, &mut of_unit), face(c.b, &mut nodes, &mut of_unit));
        let (cost, hop) = if c.round && !c.firm { (0.3 + 0.5 * (nodes[x].r - nodes[y].r).max(0.0), Hop::Play { hole: c.a, pin: c.b, slope: 1.0, dir: u }) } else { (if c.round { 0.25 } else { 0.05 }, Hop::Touch { a: c.a, b: c.b }) };
        links.entry(x).or_default().push((y, cost, hop.clone()));
        links.entry(y).or_default().push((x, cost, hop));
    }
    // joints, for parts that do not touch where they hold each other
    for j in mech.joints().iter().filter(|j| j.on) {
        let (Some(p), Some(q)) = (mech.connector_frame(&j.a), mech.connector_frame(&j.b)) else { continue };
        let (along_z, across) = ((p.z().dot(u)).abs() > 1.0 - 1e-5, p.z().dot(u).abs() < 1e-5);
        let held = match j.kind { Kind::Rigid | Kind::Turning | Kind::Ball => true, Kind::Sliding | Kind::Cylinder | Kind::Screw { .. } => across, Kind::Flat => along_z, Kind::Slot => along_z || p.y().dot(u).abs() > 1.0 - 1e-5 };
        if !held { continue; }
        let mut side = |c: &app_joint::Connector, o: Vec3, z: Vec3| -> Option<(usize, usize)> {
            let unit = (0..units.len()).filter(|i| units[*i].comp == c.on).min_by(|x, y| gone(&units[*x].bounds, o).total_cmp(&gone(&units[*y].bounds, o)))?;
            // the face it was taken from, if it has a place along the gap
            let on = units[unit].faces.iter().position(|f| f.has(u) && match f.shape { Shape::Flat => (f.o - o).dot(f.n).abs() < NEAR && f.tri.iter().any(|t| holds(t, o, f.n) || t.iter().any(|p| p.dist(o) < 1.5 * size_of(&c.from))), Shape::Round { r, .. } => f.n.cross(z).norm() < 1e-5 && { let d = o - f.o; (d - f.n * d.dot(f.n)).norm() < NEAR } && (size_of(&c.from) - 2.0 * r).abs() < 1e-3, Shape::Ball { .. } => f.o.dist(o) < NEAR });
            Some((unit, match on { Some(k) => face((unit, k), &mut nodes, &mut of_unit), None => { of_unit[unit].push(nodes.len()); nodes.push(Node { unit, spot: Spot::Joint(j.id), at: o, n: z, flat: false, r: 0.0 }); nodes.len() - 1 } }))
        };
        let (Some((ua, x)), Some((ub, y))) = (side(&j.a, p.origin(), p.z()), side(&j.b, q.origin(), q.z())) else { continue };
        if ua == ub { continue; }
        if let (Spot::Face(f), Spot::Face(g)) = (nodes[x].spot, nodes[y].spot) && (ruled((ua, f), (ub, g)) || links.get(&x).is_some_and(|l| l.iter().any(|k| k.0 == y))) { continue; }
        let (hole, pin) = match (j.a.from, j.b.from) { (Taken::Hole { .. }, Taken::Shaft { .. }) => (Some((ua, x)), Some((ub, y))), (Taken::Shaft { .. }, Taken::Hole { .. }) => (Some((ub, y)), Some((ua, x))), _ => (None, None) };
        let faces = |s: Option<(usize, usize)>| s.and_then(|(u, n)| nodes[n].spot.face().filter(|_| nodes[n].r > 0.0).map(|f| (u, f)));
        let hop = match (faces(hole), faces(pin)) {
            (Some(h), Some(p)) if across && nodes[hole.map_or(0, |h| h.1)].r >= nodes[pin.map_or(0, |p| p.1)].r - 0.02 => Hop::Play { hole: h, pin: p, slope: 1.0, dir: u },
            _ => Hop::Joint { id: j.id, a: ua, b: ub, gap: 0.0 },
        };
        let gap = (nodes[y].at - nodes[x].at).dot(u);
        let turn = |h: &Hop, s: f64| if let Hop::Joint { id, a, b, .. } = h { if s > 0.0 { Hop::Joint { id: *id, a: *a, b: *b, gap } } else { Hop::Joint { id: *id, a: *b, b: *a, gap: -gap } } } else { h.clone() };
        links.entry(x).or_default().push((y, 0.4, turn(&hop, 1.0)));
        links.entry(y).or_default().push((x, 0.4, turn(&hop, -1.0)));
    }
    // the shortest way
    let n = nodes.len();
    let mut far = vec![f64::INFINITY; n];
    // from where, over what, and whether it came out of another part
    let mut from: Vec<Option<(usize, Option<Hop>)>> = vec![None; n];
    let mut heap = BinaryHeap::from([Next(0.0, na)]);
    far[na] = 0.0;
    while let Some(Next(d, i)) = heap.pop() {
        if d > far[i] { continue; }
        if i == nb { break; }
        let mut go = |k: usize, c: f64, hop: Option<Hop>| if d + c < far[k] - 1e-12 { far[k] = d + c; from[k] = Some((i, hop)); heap.push(Next(d + c, k)); };
        // what leads to another part, and then the sizes of this one. Two sizes of one part in a row are never shorter than one
        for (k, c, h) in links.get(&i).into_iter().flatten() { go(*k, *c, Some(h.clone())); }
        for &k in &of_unit[nodes[i].unit] { if k != i { go(k, if same(&nodes[i], &nodes[k], u) { 0.02 } else { 1.0 }, None); } }
    }
    if !far[nb].is_finite() { return Err(no_way()); }
    let mut way = vec![];
    let mut at = nb;
    while let Some((i, h)) = from[at].take() { way.push((i, at, h)); at = i; }
    way.reverse();
    let mut hops = vec![];
    let radius = |at: At, s: f64, hops: &mut Vec<Hop>| if s != 0.0 { hops.push(Hop::Size { unit: at.0, a: Spot::Face(at.1), b: None, dir: u, size: 2.0 * units[at.0].faces[at.1].round().map_or(0.0, |r| r.0), slope: 0.5 * s, aligned: false }); };
    radius(a, m.radii[0], &mut hops);
    for (i, k, h) in way {
        match h { Some(h) => hops.push(h), None => if !same(&nodes[i], &nodes[k], u) { sizes(&units[nodes[i].unit], &nodes[i], &nodes[k], u, &mut hops); } }
    }
    radius(b, m.radii[1], &mut hops);
    Ok(Found { dir: u, now: m.now, ends: if m.sides { let f = units[a.0].faces[a.1].round().map_or((0.0, false), |r| r); let g = units[b.0].faces[b.1].round().map_or((0.0, false), |r| r); let c = mid(&units[if f.1 { b.0 } else { a.0 }].faces[if f.1 { b.1 } else { a.1 }]); (c + u * f.0, c + u * g.0) } else { m.ends }, hops, sides: m.sides })
}
fn size_of(t: &Taken) -> f64 { match t { Taken::Hole { d } | Taken::Shaft { d } | Taken::Ball { d } | Taken::Socket { d } | Taken::Thread { d, .. } => *d, Taken::Slot { width, .. } => *width, _ => 0.0 } }
fn gone(b: &Aabb3, p: Vec3) -> f64 { let d = |x: f64, lo: f64, hi: f64| (lo - x).max(x - hi).max(0.0); Vec3::new(d(p.x, b.min.x, b.max.x), d(p.y, b.min.y, b.max.y), d(p.z, b.min.z, b.max.z)).norm() }
/// Both are the same place for the part: one plane, or two pieces of one round face.
fn same(a: &Node, b: &Node, u: Vec3) -> bool {
    let d = (b.at - a.at).dot(u).abs();
    let point = |n: &Node| matches!(n.spot, Spot::Joint(_));
    d < 1e-6 && ((a.flat && b.flat) || point(a) || point(b) || (!a.flat && !b.flat && (a.r - b.r).abs() < 1e-9 && a.n.cross(b.n).norm() < 1e-6))
}
/// The sizes of a part that lie between two of its places, as somebody would draw them.
fn sizes(unit: &Unit, a: &Node, b: &Node, u: Vec3, hops: &mut Vec<Hop>) {
    let d = b.at - a.at;
    let v = d.dot(u);
    let s = |x: f64| if x < 0.0 { -1.0 } else { 1.0 };
    let mut put = |dir: Vec3, size: f64, slope: f64, aligned: bool| hops.push(Hop::Size { unit: a.unit, a: a.spot, b: Some(b.spot), dir, size: if size < 1e-9 { 0.0 } else { size }, slope, aligned });
    let drawn = a.flat || b.flat || unit.axes.iter().any(|x| x.dot(u).abs() > 1.0 - 1e-6);
    if drawn { put(u, v.abs(), s(v), v.abs() < 1e-6 && !a.flat && !b.flat); return; }
    // two holes that lie askew: their distance, and how far off to the side
    let flat = if a.n.cross(b.n).norm() < 1e-5 && a.n.dot(u).abs() < 1e-5 { d - a.n * d.dot(a.n) } else { d };
    let Some(e) = flat.normalized().filter(|_| flat.norm() > 1e-6) else { put(u, 0.0, 1.0, true); return };
    let c = e.dot(u);
    let side = (u - e * c).normalized();
    if c.abs() > 1e-6 { put(e, flat.norm(), c, false); }
    if let Some(w) = side && w.dot(u).abs() > 1e-6 { put(w, 0.0, w.dot(u), false); }
}
