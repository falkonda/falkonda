//! A circuit board as a solid: the board with its true outline and its holes, and a box for every part on it.
use ecad_say::say;
use super::{Made, Run};
use crate::fault::{Do, no};
use crate::shape::Shape;
use app_doc::Step;
use app_doc::circuit::{Circuit, Rim};
use app_sketch::{Piece, Point2};
use kern_math::{Frame, Vec3};

/// The lines of the outline are counted from 1, those of each hole from the next hundred thousand on. Screw holes have the number of their hole.
const LOOP: u32 = 100_000;
const PEGS: u32 = 50_000_000;

pub(super) fn pieces(r: &Rim, from: u32) -> Vec<(u32, Piece)> {
    let p = |i: usize| { let q = r.at[i % r.at.len()]; Point2::new(q[0], q[1]) };
    if let [a, b] = r.at[..] && a[2].abs() == 1.0 && a[2] == b[2] { let (a, b) = (p(0), p(1)); return vec![(from, Piece::circle(a.lerp(b, 0.5), a.dist(b) / 2.0))]; }
    (0..r.at.len()).filter(|i| p(*i).dist(p(i + 1)) > 1e-6).map(|i| {
        (from + i as u32, bow(p(i), p(i + 1), r.at[i][2]))
    }).collect()
}
/// A line, or an arc where `k` is not zero: the tangent of a quarter of the angle it turns by, above zero to the left.
pub(super) fn bow(a: Point2, b: Point2, k: f64) -> Piece {
    if k == 0.0 { return Piece::Line { a, b }; }
    // the middle lies beside the middle of the straight way, the farther the less it turns
    let (d, half) = (b - a, 2.0 * k.atan());
    let c = a + d * 0.5 + d.perp() * (0.5 / half.tan());
    Piece::Arc { a, b, c, r: c.dist(a), left: k > 0.0, full: false }
}
/// The same line the way round that is wanted: the kernel takes what is round about to the left, and holes to the right.
pub(super) fn round(l: Vec<(u32, Piece)>, left: bool) -> Vec<(u32, Piece)> {
    // twice the area, with the round ends of the arcs
    let area: f64 = l.iter().map(|(_, p)| match *p {
        Piece::Line { a, b } => a.cross(b),
        Piece::Arc { r, left, full: true, .. } => std::f64::consts::TAU * r * r * if left { 1.0 } else { -1.0 },
        Piece::Arc { a, b, c, r, left, .. } => {
            let (p, q) = (a - c, b - c);
            let w = p.cross(q).atan2(p.dot(q));
            let w = match (left, w < 0.0) { (true, true) => w + std::f64::consts::TAU, (false, false) => w - std::f64::consts::TAU, _ => w };
            c.cross(b - a) + r * r * w
        }
        Piece::Free(_) => p.trace(0.0, 1.0).windows(2).map(|w| w[0].cross(w[1])).sum(),
    }).sum();
    if (area > 0.0) == left { return l; }
    l.into_iter().rev().map(|(n, p)| (n, p.flip())).collect()
}
/// How far a point is from the nearest corner or side, roughly for arcs, and whether it is inside.
fn stands(r: &Rim, x: f64, y: f64) -> (f64, bool) {
    // arcs in short sides
    let mut row: Vec<[f64; 2]> = vec![];
    for (_, p) in pieces(r, 0) {
        match p {
            Piece::Free(_) => { let l = p.trace(0.0, 1.0); row.extend(l[..l.len() - 1].iter().map(|q| [q.x, q.y])); }
            Piece::Line { a, .. } => row.push([a.x, a.y]),
            Piece::Arc { a, b, c, r, left, full } => {
                let (from, to) = ((a.y - c.y).atan2(a.x - c.x), (b.y - c.y).atan2(b.x - c.x));
                let turn = std::f64::consts::TAU;
                let all = if full { turn } else { let d = (to - from).rem_euclid(turn); if left { d } else { d - turn } };
                row.extend((0..24).map(|i| { let w = from + all * f64::from(i) / 24.0; [c.x + r * w.cos(), c.y + r * w.sin()] }));
            }
        }
    }
    let (mut near, mut inside) = (f64::MAX, false);
    for i in 0..row.len() {
        let (a, b) = (row[i], row[(i + 1) % row.len()]);
        let d = [b[0] - a[0], b[1] - a[1]];
        let t = (((x - a[0]) * d[0] + (y - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-300)).clamp(0.0, 1.0);
        near = near.min((x - a[0] - d[0] * t).hypot(y - a[1] - d[1] * t));
        if (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]) { inside = !inside; }
    }
    (near, inside)
}

/// The flat shape of the board. A screw hole that the outline already has is not cut twice.
fn plate(c: &Circuit) -> Shape {
    let b = &c.board;
    let mut s = match c.rims.split_first() {
        Some((o, l)) => Shape { outer: round(pieces(o, 1), true), holes: l.iter().enumerate().map(|(i, r)| round(pieces(r, LOOP * (i as u32 + 1)), false)).collect() },
        None => Shape::rect(Point2::ZERO, b.w, b.d, b.r),
    };
    for p in &b.pegs {
        let r = p.d / 2.0;
        let clear = match c.rims.split_first() { Some((o, l)) => { let (d, inside) = stands(o, p.x, p.y); inside && d > r + 0.05 && l.iter().all(|h| { let (d, inside) = stands(h, p.x, p.y); !inside && d > r + 0.05 }) } None => p.x.abs() + r < b.w / 2.0 - 0.05 && p.y.abs() + r < b.d / 2.0 - 0.05 };
        if clear && r > 0.05 { s.holes.push(round(vec![(PEGS + p.no, Piece::circle(Point2::new(p.x, p.y), r))], false)); }
    }
    s
}

impl Run<'_> {
    pub(super) fn circuit(&mut self, s: &Step, c: &Circuit) -> Do<()> {
        let b = &c.board;
        if b.w < 0.1 || b.d < 0.1 || b.t < 0.01 { return no(say!("There is nothing on this board")); }
        let mut all: Vec<Made> = vec![self.bar(s, 0, Frame::WORLD, &plate(c), -b.t, 0.0)?];
        for q in c.blocks() {
            let [x, y] = [0, 1].map(|i| (q.lo[i] + q.hi[i]) / 2.0);
            let low = q.hi[2] <= 0.0;
            let f = Frame::WORLD.with_origin(Vec3::new(0.0, 0.0, q.lo[2]));
            all.push(self.bar(s, 2 * b.things[q.thing].no + 2 + u32::from(low), f, &Shape::rect(Point2::new(x, y), q.hi[0] - q.lo[0], q.hi[1] - q.lo[1], 0.0), 0.0, q.hi[2] - q.lo[2])?);
        }
        self.settle(s.id, vec![], all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_doc::case::{Board, Peg};
    use std::sync::Arc;
    #[test]
    fn a_screw_hole_is_cut_once() {
        let hole = |x: f64| Rim { at: vec![[x + 1.6, 0.0, -1.0], [x - 1.6, 0.0, -1.0]] };
        let o = Rim { at: vec![[-20.0, -10.0, 0.0], [20.0, -10.0, 1.0], [20.0, 10.0, 0.0], [-20.0, 10.0, 0.0]] };
        let peg = |no, x| Peg { no, x, ..Peg::default() };
        let c = Circuit { board: Arc::new(Board { w: 50.0, d: 20.0, pegs: vec![peg(1, 0.0), peg(2, 10.0), peg(3, 29.5), peg(4, 24.0)], ..Board::default() }), rims: vec![o, hole(0.0)] };
        let s = plate(&c);
        assert_eq!(s.holes.len(), 3, "{:?}", s.holes);
        assert!(matches!(s.outer[1].1, Piece::Arc { r, c, left: true, .. } if (r - 10.0).abs() < 1e-9 && c.dist(Point2::new(20.0, 0.0)) < 1e-9), "{:?}", s.outer[1]);
    }
}
