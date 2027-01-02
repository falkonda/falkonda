//! Free curves: ellipses, and splines of any degree with or without weights.
//!
//! A [`Curve`] is exact and stands still. It knows its places, directions and bends, and falls into beads: parts so tame that neither
//! x nor y turns back in them. Everything that has to find all crossings or the nearest place goes over these.

use ecad_say::{Said, say};
use kern_math::{Point2, Vec2};
use std::f64::consts::TAU;
use std::sync::OnceLock;

/// The highest degree of a spline, the same as in files of other programs.
pub const DEGREE: usize = 25;
/// Two directions in one bead are never further apart than this has as its cosine.
const TAME: f64 = 0.85;

/// What a curve is made of.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// `c + u·cos t + v·sin t`. It goes on round and round.
    Ellipse { c: Point2, u: Vec2, v: Vec2 },
    /// Each pole pulls the curve towards itself. The knots tell where one polynomial ends and the next begins; the first and the
    /// last one stand `degree + 1` times. Without weights all poles pull equally.
    Spline { degree: usize, knots: Vec<f64>, poles: Vec<Point2>, weights: Vec<f64> },
}

/// A part of a curve in which neither x nor y turns back and which bends only a little, and only one way.
#[derive(Clone, Copy, Debug)]
pub struct Bead {
    pub t: [f64; 2],
    pub a: Point2,
    pub b: Point2,
    /// The curve is never further than this from the line between its ends.
    pub off: f64,
}

/// An exact curve in the plane.
#[derive(Debug)]
pub struct Curve {
    pub shape: Shape,
    beads: OnceLock<Vec<Bead>>,
}
impl Clone for Curve { fn clone(&self) -> Self { Self::new(self.shape.clone()) } }
impl PartialEq for Curve { fn eq(&self, o: &Self) -> bool { self.shape == o.shape } }

/// The basis functions that count at `t`, and their first two slopes: number `first + j` has `n[k][j]`.
pub struct Basis { pub first: usize, pub n: [[f64; DEGREE + 1]; 3] }

/// The place of the span that holds `t`: `knots[i] <= t < knots[i + 1]`.
pub fn span_of(degree: usize, knots: &[f64], t: f64) -> usize {
    let last = knots.len() - degree - 1;
    let i = knots.partition_point(|&k| k <= t).clamp(degree + 1, last) - 1;
    // the last knot belongs to the last span that is longer than nothing
    let mut i = i;
    while i > degree && !(knots[i + 1] > knots[i]) { i -= 1; }
    i
}

/// The basis functions and their slopes, after Cox and de Boor.
pub fn basis(degree: usize, knots: &[f64], t: f64) -> Basis {
    let i = span_of(degree, knots, t);
    let mut out = Basis { first: i - degree, n: [[0.0; DEGREE + 1]; 3] };
    // the functions of the degrees `p - 2`, `p - 1` and `p`
    let mut low = [[0.0; DEGREE + 1]; 3];
    let mut n = [0.0; DEGREE + 1];
    n[0] = 1.0;
    let mut keep = |p: usize, n: &[f64; DEGREE + 1]| if degree - p < 3 { low[degree - p] = *n; };
    keep(0, &n);
    for p in 1..=degree {
        let mut saved = 0.0;
        for j in 0..p {
            let (right, left) = (knots[i + j + 1], knots[i + j + 1 - p]);
            let f = if right > left { n[j] / (right - left) } else { 0.0 };
            n[j] = saved + (right - t) * f;
            saved = (t - left) * f;
        }
        n[p] = saved;
        keep(p, &n);
    }
    out.n[0] = low[0];
    // the slope of a function of degree `p` comes from two of degree `p - 1`: `from[j]` begins at `i - p + 1 + j`
    let slope = |p: usize, from: &[f64; DEGREE + 1]| {
        let mut to = [0.0; DEGREE + 1];
        for j in 0..=p {
            let over = |a: usize, b: usize| if knots[b] > knots[a] { p as f64 / (knots[b] - knots[a]) } else { 0.0 };
            let at = i + j - p;
            if j > 0 { to[j] += from[j - 1] * over(at, at + p); }
            if j < p { to[j] -= from[j] * over(at + 1, at + p + 1); }
        }
        to
    };
    if degree >= 1 { out.n[1] = slope(degree, &low[1]); }
    if degree >= 2 { out.n[2] = slope(degree, &slope(degree - 1, &low[2])); }
    out
}

/// Factors for the poles from [`Basis`]: the same with weights.
pub fn weigh(b: &mut Basis, degree: usize, weights: &[f64]) {
    if weights.is_empty() { return; }
    let w = |k: usize| (0..=degree).map(|j| b.n[k][j] * weights[b.first + j]).sum::<f64>();
    let [w0, w1, w2] = [w(0), w(1), w(2)];
    for j in 0..=degree {
        let f = weights[b.first + j];
        let [n0, n1, n2] = [b.n[0][j], b.n[1][j], b.n[2][j]].map(|n| n * f);
        let r0 = n0 / w0;
        let r1 = (n1 - r0 * w1) / w0;
        (b.n[0][j], b.n[1][j], b.n[2][j]) = (r0, r1, (n2 - 2.0 * r1 * w1 - r0 * w2) / w0);
    }
}

/// A place with its weight, so that a curve with weights is a plain one with one more coordinate.
type Heavy = [f64; 3];

impl Curve {
    pub fn new(shape: Shape) -> Self { Self { shape, beads: OnceLock::new() } }

    /// Where it begins and where it ends.
    pub fn domain(&self) -> [f64; 2] {
        match &self.shape { Shape::Ellipse { .. } => [0.0, TAU], Shape::Spline { degree, knots, .. } => [knots[*degree], knots[knots.len() - 1 - degree]] }
    }
    /// How long one round is, for a curve that closes. It can then be asked about beyond its ends.
    pub fn round(&self) -> Option<f64> {
        let [a, b] = self.domain();
        match &self.shape {
            Shape::Ellipse { .. } => Some(TAU),
            Shape::Spline { poles, .. } => (poles.first() == poles.last()).then_some(b - a),
        }
    }
    /// Brings `t` into the domain, round if it closes.
    pub fn into(&self, t: f64) -> f64 {
        let [a, b] = self.domain();
        if t >= a && t <= b { return t; }
        let near = 1e-12 * (b - a);
        match self.round() { Some(w) if t < a - near || t > b + near => (a + (t - a).rem_euclid(w)).min(b), _ => t.clamp(a, b) }
    }

    /// The place at `t`, and how it changes there: once and twice.
    pub fn eval(&self, t: f64) -> [Vec2; 3] {
        match &self.shape {
            Shape::Ellipse { c, u, v } => { let (s, k) = t.sin_cos(); [*c + *u * k + *v * s, *v * k - *u * s, -(*u * k) - *v * s] }
            Shape::Spline { degree, knots, poles, weights } => {
                let mut b = basis(*degree, knots, self.into(t));
                weigh(&mut b, *degree, weights);
                b.n.map(|n| poles[b.first..].iter().zip(&n[..=*degree]).fold(Vec2::ZERO, |s, (&p, &n)| s + p * n))
            }
        }
    }
    pub fn at(&self, t: f64) -> Point2 { self.eval(t)[0] }
    /// The direction it runs in. Where it stands still for a moment, that a little further on.
    pub fn way(&self, t: f64) -> Vec2 {
        let [_, d, e] = self.eval(t);
        let [a, b] = self.domain();
        let small = 1e-9 * self.reach() / (b - a);
        if d.norm() > small { return d / d.norm(); }
        let back = self.into(t) > (a + b) / 2.0;
        if let Some(e) = e.normalized().filter(|_| e.norm() * (b - a) > small) { return if back { -e } else { e }; }
        let h = 1e-4 * (b - a);
        self.eval(if back { t - h } else { t + h })[1].normalized().unwrap_or(Vec2::new(1.0, 0.0))
    }
    /// How strongly it bends to the left.
    pub fn bend(&self, t: f64) -> f64 {
        let [_, d, e] = self.eval(t);
        let l = d.norm();
        if l > 0.0 { d.cross(e) / (l * l * l) } else { 0.0 }
    }
    /// About how big it is.
    pub fn reach(&self) -> f64 {
        match &self.shape {
            Shape::Ellipse { u, v, .. } => u.norm() + v.norm(),
            Shape::Spline { poles, .. } => { let (lo, hi) = bounds(poles.iter().copied()); lo.dist(hi) }
        }
    }

    // ---- parts of it ----

    /// The polynomials it is made of, each with its own poles: between which `t`, and the poles with their weights.
    fn spans(&self) -> Vec<([f64; 2], Vec<Heavy>)> {
        let Shape::Spline { degree, knots, .. } = &self.shape else { return vec![] };
        (*degree..knots.len() - degree - 1).filter(|&i| knots[i + 1] > knots[i]).map(|i| {
            let (a, b) = (knots[i], knots[i + 1]);
            ([a, b], (0..=*degree).map(|k| self.blossom(i, |j| if j < k { b } else { a })).collect())
        }).collect()
    }
    /// The polynomial of span `i` with a different number for each of its degrees. All about a spline can be read off this: the pole that
    /// belongs to some knots is its value at them.
    fn blossom(&self, i: usize, at: impl Fn(usize) -> f64) -> Heavy {
        let Shape::Spline { degree, knots, poles, weights } = &self.shape else { return [0.0; 3] };
        let p = *degree;
        let mut d: [Heavy; DEGREE + 1] = [[0.0; 3]; DEGREE + 1];
        for (j, d) in d[..=p].iter_mut().enumerate() {
            let (q, w) = (poles[i - p + j], weights.get(i - p + j).copied().unwrap_or(1.0));
            *d = [q.x * w, q.y * w, w];
        }
        for r in 1..=p {
            let t = at(r - 1);
            for j in (r..=p).rev() {
                let (lo, hi) = (knots[i - p + j], knots[i + 1 + j - r]);
                let f = (t - lo) / (hi - lo);
                for k in 0..3 { d[j][k] = d[j - 1][k] * (1.0 - f) + d[j][k] * f; }
            }
        }
        d[p]
    }

    /// The same curve from `a` to `b` as a spline of its own, exactly.
    pub fn part(&self, a: f64, b: f64) -> Shape { let [_, hi] = self.domain(); self.piece(a, b, b > hi + 1e-9 * (b - a)) }
    /// The same for a curve that goes on beyond its ends, as the polynomials there do. `None` where it cannot.
    pub fn beyond(&self, a: f64, b: f64) -> Option<Shape> {
        let s = self.piece(a, b, false);
        let Shape::Spline { poles, weights, .. } = &s else { return None };
        (poles.iter().all(|p| p.is_finite()) && weights.iter().all(|w| *w > 1e-6)).then_some(s)
    }
    /// `over`: it closes, and goes on in the next round.
    fn piece(&self, a: f64, b: f64, over: bool) -> Shape {
        match &self.shape {
            Shape::Ellipse { .. } => self.shape.clone(),
            Shape::Spline { degree, knots, weights, .. } => {
                let p = *degree;
                let tiny = 1e-9 * (b - a);
                // over the seam of a closed one the knots go on in the next round
                let [lo, hi] = self.domain();
                let mut inner: Vec<(f64, usize)> = vec![];
                for turn in 0..=usize::from(over) {
                    let more = turn as f64 * (hi - lo);
                    if turn > 0 && lo + more > a + tiny && lo + more < b - tiny { for _ in 0..p { inner.push((lo + more, turn)); } }
                    inner.extend(knots[p + 1..knots.len() - p - 1].iter().map(|&k| (k + more, turn)).filter(|k| k.0 > a + tiny && k.0 < b - tiny));
                }
                let mut new = vec![a; p + 1];
                new.extend(inner.iter().map(|k| k.0));
                new.extend(vec![b; p + 1]);
                let (mut poles, mut heavy) = (vec![], vec![]);
                for j in 0..new.len() - p - 1 {
                    // a span that this pole has a say in
                    let k = (j..=j + p).filter(|&k| new[k + 1] > new[k] + tiny).max_by(|&k, &l| (new[k + 1] - new[k]).total_cmp(&(new[l + 1] - new[l]))).unwrap_or(j);
                    let mid = (new[k] + new[k + 1]) / 2.0;
                    let more = if over && mid > hi { hi - lo } else { 0.0 };
                    let [x, y, w] = self.blossom(span_of(p, knots, mid - more), |r| new[j + 1 + r] - more);
                    poles.push(Point2::new(x / w, y / w));
                    heavy.push(w);
                }
                Shape::Spline { degree: p, knots: new, poles, weights: if weights.is_empty() { vec![] } else { heavy } }
            }
        }
    }

    /// All its beads, in the order it runs. Those of an ellipse go round once from `t` = 0.
    pub fn beads(&self) -> &[Bead] {
        self.beads.get_or_init(|| match &self.shape {
            Shape::Ellipse { u, v, .. } => {
                let mut cuts = vec![0.0, TAU];
                for (x, y) in [(u.x, v.x), (u.y, v.y)] { let t = y.atan2(x); cuts.extend((0..3).map(|k| t + k as f64 * TAU / 2.0 - TAU / 2.0).filter(|t| *t > 1e-9 && *t < TAU - 1e-9)); cuts.extend((0..1).map(|_| t + TAU).filter(|t| *t > 1e-9 && *t < TAU - 1e-9)); }
                cuts.sort_by(f64::total_cmp);
                cuts.dedup_by(|a, b| *a - *b < 1e-9);
                let mut out = vec![];
                for w in cuts.windows(2) { self.calm(w[0], w[1], 0, &mut out); }
                out
            }
            Shape::Spline { .. } => {
                let mut out = vec![];
                for ([a, b], poles) in self.spans() { self.split(a, b, &poles, 0, &mut out); }
                out
            }
        })
    }
    /// Halves a part of an ellipse until its direction hardly turns in it.
    fn calm(&self, a: f64, b: f64, deep: u32, out: &mut Vec<Bead>) {
        if deep < 24 && self.way(a).dot(self.way(b)) < TAME { let m = (a + b) / 2.0; self.calm(a, m, deep + 1, out); self.calm(m, b, deep + 1, out); return; }
        let Shape::Ellipse { u, v, .. } = &self.shape else { return };
        let (p, q, h) = (self.at(a), self.at(b), (b - a) / 2.0);
        // furthest from the line half way
        out.push(Bead { t: [a, b], a: p, b: q, off: (1.0 - h.cos()) * (u.norm2() + v.norm2()).sqrt() * (1.0 + 1e-12) });
    }
    /// The same for one polynomial. The curve lies within its poles, and never turns more often than they do.
    fn split(&self, a: f64, b: f64, h: &[Heavy], deep: u32, out: &mut Vec<Bead>) {
        let at = |i: usize| Point2::new(h[i][0] / h[i][2], h[i][1] / h[i][2]);
        let n = h.len() - 1;
        let (p, q) = (at(0), at(n));
        let small = 1e-12 * self.reach().max(p.x.abs()).max(p.y.abs());
        let steps = || (0..n).map(|i| at(i + 1) - at(i));
        let one_way = |f: fn(Vec2) -> f64| !(steps().any(|v| f(v) > small) && steps().any(|v| f(v) < -small));
        let tame = {
            let mut dirs = steps().filter(|v| v.norm() > small).map(|v| v / v.norm());
            dirs.next().is_none_or(|u| { let l: Vec<Vec2> = dirs.collect(); l.iter().all(|v| u.dot(*v) >= TAME) && l.iter().all(|v| l.last().is_none_or(|w| w.dot(*v) >= TAME)) })
        };
        let round = { let l: Vec<Vec2> = steps().filter(|v| v.norm() > small).collect(); let flat = |u: &Vec2, v: &Vec2| u.cross(*v) / (u.norm() * v.norm()); !(l.windows(2).any(|w| flat(&w[0], &w[1]) > 1e-9) && l.windows(2).any(|w| flat(&w[0], &w[1]) < -1e-9)) };
        if deep >= 48 || b - a < 1e-12 * (a.abs() + b.abs()) || tame && round && one_way(|v| v.x) && one_way(|v| v.y) {
            let u = (q - p).normalized();
            let off = (1..n).map(|i| match u {
                Some(u) => { let v = at(i) - p; let t = v.dot(u); v.cross(u).abs().max(-t).max(t - p.dist(q)) }
                None => at(i).dist(p),
            }).fold(0.0, f64::max);
            out.push(Bead { t: [a, b], a: p, b: q, off });
            return;
        }
        // where it turns back or bends the other way, or in the middle
        let mut m = (a + b) / 2.0;
        if tame {
            let turns: [(bool, fn([Vec2; 3]) -> f64); 3] = [(one_way(|v| v.x), |e| e[1].x), (one_way(|v| v.y), |e| e[1].y), (round, |e| e[1].cross(e[2]))];
            for (_, f) in turns.into_iter().filter(|f| !f.0) {
                let (s, e) = (f(self.eval(a + 1e-9 * (b - a))), f(self.eval(b - 1e-9 * (b - a))));
                if s * e >= 0.0 { continue; }
                let (mut lo, mut hi) = (a, b);
                for _ in 0..60 { let t = (lo + hi) / 2.0; if (f(self.eval(t)) > 0.0) == (s > 0.0) { lo = t; } else { hi = t; } }
                m = (lo + hi) / 2.0;
                break;
            }
            if m - a < 1e-6 * (b - a) || b - m < 1e-6 * (b - a) { m = (a + b) / 2.0; }
        }
        let f = (m - a) / (b - a);
        let (mut l, mut r, mut d) = (Vec::with_capacity(n + 1), vec![[0.0; 3]; n + 1], h.to_vec());
        for k in 0..=n {
            l.push(d[0]);
            r[n - k] = d[n - k];
            for i in 0..n - k { for c in 0..3 { d[i][c] = d[i][c] * (1.0 - f) + d[i + 1][c] * f; } }
        }
        self.split(a, m, &l, deep + 1, out);
        self.split(m, b, &r, deep + 1, out);
    }
    /// The beads between `a` and `b`, the first and the last one cut. Over the seam of a closed curve too, if `b` is beyond it.
    pub fn beads_in(&self, a: f64, b: f64) -> Vec<Bead> {
        let ([lo, hi], all) = (self.domain(), self.beads());
        let w = hi - lo;
        let mut out = vec![];
        let first = if self.round().is_some() { ((a - lo) / w).floor() } else { 0.0 };
        let mut turn = first;
        loop {
            let more = turn * w;
            for g in all {
                let (s, e) = (g.t[0] + more, g.t[1] + more);
                if e <= a || s >= b { continue; }
                let mut g = Bead { t: [s, e], ..*g };
                if s < a { g.t[0] = a; g.a = self.at(a); }
                if e > b { g.t[1] = b; g.b = self.at(b); }
                out.push(g);
            }
            turn += 1.0;
            if self.round().is_none() || lo + turn * w >= b { return out; }
        }
    }

    // ---- places on it ----

    /// How long it is from `a` to `b`.
    pub fn length(&self, a: f64, b: f64) -> f64 {
        self.beads_in(a, b).iter().map(|g| summed(g.t[0], g.t[1], &|t| self.eval(t)[1].norm())).sum()
    }
    /// The nearest `t` between `a` and `b` to a place.
    pub fn nearest(&self, p: Point2, a: f64, b: f64) -> f64 {
        let beads = self.beads_in(a, b);
        let mut best = (p.dist(self.at(a)), a);
        let end = p.dist(self.at(b));
        if end < best.0 { best = (end, b); }
        let mut by: Vec<(f64, usize)> = beads.iter().enumerate().map(|(i, g)| ((to_line(p, g.a, g.b) - g.off).max(0.0), i)).collect();
        by.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (low, i) in by {
            if low > best.0 { break; }
            let [s, e] = beads[i].t;
            // it hardly bends in here, but close to the middle of a bend there can still be two places: a few beginnings find both
            for k in 0..3 {
                let t = self.settle(p, s + (e - s) * (0.1 + 0.4 * f64::from(k)), s, e);
                let d = p.dist(self.at(t));
                if d < best.0 - 1e-15 * (1.0 + best.0) { best = (d, t); }
            }
        }
        best.1
    }
    /// Goes from `t` to a place between `a` and `b` whose line to `p` stands square on the curve, or to an end.
    fn settle(&self, p: Point2, mut t: f64, a: f64, b: f64) -> f64 {
        let (mut lo, mut hi) = (a, b);
        for i in 0..60 {
            let [q, d, e] = self.eval(t);
            let (f, s) = ((q - p).dot(d), d.norm2());
            if f > 0.0 { hi = t; } else { lo = t; }
            let g = s + (q - p).dot(e);
            // close to the middle of its bend a careful way takes forever
            let least = if i < 8 { 0.05 } else { 1e-7 };
            let mut n = if g > least * s && s > 0.0 { t - f / g } else if s > 0.0 { t - f / s } else { (lo + hi) / 2.0 };
            if !(n > lo && n < hi) { n = if f > 0.0 { if lo == a && t - f / s.max(1e-300) <= a { if t == a { return a; } a } else { (lo + hi) / 2.0 } } else if hi == b && t - f / s.max(1e-300) >= b { if t == b { return b; } b } else { (lo + hi) / 2.0 }; }
            if (n - t).abs() <= 1e-15 * (b - a).abs().max(t.abs()) { return n; }
            t = n;
        }
        t
    }
}

/// How far a place is from the line between two others.
fn to_line(p: Point2, a: Point2, b: Point2) -> f64 {
    let v = b - a;
    let l = v.norm2();
    p.dist(if l > 0.0 { a + v * ((p - a).dot(v) / l).clamp(0.0, 1.0) } else { a })
}

pub fn bounds(l: impl Iterator<Item = Point2>) -> (Point2, Point2) {
    l.fold((Point2::new(f64::INFINITY, f64::INFINITY), Point2::new(f64::NEG_INFINITY, f64::NEG_INFINITY)), |(lo, hi), p| (lo.min(p), hi.max(p)))
}

/// Adds a function up between `a` and `b`, with ten well chosen places: exact for polynomials up to degree 19.
pub fn gauss(a: f64, b: f64, f: impl Fn(f64) -> f64) -> f64 {
    const X: [(f64, f64); 5] = [
        (0.148_874_338_981_631_22, 0.295_524_224_714_752_87), (0.433_395_394_129_247_2, 0.269_266_719_309_996_35), (0.679_409_568_299_024_4, 0.219_086_362_515_982_04),
        (0.865_063_366_688_984_5, 0.149_451_349_150_580_6), (0.973_906_528_517_171_7, 0.066_671_344_308_688_14),
    ];
    let (m, h) = ((a + b) / 2.0, (b - a) / 2.0);
    h * X.iter().map(|&(x, w)| w * (f(m - h * x) + f(m + h * x))).sum::<f64>()
}

/// The same for functions that change more quickly in some places than in others, as those of a curve with strong weights: halved
/// until the sum of the halves says the same.
pub fn summed(a: f64, b: f64, f: &impl Fn(f64) -> f64) -> f64 {
    fn part(a: f64, b: f64, f: &impl Fn(f64) -> f64, whole: f64, deep: u32) -> f64 {
        let m = (a + b) / 2.0;
        let (l, r) = (gauss(a, m, f), gauss(m, b, f));
        if deep == 0 || (l + r - whole).abs() <= 1e-13 * (1.0 + whole.abs()) { l + r } else { part(a, m, f, l, deep - 1) + part(m, b, f, r, deep - 1) }
    }
    part(a, b, f, gauss(a, b, f), 12)
}

// ---- from the points of a sketch to a curve ----

/// How a curve comes from its points, and back: how a place on it moves with each of them.
#[derive(Clone, Debug, PartialEq)]
pub enum Recipe {
    /// The centre and the ends of both half axes.
    Ellipse,
    /// Smoothly through the first `n` points, with the bend changing as little as possible. `handle` gives for each of them the point that
    /// sets the direction there, by its place in the list. The more of a distance to its point, the straighter it leaves.
    ///
    /// At the first and the last point another one can say how much it bends there, if there is a handle: with the point and the end of its
    /// handle it is what pulls the span like the first three poles of a cubic. On one line with these two, there is no bend at all.
    Through { n: usize, handle: Vec<Option<usize>>, bend: [Option<usize>; 2], closed: bool },
    /// Pulled by points. When it closes, the first ones come once more after the last.
    Pulled { degree: usize, knots: Vec<f64>, weights: Vec<f64>, closed: bool },
}

/// What a spline through points is in numbers.
pub struct Fit {
    /// How long each span is, straight.
    h: Vec<f64>,
    /// The way and speed at each point.
    d: Vec<Vec2>,
    /// The second change at both ends, times the square of the length of that span, if it is set.
    s: [Option<Vec2>; 2],
}

/// The numbers before `1, u, u² …` of what a span is made of: the way from its first point to its last, the speeds at both times its length,
/// and what is set as second change at each end.
type Mould = [[f64; 6]; 5];
fn mould(bend: [bool; 2]) -> &'static Mould {
    match bend {
        [false, false] => &[[0.0, 0.0, 3.0, -2.0, 0.0, 0.0], [0.0, 1.0, -2.0, 1.0, 0.0, 0.0], [0.0, 0.0, -1.0, 1.0, 0.0, 0.0], [0.0; 6], [0.0; 6]],
        [true, false] => &[[0.0, 0.0, 0.0, 4.0, -3.0, 0.0], [0.0, 1.0, 0.0, -3.0, 2.0, 0.0], [0.0, 0.0, 0.0, -1.0, 1.0, 0.0], [0.0, 0.0, 0.5, -1.0, 0.5, 0.0], [0.0; 6]],
        [false, true] => &[[0.0, 0.0, 6.0, -8.0, 3.0, 0.0], [0.0, 1.0, -3.0, 3.0, -1.0, 0.0], [0.0, 0.0, -3.0, 5.0, -2.0, 0.0], [0.0; 6], [0.0, 0.0, 0.5, -1.0, 0.5, 0.0]],
        [true, true] => &[[0.0, 0.0, 0.0, 10.0, -15.0, 6.0], [0.0, 1.0, 0.0, -6.0, 8.0, -3.0], [0.0, 0.0, 0.0, -4.0, 7.0, -3.0], [0.0, 0.0, 0.5, -1.5, 1.5, -0.5], [0.0, 0.0, 0.0, 0.5, -1.0, 0.5]],
    }
}
/// The `k`-th change of such a row of numbers at `u`.
fn poly(c: &[f64; 6], k: usize, u: f64) -> f64 { (k..6).rev().fold(0.0, |s, i| s * u + c[i] * (0..k).map(|j| (i - j) as f64).product::<f64>()) }

/// Solves `K x = b` for the free points of a spline through points, where each span adds `(2 1; 1 2) / h`, and 3 instead of 2 where the bend
/// at its other end is set. It is held at the others.
fn relax(h: &[f64], bend: [bool; 2], free: &[bool], closed: bool, b: &mut [Vec2]) {
    let (n, m) = (b.len(), h.len());
    let mut diag = vec![0.0; n];
    for (i, h) in h.iter().enumerate() {
        let j = (i + 1) % n;
        diag[i] += if bend[1] && i + 1 == m { 3.0 } else { 2.0 } / h;
        diag[j] += if bend[0] && i == 0 { 3.0 } else { 2.0 } / h;
    }
    for i in 0..n { if !free[i] { b[i] = Vec2::ZERO; } }
    // begins at a held point if there is one: then nothing goes round
    let from = if closed { (0..n).find(|&i| !free[i]) } else { Some(0) };
    let first = from.unwrap_or(0);
    let link = |i: usize| if (closed || i + 1 < n) && free[i] && free[(i + 1) % n] { 1.0 / h[i] } else { 0.0 };
    let at = |k: usize| (first + k) % n;
    let mut up = vec![0.0; n];
    // the closing link as a correction of rank one
    let g = if from.is_none() { link(at(n - 1)) } else { 0.0 };
    let mut turn = vec![0.0; n];
    if g != 0.0 { diag[at(0)] -= g; diag[at(n - 1)] -= g; turn[at(0)] = 1.0; turn[at(n - 1)] = 1.0; }
    for k in 0..n {
        let i = at(k);
        if !free[i] { continue; }
        if k > 0 {
            let q = at(k - 1);
            let l = if n > 1 && free[q] { link(q) } else { 0.0 };
            diag[i] -= l * up[q];
            let (bq, tq) = (b[q], turn[q]);
            b[i] -= bq * l;
            turn[i] -= tq * l;
        }
        b[i] = b[i] / diag[i];
        turn[i] /= diag[i];
        up[i] = if k + 1 < n { link(i) / diag[i] } else { 0.0 };
    }
    for k in (0..n.saturating_sub(1)).rev() {
        let (i, j) = (at(k), at(k + 1));
        if !free[i] { continue; }
        let (bj, tj) = (b[j], turn[j]);
        b[i] -= bj * up[i];
        turn[i] -= tj * up[i];
    }
    if g != 0.0 {
        let (s, t) = (b[at(0)] + b[at(n - 1)], turn[at(0)] + turn[at(n - 1)]);
        let f = s * (g / (1.0 + g * t));
        for i in 0..n { b[i] -= f * turn[i]; }
    }
}

impl Recipe {
    /// How many spans a spline through points has.
    fn legs(n: usize, closed: bool) -> usize { if closed { n } else { n - 1 } }

    /// Directions and lengths of a spline through points.
    pub fn fit(&self, p: &[Point2]) -> Fit {
        let Self::Through { n, handle, bend, closed } = self else { return Fit { h: vec![], d: vec![], s: [None; 2] } };
        let (n, m) = (*n, Self::legs(*n, *closed));
        let mut h: Vec<f64> = (0..m).map(|i| p[i].dist(p[(i + 1) % n])).collect();
        // two points in one place: a span of no length has no direction
        let least = (1e-9 * h.iter().sum::<f64>()).max(1e-12);
        for h in &mut h { *h = h.max(least); }
        let mut b = vec![Vec2::ZERO; n];
        // for the end `k` of a span: whether the bend at the other end of it is set
        let set = |i: usize, k: usize| if k == 1 { i == 0 && bend[0].is_some() } else { i + 1 == m && bend[1].is_some() };
        for i in 0..m { let r = (p[(i + 1) % n] - p[i]) * (3.0 / (h[i] * h[i])); for k in 0..2 { b[(i + k) % n] += if set(i, k) { r * 2.0 } else { r }; } }
        let mut s = [None; 2];
        for (k, i) in [(0, 0), (1, n - 1)] { if let (Some(q), Some(t)) = (bend[k], handle[i]) { s[k] = Some((p[q] - p[t] * 2.0 + p[i]) * 6.0); } }
        let mut f = Fit { h, d: vec![Vec2::ZERO; n], s };
        let free: Vec<bool> = handle.iter().map(Option::is_none).collect();
        for i in 0..n { if let Some(q) = handle[i] { f.d[i] = (p[q] - p[i]) * (3.0 / f.mean(i, n, *closed)); } }
        for i in 0..m { let j = (i + 1) % n; b[i] -= f.d[j] * (if set(i, 0) { 3.0 } else { 1.0 } / f.h[i]); b[j] -= f.d[i] * (if set(i, 1) { 3.0 } else { 1.0 } / f.h[i]); }
        if let Some(s) = f.s[0] { b[1] -= s / (2.0 * f.h[0] * f.h[0]); }
        if let Some(s) = f.s[1] { b[m - 1] += s / (2.0 * f.h[m - 1] * f.h[m - 1]); }
        relax(&f.h, bend.map(|b| b.is_some()), &free, *closed, &mut b);
        for i in 0..n { if free[i] { f.d[i] = b[i]; } }
        f
    }

    /// The curve through or near these points.
    pub fn curve(&self, p: &[Point2]) -> Curve {
        Curve::new(match self {
            Self::Ellipse => Shape::Ellipse { c: p[0], u: p[1] - p[0], v: p[2] - p[0] },
            Self::Through { n, handle, bend, .. } if bend.iter().any(Option::is_some) => {
                // of the fifth degree, which holds all kinds of spans
                let (n, f) = (*n, self.fit(p));
                let ends: Vec<f64> = std::iter::once(0.0).chain(f.h.iter().scan(0.0, |s, h| { *s += h; Some(*s) })).collect();
                let mut knots = vec![0.0; 6];
                for i in 1..n - 1 { for _ in 0..if handle[i].is_some() { 4 } else { 3 } { knots.push(ends[i]); } }
                knots.extend([ends[n - 1]; 6]);
                // the poles of each span by itself
                const OVER: [f64; 6] = [1.0, 5.0, 10.0, 10.0, 5.0, 1.0];
                let own: Vec<[Point2; 6]> = (0..n - 1).map(|i| {
                    let l = f.parts(p, i);
                    let c: [Vec2; 6] = std::array::from_fn(|k| l.iter().map(|(m, w)| *w * m[k]).fold(Vec2::ZERO, |a, b| a + b));
                    let choose = |a: usize, b: usize| (0..b).map(|j| (a - j) as f64 / (j + 1) as f64).product::<f64>();
                    std::array::from_fn(|k| p[i] + (0..=k).map(|j| c[j] * (choose(k, j) / OVER[j])).fold(Vec2::ZERO, |a, b| a + b))
                }).collect();
                let blossom = |i: usize, t: &[f64]| {
                    let mut b = own[i];
                    for (r, t) in t.iter().enumerate() { let s = (t - ends[i]) / f.h[i]; for k in 0..5 - r { b[k] = b[k] * (1.0 - s) + b[k + 1] * s; } }
                    b[0]
                };
                let count = knots.len() - 6;
                let mut poles: Vec<Point2> = (0..count).map(|j| {
                    let k = (j..j + 6).filter(|&k| knots[k + 1] > knots[k]).max_by(|&a, &b| (knots[a + 1] - knots[a]).total_cmp(&(knots[b + 1] - knots[b]))).unwrap_or(j);
                    blossom((ends.partition_point(|&e| e <= knots[k]) - 1).min(n - 2), &knots[j + 1..j + 6])
                }).collect();
                (poles[0], poles[count - 1]) = (p[0], p[n - 1]);
                Shape::Spline { degree: 5, knots, poles, weights: vec![] }
            }
            Self::Through { n, handle, .. } => {
                let (n, f) = (*n, self.fit(p));
                let m = f.h.len();
                let ends: Vec<f64> = std::iter::once(0.0).chain(f.h.iter().scan(0.0, |s, h| { *s += h; Some(*s) })).collect();
                let mut knots = vec![0.0; 4];
                // where nothing holds the direction the bend goes on smoothly as well
                for i in 1..m { knots.push(ends[i]); if handle[i].is_some() { knots.push(ends[i]); } }
                knots.extend([ends[m]; 4]);
                // the value of a span at any three numbers
                let blossom = |i: usize, t: [f64; 3]| {
                    let (j, h) = ((i + 1) % n, f.h[i]);
                    let mut b = [p[i], p[i] + f.d[i] * (h / 3.0), p[j] - f.d[j] * (h / 3.0), p[j]];
                    for (r, t) in t.into_iter().enumerate() { let s = (t - ends[i]) / h; for k in 0..3 - r { b[k] = b[k] * (1.0 - s) + b[k + 1] * s; } }
                    b[0]
                };
                let count = knots.len() - 4;
                let mut poles: Vec<Point2> = (0..count).map(|j| {
                    // the longest span it has a say in
                    let k = (j..j + 4).filter(|&k| knots[k + 1] > knots[k]).max_by(|&a, &b| (knots[a + 1] - knots[a]).total_cmp(&(knots[b + 1] - knots[b]))).unwrap_or(j);
                    let i = (ends.partition_point(|&e| e <= knots[k]) - 1).min(m - 1);
                    blossom(i, [knots[j + 1], knots[j + 2], knots[j + 3]])
                }).collect();
                (poles[0], poles[count - 1]) = (p[0], p[m % n]);
                Shape::Spline { degree: 3, knots, poles, weights: vec![] }
            }
            Self::Pulled { degree, knots, weights, closed: false } => Shape::Spline { degree: *degree, knots: knots.clone(), poles: p.to_vec(), weights: weights.clone() },
            Self::Pulled { degree, knots, weights, closed: true } => {
                let round = |l: usize| l % p.len();
                let count = knots.len() - degree - 1;
                let open = Curve::new(Shape::Spline { degree: *degree, knots: knots.clone(), poles: (0..count).map(|i| p[round(i)]).collect(), weights: if weights.is_empty() { vec![] } else { (0..count).map(|i| weights[round(i)]).collect() } });
                let [a, b] = open.domain();
                let mut shape = open.part(a, b);
                if let Shape::Spline { poles, .. } = &mut shape { let l = poles.len() - 1; poles[l] = poles[0]; }
                shape
            }
        })
    }

    /// How the sum of a place on the curve times `w[0]`, its first change times `w[1]` and its second times `w[2]` changes with each point.
    /// Within a span it stays at the same part of it. `t` counts as in the curve itself. Adds to `out`.
    pub fn pull(&self, p: &[Point2], t: f64, w: [Vec2; 3], out: &mut [Vec2]) {
        match self {
            Self::Ellipse => {
                let (s, k) = t.sin_cos();
                let (a, b) = (w[0] * k - w[1] * s - w[2] * k, w[0] * s + w[1] * k - w[2] * s);
                out[0] += w[0] - a - b;
                out[1] += a;
                out[2] += b;
            }
            Self::Pulled { degree, knots, weights, closed } => {
                let n = p.len();
                let (a, b) = (knots[*degree], knots[knots.len() - 1 - degree]);
                let t = if *closed && !(t >= a && t <= b) { a + (t - a).rem_euclid(b - a) } else { t.clamp(a, b) };
                let mut f = basis(*degree, knots, t);
                if !weights.is_empty() {
                    let round: Vec<f64> = (0..knots.len() - degree - 1).map(|i| weights[i % n]).collect();
                    weigh(&mut f, *degree, &round);
                }
                for j in 0..=*degree { out[(f.first + j) % n] += w[0] * f.n[0][j] + w[1] * f.n[1][j] + w[2] * f.n[2][j]; }
            }
            Self::Through { n, handle, bend, closed } => {
                let (n, closed, f) = (*n, *closed, self.fit(p));
                let m = f.h.len();
                // which span, and how far along it
                let all: f64 = f.h.iter().sum();
                let mut s = if closed && !(t > -1e-12 * all && t < (1.0 + 1e-12) * all) { t.rem_euclid(all) } else { t.clamp(0.0, all) };
                let mut i = 0;
                while i + 1 < m && s >= f.h[i] { s -= f.h[i]; i += 1; }
                let (j, h) = ((i + 1) % n, f.h[i]);
                let u = (s / h).clamp(0.0, 1.0);
                let v = p[j] - p[i];
                let l = f.parts(p, i);
                // S = p + v·a + h (d·b + e·c) + s·x + t·y, and the same for its changes, which go with 1/h and 1/h²
                let [a, b, c, x, y] = [0, 1, 2, 3, 4].map(|m| [0, 1, 2].map(|k| poly(&l[m].0, k, u)));
                let (d, e) = (f.d[i], f.d[j]);
                let mut of_v = Vec2::ZERO;
                let mut slack = vec![Vec2::ZERO; n];
                let mut of_h = vec![0.0; m];
                let mut of_s = [Vec2::ZERO; 2];
                for k in 0..3 {
                    let q = h.powi(k as i32);
                    of_v += w[k] * (a[k] / q);
                    slack[i] += w[k] * (b[k] * h / q);
                    slack[j] += w[k] * (c[k] * h / q);
                    let k0 = k as f64;
                    of_h[i] += w[k].dot(v * a[k] + l[3].1 * x[k] + l[4].1 * y[k]) * -k0 / (q * h) + w[k].dot(d * b[k] + e * c[k]) * (1.0 - k0) / q;
                    of_s[0] += w[k] * (x[k] / q);
                    of_s[1] += w[k] * (y[k] / q);
                }
                out[i] += w[0] - of_v;
                out[j] += of_v;
                // the directions hang on each other and on all points: what each says about them goes back the same way
                let free: Vec<bool> = handle.iter().map(Option::is_none).collect();
                let mut l = slack.clone();
                relax(&f.h, bend.map(|b| b.is_some()), &free, closed, &mut l);
                for (k, &h) in f.h.iter().enumerate() {
                    let q = (k + 1) % n;
                    let (x, y, v) = (l[k], l[q], p[q] - p[k]);
                    let (d, e) = (f.d[k], f.d[q]);
                    // what the span says at its first point, and at its last: twice as much of the way where the bend at the other end is set
                    let (sx, sy) = (if k + 1 == m { f.s[1] } else { None }, if k == 0 { f.s[0] } else { None });
                    let (gx, gy) = (if sx.is_some() { 2.0 } else { 1.0 }, if sy.is_some() { 2.0 } else { 1.0 });
                    let r = (x * gx + y * gy) * (3.0 / (h * h));
                    out[q] += r;
                    out[k] -= r;
                    of_h[k] += (x * gx + y * gy).dot(v) * (-6.0 / (h * h * h));
                    of_h[k] += (x.dot(if sx.is_some() { (d + e) * 3.0 } else { d * 2.0 + e }) + y.dot(if sy.is_some() { (d + e) * 3.0 } else { d + e * 2.0 })) / (h * h);
                    if let Some(s) = sx { of_h[k] -= x.dot(s) / (h * h * h); of_s[1] += x / (2.0 * h * h); }
                    if let Some(s) = sy { of_h[k] += y.dot(s) / (h * h * h); of_s[0] -= y / (2.0 * h * h); }
                    if !free[k] { slack[k] -= y * (if sy.is_some() { 3.0 } else { 1.0 } / h); }
                    if !free[q] { slack[q] -= x * (if sx.is_some() { 3.0 } else { 1.0 } / h); }
                }
                for (k, i) in [(0, 0), (1, n - 1)] {
                    let (Some(q), Some(t)) = (bend[k], handle[i]) else { continue };
                    let r = of_s[k] * 6.0;
                    out[q] += r;
                    out[t] -= r * 2.0;
                    out[i] += r;
                }
                for k in 0..n {
                    let Some(q) = handle[k] else { continue };
                    let g = f.mean(k, n, closed);
                    let r = slack[k] * (3.0 / g);
                    out[q] += r;
                    out[k] -= r;
                    let s = -slack[k].dot(f.d[k]) / g;
                    match f.beside(k, n, closed) { [Some(a), Some(b)] => { of_h[a] += s / 2.0; of_h[b] += s / 2.0; } [a, b] => if let Some(a) = a.or(b) { of_h[a] += s; } }
                }
                for (k, s) in of_h.into_iter().enumerate() {
                    let q = (k + 1) % n;
                    let r = (p[q] - p[k]) * (s / f.h[k]);
                    out[q] += r;
                    out[k] -= r;
                }
            }
        }
    }

    /// At its two ends: the point there, the one that gives the direction, and the one that gives the bend then. `None` where these are not all its own.
    pub fn last(&self, all: usize) -> Option<Vec<[usize; 3]>> {
        match self {
            Self::Pulled { degree: 2.., closed: false, .. } if all > 3 => Some(vec![[0, 1, 2], [all - 1, all - 2, all - 3]]),
            Self::Through { n, handle, bend, closed: false } => Some([(0, bend[0]), (*n - 1, bend[1])].into_iter().filter_map(|(i, b)| Some([i, handle[i]?, b?])).collect()),
            _ => None,
        }
    }
    /// Where the handle of point `k` ends that changes nothing.
    pub fn handle_at(&self, p: &[Point2], k: usize, n: usize, closed: bool) -> Point2 { let f = self.fit(p); p[k] + f.d[k] * (f.mean(k, n, closed) / 3.0) }
    /// Where the point for the bend at the first or the last point goes so that nothing changes. There has to be a handle.
    pub fn bend_at(&self, p: &[Point2], last: bool) -> Option<Point2> {
        let Self::Through { n, handle, closed: false, .. } = self else { return None };
        let (i, c) = (if last { *n - 1 } else { 0 }, self.curve(p));
        let h = if last { p[n - 2] } else { p[1] }.dist(p[i]);
        Some(p[handle[i]?] * 2.0 - p[i] + c.eval(c.domain()[usize::from(last)])[2] * (h * h / 6.0))
    }
    /// Whether one of these points comes twice: that makes a curve close in itself or stand still. Only one that is pulled may end where it begins.
    pub fn doubles<P: PartialEq>(&self, p: &[P]) -> bool {
        let ring = matches!(self, Self::Pulled { closed: false, .. }) && p.len() > 3 && p.first() == p.last();
        (1..p.len() - usize::from(ring)).any(|i| p[..i].contains(&p[i]))
    }
    /// What is wrong with it for so many points, in words.
    pub fn wrong(&self, count: usize) -> Option<Said> {
        match self {
            Self::Ellipse => (count != 3).then_some(say!("An ellipse has three points.")),
            Self::Through { n, handle, bend, closed } => {
                let mut l: Vec<usize> = handle.iter().chain(bend).flatten().copied().collect();
                if bend.iter().any(Option::is_some) && *closed || (0..2).any(|k| bend[k].is_some() && handle.get(k * (n.max(&1) - 1)).copied().flatten().is_none()) { return Some(say!("The bend of this curve is set where it has no direction.")); }
                l.sort_unstable();
                (*n < if *closed { 3 } else { 2 } || handle.len() != *n || l.iter().copied().ne(*n..count)).then_some(say!("The handles of this curve do not belong to its points."))
            }
            Self::Pulled { degree, knots, weights, closed } => {
                let (d, all) = (*degree, if *closed { count + degree } else { count });
                if !(1..=DEGREE).contains(&d) || count < 2 || all < d + 1 { return Some(say!("A curve needs at least one more point than its degree, and that is 1 to 25.")); }
                if knots.len() != all + d + 1 || knots.iter().any(|k| !k.is_finite()) || knots.windows(2).any(|w| w[1] < w[0]) || !(knots[all] > knots[d]) { return Some(say!("The knots of this curve do not fit its points.")); }
                if !*closed && (knots[d] > knots[0] || knots[all + d] > knots[all]) { return Some(say!("The knots of this curve do not hold its ends.")); }
                // a knot too often in the middle would tear it
                if knots[1..knots.len() - 1].windows(d + 1).any(|w| w[d] <= w[0] && w[0] > knots[d] && w[0] < knots[all]) { return Some(say!("The knots of this curve tear it apart.")); }
                (!weights.is_empty() && (weights.len() != count || weights.iter().any(|w| !(*w > 0.0 && w.is_finite())))).then_some(say!("The weights of a curve have to be more than zero, one for each point."))
            }
        }
    }
    /// Whether the curve runs through the point with this number of so many.
    pub fn runs_through(&self, k: usize, all: usize) -> bool {
        match self { Self::Ellipse => k > 0, Self::Through { n, .. } => k < *n, Self::Pulled { closed, .. } => !closed && (k == 0 || k + 1 == all) }
    }
    /// Two of its points that show the direction where it runs through point `k`, if there are such.
    pub fn stem(&self, k: usize, all: usize) -> Option<[usize; 2]> {
        match self {
            Self::Ellipse => None,
            Self::Through { handle, .. } => handle.get(k).copied().flatten().map(|h| [k, h]),
            Self::Pulled { closed: true, .. } => None,
            Self::Pulled { .. } => if k == 0 { Some([0, 1]) } else { Some([all - 2, all - 1]) },
        }
    }
    /// Where along the curve a point lies that it runs through by itself: `None` for one that only pulls.
    pub fn knot(&self, p: &[Point2], k: usize) -> Option<f64> {
        match self {
            Self::Ellipse => match k { 1 => Some(0.0), 2 => Some(TAU / 4.0), _ => None },
            Self::Through { n, .. } => (k < *n).then(|| self.fit(p).h[..k].iter().sum()),
            Self::Pulled { degree, knots, closed: false, .. } => if k == 0 { Some(knots[*degree]) } else if k + 1 == p.len() { Some(knots[knots.len() - 1 - degree]) } else { None },
            Self::Pulled { .. } => None,
        }
    }
}

impl Fit {
    /// What the span `i` is made of, each with its numbers.
    fn parts(&self, p: &[Point2], i: usize) -> [(&'static [f64; 6], Vec2); 5] {
        let (j, h) = ((i + 1) % p.len().min(self.d.len()), self.h[i]);
        let s = [if i == 0 { self.s[0] } else { None }, if i + 1 == self.h.len() { self.s[1] } else { None }];
        let m = mould(s.map(|s| s.is_some()));
        [(&m[0], p[j] - p[i]), (&m[1], self.d[i] * h), (&m[2], self.d[j] * h), (&m[3], s[0].unwrap_or(Vec2::ZERO)), (&m[4], s[1].unwrap_or(Vec2::ZERO))]
    }
    /// The spans before and after a point.
    fn beside(&self, i: usize, n: usize, closed: bool) -> [Option<usize>; 2] {
        [if i > 0 { Some(i - 1) } else if closed { Some(n - 1) } else { None }, Some(i).filter(|&i| i < self.h.len())]
    }
    /// How long the spans beside a point are on average. A handle counts in thirds of it, so at an end it is the next pole.
    fn mean(&self, i: usize, n: usize, closed: bool) -> f64 {
        let l = self.beside(i, n, closed);
        let k = l.iter().flatten().count().max(1) as f64;
        l.into_iter().flatten().map(|i| self.h[i]).sum::<f64>() / k
    }
}

/// Knots for a spline pulled by `n` points: evenly spread, and at both ends as often as it takes to begin and end there.
pub fn even_knots(n: usize, degree: usize, closed: bool) -> Vec<f64> {
    if closed { return (0..n + 2 * degree + 1).map(|i| i as f64 - degree as f64).collect(); }
    let last = (n - degree) as f64;
    (0..n + degree + 1).map(|i| (i as f64 - degree as f64).clamp(0.0, last)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Numbers that look like chance and are the same every time.
    struct Dice(u64);
    impl Dice {
        fn next(&mut self) -> f64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) as f64 / (1u64 << 53) as f64 }
        fn point(&mut self) -> Point2 { Point2::new(self.next() * 100.0, self.next() * 60.0) }
    }

    fn some() -> Vec<(Recipe, Vec<Point2>)> {
        let mut d = Dice(0x9e37_79b9_7f4a_7c15);
        let mut l = vec![(Recipe::Ellipse, vec![Point2::new(3.0, 4.0), Point2::new(33.0, 14.0), Point2::new(0.0, 13.0)])];
        for n in 2..9 {
            for closed in [false, true] {
                if closed && n < 3 { continue; }
                for some in 0..3 {
                    let mut p: Vec<Point2> = (0..n).map(|_| d.point()).collect();
                    let mut handle = vec![None; n];
                    for (i, h) in handle.iter_mut().enumerate() { if some == 1 && (i == 0 || i == n - 1) || some == 2 && d.next() < 0.5 { *h = Some(p.len()); let q = p[i] + d.point() * 0.3; p.push(q); } }
                    let mut bend = [None; 2];
                    if !closed { for (k, i) in [(0, 0), (1, n - 1)] { if let Some(t) = handle[i] && d.next() < 0.7 { bend[k] = Some(p.len()); p.push(p[t] + (d.point() - Vec2::new(50.0, 30.0)) * 0.3); } } }
                    l.push((Recipe::Through { n, handle, bend, closed }, p));
                }
                for degree in 1..5.min(n) {
                    let p: Vec<Point2> = (0..n).map(|_| d.point()).collect();
                    let knots = even_knots(n, degree, closed);
                    l.push((Recipe::Pulled { degree, knots: knots.clone(), weights: vec![], closed }, p.clone()));
                    let weights = (0..n).map(|_| 0.3 + 2.0 * d.next()).collect();
                    l.push((Recipe::Pulled { degree, knots, weights, closed }, p));
                }
            }
        }
        l
    }

    #[test]
    fn goes_through_its_points_and_never_jumps() {
        for (r, p) in some() {
            let c = r.curve(&p);
            for k in 0..p.len() { if let Some(t) = r.knot(&p, k) { assert!(c.at(t).dist(p[k]) < 1e-9, "{r:?} misses point {k}"); } }
            if let Shape::Spline { knots, .. } = &c.shape {
                let smooth = matches!(&r, Recipe::Through { handle, closed, .. } if handle.iter().skip(1).rev().skip(usize::from(!closed)).all(Option::is_none));
                for &t in knots { if t > c.domain()[0] && t < c.domain()[1] {
                    let (a, b) = (c.eval(t - 1e-9), c.eval(t + 1e-9));
                    assert!(a[0].dist(b[0]) < 1e-5);
                    if let Recipe::Through { .. } = r { assert!(a[1].dist(b[1]) < 1e-5); }
                    if smooth { assert!(a[2].dist(b[2]) < 1e-5, "{r:?} {p:?} at {t}: {a:?} {b:?} {knots:?}"); }
                } }
                if let (Recipe::Through { closed: true, handle, .. }, [a, b]) = (&r, c.domain()) {
                    assert!(c.eval(a)[1].dist(c.eval(b)[1]) < 1e-9 && (handle[0].is_some() || c.eval(a)[2].dist(c.eval(b)[2]) < 1e-9));
                }
            }
        }
    }

    #[test]
    fn slopes_are_those_of_the_curve() {
        for (r, p) in some() {
            let c = r.curve(&p);
            let [a, b] = c.domain();
            for f in [0.0, 0.13, 0.41, 0.77, 1.0] {
                let t = a + (b - a) * f;
                let h = 1e-6 * (b - a);
                if f > 0.0 && f < 1.0 {
                    let (x, y, m) = (c.eval(t - h), c.eval(t + h), c.eval(t));
                    for k in 0..2 { let d = (y[k] - x[k]) / (2.0 * h); assert!(d.dist(m[k + 1]) < 1e-3 * (1.0 + d.norm()), "{r:?} {k} {f}: {d:?} {:?}", m[k + 1]); }
                }
                // with each point, at the same part of the same span
                let w = [Vec2::new(0.3, -0.8), Vec2::new(0.5, 0.2), Vec2::new(-0.4, 0.9)];
                let mut g = vec![Vec2::ZERO; p.len()];
                r.pull(&p, t, w, &mut g);
                let was = r.fit(&p);
                let place = |now: &[Point2]| {
                    let t = if let Recipe::Through { .. } = r {
                        let new = r.fit(now);
                        let mut s = t;
                        let mut i = 0;
                        while i + 1 < was.h.len() && s >= was.h[i] { s -= was.h[i]; i += 1; }
                        new.h[..i].iter().sum::<f64>() + s / was.h[i] * new.h[i]
                    } else { t };
                    let e = r.curve(now).eval(t);
                    e[0].dot(w[0]) + e[1].dot(w[1]) + e[2].dot(w[2])
                };
                for i in 0..p.len() {
                    for axis in [Vec2::new(1.0, 0.0), Vec2::new(0.0, 1.0)] {
                        let (mut q, mut s) = (p.clone(), p.clone());
                        (q[i], s[i]) = (p[i] + axis * 1e-5, p[i] - axis * 1e-5);
                        let d = (place(&q) - place(&s)) / 2e-5;
                        assert!((d - g[i].dot(axis)).abs() < 1e-4 * (1.0 + d.abs()), "{r:?} at {f}, point {i}: {d} is not {}", g[i].dot(axis));
                    }
                }
            }
        }
    }

    #[test]
    fn a_part_is_the_same_curve() {
        for (r, p) in some() {
            let c = r.curve(&p);
            let [a, b] = c.domain();
            let w = b - a;
            for (f, g) in [(0.0, 1.0), (0.2, 0.7), (0.0, 0.33), (0.61, 1.0), (0.8, 1.3)] {
                if g > 1.0 && c.round().is_none() { continue; }
                let (s, e) = (a + f * w, a + g * w);
                let q = Curve::new(c.part(s, e));
                for k in 0..=20 {
                    let t = s + (e - s) * f64::from(k) / 20.0;
                    assert!(q.at(t).dist(c.at(t)) < 1e-9, "{r:?} {f} {g} at {t}: {:?} {:?}", q.at(t), c.at(t));
                }
            }
        }
    }

    #[test]
    fn beads_hold_the_curve() {
        for (r, p) in some() {
            let c = r.curve(&p);
            let l = c.beads();
            assert!(l.len() < 400, "{r:?} has {} beads", l.len());
            assert!(l.windows(2).all(|w| w[0].t[1] == w[1].t[0]) && l[0].t[0] == c.domain()[0] && l[l.len() - 1].t[1] == c.domain()[1]);
            for g in l {
                let (lo, hi) = (g.a.min(g.b), g.a.max(g.b));
                for k in 0..=8 {
                    let q = c.at(g.t[0] + (g.t[1] - g.t[0]) * f64::from(k) / 8.0);
                    assert!(to_line(q, g.a, g.b) <= g.off + 1e-9, "{r:?}");
                    assert!(q.x > lo.x - 1e-6 && q.y > lo.y - 1e-6 && q.x < hi.x + 1e-6 && q.y < hi.y + 1e-6, "{r:?} {g:?} {q:?}");
                }
            }
        }
    }

    #[test]
    fn finds_the_nearest_place() {
        let mut d = Dice(77);
        for (r, p) in some() {
            let c = r.curve(&p);
            let [a, b] = c.domain();
            for _ in 0..20 {
                let q = d.point() * 1.4 - Vec2::new(20.0, 10.0);
                let t = c.nearest(q, a, b);
                let best = (0..=4000).map(|i| c.at(a + (b - a) * f64::from(i) / 4000.0).dist(q)).fold(f64::INFINITY, f64::min);
                assert!(c.at(t).dist(q) <= best + 1e-9, "{r:?} {q:?}: {} but {best}", c.at(t).dist(q));
            }
        }
    }

    #[test]
    fn lengths_add_up() {
        let c = Curve::new(Shape::Ellipse { c: Point2::ZERO, u: Vec2::new(30.0, 0.0), v: Vec2::new(0.0, 10.0) });
        assert!((c.length(0.0, TAU) - 133.648_932_208_8).abs() < 1e-6, "{}", c.length(0.0, TAU));
        for (r, p) in some() {
            let c = r.curve(&p);
            let [a, b] = c.domain();
            let n = 20000;
            let l: f64 = (0..n).map(|i| c.at(a + (b - a) * f64::from(i) / f64::from(n)).dist(c.at(a + (b - a) * f64::from(i + 1) / f64::from(n)))).sum();
            assert!((c.length(a, b) - l).abs() < 1e-3 * l, "{r:?} {} {l}", c.length(a, b));
        }
    }
}
