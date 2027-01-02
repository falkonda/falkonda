//! Finds how a piece lies flat with the least stretch: the lowest point of what stretching it costs, by Newton's way, without ever turning a
//! triangle over. The cost is that of Smith and Schaefer 2015 (symmetric Dirichlet) for what is alike in all directions, and one with
//! a thread and a weft for what is not. The matrix of every triangle is made positive, as Teran and others did in 2005.
use crate::sparse::Plan;
use kern_math::{Vec2, Vec3};
use rayon::prelude::*;

/// How stiff the stuff is, compared with itself along its thread. The thread lies along y.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Law { /** Alike in all directions, as leather. */ pub even: bool, pub along: f64, pub across: f64, /** Against being pulled slanted. 2 is as stiff as what is alike in all directions. */ pub slant: f64 }
impl Law { pub const EVEN: Self = Self { even: true, along: 1.0, across: 1.0, slant: 2.0 }; }

/// A triangle as it is on the surface, spread flat.
#[derive(Clone, Copy, Debug)]
pub struct Rest { pub v: [u32; 3], /** Turns places into how much they are stretched. */ pub(crate) inv: [f64; 4], pub area: f64 }
impl Rest {
    /// From its three sides, the first one between the first two corners.
    pub fn new(v: [u32; 3], ab: f64, bc: f64, ca: f64) -> Self {
        let x = (ab * ab + ca * ca - bc * bc) / (2.0 * ab);
        let y = (ca * ca - x * x).max(1e-12 * ab * ab).sqrt();
        // the corners are 0, (ab, 0) and (x, y)
        Self { v, inv: [1.0 / ab, -x / (ab * y), 0.0, 1.0 / y], area: 0.5 * ab * y }
    }
    /// From the surface to the flat: what one step along the first side, and one square to it, become.
    pub fn bent(&self, x: &[Vec2]) -> [f64; 4] {
        let [a, b, c] = self.v.map(|i| x[i as usize]);
        let (p, q, i) = (b - a, c - a, self.inv);
        [p.x * i[0] + q.x * i[2], p.x * i[1] + q.x * i[3], p.y * i[0] + q.y * i[2], p.y * i[1] + q.y * i[3]]
    }
}
/// Two sides of a seam, one in each piece. They become equally long.
#[derive(Clone, Copy, Debug)]
pub struct Pair { pub a: [u32; 2], pub b: [u32; 2], /** How long they are on the surface. */ pub la: f64, pub lb: f64, pub area: f64 }
/// Two places that lie so beside each other that the piece is turned as it should be: `b - a` along `n` is `off`.
#[derive(Clone, Copy, Debug)]
pub struct Aim { pub a: u32, pub b: u32, pub n: Vec2, pub off: f64, pub w: f64 }

/// A number that knows how it changes with four others, twice.
#[derive(Clone, Copy)]
struct Dual { v: f64, g: [f64; 4], h: [f64; 10] }
const AT: [[usize; 4]; 4] = [[0, 1, 2, 3], [1, 4, 5, 6], [2, 5, 7, 8], [3, 6, 8, 9]];
impl Dual {
    fn var(v: f64, i: usize) -> Self { let mut g = [0.0; 4]; g[i] = 1.0; Self { v, g, h: [0.0; 10] } }
    fn plus(self, o: Self) -> Self { let mut r = self; r.v += o.v; for i in 0..4 { r.g[i] += o.g[i]; } for i in 0..10 { r.h[i] += o.h[i]; } r }
    fn scale(self, k: f64) -> Self { Self { v: self.v * k, g: self.g.map(|x| x * k), h: self.h.map(|x| x * k) } }
    fn times(self, o: Self) -> Self {
        let mut r = Self { v: self.v * o.v, g: [0.0; 4], h: [0.0; 10] };
        for i in 0..4 { r.g[i] = self.g[i] * o.v + self.v * o.g[i]; for j in i..4 { let k = AT[i][j]; r.h[k] = self.h[k] * o.v + self.v * o.h[k] + self.g[i] * o.g[j] + self.g[j] * o.g[i]; } }
        r
    }
    fn one_by(self) -> Self {
        let (i, d, dd) = (1.0 / self.v, -1.0 / (self.v * self.v), 2.0 / (self.v * self.v * self.v));
        let mut r = Self { v: i, g: self.g.map(|x| x * d), h: self.h.map(|x| x * d) };
        for a in 0..4 { for b in a..4 { r.h[AT[a][b]] += dd * self.g[a] * self.g[b]; } }
        r
    }
}
impl Law {
    fn cost(&self, j: [Dual; 4]) -> Dual {
        let [a, b, c, d] = j;
        let det = a.times(d).plus(b.times(c).scale(-1.0));
        let (row0, row1) = (a.times(a).plus(b.times(b)), c.times(c).plus(d.times(d)));
        let over = det.times(det).one_by();
        if self.even { let s = row0.plus(row1); let mut r = s.plus(s.times(over)); r.v -= 4.0; return r; }
        // how long a step across (x) and along (y) the thread becomes on the surface, squared
        let (x, y) = (row1.times(over), row0.times(over));
        let both = |q: Dual, k: f64| { let mut r = q.plus(q.one_by()); r.v -= 2.0; r.scale(k) };
        let m = a.times(c).plus(b.times(d));
        both(x, self.across).plus(both(y, self.along)).plus(m.times(m).times(over).scale(self.slant))
    }
    /// Only how much it costs.
    fn price(&self, [a, b, c, d]: [f64; 4]) -> f64 {
        let det = a * d - b * c;
        if det <= 0.0 { return f64::INFINITY; }
        let (r0, r1, o) = (a * a + b * b, c * c + d * d, 1.0 / (det * det));
        if self.even { return (r0 + r1) * (1.0 + o) - 4.0; }
        let (x, y, m) = (r1 * o, r0 * o, a * c + b * d);
        self.across * (x + 1.0 / x - 2.0) + self.along * (y + 1.0 / y - 2.0) + self.slant * m * m * o
    }
}
/// Takes out what bends downwards: turns the matrix until only its diagonal is left, and leaves no number below zero there.
fn upright(h: &[f64; 10]) -> [[f64; 4]; 4] {
    let mut a = [[0.0; 4]; 4];
    for i in 0..4 { for j in 0..4 { a[i][j] = h[AT[i][j]]; } }
    let whole = a;
    let mut v = [[0.0; 4]; 4];
    for (i, r) in v.iter_mut().enumerate() { r[i] = 1.0; }
    for _ in 0..30 {
        let off: f64 = (0..4).flat_map(|i| (0..i).map(move |j| (i, j))).map(|(i, j)| a[i][j] * a[i][j]).sum();
        let all: f64 = a.iter().flatten().map(|x| x * x).sum();
        if off <= 1e-24 * all { break; }
        for p in 0..3 { for q in p + 1..4 {
            if a[p][q].abs() < 1e-300 { continue; }
            let t = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = t.signum() / (t.abs() + (t * t + 1.0).sqrt());
            let t = if t == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for r in &mut a { let (x, y) = (r[p], r[q]); r[p] = c * x - s * y; r[q] = s * x + c * y; }
            for k in 0..4 { let (x, y) = (a[p][k], a[q][k]); a[p][k] = c * x - s * y; a[q][k] = s * x + c * y; }
            for r in &mut v { let (x, y) = (r[p], r[q]); r[p] = c * x - s * y; r[q] = s * x + c * y; }
        } }
    }
    let most = (0..4).map(|i| a[i][i].abs()).fold(0.0, f64::max);
    if (0..4).all(|i| a[i][i] >= 1e-9 * most) { return whole; }
    let mut r = [[0.0; 4]; 4];
    for k in 0..4 { let e = a[k][k].max(1e-9 * most); for i in 0..4 { for j in 0..4 { r[i][j] += e * v[i][k] * v[j][k]; } } }
    r
}

/// So much heavier than the stuff itself it weighs when two sides of a seam are not equally long.
const SEWN: f64 = 2000.0;
/// What is laid flat at once.
pub struct Flat<'a> { pub law: Law, pub tri: &'a [Rest], pub pairs: &'a [Pair], pub aims: &'a [Aim], /** Where the places are on the surface. */ pub at: &'a [Vec3] }
impl Flat<'_> {
    fn price(&self, x: &[Vec2]) -> f64 {
        let t = |t: &Rest| t.area * self.law.price(t.bent(x));
        let s: f64 = if self.tri.len() > 2000 { self.tri.par_iter().map(t).sum() } else { self.tri.iter().map(t).sum() };
        s + self.pairs.iter().map(|p| { let d = gap(p, x).0; SEWN * p.area * d * d }).sum::<f64>() + self.aims.iter().map(|a| { let d = (x[a.b as usize] - x[a.a as usize]).dot(a.n) - a.off; a.w * d * d }).sum::<f64>()
    }
    /// Until it gets no better, or so many steps. Gives back how often it went on. `x` has to have no triangle turned over.
    pub fn relax(&self, x: &mut [Vec2], most: usize, stop: &(dyn Fn() -> bool + Sync)) -> usize {
        let n = x.len();
        let mut near: Vec<Vec<u32>> = vec![vec![]; n];
        let mut link = |l: &[u32]| for a in l { for b in l { if a != b { near[*a as usize].push(*b); } } };
        for t in self.tri { link(&t.v); }
        for p in self.pairs { link(&[p.a[0], p.a[1], p.b[0], p.b[1]]); }
        for a in self.aims { link(&[a.a, a.b]); }
        let plan = Plan::new(self.at, near);
        let mut v = plan.values();
        let area: f64 = self.tri.iter().map(|t| t.area).sum::<f64>().max(1e-300);
        let mut now = self.price(x);
        for round in 0..most {
            if stop() { return round; }
            Plan::clear(&mut v);
            let mut g = vec![[0.0f64; 2]; n];
            let one = |t: &Rest| {
                let j = t.bent(x);
                let w = self.law.cost([0, 1, 2, 3].map(|i| Dual::var(j[i], i)));
                (w.g, upright(&w.h))
            };
            let l: Vec<([f64; 4], [[f64; 4]; 4])> = if self.tri.len() > 500 { self.tri.par_iter().map(one).collect() } else { self.tri.iter().map(one).collect() };
            for (t, (p, h)) in self.tri.iter().zip(&l) {
                let i = t.inv;
                let b = [[-i[0] - i[2], -i[1] - i[3]], [i[0], i[1]], [i[2], i[3]]];
                for m in 0..3 {
                    let a = t.v[m] as usize;
                    for c in 0..2 { g[a][c] += t.area * (p[2 * c] * b[m][0] + p[2 * c + 1] * b[m][1]); }
                    for o in 0..=m {
                        let mut q = [0.0; 4];
                        for c in 0..2 { for d in 0..2 { let mut s = 0.0; for k in 0..2 { for l in 0..2 { s += h[2 * c + k][2 * d + l] * b[m][k] * b[o][l]; } } q[2 * c + d] = t.area * s; } }
                        plan.add(&mut v, a, t.v[o] as usize, q);
                    }
                }
            }
            let mut pull = |l: &[(u32, Vec2)], w: f64, d: f64| for (i, (a, p)) in l.iter().enumerate() {
                let a = *a as usize;
                g[a][0] += 2.0 * w * d * p.x; g[a][1] += 2.0 * w * d * p.y;
                // the same place may stand on both sides of a seam, where it ends
                for (b, q) in &l[..=i] { let b = *b as usize; let m = [p.x * q.x, p.x * q.y, p.y * q.x, p.y * q.y].map(|x| 2.0 * w * x); plan.add(&mut v, a, b, m); }
            };
            for p in self.pairs {
                let (d, ua, ub) = gap(p, x);
                let (ua, ub) = (ua * (1.0 / p.la), ub * (1.0 / p.lb));
                let mut l: Vec<(u32, Vec2)> = vec![];
                for (i, q) in [(p.a[0], -ua), (p.a[1], ua), (p.b[0], ub), (p.b[1], -ub)] { match l.iter_mut().find(|x| x.0 == i) { Some(x) => x.1 = x.1 + q, None => l.push((i, q)) } }
                pull(&l, SEWN * p.area, d);
            }
            for a in self.aims { let d = (x[a.b as usize] - x[a.a as usize]).dot(a.n) - a.off; pull(&[(a.a, -a.n), (a.b, a.n)], a.w, d); }
            // nothing holds a piece in its place, so a very weak spring does
            for i in 0..n { plan.add(&mut v, i, i, [1e-7, 0.0, 0.0, 1e-7]); }
            let r: Vec<[f64; 2]> = g.iter().map(|g| [-g[0], -g[1]]).collect();
            let mut more = 1e-6;
            let d = loop {
                if let Some(f) = plan.factor(&v) { break f.solve(&r); }
                more *= 100.0;
                if more > 1e12 { return round; }
                for i in 0..n { plan.add(&mut v, i, i, [more, 0.0, 0.0, more]); }
            };
            let d: Vec<Vec2> = d.iter().map(|d| Vec2::new(d[0], d[1])).collect();
            let slope: f64 = g.iter().zip(&d).map(|(g, d)| g[0] * d.x + g[1] * d.y).sum();
            if -slope <= 1e-13 * area { return round; }
            let mut k = self.tri.iter().map(|t| turns(t, x, &d)).fold(f64::INFINITY, f64::min);
            k = (0.85 * k).min(1.0);
            let old = x.to_vec();
            let mut ok = false;
            for _ in 0..40 {
                for i in 0..n { x[i] = old[i] + d[i] * k; }
                let to = self.price(x);
                if to <= now + 1e-4 * k * slope { ok = to < now; now = to.min(now); break; }
                k *= 0.5;
            }
            if !ok { x.copy_from_slice(&old); return round; }
        }
        most
    }
}
/// How unequal the two sides are, and where each of them leads.
fn gap(p: &Pair, x: &[Vec2]) -> (f64, Vec2, Vec2) {
    let (a, b) = (x[p.a[1] as usize] - x[p.a[0] as usize], x[p.b[1] as usize] - x[p.b[0] as usize]);
    let (la, lb) = (a.norm(), b.norm());
    (la / p.la - lb / p.lb, a * (1.0 / la.max(1e-300)), b * (1.0 / lb.max(1e-300)))
}
/// How far all may go until this triangle has no area.
fn turns(t: &Rest, x: &[Vec2], d: &[Vec2]) -> f64 {
    let [a, b, c] = t.v.map(|i| i as usize);
    let (p, q, u, w) = (x[b] - x[a], x[c] - x[a], d[b] - d[a], d[c] - d[a]);
    let (s, l, k) = (u.cross(w), p.cross(w) + u.cross(q), p.cross(q));
    // s t² + l t + k = 0, the first one above zero
    if s.abs() < 1e-300 { return if l < 0.0 { -k / l } else { f64::INFINITY }; }
    let r = l * l - 4.0 * s * k;
    if r < 0.0 { return f64::INFINITY; }
    let m = -0.5 * (l + l.signum() * r.sqrt());
    [m / s, if m != 0.0 { k / m } else { f64::INFINITY }].into_iter().filter(|t| *t > 0.0).fold(f64::INFINITY, f64::min)
}

/// A first way to lie flat in which no triangle is turned over: the border on a circle, everything else in the middle of what is beside it
/// (Tutte 1963). Openings are closed by a place in their middle.
pub fn round(n: usize, tri: &[Rest], rims: &[Vec<u32>], at: &[Vec3]) -> Option<Vec<Vec2>> {
    let m = n + rims.len() - 1;
    let mut near: Vec<Vec<u32>> = vec![vec![]; m];
    for t in tri { for (a, b) in [(0, 1), (1, 2), (2, 0)] { let (a, b) = (t.v[a], t.v[b]); near[a as usize].push(b); near[b as usize].push(a); } }
    let mut at = at.to_vec();
    for (k, r) in rims[1..].iter().enumerate() {
        let c = (n + k) as u32;
        at.push(r.iter().fold(Vec3::ZERO, |s, i| s + at[*i as usize]) * (1.0 / r.len() as f64));
        for i in r { near[c as usize].push(*i); near[*i as usize].push(c); }
    }
    for l in &mut near { l.sort_unstable(); l.dedup(); }
    let rim = &rims[0];
    let d: Vec<f64> = (0..rim.len()).map(|i| at[rim[i] as usize].dist(at[rim[(i + 1) % rim.len()] as usize]).max(1e-9)).collect();
    let all: f64 = d.iter().sum();
    let mut hold: Vec<Option<Vec2>> = vec![None; m];
    let mut s = 0.0;
    for (i, v) in rim.iter().enumerate() { let w = std::f64::consts::TAU * s / all; hold[*v as usize] = Some(Vec2::new(w.cos(), w.sin())); s += d[i]; }
    let plan = Plan::new(&at, near.clone());
    let mut v = plan.values();
    let mut b = vec![[0.0; 2]; m];
    for i in 0..m {
        if let Some(p) = hold[i] { plan.add(&mut v, i, i, [1.0, 0.0, 0.0, 1.0]); b[i] = [p.x, p.y]; continue; }
        let k = near[i].len() as f64;
        plan.add(&mut v, i, i, [k, 0.0, 0.0, k]);
        for j in &near[i] { match hold[*j as usize] { Some(p) => { b[i][0] += p.x; b[i][1] += p.y; } None => if (*j as usize) < i { plan.add(&mut v, i, *j as usize, [-1.0, 0.0, 0.0, -1.0]); } } }
    }
    let x = plan.factor(&v)?.solve(&b);
    let mut x: Vec<Vec2> = x[..n].iter().map(|p| Vec2::new(p[0], p[1])).collect();
    let (is, want) = tri.iter().fold((0.0, 0.0), |s, t| { let [a, b, c] = t.v.map(|i| x[i as usize]); (s.0 + 0.5 * (b - a).cross(c - a), s.1 + t.area) });
    if is <= 0.0 { return None; }
    let k = (want / is).sqrt();
    for p in &mut x { *p = *p * k; }
    tri.iter().all(|t| { let [a, b, c] = t.v.map(|i| x[i as usize]); (b - a).cross(c - a) > 0.0 }).then_some(x)
}
