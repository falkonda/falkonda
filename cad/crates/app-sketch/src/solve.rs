//! Moving points and radii until every constraint holds, and no further than needed.

use crate::beside::{Beside, range, runs, tip};
use crate::clash::decided;
use crate::curve::Curve;
use crate::equations::{Job, Owner, System, Thing, fill};
use crate::geom::wrap;
use crate::model::{Entity, FAR, Sketch};
use crate::reduce::{Part, worst};
use kern_math::Point2;
use std::f64::consts::TAU;

/// Whether an arc with this sweep has both ends at the same place. Then it can be all or nothing, and there is no side to keep.
pub fn closed(sweep: f64) -> bool { !(1e-9..TAU - 1e-9).contains(&sweep) }

/// What [`System::shrunk`] says of a copy that would get points.
pub const TIGHT: &str = ecad_say::code("offset curve");

/// What came of solving.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Solved {
    /// All constraints hold.
    pub ok: bool,
    /// How far the worst constraint is off where the solver ended, in mm.
    pub off: f64,
    /// How far the point that moved most has moved, or how much a radius changed, in mm.
    pub moved: f64,
}

impl System {
    /// How far an arc runs from its first end to its second, 0 to a full turn.
    pub fn sweep_of(&self, i: u32, x: &[f64]) -> f64 {
        let Thing::Arc { c, a, b } = self.things[i as usize] else { return 0.0 };
        let at = |p: u32| Point2::new(x[2 * p as usize], x[2 * p as usize + 1]);
        let (u, v) = (at(a) - at(c), at(b) - at(c));
        let w = u.cross(v).atan2(u.dot(v));
        if w < 0.0 { w + TAU } else { w }
    }
    /// Remembers how far the arcs of a part run now.
    pub fn sweeps(&mut self, p: Part) {
        for k in p.sa..p.sb {
            let i = self.red.arcs[k];
            self.red.sweeps[k] = self.sweep_of(i, &self.x);
        }
    }
    /// Arcs must not run through zero or a full turn since then: that would swap the small arc for the big one.
    pub fn sweeps_fit(&self, p: Part) -> bool {
        (p.sa..p.sb).all(|k| {
            let (i, w) = (self.red.arcs[k], self.red.sweeps[k]);
            let now = w + wrap(self.sweep_of(i, &self.x) - w);
            closed(w) || !(now <= 0.0 || now >= TAU)
        })
    }
    /// No radius of a part may shrink to nothing.
    pub fn sizes_fit(&self, p: Part) -> bool {
        self.red.vars[p.va..p.vb].iter().all(|&v| (v as usize) < self.r0 || self.x[v as usize] > 1e-7 * self.size)
    }

    /// Moves one part the least possible way until its equations hold. True when it got there.
    ///
    /// Newton's method, where the step is the smallest one that would do if nothing were bent. When that does not help, the
    /// matrix is damped, which makes the step shorter and turns it towards where the error falls most.
    /// With `guard` no arc may turn inside out on the way.
    pub fn settle(&mut self, p: Part, guard: bool, turns: usize) -> bool {
        let size = self.size;
        let (mut damp, mut slow): (f64, u32) = (1e-11, 0);
        if guard { self.sweeps(p); }
        self.look(p, true);
        let mut big = self.worst(p);
        for _ in 0..turns {
            if big <= 1e-13 * size { return true; }
            if big.is_nan() { return false; }
            self.load(p);
            let r = &mut self.red;
            r.keep[p.ca..p.cb].copy_from_slice(&r.y[p.ca..p.cb]);
            let (mut went, mut f0, mut f1) = (false, 0.0, 0.0);
            for h in 0..14 {
                self.factor(p, damp);
                let r = &mut self.red;
                for i in p.a..p.b {
                    if h == 0 { r.r[i] = self.c[r.eq[i] as usize]; f0 += (r.r[i] * r.sc[i]).powi(2); }
                    r.z[i] = -r.r[i] * r.sc[i];
                }
                self.solve_rows(p);
                let mut dy = std::mem::take(&mut self.red.dy);
                self.red.push(p, &self.red.z, &mut dy);
                let t = (1.0 / self.turning(p, &dy)).min(1.0);
                let r = &mut self.red;
                for k in p.ca..p.cb { r.y[k] = r.keep[k] + t * dy[k]; }
                r.dy = dy;
                self.spread(p);
                self.look(p, false);
                f1 = 0.0;
                for i in p.a..p.b { f1 += (self.c[self.red.eq[i] as usize] * self.red.sc[i]).powi(2); }
                if f1 < f0 * (1.0 - 1e-3 * t) && (!guard || (self.sweeps_fit(p) && self.sizes_fit(p))) { went = true; break; }
                if big < 1e-10 * size { break; }
                damp = (damp * 30.0).max(1e-6);
            }
            if !went {
                let r = &mut self.red;
                r.y[p.ca..p.cb].copy_from_slice(&r.keep[p.ca..p.cb]);
                self.spread(p);
                self.look(p, true);
                return big < 1e-9 * size;
            }
            damp = (damp / 40.0).max(1e-12);
            if guard { self.sweeps(p); }
            slow = if f1 > 0.9 * f0 { slow + 1 } else { 0 };
            self.look(p, true);
            big = self.worst(p);
            if slow > 7 { break; }
        }
        big < 1e-9 * size
    }

    /// Brings one part back onto its constraints by any means, for when the careful way failed: first without a guard,
    /// then from slightly shaken starts.
    fn mend(&mut self, p: Part) -> bool {
        self.back(p);
        if self.settle(p, false, 80) { return true; }
        let mut seed = 7_i64;
        for k in [2e-3, 2e-2, 1e-1] {
            self.back(p);
            for y in &mut self.red.y[p.ca..p.cb] {
                seed = seed * 16807 % 2147483647;
                *y += (seed as f64 / 2147483647.0 - 0.5) * k * self.size;
            }
            self.spread(p);
            if self.settle(p, false, 80) { return true; }
        }
        self.back(p);
        false
    }
    /// Puts a part back to where solving began.
    fn back(&mut self, p: Part) {
        let r = &mut self.red;
        r.y[p.ca..p.cb].copy_from_slice(&r.y0[p.ca..p.cb]);
        self.spread(p);
    }

    /// All constraints as they stand, with every broken part mended if that is possible.
    pub fn ready(&mut self, sk: &Sketch, job: &Job) -> bool {
        self.compile(sk, job);
        self.reduce(job.heavy);
        self.limits.list.clear();
        (self.fit, self.held) = (true, false);
        for i in 0..self.red.parts.len() {
            let p = self.red.parts[i];
            self.look(p, false);
            let was = self.worst(p);
            if was <= 1e-12 * self.size || self.settle(p, true, 80) { continue; }
            // tiny shapes can be too stiff to be made any better: then they stay as good as they were
            if was < 1e-9 * self.size { self.back(p); continue; }
            if !job.calm && decided(sk, job.only, job.now).is_none() && self.mend(p) { continue; }
            self.fit = false;
            break;
        }
        if self.fit { self.fit = self.is_whole(sk) && self.shrunk(sk).is_none(); }
        self.fit
    }
    /// Which kind of thing had a size in the sketch and has none any more: a line without a length, or a circle or an arc without a
    /// radius. What collapses to a point holds any constraint, but nobody means that.
    ///
    /// On the way there the constraints hold long before the size is really gone: a line of length `l` with both ends on a circle of
    /// radius `r` is off by only `l² / 8r`. So the worse they hold, the more counts as nothing.
    pub fn shrunk(&self, sk: &Sketch) -> Option<&'static str> {
        let nothing = (1e-6 * self.size).max((8.0 * self.size * self.off).sqrt());
        sk.ents.iter().zip(&self.x[self.r0..]).find_map(|(e, &r)| {
            let (now, was, word) = match e.what {
                Entity::Line { a, b } => (self.at(a.0).dist(self.at(b.0)), sk.pt(a).dist(sk.pt(b)), "line"),
                Entity::Circle { r: was, .. } => (r, was, "circle"),
                Entity::Arc { .. } => (r, sk.radius_of(&e.what), "arc"),
                Entity::Ellipse { c, a, b, .. } => {
                    let (now, was) = ([a, b].map(|p| self.at(c.0).dist(self.at(p.0))), [a, b].map(|p| sk.pt(c).dist(sk.pt(p))));
                    (now[0].min(now[1]), was[0].min(was[1]), "ellipse")
                }
                Entity::Spline(ref s) => {
                    let l = s.pts[..s.count()].windows(2);
                    (l.clone().map(|w| self.at(w[0].0).dist(self.at(w[1].0))).sum(), l.map(|w| sk.pt(w[0]).dist(sk.pt(w[1]))).sum(), "curve")
                }
                _ => return None,
            };
            (now < nothing && was > nothing).then_some(word)
        }).or_else(|| self.pointed(sk).then_some(TIGHT))
    }
    /// Whether a copy of a curve got points in it, or nothing is left of it, that ran smoothly before.
    pub fn pointed(&self, sk: &Sketch) -> bool {
        sk.ents.iter().enumerate().any(|(i, e)| {
            let (Entity::Beside(b), Some(Thing::Curve { k, .. })) = (&e.what, self.things.get(i)) else { return false };
            let (c, t) = self.copy_of(*k, b);
            if runs(&c, t, self.x[self.r0 + i]) { return false; }
            let (c, t) = sk.base_of(b);
            runs(&c, t, b.r)
        })
    }
    /// The base of a copy as it lies now, and from where to where the copy runs.
    fn copy_of(&self, k: u32, b: &Beside) -> (Curve, [f64; 2]) {
        let l = &self.bows[k as usize];
        let c = l.recipe.curve(&l.pts[..l.own].iter().map(|&p| self.at(p)).collect::<Vec<_>>());
        let ends = b.ends.map(|[p, q]| [(p, 0), (q, 1)].map(|(p, k)| { let e = b.level[k].unwrap_or(p); (self.at(e.0), tip(&b.base.recipe, &b.base.pts, &e)) }));
        let t = range(&c, ends, b.ends.is_some_and(|[p, q]| p == q));
        (c, t)
    }
    /// How far a place is to the left of a free curve, or of what a copy runs beside. `None` where that is beyond its ends.
    pub fn free_way(&self, k: u32, p: Point2) -> Option<f64> {
        let l = &self.bows[k as usize];
        let c = l.recipe.curve(&l.pts[..l.own].iter().map(|&p| self.at(p)).collect::<Vec<_>>());
        let [lo, hi] = c.domain();
        let t = c.nearest(p, lo, hi);
        let (v, u) = (p - c.at(t), c.way(t));
        (v.dot(u).abs() <= 1e-6 * self.size + 0.2 * v.norm()).then(|| v.dot(u.perp()))
    }
    /// Whether this is an answer: all constraints hold, nothing was thrown out of sight, and what had a real radius still has one.
    pub fn is_whole(&mut self, sk: &Sketch) -> bool {
        if self.regrow() {
            for i in 0..self.red.parts.len() {
                let p = self.red.parts[i];
                self.look(p, false);
                if self.worst(p) > 1e-9 * self.size { self.settle(p, true, 80); }
            }
        }
        self.off = self.leftover();
        // the place on a curve that counts may be another one by now: a point can have come nearer to a part of it that was far away
        if self.off > 1e-7 * self.size && !self.wide.is_empty() {
            for i in 0..self.red.parts.len() { let p = self.red.parts[i]; self.look(p, false); if self.worst(p) > 1e-9 * self.size { self.settle(p, true, 80); } }
            self.off = self.leftover();
        }
        self.held = self.off <= 1e-7 * self.size;
        let (near, tiny) = (|now: f64, was: f64| now <= (10.0 * FAR).max(2.0 * was), 1e-9 * self.size);
        let far = |p: Point2| p.x.abs().max(p.y.abs());
        self.held
            && sk.pts.iter().enumerate().all(|(i, p)| near(far(self.at(i as u32)), far(*p)))
            && sk.ents.iter().zip(&self.x[self.r0..]).filter(|(e, _)| e.what.is_round()).all(|(e, &r)| { let was = sk.radius_of(&e.what); near(r, was) && (r > 0.0 || r > -tiny && !(was > tiny)) })
    }
    pub fn new(sk: &Sketch, job: &Job) -> Self {
        let mut s = Self::default();
        s.ready(sk, job);
        s
    }

    /// The same equations once more from `x0`, with other weights. `rough` = one step, enough to see who moves how far.
    pub fn again(&mut self, sk: &Sketch, x0: &[f64], heavy: &[f64], rough: bool) -> bool {
        let r = &mut self.red;
        r.w.fill(0.0);
        r.y.fill(0.0);
        for &v in &r.vars {
            let v = v as usize;
            let c = r.col[v] as usize;
            r.w[c] += heavy[v] * r.cs[v] * r.cs[v];
            r.y[c] += heavy[v] * r.cs[v] * (x0[v] - r.co[v]);
        }
        for c in 0..r.nc { r.y[c] /= r.w[c]; r.iw[c] = 1.0 / r.w[c]; }
        r.y0.clone_from(&r.y);
        self.spread_all();
        (self.fit, self.held) = (true, false);
        for i in 0..self.red.parts.len() {
            let p = self.red.parts[i];
            if !self.settle(p, true, if rough { 1 } else { 80 }) && !rough { self.fit = false; return false; }
        }
        if !rough { self.fit = self.is_whole(sk); }
        self.fit
    }

    /// Writes down for every constraint whether it holds as things stand.
    pub fn holding(&mut self, sk: &Sketch, good: &mut Vec<bool>) {
        self.compile(sk, &Job::default());
        self.look_all(false);
        fill(good, sk.cons.len(), true);
        for (e, c) in self.eqs.iter().zip(&self.c) { if let Owner::Con(i) = e.owner { good[i as usize] &= c.abs() <= 1e-6 * self.size; } }
    }

    /// How far the worst of all equations is off, also of those that were taken out before solving.
    pub fn leftover(&mut self) -> f64 {
        for w in &mut self.wide { w.afresh(); }
        self.look_all(false);
        worst(self.c.iter().copied())
    }

    /// Puts the numbers back into the sketch and says how far anything moved.
    pub fn keep(&self, sk: &mut Sketch) -> f64 {
        let mut far: f64 = 0.0;
        for (i, p) in sk.pts.iter_mut().enumerate() {
            let q = self.at(i as u32);
            far = far.max(q.dist(*p));
            *p = q;
        }
        for (i, e) in sk.ents.iter_mut().enumerate() {
            let now = self.x[self.r0 + i];
            if let Entity::Beside(b) = &mut e.what && b.r != now {
                far = far.max((now - b.r).abs());
                std::sync::Arc::make_mut(b).r = now;
            }
            if let Entity::Circle { r, .. } = &mut e.what {
                if !(now > 0.0) { continue; } // it was next to nothing already, and rounding took the rest
                far = far.max((now - *r).abs());
                *r = now;
            }
        }
        for i in 0..sk.cons.len() {
            if let Some(s) = self.side[i] { sk.cons[i].side = Some(s); }
            sk.cons[i].flip = false;
            let c = &sk.cons[i];
            let v = if c.driven { sk.measure_with(&c.kind, c.side) } else { c.leader.and_then(|l| sk.constraint(l)).map(|l| l.value) };
            if let Some(v) = v { sk.cons[i].value = v; }
        }
        far
    }
}

/// Which constraints hold as things stand.
pub fn holding(sk: &Sketch) -> Vec<bool> {
    let mut good = vec![];
    System::default().holding(sk, &mut good);
    good
}

impl Sketch {
    /// Moves things the least possible way until all constraints hold. If they cannot, or only with something shrunk to nothing,
    /// nothing moves.
    pub fn solve(&mut self) -> Solved {
        self.part_ways();
        self.follow_bases();
        let s = System::new(self, &Job::default());
        Solved { ok: s.fit, off: s.off, moved: if s.fit { s.keep(self) } else { 0.0 } }
    }

    /// How far the worst constraint is off as things stand, in mm.
    pub fn off(&self) -> f64 {
        let mut s = System::default();
        s.compile(self, &Job::default());
        s.leftover()
    }
}

/// Room for a list of numbers that begins as another one.
pub fn copy(to: &mut Vec<f64>, from: &[f64]) { to.clear(); to.extend_from_slice(from); }
