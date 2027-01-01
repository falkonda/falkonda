//! From constraints to equations: what has to become zero, and how fast it changes with every unknown.

use crate::beside::tip;
use crate::geom::{DEG, wrap};
use crate::curve::Recipe;
use crate::model::{Axis, ConKind as K, EntityId, Entity, PointId, Sketch, Span};
use crate::curve::Curve;
use crate::wide::{Arch, Bow, Dir, Spot, Wide, Wish};
use kern_math::Point2;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// An empty slot, or a number that is not there.
pub const NONE: u32 = u32::MAX;
/// How long the axes are as lines.
const AXIS: f64 = 1000.0;

/// Eight forms do for every constraint without free curves. `p q a b c d` are points, `r s` radii, `k` the numbers of the equation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// `k0·u + k1·v + k2·w = k4` for any three unknowns. These are taken out before anything is solved.
    Linear,
    /// `|pq| + k0·r + k1·s = k2`
    Length,
    /// `k0 · (how far p is left of ab) + k1·r = k2`
    Left,
    /// The same for the middle of `pq`, without a radius.
    MidLeft,
    /// `pq` measured along `ab` is zero.
    Across,
    /// The angle from `ab` to `cd` is `k0`. It counts times the length `k1`, so that it is in mm like the others.
    Angle,
    /// `|ab| = |cd|`
    Equal,
    /// Seen from `p`, `b` lies halfway from `q` to `a`, counter-clockwise. The angle counts times the length `k1`. When `q` and `a` lie on
    /// each other, that is halfway round.
    Halfway,
    /// Something about a free curve: `of[0]` is its place among [`System::wide`].
    Curve,
}

/// Who asked for an equation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    /// Both ends of an arc are equally far from its centre.
    Arc(u32),
    /// The axes of an ellipse stand square to each other, and the ends of a part of it lie on it.
    Own,
    /// A constraint, by its place in the list.
    Con(u32),
    /// A limit that a drag leans on.
    Stop,
}

#[derive(Clone, Copy, Debug)]
pub struct Equation {
    pub form: Form,
    /// The unknowns it speaks about: two for each point, then radii. [`NONE`] for an empty slot.
    pub of: [u32; 8],
    pub k: [f64; 5],
    pub owner: Owner,
    /// It may repeat others without anyone hearing of it.
    pub quiet: bool,
}

impl Equation {
    /// How far it is off at `x`, in mm. With `SLOPES` also how fast that changes with each of its unknowns.
    #[inline(always)]
    fn look<const SLOPES: bool>(&self, x: &[f64], g: &mut [f64; 8]) -> f64 {
        let (of, k) = (&self.of, &self.k);
        let at = |i: usize| x[of[i] as usize];
        let (way, radius) = (|i: usize, j: usize| (at(j) - at(i), at(j + 1) - at(i + 1)), |i: usize, f: f64| if of[i] == NONE { 0.0 } else { f * at(i) });
        match self.form {
            Form::Linear => {
                let mut s = -k[4];
                for j in 0..3 {
                    if of[j] != NONE { s += k[j] * at(j); if SLOPES { g[j] = k[j]; } }
                }
                s
            }
            Form::Length => {
                let (mut dx, mut dy) = way(0, 2);
                let l = (dx * dx + dy * dy).sqrt();
                if SLOPES {
                    if l > 1e-12 { dx /= l; dy /= l; } else { (dx, dy) = (1.0, 0.0); }
                    *g = [-dx, -dy, dx, dy, k[0], k[1], 0.0, 0.0];
                }
                l + radius(4, k[0]) + radius(5, k[1]) - k[2]
            }
            Form::Left | Form::MidLeft => {
                let mid = self.form == Form::MidLeft;
                let o = if mid { 4 } else { 2 };
                let (mut ux, mut uy) = way(o, o + 2);
                let l = (ux * ux + uy * uy).sqrt();
                // a line without a direction says nothing yet
                if l < k[3] { if SLOPES { *g = [0.0; 8]; } return 0.0; }
                ux /= l;
                uy /= l;
                let (px, py) = if mid { ((at(0) + at(2)) / 2.0, (at(1) + at(3)) / 2.0) } else { (at(0), at(1)) };
                let (wx, wy, s) = (px - at(o), py - at(o + 1), k[0]);
                if SLOPES {
                    let (nx, ny, t) = (-uy * s, ux * s, (ux * wx + uy * wy) / l);
                    let ab = [(t - 1.0) * nx, (t - 1.0) * ny, -t * nx, -t * ny];
                    *g = if mid { [nx / 2.0, ny / 2.0, nx / 2.0, ny / 2.0, ab[0], ab[1], ab[2], ab[3]] } else { [nx, ny, ab[0], ab[1], ab[2], ab[3], k[1], 0.0] };
                }
                s * (ux * wy - uy * wx) + if mid { 0.0 } else { radius(6, k[1]) } - k[2]
            }
            Form::Across => {
                let ((wx, wy), (mut ux, mut uy)) = (way(0, 2), way(4, 6));
                let l = (ux * ux + uy * uy).sqrt();
                if l < k[3] { if SLOPES { *g = [0.0; 8]; } return 0.0; }
                ux /= l;
                uy /= l;
                if SLOPES {
                    let h = (ux * wy - uy * wx) / l;
                    *g = [-ux, -uy, ux, uy, uy * h, -ux * h, -uy * h, ux * h];
                }
                wx * ux + wy * uy
            }
            Form::Angle => {
                let ((ax, ay), (bx, by), l) = (way(0, 2), way(4, 6), k[1]);
                let (p, q) = (ax * ax + ay * ay, bx * bx + by * by);
                if p < k[3] * k[3] || q < k[3] * k[3] { if SLOPES { *g = [0.0; 8]; } return 0.0; }
                if SLOPES {
                    let (e, f) = (l / p, l / q);
                    *g = [-ay * e, ax * e, ay * e, -ax * e, by * f, -bx * f, -by * f, bx * f];
                }
                l * wrap((ax * by - ay * bx).atan2(ax * bx + ay * by) - k[0])
            }
            Form::Equal => {
                let ((ax, ay), (bx, by)) = (way(0, 2), way(4, 6));
                let (l, h) = ((ax * ax + ay * ay).sqrt(), (bx * bx + by * by).sqrt());
                if SLOPES {
                    let (p, q) = (1.0 / l.max(1e-12), 1.0 / h.max(1e-12));
                    *g = [-ax * p, -ay * p, ax * p, ay * p, bx * q, by * q, -bx * q, -by * q];
                }
                l - h
            }
            Form::Halfway => {
                let (a, b, m, l) = (way(0, 2), way(0, 4), way(0, 6), k[1]);
                let [p, q, r] = [a, b, m].map(|u| u.0 * u.0 + u.1 * u.1);
                if p.min(q).min(r) < k[3] * k[3] { if SLOPES { *g = [0.0; 8]; } return 0.0; }
                if SLOPES {
                    let [a, b, m] = [(a, -0.5 * l / p), (b, -0.5 * l / q), (m, l / r)].map(|(u, f)| (-u.1 * f, u.0 * f));
                    *g = [-a.0 - b.0 - m.0, -a.1 - b.1 - m.1, a.0, a.1, b.0, b.1, m.0, m.1];
                }
                let turn = |u: (f64, f64), v: (f64, f64)| (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1);
                let w = turn(a, b);
                l * wrap(turn(a, m) - if w <= 1e-9 { w + TAU } else { w } / 2.0)
            }
            Form::Curve => 0.0,
        }
    }
}

/// What a drawn thing is to the solver, with the numbers of its points. The axes come after all of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Line { a: u32, b: u32 },
    Circle { c: u32 },
    Arc { c: u32, a: u32, b: u32 },
    Dot { p: u32 },
    /// A free curve, by its place among [`System::bows`]. `a` and `b` are its ends, or [`NONE`].
    Curve { k: u32, a: u32, b: u32 },
}

impl Thing {
    pub fn is_line(self) -> bool { matches!(self, Self::Line { .. }) }
    /// The points of anything but a free curve: see [`System::points_of`].
    fn points(self) -> impl Iterator<Item = u32> {
        let l = match self { Self::Line { a, b } => [Some(a), Some(b), None], Self::Circle { c: p } | Self::Dot { p } => [Some(p), None, None], Self::Arc { c, a, b } => [Some(a), Some(b), Some(c)], Self::Curve { .. } => [None; 3] };
        l.into_iter().flatten()
    }
    /// The centre of a circle or an arc.
    pub fn round(self) -> Option<u32> { match self { Self::Circle { c } | Self::Arc { c, .. } => Some(c), _ => None } }
    fn curve(self) -> Option<u32> { match self { Self::Curve { k, .. } => Some(k), _ => None } }
    /// Both ends, if it has some.
    fn ends(self) -> Option<[u32; 2]> { match self { Self::Line { a, b } | Self::Arc { a, b, .. } | Self::Curve { a, b, .. } if a != NONE => Some([a, b]), _ => None } }
}

/// What a drag must not run through, or a shape would turn inside out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// A line that gives a direction shrinks to nothing.
    Line,
    /// A radius vanishes.
    Round,
    /// An arc closes.
    Thin,
    /// An arc becomes a full circle.
    Full,
}

/// A limit that a drag ran into and leans on: thing number `i` stays at `lim`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stop {
    pub what: Limit,
    pub i: u32,
    pub lim: f64,
}

/// What to make equations of.
#[derive(Clone, Copy, Default)]
pub struct Job<'a> {
    /// Only these constraints, by their place in the list. Without it all of them.
    pub only: Option<&'a [bool]>,
    /// The numbers to begin from, instead of those in the sketch.
    pub now: Option<&'a [f64]>,
    pub stops: &'a [Stop],
    /// How heavy every unknown is. Without it a point counts 1 and a radius [`RADIUS`](crate::reduce::RADIUS).
    pub heavy: Option<&'a [f64]>,
    /// Never start from a shaken shape when the careful way fails: in a drag that would throw things about.
    pub calm: bool,
}

/// A sketch as equations, and everything needed to solve them. All its lists are kept and filled again, so that a drag
/// does not ask for memory in every frame.
#[derive(Clone, Default)]
pub struct System {
    // ---- the unknowns: two for each point, two for each of three given points, one radius for each thing ----
    pub x: Vec<f64>,
    pub given: Vec<bool>,
    pub np: usize,
    pub ne: usize,
    /// The unknown that is the radius of thing 0.
    pub r0: usize,
    /// How big the whole sketch is, at least 1. What counts as near is always a fraction of it.
    pub size: f64,
    /// All things, then the two axes.
    pub things: Vec<Thing>,
    pub arcs: Vec<u32>,
    /// The free curves.
    pub bows: Vec<Bow>,
    /// Lines whose direction some equation needs.
    pub aims: Vec<bool>,

    // ---- the equations ----
    pub eqs: Vec<Equation>,
    /// What those about free curves say.
    pub wide: Vec<Wide>,
    /// How far each one is off, and its slopes.
    pub c: Vec<f64>,
    pub g: Vec<[f64; 8]>,
    /// The first equation of each constraint, and one past the last.
    pub first: Vec<u32>,
    /// Which of two answers each constraint means.
    pub side: Vec<Option<i8>>,
    /// Equations from here on are limits of a drag.
    pub n0: usize,
    joins: Joins,

    pub red: crate::reduce::Reduced,
    /// Whether everything holds, and how far the worst equation is off.
    pub fit: bool,
    /// All equations hold, whatever may have become of a radius.
    pub held: bool,
    pub off: f64,
    pub limits: crate::drag::Limits,
}

/// Which points are one, and which are known to lie on a line or a circle.
#[derive(Clone, Default)]
struct Joins {
    one: Vec<u32>,
    /// The points on each thing, one after the other: those of thing `i` are `on[start[i]..start[i + 1]]`.
    on: Vec<u32>,
    start: Vec<u32>,
    known: bool,
}

impl Joins {
    fn root(&self, mut p: u32) -> u32 {
        while self.one[p as usize] != NONE { p = self.one[p as usize]; }
        p
    }
    fn join(&mut self, p: u32, q: u32) {
        let (p, q) = (self.root(p), self.root(q));
        if p != q { self.one[p.max(q) as usize] = p.min(q); }
    }
}

/// Clears a list and gives it `n` equal values again.
pub fn fill<T: Clone>(list: &mut Vec<T>, n: usize, value: T) {
    list.clear();
    list.resize(n, value);
}

impl System {
    pub fn compile(&mut self, sk: &Sketch, job: &Job) {
        let (np, ne) = (sk.pts.len(), sk.ents.len());
        let r0 = 2 * np + 6;
        (self.np, self.ne, self.r0) = (np, ne, r0);
        fill(&mut self.x, r0 + ne, 0.0);
        fill(&mut self.given, r0 + ne, false);
        let (mut lo, mut hi) = (Point2::ZERO, Point2::ZERO);
        for (i, &p) in sk.pts.iter().enumerate() {
            let p = job.now.filter(|_| !sk.is_fixed(PointId(i as u32))).map_or(p, |x| Point2::new(x[2 * i], x[2 * i + 1]));
            (self.x[2 * i], self.x[2 * i + 1]) = (p.x, p.y);
            (lo, hi) = (lo.min(p), hi.max(p));
        }
        for p in &sk.fixed { self.given[2 * p.0 as usize..][..2].fill(true); }
        // the origin once more, and a step along each axis from it: the axes are lines through these
        self.given[2 * np..r0].fill(true);
        (self.x[2 * np + 2], self.x[2 * np + 5]) = (AXIS, AXIS);
        self.things.clear();
        self.arcs.clear();
        self.bows.clear();
        for (i, e) in sk.ents.iter().enumerate() {
            self.things.push(match e.what {
                Entity::Ellipse { c, a, b, ends } => {
                    let ends = ends.map(|l| l.map(|p| p.0));
                    self.bows.push(Bow { recipe: Recipe::Ellipse, pts: [c.0, a.0, b.0].into_iter().chain(ends.into_iter().flatten()).collect(), own: 3, ends, r: NONE });
                    self.bow()
                }
                Entity::Spline(ref s) => {
                    self.bows.push(Bow { recipe: s.recipe.clone(), pts: s.pts.iter().map(|p| p.0).collect(), own: s.pts.len(), ends: e.what.ends().map(|l| l.map(|p| p.0)), r: NONE });
                    self.bow()
                }
                Entity::Beside(ref b) => {
                    self.bows.push(Bow { recipe: b.base.recipe.clone(), pts: b.points().iter().map(|p| p.0).collect(), own: b.base.pts.len(), ends: b.ends.map(|l| l.map(|p| p.0)), r: (r0 + i) as u32 });
                    self.bow()
                }
                Entity::Line { a, b } => Thing::Line { a: a.0, b: b.0 },
                Entity::Circle { c, .. } => Thing::Circle { c: c.0 },
                Entity::Arc { c, a, b } => { self.arcs.push(i as u32); Thing::Arc { c: c.0, a: a.0, b: b.0 } }
                Entity::Dot { p } => Thing::Dot { p: p.0 },
                Entity::Axis(_) => Thing::Dot { p: 0 },
            });
            self.x[r0 + i] = job.now.map_or_else(|| sk.radius_of(&e.what), |x| x[r0 + i]);
            self.given[r0 + i] = !e.what.is_round() && e.what.beside().is_none();
        }
        let o = np as u32;
        self.things.extend([Thing::Line { a: o, b: o + 1 }, Thing::Line { a: o, b: o + 2 }]);
        self.size = (hi - lo).norm().max(1.0);
        fill(&mut self.aims, ne + 2, false);

        self.eqs.clear();
        self.wide.clear();
        for k in 0..self.bows.len() {
            if self.bows[k].recipe != Recipe::Ellipse { continue; }
            let (l, ends) = (self.bows[k].pts.clone(), self.bows[k].ends);
            let w = self.turn([l[0], l[1]], [l[0], l[2]]);
            self.angle(Owner::Own, [l[0], l[1]], [l[0], l[2]], if w < 0.0 { -FRAC_PI_2 } else { FRAC_PI_2 });
            // the original of a copy says so as well
            if self.bows[k].r != NONE { if let Some(e) = self.eqs.last_mut() { e.quiet = true; } continue; }
            let Some([p, q]) = ends else { continue };
            for p in [Some(p), Some(q).filter(|&q| q != p)].into_iter().flatten() { self.wish(Owner::Own, Wish::Gap { curve: k as u32, p, side: 1.0, v: 0.0 }); }
        }
        for (i, e) in sk.ents.iter().enumerate() {
            let (Some(b), Thing::Curve { k: curve, .. }) = (e.what.beside(), self.things[i]) else { continue };
            for (p, level) in b.ends.into_iter().flatten().zip(b.level) {
                match level {
                    Some(e) => { let tip = tip(&b.base.recipe, &b.base.pts, &e); for y in [false, true] { self.wish(Owner::Own, Wish::Level { curve, e: e.0, p: p.0, y, tip }); } }
                    None => self.wish(Owner::Own, Wish::Gap { curve, p: p.0, side: 1.0, v: 0.0 }),
                }
            }
        }
        for i in 0..self.arcs.len() {
            let e = self.arcs[i];
            let Thing::Arc { c, a, b } = self.things[e as usize] else { continue };
            self.row(Form::Length, Owner::Arc(e), [a, c, NONE, NONE], [-1.0, 0.0, 0.0], [r0 as u32 + e, NONE]);
            if b != a { self.row(Form::Length, Owner::Arc(e), [b, c, NONE, NONE], [-1.0, 0.0, 0.0], [r0 as u32 + e, NONE]); }
        }
        self.joins(sk, job.only);
        fill(&mut self.side, sk.cons.len(), None);
        self.first.clear();
        for i in 0..sk.cons.len() {
            self.first.push(self.eqs.len() as u32);
            if self.live(sk, job.only, i) { self.constraint(sk, job.only, i); }
        }
        self.first.push(self.eqs.len() as u32);
        self.n0 = self.eqs.len();
        for &Stop { what, i, lim } in job.stops {
            let (t, none) = (self.things[i as usize], [NONE; 2]);
            match (what, t) {
                (Limit::Line, Thing::Line { a, b }) => self.row(Form::Length, Owner::Stop, [a, b, NONE, NONE], [0.0, 0.0, lim], none),
                (Limit::Thin | Limit::Full, Thing::Arc { c, a, b }) => {
                    let reach = self.span(c, a).max(1e-3);
                    self.row(Form::Angle, Owner::Stop, [c, a, c, b], [if what == Limit::Thin { lim } else { TAU - lim }, reach, 0.0], none);
                }
                _ => self.linear(Owner::Stop, [(r0 as u32 + i, 1.0)], lim),
            }
        }
        fill(&mut self.c, self.eqs.len(), 0.0);
        fill(&mut self.g, self.eqs.len(), [0.0; 8]);
    }

    /// The free curve that came last, as a thing.
    fn bow(&self) -> Thing { let k = self.bows.len() - 1; let [a, b] = self.bows[k].ends.unwrap_or([NONE; 2]); Thing::Curve { k: k as u32, a, b } }
    /// All points of a thing, those of a free curve too.
    pub fn points_of(&self, i: usize) -> impl Iterator<Item = u32> + '_ {
        let t = self.things[i];
        t.points().chain(t.curve().into_iter().flat_map(|k| self.bows[k as usize].pts.iter().copied()))
    }
    /// The centre of a round thing or an ellipse, for a dot the dot itself, for a line its beginning.
    fn centre(&self, t: Thing) -> u32 { match t { Thing::Circle { c } | Thing::Arc { c, .. } => c, Thing::Dot { p } => p, Thing::Line { a, .. } => a, Thing::Curve { k, .. } => self.bows[k as usize].pts[0] } }

    /// The unknowns of an equation, with [`NONE`] in empty slots, and its slopes.
    #[inline]
    pub fn of(&self, i: usize) -> &[u32] { let e = &self.eqs[i]; if e.form == Form::Curve { &self.wide[e.of[0] as usize].of } else { &e.of } }
    #[inline]
    pub fn slopes(&self, i: usize) -> &[f64] { let e = &self.eqs[i]; if e.form == Form::Curve { &self.wide[e.of[0] as usize].g } else { &self.g[i] } }
    /// Adds an equation about free curves.
    fn wish(&mut self, owner: Owner, wish: Wish) {
        let at = self.wide.len() as u32;
        self.wide.push(Wide::new(wish, &self.bows));
        self.eqs.push(Equation { form: Form::Curve, of: [at, NONE, NONE, NONE, NONE, NONE, NONE, NONE], k: [0.0; 5], owner, quiet: false });
    }

    fn live(&self, sk: &Sketch, only: Option<&[bool]>, i: usize) -> bool { !sk.cons[i].driven && only.is_none_or(|o| o[i]) }

    /// The number of a thing or an axis.
    fn thing(&self, sk: &Sketch, id: EntityId) -> Option<u32> {
        match id.axis() { Some(Axis::X) => Some(self.ne as u32), Some(Axis::Y) => Some(self.ne as u32 + 1), None => sk.index(id).map(|i| i as u32) }
    }

    fn joins(&mut self, sk: &Sketch, only: Option<&[bool]>) {
        fill(&mut self.joins.one, self.np + 3, NONE);
        self.joins.known = false;
        for i in 0..sk.cons.len() {
            if !self.live(sk, only, i) { continue; }
            match sk.cons[i].kind {
                K::Together(p, q) => self.joins.join(p.0, q.0),
                K::Concentric(a, b) => if let (Some(a), Some(b)) = (self.thing(sk, a), self.thing(sk, b)) {
                    let (a, b) = (self.centre(self.things[a as usize]), self.centre(self.things[b as usize]));
                    self.joins.join(a, b);
                },
                _ => {}
            }
        }
    }

    /// A point that is on both things, as far as constraints say so.
    fn shared(&mut self, sk: &Sketch, only: Option<&[bool]>, e: u32, f: u32) -> Option<u32> {
        if !self.joins.known {
            // the ends of each thing first, then the points held on it, in the order they came
            let n = self.things.len();
            let on = |s: &Self, i: usize| match sk.cons[i].kind {
                K::On(p, e) => s.thing(sk, e).map(|e| (e, p.0)),
                K::Middle(p, e) => s.thing(sk, e).filter(|&e| !matches!(s.things[e as usize], Thing::Circle { .. })).map(|e| (e, p.0)),
                _ => None,
            }.filter(|_| s.live(sk, only, i));
            let mut j = std::mem::take(&mut self.joins);
            fill(&mut j.start, n + 2, 0);
            for (i, t) in self.things.iter().enumerate() { j.start[i + 2] = match t.curve() { Some(k) => self.bows[k as usize].pts.len() as u32, None if t.ends().is_some() => 2, None => 0 }; }
            for (e, _) in (0..sk.cons.len()).filter_map(|i| on(self, i)) { j.start[e as usize + 2] += 1; }
            for i in 2..n + 2 { j.start[i] += j.start[i - 1]; }
            fill(&mut j.on, j.start[n + 1] as usize, NONE);
            let mut put = |e: usize, p: u32| { j.on[j.start[e + 1] as usize] = p; j.start[e + 1] += 1; };
            for (i, t) in self.things.iter().enumerate() {
                // of a free curve all its points, first the ends: those it does not run through are sorted out later
                if let Some(k) = t.curve() { for &p in &self.bows[k as usize].pts { put(i, p); } } else if let Some([a, b]) = t.ends() { put(i, a); put(i, b); }
            }
            for (e, p) in (0..sk.cons.len()).filter_map(|i| on(self, i)) { put(e as usize, p); }
            j.known = true;
            self.joins = j;
        }
        self.meet(e, f)
    }
    /// The same, once [`Self::shared`] was asked for anything.
    pub(crate) fn meet(&self, e: u32, f: u32) -> Option<u32> {
        let j = &self.joins;
        if !j.known { return None; }
        let of = |e: u32| &j.on[j.start[e as usize] as usize..j.start[e as usize + 1] as usize];
        // a point that only pulls a curve is not on it
        let on = |e: u32, p: u32| self.things[e as usize].curve().is_none_or(|k| { let b = &self.bows[k as usize]; b.pts.iter().position(|&q| q == p).is_none_or(|i| b.through(i)) });
        of(e).iter().copied().find(|&p| on(e, p) && of(f).iter().any(|&q| j.root(p) == j.root(q) && on(f, q)))
    }

    #[inline]
    pub fn at(&self, p: u32) -> Point2 { Point2::new(self.x[2 * p as usize], self.x[2 * p as usize + 1]) }
    fn span(&self, a: u32, b: u32) -> f64 { (self.at(b) - self.at(a)).norm() }
    /// How far `p` is to the left of the line from `a` to `b`.
    fn left(&self, p: u32, [a, b]: [u32; 2]) -> f64 {
        let (u, l) = (self.at(b) - self.at(a), self.span(a, b));
        u.cross(self.at(p) - self.at(a)) / if l == 0.0 { 1.0 } else { l }
    }
    /// The angle from the direction of one line to that of another.
    fn turn(&self, [a, b]: [u32; 2], [c, d]: [u32; 2]) -> f64 {
        let (u, v) = (self.at(b) - self.at(a), self.at(d) - self.at(c));
        u.cross(v).atan2(u.dot(v))
    }

    /// Adds an equation about up to three unknowns with their factors.
    fn linear<const N: usize>(&mut self, owner: Owner, terms: [(u32, f64); N], sum: f64) {
        let mut e = Equation { form: Form::Linear, of: [NONE; 8], k: [0.0; 5], owner, quiet: false };
        for (j, (v, k)) in terms.into_iter().enumerate() { (e.of[j], e.k[j]) = (v, k); }
        e.k[4] = sum;
        self.eqs.push(e);
    }
    /// Adds an equation about up to four points and two radii.
    fn row(&mut self, form: Form, owner: Owner, points: [u32; 4], k: [f64; 3], [r, s]: [u32; 2]) {
        let mut of = [NONE; 8];
        for (j, p) in points.into_iter().enumerate() { if p != NONE { (of[2 * j], of[2 * j + 1]) = (2 * p, 2 * p + 1); } }
        if r != NONE { of[if form == Form::Length { 4 } else { 6 }] = r; }
        if s != NONE { of[5] = s; }
        // Below this length it is chance where a line points, as places are that exact at best. A drag that makes a line vanish stops
        // right there, so the length must not change a little with the size of the sketch: it is the same for all up to a metre.
        let blind = 1e-10 * 10f64.powi((self.size / 1000.0).log10().ceil().max(0.0) as i32);
        self.eqs.push(Equation { form, of, k: [k[0], k[1], k[2], blind, 0.0], owner, quiet: false });
    }
    /// How long the shorter of two lines is. That turns the angle between them into mm.
    fn reach(&self, [a, b, c, d]: [u32; 4]) -> f64 { self.span(a, b).min(self.span(c, d)).max(1e-3) }
    /// Measures the lines again for their angles. `true` if some have become much longer: then what was next to nothing before may be
    /// off by more than it seemed.
    pub fn regrow(&mut self) -> bool {
        let mut grown = false;
        for i in 0..self.eqs.len() {
            let Equation { form, of, .. } = self.eqs[i];
            let now = match form {
                Form::Angle => self.reach([of[0] / 2, of[2] / 2, of[4] / 2, of[6] / 2]),
                Form::Halfway => self.reach([of[0] / 2, of[2] / 2, of[0] / 2, of[6] / 2]),
                _ => continue,
            };
            if now > 2.0 * self.eqs[i].k[1] { self.eqs[i].k[1] = now; grown = true; }
        }
        grown
    }
    /// The angle from `ab` to `cd` is `w`.
    fn angle(&mut self, owner: Owner, l: [u32; 2], m: [u32; 2], w: f64) {
        let reach = self.reach([l[0], l[1], m[0], m[1]]);
        self.row(Form::Angle, owner, [l[0], l[1], m[0], m[1]], [w, reach, 0.0], [NONE; 2]);
    }

    /// The direction of a thing at a point that lies on it: along what, how much that is turned, and whether the thing begins (1) or ends (-1) there.
    fn heading(&self, t: Thing, h: u32) -> (Dir, f64, i32) {
        let same = |p: u32| self.joins.root(p) == self.joins.root(h);
        let end = t.ends().map_or(0, |[a, b]| if same(a) { 1 } else if same(b) { -1 } else { 0 });
        match t {
            Thing::Line { a, b } => (Dir::Line([a, b]), 0.0, end),
            Thing::Circle { .. } | Thing::Arc { .. } | Thing::Dot { .. } => (Dir::Line([self.centre(t), h]), FRAC_PI_2, end),
            Thing::Curve { k, .. } => {
                let b = &self.bows[k as usize];
                let Some(i) = b.pts[..b.own].iter().position(|&p| same(p)).filter(|&i| b.r == NONE && b.recipe.runs_through(i, b.own)) else { return (Dir::Curve(k, Spot::At(h)), 0.0, if self.left_round(b) { -end } else { end }) };
                match b.recipe.stem(i, b.own) { Some([p, q]) => (Dir::Line([b.pts[p], b.pts[q]]), 0.0, end), None => (Dir::Curve(k, Spot::Own(i)), 0.0, end) }
            }
        }
    }
    /// Whether an ellipse runs clockwise by itself. A part of it still goes the other way.
    fn left_round(&self, b: &Bow) -> bool { b.r == NONE && b.recipe == Recipe::Ellipse && self.turn([b.pts[0], b.pts[1]], [b.pts[0], b.pts[2]]) < 0.0 }
    /// A free curve as it lies now, where a spot is on it, and how far to its left the real one runs.
    fn place(&self, k: u32, spot: Spot) -> (Curve, f64, f64) {
        let b = &self.bows[k as usize];
        let p: Vec<Point2> = b.pts[..b.own].iter().map(|&p| self.at(p)).collect();
        let c = b.recipe.curve(&p);
        let [lo, hi] = c.domain();
        let t = match spot { Spot::Own(i) => b.recipe.knot(&p, i).unwrap_or(lo), Spot::At(p) => c.nearest(self.at(p), lo, hi) };
        (c, t, if b.r == NONE { 0.0 } else { self.x[b.r as usize] })
    }
    /// Which way a direction points now.
    fn points_to(&self, d: Dir) -> f64 {
        let v = match d {
            Dir::Line([a, b]) => self.at(b) - self.at(a),
            Dir::Curve(k, spot) => { let (c, t, _) = self.place(k, spot); c.way(t) }
        };
        v.y.atan2(v.x)
    }
    /// How much a thing bends at a point that lies on it, seen along its [`Self::heading`].
    fn arch(&self, t: Thing, i: u32, h: u32) -> Arch {
        match t {
            Thing::Line { .. } => Arch::Flat,
            Thing::Curve { k, .. } => {
                let b = &self.bows[k as usize];
                let own = b.pts[..b.own].iter().position(|&p| self.joins.root(p) == self.joins.root(h)).filter(|&i| b.r == NONE && b.recipe.runs_through(i, b.own));
                Arch::Curve(k, own.map_or(Spot::At(h), Spot::Own))
            }
            _ => Arch::Round(self.r0 as u32 + i),
        }
    }
    /// A free curve that ends in the point `h` can have the direction and the bend it needs there by turning its handle and moving the
    /// point after it. Where all points are then; `None` if this one cannot.
    pub(crate) fn bent(&self, i: usize, other: usize, h: u32, side: f64) -> Option<Vec<f64>> {
        let (Thing::Curve { k, .. }, u) = (self.things[i], self.things[other]) else { return None };
        let b = &self.bows[k as usize];
        let ends = (b.r == NONE).then(|| b.recipe.last(b.own)).flatten()?;
        let same = |p: u32| self.joins.root(p) == self.joins.root(h);
        let end = ends.into_iter().find(|e| same(b.pts[e[0]]))?;
        let mut p: Vec<Point2> = b.pts[..b.own].iter().map(|&p| self.at(p)).collect();
        let last = end[0] != 0;
        let (d, v, _) = self.heading(u, h);
        let w = Point2::new((self.points_to(d) + v).cos(), (self.points_to(d) + v).sin()) * side;
        let want = side * match self.arch(u, other as u32, h) { Arch::Flat => 0.0, Arch::Round(r) => 1.0 / self.x[r as usize], Arch::Curve(k, spot) => { let (c, t, r) = self.place(k, spot); let k = c.bend(t); k / (1.0 - r * k) } };
        let l = p[end[1]].dist(p[end[0]]);
        // a handle always points on along the curve, the points that pull one lie inside of it
        p[end[1]] = p[end[0]] + w * if last && matches!(b.recipe, Recipe::Pulled { .. }) { -l } else { l };
        let bend = |p: &[Point2]| { let c = b.recipe.curve(p); c.bend(c.domain()[usize::from(last)]) };
        // the bend goes with how far that point is to the side
        let k = bend(&p);
        let was = p[end[2]];
        p[end[2]] = was + w.perp() * l;
        let more = bend(&p) - k;
        let far = l * (want - k) / more;
        if !far.is_finite() { return None; }
        p[end[2]] = was + w.perp() * far;
        let mut x = self.x.clone();
        for j in [end[1], end[2]] { let q = 2 * b.pts[j] as usize; (x[q], x[q + 1]) = (p[j].x, p[j].y); }
        Some(x)
    }

    /// A tangent with a free curve in it.
    fn graze(&mut self, owner: Owner, (e, te): (u32, Thing), (f, tf): (u32, Thing), shared: Option<u32>, side: Option<i8>) -> Option<i8> {
        let r0 = self.r0 as u32;
        if let Some(h) = shared {
            let ((d, u, a), (g, v, b)) = (self.heading(te, h), self.heading(tf, h));
            // where one ends and the other begins they run on smoothly; else the nearer way
            let w = wrap(self.points_to(g) + v - self.points_to(d) - u);
            let s = side.filter(|&s| s != 0).unwrap_or(if a * b != 0 { if a == b { -1 } else { 1 } } else if w.abs() > FRAC_PI_2 { -1 } else { 1 });
            let w = wrap(if s < 0 { PI } else { 0.0 } + u - v);
            if let (Dir::Line(l), Dir::Line(m)) = (d, g) { self.angle(owner, l, m, w); } else {
                let long = |s: &Self, d: Dir| match d { Dir::Line([a, b]) => s.span(a, b), Dir::Curve(k, _) => { let b = &s.bows[k as usize]; b.pts[..b.own].windows(2).map(|p| s.span(p[0], p[1])).sum() } };
                let reach = long(self, d).min(long(self, g)).max(1e-3);
                self.wish(owner, Wish::Aim { a: d, b: g, w, reach });
            }
            return Some(s);
        }
        let wish = match (te.curve(), tf.curve()) {
            (Some(a), Some(b)) => Wish::Both { a, b },
            (Some(curve), None) | (None, Some(curve)) => {
                let (i, t) = if te.curve().is_some() { (f, tf) } else { (e, te) };
                match t { Thing::Line { a, b } => Wish::Line { curve, l: [a, b] }, _ => Wish::Round { curve, c: self.centre(t), r: r0 + i } }
            }
            _ => return None,
        };
        self.wish(owner, wish);
        None
    }

    /// The equations of one constraint.
    fn constraint(&mut self, sk: &Sketch, only: Option<&[bool]>, i: usize) {
        let (c, owner, r0, ne) = (&sk.cons[i], Owner::Con(i as u32), self.r0 as u32, self.ne as u32);
        let v = c.leader.and_then(|l| sk.constraint(l)).unwrap_or(c).value.abs();
        let near = 1e-6 * self.size;
        let mut num = [0; 2];
        for (slot, e) in num.iter_mut().zip(c.kind.entities()) {
            let Some(e) = self.thing(sk, e) else { return };
            *slot = e;
        }
        let [e, f] = num;
        if !matches!(c.kind, K::Level(_) | K::Upright(_) | K::Len(_) | K::Middle(..) | K::Equal(..) | K::Together(..) | K::Fix(_) | K::Dist { .. }) {
            self.aims[e as usize] = true;
            if !matches!(c.kind, K::Apart(..)) && c.kind.entities().count() > 1 { self.aims[f as usize] = true; }
        }
        let (te, tf) = (self.things[e as usize], self.things[f as usize]);
        // both ends of a line
        let line = |t: Thing| match t { Thing::Line { a, b } | Thing::Arc { a, b, .. } => [a, b], Thing::Circle { c } => [c, c], Thing::Dot { p } => [p, p], Thing::Curve { k, .. } => { let p = self.bows[k as usize].pts[0]; [p, p] } };
        let (le, lf) = (line(te), line(tf));
        // the side that was kept; if only the other one holds as things stand, someone turned the line round
        let pick = |d: f64, v: f64| {
            let kept = c.side.filter(|&s| s != 0);
            let s = kept.unwrap_or(if d < 0.0 { -1 } else { 1 });
            let w = f64::from(s);
            if kept.is_some() && !c.flip && (w * d - v).abs() > near && (-w * d - v).abs() < near { -s } else { s }
        };
        let none = [NONE; 2];
        let start = self.eqs.len();
        match c.kind {
            K::Level(s) | K::Upright(s) => {
                let o = u32::from(matches!(c.kind, K::Level(_)));
                let [p, q] = match s { Span::Line(_) => le, Span::Points(p, q) => [p.0, q.0] };
                self.linear(owner, [(2 * p + o, 1.0), (2 * q + o, -1.0)], 0.0);
            }
            K::Together(p, q) => for o in 0..2 { self.linear(owner, [(2 * p.0 + o, 1.0), (2 * q.0 + o, -1.0)], 0.0); },
            K::Fix(p) => { // where it is in the sketch, also when the solver begins somewhere else
                let at = sk.pt(p);
                for (o, v) in [(0, at.x), (1, at.y)] { self.linear(owner, [(2 * p.0 + o, 1.0)], v); }
            }
            K::On(p, _) => match te {
                Thing::Line { .. } if e >= ne => self.linear(owner, [(2 * p.0 + u32::from(e == ne), 1.0)], 0.0),
                Thing::Line { a, b } => self.row(Form::Left, owner, [p.0, a, b, NONE], [1.0, 0.0, 0.0], none),
                Thing::Dot { p: d } => for o in 0..2 { self.linear(owner, [(2 * p.0 + o, 1.0), (2 * d + o, -1.0)], 0.0); },
                Thing::Circle { c } | Thing::Arc { c, .. } => self.row(Form::Length, owner, [p.0, c, NONE, NONE], [-1.0, 0.0, 0.0], [r0 + e, NONE]),
                Thing::Curve { k, .. } => self.wish(owner, Wish::Gap { curve: k, p: p.0, side: 1.0, v: 0.0 }),
            },
            K::Middle(p, _) => match te {
                Thing::Arc { c, a, b } => {
                    self.row(Form::Length, owner, [p.0, c, NONE, NONE], [-1.0, 0.0, 0.0], [r0 + e, NONE]);
                    let reach = self.reach([c, a, c, p.0]);
                    self.row(Form::Halfway, owner, [c, a, b, p.0], [0.0, reach, 0.0], none);
                }
                Thing::Line { a, b } => for o in 0..2 { self.linear(owner, [(2 * p.0 + o, 1.0), (2 * a + o, -0.5), (2 * b + o, -0.5)], 0.0); },
                Thing::Circle { c } | Thing::Dot { p: c } => for o in 0..2 { self.linear(owner, [(2 * p.0 + o, 1.0), (2 * c + o, -1.0)], 0.0); },
                Thing::Curve { .. } => {} // no such thing is let in
            },
            K::Parallel(..) | K::Square(..) | K::Inline(..) => {
                let (square, inline) = (matches!(c.kind, K::Square(..)), matches!(c.kind, K::Inline(..)));
                let (axis, [p, q]) = if e >= ne { (e, lf) } else { (f, le) };
                if axis >= ne {
                    let o = u32::from((axis == ne) != square);
                    self.linear(owner, [(2 * p + o, 1.0), (2 * q + o, -1.0)], 0.0);
                    if inline { self.linear(owner, [(2 * p + o, 1.0)], 0.0); }
                } else {
                    let w = self.turn(le, lf);
                    self.angle(owner, le, lf, if square { if w < 0.0 { -FRAC_PI_2 } else { FRAC_PI_2 } } else if w.abs() > FRAC_PI_2 { PI } else { 0.0 });
                    let j = &self.joins;
                    if inline && !le.iter().any(|&p| lf.iter().any(|&q| j.root(p) == j.root(q))) { self.row(Form::MidLeft, owner, [lf[0], lf[1], le[0], le[1]], [1.0, 0.0, 0.0], none); }
                }
            }
            K::Curvature(..) => {
                // without a common end nothing is known to bend anywhere: no such thing is let in
                if let Some(h) = self.shared(sk, only, e, f) {
                    let s = self.graze(owner, (e, te), (f, tf), Some(h), c.side);
                    self.side[i] = s;
                    let long = |s: &Self, t: Thing| match t {
                        Thing::Line { a, b } => s.span(a, b),
                        Thing::Curve { k, .. } => { let b = &s.bows[k as usize]; b.pts[..b.own].windows(2).map(|p| s.span(p[0], p[1])).sum() }
                        t => t.ends().map_or(f64::INFINITY, |[a, b]| s.span(a, b)),
                    };
                    let reach = long(self, te).min(long(self, tf)).max(1e-3);
                    self.wish(owner, Wish::Bend { a: self.arch(te, e, h), b: self.arch(tf, f, h), side: f64::from(s.unwrap_or(1)), reach });
                }
            }
            K::Tangent(..) => {
                let shared = self.shared(sk, only, e, f);
                if te.curve().or(tf.curve()).is_some() {
                    self.side[i] = self.graze(owner, (e, te), (f, tf), shared, c.side);
                } else if te.is_line() || tf.is_line() {
                    let (l, o, round) = if te.is_line() { (le, self.centre(tf), f) } else { (lf, self.centre(te), e) };
                    let side = pick(self.left(o, l), self.x[(r0 + round) as usize]);
                    self.side[i] = Some(side);
                    match shared {
                        Some(h) => self.angle(owner, [o, h], l, f64::from(side) * FRAC_PI_2),
                        None => self.row(Form::Left, owner, [o, l[0], l[1], NONE], [f64::from(side), -1.0, 0.0], [r0 + round, NONE]),
                    }
                } else {
                    let (r, s, o, u) = (self.x[(r0 + e) as usize], self.x[(r0 + f) as usize], self.centre(te), self.centre(tf));
                    let side = c.side.unwrap_or_else(|| match shared {
                        Some(h) => if self.turn([o, h], [u, h]).abs() > FRAC_PI_2 { 0 } else if r >= s { 1 } else { -1 },
                        None => {
                            let d = self.span(o, u);
                            let (out, first, second) = ((d - r - s).abs(), (d - r + s).abs(), (d - s + r).abs());
                            if out <= first.min(second) { 0 } else if first <= second { 1 } else { -1 }
                        }
                    });
                    self.side[i] = Some(side);
                    match shared {
                        Some(h) => self.angle(owner, [o, h], [u, h], if side == 0 { PI } else { 0.0 }),
                        None => self.row(Form::Length, owner, [o, u, NONE, NONE], [if side == -1 { 1.0 } else { -1.0 }, if side == 1 { 1.0 } else { -1.0 }, 0.0], [r0 + e, r0 + f]),
                    }
                }
            }
            K::Equal(..) => {
                if te.is_line() { self.row(Form::Equal, owner, [le[0], le[1], lf[0], lf[1]], [0.0; 3], none); } else {
                    // the mirror image of a copy runs on the other side
                    let s = if self.x[(r0 + e) as usize] * self.x[(r0 + f) as usize] < 0.0 { 1.0 } else { -1.0 };
                    self.linear(owner, [(r0 + e, 1.0), (r0 + f, s)], 0.0);
                }
            }
            K::Concentric(..) => for o in 0..2 { self.linear(owner, [(2 * self.centre(te) + o, 1.0), (2 * self.centre(tf) + o, -1.0)], 0.0); },
            K::Alike(p, q, _) => {
                if e >= ne {
                    let o = u32::from(e == ne);
                    self.linear(owner, [(2 * p.0 + o, 1.0), (2 * q.0 + o, 1.0)], 0.0);
                    self.linear(owner, [(2 * p.0 + 1 - o, 1.0), (2 * q.0 + 1 - o, -1.0)], 0.0);
                } else {
                    self.row(Form::MidLeft, owner, [p.0, q.0, le[0], le[1]], [1.0, 0.0, 0.0], none);
                    self.row(Form::Across, owner, [p.0, q.0, le[0], le[1]], [0.0; 3], none);
                }
            }
            K::Len(_) => self.row(Form::Length, owner, [le[0], le[1], NONE, NONE], [0.0, 0.0, v], none),
            K::Dist { p, q, along: None } => self.row(Form::Length, owner, [p.0, q.0, NONE, NONE], [0.0, 0.0, v], none),
            K::Dist { p, q, along: Some(axis) } => {
                let o = u32::from(axis == Axis::Y);
                let side = pick(self.x[(2 * q.0 + o) as usize] - self.x[(2 * p.0 + o) as usize], v);
                self.side[i] = Some(side);
                self.linear(owner, [(2 * q.0 + o, 1.0), (2 * p.0 + o, -1.0)], f64::from(side) * v);
            }
            K::Gap(p, _) if te.curve().is_some() => {
                let mut one = Wide::new(Wish::Gap { curve: te.curve().unwrap_or(0), p: p.0, side: 1.0, v: 0.0 }, &self.bows);
                let side = pick(one.look(&self.bows, &self.x, false), v);
                self.side[i] = Some(side);
                if let Some(curve) = te.curve() { self.wish(owner, Wish::Gap { curve, p: p.0, side: f64::from(side), v }); }
            }
            K::Gap(p, _) => {
                let side = pick(self.left(p.0, le), v);
                self.side[i] = Some(side);
                let s = f64::from(side);
                if e >= ne { self.linear(owner, [(2 * p.0 + u32::from(e == ne), 1.0)], if e == ne { s * v } else { -s * v }); } else { self.row(Form::Left, owner, [p.0, le[0], le[1], NONE], [s, 0.0, v], none); }
            }
            // two round things: the wall between them
            K::Apart(..) if !te.is_line() && !tf.is_line() => {
                let side = pick(self.x[(r0 + f) as usize] - self.x[(r0 + e) as usize], v);
                self.side[i] = Some(side);
                self.linear(owner, [(r0 + f, 1.0), (r0 + e, -1.0)], f64::from(side) * v);
            }
            K::Apart(..) => {
                let (side, w) = (pick((self.left(lf[0], le) + self.left(lf[1], le)) / 2.0, v), self.turn(le, lf));
                self.side[i] = Some(side);
                self.row(Form::MidLeft, owner, [lf[0], lf[1], le[0], le[1]], [f64::from(side), 0.0, v], none);
                self.angle(owner, le, lf, if w.abs() > FRAC_PI_2 { PI } else { 0.0 });
                if let Some(e) = self.eqs.last_mut() { e.quiet = true; }
            }
            K::Dia(_) => self.linear(owner, [(r0 + e, 1.0)], v / 2.0),
            K::Rad(_) => self.linear(owner, [(r0 + e, 1.0)], v),
            K::Angle(..) => {
                let ends = |l: [u32; 2]| [self.at(l[0]), self.at(l[1])];
                let side = c.side.filter(|&s| s != 0).unwrap_or_else(|| corner(ends(le), ends(lf), None, Some(c.value)));
                self.side[i] = Some(side);
                self.angle(owner, le, lf, (if side < 0 { -v } else { v }) / DEG + if side.abs() == 2 { PI } else { 0.0 });
            }
        }
        if c.quiet { for e in &mut self.eqs[start..] { e.quiet = true; } }
    }

    /// Values of all equations, and their slopes as well if asked for.
    pub fn look_all(&mut self, slopes: bool) {
        for i in 0..self.eqs.len() { self.look_one(i, slopes); }
    }
    #[inline]
    pub fn look_one(&mut self, i: usize, slopes: bool) {
        self.c[i] = if self.eqs[i].form == Form::Curve { self.wide[self.eqs[i].of[0] as usize].look(&self.bows, &self.x, slopes) } else if slopes { self.eqs[i].look::<true>(&self.x, &mut self.g[i]) } else { self.eqs[i].look::<false>(&self.x, &mut self.g[i]) };
    }
    /// The same for the equations of one part.
    pub fn look(&mut self, p: crate::reduce::Part, slopes: bool) {
        for i in p.a..p.b { self.look_one(self.red.eq[i] as usize, slopes); }
    }
}

/// Which of the four corners between two lines an angle means: 1, or 2 if one line is read backwards, with a minus when
/// it runs clockwise.
///
/// Rays point away from where the lines meet. A place `at` in the corner decides otherwise, or a value that fits
/// only one of them as things stand.
pub fn corner([a, b]: [Point2; 2], [p, q]: [Point2; 2], at: Option<Point2>, v: Option<f64>) -> i8 {
    let (u, w) = (b - a, q - p);
    let (d, c) = (u.cross(w), u.dot(w));
    let read = |back: bool| if back { (-d).atan2(-c) } else { d.atan2(c) } * DEG;
    let mut back = c < 0.0;
    if d.abs() > 1e-9 * (u.x.abs() + u.y.abs()) * (w.x.abs() + w.y.abs()) {
        // where they cross, measured along each of them
        let (s, t) = ((p - a).cross(w) / d, (p - a).cross(u) / d);
        back = match at {
            Some(at) => { let h = at - a - u * s; ((h.cross(w) < 0.0) != (d < 0.0)) != ((u.cross(h) < 0.0) != (d < 0.0)) }
            None => (s > 0.5) != (t > 0.5),
        };
    }
    if let (None, Some(v)) = (at, v) && (read(back).abs() - v).abs() > 0.01 && (read(!back).abs() - v).abs() < 0.01 { back = !back; }
    (if read(back) < 0.0 { -1 } else { 1 }) * if back { 2 } else { 1 }
}

impl Sketch {
    /// The corner an angle would mean, `None` for everything else.
    pub(crate) fn corner_of(&self, kind: &K, at: Option<Point2>, v: Option<f64>) -> Option<i8> {
        let K::Angle(a, b) = *kind else { return None };
        // an axis is as long as it is to the solver, or the two would mean different corners
        let line = |e| self.entity(e).and_then(|e| self.line_of(&e).map(|[a, b]| if let Entity::Axis(_) = e { [a, b * AXIS] } else { [a, b] }));
        Some(corner(line(a)?, line(b)?, at, v))
    }

    /// What a size would read as things stand. `None` for a rule, or when something it names is not there.
    pub fn measure(&self, kind: &K) -> Option<f64> { self.measure_with(kind, None) }

    pub(crate) fn measure_with(&self, kind: &K, side: Option<i8>) -> Option<f64> {
        let (point, thing) = (|p: PointId| self.point(p), |e: EntityId| self.entity(e));
        let line = |e: EntityId| thing(e).and_then(|e| self.line_of(&e));
        let left = |p: Point2, [a, b]: [Point2; 2]| { let l = a.dist(b); (b - a).cross(p - a) / if l == 0.0 { 1.0 } else { l } };
        Some(match *kind {
            K::Len(e) => { let Entity::Line { a, b } = thing(e)? else { return None }; self.pt(a).dist(self.pt(b)) }
            K::Dist { p, q, along } => { let d = point(p)? - point(q)?; match along { None => d.norm(), Some(Axis::X) => d.x.abs(), Some(Axis::Y) => d.y.abs() } }
            K::Gap(p, e) => match line(e) { Some(l) => left(point(p)?, l).abs(), None => self.piece(e).filter(|g| g.is_free())?.left_of(point(p)?).abs() },
            K::Apart(e, f) if thing(e)?.is_curve() || thing(f)?.is_curve() => self.beside_each_other(e, f)?.abs(),
            K::Apart(e, f) => match (self.radius(e), self.radius(f)) {
                (Some(r), Some(s)) => (s - r).abs(),
                _ => { let (l, [u, v]) = (line(e)?, line(f)?); (left(u, l) + left(v, l)).abs() / 2.0 }
            },
            K::Dia(e) => 2.0 * self.radius(e)?,
            K::Rad(e) => self.radius(e)?,
            K::Angle(a, b) => {
                let side = side.filter(|&s| s != 0).or_else(|| self.corner_of(kind, None, None))?;
                let way = |[a, b]: [Point2; 2]| (b.y - a.y).atan2(b.x - a.x);
                wrap(way(line(b)?) - way(line(a)?) - if side.abs() == 2 { PI } else { 0.0 }).abs() * DEG
            }
            _ => return None,
        })
    }
}
