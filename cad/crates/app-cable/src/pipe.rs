//! Pipes: straight pieces along the edges of the case, with a bend or an elbow at each corner.
use crate::seek::Gate;
use crate::world::{Stand, World, boxed};
use kern_math::{Aabb3, Point3, Transform, Vec3};
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// A pipe by its corners; the first and the last one are its ends.
#[derive(Clone, Debug, PartialEq)]
pub struct Pipe { pub corners: Vec<Point3>, /** The radius of its bends, at its middle. */ pub bend: f64 }

/// One bend, as somebody at a bending machine needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bend { /** The straight piece before it. */ pub straight: f64, /** How far the pipe is turned about itself before it, in degrees, like a screw that goes the same way. */ pub turn: f64, /** In degrees. */ pub angle: f64, /** Where the bend begins, and where it ends. */ pub from: Point3, pub to: Point3 }

/// A pipe worked out.
#[derive(Clone, Debug, PartialEq)]
pub struct Bends { pub bends: Vec<Bend>, /** The straight piece after the last bend. */ pub last: f64, /** Along its middle. */ pub length: f64, /** Corners whose bends have no room: how much is missing there. */ pub tight: Vec<(usize, f64)> }

impl Pipe {
    /// Corners in a straight line are no corners.
    pub fn new(corners: &[Point3], bend: f64) -> Self {
        let mut c: Vec<Point3> = vec![];
        for p in corners {
            if c.last().is_some_and(|q| q.dist(*p) < 1e-6) { continue; }
            if let [.., a, b] = c[..] && let (Some(u), Some(v)) = ((b - a).normalized(), (*p - b).normalized()) && u.dist(v) < 1e-7 { c.pop(); }
            c.push(*p);
        }
        Self { corners: c, bend }
    }
    fn parts(&self) -> Vec<(Vec3, Vec3, f64, f64)> {
        self.corners.windows(3).map(|w| { let (u, v) = ((w[1] - w[0]).normalized().unwrap_or(Vec3::X), (w[2] - w[1]).normalized().unwrap_or(Vec3::X)); let a = u.angle(v); (u, v, a, self.bend * (0.5 * a).tan()) }).collect()
    }
    pub fn bends(&self) -> Bends {
        let (c, q) = (&self.corners, self.parts());
        let mut out = Bends { bends: vec![], last: 0.0, length: 0.0, tight: vec![] };
        let (mut before, mut side): (f64, Option<Vec3>) = (0.0, None);
        for (i, (u, v, a, cut)) in q.iter().enumerate() {
            let straight = c[i].dist(c[i + 1]) - before - cut;
            if straight < -1e-6 { out.tight.push((i + 1, -straight)); }
            let n = u.cross(*v).normalized().unwrap_or(Vec3::Z);
            let turn = side.map_or(0.0, |s| s.cross(n).dot(*u).atan2(s.dot(n)).to_degrees());
            out.bends.push(Bend { straight, turn, angle: a.to_degrees(), from: c[i + 1] - *u * *cut, to: c[i + 1] + *v * *cut });
            out.length += straight + self.bend * a;
            (before, side) = (*cut, Some(n));
        }
        let n = c.len();
        if n > 1 { out.last = c[n - 2].dist(c[n - 1]) - before; if out.last < -1e-6 { out.tight.push((n - 1, -out.last)); } out.length += out.last; }
        out
    }
    /// Along its middle, the bends in steps of at most this many degrees.
    pub fn line(&self, fine: f64) -> Vec<Point3> {
        let (c, q) = (&self.corners, self.parts());
        let mut out: Vec<Point3> = c.first().copied().into_iter().collect();
        for (i, (u, v, a, cut)) in q.iter().enumerate() {
            let from = c[i + 1] - *u * *cut;
            let Some(n) = u.cross(*v).normalized() else { out.push(c[i + 1]); continue };
            let to = n.cross(*u);
            let mid = from + to * self.bend;
            let k = (a.to_degrees() / fine).ceil().max(1.0) as usize;
            for j in 0..=k { let (s, w) = (a * j as f64 / k as f64).sin_cos(); out.push(mid - to * (self.bend * w) + *u * (self.bend * s)); }
        }
        if c.len() > 1 { out.push(c[c.len() - 1]); }
        out
    }
}

/// The six ways along the axes.
const WAYS: [Vec3; 6] = [Vec3::X, Vec3::new(-1.0, 0.0, 0.0), Vec3::Y, Vec3::new(0.0, -1.0, 0.0), Vec3::Z, Vec3::new(0.0, 0.0, -1.0)];

#[derive(PartialEq)]
struct Open { f: f64, at: (u16, u16, u16, u8) }
impl Eq for Open {}
impl PartialOrd for Open { fn partial_cmp(&self, o: &Self) -> Option<Ordering> { Some(self.cmp(o)) } }
impl Ord for Open { fn cmp(&self, o: &Self) -> Ordering { o.f.total_cmp(&self.f).then_with(|| o.at.cmp(&self.at)) } }

/// What a pipe keeps on its way.
#[derive(Clone, Copy, Debug)]
pub struct Rule { /** From its middle to the next surface. */ pub clear: f64, pub bend: f64, /** Straight between two bends, at least. */ pub between: f64 }

/// The corners of a pipe from one place to another that only goes along the axes, with few bends and short. None if there is no way.
pub fn lead(a: Gate, b: Gate, world: &World, at: &[Transform], stand: &Stand, rule: Rule) -> Option<Vec<Point3>> {
    let low = |g: &Gate| stand.nearest(g.p, rule.clear).map_or(rule.clear, |w| w.d.min(rule.clear)) - 1e-3;
    let lows = [(a.p, low(&a)), (b.p, low(&b))];
    let free = |p: Point3| { let n = lows.iter().fold(rule.clear, |n, (g, l)| n.min(l + 0.95 * p.dist(*g))); n <= 0.0 || stand.nearest(p, n).is_none_or(|w| w.d >= n - 1e-6) };
    let clear_way = |p: Point3, q: Point3| { let n = (p.dist(q) / (0.7 * rule.clear)).ceil().max(1.0) as usize; (0..=n).all(|i| free(p.lerp(q, i as f64 / n as f64))) };
    // straight out of both ends, far enough for a bend
    // it may also bend right there where the other end lies, or where that one bends
    let stub = |g: &Gate, o: &Gate| -> Vec<Point3> { match g.out {
        None => vec![g.p],
        Some(d) => {
            let least = 1.02 * rule.bend;
            let mut l: Vec<f64> = [1.02, 1.5, 2.2, 3.5].iter().map(|k| k * rule.bend).collect();
            let there = (o.p - g.p).dot(d);
            l.extend([there, 0.5 * there, there + o.out.map_or(0.0, |e| e.dot(d)) * least]);
            l.sort_by(f64::total_cmp);
            l.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
            l.into_iter().filter(|v| *v > least - 1e-9).map(|v| g.p + d * v).filter(|p| clear_way(g.p, *p)).collect()
        }
    } };
    if let (Some(d), Some(e)) = (a.out, b.out) && let Some(u) = (b.p - a.p).normalized() && u.dist(d) < 1e-6 && u.dist(-e) < 1e-6 && clear_way(a.p, b.p) { return Some(vec![a.p, b.p]); }
    let (from, to) = (stub(&a, &b), stub(&b, &a));
    let (f0, t0) = (*from.first()?, *to.first()?);
    // the planes on which it may run: those of its ends, half way, and just beside every body
    let mut lines: [Vec<f64>; 3] = std::array::from_fn(|k| { let g = |p: &Point3| [p.x, p.y, p.z][k]; let mut v: Vec<f64> = from.iter().chain(&to).map(g).collect(); v.push(0.5 * (g(&f0) + g(&t0))); v });
    let around = Aabb3::from_points([a.p, b.p]);
    let mut near: Vec<(f64, Aabb3)> = world.bodies.iter().filter_map(|q| Some(boxed(q.skin.bounds(), &q.at.then(at.get(q.group)?)))).map(|q| { let d = (q.min - around.max).max(around.min - q.max).max(Vec3::ZERO).norm(); (d, q) }).collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let off = rule.clear + 0.02;
    for (_, q) in near.iter().take(24) { for (k, (lo, hi)) in [(q.min.x, q.max.x), (q.min.y, q.max.y), (q.min.z, q.max.z)].into_iter().enumerate() { lines[k].extend([lo - off, hi + off, lo + off, hi - off]); } }
    for l in &mut lines { l.sort_by(f64::total_cmp); l.dedup_by(|a, b| (*a - *b).abs() < 1e-6); }
    // the ends have to stay exactly where they are
    let place = |c: (u16, u16, u16)| Point3::new(lines[0][c.0 as usize], lines[1][c.1 as usize], lines[2][c.2 as usize]);
    let find = |p: Point3| { let i = |k: usize, v: f64| lines[k].iter().position(|x| (x - v).abs() < 2e-6).map(|i| i as u16); Some((i(0, p.x)?, i(1, p.y)?, i(2, p.z)?)) };
    let bend = 3.0 * rule.bend;
    let mut seen: HashMap<(u16, u16, u16, u8), (f64, Option<(u16, u16, u16, u8)>)> = HashMap::new();
    let mut ways: HashMap<(u16, u16, u16, u8), bool> = HashMap::new();
    let mut open = BinaryHeap::new();
    let goals: Vec<(Point3, (u16, u16, u16))> = to.iter().filter_map(|p| Some((*p, find(*p)?))).collect();
    let rest = |p: Point3| goals.iter().map(|(g, _)| { let d = *g - p; d.x.abs() + d.y.abs() + d.z.abs() + g.dist(b.p) }).fold(f64::INFINITY, f64::min);
    let runs = |d: Option<Vec3>, w: usize| d.is_none_or(|d| d.dot(WAYS[w]) > -1e-6);
    for p in &from {
        let Some(c) = find(*p) else { continue };
        for w in 0..6 { if runs(a.out, w) { let g = a.p.dist(*p) + if a.out.is_some_and(|d| d.dist(WAYS[w]) > 1e-6) { bend } else { 0.0 }; let s = (c.0, c.1, c.2, w as u8); if seen.get(&s).is_none_or(|o| o.0 > g) { seen.insert(s, (g, None)); open.push(Open { f: g + rest(*p), at: s }); } } }
    }
    let mut looked = 0;
    while let Some(Open { f, at: s }) = open.pop() {
        let c = (s.0, s.1, s.2);
        let here = place(c);
        let g = seen[&s].0;
        if f > g + rest(here) + bend + 1e-6 { continue; }
        // `s.3` is the way it goes on from here
        if let Some((p, _)) = goals.iter().find(|q| q.1 == c) && b.out.is_none_or(|d| d.dist(-WAYS[s.3 as usize]) < 1e-6 || runs(b.out.map(|d| -d), s.3 as usize) && d.x.abs().max(d.y.abs()).max(d.z.abs()) < 1.0 - 1e-6) {
            let (mut out, mut at) = (vec![b.p, *p], s);
            while let Some(q) = seen[&at].1 { out.push(place((q.0, q.1, q.2))); at = q; }
            out.push(a.p);
            out.reverse();
            return Some(Pipe::new(&out, rule.bend).corners);
        }
        looked += 1;
        if looked > 60_000 { return None; }
        let (k, up) = (s.3 as usize / 2, s.3 % 2 == 0);
        let mut at = c;
        loop {
            let i = [&mut at.0, &mut at.1, &mut at.2].into_iter().nth(k)?;
            if up && *i as usize + 1 >= lines[k].len() || !up && *i == 0 { break; }
            let was = at;
            { let i = [&mut at.0, &mut at.1, &mut at.2].into_iter().nth(k)?; if up { *i += 1 } else { *i -= 1 } }
            let edge = if up { (was.0, was.1, was.2, k as u8) } else { (at.0, at.1, at.2, k as u8) };
            if !*ways.entry(edge).or_insert_with(|| clear_way(place(was), place(at))) { break; }
            let p = place(at);
            let long = p.dist(here);
            let goal = goals.iter().any(|q| q.1 == at);
            for w in 0..6u8 {
                let turns = w / 2 != s.3 / 2;
                if w != s.3 && !turns || !turns && !goal || turns && long < 2.0 * rule.bend + rule.between - 1e-9 { continue; }
                let g = g + long + if turns { bend } else { 0.0 };
                let n = (at.0, at.1, at.2, w);
                if seen.get(&n).is_some_and(|o| o.0 <= g + 1e-9) { continue; }
                seen.insert(n, (g, Some(s)));
                open.push(Open { f: g + rest(p), at: n });
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
    #[test]
    fn three_bends_as_on_the_machine() {
        let p = Pipe::new(&[v(0.0, 0.0, 0.0), v(50.0, 0.0, 0.0), v(100.0, 0.0, 0.0), v(100.0, 80.0, 0.0), v(100.0, 80.0, 60.0), v(130.0, 110.0, 60.0)], 20.0);
        let b = p.bends();
        // by hand: 80 + 40 + 40 - ... each quarter takes 20 off both sides
        let quarter = 20.0 * std::f64::consts::FRAC_PI_2;
        assert_eq!(b.bends.iter().map(|b| b.straight.round()).collect::<Vec<_>>(), [80.0, 40.0, 20.0]);
        assert_eq!(b.bends.iter().map(|b| b.angle.round()).collect::<Vec<_>>(), [90.0, 90.0, 90.0]);
        assert_eq!(b.bends.iter().map(|b| b.turn.round()).collect::<Vec<_>>(), [0.0, 90.0, 135.0]);
        let hand = 80.0 + 40.0 + 20.0 + (30f64 * 2f64.sqrt() - 20.0) + 3.0 * quarter;
        assert!((b.length - hand).abs() < 1e-9 && b.tight.is_empty());
        assert!((crate::chain::length(&p.line(1.0)) - hand).abs() < 0.01);
        { let t = Pipe::new(&[v(0.0, 0.0, 0.0), v(10.0, 0.0, 0.0), v(10.0, 50.0, 0.0)], 20.0).bends().tight; assert!(t.len() == 1 && t[0].0 == 1 && (t[0].1 - 10.0).abs() < 1e-9); }
    }
    #[test]
    fn along_the_axes_with_few_bends() {
        let w = World::default();
        let s = w.stand(&[], Aabb3::EMPTY);
        let r = Rule { clear: 5.0, bend: 15.0, between: 5.0 };
        let go = |p: Vec3, d: Vec3, q: Vec3, e: Vec3| lead(Gate { p, out: Some(d) }, Gate { p: q, out: Some(e) }, &w, &[], &s, r).map(|c| { let b = Pipe::new(&c, 15.0).bends(); assert!(b.tight.is_empty(), "{c:?}"); (b.bends.len(), b.length) });
        // one corner, a step, back beside itself, and straight on
        assert_eq!(go(v(0.0, 0.0, 0.0), Vec3::X, v(100.0, 80.0, 0.0), -Vec3::Y).unwrap().0, 1);
        assert_eq!(go(v(0.0, 0.0, 0.0), Vec3::X, v(100.0, 80.0, 0.0), -Vec3::X).unwrap().0, 2);
        assert_eq!(go(v(0.0, 0.0, 0.0), Vec3::X, v(0.0, 80.0, 0.0), Vec3::X).unwrap().0, 2);
        assert_eq!(go(v(0.0, 0.0, 0.0), Vec3::X, v(100.0, 0.0, 0.0), -Vec3::X), Some((0, 100.0)));
        assert_eq!(go(v(0.0, 0.0, 0.0), Vec3::Z, v(100.0, 80.0, 30.0), Vec3::Z).unwrap().0, 3);
        // up to the height of the other end is less than two bends need, but it is only one
        assert_eq!(go(v(0.0, 0.0, 0.0), Vec3::Z, v(85.0, 33.0, 20.0), -Vec3::Y).unwrap().0, 2);
    }
}
