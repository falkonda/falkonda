//! Help while drawing: the most useful place for the next point, and what would hold it there.

use crate::geom::{Piece, meets, round};
use crate::model::{ConId, ConKind as K, Entity, EntityId, PointId, Sketch, Span};
use crate::words::{Refusal, num, say};
use ecad_say::{Said, say};
use kern_math::{Point2, Vec2};
use std::f64::consts::PI;

/// A point or a thing that a [`Snap`] speaks about: one that is there, or the one that is just being drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ref<T> { New, There(T) }

/// A constraint that would hold what is being drawn.
pub type Hold = K<Ref<PointId>, Ref<EntityId>>;

/// What is being drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Draw {
    /// A line from `from` to the pointer, or only a point.
    #[default]
    Line,
    /// A rectangle with one corner at `from`.
    Rect,
    /// A circle about `from`.
    Circle,
}

/// What a tool has drawn so far.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pen<'a> {
    pub draw: Draw,
    /// Where it begins. `None` before the first click.
    pub from: Option<Point2>,
    /// The line or arc that a new line goes on from.
    pub chain: Option<EntityId>,
    /// What is not offered, for example what is being dragged itself.
    pub skip_points: &'a [PointId],
    pub skip_ents: &'a [EntityId],
}

/// A place that is offered for the next point.
#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub p: Point2,
    /// What to write beside the pointer. It may be empty. [`Snap::words`] puts `then` behind it.
    pub say: Said,
    /// What else holds it there, or how long it gets: `on the line`, `in line`, `30 mm`.
    pub then: Said,
    /// `then` is only a size.
    pub sized: bool,
    /// It is in line with another point, and `then`, or `say` without it, tells so.
    pub in_line: bool,
    /// What would hold it there. In a circle that is being drawn `New` stands for the circle, else for the line.
    pub cons: Vec<Hold>,
    /// Lines to show, from what is meant to the place.
    pub guides: Vec<[Point2; 2]>,
    /// A point that is there already, to be shared.
    pub join: Option<PointId>,
    /// Only a round length or direction. Nothing will hold it.
    pub weak: bool,
    /// The radius of a circle that is being drawn.
    pub r: Option<f64>,
}

impl Snap {
    fn new(p: Point2, say: Said, cons: Vec<Hold>) -> Self { Self { p, say, then: Said::default(), sized: false, in_line: false, cons, guides: vec![], join: None, weak: false, r: None } }
    fn weak(p: Point2, say: Said) -> Self { Self { weak: true, ..Self::new(p, say, vec![]) } }
    fn and(self, then: Said) -> Self { Self { then, ..self } }
    fn size(self, size: Option<Said>) -> Self { Self { sized: size.is_some(), then: size.unwrap_or_default(), ..self } }
    /// All there is to write beside the pointer: `Corner`, `Level, 30 mm`.
    pub fn words(&self) -> Said { self.say.clone().then(self.then.clone(), ", ") }
    fn share(p: PointId, at: Point2) -> Self { Self { join: Some(p), ..Self::new(at, Said::default(), vec![]) } }
    fn guide(mut self, from: Point2, to: Point2) -> Self { self.guides.push([from, to]); self }
}
/// Just a place.
impl From<Point2> for Snap { fn from(p: Point2) -> Self { Self::new(p, Said::default(), vec![]) } }

/// What [`Sketch::place`] has added.
#[derive(Clone, Debug, PartialEq)]
pub struct Placed {
    pub p: PointId,
    pub line: Option<EntityId>,
    pub cons: Vec<ConId>,
}

/// A length as a person would say it: a very round one if that is near, else as fine as the zoom shows.
fn round_off(l: f64, tol: f64) -> (f64, Option<Said>) {
    let k = 10f64.powi(((0.6 * tol).log10() + 1e-9).floor() as i32);
    let m = 0.6 * tol / k;
    let f = if m >= 5.0 { 5.0 } else if m >= 2.0 { 2.0 } else { 1.0 };
    // without the dust that multiplying leaves in the last digits
    let to = |s: f64| { let v = round(l / s) * s; format!("{v:.11e}").parse().unwrap_or(v) };
    let (a, b) = (to(if f == 5.0 { 50.0 } else { f * 5.0 } * k), to(f * k));
    if a > 0.0 && (a - l).abs() < 0.5 * tol { (a, Some(say!("{} mm", num(a)))) } else { (if b > 0.0 { b } else { l }, None) }
}

/// Something close to the pointer.
struct Near { id: EntityId, what: Entity, g: Piece }

impl Near {
    fn on(&self) -> Hold { K::On(Ref::New, Ref::There(self.id)) }
    fn place(&self) -> Said { match self.what { Entity::Axis(crate::Axis::X) => say!("on the X axis"), Entity::Axis(_) => say!("on the Y axis"), _ => say!("on the {}", Said::known(self.what.word())) } }
}

/// The best offer so far. Each has a rank: what holds more or is meant more often wins, unless something else is clearly nearer. Of two
/// that are equally good the first one wins, whatever the last digit says: else two lines on each other would take turns.
struct Offers { at: Point2, tol: f64, low: f64, win: Option<Snap> }

impl Offers {
    fn offer(&mut self, p: Point2, rank: f64, more: impl FnOnce(Point2) -> Snap) {
        let d = p.dist(self.at) / self.tol;
        if d <= 1.0 && d + rank < self.low - 1e-9 { self.low = d + rank; self.win = Some(more(p)); }
    }
}

/// A direction the new line may take.
struct Heading { d: Vec2, say: Said, con: Hold, rank: f64, ahead: bool }

impl Sketch {
    /// The most useful place for the next point near `at`, never more than about `tol` away. `None` if there is nothing better
    /// than the pointer itself.
    pub fn snap(&self, at: Point2, tol: f64, pen: &Pen) -> Option<Snap> {
        if !at.is_finite() || !tol.is_finite() || tol <= 0.0 || pen.from.is_some_and(|p| !p.is_finite()) { return None; }
        let (from, eps, w) = (pen.from, 1e-6 * tol, 1.5 * tol);
        let mut o = Offers { at, tol, low: f64::INFINITY, win: None };

        // what is close by, and which points there are
        let (mut ends, mut drawn, mut near) = (vec![0u32; self.pts.len()], vec![false; self.pts.len()], vec![]);
        drawn[0] = true;
        for e in self.ents.iter().filter(|e| !pen.skip_ents.contains(&e.id)) {
            for p in e.what.points() { drawn[p.0 as usize] = true; }
            for p in e.what.ends().into_iter().flatten() { ends[p.0 as usize] += 1; }
            let Some(g) = self.piece_of(&e.what) else { continue };
            let close = match g {
                Piece::Line { a, b } => a.x.min(b.x) <= at.x + w && a.x.max(b.x) >= at.x - w && a.y.min(b.y) <= at.y + w && a.y.max(b.y) >= at.y - w && a.dist(b) > eps,
                Piece::Arc { c, r, .. } => (at.dist(c) - r).abs() <= w,
                Piece::Free(_) => { let (lo, hi) = g.bounds(); at.x >= lo.x - w && at.x <= hi.x + w && at.y >= lo.y - w && at.y <= hi.y + w && g.distance(at) <= w }
            };
            if close { near.push(Near { id: e.id, what: e.what.clone(), g }); }
        }
        let begins = |p: Point2| from.is_some_and(|q| p.dist(q) < eps);
        let real: Vec<PointId> = (0..self.pts.len() as u32).map(PointId).filter(|&p| drawn[p.0 as usize] && !pen.skip_points.contains(&p) && !begins(self.pt(p))).collect();

        if pen.draw == Draw::Circle { return self.snap_rim(o, from?, &real, &near); }

        if at.y.abs() < w { near.push(Near { id: EntityId::X, what: Entity::Axis(crate::Axis::X), g: Piece::Line { a: Point2::new(at.x - 9.0 * w, 0.0), b: Point2::new(at.x + 9.0 * w, 0.0) } }); }
        if at.x.abs() < w { near.push(Near { id: EntityId::Y, what: Entity::Axis(crate::Axis::Y), g: Piece::Line { a: Point2::new(0.0, at.y - 9.0 * w), b: Point2::new(0.0, at.y + 9.0 * w) } }); }
        for &p in &real { o.offer(self.pt(p), if p != PointId::ORIGIN && ends[p.0 as usize] == 0 { 0.1 } else { 0.0 }, |at| Snap::share(p, at)); }
        let line = from.filter(|f| pen.draw == Draw::Line && f.dist(at) > tol);
        for e in &near { self.snap_on(&mut o, e, line, eps); }
        for (i, e) in near.iter().enumerate() {
            for f in &near[..i] { for q in meets(&e.g, &f.g, eps) { o.offer(q, 0.12, |q| Snap::new(q, say!("Crossing"), vec![f.on(), e.on()])); } }
        }
        self.snap_in_line(&mut o, &real, &near, line, eps);
        if let Some(from) = line { self.snap_ways(&mut o, from, pen.chain, &real, &near, eps); }

        if let Some(win) = &mut o.win {
            if let Some(p) = win.join { *win = Snap { say: self.role(p, &real, &ends, eps), ..Snap::share(p, self.pt(p)) }; }
            if let Some(from) = line && !win.cons.iter().any(|c| c.entities().any(|e| e == Ref::New)) { // it happens to be level: then it is meant
                let same = |a: f64, b: f64| (a - b).abs() < 1e-9 * (1.0 + b.abs());
                if same(win.p.y, from.y) { win.cons.push(K::Level(Span::Line(Ref::New))); }
                if same(win.p.x, from.x) { win.cons.push(K::Upright(Span::Line(Ref::New))); }
            }
            return o.win;
        }
        // nothing to hold on to: at least a round number
        let from = from?;
        let d = at - from;
        let l = d.norm();
        if !(l > tol) { return None; }
        if pen.draw == Draw::Rect {
            let side = |d: f64| if d.abs() > tol { d.signum() * round_off(d.abs(), tol).0 } else { d };
            return Some(Snap::weak(from + Vec2::new(side(d.x), side(d.y)), Said::default()));
        }
        let k = round(d.y.atan2(d.x) / (PI / 12.0)) as i64;
        let u = { let (y, x) = (k as f64 * PI / 12.0).sin_cos(); Vec2::new(x, y) };
        let slant = l > 3.0 * tol && k % 6 != 0 && u.cross(d).abs() < 0.6 * tol;
        let (r, said) = round_off(if slant { u.dot(d) } else { l }, tol);
        Some(if slant { Snap::weak(from + u * r, Said::measure(format!("{}°", (k * 15).abs()))) } else { Snap::weak(from + d / l * r, Said::default()) }.size(said))
    }

    /// What a point is to the user.
    fn role(&self, p: PointId, real: &[PointId], ends: &[u32], eps: f64) -> Said {
        if p == PointId::ORIGIN { return say!("Origin"); }
        match real.iter().filter(|&&q| self.pt(q).dist(self.pt(p)) < eps).map(|q| ends[q.0 as usize]).sum() {
            0 => if self.ents.iter().any(|e| e.what.centre() == Some(p)) { say!("Centre") } else { say!("Point") },
            1 => say!("End"),
            _ => say!("Corner"),
        }
    }

    /// Of a circle only the radius is open: through a point, touching something, or a round diameter.
    fn snap_rim(&self, mut o: Offers, from: Point2, real: &[PointId], near: &[Near]) -> Option<Snap> {
        let (at, tol) = (o.at, o.tol);
        for &p in real { o.offer(self.pt(p), 0.0, |q| Snap { join: Some(p), r: Some(q.dist(from)), ..Snap::new(q, say!("Through this point"), vec![K::On(Ref::There(p), Ref::New)]) }); }
        for e in near {
            let q = e.g.foot(from);
            let r = q.dist(from);
            if r > 1e-6 * tol && e.g.within(q, 1e-6 * tol) { o.offer(q, 0.2, |q| Snap { r: Some(r), ..Snap::new(q, say!("Tangent"), vec![K::Tangent(Ref::New, Ref::There(e.id))]).guide(from, q) }); }
        }
        let l = from.dist(at);
        if o.win.is_some() || !(l > 1e-6 * tol) { return o.win; }
        let (d, said) = round_off(2.0 * l, 2.0 * tol);
        Some(Snap { r: Some(d / 2.0), ..Snap::weak(from + (at - from) / l * (d / 2.0), Said::default()).size(said.map(|_| Said::measure(format!("⌀{}", num(d))))) })
    }

    /// Places on one thing: its middle, its highest and lowest, where the new line touches it or stands square on it.
    fn snap_on(&self, o: &mut Offers, e: &Near, line: Option<Point2>, eps: f64) {
        let (g, tol, axis) = (&e.g, o.tol, matches!(e.what, Entity::Axis(_)));
        let q = g.foot(o.at);
        if g.within(q, 0.0) { o.offer(q, if axis { 0.85 } else { 0.8 }, |q| Snap::new(q, e.place().large(), vec![e.on()])); }
        if axis { return; }
        if !g.is_full() && !g.is_free() { o.offer(g.at(0.5).0, 0.12, |q| Snap::new(q, say!("Middle"), vec![K::Middle(Ref::New, Ref::There(e.id))])); }
        match (g, e.what.centre()) {
            (Piece::Free(f), _) => {
                // where it touches a line from there, and where such a line stands square on it
                let Some(from) = line else { return };
                for (say, touch) in [(say!("Tangent"), true), (say!("Square"), false)] {
                    for (q, _) in f.seen_from(from, touch) {
                        if q.dist(from) <= tol { continue; }
                        if touch { o.offer(q, 0.2, |q| Snap::new(q, say.clone(), vec![e.on(), K::Tangent(Ref::New, Ref::There(e.id))])); } else { o.offer(q, 0.3, |q| Snap::weak(q, say.clone())); }
                    }
                }
            }
            (&Piece::Arc { c, r, .. }, Some(m)) => {
                let word = || Said::known(e.what.word());
                for (say, d) in [(say!("Right of the {}", word()), Vec2::new(r, 0.0)), (say!("Top of the {}", word()), Vec2::new(0.0, r)), (say!("Left of the {}", word()), Vec2::new(-r, 0.0)), (say!("Bottom of the {}", word()), Vec2::new(0.0, -r))] {
                    if !g.within(c + d, eps) { continue; }
                    let span = Span::Points(Ref::New, Ref::There(m));
                    o.offer(c + d, 0.25, |q| Snap::new(q, say.clone(), vec![e.on(), if d.x == 0.0 { K::Upright(span) } else { K::Level(span) }]).guide(c, q));
                }
                let Some(from) = line else { return };
                let d = from.dist(c);
                if !(d > r * (1.0 + 1e-6)) { return; }
                for s in [1.0, -1.0] {
                    let (k, u) = (r / d, (from - c) / d * r);
                    let q = c + u * k + u.perp() * (s * (1.0 - k * k).sqrt());
                    if g.within(q, eps) { o.offer(q, 0.2, |q| Snap::new(q, say!("Tangent"), vec![e.on(), K::Tangent(Ref::New, Ref::There(e.id))]).guide(c, q)); }
                }
            }
            (&Piece::Line { a, b }, _) => {
                let Some(from) = line else { return };
                let (u, q) = (b - a, g.foot(from));
                if u.x.abs().min(u.y.abs()) > 1e-6 * u.x.abs().max(u.y.abs()) && q.dist(from) > tol && g.within(q, eps) {
                    o.offer(q, 0.2, |q| Snap::new(q, say!("Square"), vec![e.on(), K::Square(Ref::New, Ref::There(e.id))]));
                }
            }
            _ => {}
        }
    }

    /// In line with other points: the best one below or above, and the best one to the side. The axes do this for the origin. The
    /// further away such a point is, the nearer the pointer has to be.
    fn snap_in_line(&self, o: &mut Offers, real: &[PointId], near: &[Near], line: Option<Point2>, eps: f64) {
        let (at, tol, w) = (o.at, o.tol, 1.5 * o.tol);
        let (mut up, mut side): (Option<PointId>, Option<PointId>) = (None, None);
        let (mut u, mut v) = (1.0, 1.0);
        for &p in real.iter().filter(|&&p| p != PointId::ORIGIN) {
            let q = self.pt(p);
            let (dx, dy) = ((q.x - at.x).abs() / tol, (q.y - at.y).abs() / tol);
            let (a, b) = (1.4 * dx + dy / 120.0, 1.4 * dy + dx / 120.0);
            if a < u && !line.is_some_and(|f| (q.x - f.x).abs() < eps) { u = a; up = Some(p); }
            if b < v && !line.is_some_and(|f| (q.y - f.y).abs() < eps) { v = b; side = Some(p); }
        }
        let over = |p: PointId| K::Upright(Span::Points(Ref::New, Ref::There(p)));
        let beside = |p: PointId| K::Level(Span::Points(Ref::New, Ref::There(p)));
        for (p, q, d, con) in [
            up.map(|p| (p, Point2::new(self.pt(p).x, at.y), Vec2::new(0.0, w), over(p))),
            side.map(|p| (p, Point2::new(at.x, self.pt(p).y), Vec2::new(w, 0.0), beside(p))),
        ].into_iter().flatten() {
            o.offer(q, 1.0, |q| Snap { in_line: true, ..Snap::new(q, say!("In line"), vec![con]) }.guide(self.pt(p), q));
            let g = Piece::Line { a: q - d, b: q + d };
            for e in near { for q in meets(&g, &e.g, eps) { o.offer(q, 0.5, |q| Snap { in_line: true, ..Snap::new(q, e.place().large(), vec![e.on(), con]).and(say!("in line")) }.guide(self.pt(p), q)); } }
        }
        if let (Some(a), Some(b)) = (up, side) && a != b {
            o.offer(Point2::new(self.pt(a).x, self.pt(b).y), 0.45, |q| Snap::new(q, say!("In line both ways"), vec![over(a), beside(b)]).guide(self.pt(a), q).guide(self.pt(b), q));
        }
    }

    /// Directions the new line may take from where it begins: level, upright, smoothly on from the last one or square to it.
    fn snap_ways(&self, o: &mut Offers, from: Point2, chain: Option<EntityId>, real: &[PointId], near: &[Near], eps: f64) {
        let (at, tol, w) = (o.at, o.tol, 1.5 * o.tol);
        let mut ways = vec![
            Heading { d: Vec2::new(1.0, 0.0), say: say!("Level"), con: K::Level(Span::Line(Ref::New)), rank: 0.0, ahead: false },
            Heading { d: Vec2::new(0.0, 1.0), say: say!("Upright"), con: K::Upright(Span::Line(Ref::New)), rank: 0.0, ahead: false },
        ];
        if let Some((id, g)) = chain.and_then(|id| Some((id, self.piece(id).filter(|g| !g.is_full())?))) {
            let first = g.start().dist(from) < g.end().dist(from);
            let go = if first { -g.at(0.0).1 } else { g.at(1.0).1 };
            if !g.is_line() { ways.push(Heading { d: go, say: say!("Tangent"), con: K::Tangent(Ref::There(id), Ref::New), rank: -0.05, ahead: true }); }
            else if go.x.abs().min(go.y.abs()) > 1e-6 {
                ways.push(Heading { d: go.perp(), say: say!("Square"), con: K::Square(Ref::There(id), Ref::New), rank: 0.0, ahead: false });
                ways.push(Heading { d: go, say: say!("In a row"), con: K::Inline(Ref::There(id), Ref::New), rank: 0.0, ahead: true });
            }
        }
        for Heading { d, say, con, rank, ahead } in ways {
            let (t, go) = ((at - from).dot(d), |t: f64| from + d * t);
            if t.abs() < tol || (ahead && t < 0.0) || go(t).dist(at) > w { continue; }
            o.offer(go(t), 0.8 + rank, |_| {
                let (l, said) = round_off(t.abs(), tol);
                Snap::new(go(if t < 0.0 { -l } else { l }), say.clone(), vec![con]).size(said)
            });
            let g = Piece::Line { a: go(t - w), b: go(t + w) };
            for e in near { for q in meets(&g, &e.g, eps) { if q.dist(from) > tol { o.offer(q, 0.2 + rank, |q| Snap::new(q, say.clone(), vec![con, e.on()]).and(e.place())); } } }
            for &p in real.iter().filter(|&&p| p != PointId::ORIGIN) {
                let q = self.pt(p);
                let span = Span::Points(Ref::New, Ref::There(p));
                let mut try_at = |t: f64, away: f64, by: Hold| o.offer(go(t), 0.3 + rank + away.abs() / tol / 200.0, |s| {
                    if s.dist(q) < eps { Snap::share(p, q) } else { Snap { in_line: true, ..Snap::new(s, say.clone(), vec![con, by]).and(say!("in line")) }.guide(q, s) }
                });
                if d.x.abs() > 0.02 && (q.x - at.x).abs() < w { try_at((q.x - from.x) / d.x, q.y - at.y, K::Upright(span)); }
                if d.y.abs() > 0.02 && (q.y - at.y).abs() < w { try_at((q.y - from.y) / d.y, q.x - at.x, K::Level(span)); }
            }
        }
    }

    /// Does what a snap says: takes the point that is there or makes one, draws a line to it from `from` if that is given, and
    /// holds both. What does not fit is left out. A plain place will do as a snap too.
    pub fn place(&mut self, s: &Snap, from: Option<PointId>, help: bool) -> Result<Placed, Refusal> {
        if from.is_some() && s.join == from { return Err(say(say!("A line needs two different ends."))); }
        if let Some(a) = from { self.see(a.into())?; }
        let to = s.join.map_or(s.p.into(), Into::into);
        self.see(to)?;
        let p = self.take(to);
        let line = from.map(|a| self.put(Entity::Line { a, b: p }, help));
        Ok(Placed { p, line, cons: self.hold(&s.cons, p, line) })
    }

    /// Adds what a snap offered for the point `p` and for the line or circle that was drawn. What does not fit is left out.
    pub fn hold(&mut self, cons: &[Hold], p: PointId, drawn: Option<EntityId>) -> Vec<ConId> {
        let at = |q| Some(match q { Ref::New => p, Ref::There(q) => q });
        let real = |e| match e { Ref::New => drawn, Ref::There(e) => Some(e) };
        cons.iter().filter_map(|c| c.map(at, real)).filter_map(|c| self.add(c).ok()).map(|a| a.id()).collect()
    }
}
