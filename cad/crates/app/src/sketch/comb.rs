//! The curvature comb: teeth that are as long as a curve bends there. Where two curves meet, a step between the teeth is a jump one
//! can see on the finished part as a break in the light.

use super::{Session, Thing};
use super::curves::{curve_of, handle_of};
use super::flat::{Flat, Inks};
use app_doc::app_sketch::{ConKind, Entity, EntityId, Piece, Point2, Sketch};
use app_ui::geom::Pt;
use crate::theme::T;

/// How many places along a curve are looked at.
const FINE: usize = 480;

/// The curves that get teeth: those that are picked, also by one of their points, and with them what they run into.
fn meant(s: &Session, sk: &Sketch) -> (Vec<EntityId>, Vec<EntityId>) {
    let mut own: Vec<EntityId> = vec![];
    for q in &s.sel {
        let e = q.ent().or_else(|| { let Thing::Point(p) = *q else { return None }; curve_of(sk, p).map(|c| c.0).or_else(|| handle_of(sk, p).map(|c| c.0)) });
        if let Some(e) = e && e.axis().is_none() && sk.drawn(e).is_some_and(|d| !d.help && !matches!(d.what, Entity::Dot { .. })) && !own.contains(&e) { own.push(e); }
    }
    if !own.iter().any(|&e| sk.entity(e).is_some_and(|e| e.is_curve())) { return (vec![], vec![]); }
    let smooth = |e: EntityId| sk.constraints().iter().any(|c| matches!(c.kind, ConKind::Tangent(a, b) | ConKind::Curvature(a, b) if a == e && own.contains(&b) || b == e && own.contains(&a)));
    let next = sk.entities().iter().filter(|d| !d.help && !own.contains(&d.id) && smooth(d.id)).map(|d| d.id).collect();
    (own, next)
}
/// Where the curve is and how much it bends to the left there, with the way square to it.
fn places(g: &Piece) -> Vec<(Point2, Point2, f64)> {
    (0..=FINE).filter_map(|i| {
        let t = i as f64 / FINE as f64;
        let (p, d) = g.at(t);
        let k = g.bend(t);
        Some((p, d.normalized()?.perp(), k)).filter(|_| k.is_finite())
    }).collect()
}
/// The smallest radius along a curve, if it bends at all.
pub fn tightest(g: &Piece) -> Option<f64> { let k = places(g).into_iter().map(|p| p.2.abs()).fold(0.0, f64::max); (k > 1e-6).then(|| 1.0 / k) }

pub fn draw(s: &Session, sk: &Sketch, f: &Flat, t: T, o: &mut Inks) {
    if !s.comb { return; }
    let (own, next) = meant(s, sk);
    let all: Vec<(bool, Vec<(Point2, Point2, f64)>)> = own.iter().map(|e| (true, e)).chain(next.iter().map(|e| (false, e))).filter_map(|(q, e)| Some((q, places(&sk.piece(*e)?)))).collect();
    let most = all.iter().filter(|c| c.0).flat_map(|c| &c.1).map(|p| p.2.abs()).fold(0.0, f64::max);
    if !(most > 1e-9) { return; }
    // the longest tooth is a part of how large the curve is on the screen
    let (mut a, mut b) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for (p, ..) in all.iter().filter(|c| c.0).flat_map(|c| &c.1) { for (i, v) in [p.x, p.y].into_iter().enumerate() { a[i] = a[i].min(v); b[i] = b[i].max(v); } }
    let long = (0.3 * (b[0] - a[0]).hypot(b[1] - a[1])).clamp(36.0 * f.u, 110.0 * f.u);
    for (_, l) in &all {
        // a straight one has none
        if l.iter().all(|q| q.2.abs() < 1e-9 * most) { continue; }
        let tip = |(p, n, k): &(Point2, Point2, f64)| *p - *n * (k / most).clamp(-1.5, 1.5) * long;
        let mut teeth: Vec<Vec<Pt>> = vec![];
        let mut last: Option<Point2> = None;
        for (i, q) in l.iter().enumerate() {
            if last.is_some_and(|p| p.dist(q.0) < 7.0 * f.u) && i + 1 < l.len() { continue; }
            last = Some(q.0);
            teeth.push(vec![f.px(q.0), f.px(tip(q))]);
        }
        o.line(teeth, 1.0, t.teal.fade(0.45));
        o.line(vec![l.iter().map(|q| f.px(tip(q))).collect()], 1.5, t.teal);
    }
}
