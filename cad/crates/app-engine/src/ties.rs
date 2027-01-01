//! What is projected into a drawing: edges of the part, the outline of round walls, lines of other sketches. The lines go where that goes.
//! Every curve keeps its exact form: a circle seen at an angle is an ellipse, a spline stays a spline. In files from before version 35 it is a
//! row of arcs, never more than `OFF` away from the curve. Such a row stays one, and goes on following.
use ecad_say::say;
use crate::fault::{Do, Fault, Mend};
use crate::run::Run;
use crate::{Plan, Solid};
use crate::letters::{arc, arc_back};
use app_doc::names::{Edge, Face};
use app_doc::steps::{Cast, Source};
use app_sketch::{Ask, ConKind, Entity, EntityId, Exact, Piece, Point2, PointId, Refusal, Sketch};
use kern_math::{Frame, Vec3};
use kern_occt::show::{Fine, Lie, Sits, Way, lies, show, trace, way};
use kern_occt::{Body, Occt};
use kern_script::Kernel;
use crate::run::curve::{coil, round};
use kern_script::kernel::{BoolOp, Ctx, KResult, Nurbs, Path, Seg3};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::Arc;

/// How far an arc may be from the curve it stands for, in mm.
pub const OFF: f64 = 0.005;
/// How far a spline may be from an edge that is none itself, or that the kernel made of a great many places. This is as near as walls meet.
const FINE: f64 = 1e-5;
const WORN: f64 = 0.05;

/// A line in space.
#[derive(Clone)]
enum Curve { Straight(Vec3, Vec3), /** `c + u cos + v sin`, from 0 on. An ellipse if these are not equally long. */ Round { c: Vec3, u: Vec3, v: Vec3, sweep: f64 }, /** Exactly as its poles make it. */ Exact(Nurbs<Vec3>) }

impl Curve {
    fn at(&self, t: f64) -> Vec3 {
        match self {
            Self::Straight(a, b) => *a + (*b - *a) * t,
            Self::Round { c, u, v, sweep } => { let (s, k) = (sweep * t).sin_cos(); *c + *u * k + *v * s }
            Self::Exact(c) => { let (lo, hi) = c.domain(); c.at(lo + (hi - lo) * t) }
        }
    }
    fn of_edge(s: &Solid, edge: usize) -> KResult<Option<Self>> { Self::of(&s.body, edge) }
    fn of(s: &Body, edge: usize) -> KResult<Option<Self>> {
        Ok(way(s, edge, FINE).map(|w| match w {
            Way::Straight { a, b } => Self::Straight(a, b),
            Way::Round { c, u, v, sweep } => Self::Round { c, u, v, sweep },
            Way::Free { curve, .. } => Self::Exact(curve),
        }))
    }
    /// A piece of a drawing on another flat place.
    fn of_piece(g: &Piece, f: &Frame) -> Self {
        let up = |p: Point2| f.to_world(Vec3::new(p.x, p.y, 0.0));
        match *g {
            Piece::Line { a, b } => Self::Straight(up(a), up(b)),
            Piece::Arc { a, c, .. } => { let u = up(a) - up(c); Self::Round { c: up(c), u, v: f.z().cross(u), sweep: g.sweep() } }
            Piece::Free(ref q) => match q.exact() {
                Exact::Ellipse { c, u, v, from, to } => { let (s, k) = from.sin_cos(); let way = |d: Point2| f.dir_to_world(Vec3::new(d.x, d.y, 0.0)); Self::Round { c: up(c), u: way(u * k + v * s), v: way(v * k - u * s), sweep: to - from } }
                Exact::Spline { degree, knots, poles, weights } => Self::Exact(Nurbs { degree, knots, poles: poles.into_iter().map(up).collect(), weights }),
            },
        }
    }

    /// A piece of a line in space, as somebody needs it who looks along `up`. `None` for one with too much detail.
    fn of_way(s: &Seg3, up: Vec3) -> Option<Self> {
        Some(match s {
            Seg3::Line { a, b } => Self::Straight(*a, *b),
            Seg3::Arc { a, mid, b } => {
                let (c, u, v, sweep) = round(*a, *mid, *b);
                if u.cross(v).normalized()?.cross(up).norm() < 1e-7 { Self::Round { c, u, v, sweep } } else { Self::Exact(Nurbs::oval(c, u, v, 0.0, sweep)) }
            }
            Seg3::Nurbs(c) => Self::Exact(c.clone()),
            Seg3::Spline(_) | Seg3::Through(_) => return None,
            Seg3::Helix { frame, r, turns, grow, .. } if *grow == 0.0 && frame.z().cross(up).norm() < 1e-7 => Self::Round { c: frame.origin(), u: frame.x() * *r, v: frame.y() * *r, sweep: TAU * turns },
            Seg3::Helix { frame, r, pitch, turns, grow } => Self::Exact(coil(*r, *pitch, *turns, *grow)?.map(|p| frame.to_world(p))),
        })
    }

    /// As it is seen straight from above on a flat place, and how far above it lies on average. `None` where nothing is left of it.
    /// It is one piece, or with `pairs` for a curve as many arcs as that, two by two.
    fn on(&self, f: &Frame, pairs: Option<usize>) -> Option<(Vec<Piece>, f64)> {
        let tidy = |v: f64| (v * 1e9).round() / 1e9 + 0.0;
        let exact = |t: f64| { let q = f.to_local(self.at(t)); Point2::new(q.x, q.y) };
        let flat = |t: f64| { let q = exact(t); Point2::new(tidy(q.x), tidy(q.y)) };
        let high = (f.to_local(self.at(0.0)).z + f.to_local(self.at(1.0)).z) / 2.0;
        let one = |g: Piece| Some((vec![g], high));
        let (a, b) = (flat(0.0), flat(1.0));
        if let Self::Straight(..) = self { return (a.dist(b) > 1e-6).then_some((vec![Piece::Line { a, b }], high)); }
        if let Self::Round { c, u, v, sweep } = self && let Some(n) = u.cross(*v).normalized() && n.cross(f.z()).norm() < 1e-7 && (u.norm() - v.norm()).abs() < 1e-9 * u.norm() && u.dot(*v).abs() < 1e-9 * u.norm2() {
            let (c, r) = (f.to_local(*c), u.norm());
            let c = Point2::new(tidy(c.x), tidy(c.y));
            if sweep.abs() > TAU - 1e-7 / r.max(1.0) { return one(Piece::circle(c, r)); }
            return one(Piece::Arc { a, b, c, r, left: (n.dot(f.z()) > 0.0) == (*sweep > 0.0), full: false });
        }
        // what is seen from its side is a straight line between the places farthest out
        #[allow(non_snake_case)]
        let N = if let Self::Exact(c) = self { (c.poles.len() * 4).max(240) } else { 240 };
        let all: Vec<Point2> = (0..=N).map(|i| exact(i as f64 / N as f64)).collect();
        let far = all.iter().copied().max_by(|p, q| p.dist(all[0]).total_cmp(&q.dist(all[0])))?;
        let Some(d) = (far - all[0]).normalized().filter(|_| far.dist(all[0]) > 1e-6) else { return None };
        if all.iter().all(|p| (*p - all[0]).cross(d).abs() < 1e-7) {
            let end = |s: f64| {
                let v = |t: f64| exact(t).dot(d) * s;
                let i = (0..=N).max_by(|i, j| v(*i as f64 / N as f64).total_cmp(&v(*j as f64 / N as f64))).unwrap_or(0) as f64;
                let (mut lo, mut hi) = (((i - 1.0) / N as f64).max(0.0), ((i + 1.0) / N as f64).min(1.0));
                for _ in 0..80 { let (p, q) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0); if v(p) < v(q) { lo = p } else { hi = q } }
                let t = [0.0, 1.0, (lo + hi) / 2.0].into_iter().max_by(|p, q| v(*p).total_cmp(&v(*q))).unwrap_or(0.0);
                flat(t)
            };
            return one(Piece::Line { a: end(-1.0), b: end(1.0) });
        }
        if let (Self::Round { c, u, v, sweep }, None) = (self, pairs) {
            let of = |d: Vec3| { let d = f.dir_to_local(d); Point2::new(d.x, d.y) };
            let (c, u, v) = (f.to_local(*c), of(*u), of(if *sweep < 0.0 { -*v } else { *v }));
            let c = Point2::new(tidy(c.x), tidy(c.y));
            // the axes of the ellipse stand square to each other
            let turn = if (u.norm2() - v.norm2()).abs().max(u.dot(v).abs()) < 1e-9 * u.norm2() { 0.0 } else { (2.0 * u.dot(v)).atan2(u.norm2() - v.norm2()) / 2.0 };
            let (s, k) = turn.sin_cos();
            let (p, q) = (u * k + v * s, v * k - u * s);
            let (r, full) = (p.norm(), sweep.abs() > TAU - 1e-7 / u.norm().max(1.0));
            // what looks round is round: a leaning ellipse can do that
            if (r - q.norm()).abs() < 1e-9 * r { return one(if full { Piece::circle(c, r) } else { Piece::Arc { a, b, c, r, left: p.cross(q) > 0.0, full: false } }); }
            let mut g = Exact::Ellipse { c, u: p, v: q, from: -turn, to: if full { TAU } else { sweep.abs() } - turn }.piece();
            if let Piece::Free(g) = &mut g && !full { (g.a, g.b) = (a, b); }
            return one(g);
        }
        if let (Self::Exact(c), None) = (self, pairs) {
            let poles = c.poles.iter().map(|p| { let q = f.to_local(*p); Point2::new(tidy(q.x), tidy(q.y)) }).collect();
            return one(Exact::Spline { degree: c.degree, knots: c.knots.clone(), poles, weights: c.weights.clone() }.piece());
        }
        Some((self.arcs(pairs.unwrap_or(1), &exact, &flat)?, high))
    }
    /// Pairs of arcs that go on into each other without a corner.
    fn arcs(&self, n: usize, exact: &dyn Fn(f64) -> Point2, flat: &dyn Fn(f64) -> Point2) -> Option<Vec<Piece>> {
        let closed = flat(0.0).dist(flat(1.0)) < 1e-6;
        let place = |i: usize| if closed && i == n { flat(0.0) } else { flat(i as f64 / n as f64) };
        let way = |i: usize| { let t = i as f64 / n as f64; let (p, q) = ((t - 1e-5).max(0.0), (t + 1e-5).min(1.0)); (exact(q) - exact(p)).normalized() };
        let mut out = vec![];
        for i in 0..n {
            let (a, b, u, v) = (place(i), place(i + 1), way(i)?, way(i + 1)?);
            let w = b - a;
            // both arcs reach equally far to the corner between their ends and the place where they meet
            let (s, k) = (w.dot(u + v), 1.0 - u.dot(v));
            let d = w.norm2() / ((s * s + 2.0 * k * w.norm2()).sqrt() + s);
            if !(d > 0.0 && d.is_finite()) { return None; }
            let m = (a + b + (u - v) * d) * 0.5;
            // the number of lines has to stay, so what is nearly straight is a very flat arc
            let bent = |g: Option<Piece>, a: Point2, b: Point2| g.filter(|g| matches!(g, Piece::Arc { r, .. } if *r < 1e5)).or_else(|| { let l = a.dist(b); let c = (a + b) * 0.5 + (b - a).perp() * (1e5 / l); (l > 1e-6).then(|| Piece::Arc { a, b, c, r: c.dist(a), left: true, full: false }) });
            out.extend([bent(arc(a, u, m), a, m)?, bent(arc_back(m, b, v), m, b)?]);
        }
        Some(out)
    }
    /// How far arcs are from it at most.
    fn off(&self, l: &[Piece], exact: &dyn Fn(f64) -> Point2) -> f64 {
        const N: usize = 9;
        let n = l.len() / 2;
        (0..n).flat_map(|i| (1..N).map(move |k| (i, (i as f64 + k as f64 / N as f64) / n as f64))).map(|(i, t)| { let p = exact(t); l[2 * i].distance(p).min(l[2 * i + 1].distance(p)) }).fold(0.0, f64::max)
    }
}

/// The straight lines where a round wall ends for the eye. None for a wall that is seen from its end, and for other faces.
fn rims(s: &Solid, face: usize, f: &Frame) -> KResult<Vec<Curve>> {
    let Some(l) = lies(&s.body)?.get(face) else { return Ok(vec![]) };
    let (o, axis, half) = match l.sits { Sits::Cylinder { o, axis, .. } => (o, axis, 0.0), Sits::Cone { tip, axis, half } => (tip, axis, half), _ => return Ok(vec![]) };
    let Some(z) = (f.z() - axis * f.z().dot(axis)).normalized() else { return Ok(vec![]) };
    let across = axis.cross(z);
    // there the way out of the wall stands square to the way of looking
    let k = half.tan() * axis.dot(f.z()) / f.z().dot(z);
    if k.abs() > 1.0 - 1e-9 { return Ok(vec![]); }
    // the borders of the wall say from where to where
    let mut around = vec![];
    for (i, e) in s.body.edges()?.iter().enumerate() { if e.faces.contains(&face) { around.extend(Curve::of_edge(s, i)?); } }
    let mut out = vec![];
    for side in [-1.0, 1.0] {
        let to = z * k + across * (side * (1.0 - k * k).sqrt());
        let n = axis.cross(to);
        let mut hits: Vec<Vec3> = vec![];
        for c in &around {
            let g = |t: f64| (c.at(t) - o).dot(n);
            const N: usize = 96;
            for i in 0..N {
                let (mut a, mut b) = (i as f64 / N as f64, (i + 1) as f64 / N as f64);
                let (p, q) = (g(a), g(b));
                if p.abs() < 1e-9 { hits.push(c.at(a)); }
                if q.abs() < 1e-9 { hits.push(c.at(b)); }
                if p * q >= 0.0 { continue; }
                for _ in 0..60 { let m = (a + b) / 2.0; if (g(m) < 0.0) == (p < 0.0) { a = m } else { b = m } }
                hits.push(c.at((a + b) / 2.0));
            }
        }
        hits.retain(|p| (*p - o).dot(to) > 0.0);
        let by = |p: &&Vec3, q: &&Vec3| p.dot(axis).total_cmp(&q.dot(axis));
        if let (Some(a), Some(b)) = (hits.iter().min_by(by), hits.iter().max_by(by)) && a.dist(*b) > 1e-6 { out.push(Curve::Straight(*a, *b)); }
    }
    Ok(out)
}

/// Where the paper cuts through a body: the lines that this leaves on each of its faces, always in the same order.
pub struct Cuts(Vec<Vec<Curve>>);

impl Cuts {
    /// The half of the body above the paper has these lines around its new side.
    pub fn new(cx: &Ctx, s: &Solid, f: &Frame) -> KResult<Self> {
        let mut out: Vec<Vec<Curve>> = s.faces.iter().map(|_| vec![]).collect();
        let q = s.body.bounds()?;
        let high = |i: usize| f.to_local(Vec3::new(if i & 1 == 0 { q.min.x } else { q.max.x }, if i & 2 == 0 { q.min.y } else { q.max.y }, if i & 4 == 0 { q.min.z } else { q.max.z })).z;
        let (lo, hi) = (0..8).map(high).fold((f64::MAX, f64::MIN), |b, z| (b.0.min(z), b.1.max(z)));
        if lo > 1e-6 || hi < -1e-6 { return Ok(Self(out)); }
        let l = ((q.size().norm() + q.center().dist(f.origin())) * 1.2 / 10.0).ceil() * 10.0 + 10.0;
        let block = Occt.cuboid(cx, &f.with_origin(f.origin() - f.x() * l - f.y() * l), Vec3::new(2.0 * l, 2.0 * l, 2.0 * l))?;
        let mut found = vec![];
        // a part that hangs from the paper has nothing above it
        for op in [BoolOp::Intersection, BoolOp::Difference] {
            for half in Occt.boolean(cx, op, &[&s.body], &[&block])? { found.extend(border(&half, f)?); }
            if !found.is_empty() { break; }
        }
        // ends that meet are the same place
        let mut ends: Vec<Vec3> = found.iter().filter(|c| matches!(c.0, Curve::Round { .. })).flat_map(|c| [c.0.at(0.0), c.0.at(1.0)]).collect();
        for (c, ..) in &mut found { if let Some(l) = match c { Curve::Straight(a, b) => Some([a, b]), Curve::Exact(c) => match &mut c.poles[..] { [a, .., b] => Some([a, b]), _ => None }, Curve::Round { .. } => None } { for p in l { if let Some(e) = ends.iter().find(|e| e.dist(*p) < 1e-5) { *p = *e; } else { ends.push(*p); } } } }
        let (lies, mut mesh) = (lies(&s.body)?, None);
        for (c, lie) in found {
            let mut l: Vec<usize> = lies.iter().enumerate().filter(|(_, q)| q.from == lie.from && same(&q.sits, &lie.sits)).map(|q| q.0).collect();
            if l.is_empty() { l = lies.iter().enumerate().filter(|(_, q)| same(&q.sits, &lie.sits)).map(|q| q.0).collect(); }
            let i = match l[..] {
                [i] => i,
                [] => continue,
                _ => {
                    if mesh.is_none() { mesh = Some(show(&s.body, Fine { chord: 0.1, turn: 0.35, small: 0.0 })?); }
                    let (Some(m), p) = (&mesh, c.at(0.5)) else { continue };
                    let near = m.tri.iter().map(|t| t.map(|i| i as usize)).filter(|t| l.contains(&(m.face[t[0]] as usize))).map(|t| (m.face[t[0]] as usize, beside(p, t.map(|i| m.at[i])))).min_by(|a, b| a.1.total_cmp(&b.1));
                    near.map_or(l[0], |n| n.0)
                }
            };
            out[i].push(c);
        }
        // along the way that they are farthest apart
        for l in &mut out {
            let at = |c: &Curve| { let p = f.to_local(c.at(0.5)); [p.x, p.y] };
            let wide = |k: usize| { let v = l.iter().map(|c| at(c)[k]); v.clone().fold(f64::MIN, f64::max) - v.fold(f64::MAX, f64::min) };
            let k = usize::from(wide(1) > wide(0));
            l.sort_by(|a, b| at(a)[k].total_cmp(&at(b)[k]));
        }
        Ok(Self(out))
    }
    /// All lines as they lie in the drawing, with the number of their face.
    pub fn seen(&self, names: &[Face], f: &Frame) -> Vec<(usize, Shadow)> {
        self.0.iter().zip(names).enumerate().flat_map(|(i, (l, name))| l.iter().enumerate().filter_map(move |(k, c)| {
            let (g, high) = c.on(f, None)?;
            Some((i, (numbered(g, |n| Cast::Cut(((*name, (k as u32, l.len() as u32)), n)).into()), high)))
        })).collect()
    }
}
/// The lines of half a body that lie on the paper, and the face each of them ends.
fn border(half: &Body, f: &Frame) -> KResult<Vec<(Curve, Lie)>> {
    let l = lies(half)?;
    let flat = |i: &usize| matches!(l.get(*i), Some(Lie { sits: Sits::Plane { o, n }, .. }) if n.cross(f.z()).norm() < 1e-7 && f.to_local(*o).z.abs() < 1e-5);
    let mut out = vec![];
    for (i, e) in half.edges()?.iter().enumerate() {
        // the edge of a surface has the same face on both sides
        let mut side: Vec<usize> = e.faces.iter().copied().filter(|i| !flat(i)).collect();
        side.dedup();
        let [side] = side[..] else { continue };
        if trace(half, i).iter().any(|p| f.to_local(*p).z.abs() > 1e-5) { continue; }
        if let (Some(c), Some(lie)) = (Curve::of(half, i)?, l.get(side)) { out.push((c, lie.clone())); }
    }
    Ok(out)
}
/// Whether both lie on the same surface.
fn same(a: &Sits, b: &Sits) -> bool {
    let at = |p: &Vec3, q: &Vec3| p.dist(*q) < 1e-5;
    let way = |p: &Vec3, q: &Vec3| p.cross(*q).norm() < 1e-7;
    let line = |o: &Vec3, p: &Vec3, d: &Vec3| (*p - *o).cross(*d).norm() < 1e-5;
    match (a, b) {
        (Sits::Plane { o, n }, Sits::Plane { o: p, n: m }) => at(n, m) && (*p - *o).dot(*n).abs() < 1e-5,
        (Sits::Cylinder { o, axis, r }, Sits::Cylinder { o: p, axis: d, r: q }) => way(axis, d) && line(o, p, axis) && (r - q).abs() < 1e-6,
        (Sits::Cone { tip, axis, half }, Sits::Cone { tip: p, axis: d, half: q }) => at(tip, p) && at(axis, d) && (half - q).abs() < 1e-7,
        (Sits::Sphere { o, r }, Sits::Sphere { o: p, r: q }) => at(o, p) && (r - q).abs() < 1e-6,
        (Sits::Torus { o, axis, major, minor }, Sits::Torus { o: p, axis: d, major: q, minor: k }) => at(o, p) && way(axis, d) && (major - q).abs() < 1e-6 && (minor - k).abs() < 1e-6,
        (Sits::Other, Sits::Other) => true,
        _ => false,
    }
}
/// How far a place is from a triangle.
fn beside(p: Vec3, [a, b, c]: [Vec3; 3]) -> f64 {
    let (u, v, w) = (b - a, c - a, p - a);
    let n = u.cross(v);
    if let Some(m) = n.normalized() {
        let k = n.norm2();
        let (s, t) = (w.cross(v).dot(n) / k, u.cross(w).dot(n) / k);
        if s >= 0.0 && t >= 0.0 && s + t <= 1.0 { return w.dot(m).abs(); }
    }
    let side = |a: Vec3, b: Vec3| { let d = b - a; let t = if d.norm2() > 0.0 { ((p - a).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; p.dist(a + d * t) };
    side(a, b).min(side(b, c)).min(side(c, a))
}

/// What is projected, with what each of its lines follows, and how far above the paper it lies.
pub type Shadow = (Vec<(Piece, Source)>, f64);

/// Numbers the arcs of a curve.
fn numbered(l: Vec<Piece>, of: impl Fn((u32, u32)) -> Source) -> Vec<(Piece, Source)> { let n = l.len() as u32; l.into_iter().enumerate().map(|(i, g)| (g, of((i as u32, n)))).collect() }

/// An edge of any kind. One that stands upright on the paper leaves nothing there.
pub fn of_edge(s: &Solid, edge: usize, name: Edge, f: &Frame) -> KResult<Option<Shadow>> {
    let Some((l, high)) = Curve::of_edge(s, edge)?.and_then(|c| c.on(f, None)) else { return Ok(None) };
    Ok(Some((if l.len() == 1 { vec![(l[0].clone(), name.into())] } else { numbered(l, |n| Cast::Bit((name, n)).into()) }, high)))
}
/// The outline of a round wall that is seen from its side.
pub fn of_rim(s: &Solid, face: usize, name: Face, f: &Frame) -> KResult<Option<Shadow>> {
    let l: Vec<(Vec<Piece>, f64)> = rims(s, face, f)?.iter().filter_map(|c| c.on(f, None)).collect();
    // both or none: which of the two it is has to stay clear
    if l.len() != 2 { return Ok(None); }
    let high = (l[0].1 + l[1].1) / 2.0;
    Ok(Some((numbered(l.into_iter().flat_map(|l| l.0).collect(), |n| Cast::Rim((name, n)).into()), high)))
}
/// A line of another sketch.
pub fn of_line(step: u32, line: u32, g: &Piece, on: &Frame, f: &Frame) -> Option<Shadow> {
    let (l, high) = Curve::of_piece(g, on).on(f, None)?;
    Some((numbered(l, |n| Cast::Line(((step, line), n)).into()), high))
}

/// A curve in space, all of it. Its pieces stay what they are, a spline a spline, so nothing of it is lost.
pub fn of_way(step: u32, way: &Path, f: &Frame) -> Option<Shadow> {
    let l = cast_way(way, f)?;
    let high = l.iter().map(|g| g.1).sum::<f64>() / l.len() as f64;
    // no line of a drawing has the number 0
    Some((numbered(l.into_iter().map(|g| g.0).collect(), |n| Cast::Line(((step, 0), n)).into()), high))
}
fn cast_way(way: &Path, f: &Frame) -> Option<Vec<(Piece, f64)>> {
    let l: Vec<_> = way.segs.iter().map(|s| Curve::of_way(s, f.z())).collect::<Option<Vec<_>>>()?.iter().filter_map(|c| c.on(f, None)).filter_map(|(mut g, high)| Some((g.pop()?, high))).collect();
    (!l.is_empty()).then_some(l)
}

/// An edge as it is seen straight from above on a flat place, and how far above it lies on average. `None` for one that is
/// neither straight nor round there.
pub fn on_paper(s: &Solid, edge: usize, f: &Frame) -> KResult<Option<(Piece, f64)>> {
    Ok(Curve::of_edge(s, edge)?.and_then(|c| c.on(f, Some(1))).filter(|l| l.0.len() == 1).map(|mut l| (l.0.remove(0), l.1)))
}

/// Takes an edge into a drawing. Its ends stay where they are put, and move only when the edge does.
pub fn take(sk: &mut Sketch, g: &Piece, help: bool) -> Result<EntityId, Refusal> {
    // where neighbours meet they share a point
    let at = |sk: &mut Sketch, p: Point2| -> Result<PointId, Refusal> {
        if let Some(q) = sk.fixed().iter().copied().find(|q| *q != PointId::ORIGIN && sk.point(*q).is_some_and(|x| x.dist(p) < 1e-6)) { return Ok(q); }
        let q = sk.add_point(p)?;
        sk.set_fixed(q, true);
        Ok(q)
    };
    let id = match *g {
        Piece::Line { a, b } => { let (a, b) = (at(sk, a)?, at(sk, b)?); sk.line(a, b)? }
        Piece::Arc { c, r, full: true, .. } => { let c = at(sk, c)?; let id = sk.circle(c, r)?; sk.tie(Ask::from(ConKind::Dia(id)).value(2.0 * r).quiet())?; id }
        Piece::Arc { a, b, c, left, .. } => { let (a, b) = if left { (a, b) } else { (b, a) }; let (c, a, b) = (at(sk, c)?, at(sk, a)?, at(sk, b)?); sk.arc(c, a, b)? }
        Piece::Free(ref f) => {
            let e = f.exact();
            // an ellipse all the way round has no ends
            let made = if f.full && matches!(e, Exact::Ellipse { .. }) { sk.free_piece(&e, f.a, f.b)? } else { let (a, b) = (at(sk, f.a)?, at(sk, f.b)?); sk.free_piece(&e, a, b)? };
            // the axes of an ellipse carry its sizes, and it has none of its own here
            sk.remove(&made.help, &[]);
            for p in made.pts { sk.set_fixed(p, true); }
            made.ents[0]
        }
    };
    sk.set_help(id, help);
    Ok(id)
}

/// Moves a line to where its edge is now. `None` if the edge is of another kind now, else whether anything moved. Ends that
/// were cut off or drawn on are not those of the edge any more, and stay.
fn lead(sk: &mut Sketch, e: EntityId, g: &Piece) -> Option<bool> {
    let go = |sk: &mut Sketch, p: PointId, to: Point2| p != PointId::ORIGIN && sk.fixed().contains(&p) && sk.point(p).is_some_and(|q| q.dist(to) > 1e-7) && sk.move_point(p, to).is_ok();
    Some(match (sk.entity(e)?, g.clone()) {
        (Entity::Line { a, b }, Piece::Line { a: p, b: q }) => {
            // the same way round as before
            let (p, q) = if (sk.point(b)? - sk.point(a)?).dot(q - p) < 0.0 { (q, p) } else { (p, q) };
            go(sk, a, p) | go(sk, b, q)
        }
        (Entity::Circle { c, r: old }, Piece::Arc { c: to, r, full: true, .. }) => {
            let wide = (old - r).abs() > 1e-7;
            if wide {
                sk.set_radius(e, r).ok()?;
                let own = sk.constraints().iter().find(|k| k.quiet && k.kind == ConKind::Dia(e)).map(|k| k.id);
                if let Some(k) = own { sk.set_value(k, 2.0 * r).ok()?; }
            }
            go(sk, c, to) | wide
        }
        (Entity::Arc { c, a, b }, Piece::Arc { a: p, b: q, c: m, r, left, full }) => {
            let (p, q) = if left { (p, q) } else { (q, p) };
            // what is left of a circle, and ends that were cut off: they stay in the same direction, as far out as the curve is now
            let from = sk.point(c)?;
            let out = |sk: &mut Sketch, e: PointId| -> bool {
                let Some(at) = sk.point(e).filter(|_| !sk.fixed().contains(&e)) else { return false };
                let to = m + (at - from).normalized().unwrap_or(Point2::new(1.0, 0.0)) * r;
                (at.dist(from) - r).abs().max(from.dist(m)) > 1e-7 && sk.move_point(e, to).is_ok()
            };
            let mut moved = out(sk, a) | out(sk, b);
            if let Some(k) = sk.constraints().iter().find(|k| k.quiet && k.kind == ConKind::Dia(e) && (k.value - 2.0 * r).abs() > 1e-7).map(|k| k.id) { sk.set_value(k, 2.0 * r).ok()?; moved = true; }
            moved |= go(sk, c, m);
            if !full { moved |= go(sk, a, p) | go(sk, b, q); }
            moved
        }
        (Entity::Ellipse { c, a, b, ends }, g @ (Piece::Arc { .. } | Piece::Free(_))) => {
            let (m, u, v, p, q, full) = match g {
                Piece::Arc { a: p, b: q, c, r, left, full } => { let (p, q) = if left { (p, q) } else { (q, p) }; (c, Point2::new(r, 0.0), Point2::new(0.0, r), p, q, full) }
                Piece::Free(ref f) => { let Exact::Ellipse { c, u, v, from, to } = f.exact() else { return None }; let (p, q) = if (u.cross(v) > 0.0) == (to > from) { (f.a, f.b) } else { (f.b, f.a) }; (c, u, v, p, q, f.full) }
                Piece::Line { .. } => return None,
            };
            if ends.is_none() && !full { return None; }
            let from = sk.point(c)?;
            let (x, y) = (sk.point(a)? - from, sk.point(b)? - from);
            // the axes stay with the ends that they had: each can become the longer one
            let (nx, ny) = if (u.norm() - v.norm()).abs() < 1e-9 * u.norm() { let d = x.normalized()?; (d * u.norm(), d.perp() * if x.cross(y) < 0.0 { -v.norm() } else { v.norm() }) } else {
                [(u, v), (v, u)].into_iter().flat_map(|(p, q)| [(p, q), (-p, q), (p, -q), (-p, -q)]).min_by(|l, r| (l.0.dist(x) + l.1.dist(y)).total_cmp(&(r.0.dist(x) + r.1.dist(y))))?
            };
            let mut moved = false;
            // what was cut off stays as far along
            for e in ends.into_iter().flatten().filter(|e| !sk.fixed().contains(e)).collect::<Vec<_>>() {
                let (w, d) = (sk.point(e)? - from, x.cross(y));
                let (s, k) = (x.cross(w) / d).atan2(w.cross(y) / d).sin_cos();
                let to = m + nx * k + ny * s;
                moved |= sk.point(e)?.dist(to) > 1e-7 && sk.move_point(e, to).is_ok();
            }
            moved |= go(sk, c, m) | go(sk, a, m + nx) | go(sk, b, m + ny);
            if let (Some([i, j]), false) = (ends, full) { moved |= go(sk, i, p) | go(sk, j, q); }
            moved
        }
        (Entity::Spline(_), g) => sk.follow_curve(e, &match g {
            Piece::Free(ref q) if let e @ Exact::Spline { .. } = q.exact() => e,
            g => as_spline(&g),
        }).ok()?,
        _ => return None,
    })
}

/// A line, or a part of a circle or an ellipse, in the form of a spline. What was a spline follows what is one no more.
fn as_spline(g: &Piece) -> Exact {
    let oval = |c: Point2, u: Point2, v: Point2, from: f64, sweep: f64| { let n = Nurbs::oval(c, u, if sweep < 0.0 { -v } else { v }, if sweep < 0.0 { -from } else { from }, sweep.abs()); Exact::Spline { degree: n.degree, knots: n.knots, poles: n.poles, weights: n.weights } };
    match g {
        Piece::Line { a, b } => Exact::Spline { degree: 1, knots: vec![0.0, 0.0, 1.0, 1.0], poles: vec![*a, *b], weights: vec![] },
        Piece::Arc { a, c, .. } => oval(*c, *a - *c, (*a - *c).perp(), 0.0, g.sweep()),
        Piece::Free(q) => match q.exact() { Exact::Ellipse { c, u, v, from, to } => oval(c, u, v, from, to - from), e => e },
    }
}

impl Run<'_> {
    /// Where all lines are now that come from the same thing, how many there are of them, and how far arcs are off.
    fn cast(&self, of: &Source, f: &Frame, was: Option<Piece>, cuts: &mut BTreeMap<(u32, usize), Cuts>) -> Do<Option<Vec<Piece>>> {
        let (c, n) = match of {
            Source::Edge(e) => match self.any_edge(e) { Ok((b, k)) => (Curve::of_edge(b, k)?, 1), Err(_) => return Ok(None) },
            Source::Cast(Cast::Bit((e, (_, n)))) => match self.any_edge(e) { Ok((b, k)) => (Curve::of_edge(b, k)?, *n), Err(_) => return Ok(None) },
            Source::Cast(Cast::Line(((step, 0), (_, n)))) => {
                let l = self.ways.get(step).and_then(|w| cast_way(&w.path, f));
                return Ok(l.filter(|l| l.len() == *n as usize).map(|l| l.into_iter().map(|g| g.0).collect()));
            }
            Source::Cast(Cast::Line(((step, line), (_, n)))) => match self.flat(*step) { Ok(q) => (q.plan.every.iter().find(|l| l.0 == *line).map(|l| Curve::of_piece(&l.1, &q.frame)), *n), Err(_) => return Ok(None) },
            Source::Cast(Cast::Rim((name, _))) => {
                let Ok((b, i)) = self.any_face(name) else { return Ok(None) };
                let l: Vec<Piece> = rims(b, i, f)?.iter().filter_map(|c| c.on(f, None)).flat_map(|l| l.0).collect();
                return Ok((l.len() == 2).then_some(l));
            }
            Source::Cast(Cast::Cut(((name, (k, all)), (_, n)))) => {
                let of = self.place_of(name);
                let whose = if name.is_beside() { name.step } else { 0 };
                let Some(first) = Self::face_in(of, name) else { return Ok(None) };
                self.found(name, of[first.0].faces[first.1]);
                // a ball and a ring of one turned drawing have no border, and the same name: the number of lines tells them apart, and where the drawn one is
                let twins = of.iter().enumerate().flat_map(|(b, s)| s.faces.iter().enumerate().filter(|g| g.1 == name).map(move |g| (b, g.0))).filter(|g| *g != first);
                let mut now: Option<(f64, Curve)> = None;
                for (b, i) in [first].into_iter().chain(twins) {
                    if let std::collections::btree_map::Entry::Vacant(q) = cuts.entry((whose, b)) { q.insert(Cuts::new(&Ctx::new(0, self.how.cancel.clone()), &of[b], f)?); }
                    if let Some(l) = cuts.get(&(whose, b)).map(|q| &q.0[i]).filter(|l| l.len() == *all as usize) && let Some(c) = l.get(*k as usize) {
                        let p = f.to_local(c.at(0.5));
                        let off = was.as_ref().map_or(0.0, |g| g.distance(Point2::new(p.x, p.y)));
                        if now.as_ref().is_none_or(|n| off < n.0 - 1e-6) { now = Some((off, c.clone())); }
                    }
                }
                (now.map(|n| n.1), *n)
            }
        };
        let Some(c) = c else { return Ok(None) };
        let Some((l, _)) = c.on(f, (n > 1).then_some(n as usize / 2)) else { return Ok(None) };
        if l.len() != n as usize { return Ok(None); }
        if n > 1 { let exact = |t: f64| { let q = f.to_local(c.at(t)); Point2::new(q.x, q.y) }; let off = c.off(&l, &exact); if off > WORN { self.remark(Fault::new(say!("A projected curve is up to {:.2} mm away from what it follows, since that has changed a lot. Project it again to have it exact", off))); } }
        Ok(Some(l))
    }

    /// The drawing of a sketch with all projected lines where they are now.
    pub fn follow(&self, id: u32, ties: &[(u32, Source)], f: &Frame, plan: Arc<Plan>) -> Do<Arc<Plan>> {
        let mut sk = plan.drawn.clone();
        let (mut lost, mut moved, mut last) = (vec![], false, None::<(Source, Option<Vec<Piece>>)>);
        // curves with an end that was cut off: it lies where the rest of the drawing crosses the curve
        let mut cut: Vec<(EntityId, Piece)> = vec![];
        let mut cuts = BTreeMap::new();
        for (i, (line, from)) in ties.iter().enumerate() {
            let e = EntityId::new(*line);
            if sk.entity(e).is_none() { continue; }
            // the arcs of a curve come one after the other, and are worked out once
            let (no, whole) = match from {
                Source::Edge(_) => (0, from.clone()),
                Source::Cast(Cast::Bit((e, (k, n)))) => (*k, Cast::Bit((*e, (0, *n))).into()),
                Source::Cast(Cast::Line((l, (k, n)))) => (*k, Cast::Line((*l, (0, *n))).into()),
                Source::Cast(Cast::Rim((f, (k, n)))) => (*k, Cast::Rim((*f, (0, *n))).into()),
                Source::Cast(Cast::Cut((f, (k, n)))) => (*k, Cast::Cut((*f, (0, *n))).into()),
            };
            if last.as_ref().is_none_or(|l| l.0 != whole) { let now = self.cast(&whole, f, sk.piece(e), &mut cuts)?; last = Some((whole, now)); }
            let now = last.as_ref().and_then(|l| l.1.as_ref()?.get(no as usize).cloned());
            if let (Some(g @ Piece::Free(_)), Some(Entity::Spline(q))) = (&now, sk.entity(e)) && !q.is_through() && [q.pts.first(), q.pts.last()].into_iter().flatten().any(|p| !sk.fixed().contains(p)) { cut.push((e, g.clone())); }
            match now.and_then(|g| lead(&mut sk, e, &g)) { Some(m) => moved |= m, None => lost.push(i) }
        }
        if !lost.is_empty() { self.remark(Fault::new(say!("What a projected line follows is gone|What {} projected lines follow is gone", lost.len())).fix(if lost.len() == 1 { say!("Keep the line as it is") } else { say!("Keep the lines as they are") }, Mend::Drop(id, lost))); }
        if !moved { return Ok(plan); }
        let mut ok = sk.solve().ok;
        for _ in 0..100 {
            if !ok || cut.is_empty() { break; }
            let mut off = false;
            for (e, g) in &cut { off |= lead(&mut sk, *e, g) == Some(true); }
            if !off { break; }
            ok = sk.solve().ok;
        }
        if !ok { self.remark(Fault::new(say!("The drawing cannot follow the part any further: its sizes and rules do not allow it"))); return Ok(plan); }
        Ok(Arc::new(Plan::written(sk, plan.texts.iter().map(|t| t.0.clone()), plan.repeats.clone()).map_err(crate::fault::Fault::new)?))
    }
}
