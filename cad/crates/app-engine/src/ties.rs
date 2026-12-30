//! What is projected into a drawing: edges of the part, the outline of round walls, lines of other sketches. The lines go where that goes.
//! A sketch knows straight lines and arcs only, so any other curve becomes a row of arcs, never more than `OFF` away from it if `MOST` allows.
use crate::fault::{Do, Fault, Mend};
use crate::run::Run;
use crate::{Plan, Solid};
use crate::letters::{arc, arc_back};
use app_doc::names::{Edge, Face};
use app_doc::steps::{Cast, Source};
use app_sketch::{Ask, ConKind, Entity, EntityId, Exact, Piece, Point2, PointId, Refusal, Sketch};
use kern_math::{Frame, Vec3};
use kern_occt::show::{Sits, lies, trace};
use kern_script::kernel::{EdgeKind, KResult};
use std::f64::consts::TAU;
use std::sync::Arc;

/// How far an arc may be from the curve it stands for, in mm, when it is projected, and how far after the part has changed.
pub const OFF: f64 = 0.005;
const WORN: f64 = 0.05;
/// More arcs than twice this are never laid along one curve.
const MOST: usize = 40;

/// A line in space.
enum Curve { Straight(Vec3, Vec3), /** `c + u cos + v sin`, from 0 on. An ellipse if these are not equally long. */ Round { c: Vec3, u: Vec3, v: Vec3, sweep: f64 }, /** Places at even steps along it. */ Free(Vec<Vec3>) }

impl Curve {
    fn at(&self, t: f64) -> Vec3 {
        match self {
            Self::Straight(a, b) => *a + (*b - *a) * t,
            Self::Round { c, u, v, sweep } => { let (s, k) = (sweep * t).sin_cos(); *c + *u * k + *v * s }
            Self::Free(p) => {
                // a curve of the fifth degree through the six places around it
                let (n, x) = (p.len(), t * (p.len() - 1) as f64);
                let m = n.min(6);
                let from = (x.floor() as isize - 2).clamp(0, (n - m) as isize) as usize;
                (from..from + m).fold(Vec3::ZERO, |s, i| s + p[i] * (from..from + m).filter(|j| *j != i).map(|j| (x - j as f64) / (i as f64 - j as f64)).product::<f64>())
            }
        }
    }
    fn of_edge(s: &Solid, edge: usize) -> KResult<Option<Self>> {
        let Some(e) = s.body.edges()?.get(edge) else { return Ok(None) };
        let p = trace(&s.body, edge);
        let (Some(a), Some(b)) = (p.first().copied(), p.last().copied()) else { return Ok(None) };
        Ok(Some(match e.kind {
            EdgeKind::Line { .. } => Self::Straight(a, b),
            EdgeKind::Circle { center: c, axis, .. } => {
                let (u, v) = (a - c, axis.cross(a - c));
                // the way it goes, step by step, since it may be more than half a turn
                let turn = |q: Vec3| (q - c).dot(v).atan2((q - c).dot(u));
                Self::Round { c, u, v, sweep: p.windows(2).map(|w| { let d = turn(w[1]) - turn(w[0]); d - TAU * (d / TAU).round() }).sum() }
            }
            EdgeKind::Other => Self::Free(p),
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
                Exact::Spline { knots, .. } => { let n = (knots.len() * 32).clamp(96, 4096); Self::Free((0..=n).map(|i| up(g.at(i as f64 / n as f64).0)).collect()) }
            },
        }
    }

    /// As it is seen straight from above on a flat place, and how far above it lies on average. `None` where nothing is left of it.
    /// `pairs` asks for as many arcs as that, two by two, instead of as many as it takes.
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
        const N: usize = 240;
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
        let row = |n: usize| self.arcs(n, &exact, &flat);
        let l = match pairs { Some(n) => row(n)?, None => (2..=MOST).find_map(|n| row(n).filter(|l| self.off(l, &exact) < OFF)).or_else(|| row(MOST))? };
        Some((l, high))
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
    let mut out = vec![];
    for side in [-1.0, 1.0] {
        let to = z * k + across * (side * (1.0 - k * k).sqrt());
        let n = axis.cross(to);
        // the borders of the wall say from where to where
        let mut hits: Vec<Vec3> = vec![];
        for (i, e) in s.body.edges()?.iter().enumerate() {
            if !e.faces.contains(&face) { continue; }
            let Some(c) = Curve::of_edge(s, i)? else { continue };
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
            let (a, b) = (at(sk, f.a)?, at(sk, f.b)?);
            let made = sk.free_piece(&f.exact(), a, b)?;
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
        (Entity::Arc { c, a, b }, Piece::Arc { a: p, b: q, c: m, left, full: false, .. }) => { let (p, q) = if left { (p, q) } else { (q, p) }; go(sk, c, m) | go(sk, a, p) | go(sk, b, q) }
        _ => return None,
    })
}

impl Run<'_> {
    /// Where all lines are now that come from the same thing, how many there are of them, and how far arcs are off.
    fn cast(&self, of: &Source, f: &Frame) -> Do<Option<Vec<Piece>>> {
        let (c, n) = match of {
            Source::Edge(e) => match self.edge(e) { Ok((b, k)) => (Curve::of_edge(&self.bodies[b], k)?, 1), Err(_) => return Ok(None) },
            Source::Cast(Cast::Bit((e, (_, n)))) => match self.edge(e) { Ok((b, k)) => (Curve::of_edge(&self.bodies[b], k)?, *n), Err(_) => return Ok(None) },
            Source::Cast(Cast::Line(((step, line), (_, n)))) => match self.flat(*step) { Ok(q) => (q.plan.every.iter().find(|l| l.0 == *line).map(|l| Curve::of_piece(&l.1, &q.frame)), *n), Err(_) => return Ok(None) },
            Source::Cast(Cast::Rim((name, _))) => {
                let Ok((b, i)) = self.face(name) else { return Ok(None) };
                let l: Vec<Piece> = rims(&self.bodies[b], i, f)?.iter().filter_map(|c| c.on(f, None)).flat_map(|l| l.0).collect();
                return Ok((l.len() == 2).then_some(l));
            }
        };
        let Some(c) = c else { return Ok(None) };
        let Some((l, _)) = c.on(f, Some((n as usize / 2).max(1))) else { return Ok(None) };
        if l.len() != n as usize { return Ok(None); }
        if n > 1 { let exact = |t: f64| { let q = f.to_local(c.at(t)); Point2::new(q.x, q.y) }; let off = c.off(&l, &exact); if off > WORN { self.remark(Fault::new(format!("A projected curve is up to {:.2} mm away from what it follows, since that has changed a lot. Project it again to have it exact", off))); } }
        Ok(Some(l))
    }

    /// The drawing of a sketch with all projected lines where they are now.
    pub fn follow(&self, id: u32, ties: &[(u32, Source)], f: &Frame, plan: Arc<Plan>) -> Do<Arc<Plan>> {
        let mut sk = plan.sketch.clone();
        let (mut lost, mut moved, mut last) = (vec![], false, None::<(Source, Option<Vec<Piece>>)>);
        for (i, (line, from)) in ties.iter().enumerate() {
            let e = EntityId::new(*line);
            if sk.entity(e).is_none() { continue; }
            // the arcs of a curve come one after the other, and are worked out once
            let (no, whole) = match from {
                Source::Edge(_) => (0, from.clone()),
                Source::Cast(Cast::Bit((e, (k, n)))) => (*k, Cast::Bit((*e, (0, *n))).into()),
                Source::Cast(Cast::Line((l, (k, n)))) => (*k, Cast::Line((*l, (0, *n))).into()),
                Source::Cast(Cast::Rim((f, (k, n)))) => (*k, Cast::Rim((*f, (0, *n))).into()),
            };
            if last.as_ref().is_none_or(|l| l.0 != whole) { let now = self.cast(&whole, f)?; last = Some((whole, now)); }
            let now = last.as_ref().and_then(|l| l.1.as_ref()?.get(no as usize).cloned());
            match now.and_then(|g| lead(&mut sk, e, &g)) { Some(m) => moved |= m, None => lost.push(i) }
        }
        if !lost.is_empty() { self.remark(Fault::new(if lost.len() == 1 { "What a projected line follows is gone".into() } else { format!("What {} projected lines follow is gone", lost.len()) }).fix(if lost.len() == 1 { "Keep the line as it is" } else { "Keep the lines as they are" }, Mend::Drop(id, lost))); }
        if !moved { return Ok(plan); }
        if !sk.solve().ok { self.remark(Fault::new("The drawing cannot follow the part any further: its sizes and rules do not allow it")); return Ok(plan); }
        Ok(Arc::new(Plan::of(sk)))
    }
}
