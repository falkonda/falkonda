//! What a rib needs of its lines: open ends that run on until they meet the part, and the area on one side of them.
use crate::geom::Piece;
use crate::{Point2, Region, Regions};

/// Lines whose open ends run on straight by `more`. An end that touches another line stays where it is.
pub fn run_on(lines: &[(u32, Piece)], more: f64) -> Vec<(u32, Piece)> {
    let size = lines.iter().map(|l| l.1.bounds()).reduce(|(a, b), (c, d)| (a.min(c), b.max(d))).map_or(1.0, |(a, b)| a.dist(b)).max(1.0);
    let mut out = lines.to_vec();
    for (i, (n, p)) in lines.iter().enumerate().filter(|l| !l.1.1.is_full()) {
        for last in [false, true] {
            let (at, way) = if last { (p.end(), p.at(1.0).1) } else { (p.start(), -p.at(0.0).1) };
            let own = p.start().dist(p.end()) < 1e-6 * size;
            if own || lines.iter().enumerate().any(|(k, l)| k != i && l.1.distance(at) < 1e-6 * size) { continue; }
            let far = at + way * more;
            match &mut out[i].1 {
                Piece::Line { a, b } => if last { *b = far } else { *a = far },
                // a bend goes on along its tangent
                _ => out.push((*n, if last { Piece::Line { a: at, b: far } } else { Piece::Line { a: far, b: at } })),
            }
        }
    }
    out
}

/// Places close beside the lines, to tell which of the areas next to them are meant.
pub fn beside(lines: &[(u32, Piece)], left: bool, off: f64) -> Vec<Point2> {
    const MANY: usize = 24;
    lines.iter().flat_map(|(_, p)| (0..MANY).map(move |i| { let (q, u) = p.at((i as f64 + 0.5) / MANY as f64); q + u.perp() * if left { off } else { -off } })).collect()
}

/// The area to one side of lines, the way each of them runs, as far as a circle around all of it. The circle has the number 0.
pub fn next_to(lines: &[(u32, Piece)], left: bool, centre: Point2, r: f64) -> Option<Vec<Region>> {
    let mut all = run_on(lines, 4.0 * r);
    if all.iter().any(|l| l.1.is_full()) && all.len() == 1 { return None; }
    all.push((0, Piece::circle(centre, r)));
    let net = Regions::between(all);
    let hit: Vec<usize> = beside(lines, left, 1e-5 * r).into_iter().filter_map(|p| net.at(p)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    (!hit.is_empty()).then(|| net.merge(&hit))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;
    fn p(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
    fn line(n: u32, a: Point2, b: Point2) -> (u32, Piece) { (n, Piece::Line { a, b }) }
    fn size(l: Option<Vec<Region>>) -> f64 { l.unwrap().iter().map(|r| r.area).sum() }

    #[test]
    fn open_ends_run_on_and_others_stay() {
        let l = run_on(&[line(5, p(0., 0.), p(10., 0.)), line(6, p(10., 0.), p(10., 10.)), line(7, p(5., 0.), p(5., 3.))], 4.0);
        assert_eq!(l, [line(5, p(-4., 0.), p(10., 0.)), line(6, p(10., 0.), p(10., 14.)), line(7, p(5., 0.), p(5., 7.))]);
        // an arc goes on along its tangent
        let l = run_on(&[(5, Piece::Arc { a: p(10., 0.), b: p(0., 10.), c: p(0., 0.), r: 10.0, left: true, full: false })], 4.0);
        assert!(l.len() == 3 && l[1].1.start().dist(p(10., -4.)) < 1e-12 && l[2].1.end().dist(p(-4., 10.)) < 1e-12, "{l:?}");
    }
    #[test]
    fn half_of_everything() {
        let one = [line(5, p(-1., 0.), p(1., 0.))];
        for left in [false, true] { let l = next_to(&one, left, p(0., 0.), 10.0); assert!((size(l.clone()) - 50.0 * PI).abs() < 1e-9); assert_eq!(l.unwrap()[0].contains(p(0., 1.)), left); }
        // a corner: a quarter on the inside, three on the other
        let bent = [line(5, p(5., 0.), p(0., 0.)), line(6, p(0., 0.), p(0., 5.))];
        assert!((size(next_to(&bent, false, p(0., 0.), 10.0)) - 25.0 * PI).abs() < 1e-9);
        assert!((size(next_to(&bent, true, p(0., 0.), 10.0)) - 75.0 * PI).abs() < 1e-9);
    }
}
