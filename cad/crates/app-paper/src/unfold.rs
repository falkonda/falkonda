//! A section along several planes that is turned into one: every plane is seen straight on, and they stand side by side without a gap.

use crate::once::Ink;
use crate::see::{Flat, Patch, Stays};
use crate::solids::{How, Slice, Solids};
use crate::space::Look;
use crate::trace::{Border, Put, Rect, Trace};
use kern_math::Vec2;
use std::sync::Arc;

/// One plane of it. Only what lies between `lo` and `hi` along the cut belongs to it, and in the whole picture that stands further on by `shift`.
#[derive(Clone, Debug)]
pub(crate) struct Leaf { pub look: Look, pub flat: Arc<Flat>, pub near: f64, pub lo: f64, pub hi: f64, pub shift: f64 }

/// From where one looks at each piece of the way, in the view it is drawn in: across it, on the same side for all.
pub(crate) fn eyes(way: &[Vec2]) -> Vec<Vec2> { way.windows(2).map(|w| -(w[1] - w[0]).normalized().unwrap_or(Vec2::new(1.0, 0.0)).perp()).collect() }

/// The way with no place twice, and in the direction the view runs in.
pub(crate) fn tidy(mut way: Vec<Vec2>, side: Vec2) -> Vec<Vec2> {
    way.dedup_by(|a, b| a.dist(*b) < 1e-7);
    // what lies in one line with its neighbours says nothing
    let mut i = 1;
    while i + 1 < way.len() { let (a, b) = ((way[i] - way[i - 1]).normalized(), (way[i + 1] - way[i]).normalized()); if a.zip(b).is_some_and(|(a, b)| a.dist(b) < 1e-9) { way.remove(i); } else { i += 1; } }
    if let (Some(a), Some(b)) = (way.first(), way.last()) && (*b - *a).dot(side) < 0.0 { way.reverse(); }
    way
}

/// The planes of a cut along `way`, a line in the view `p`. `from` tells where one stands for the whole of it.
pub(crate) fn leaves(all: &Solids, p: &Look, from: Vec2, way: &[Vec2], turned: &[u64], how: How) -> Vec<Leaf> {
    let side = from.perp();
    let eyes = eyes(way);
    let n = eyes.len();
    let mut out: Vec<Leaf> = vec![];
    let mut shift = 0.0;
    for (i, f) in eyes.iter().enumerate() {
        let u = f.perp();
        let along = p.right * u.x + p.up * u.y;
        let look = Look { right: along * side.x - p.to * from.x, up: along * side.y - p.to * from.y, to: p.right * f.x + p.up * f.y };
        if i > 0 { shift += way[i].dot(eyes[i - 1].perp()) - way[i].dot(u); }
        let near = way[i].dot(*f);
        let flat = all.section_but(&look, side, &[Slice { from: f64::NEG_INFINITY, to: f64::INFINITY, near }], turned, how);
        // both ends run on out of the part
        out.push(Leaf { look, flat, near, lo: if i == 0 { f64::NEG_INFINITY } else { way[i].dot(u) }, hi: if i + 1 == n { f64::INFINITY } else { way[i + 1].dot(u) }, shift });
    }
    // the plane that leans least stays in line with the view it is taken from
    if let Some(m) = (0..n).max_by(|a, b| (eyes[*a].dot(from) + 1e-9 * way[*a].dist(way[*a + 1])).total_cmp(&(eyes[*b].dot(from) + 1e-9 * way[*b].dist(way[*b + 1])))) {
        let pivot = way[if m == 0 { 1 } else { m }];
        let by = pivot.dot(side) - pivot.dot(eyes[m].perp()) - out[m].shift;
        for l in &mut out { l.shift += by; }
    }
    out
}

/// What of a line lies between two places along a direction.
pub(crate) fn strip(t: &Trace, side: Vec2, lo: f64, hi: f64) -> Vec<Trace> {
    if lo == f64::NEG_INFINITY && hi == f64::INFINITY { return vec![t.clone()]; }
    let e = 1e-7 * (1.0 + lo.abs().min(hi.abs()));
    t.within(&[lo, hi].map(|at| Border::Straight { n: side, at }), |p| { let x = p.dot(side); x >= lo - e && x <= hi + e })
}

/// All planes as one picture.
pub(crate) fn whole(leaves: &[Leaf], side: Vec2) -> Flat {
    let mut out = Flat::default();
    let mut on = Rect::EMPTY;
    for l in leaves {
        let put = Put { o: side * l.shift, x: 1.0, y: 1.0 };
        for i in &l.flat.lines {
            for t in strip(&i.trace, side, l.lo, l.hi) {
                let t = t.moved(&put);
                // one right at a bend belongs to both planes and is drawn once
                if out.lines.iter().rev().take(4096).any(|o| o.kind == i.kind && o.of == i.of && same(&o.trace, &t)) { continue; }
                on = on.with(&t.bounds());
                out.lines.push(Ink { kind: i.kind, trace: t, of: i.of.clone() });
            }
        }
        let moved = |l: &Vec<Vec<Trace>>| l.iter().map(|l| l.iter().map(|t| t.moved(&put)).collect()).collect::<Vec<_>>();
        for c in &l.flat.cuts {
            let c = Patch { body: c.body, loops: moved(&c.loops), part: Some((side, l.lo + l.shift, l.hi + l.shift)), over: c.over.iter().map(moved).collect() };
            if !c.bounds().is_empty() { out.cuts.push(c); }
        }
        if out.stays.len() < l.flat.stays.len() { out.stays.resize(l.flat.stays.len(), Stays::Behind); }
        for (a, b) in out.stays.iter_mut().zip(&l.flat.stays) { if *b != Stays::Behind && *a != Stays::Whole { *a = *b; } }
    }
    // the same body stands together, so that each keeps its own hatching
    out.cuts.sort_by_key(|c| c.body);
    out.bounds = (!on.is_empty()).then_some(on);
    out
}

fn same(a: &Trace, b: &Trace) -> bool { let ([p, q], [u, v]) = (a.ends(), b.ends()); ((p.dist(u) < 1e-7 && q.dist(v) < 1e-7) || (p.dist(v) < 1e-7 && q.dist(u) < 1e-7)) && a.at(0.5).dist(b.at(0.5)) < 1e-7 }
