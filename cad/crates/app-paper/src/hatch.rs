//! Hatching: lines at one angle and one distance inside of closed lines. What lies inside of a hole stays free, and what lies inside
//! of an island in that hole does not.

use crate::see::Patch;
use crate::trace::{Rect, Trace};
use kern_math::Vec2;

/// How bodies that touch are told apart: angle in degrees and distance on the paper.
const WAYS: [(f64, f64); 6] = [(45.0, 2.5), (135.0, 2.5), (45.0, 1.6), (135.0, 1.6), (45.0, 3.6), (135.0, 3.6)];
/// Thinner than this on the paper, and what is cut is filled.
const THIN: f64 = 0.8;

/// Where rows of a hatching at an angle lie: on numbers `shift + k * gap` across it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Way { pub turn: f64, pub gap: f64, pub shift: f64 }

/// The lines of a hatching that may meet the box `on`. A place on two loops counts as twice inside, so the order and the sense of the
/// loops do not matter.
pub(crate) fn rows(loops: &[Vec<Trace>], way: Way, tol: f64, on: &Rect) -> Vec<(Vec2, Vec2)> {
    if !(way.gap > 0.0) || !(way.turn + way.shift).is_finite() { return vec![]; }
    let d = Vec2::new(way.turn.cos(), way.turn.sin());
    let n = d.perp();
    let (lo, hi) = [on.min, on.max, Vec2::new(on.min.x, on.max.y), Vec2::new(on.max.x, on.min.y)].map(|p| (p.dot(n) - way.shift) / way.gap).into_iter().fold((f64::INFINITY, f64::NEG_INFINITY), |a, y| (a.0.min(y), a.1.max(y)));
    let mut hits: Vec<(i64, f64)> = vec![];
    for t in loops.iter().flatten() {
        let p = t.points(tol);
        for w in p.windows(2) {
            let (a, b) = if w[0].dot(n) <= w[1].dot(n) { (w[0], w[1]) } else { (w[1], w[0]) };
            let (y0, y1) = ((a.dot(n) - way.shift) / way.gap, (b.dot(n) - way.shift) / way.gap);
            if !(y1 > y0) || !(y1 - y0).is_finite() { continue; }
            // the lower end belongs to a piece and the upper one to the next: a corner is never counted twice
            let mut k = y0.max(lo).ceil() as i64;
            while (k as f64) < y1.min(hi) { hits.push((k, a.lerp(b, (k as f64 - y0) / (y1 - y0)).dot(d))); k += 1; if hits.len() > 400_000 { return vec![]; } }
        }
    }
    hits.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut out = vec![];
    let mut i = 0;
    while i + 1 < hits.len() {
        if hits[i].0 != hits[i + 1].0 { i += 1; continue; }
        let y = n * (way.shift + hits[i].0 as f64 * way.gap);
        if hits[i + 1].1 > hits[i].1 { out.push((y + d * hits[i].1, y + d * hits[i + 1].1)); }
        i += 2;
    }
    out
}

/// The piece of a line between two places along a direction.
fn between((a, b): (Vec2, Vec2), d: Vec2, from: f64, to: f64) -> Option<(Vec2, Vec2)> {
    let (x, y) = (a.dot(d), b.dot(d));
    if (y - x).abs() < 1e-12 { return (x >= from && x < to).then_some((a, b)); }
    let (s, t) = ((from - x) / (y - x), (to - x) / (y - x));
    let (s, t) = (s.min(t).max(0.0), s.max(t).min(1.0));
    (t > s).then(|| (a.lerp(b, s), a.lerp(b, t)))
}

/// Rows without what other rows of the same way cover.
fn without(l: Vec<(Vec2, Vec2)>, over: &[(Vec2, Vec2)], way: Way) -> Vec<(Vec2, Vec2)> {
    if over.is_empty() { return l; }
    let d = Vec2::new(way.turn.cos(), way.turn.sin());
    let row = |p: Vec2| ((p.dot(d.perp()) - way.shift) / way.gap).round() as i64;
    let mut by: std::collections::HashMap<i64, Vec<(f64, f64)>> = std::collections::HashMap::new();
    for (a, b) in over { by.entry(row(*a)).or_default().push((a.dot(d), b.dot(d))); }
    let mut out = vec![];
    for (a, b) in l {
        let mut left = vec![(a.dot(d), b.dot(d))];
        for (x, y) in by.get(&row(a)).into_iter().flatten() { left = left.into_iter().flat_map(|(p, q)| [(p, q.min(*x)), (p.max(*y), q)]).filter(|(p, q)| q - p > 1e-9).collect(); }
        out.extend(left.into_iter().map(|(p, q)| (a + d * (p - a.dot(d)), a + d * (q - a.dot(d)))));
    }
    out
}

/// The hatching of one cut, in the millimetres of the view. `no` counts the bodies that are cut, `step` the pieces of a stepped section:
/// there the lines go on, but half a row further. Only what may meet the box `on` is made.
pub(crate) fn hatch(p: &Patch, no: usize, step: usize, scale: f64, pen: f64, on: &Rect) -> Vec<(Vec2, Vec2)> {
    let tol = 0.005 / scale;
    let (area, round) = (p.loops.iter().map(|l| crate::trace::area(l)).sum::<f64>().abs(), p.loops.iter().flatten().map(|t| t.len()).sum::<f64>());
    let thin = round > 0.0 && 2.0 * area / round * scale < THIN;
    let (mut turn, gap) = WAYS[no % WAYS.len()];
    let gap = if thin { 0.8 * pen } else { gap };
    // lines that run along the border cannot be told from it
    let mut sides: Vec<(f64, f64)> = vec![];
    for t in p.loops.iter().flatten() { if let Trace::Line { a, b } = t { sides.push(((*b - *a).y.atan2((*b - *a).x).to_degrees(), a.dist(*b))); } }
    let along = |turn: f64| sides.iter().filter(|(w, _)| { let x = (w - turn).rem_euclid(180.0); x.min(180.0 - x) < 10.0 }).map(|s| s.1).sum::<f64>();
    let most = round * 0.12;
    if along(turn) > most && let Some(t) = [-15.0, 15.0, -30.0, 30.0].into_iter().map(|d| turn + d).find(|t| along(*t) <= most) { turn = t; }
    let way = Way { turn: turn.to_radians(), gap: gap / scale, shift: if step % 2 == 1 { 0.5 * gap / scale } else { 0.0 } };
    let mut l = rows(&p.loops, way, tol, on);
    for o in &p.over { l = without(l, &rows(o, way, tol, on), way); }
    match p.part { None => l, Some((d, from, to)) => l.into_iter().filter_map(|x| between(x, d, from, to)).collect() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    const ALL: Rect = Rect { min: Vec2::new(-1e3, -1e3), max: Vec2::new(1e3, 1e3) };
    fn covered(loops: &[Vec<Trace>], turn: f64) -> f64 { let gap = 0.01; rows(loops, Way { turn, gap, shift: 0.0037 }, 1e-5, &ALL).iter().map(|(a, b)| a.dist(*b) * gap).sum() }
    fn square(x: f64, y: f64, a: f64) -> Vec<Trace> { let p = [(0.0, 0.0), (a, 0.0), (a, a), (0.0, a)].map(|(u, v)| Vec2::new(x + u, y + v)); (0..4).map(|i| Trace::line(p[i], p[(i + 1) % 4])).collect() }

    #[test]
    fn it_covers_what_is_cut_and_nothing_else() {
        let ring = |r: f64| vec![Trace::circle(Vec2::new(5.0, 5.0), r)];
        for turn in [0.0, 0.3, PI / 4.0, PI / 2.0, 2.0] {
            assert!((covered(&[square(0.0, 0.0, 10.0)], turn) - 100.0).abs() < 0.05);
            // a hole, and an island in it
            let l = [square(0.0, 0.0, 10.0), ring(4.0), ring(2.0)];
            let (got, want) = (covered(&l, turn), 100.0 - 16.0 * PI + 4.0 * PI);
            assert!((got - want).abs() < 0.05, "{turn}: {got} {want}");
        }
    }

    #[test]
    fn corners_are_not_counted_twice() {
        // rows go exactly through the corners
        let l = rows(&[square(0.0, 0.0, 10.0)], Way { turn: PI / 4.0, gap: 0.5f64.sqrt(), shift: 0.0 }, 0.01, &ALL);
        assert!((l.iter().map(|(a, b)| a.dist(*b)).sum::<f64>() * 0.5f64.sqrt() - 100.0).abs() < 1.0);
        for (a, b) in &l { for p in [a, b] { assert!(p.x > -1e-9 && p.x < 10.0 + 1e-9 && p.y > -1e-9 && p.y < 10.0 + 1e-9); } }
        let flat = rows(&[square(0.0, 0.0, 10.0)], Way { turn: 0.0, gap: 2.5, shift: 0.0 }, 0.01, &ALL);
        assert!(flat.len() == 4 && flat.iter().all(|(a, b)| (a.dist(*b) - 10.0).abs() < 1e-9), "{flat:?}");
    }

    #[test]
    fn it_turns_away_from_the_border() {
        let p = [(0.0, 0.0), (30.0, 30.0), (27.0, 33.0), (-3.0, 3.0)].map(|(x, y)| Vec2::new(x, y));
        let p = Patch { body: 0, loops: vec![(0..4).map(|i| Trace::line(p[i], p[(i + 1) % 4])).collect()], part: None, over: vec![] };
        let (a, b) = hatch(&p, 0, 0, 1.0, 0.25, &ALL)[3];
        let turn = (b - a).y.atan2((b - a).x).to_degrees();
        assert!((turn - 30.0).abs() < 1e-6, "{turn}");
    }

    #[test]
    fn what_is_very_thin_is_filled() {
        let p = Patch { body: 0, loops: vec![vec![Trace::circle(Vec2::ZERO, 20.0)], vec![Trace::circle(Vec2::ZERO, 19.7).reversed()]], part: None, over: vec![] };
        let l = hatch(&p, 0, 0, 1.0, 0.25, &ALL);
        assert!((l.iter().map(|(a, b)| a.dist(*b)).sum::<f64>() * 0.2 - PI * (400.0 - 19.7 * 19.7)).abs() < 1.5);
        assert!(hatch(&Patch { body: 0, loops: vec![], part: None, over: vec![] }, 0, 0, 1.0, 0.25, &ALL).is_empty());
    }

    #[test]
    fn only_rows_near_the_paper_are_made() {
        // a square of ten kilometres, of which one sees a window
        let on = Rect::new(4e6, 5e6, 300.0, 200.0);
        let l = rows(&[square(0.0, 0.0, 1e7)], Way { turn: PI / 4.0, gap: 2.5, shift: 0.0 }, 0.01, &on);
        assert!(l.len() > 130 && l.len() < 150, "{}", l.len());
        let inside: f64 = l.iter().flat_map(|(a, b)| Trace::line(*a, *b).inside(&on)).map(|t| t.len()).sum();
        assert!((inside * 2.5 - 60_000.0).abs() < 600.0, "{inside}");
    }

    #[test]
    fn a_screw_covers_the_hatching_around_it() {
        let gap = 0.01;
        let way = Way { turn: 0.7, gap, shift: 0.0037 };
        let l = without(rows(&[square(0.0, 0.0, 10.0)], way, 1e-5, &ALL), &rows(&[square(4.0, 5.0, 3.0), square(20.0, 0.0, 5.0)], way, 1e-5, &ALL), way);
        let is: f64 = l.iter().map(|(a, b)| a.dist(*b) * gap).sum();
        assert!((is - 91.0).abs() < 0.05, "{is}");
        for (a, b) in l { let m = (a + b) * 0.5; assert!(!(m.x > 4.0 && m.x < 7.0 && m.y > 5.0 && m.y < 8.0)); }
    }
}
