//! Equations about free curves. They speak about all points of a curve, so they have as many slots as it takes.
//!
//! The place on a curve that counts, like the one nearest to a point, is no unknown of its own: it is found again whenever the
//! equation is looked at. Because it is the best one there, it does not matter to the slopes that it wanders.

use crate::curve::{Curve, Recipe};
use crate::equations::NONE;
use crate::geom::wrap;
use kern_math::{Point2, Vec2};

/// A free curve among the things of a system.
#[derive(Clone, Debug)]
pub struct Bow {
    pub recipe: Recipe,
    /// The points that make it, then the ends of a part of an ellipse or of a copy, and what these are level with.
    pub pts: Vec<u32>,
    pub own: usize,
    pub ends: Option<[u32; 2]>,
    /// For a copy at a distance the unknown that says how far to the left of this curve it runs, else [`NONE`].
    pub r: u32,
}

/// Where on a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    /// At this point of its own.
    Own(usize),
    /// Nearest to the point `p` of the sketch, which lies on it.
    At(u32),
}

/// A direction: along two points and turned by an angle, or along a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dir { Line([u32; 2]), Curve(u32, Spot) }

/// How much something bends to the left at a place: a line not at all, a round thing by its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arch { Flat, Round(u32), Curve(u32, Spot) }

/// What an equation about curves asks for.
#[derive(Clone, Copy, Debug)]
pub enum Wish {
    /// `side · (how far p is left of the curve) = v`
    Gap { curve: u32, p: u32, side: f64, v: f64 },
    /// A circle touches the curve: where the line to its centre stands square on it, that is as long as the radius `r`.
    Round { curve: u32, c: u32, r: u32 },
    /// A line touches the curve.
    Line { curve: u32, l: [u32; 2] },
    /// Two curves touch each other.
    Both { a: u32, b: u32 },
    /// The angle from one direction to the other is `w`. It counts times a length.
    Aim { a: Dir, b: Dir, w: f64, reach: f64 },
    /// One bends as much as the other, which goes the same way (`side` 1) or comes towards it (-1). It counts times a length twice.
    Bend { a: Arch, b: Arch, side: f64, reach: f64 },
    /// The end `p` of a copy lies straight beside `e`, counted along x or y. `tip`: that is the beginning of the base or its end.
    Level { curve: u32, e: u32, p: u32, y: bool, tip: Option<bool> },
}

/// One such equation with its unknowns and slopes.
#[derive(Clone, Debug)]
pub struct Wide {
    wish: Wish,
    pub of: Vec<u32>,
    pub g: Vec<f64>,
    /// Where on each of the two curves it was last.
    t: [f64; 2],
    /// How big the curve was at first. It turns angles into mm.
    big: f64,
    fresh: bool,
}

/// A curve as it lies now.
struct Now { p: Vec<Point2>, c: Curve, /** How far to its left the real one runs. */ r: f64 }
impl Now {
    /// The place that belongs to `t`, on a copy beside it.
    fn at(&self, t: f64) -> Point2 { if self.r == 0.0 { self.c.at(t) } else { self.c.at(t) + self.c.way(t).perp() * self.r } }
}

/// A number to divide by.
fn or1(v: f64) -> f64 { if v.abs() > 1e-9 { v } else { 1.0 } }
/// Whether a nearest place can move: at an end it stays.
fn roams(c: &Curve, t: f64) -> bool { let [lo, hi] = c.domain(); c.round().is_some() || t > lo && t < hi }
fn at(x: &[f64], p: u32) -> Point2 { Point2::new(x[2 * p as usize], x[2 * p as usize + 1]) }

impl Bow {
    fn now(&self, x: &[f64]) -> Now { let p: Vec<Point2> = self.pts[..self.own].iter().map(|&p| at(x, p)).collect(); Now { c: self.recipe.curve(&p), p, r: if self.r == NONE { 0.0 } else { x[self.r as usize] } } }
    /// Whether it runs through the point with this place in its list.
    pub fn through(&self, i: usize) -> bool { if self.r == NONE { i >= self.own || self.recipe.runs_through(i, self.own) } else { self.ends.is_some() && (self.own..self.own + 2).contains(&i) } }
}

/// How the slopes of a wide equation are added up.
struct Sum<'a> { of: &'a [u32], g: &'a mut [f64] }
impl Sum<'_> {
    fn point(&mut self, p: u32, v: Vec2) {
        let Some(i) = self.of.iter().position(|&o| o == 2 * p) else { return };
        self.g[i] += v.x;
        self.g[i + 1] += v.y;
    }
    fn curve(&mut self, b: &Bow, n: &Now, t: f64, w: [Vec2; 3]) {
        let mut out = vec![Vec2::ZERO; n.p.len()];
        b.recipe.pull(&n.p, t, w, &mut out);
        for (&p, v) in b.pts.iter().zip(out) { self.point(p, v); }
    }
    fn radius(&mut self, r: u32, v: f64) { if r != NONE && let Some(i) = self.of.iter().position(|&o| o == r) { self.g[i] += v; } }
    /// The place at `t` on the curve, or on the copy beside it, counts as much as `w`.
    fn place(&mut self, b: &Bow, n: &Now, t: f64, w: Vec2) {
        let (u, v) = (n.c.way(t), n.c.eval(t)[1].norm());
        let turn = if n.r != 0.0 && v > 0.0 { u.perp() * (-w.dot(u) * n.r / v) } else { Vec2::ZERO };
        self.curve(b, n, t, [w, turn, Vec2::ZERO]);
        self.radius(b.r, w.dot(u.perp()));
    }
}

/// Newton for `f(t) = 0` between the ends of a curve, or round a closed one. `None` if it goes nowhere.
fn root(c: &Curve, mut t: f64, f: impl Fn(f64) -> (f64, f64)) -> Option<f64> {
    let [a, b] = c.domain();
    let w = b - a;
    for _ in 0..60 {
        let (v, d) = f(t);
        if !(d.abs() > 0.0) { return if v == 0.0 { Some(t) } else { None }; }
        let step = (v / d).clamp(-0.1 * w, 0.1 * w);
        let n = if c.round().is_some() { c.into(t - step) } else { (t - step).clamp(a, b) };
        if step.abs() <= 1e-14 * w { return Some(n); }
        if n == t { return None; } // it would have to go on beyond the end
        t = n;
    }
    let (v, d) = f(t);
    ((v / d).abs() < 1e-9 * w).then_some(t)
}

/// All `t` where `f` changes its sign or nearly does, to begin from.
fn starts(c: &Curve, f: impl Fn(f64) -> f64) -> Vec<f64> {
    let mut out = vec![];
    let mut last: Option<(f64, f64)> = None;
    for g in c.beads() {
        for k in 0..=4 {
            let t = g.t[0] + (g.t[1] - g.t[0]) * (f64::from(k) / 4.0);
            let v = f(t);
            if let Some((s, u)) = last && (u > 0.0) != (v > 0.0) { out.push(s + (t - s) * (u / (u - v)).clamp(0.0, 1.0)); }
            last = Some((t, v));
        }
    }
    out
}

impl Wide {
    pub fn new(wish: Wish, bows: &[Bow]) -> Self {
        let mut pts: Vec<u32> = vec![];
        let mut more = |l: &[u32]| for &p in l { if !pts.contains(&p) { pts.push(p); } };
        let mut radius: Vec<u32> = vec![];
        let mut own = |i: u32| { let b = &bows[i as usize]; more(&b.pts[..b.own]); if b.r != NONE && !radius.contains(&b.r) { radius.push(b.r); } };
        match wish {
            Wish::Gap { curve, p, .. } => { own(curve); more(&[p]); }
            Wish::Round { curve, c, r } => { own(curve); more(&[c]); radius.push(r); }
            Wish::Line { curve, l } => { own(curve); more(&l); }
            Wish::Both { a, b } => { own(a); own(b); }
            Wish::Aim { a, b, .. } => for d in [a, b] { match d { Dir::Line(l) => more(&l), Dir::Curve(i, s) => { let b = &bows[i as usize]; more(&b.pts[..b.own]); if b.r != NONE { radius.push(b.r); } if let Spot::At(p) = s { more(&[p]); } } } },
            Wish::Bend { a, b, .. } => {
                for d in [a, b] { if let Arch::Curve(i, _) = d { own(i); } }
                for d in [a, b] { match d { Arch::Curve(_, Spot::At(p)) => more(&[p]), Arch::Round(r) if !radius.contains(&r) => radius.push(r), _ => {} } }
            }
            Wish::Level { curve, e, p, .. } => { own(curve); more(&[e, p]); }
        }
        let mut of: Vec<u32> = pts.iter().flat_map(|&p| [2 * p, 2 * p + 1]).collect();
        of.extend(radius);
        Self { g: vec![0.0; of.len()], of, wish, t: [0.0; 2], big: 0.0, fresh: true }
    }

    /// Next time it looks for its place all over the curve, not only near the last one.
    pub fn afresh(&mut self) { self.fresh = true; }

    /// How far it is off at `x`, in mm, and with `slopes` how that changes with each unknown. NaN where there is no answer near.
    pub fn look(&mut self, bows: &[Bow], x: &[f64], slopes: bool) -> f64 {
        self.g.fill(0.0);
        let fresh = std::mem::take(&mut self.fresh);
        let mut sum = Sum { of: &self.of, g: &mut self.g };
        match self.wish {
            Wish::Gap { curve, p, side, v } => {
                let b = &bows[curve as usize];
                let (n, q) = (b.now(x), at(x, p));
                let c = &n.c;
                let [lo, hi] = c.domain();
                let t = if fresh { c.nearest(q, lo, hi) } else { root(c, self.t[0], |t| { let [s, d, e] = c.eval(t); let g = (s - q).dot(d); (g, (d.norm2() + (s - q).dot(e)).max(0.1 * d.norm2())) }).unwrap_or_else(|| c.nearest(q, lo, hi)) };
                self.t[0] = t;
                let s = c.at(t);
                let u = c.way(t);
                sum.radius(b.r, -side);
                let (m, l) = (u.perp(), (q - s).dot(u));
                // beyond an end it goes straight on
                let over = c.round().is_none() && (t <= lo && l < 0.0 || t >= hi && l > 0.0);
                if slopes {
                    sum.point(p, m * side);
                    let speed = c.eval(t)[1].norm();
                    let turn = if over && speed > 0.0 { m * (-side * l / speed) } else { Vec2::ZERO };
                    sum.curve(b, &n, t, [m * -side, turn, Vec2::ZERO]);
                }
                side * ((q - s).dot(m) - n.r) - v
            }
            Wish::Round { curve, c: o, r } => {
                let b = &bows[curve as usize];
                let (n, q, r0) = (b.now(x), at(x, o), x[r as usize]);
                let c = &n.c;
                let f = |t: f64| { let [s, d, e] = c.eval(t); ((s - q).dot(d), d.norm2() + (s - q).dot(e)) };
                let off = |t: f64| n.at(t).dist(q) - r0;
                if fresh { self.big = c.reach(); }
                let all = || starts(c, |t| f(t).0).into_iter().filter_map(|t| root(c, t, f)).min_by(|a, b| off(*a).abs().total_cmp(&off(*b).abs()));
                let t = if fresh { all() } else { root(c, self.t[0], f).or_else(all) };
                let missing = t.is_none();
                let t = t.unwrap_or_else(|| { let [lo, hi] = c.domain(); c.nearest(q, lo, hi) });
                self.t[0] = t;
                let (s, v) = (n.at(t), c.eval(t)[1]);
                let u = (s - q).normalized().unwrap_or(Vec2::new(1.0, 0.0));
                // nowhere does it stand square: then the nearest end has to turn as well
                let way = c.way(t);
                let k = if missing { 0.3 * self.big * if (off(t) < 0.0) == (way.dot(u) < 0.0) { 1.0 } else { -1.0 } } else { 0.0 };
                if slopes {
                    let (far, side) = ((s - q).norm().max(1e-9), way.perp());
                    let w = u + (way - u * way.dot(u)) * (k / far);
                    sum.place(b, &n, t, w);
                    if k != 0.0 { sum.curve(b, &n, t, [Vec2::ZERO, side * (k * side.dot(u) / v.norm().max(1e-9)), Vec2::ZERO]); }
                    sum.point(o, -w);
                    sum.radius(r, -1.0);
                }
                off(t) + k * way.dot(u)
            }
            Wish::Line { curve, l: [a, e] } => {
                let b = &bows[curve as usize];
                let (n, p, q) = (b.now(x), at(x, a), at(x, e));
                let c = &n.c;
                let l = p.dist(q);
                if fresh { self.big = c.reach(); }
                if !(l > 1e-12) { return 0.0; }
                let (u, m) = ((q - p) / l, ((q - p) / l).perp());
                let f = |t: f64| { let [_, d, e] = c.eval(t); (d.dot(m), e.dot(m)) };
                let off = |t: f64| (n.at(t) - p).dot(m);
                let best = |l: Vec<f64>| l.into_iter().min_by(|a, b| off(*a).abs().total_cmp(&off(*b).abs()));
                let all = || best(starts(c, |t| f(t).0).into_iter().filter_map(|t| root(c, t, f)).collect());
                let t = if fresh { all() } else { root(c, self.t[0], f).or_else(all) };
                let (t, missing) = match t {
                    Some(t) => (t, None),
                    // nowhere does it run along the line: the end that comes nearest to that has to turn as well
                    None => {
                        let slant = |t: f64| { let w = c.way(t); let s = w.dot(u).signum(); (w * s).cross(u).atan2((w * s).dot(u)) };
                        let [lo, hi] = c.domain();
                        let t = if slant(lo).abs() <= slant(hi).abs() { lo } else { hi };
                        (t, Some(slant(t)))
                    }
                };
                self.t[0] = t;
                let s = n.at(t);
                let d = off(t);
                let mut w = Vec2::ZERO;
                let mut turn = 0.0; // how fast the line itself turning counts, on top
                if let Some(z) = missing {
                    // counted as far as the curve is big, on the side it is off to already
                    let k = 0.3 * self.big * if d < 0.0 { -z.signum() } else { z.signum() };
                    let v = c.eval(t)[1];
                    w = v.perp() * (-k / v.norm2());
                    turn = k;
                    if slopes { let way = m * (turn / l); sum.point(e, way); sum.point(a, -way); }
                    turn *= z;
                }
                if slopes {
                    sum.place(b, &n, t, m);
                    if missing.is_some() { sum.curve(b, &n, t, [Vec2::ZERO, w, Vec2::ZERO]); }
                    let f = (s - p).dot(u) / l;
                    sum.point(a, m * (f - 1.0));
                    sum.point(e, m * -f);
                }
                d + turn
            }
            Wish::Both { a, b } => {
                let (ba, bb) = (&bows[a as usize], &bows[b as usize]);
                let (n, m) = (ba.now(x), bb.now(x));
                let (c, d) = (&n.c, &m.c);
                // the line between both places stands square on both curves; where they touch, their directions have to agree
                let settle = |mut t: f64, mut s: f64| {
                    let ([lo, hi], [so, si]) = (c.domain(), d.domain());
                    for _ in 0..60 {
                        let ([p, u, e], [q, v, f]) = (c.eval(t), d.eval(s));
                        let (g, h) = (u.cross(v), (q - p).dot(u + v * if u.dot(v) < 0.0 { -1.0 } else { 1.0 }));
                        let z = if u.dot(v) < 0.0 { -1.0 } else { 1.0 };
                        let (gt, gs) = (e.cross(v), u.cross(f));
                        let (ht, hs) = (-u.dot(u + v * z) + (q - p).dot(e), v.dot(u + v * z) + (q - p).dot(f) * z);
                        let k = gt * hs - gs * ht;
                        if !(k.abs() > 0.0) { return None; }
                        let (x, y) = ((g * hs - gs * h) / k, (gt * h - g * ht) / k);
                        let (x, y) = (x.clamp(-0.1 * (hi - lo), 0.1 * (hi - lo)), y.clamp(-0.1 * (si - so), 0.1 * (si - so)));
                        let (nt, ns) = (c.into(t - x), d.into(s - y));
                        if x.abs() <= 1e-13 * (hi - lo) && y.abs() <= 1e-13 * (si - so) { return Some((nt, ns)); }
                        if (nt, ns) == (t, s) { return None; }
                        (t, s) = (nt, ns);
                    }
                    None
                };
                let off = |(t, s): (f64, f64)| (m.at(s) - n.at(t)).dot(c.way(t).perp());
                let found = if fresh {
                    let (l, o) = (c.beads(), d.beads());
                    let mut near: Vec<(f64, f64, f64)> = l.iter().flat_map(|g| o.iter().map(move |h| (g, h))).map(|(g, h)| { let (t, s) = ((g.t[0] + g.t[1]) / 2.0, (h.t[0] + h.t[1]) / 2.0); (c.at(t).dist(d.at(s)), t, s) }).collect();
                    near.sort_by(|a, b| a.0.total_cmp(&b.0));
                    near.into_iter().take(24).filter_map(|(_, t, s)| settle(t, s)).min_by(|a, b| off(*a).abs().total_cmp(&off(*b).abs()))
                } else { settle(self.t[0], self.t[1]) };
                let Some((t, s)) = found else { return f64::NAN };
                self.t = [t, s];
                if slopes {
                    let w = c.way(t).perp();
                    sum.place(ba, &n, t, -w);
                    sum.place(bb, &m, s, w);
                }
                off((t, s))
            }
            Wish::Aim { a, b, w, reach } => {
                let mut angle = [0.0; 2];
                for (i, d) in [a, b].into_iter().enumerate() {
                    let f = if i == 0 { -reach } else { reach };
                    match d {
                        Dir::Line([p, q]) => {
                            let v = at(x, q) - at(x, p);
                            if !(v.norm2() > 1e-24) { return 0.0; }
                            angle[i] = v.y.atan2(v.x);
                            if slopes { let g = v.perp() * (f / v.norm2()); sum.point(q, g); sum.point(p, -g); }
                        }
                        Dir::Curve(k, spot) => {
                            let bow = &bows[k as usize];
                            let n = bow.now(x);
                            let t = match spot {
                                Spot::Own(j) => bow.recipe.knot(&n.p, j).unwrap_or(0.0),
                                Spot::At(p) => { let [lo, hi] = n.c.domain(); n.c.nearest(at(x, p), lo, hi) }
                            };
                            let [_, v, e] = n.c.eval(t);
                            let u = n.c.way(t);
                            angle[i] = u.y.atan2(u.x);
                            if slopes && v.norm2() > 0.0 {
                                let mut pull = [Vec2::ZERO, v.perp() * (f / v.norm2()), Vec2::ZERO];
                                if let Spot::At(p) = spot && roams(&n.c, t) { // the place moves along with the point, on a copy more or less so
                                    let s = (at(x, p) - n.c.at(t)).dot(u.perp());
                                    let far = or1(1.0 - s * v.cross(e) / (v.norm2() * v.norm()));
                                    let along = f * v.cross(e) / (v.norm2() * v.norm2() * far);
                                    sum.point(p, v * along);
                                    pull[0] = v * -along;
                                    pull[1] += u.perp() * (s * along);
                                }
                                sum.curve(bow, &n, t, pull);
                            }
                        }
                    }
                }
                reach * wrap(angle[1] - angle[0] - w)
            }
            Wish::Bend { a, b, side, reach } => {
                let mut off = 0.0;
                for (d, f) in [(a, -side * reach * reach), (b, reach * reach)] {
                    match d {
                        Arch::Flat => {}
                        Arch::Round(r) => {
                            let r0 = or1(x[r as usize]);
                            off += f / r0;
                            if slopes { sum.radius(r, -f / (r0 * r0)); }
                        }
                        Arch::Curve(k, spot) => {
                            let bow = &bows[k as usize];
                            let n = bow.now(x);
                            let [lo, hi] = n.c.domain();
                            let t = match spot { Spot::Own(j) => bow.recipe.knot(&n.p, j).unwrap_or(lo), Spot::At(p) => n.c.nearest(at(x, p), lo, hi) };
                            let [s, v, e] = n.c.eval(t);
                            let l = v.norm();
                            if !(l > 1e-12) { return f64::NAN; }
                            // a copy at a distance bends by as much as its circle is smaller
                            let (k, near) = (v.cross(e) / (l * l * l), or1(1.0 - n.r * v.cross(e) / (l * l * l)));
                            off += f * k / near;
                            if !slopes { continue; }
                            let g = f / (near * near);
                            sum.radius(bow.r, g * k * k);
                            let mut pull = [Vec2::ZERO, (Vec2::new(e.y, -e.x) - v * (3.0 * k * l)) * (g / (l * l * l)), v.perp() * (g / (l * l * l))];
                            if let Spot::At(p) = spot && roams(&n.c, t) { // the place moves along with the point
                                let w = 1e-5 * (hi - lo);
                                let (t0, t1) = if n.c.round().is_some() { (t - w, t + w) } else { ((t - w).max(lo), (t + w).min(hi)) };
                                let m = v.perp() / l;
                                let h = (at(x, p) - s).dot(m);
                                let along = g * (n.c.bend(t1) - n.c.bend(t0)) / (t1 - t0) / (l * l * or1(1.0 - h * k));
                                sum.point(p, v * along);
                                pull[0] = v * -along;
                                pull[1] += m * (h * along);
                            }
                            sum.curve(bow, &n, t, pull);
                        }
                    }
                }
                off
            }
            Wish::Level { curve, e, p, y, tip } => {
                let b = &bows[curve as usize];
                let (n, q) = (b.now(x), at(x, e));
                let c = &n.c;
                let [lo, hi] = c.domain();
                let t = match tip { Some(end) => if end { hi } else { lo }, None => c.nearest(q, lo, hi) };
                let w = if y { Vec2::new(0.0, 1.0) } else { Vec2::new(1.0, 0.0) };
                if slopes {
                    sum.point(p, -w);
                    sum.place(b, &n, t, w);
                    if tip.is_none() { // the place on the base moves with `e`
                        let (u, v) = (c.way(t), c.eval(t)[1].norm());
                        let s = (q - c.at(t)).dot(u.perp());
                        let k = w.dot(u) * (1.0 - n.r * c.bend(t)) / or1(1.0 - s * c.bend(t));
                        sum.point(e, u * k);
                        sum.curve(b, &n, t, [u * -k, u.perp() * (k * s / v.max(1e-12)), Vec2::ZERO]);
                    }
                }
                (n.at(t) - at(x, p)).dot(w)
            }
        }
    }
}

/// The unknown behind each slot of a plain or a wide equation, without the empty ones.
pub fn filled<'a>(of: &'a [u32], g: &'a [f64]) -> impl Iterator<Item = (u32, f64)> + 'a { of.iter().copied().zip(g.iter().copied()).filter(|e| e.0 != NONE) }
