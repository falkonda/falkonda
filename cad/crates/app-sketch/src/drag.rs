//! Following the pointer: a drag is a strong but soft pull along whatever the constraints leave free.

use crate::curve::Recipe;
use crate::equations::{Form, Job, Limit, NONE, Stop, System, Thing, fill};
use crate::geom::{left_of, through};
use crate::model::{ConKind, Entity, EntityId, FAR, PointId, Sketch};
use crate::reduce::{Part, RADIUS};
use crate::solve::{Solved, closed, copy};
use kern_math::{Point2, Vec2};
use std::f64::consts::TAU;

/// How soft the rows of a pull are. The hard ones bring the held spot to the pointer. The mild ones make things travel whole:
/// a line keeps its direction and an arc its shape, as long as nothing speaks against it.
const HARD: f64 = 1e-7;
const MILD: f64 = 1e-3;
/// A step is the last one if it wins less than this part of what the shape costs already. With more, a width that hardly costs anything
/// ends up somewhere else in each frame, and the shape trembles under the hand.
const NEAR: f64 = 1e-9;

/// One drag, from pressing the button to letting go. Make one for each drag and call [`Drag::step`] whenever the pointer moved.
///
/// It remembers where the drag began, so dragging there and back changes nothing. The first frame makes room for all that can come,
/// so no later one asks for memory.
#[derive(Clone)]
pub struct Drag {
    grip: Grip,
    /// All unknowns as they were when the drag began, and how big the sketch was.
    base: Vec<f64>,
    size: f64,
    stops: Vec<Stop>,
    /// Which spot of a line or a rim is held.
    hold: Option<Hold>,
    /// Whether pulling the rim moves the whole thing, because its radius is set. Not known before the first try.
    whole: Option<bool>,
    /// A free arc: it goes through its ends and the pointer.
    free: bool,
    now: System,
    other: System,
    work: Work,
    /// There is room for all that can come.
    roomy: bool,
}

#[derive(Clone, Copy, Debug)]
enum Grip { Point(PointId), Entity { id: EntityId, from: Point2 } }

#[derive(Clone, Copy, Debug)]
enum Hold { Along(f64), Rim(Vec2) }

impl Drag {
    /// Takes hold of a point.
    pub fn point(p: PointId) -> Self { Self::new(Grip::Point(p)) }
    /// Takes hold of a line, a circle, an arc or a free curve at the place `from`.
    ///
    /// A line travels as a whole. A rim changes its radius, or takes the whole thing along if the radius is set. An arc that is
    /// free bends to go through the pointer, and pulled through its own chord it bends the other way: its ends then change places.
    pub fn entity(id: EntityId, from: Point2) -> Self { Self::new(Grip::Entity { id, from }) }

    fn new(grip: Grip) -> Self {
        Self { grip, base: vec![], size: 1.0, stops: vec![], hold: None, whole: None, free: false, now: System::default(), other: System::default(), work: Work::default(), roomy: false }
    }

    /// Makes room for every limit there is, each as an equation: that is the most a frame can have to solve.
    fn make_room(&mut self, sk: &Sketch) {
        self.roomy = true;
        self.now.compile(sk, &Job::default());
        let (s, mut rows, mut all) = (&self.now, vec![], vec![]);
        for (i, t) in s.things[..s.ne].iter().enumerate() {
            let stop = |what| Stop { what, i: i as u32, lim: 1.0 };
            if t.round().is_some() { all.push(stop(Limit::Round)); }
            match t { Thing::Line { .. } if s.aims[i] => rows.push(stop(Limit::Line)), Thing::Arc { .. } => rows.push(stop(Limit::Thin)), _ => {} }
        }
        all.extend_from_slice(&rows);
        // how many rows a pull can have: two for the spot, and two for each point that travels along
        let n = match self.grip {
            Grip::Point(p) => 2 + 4 * sk.point(p).map_or(0, |at| s.arcs.iter().filter(|&&i| s.things[i as usize].round().is_some_and(|c| s.at(c).dist(at) < 1e-6)).count()),
            Grip::Entity { .. } => 8,
        } + 2 * s.bows.iter().map(|b| b.pts.len()).max().unwrap_or(0);
        for s in [&mut self.now, &mut self.other] {
            for stops in [&all, &rows] { // without limits on the radii there are more unknowns
                s.compile(sk, &Job { stops, ..Job::default() });
                s.reduce(None);
            }
            s.red.spare(s.arcs.len());
        }
        let r = &self.now.red;
        self.base.reserve(self.now.x.len());
        self.stops.reserve(all.len());
        self.now.limits.list.reserve(all.len() + rows.len());
        self.work.make_room([self.now.x.len(), r.nc, r.eq.len(), all.len(), sk.cons.len(), n]);
    }

    /// Moves the held spot as near to `to` as the constraints allow, and solves the sketch.
    ///
    /// Constraints that were broken before stay out of it. A place that is no number moves nothing, and what is gone cannot be pulled.
    pub fn step(&mut self, sk: &mut Sketch, to: Point2) -> Solved {
        if !to.is_finite() {
            self.now.compile(sk, &Job::default());
            let off = self.now.leftover();
            return Solved { ok: off <= 1e-7 * self.now.size, off, moved: 0.0 };
        }
        let to = Point2::new(to.x.clamp(-FAR, FAR), to.y.clamp(-FAR, FAR));
        if !self.roomy { self.make_room(sk); }
        let calm = !self.base.is_empty();
        let mut fit = self.now.ready(sk, &Job { stops: &self.stops, calm, ..Job::default() });
        if !fit && !self.stops.is_empty() {
            self.stops.clear();
            fit = self.now.ready(sk, &Job { calm, ..Job::default() });
        }
        let off = self.now.off;
        let mut good = std::mem::take(&mut self.work.good);
        if !fit { self.other.holding(sk, &mut good); }
        let moved = self.go(sk, if fit { None } else { Some(&good) }, to);
        self.work.good = good;
        match moved { Some(moved) => Solved { ok: fit, off: if fit { self.now.off } else { off }, moved }, None => Solved { ok: false, off, moved: 0.0 } }
    }

    /// Moves everything that hangs on the pull and says how far. `None` if nothing can move. With `only`, just these constraints hold.
    fn go(&mut self, sk: &mut Sketch, only: Option<&[bool]>, to: Point2) -> Option<f64> {
        let as_is = Job { only, calm: !self.base.is_empty(), ..Job::default() };
        if only.is_some() && !self.now.ready(sk, &as_is) { return None; }
        let held = if let Grip::Entity { id, .. } = self.grip { sk.index(id) } else { None };
        let was = held.map(|i| sk.ents[i].what.clone());
        self.pull(sk, only, to);
        if !self.now.is_whole(sk) || self.now.pointed(sk) { // no way to go there: stay
            if let (Some(i), Some(was)) = (held, was) { sk.ents[i].what = was; }
            if !self.now.ready(sk, &as_is) { return None; }
        }
        Some(self.now.keep(sk))
    }

    fn pull(&mut self, sk: &mut Sketch, only: Option<&[bool]>, to: Point2) {
        let (thing, from) = match self.grip {
            Grip::Point(p) => if sk.ents.iter().any(|e| e.what.points().any(|q| q == p)) { (Thing::Dot { p: p.number() }, to) } else { return },
            Grip::Entity { id, from } => match sk.index(id) { Some(i) => (self.now.things[i], from), None => return },
        };
        if self.base.len() != self.now.x.len() {
            copy(&mut self.base, &self.now.x);
            self.stops.clear();
            self.size = self.now.size;
        }
        match thing {
            Thing::Dot { p } => {
                let col = &self.now.red.col;
                if col[2 * p as usize] != NONE || col[2 * p as usize + 1] != NONE { self.run(sk, only, to, Goal::Point { p }); }
            }
            Thing::Line { a, b } => {
                let h = match self.hold {
                    Some(Hold::Along(h)) => h,
                    _ => {
                        let u = self.now.at(b) - self.now.at(a);
                        let l = u.norm2();
                        ((from - self.now.at(a)).dot(u) / if l == 0.0 { 1.0 } else { l }).clamp(0.0, 1.0)
                    }
                };
                self.hold = Some(Hold::Along(h));
                self.run(sk, only, to, Goal::Line { a, b, h });
            }
            Thing::Circle { .. } | Thing::Arc { .. } => self.pull_rim(sk, only, to, thing, from),
            // a free curve comes along as it is; its shape is changed at its points
            Thing::Curve { k, .. } => {
                // a copy at a distance changes that if it may
                let r = self.now.bows[k as usize].r;
                if r != NONE && self.now.red.col[r as usize] != NONE && let Some(b) = self.now.free_way(k, to) { self.run(sk, only, to, Goal::Far { k, r, v: b }); return; }
                let p = self.now.bows[k as usize].pts[0];
                let was = Point2::new(self.base[2 * p as usize], self.base[2 * p as usize + 1]);
                self.run(sk, only, was + (to - from), Goal::Body { p, k });
            }
        }
    }

    /// First tries to change the radius: a circle keeps its centre, an arc its ends. If the radius is set, the whole thing comes along.
    fn pull_rim(&mut self, sk: &mut Sketch, only: Option<&[bool]>, to: Point2, thing: Thing, from: Point2) {
        let (Grip::Entity { id, .. }, Thing::Circle { c } | Thing::Arc { c, .. }) = (self.grip, thing) else { return };
        let Some(i) = sk.index(id) else { return };
        let (r, cx) = (self.now.r0 + i, 2 * c as usize);
        let h = match self.hold {
            Some(Hold::Rim(h)) => h,
            _ => { let v = from - self.now.at(c); let l = v.norm(); if l > 1e-9 { v / l } else { Vec2::new(1.0, 0.0) } }
        };
        self.hold = Some(Hold::Rim(h));
        let was = |x: &[f64], p: u32| Point2::new(x[2 * p as usize], x[2 * p as usize + 1]);
        if self.whole != Some(true) {
            if let Thing::Arc { a, b, .. } = thing {
                // the circle through both ends and the pointer: if nothing speaks against it, that is the answer
                let (p, q) = (was(&self.base, a), was(&self.base, b));
                let round = through(p, q, to).filter(|m| m.dist(to) < 8.0 * self.size);
                if self.free && round.is_none() { return; } // in line with its ends the circle would be endless: wait there
                let over = left_of(to, p, q) > 0.0;
                let tied = || sk.cons.iter().any(|k| !k.driven && matches!(k.kind, ConKind::Tangent(e, f) | ConKind::Curvature(e, f) if e == id || f == id));
                if let Some(m) = round && !(over && tied()) {
                    let l = m.dist(to);
                    let its = [2 * a as usize, 2 * a as usize + 1, 2 * b as usize, 2 * b as usize + 1, cx, cx + 1, r];
                    copy(&mut self.work.x0, &self.base);
                    let goal = &mut self.work.x0;
                    (goal[cx], goal[cx + 1], goal[r]) = (m.x, m.y, l);
                    if over { turn_round(sk, i); }
                    let fit = self.other.ready(sk, &Job { only, now: Some(goal), calm: true, ..Job::default() });
                    // measured against the pull, or a tiny first step would always pass
                    let went = its.iter().fold(0.0, |m: f64, &v| m.max((goal[v] - self.base[v]).abs()));
                    let near = (1e-6 * self.size).min(0.01 * went + 1e-11 * self.size);
                    if fit && its.iter().all(|&v| (self.other.x[v] - goal[v]).abs() < near) {
                        // a pull to where it is already fits any arc, and tells nothing about this one
                        if went > 1e-9 * self.size { (self.whole, self.free) = (Some(false), true); }
                        self.stops.clear();
                        self.swap();
                        return;
                    }
                    if over { turn_round(sk, i); }
                }
            }
            let began = std::mem::take(&mut self.work.began);
            let mut began = began;
            copy(&mut began, &self.now.x);
            let need = to.dist(was(&began, c)) - began[r];
            self.run(sk, only, to, Goal::Rim { c, r, ends: if let Thing::Arc { a, b, .. } = thing { Some([a, b]) } else { None } });
            let done = self.whole == Some(false) || need.abs() < 1e-6 * self.now.size;
            if !done {
                self.whole = Some((self.now.x[r] - began[r]).abs() <= 0.3 * need.abs());
                if self.whole == Some(true) {
                    self.stops.clear();
                    self.now.ready(sk, &Job { only, now: Some(&began), ..Job::default() });
                }
            }
            self.work.began = began;
            if done || self.whole == Some(false) { return; }
        }
        self.run(sk, only, to, Goal::Whole { c, r, h, ends: if let Thing::Arc { a, b, .. } = thing { Some([a, b]) } else { None } });
    }

    /// Follows the pull, and takes up or lets go of limits on the way until none changes any more.
    fn run(&mut self, sk: &Sketch, only: Option<&[bool]>, to: Point2, goal: Goal) {
        for k in 0..9 {
            let (s, w) = (&mut self.now, &mut self.work);
            w.pull.set(s, &self.base, to, goal, self.size);
            w.act.clear();
            for &v in w.pull.of.iter().flatten() {
                if v != NONE && let Some(p) = s.red.part_of(v as usize) && !w.act.iter().any(|q| q.a == p.a) { w.act.push(p); }
            }
            s.set_limits(&self.stops, &self.base, self.size);
            copy(&mut w.x0, &s.x);
            copy(&mut w.y0, &s.red.y);
            let hit = follow(s, w);
            let mut fit = true;
            for &p in &w.act { fit &= s.settle(p, true, 80); }
            if !fit || !w.act.iter().all(|&p| s.sweeps_fit(p)) { // it did not come to rest: keep the last good shape
                s.x.copy_from_slice(&w.x0);
                s.red.y.copy_from_slice(&w.y0);
                if hit.is_none() { return; }
            }
            w.next.clear();
            let mut news = false;
            if let Some(hit) = hit {
                w.next.extend_from_slice(&self.stops);
                w.next.push(s.limits.list[hit].stop);
                news = true;
            } else {
                // the limit that is pushed the wrong way hardest is let go
                let mut most = f64::INFINITY;
                for r in 0..s.red.eq.len() {
                    let e = s.red.eq[r] as usize;
                    if e >= s.n0 && w.nu[r] < most.min(-1e-6) {
                        most = w.nu[r];
                        w.next.clear();
                        w.next.extend(self.stops.iter().enumerate().filter(|&(j, _)| j != e - s.n0).map(|(_, &q)| q));
                        news = true;
                    }
                }
            }
            if !news || k == 8 { make_whole(s, w, &self.base); return; }
            if !self.other.ready(sk, &Job { only, now: Some(&s.x), stops: &w.next, calm: true, heavy: None }) { return; }
            std::mem::swap(&mut self.stops, &mut w.next);
            self.swap();
        }
    }

    /// Goes on with the other set of equations. The list of limits comes along: one is enough, and it has its room already.
    fn swap(&mut self) {
        std::mem::swap(&mut self.now, &mut self.other);
        std::mem::swap(&mut self.now.limits.list, &mut self.other.limits.list);
    }
}

/// Lets an arc bend the other way.
fn turn_round(sk: &mut Sketch, i: usize) { if let Entity::Arc { a, b, .. } = &mut sk.ents[i].what { std::mem::swap(a, b); } }

/// What a drag wants.
#[derive(Clone, Copy, Debug)]
enum Goal {
    /// A point at the pointer.
    Point { p: u32 },
    /// All of free curve `k`, by its first point.
    Body { p: u32, k: u32 },
    /// The spot `h` of the way along a line at the pointer.
    Line { a: u32, b: u32, h: f64 },
    /// The rim at the pointer, by its radius.
    Rim { c: u32, r: usize, ends: Option<[u32; 2]> },
    /// A copy of a curve so far from it.
    Far { k: u32, r: u32, v: f64 },
    /// The spot of the rim in direction `h` at the pointer, by moving all of it.
    Whole { c: u32, r: usize, h: Vec2, ends: Option<[u32; 2]> },
}

/// The pull as rows of up to three unknowns with their factors, and a distance still to go for each.
#[derive(Clone, Default)]
struct Pull {
    of: Vec<[u32; 3]>,
    k: Vec<[f64; 3]>,
    /// The factors where the last step began.
    k0: Vec<[f64; 3]>,
    d: Vec<f64>,
    /// How many of the rows are hard. After them come two mild ones for each point that travels along.
    hard: usize,
    along: Vec<u32>,
    /// Where everything wants to rest. It travels along, so nothing holds the drag back.
    rest: Vec<f64>,
    to: Point2,
    goal: Option<Goal>,
}

impl Pull {
    fn soft(&self, row: usize) -> f64 { if row < self.hard { HARD } else { MILD } }

    fn set(&mut self, s: &mut System, base: &[f64], to: Point2, goal: Goal, size: f64) {
        let was = |p: u32| Point2::new(base[2 * p as usize], base[2 * p as usize + 1]);
        copy(&mut self.rest, base);
        self.along.clear();
        self.of.clear();
        self.k.clear();
        (self.to, self.goal) = (to, Some(goal));
        let mut row = |of: [u32; 3], k: [f64; 3]| { self.of.push(of); self.k.push(k); };
        let shift = match goal {
            Goal::Point { p } => {
                let (x, col, q) = (&s.x, &s.red.col, 2 * p as usize);
                // arcs around this point keep their shape
                for &i in &s.arcs {
                    let Thing::Arc { c, a, b } = s.things[i as usize] else { continue };
                    let o = 2 * c as usize;
                    let same = c == p || (col[o] == col[q] && col[o + 1] == col[q + 1] && col[q] != NONE && (x[o] - x[q]).abs() + (x[o + 1] - x[q + 1]).abs() < 1e-9);
                    if same { for e in [a, b] { if !self.along.contains(&e) { self.along.push(e); } } }
                }
                // the handle of a point of a curve, and all of an ellipse about its centre
                for b in &s.bows {
                    if b.recipe == Recipe::Ellipse && b.pts[0] == p { for &e in &b.pts[1..] { if !self.along.contains(&e) { self.along.push(e); } } }
                    if let Recipe::Through { n, handle, bend, .. } = &b.recipe {
                        let own = |i: usize| [(0, 0), (1, *n - 1)].into_iter().filter(move |e| e.1 == i).filter_map(|e| bend[e.0]);
                        for i in 0..*n {
                            // its handle, and with that or with its end what sets the bend
                            let (at, tip) = (b.pts[i] == p, handle[i].is_some_and(|h| b.pts[h] == p));
                            if at || tip { for h in handle[i].filter(|_| at).into_iter().chain(own(i)).map(|h| b.pts[h]) { if !self.along.contains(&h) { self.along.push(h); } } }
                        }
                    }
                }
                for o in 0..2 { row([2 * p + o, NONE, NONE], [1.0, 0.0, 0.0]); }
                to - was(p)
            }
            Goal::Body { p, k } => {
                for &q in &s.bows[k as usize].pts { if q != p && !self.along.contains(&q) { self.along.push(q); } }
                for o in 0..2 { row([2 * p + o, NONE, NONE], [1.0, 0.0, 0.0]); }
                to - was(p)
            }
            Goal::Line { a, b, h } => {
                self.along.extend([a, b]);
                for o in 0..2 { row([2 * a + o, 2 * b + o, NONE], [1.0 - h, h, 0.0]); }
                to - was(a) * (1.0 - h) - was(b) * h
            }
            Goal::Rim { c, r, ends } => {
                row([2 * c, 2 * c + 1, r as u32], [0.0, 0.0, -1.0]);
                let (cx, rest) = (2 * c as usize, &mut self.rest);
                s.red.weigh(r, 1.0 / RADIUS);
                if let Some([a, b]) = ends {
                    if let Some(m) = through(was(a), was(b), to).filter(|m| left_of(to, was(a), was(b)) < 0.0 && m.dist(to) < 8.0 * size) { (rest[cx], rest[cx + 1], rest[r]) = (m.x, m.y, m.dist(to)); }
                    for p in [a, b] { for o in 0..2 { s.red.weigh(2 * p as usize + o, 1e4); } }
                } else {
                    rest[r] = to.dist(was(c));
                    for o in 0..2 { s.red.weigh(cx + o, 1e5); }
                }
                Vec2::ZERO
            }
            Goal::Far { k, r, v } => {
                // what it is a copy of stays if it can
                let b = &s.bows[k as usize];
                for p in b.pts[..b.own].to_vec() { for o in 0..2 { s.red.weigh(2 * p as usize + o, 1e5); } }
                row([r, NONE, NONE], [1.0, 0.0, 0.0]);
                s.red.weigh(r as usize, 1.0 / RADIUS);
                self.rest[r as usize] = v;
                Vec2::ZERO
            }
            Goal::Whole { c, r, h, ends } => {
                self.along.push(c);
                self.along.extend(ends.into_iter().flatten());
                row([2 * c, r as u32, NONE], [1.0, h.x, 0.0]);
                row([2 * c + 1, r as u32, NONE], [1.0, h.y, 0.0]);
                to - was(c) - h * base[r]
            }
        };
        self.hard = self.of.len();
        for &q in &self.along {
            for (o, d) in [shift.x, shift.y].into_iter().enumerate() {
                self.of.push([2 * q + o as u32, NONE, NONE]);
                self.k.push([1.0, 0.0, 0.0]);
                self.rest[2 * q as usize + o] += d;
            }
        }
        if let Goal::Point { p } | Goal::Body { p, .. } = goal { (self.rest[2 * p as usize], self.rest[2 * p as usize + 1]) = (to.x, to.y); }
        fill(&mut self.d, self.of.len(), 0.0);
        self.k0.clone_from(&self.k);
    }

    /// How far there is still to go at `x`.
    fn aim(&mut self, x: &[f64]) {
        let (at, to) = (|p: u32| Point2::new(x[2 * p as usize], x[2 * p as usize + 1]), self.to);
        let d = match self.goal {
            Some(Goal::Point { p } | Goal::Body { p, .. }) => to - at(p),
            Some(Goal::Line { a, b, h }) => to - at(a) * (1.0 - h) - at(b) * h,
            Some(Goal::Whole { c, r, h, .. }) => to - at(c) - h * x[r],
            Some(Goal::Far { r, v, .. }) => { self.d[0] = v - x[r as usize]; return; }
            Some(Goal::Rim { c, r, .. }) => {
                let u = to - at(c);
                let l = u.norm();
                (self.k[0][0], self.k[0][1]) = if l > 1e-9 { (-u.x / l, -u.y / l) } else { (-1.0, 0.0) };
                self.d[0] = x[r] - l;
                return;
            }
            None => return,
        };
        (self.d[0], self.d[1]) = (d.x, d.y);
        for (j, &q) in self.along.iter().enumerate() {
            let (q, r) = (2 * q as usize, self.hard + 2 * j);
            self.d[r] = self.rest[q] - x[q];
            self.d[r + 1] = self.rest[q + 1] - x[q + 1];
        }
    }

    /// Adds `f · (row s)` to a list of columns, each by its weight if `iw` is given.
    #[inline]
    fn terms<'a>(&'a self, k: &'a [[f64; 3]], s: usize, red: &'a crate::reduce::Reduced) -> impl Iterator<Item = (usize, f64)> + 'a {
        self.of[s].iter().zip(&k[s]).filter(|&(&v, _)| v != NONE && red.col[v as usize] != NONE).map(|(&v, k)| (red.col[v as usize] as usize, k * red.cs[v as usize]))
    }
}

/// A limit as it is watched during one step.
#[derive(Clone, Copy, Debug)]
pub struct Bound {
    pub stop: Stop,
    /// Never below this.
    low: f64,
    /// It is an equation already.
    on: bool,
}

#[derive(Clone, Default)]
pub struct Limits {
    pub list: Vec<Bound>,
    /// The one that cut the last step short.
    hit: Option<usize>,
}

impl System {
    /// Limits of a drag, measured where it began (`base`), so that they do not wear away frame by frame.
    ///
    /// A line that gives a direction must not shrink to nothing, an arc must not close or fill up, a radius must not
    /// vanish. Beyond them the shape would turn into its mirror image. A drag that runs into one leans on it: the limit becomes
    /// an equation until the hand pulls away again.
    fn set_limits(&mut self, stops: &[Stop], base: &[f64], size: f64) {
        let mut list = std::mem::take(&mut self.limits.list);
        list.clear();
        let k = 0.005 * size;
        let mut add = |what: Limit, i: usize, most: f64| {
            let i = i as u32;
            if matches!(what, Limit::Line | Limit::Round) && !(self.value(what, i, &self.x) > 1e-9 * size) { return; } // gone already, nothing to watch
            let old = stops.iter().find(|q| q.what == what && q.i == i);
            let lim = old.map_or_else(|| most.min(0.1 * self.value(what, i, base)), |q| q.lim);
            list.push(Bound { stop: Stop { what, i, lim }, low: (0.5 * lim).min(0.9 * self.value(what, i, &self.x)), on: old.is_some() });
        };
        for i in 0..self.ne {
            match self.things[i] {
                Thing::Line { .. } => if self.aims[i] { add(Limit::Line, i, k); },
                Thing::Circle { .. } => add(Limit::Round, i, k / 2.0),
                Thing::Arc { .. } => {
                    add(Limit::Round, i, k / 2.0);
                    if !closed(self.sweep_of(i as u32, &self.x)) { add(Limit::Thin, i, 0.04); add(Limit::Full, i, 0.04); }
                }
                Thing::Dot { .. } | Thing::Curve { .. } => {}
            }
        }
        self.limits.list = list;
    }

    /// What a limit watches.
    pub fn value(&self, what: Limit, i: u32, x: &[f64]) -> f64 {
        match what {
            Limit::Line => {
                let Thing::Line { a, b } = self.things[i as usize] else { return 0.0 };
                let (a, b) = (2 * a as usize, 2 * b as usize);
                Vec2::new(x[b] - x[a], x[b + 1] - x[a + 1]).norm()
            }
            Limit::Round => x[self.r0 + i as usize],
            Limit::Thin => self.sweep_of(i, x),
            Limit::Full => TAU - self.sweep_of(i, x),
        }
    }
    /// How fast it changes with the step in `dv`.
    pub fn rate(&self, what: Limit, i: u32) -> f64 {
        let (x, dv) = (&self.x, &self.red.dv);
        let way = |l: &[f64], p: u32, q: u32| { let (p, q) = (2 * p as usize, 2 * q as usize); Vec2::new(l[q] - l[p], l[q + 1] - l[p + 1]) };
        match (what, self.things[i as usize]) {
            (Limit::Round, _) => dv[self.r0 + i as usize],
            (Limit::Line, Thing::Line { a, b }) => { let u = way(x, a, b); u.dot(way(dv, a, b)) / u.norm().max(1e-12) }
            (Limit::Thin | Limit::Full, Thing::Arc { c, a, b }) => {
                let swing = |q: u32| { let u = way(x, c, q); u.cross(way(dv, c, q)) / u.norm2().max(1e-12) };
                let d = swing(b) - swing(a);
                if what == Limit::Thin { d } else { -d }
            }
            _ => 0.0,
        }
    }
    fn limits_fit(&self) -> bool { self.limits.list.iter().all(|w| self.value(w.stop.what, w.stop.i, &self.x) > w.low) }

    /// How far the step `dy` turns or shrinks a direction that some equation relies on. 1 is about a radian, and the most that is
    /// taken at once.
    pub fn turning(&mut self, p: Part, dy: &[f64]) -> f64 {
        let r = &mut self.red;
        for &v in &r.vars[p.va..p.vb] { let v = v as usize; r.dv[v] = r.cs[v] * dy[r.col[v] as usize]; }
        let (x, dv, tiny) = (&self.x, &self.red.dv, (1e-5 * self.size).powi(2));
        let mut m: f64 = 0.0;
        let mut line = |a: u32, b: u32| {
            let (a, b) = (a as usize, b as usize);
            let (ux, uy) = (x[b] - x[a], x[b + 1] - x[a + 1]);
            let l = ux * ux + uy * uy;
            if l < tiny { return; }
            let (wx, wy) = (dv[b] - dv[a], dv[b + 1] - dv[a + 1]);
            let along = (ux * wx + uy * wy) / l;
            m = m.max(-along / 0.7).max((ux * wy - uy * wx).abs() / (l * (0.9 + along.max(0.0))));
        };
        for &e in &self.red.eq[p.a..p.b] {
            let e = &self.eqs[e as usize];
            match e.form {
                Form::Linear | Form::Halfway => {} // the lengths of an arc see to its directions
                Form::Length => line(e.of[0], e.of[2]),
                Form::Left => line(e.of[2], e.of[4]),
                Form::MidLeft | Form::Across => line(e.of[4], e.of[6]),
                Form::Curve => {
                    // from point to point
                    let of = &self.wide[e.of[0] as usize].of;
                    for w in of.chunks_exact(2).collect::<Vec<_>>().windows(2) { line(w[0][0], w[1][0]); }
                }
                Form::Angle | Form::Equal => { line(e.of[0], e.of[2]); line(e.of[4], e.of[6]); }
            }
        }
        for (k, w) in self.limits.list.iter().enumerate() {
            if w.on { continue; }
            let Stop { what, i, lim } = w.stop;
            let r = -self.rate(what, i);
            if r <= 0.0 { continue; }
            let room = (self.value(what, i, &self.x) - lim).max(1e-9 * lim);
            if r > m * room { m = r / room; self.limits.hit = Some(k); }
        }
        m
    }
}

/// Lists that are kept from frame to frame.
#[derive(Clone, Default)]
struct Work {
    pull: Pull,
    act: Vec<Part>,
    next: Vec<Stop>,
    /// In a sketch that is broken: which constraints hold.
    good: Vec<bool>,
    x0: Vec<f64>,
    y0: Vec<f64>,
    began: Vec<f64>,
    /// Where the columns want to rest.
    yb: Vec<f64>,
    /// The forces with which the equations hold against the pull.
    nu: Vec<f64>,
    /// The columns that may move, as spans.
    spans: Vec<(usize, usize)>,
    dz: Vec<f64>,
    dn: Vec<f64>,
    g0: Vec<f64>,
    g1: Vec<f64>,
    r: Vec<f64>,
    u: Vec<f64>,
    d: Vec<f64>,
    hd: Vec<f64>,
    p: Vec<f64>,
    hp: Vec<f64>,
    /// How each row of the pull feels the equations, and the small matrix between these rows with its factor.
    b: Vec<f64>,
    c: Vec<f64>,
    l: Vec<f64>,
    q: Vec<f64>,
}

impl Work {
    /// Room for so many unknowns, columns, rows, limits, constraints and rows of the pull.
    fn make_room(&mut self, [unknowns, columns, rows, limits, cons, n]: [usize; 6]) {
        let Self { pull, act, next, good, x0, y0, began, yb, nu, spans, dz, dn, g0, g1, r, u, d, hd, p, hp, b, c, l, q } = self;
        for v in [x0, began, &mut pull.rest] { v.reserve(unknowns); }
        for v in [y0, yb, dz, dn, g0, g1, r, u, d, hd, p, hp] { v.reserve(columns); }
        for (v, n) in [(nu, rows), (b, n * rows), (c, n * n), (l, n * n), (q, n), (&mut pull.d, n)] { v.reserve(n); }
        for v in [&mut pull.k, &mut pull.k0] { v.reserve(n); }
        pull.of.reserve(n);
        pull.along.reserve(n);
        act.reserve(3 * n);
        spans.reserve(6 * n);
        next.reserve(limits + 1);
        good.reserve(cons);
    }
}

/// The larger one, or NaN if there is one.
fn top(a: f64, b: f64) -> f64 { if b > a || b.is_nan() { b } else { a } }

/// Which columns a step moves.
#[derive(Clone, Copy)]
struct Field<'a> { act: &'a [Part], spans: &'a [(usize, usize)] }

impl Field<'_> {
    fn each(self) -> impl Iterator<Item = usize> { self.spans.iter().flat_map(|&(a, b)| a..b) }
    fn dot(self, a: &[f64], b: &[f64]) -> f64 {
        let mut s = 0.0;
        for &(i, j) in self.spans { for (a, b) in a[i..j].iter().zip(&b[i..j]) { s += a * b; } }
        s
    }
    fn most(self, a: &[f64]) -> f64 { self.spans.iter().flat_map(|&(i, j)| &a[i..j]).fold(0.0, |m, v| m.max(v.abs())) }

    fn place(self, s: &mut System) {
        for &p in self.act { s.spread(p); }
        if self.spans.len() > self.act.len() { s.spread_lone(); }
    }
    /// How far a step turns things, but never less than makes it longer than `bound`.
    fn turn(self, s: &mut System, bound: f64, v: &[f64]) -> f64 {
        s.limits.hit = None;
        let mut t: f64 = 0.0;
        for &p in self.act { t = t.max(s.turning(p, v)); }
        let l = self.most(v);
        if l > t * bound { t = l / bound; s.limits.hit = None; }
        t
    }
    /// What the shape costs: how far things are from where they rest, how far the pull still has to go, and what the
    /// equations are off counts with the force on it.
    fn cost(self, s: &System, h: &mut Pull, yb: &[f64], nu: &[f64]) -> f64 {
        let r = &s.red;
        h.aim(&s.x);
        let mut f = 0.0;
        for &(i, j) in self.spans { for k in i..j { f += r.w[k] * (r.y[k] - yb[k]).powi(2); } }
        for (k, d) in h.d.iter().enumerate() { f += d.powi(2) / h.soft(k); }
        for p in self.act { for i in p.a..p.b { f -= 2.0 * nu[i] * s.c[r.eq[i] as usize]; } }
        f / 2.0
    }
    /// The slope of the cost, less the forces of the equations if they are given.
    fn steep(self, s: &System, h: &mut Pull, yb: &[f64], nu: Option<&[f64]>, out: &mut [f64]) {
        let r = &s.red;
        h.aim(&s.x);
        for &(i, j) in self.spans { for k in i..j { out[k] = r.w[k] * (r.y[k] - yb[k]); } }
        for k in 0..h.d.len() { let f = h.d[k] / h.soft(k); for (c, t) in h.terms(&h.k, k, r) { out[c] -= f * t; } }
        let Some(nu) = nu else { return };
        for p in self.act {
            for i in p.a..p.b {
                let t = nu[i];
                if t == 0.0 { continue; }
                let at = r.ps[i] as usize..r.ps[i + 1] as usize;
                for ((&k, sg), g) in r.pos[at.clone()].iter().zip(&r.sg[at]).zip(s.slopes(r.eq[i] as usize)) { if k != NONE { out[r.rcol[k as usize] as usize] -= t * g * sg; } }
            }
        }
    }
}

/// Follows a goal along what is free. Everything else is held near where the drag began.
///
/// Newton's method inside the free directions: the step comes from conjugate gradients, which feel how the constraints bend
/// by looking a little ahead. So an arm that cannot reach the goal still points at it.
/// Gives the limit it ran into, if any.
fn follow(s: &mut System, work: &mut Work) -> Option<usize> {
    let Work { pull: h, act, yb, nu, spans, dz, dn, g0, g1, r, u, d, hd, p, hp, b, c, l, q, .. } = work;
    let (n, nc, rows, tied, size) = (h.d.len(), s.red.nc, s.red.eq.len(), s.red.tied, s.size);
    for v in [&mut *yb, dz, dn, g0, g1, r, u, d, hd, p, hp] { fill(v, nc, 0.0); }
    fill(nu, rows, 0.0);
    fill(b, n * rows, 0.0);
    fill(c, n * n, 0.0);
    fill(l, n * n, 0.0);
    fill(q, n, 0.0);
    for &v in &s.red.vars {
        let v = v as usize;
        yb[s.red.col[v] as usize] += if v < s.r0 { 1.0 } else { RADIUS } * s.red.cs[v] * (h.rest[v] - s.red.co[v]);
    }
    for (y, w) in yb.iter_mut().zip(&s.red.w0) { *y /= w; }
    // the columns that may move: those of the parts that are touched, and pulled ones that nothing holds
    spans.clear();
    spans.extend(act.iter().map(|p| (p.ca, p.cb)));
    for &v in h.of.iter().flatten() {
        if v == NONE || s.red.col[v as usize] == NONE { continue; }
        let c = s.red.col[v as usize] as usize;
        if c >= tied && !spans.contains(&(c, c + 1)) { spans.push((c, c + 1)); }
    }
    let f = Field { act, spans };
    h.aim(&s.x);
    let pull: f64 = h.d[..h.hard].iter().map(|d| d.abs()).sum();
    let bound = (0.5 * size).max(1.5 * pull); // no step is longer than this
    let (mut rho, mut spare, mut missed): (f64, _, _) = (1.0, false, false);
    let mut found = None;
    for turn in 0..40 {
        for &p in f.act { s.look(p, true); s.load(p); s.factor(p, 0.0); }
        nu.fill(0.0);
        // Equations that repeat others do so only exactly on the constraints. A little beside them they would pull their own way, so
        // they stay out until one is missed.
        if turn == 0 || missed {
            spare = false;
            for p in f.act { for i in p.a..p.b { s.red.skip[i] = !missed && s.red.inv[i] == 0.0; spare |= s.red.skip[i]; } }
            if std::mem::take(&mut missed) { for &p in f.act { s.factor(p, 0.0); } }
        }
        h.aim(&s.x);
        h.k0.copy_from_slice(&h.k);
        let red = &s.red;
        for i in 0..n {
            let (before, rest) = b.split_at_mut(i * rows);
            let bi = &mut rest[..rows];
            bi.fill(0.0);
            for (col, k) in h.terms(&h.k, i, red) {
                let k = k * red.iw[col];
                for e in red.cp[col] as usize..red.cp[col + 1] as usize { bi[red.crow[e] as usize] += k * red.m[red.cent[e] as usize]; }
            }
            for &p in f.act { for (b, sc) in bi[p.a..p.b].iter_mut().zip(&red.sc[p.a..p.b]) { *b *= sc; } red.forward(p, bi); }
            for j in 0..=i {
                let mut e = if i == j { h.soft(i) } else { 0.0 };
                for (ci, ki) in h.terms(&h.k, i, red) { for (cj, kj) in h.terms(&h.k, j, red) { if ci == cj { e += ki * kj * red.iw[ci]; } } }
                let bj = if i == j { &*bi } else { &before[j * rows..(j + 1) * rows] };
                for p in f.act { for (x, y) in bi[p.a..p.b].iter().zip(&bj[p.a..p.b]) { e -= x * y; } }
                c[i * n + j] = e;
            }
        }
        for i in 0..n {
            for j in 0..=i {
                let mut e = c[i * n + j];
                for k in 0..j { e -= l[i * n + k] * l[j * n + k]; }
                l[i * n + j] = if i == j { e.max(1e-14).sqrt() } else { e / l[j * n + j] };
            }
        }
        // the step that answers slope r if nothing were bent: it keeps the constraints and minds the pull
        let mut ease = |s: &mut System, h: &Pull, r: &[f64], out: &mut [f64]| {
            let mut z = std::mem::take(&mut s.red.z);
            let red = &s.red;
            for &p in f.act {
                for i in p.a..p.b {
                    let mut e = 0.0;
                    for k in red.rs[i] as usize..red.rs[i + 1] as usize { let c = red.rcol[k] as usize; e -= red.m[k] * r[c] * red.iw[c]; }
                    z[i] = e * red.sc[i];
                }
                red.forward(p, &mut z);
            }
            for i in 0..n {
                let mut e = 0.0;
                for (c, k) in h.terms(&h.k0, i, red) { e -= k * r[c] * red.iw[c]; }
                let b = &b[i * rows..(i + 1) * rows];
                for p in f.act { for (b, z) in b[p.a..p.b].iter().zip(&z[p.a..p.b]) { e -= b * z; } }
                q[i] = e;
            }
            for i in 0..n { for j in 0..i { q[i] -= l[i * n + j] * q[j]; } q[i] /= l[i * n + i]; }
            for i in (0..n).rev() { for j in i + 1..n { q[i] -= l[j * n + i] * q[j]; } q[i] /= l[i * n + i]; }
            for &p in f.act {
                for i in 0..n { for (z, b) in z[p.a..p.b].iter_mut().zip(&b[i * rows + p.a..i * rows + p.b]) { *z -= b * q[i]; } }
                red.backward(p, &mut z);
                red.push(p, &z, out);
            }
            for &(a, b) in &f.spans[f.act.len()..] { out[a..b].fill(0.0); }
            for (i, q) in q[..n].iter().enumerate() { for (c, k) in h.terms(&h.k0, i, red) { out[c] += k * q * red.iw[c]; } }
            for k in f.each() { out[k] += r[k] * red.iw[k]; }
            s.red.z = z;
        };

        // the forces that hold the constraints against the pull, the way back onto the constraints, and the slope that is left
        f.steep(s, h, yb, None, g0);
        for &p in f.act {
            let red = &mut s.red;
            for i in p.a..p.b {
                let mut e = 0.0;
                for k in red.rs[i] as usize..red.rs[i + 1] as usize { let c = red.rcol[k] as usize; e += red.m[k] * g0[c] * red.iw[c]; }
                red.z[i] = e * red.sc[i];
            }
            s.solve_rows(p);
            let red = &mut s.red;
            for i in p.a..p.b {
                nu[i] = red.z[i] * red.sc[i];
                red.z[i] = -s.c[red.eq[i] as usize] * red.sc[i];
            }
            s.solve_rows(p);
            s.red.push(p, &s.red.z, dn);
        }
        f.steep(s, h, yb, Some(nu), g0);
        let f0 = f.cost(s, h, yb, nu);
        let mut strain = 0.0;
        for k in f.each() {
            s.red.keep[k] = s.red.y[k];
            r[k] = -g0[k];
            (p[k], hp[k]) = (0.0, 0.0);
            if k >= tied { dn[k] = 0.0; }
            strain += s.red.w[k] * (s.red.y[k] - yb[k]).powi(2) / 2.0;
        }
        ease(s, h, r, u);
        let mut rz = f.dot(r, u);
        let rz0 = rz;
        if !(f.most(u).max(f.most(dn)) > 1e-9 * size) { break; }
        let pull: f64 = h.d.iter().enumerate().map(|(k, d)| d.powi(2) / h.soft(k) / 2.0).sum();
        let (mut t, mut now, mut gain, mut hit, mut step) = (1.0, f64::INFINITY, rz / 2.0, None, 0.0);
        let stride = |s: &mut System, p: &[f64], dn: &[f64]| {
            let mut step: f64 = 0.0;
            for k in f.each() { s.red.dy[k] = p[k] + dn[k]; step = step.max(s.red.dy[k].abs()); }
            for &p in f.act { s.sweeps(p); }
            step
        };
        // Goes `t` of the way, falls back onto the constraints, and says what it cost.
        let mut attempt = |s: &mut System, h: &mut Pull, t: f64, step: f64, missed: &mut bool| -> f64 {
            for k in f.each() { s.red.y[k] = s.red.keep[k] + t * s.red.dy[k]; }
            f.place(s);
            let (mut last, fine) = (f64::INFINITY, 3e-4 * t * step + 1e-13 * size);
            for tries in 0.. {
                let mut big = 0.0;
                for &p in f.act { s.look(p, false); big = top(big, s.worst(p)); }
                if big <= fine { break; }
                if tries > 7 || !(big < 0.6 * last) {
                    if spare { for p in f.act { for i in p.a..p.b { *missed |= s.red.skip[i] && s.c[s.red.eq[i] as usize].abs() > 0.5 * big; } } }
                    return f64::INFINITY;
                }
                last = big;
                for &p in f.act {
                    for i in p.a..p.b { s.red.z[i] = -s.c[s.red.eq[i] as usize] * s.red.sc[i]; }
                    s.solve_rows(p);
                    s.red.push(p, &s.red.z, dz);
                    for (y, d) in s.red.y[p.ca..p.cb].iter_mut().zip(&dz[p.ca..p.cb]) { *y += d; }
                }
                f.place(s);
            }
            if f.act.iter().all(|&p| s.sweeps_fit(p)) && s.limits_fit() { f.cost(s, h, yb, nu) } else { f64::INFINITY }
        };
        // far from the pointer: straight at it, as if nothing were bent
        if pull > strain {
            let over = f.turn(s, bound, u) / rho;
            if over > 0.7 { t = 0.7 / over; hit = s.limits.hit; }
            if t > 0.3 {
                step = stride(s, u, dn);
                now = attempt(s, h, t, step, &mut missed);
                if !(now - f0 <= -0.5 * t * (2.0 - t) * gain) { now = f64::INFINITY; }
            }
        }
        // else with an eye on how the constraints bend
        if now == f64::INFINITY {
            d.copy_from_slice(u);
            for _ in 0..12 {
                if !(rz > 1e-9 * rz0) { break; }
                let l = f.most(d);
                if !(l > 0.0) { break; }
                let e = 1e-5 * size / l;
                for k in f.each() { s.red.y[k] = s.red.keep[k] + e * d[k]; }
                f.place(s);
                for &p in f.act { s.look(p, true); }
                f.steep(s, h, yb, Some(nu), g1);
                for k in f.each() { hd[k] = (g1[k] - g0[k]) / e; s.red.y[k] = s.red.keep[k]; }
                f.place(s);
                let bend = f.dot(d, hd);
                let tight = bend <= 1e-9 * rz.abs();
                let a = if tight { rho / f.turn(s, bound, d).max(1e-9) } else { rz / bend };
                for k in f.each() { p[k] += a * d[k]; hp[k] += a * hd[k]; }
                let over = f.turn(s, bound, p) / rho;
                if over <= 1.0 && !tight { s.limits.hit = None; }
                if over > 1.0 { for k in f.each() { p[k] /= over; hp[k] /= over; } }
                if over > 1.0 || tight { break; }
                for k in f.each() { r[k] -= a * hd[k]; }
                ease(s, h, r, u);
                let t = f.dot(r, u);
                let e = t / rz;
                rz = t;
                for k in f.each() { d[k] = u[k] + e * d[k]; }
            }
            hit = s.limits.hit;
            gain = -f.dot(g0, p) - 0.5 * f.dot(p, hp);
            step = stride(s, p, dn);
            t = 1.0;
            for _ in 0..7 {
                now = attempt(s, h, t, step, &mut missed);
                if now - f0 <= -0.1 * t * gain + 1e-12 * f0.abs() { break; }
                now = f64::INFINITY;
                t *= 0.35;
            }
        }
        if now == f64::INFINITY {
            for k in f.each() { s.red.y[k] = s.red.keep[k]; }
            f.place(s);
            if rho < 1e-4 || gain < NEAR * strain { break; }
            rho *= 3e-2;
            continue;
        }
        let good = (f0 - now) / (t * (2.0 - t) * gain);
        rho = if t < 1.0 { (rho * t).max(1e-6) } else { (rho * if good > 0.8 { 12.0 } else if good > 0.4 { 3.0 } else { 1.0 }).min(1.0) };
        if let Some(i) = hit {
            let Stop { what, i: thing, lim } = s.limits.list[i].stop;
            if s.value(what, thing, &s.x) < 1.3 * lim { found = Some(i); break; }
        }
        // near enough: what is left only shifts who gives way a little, and the next frame does the rest
        if t * step < 1e-7 * size || gain < NEAR * strain { break; }
    }
    s.red.skip.fill(false);
    found
}

/// What ends up all but whole is made exactly whole, if the rest can go along.
fn make_whole(s: &mut System, w: &mut Work, base: &[f64]) {
    let Work { pull, act, x0, y0, .. } = w;
    let (mut slip, mut way): (f64, f64) = (0.0, 0.0);
    for v in pull.along.iter().flat_map(|&p| [2 * p as usize, 2 * p as usize + 1]) {
        slip = slip.max((pull.rest[v] - s.x[v]).abs());
        way = way.max((pull.rest[v] - base[v]).abs());
    }
    if pull.along.is_empty() || slip < 1e-12 * s.size || slip > 0.01 * way { return; }
    copy(x0, &s.x);
    copy(y0, &s.red.y);
    let its = || pull.along.iter().flat_map(|&p| [2 * p as usize, 2 * p as usize + 1]);
    for v in its() {
        if s.red.col[v] == NONE { continue; }
        s.red.y[s.red.col[v] as usize] = (pull.rest[v] - s.red.co[v]) / s.red.cs[v];
        s.red.weigh(v, 1e9);
    }
    s.spread_lone();
    let mut fit = true;
    for &p in act.iter() { s.spread(p); fit &= s.settle(p, true, 80); }
    fit = fit && its().all(|v| s.red.col[v] == NONE || (s.x[v] - pull.rest[v]).abs() <= 1e-6 * s.size) && s.limits_fit();
    if !fit {
        s.x.copy_from_slice(x0);
        s.red.y.copy_from_slice(y0);
    }
}
