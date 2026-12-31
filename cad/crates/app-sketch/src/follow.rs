//! Shows a way in which a sketch can still move: the same sketch a little further along.

use crate::clash::view;
use crate::equations::{Limit, NONE, System, Thing};
use crate::geom::wrap;
use crate::model::{ConKind, PointId, Sketch};
use crate::reduce::Part;
use crate::ways::{Motion, Way};
use kern_math::{Point2, Vec2};
use std::collections::VecDeque;
use std::f64::consts::PI;

/// Straight ways end here, in mm. Bent ones end after so many steps to one side.
const MOST: f64 = 1e6;
const STEPS: usize = 5000;

/// Follows one [`Way`] of a sketch. Make one for each way that is shown, and call [`Follow::to`] for every frame.
pub struct Follow {
    s: System,
    /// What was shown last, and how far along that is.
    shown: Sketch,
    at: f64,
    about: Option<Point2>,
    bends: bool,
    /// The points that turn, and how far the furthest is from the middle.
    pts: Vec<PointId>,
    wide: f64,
    /// The parts, columns, unknowns and things that move, and how fast each column goes at the beginning.
    parts: Vec<Part>,
    cols: Vec<u32>,
    vars: Vec<u32>,
    things: Vec<u32>,
    go: Vec<f64>,
    x0: Vec<f64>,
    y0: Vec<f64>,
    y: Vec<f64>,
    /// How far it goes both ways. For a bent way that is only known once it got there.
    lo: Option<f64>,
    hi: Option<f64>,
    /// Places along a bent way, from the furthest back to the furthest ahead.
    /// `back` of them are behind the beginning.
    steps: VecDeque<Step>,
    back: usize,
    step: f64,
}

/// A place along a bent way: how far it is, the columns there and how fast they go.
struct Step { at: f64, y: Vec<f64>, go: Vec<f64> }

impl Follow {
    /// `way` has to come from [`Sketch::ways`] of this same sketch.
    pub fn new(sk: &Sketch, way: &Way) -> Self {
        let mut s = view(sk).system;
        // a line that keeps its distance from another may run either way, but on the way it must not turn round
        for c in sk.cons.iter().filter(|c| !c.driven) { if let ConKind::Apart(_, f) = c.kind && let Some(i) = sk.index(f) { s.aims[i] = true; } }
        let (np, r) = (s.np, &s.red);
        let speed = |v: usize| if v >= s.r0 { way.swell.get(v - s.r0).copied() } else { way.go.get(v / 2).map(|g| if v & 1 == 0 { g.x } else { g.y }) }.unwrap_or(0.0);
        let mut go = vec![0.0; r.nc];
        for &v in &r.vars { let v = v as usize; if speed(v) != 0.0 { go[r.col[v] as usize] = speed(v) / r.cs[v]; } }
        let parts: Vec<Part> = r.parts.iter().filter(|p| go[p.ca..p.cb].iter().any(|g| *g != 0.0)).copied().collect();
        let mut moves: Vec<bool> = go.iter().map(|g| *g != 0.0).collect();
        for p in &parts { moves[p.ca..p.cb].fill(true); }
        let vars: Vec<u32> = r.vars.iter().copied().filter(|&v| moves[r.col[v as usize] as usize]).collect();
        let is_moved = |v: usize| r.col[v] != NONE && moves[r.col[v] as usize];
        let things = (0..s.ne).filter(|&i| is_moved(s.r0 + i) || s.points_of(i).any(|p| is_moved(2 * p as usize) || is_moved(2 * p as usize + 1))).map(|i| i as u32).collect();
        let about = if let Motion::Turn { about } = way.kind { Some(about) } else { None };
        let pts: Vec<PointId> = way.pts.iter().copied().filter(|p| (p.0 as usize) < np).collect();
        let wide = about.map_or(0.0, |c| pts.iter().map(|p| s.at(p.0).dist(c)).fold(0.0, f64::max));
        let mut shown = sk.clone();
        if s.fit { s.keep(&mut shown); }
        let mut f = Self {
            shown, at: 0.0, about, bends: way.bends, pts, wide, parts, vars, things, go,
            cols: moves.iter().enumerate().filter(|m| *m.1).map(|m| m.0 as u32).collect(),
            x0: s.x.clone(), y0: r.y.clone(), y: r.y.clone(), lo: None, hi: None, steps: VecDeque::new(), back: 0, step: way.amp / 6.0, s,
        };
        if f.bends { f.steps.push_back(Step { at: 0.0, y: f.y0.clone(), go: f.go.clone() }); return f; }
        for p in 0..f.parts.len() { f.s.sweeps(f.parts[p]); }
        (f.hi, f.lo) = (Some(f.reach(1.0, way.amp)), Some(-f.reach(-1.0, way.amp)));
        f
    }

    /// The sketch moved `s` mm along the way, and how far it really went: it stops where the shape would turn inside out.
    ///
    /// All constraints hold there, so a turn looks like a turn. Where they cannot, it stays where it was shown last. This is only
    /// to look at, the sketch itself stays as it is.
    pub fn to(&mut self, s: f64) -> (&Sketch, f64) {
        let mut s = if s.is_nan() { 0.0 } else { s };
        if self.bends {
            while self.hi.is_none() && self.steps.back().is_some_and(|e| s > e.at) { self.further(true); }
            while self.lo.is_none() && self.steps.front().is_some_and(|e| s < e.at) { self.further(false); }
            s = self.between(s);
        } else {
            s = s.min(self.hi.unwrap_or(0.0)).max(self.lo.unwrap_or(0.0));
            self.along(s);
        }
        if self.holds() {
            self.s.keep(&mut self.shown);
            self.at = s;
        }
        (&self.shown, self.at)
    }

    /// Brings what moves back onto its constraints if it is a little off. `false` if that cannot be done.
    fn holds(&mut self) -> bool {
        (0..self.parts.len()).all(|i| {
            let p = self.parts[i];
            self.s.look(p, false);
            self.s.worst(p) <= 1e-12 * self.s.size || self.s.settle(p, false, 80)
        })
    }

    /// Puts the columns in `y` into the unknowns that move.
    fn lay(&mut self) {
        let r = &mut self.s.red;
        for &c in &self.cols { r.y[c as usize] = self.y[c as usize]; }
        for &v in &self.vars { let v = v as usize; self.s.x[v] = r.cs[v] * r.y[r.col[v] as usize] + r.co[v]; }
    }

    /// Straight ways and turns need no steps.
    fn along(&mut self, s: f64) {
        let Some(c) = self.about else {
            for &k in &self.cols { let k = k as usize; self.y[k] = self.y0[k] + s * self.go[k]; }
            return self.lay();
        };
        let (y, x) = (s / self.wide).sin_cos();
        self.y.copy_from_slice(&self.y0);
        for p in &self.pts {
            let v = 2 * p.0 as usize;
            let d = Point2::new(self.x0[v], self.x0[v + 1]) - c;
            for (v, q) in [(v, c.x + x * d.x - y * d.y), (v + 1, c.y + y * d.x + x * d.y)] {
                let r = &self.s.red;
                if r.col[v] != NONE { self.y[r.col[v] as usize] = (q - r.co[v]) / r.cs[v]; }
            }
        }
        self.lay();
    }

    /// How far it can go to one side.
    fn reach(&mut self, side: f64, amp: f64) -> f64 {
        let most = if self.about.is_some() { PI * self.wide } else { MOST };
        let mut fits = |s: f64| s <= most && { self.along(side * s); self.holds() && self.is_sane() };
        if fits(most) { return most; }
        let (mut a, mut b) = (0.0, amp);
        for _ in 0..40 { if !fits(b) { break; } a = b; b *= 1.5; }
        for _ in 0..12 { let m = (a + b) / 2.0; if fits(m) { a = m; } else { b = m; } }
        a
    }

    /// Whether nothing has turned inside out since the beginning. What turns as a whole may turn all the way.
    fn is_sane(&self) -> bool {
        let s = &self.s;
        let turned = |p: &Part| (p.sa..p.sb).any(|k| !(wrap(s.sweep_of(s.red.arcs[k], &s.x) - s.red.sweeps[k]).abs() < 2.5));
        if self.parts.iter().any(|p| !s.sizes_fit(*p) || !s.sweeps_fit(*p) || turned(p)) { return false; }
        self.things.iter().all(|&i| match s.things[i as usize] {
            Thing::Line { a, b } => {
                let way = |x: &[f64]| { let (a, b) = (2 * a as usize, 2 * b as usize); Vec2::new(x[b] - x[a], x[b + 1] - x[a + 1]) };
                let (u, v) = (way(&self.x0), way(&s.x));
                v.norm() > 0.02 * u.norm() && (self.about.is_some() || !s.aims[i as usize] || u.dot(v) > -0.2 * u.norm() * v.norm())
            }
            Thing::Dot { .. } => true,
            // a copy at a distance stays on its side, another curve has no radius
            Thing::Curve { .. } => { let (r, r0) = (s.x[s.r0 + i as usize], self.x0[s.r0 + i as usize]); r0 == 0.0 || r / r0 > 0.02 }
            _ => s.x[s.r0 + i as usize] > 0.02 * self.x0[s.r0 + i as usize],
        })
    }

    /// One more place along a bent way: ahead in the direction of travel, back onto the constraints, and the new direction from
    /// there. If that does not work even with a tiny step, this is where it ends.
    fn further(&mut self, ahead: bool) {
        let Some(end) = (if ahead { self.steps.back() } else { self.steps.front() }) else { return };
        let (at, y, go) = (end.at, end.y.clone(), end.go.clone());
        self.y.copy_from_slice(&y);
        self.lay();
        for p in &self.parts { self.s.sweeps(*p); }
        let from = self.s.x.clone();
        let far = if ahead { self.steps.len() - self.back } else { self.back };
        let mut h = if ahead { self.step } else { -self.step };
        for _ in 0..if far < STEPS { 7 } else { 0 } {
            for &c in &self.cols { let c = c as usize; self.y[c] = y[c] + h * go[c]; }
            self.lay();
            if self.settles(&from, 2.0 * h.abs()) && let Some(go) = self.direction(&go) {
                let e = Step { at: at + h, y: self.s.red.y.clone(), go };
                if ahead { self.steps.push_back(e); } else { self.steps.push_front(e); self.back += 1; }
                return;
            }
            h /= 2.0;
        }
        *(if ahead { &mut self.hi } else { &mut self.lo }) = Some(at);
    }

    /// Brings everything back onto the constraints. False if that takes it further than `most`, or something turns inside out.
    fn settles(&mut self, from: &[f64], most: f64) -> bool {
        for i in 0..self.parts.len() { if !self.s.settle(self.parts[i], false, 80) { return false; } }
        let s = &self.s;
        self.vars.iter().all(|&v| (s.x[v as usize] - from[v as usize]).abs() < most)
            && self.parts.iter().all(|p| s.sweeps_fit(*p) && s.sizes_fit(*p) && (p.sa..p.sb).all(|k| wrap(s.sweep_of(s.red.arcs[k], &s.x) - s.red.sweeps[k]).abs() < 0.6))
            && self.things.iter().all(|&i| !s.aims[i as usize] || !s.things[i as usize].is_line() || s.value(Limit::Line, i, &s.x) > 0.02 * s.value(Limit::Line, i, from))
    }

    /// The direction of travel `go` without what would break a constraint here, brought back to the same pace.
    fn direction(&mut self, go: &[f64]) -> Option<Vec<f64>> {
        let mut out = go.to_vec();
        for i in 0..self.parts.len() {
            let (p, s) = (self.parts[i], &mut self.s);
            s.look(p, true);
            s.load(p);
            s.factor(p, 0.0);
            let r = &mut s.red;
            for i in p.a..p.b {
                let row = r.rs[i] as usize..r.rs[i + 1] as usize;
                r.z[i] = r.m[row.clone()].iter().zip(&r.rcol[row]).map(|(m, &c)| m * go[c as usize]).sum::<f64>() * r.sc[i];
            }
            s.solve_rows(p);
            let mut dy = std::mem::take(&mut s.red.dy);
            s.red.push(p, &s.red.z, &mut dy);
            for c in p.ca..p.cb { out[c] -= dy[c]; }
            s.red.dy = dy;
        }
        let (s, r) = (&self.s, &self.s.red);
        let speed = |v: usize| if r.col[v] == NONE { 0.0 } else { r.cs[v] * out[r.col[v] as usize] };
        let top = self.vars.iter().map(|&v| v as usize).map(|v| if v >= s.r0 { speed(v).abs() } else { speed(v & !1).hypot(speed(v | 1)) }).fold(0.0, f64::max);
        if !(top > 1e-3) { return None; }
        for &c in &self.cols { out[c as usize] /= top; }
        Some(out)
    }

    /// A smooth curve through the places that were found.
    fn between(&mut self, s: f64) -> f64 {
        let (Some(first), Some(last)) = (self.steps.front(), self.steps.back()) else { return 0.0 };
        let s = s.min(last.at).max(first.at);
        let k = self.steps.partition_point(|e| e.at < s).clamp(1, self.steps.len().max(2) - 1);
        if let (Some(e), Some(f)) = (self.steps.get(k - 1), self.steps.get(k)) {
            let h = f.at - e.at;
            let u = (s - e.at) / h;
            let v = 1.0 - u;
            let (a, b, c, d) = ((1.0 + 2.0 * u) * v * v, u * v * v * h, u * u * (3.0 - 2.0 * u), u * u * (u - 1.0) * h);
            for &q in &self.cols { let q = q as usize; self.y[q] = a * e.y[q] + b * e.go[q] + c * f.y[q] + d * f.go[q]; }
        } else { self.y.copy_from_slice(&self.y0); }
        self.lay();
        s
    }
}
