//! Copies of free curves at a distance. Such a copy has no shape of its own: it is all places so far to the left of its base, a spline or
//! an ellipse. So it is exact, follows every change, and only its distance is an unknown.
//!
//! For everything that looks at outlines it becomes a spline of the fifth degree that is nowhere further off than [`fine`].

use crate::curve::{Curve, Recipe, Shape};
use crate::geom::Free;
use crate::model::{Entity, EntityId, PointId, Sketch, Spline};
use crate::wall::along;
use kern_math::Point2;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::Arc;

/// The copy of a free curve at a distance.
#[derive(Clone, Debug, PartialEq)]
pub struct Beside {
    /// What it runs beside, with the same points as the original.
    pub base: Arc<Spline>,
    /// The original as it is drawn, if it still is. When that gets another shape, the base does too.
    pub of: Option<EntityId>,
    /// How far to the left of its base it runs.
    pub r: f64,
    /// Where it begins and ends, the way its base runs. `None` if it closes.
    pub ends: Option<[PointId; 2]>,
    /// An end that lies straight beside this point stays so. Another one is only somewhere on the copy.
    pub level: [Option<PointId>; 2],
}

impl Beside {
    /// Its points: those of its base, its ends, and what these are level with if that is another point.
    pub(crate) fn points(&self) -> Vec<PointId> {
        let mut l = self.base.pts.clone();
        l.extend(self.ends.into_iter().flatten());
        for p in self.level.into_iter().flatten() { if !l.contains(&p) { l.push(p); } }
        l
    }
    pub(crate) fn map(&self, mut f: impl FnMut(PointId) -> PointId) -> Self {
        Self { base: Arc::new(self.base.map(&mut f)), of: self.of, r: self.r, ends: self.ends.map(|l| l.map(&mut f)), level: self.level.map(|p| p.map(&mut f)) }
    }
}

/// How far the spline that stands for a copy may be off, in mm.
fn fine(base: &Curve) -> f64 { (1e-8 * base.reach()).clamp(1e-7, 1e-4) }

/// Which end of the base a point is.
pub(crate) fn tip<P: PartialEq>(base: &Recipe, own: &[P], p: &P) -> Option<bool> {
    let n = match base { Recipe::Through { n, closed: false, .. } => *n, Recipe::Pulled { closed: false, .. } => own.len(), _ => return None };
    if own[0] == own[n - 1] { return None; }
    if own[0] == *p { Some(false) } else if own[n - 1] == *p { Some(true) } else { None }
}

/// From where to where on its base a copy runs. The second is beyond the domain if it goes over the seam of a closed one, and not more than
/// the first where nothing would be left.
pub(crate) fn range(c: &Curve, ends: Option<[(Point2, Option<bool>); 2]>, whole: bool) -> [f64; 2] {
    let [lo, hi] = c.domain();
    let Some(ends) = ends else { return [lo, hi] };
    let [a, mut b] = ends.map(|(p, tip)| match tip { Some(false) => lo, Some(true) => hi, None => c.nearest(p, lo, hi) });
    if let Some(w) = c.round() { if whole { b = a + w; } else if b <= a + 1e-9 * w { b += w; } }
    [a, b]
}

/// Whether the copy runs smoothly at this distance: nowhere is its base rounder than that to this side, and something is left of it.
pub(crate) fn runs(c: &Curve, [a, b]: [f64; 2], r: f64) -> bool {
    let [lo, hi] = c.domain();
    b - a > 1e-9 * (hi - lo) && c.beads_in(a, b).iter().all(|g| {
        let w = g.t[1] - g.t[0];
        // just inside, so that a neighbour that bends otherwise has no say
        (0..=6).all(|k| 1.0 - r * c.bend(g.t[0] + w * (1e-9 + (1.0 - 2e-9) * f64::from(k) / 6.0)) > 1e-6)
    })
}

/// A copy that was worked out already: from what, and what came out.
struct Known { recipe: Recipe, p: Vec<Point2>, at: [f64; 3], out: Free }
thread_local! { static KNOWN: RefCell<VecDeque<Known>> = const { RefCell::new(VecDeque::new()) }; }

impl Sketch {
    /// The base of a copy as it lies there, and from where to where the copy runs.
    pub(crate) fn base_of(&self, b: &Beside) -> (Curve, [f64; 2]) {
        let c = b.base.recipe.curve(&b.base.pts.iter().map(|&p| self.pt(p)).collect::<Vec<_>>());
        let ends = b.ends.map(|[p, q]| [(p, 0), (q, 1)].map(|(p, k)| { let e = b.level[k].unwrap_or(p); (self.pt(e), tip(&b.base.recipe, &b.base.pts, &e)) }));
        let t = range(&c, ends, b.ends.is_some_and(|[p, q]| p == q));
        (c, t)
    }

    /// A copy as a curve, exact but for rounding.
    pub(crate) fn beside_of(&self, b: &Beside) -> Free {
        let p: Vec<Point2> = b.base.pts.iter().map(|&p| self.pt(p)).collect();
        let (c, [from, to]) = self.base_of(b);
        let mut out = KNOWN.with_borrow_mut(|l| {
            if let Some(i) = l.iter().position(|k| k.at == [b.r, from, to] && k.p == p && k.recipe == b.base.recipe) {
                if let Some(k) = l.remove(i) { l.push_front(k); }
                return l[0].out.clone();
            }
            let out = made(c, [from, to], b.r);
            l.push_front(Known { recipe: b.base.recipe.clone(), p, at: [b.r, from, to], out: out.clone() });
            l.truncate(64);
            out
        });
        if let Some([p, q]) = b.ends { (out.a, out.b, out.full) = (self.pt(p), self.pt(q), false); }
        out
    }

    /// The curve that a copy of this would run beside: with its points, how far it is from that itself, and whether it runs against it.
    pub(crate) fn beside_what(&self, id: EntityId) -> Option<(Arc<Spline>, f64, bool)> {
        Some(match self.entity(id)? {
            Entity::Spline(s) => (s, 0.0, false),
            ref e @ Entity::Ellipse { c, a, b, .. } => (Arc::new(Spline { pts: vec![c, a, b], recipe: Recipe::Ellipse }), 0.0, self.free_of(e).is_some_and(|f| f.to < f.from)),
            Entity::Beside(b) => (b.base.clone(), b.r, false),
            _ => return None,
        })
    }

    /// Whether these run beside the same curve, and how far the second is to the left of the first.
    pub fn beside_each_other(&self, a: EntityId, b: EntityId) -> Option<f64> {
        let ((s, r, _), (t, q, _)) = (self.beside_what(a)?, self.beside_what(b)?);
        (s == t).then_some(q - r)
    }

    /// Lets the copies of what got another shape or other ends run beside that.
    pub(crate) fn follow_bases(&mut self) {
        for i in 0..self.ents.len() {
            let Entity::Beside(b) = &self.ents[i].what else { continue };
            let Some(of) = b.of else { continue };
            let mut b = b.clone();
            let Some((base, _, back)) = self.beside_what(of) else { // it is gone: the copy stands for itself now
                Arc::make_mut(&mut b).of = None;
                self.ents[i].what = Entity::Beside(b);
                continue;
            };
            let its = self.entity(of).and_then(|e| e.ends()).filter(|l| l[0] != l[1]).map(|[p, q]| if back { [q, p] } else { [p, q] });
            let same = b.base == base;
            let level = |k: usize| match its { None => None, Some(l) => b.level[k].map(|p| if l.contains(&p) { p } else { l[k] }) };
            let level = [level(0), level(1)];
            if same && level == b.level && (its.is_none() || b.ends.is_some()) { continue; }
            let n = Arc::make_mut(&mut b);
            (n.base, n.level) = (base, level);
            // what was closed and is open now gets ends
            if let (Some(l), None) = (its, n.ends) {
                n.level = l.map(Some);
                n.ends = Some(l.map(|p| self.push(self.pt(p))));
            }
            // an end that would be beyond those of the original is level with them now
            if let (Some(l), Some(ends)) = (its, n.ends) {
                let c = n.base.recipe.curve(&n.base.pts.iter().map(|&p| self.pt(p)).collect::<Vec<_>>());
                let [lo, hi] = c.domain();
                if c.round().is_none() {
                    for k in 0..2 {
                        let t = c.nearest(self.pt(ends[k]), lo, hi);
                        if n.level[k].is_none() && (t <= lo && k == 0 || t >= hi && k == 1) { n.level[k] = Some(l[k]); }
                    }
                }
                // near to where they will be
                for k in 0..2 { if let Some(e) = n.level[k] && !self.is_fixed(ends[k]) {
                    let t = match tip(&n.base.recipe, &n.base.pts, &e) { Some(false) => lo, Some(true) => hi, None => c.nearest(self.pt(e), lo, hi) };
                    self.pts[ends[k].0 as usize] = c.at(t) + c.way(t).perp() * n.r;
                } }
            }
            self.ents[i].what = Entity::Beside(b);
        }
    }
}

/// The places at the distance `r` to the left of a curve, as a curve.
pub(crate) fn made(c: Curve, [from, to]: [f64; 2], r: f64) -> Free {
    let (tol, full) = (fine(&c), c.round().is_some_and(|w| to - from > w * (1.0 - 1e-9)));
    let f = Free { a: c.at(from), b: c.at(to), full, from, to, curve: Arc::new(c) };
    if to > from && let Some(l) = along(&f, r, tol) && let [crate::geom::Piece::Free(one)] = &l[..] { return one.clone(); }
    // with points in it, or nothing left: that never stays, but it can be looked at on the way
    let n = 200;
    let p: Vec<Point2> = (0..=n).map(|i| { let t = from + (to - from) * f64::from(i) / f64::from(n); f.curve.at(t) + f.curve.way(t).perp() * r }).collect();
    let knots = std::iter::once(0).chain(0..=n).chain([n]).map(f64::from).collect();
    Free { full: false, ..Free::whole(Curve::new(Shape::Spline { degree: 1, knots, poles: p, weights: vec![] })) }
}
