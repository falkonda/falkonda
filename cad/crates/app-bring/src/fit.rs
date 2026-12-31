//! Finds the line, the arc or the smooth curve behind what other programs write as something else: circles made of Bézier curves, and
//! rows of points.
use crate::shape::{Shape, round};
use app_sketch::Point2;
use kern_math::Vec2;
use std::f64::consts::TAU;

/// A cubic Bézier curve.
pub type Cubic = [Point2; 4];

pub fn on_cubic(b: &Cubic, t: f64) -> Point2 { let u = 1.0 - t; b[0] * (u * u * u) + b[1] * (3.0 * u * u * t) + b[2] * (3.0 * u * t * t) + b[3] * (t * t * t) }

/// The circle through three places, unless they lie in a row.
pub fn circle(a: Point2, b: Point2, c: Point2) -> Option<(Point2, f64)> {
    let (u, v) = (b - a, c - a);
    let d = 2.0 * u.cross(v);
    if d.abs() < 1e-12 * (u.norm2() + v.norm2()) { return None; }
    let o = Vec2::new(v.y * u.norm2() - u.y * v.norm2(), u.x * v.norm2() - v.x * u.norm2()) * (1.0 / d);
    Some((a + o, o.norm()))
}

/// A line or an arc, if all of these places in a row are no further than `tol` from it. Its ends are the first and the last.
fn simple(p: &[Point2], tol: f64) -> Option<Shape> {
    let (a, b) = (p[0], p[p.len() - 1]);
    let d = b - a;
    let long = d.norm();
    if long > 0.0 && p.iter().all(|q| (*q - a).cross(d).abs() <= tol * long && (*q - a).dot(d) > -tol * long && (*q - b).dot(d) < tol * long) { return Some(Shape::Line { a, b }); }
    let m = p[p.len() / 2];
    let (c, r) = circle(a, m, b)?;
    if r > 1e5 * long.max(m.dist(a)) || p.iter().any(|q| (q.dist(c) - r).abs() > tol) { return None; }
    // it runs on in one direction and less than all the way round
    let left = (m - a).cross(b - m) > 0.0;
    let mut turn = 0.0;
    for w in p.windows(2) { let s = (w[0] - c).cross(w[1] - c).atan2((w[0] - c).dot(w[1] - c)); if (s > 0.0) != left && s.abs() * r > tol { return None; } turn += s; }
    (turn.abs() < TAU - 1e-6).then(|| if left { Shape::Arc { c, r, a, b } } else { Shape::Arc { c, r, a: b, b: a } })
}

/// A spline as what it really is, where that is a line, an arc or a circle. Otherwise as it was.
pub fn plain(s: Shape) -> Shape {
    let Shape::Spline { degree, knots, poles, weights } = &s else { return s };
    if *degree == 1 && poles.len() == 2 { return Shape::Line { a: poles[0], b: poles[1] }; }
    let Some(g) = s.piece() else { return s };
    let n = 8 * (knots.len() - 2 * degree);
    let p: Vec<Point2> = (0..=n).map(|i| g.at(i as f64 / n as f64).0).collect();
    let long: f64 = p.windows(2).map(|w| w[0].dist(w[1])).sum();
    let closed = p[0].dist(p[n]) < 1e-9 * long;
    // a straight one has all its poles in a row; how fast it runs along does not matter
    if closed && let Some((c, r)) = circle(p[0], p[n / 3], p[2 * n / 3]) && !weights.is_empty() && p.iter().all(|q| (q.dist(c) - r).abs() < 1e-7 * r) { return Shape::Circle { c, r }; }
    if closed { return s; }
    simple(&p, 1e-7 * long).unwrap_or(s)
}

/// A row of Bézier curves, each beginning where the one before ends, as few exact shapes. `tol` is how far a circle may be from the curves
/// that stand for it: programs that only know Bézier curves write them up to 0.03 % beside.
pub fn cubics(row: &[Cubic], closed: bool, tol: f64) -> Vec<Shape> {
    #[derive(Clone)]
    enum Bit { Arc { c: Point2, r: f64, a: Point2, b: Point2, left: bool, turn: f64 }, Line(Point2, Point2), Free(Vec<Cubic>) }
    let mut out: Vec<Bit> = vec![];
    for b in row {
        let far = b.iter().map(|p| p.dist(b[0])).fold(0.0, f64::max);
        if far < 1e-12 { continue; }
        let p: Vec<Point2> = (0..=12).map(|i| on_cubic(b, f64::from(i) / 12.0)).collect();
        out.push(match simple(&p, 1e-9 * far) {
            Some(Shape::Line { a, b }) => Bit::Line(a, b),
            _ => match arc_of(b, &p, tol) { Some((c, r, left, turn)) => Bit::Arc { c, r, a: b[0], b: b[3], left, turn }, None => Bit::Free(vec![*b]) },
        });
    }
    // what goes on in the same way is one
    let on = |x: &Bit, y: &Bit| -> Option<Bit> {
        match (x, y) {
            (Bit::Line(a, b), Bit::Line(p, q)) => { let (u, v) = (*b - *a, *q - *p); (u.cross(v).abs() < 1e-9 * u.norm() * v.norm() && u.dot(v) > 0.0).then_some(Bit::Line(*a, *q)) }
            (Bit::Arc { c, r, a, left, turn, .. }, Bit::Arc { c: d, r: s, b, left: l, turn: t, .. }) => {
                let near = 4e-4 * r + tol * 1e-3;
                (c.dist(*d) < 2.0 * near && (r - s).abs() < near && left == l && turn + t < TAU + 1e-3).then(|| { let (w, z) = (turn / (turn + t), t / (turn + t)); Bit::Arc { c: *c * w + *d * z, r: r * w + s * z, a: *a, b: *b, left: *left, turn: turn + t } })
            }
            (Bit::Free(l), Bit::Free(m)) => { let (e, s) = (l[l.len() - 1], m[0]); smooth(&e, &s).then(|| Bit::Free(l.iter().chain(m).copied().collect())) }
            _ => None,
        }
    };
    let mut l: Vec<Bit> = vec![];
    for b in out { match l.last().and_then(|x| on(x, &b)) { Some(x) => { if let Some(e) = l.last_mut() { *e = x; } } None => l.push(b) } }
    while closed && l.len() > 1 { let Some(x) = on(&l[l.len() - 1], &l[0]) else { break }; l.pop(); l[0] = x; }
    l.into_iter().filter_map(|b| Some(match b {
        Bit::Line(a, b) => Shape::Line { a, b },
        Bit::Arc { c, r, turn, .. } if turn > TAU - 1e-3 => Shape::Circle { c, r },
        Bit::Arc { c, r, a, b, left, .. } => { let (a, b) = if left { (a, b) } else { (b, a) }; let c = middle(c, a, b); Shape::Arc { c, r: r.max(a.dist(b) / 2.0), a, b } }
        Bit::Free(l) => ellipse_of(&l, tol).unwrap_or_else(|| one_spline(&l)),
    })).collect()
}
/// The centre moved so that both ends are equally far from it.
fn middle(c: Point2, a: Point2, b: Point2) -> Point2 { let d = b - a; if d.norm2() < 1e-24 { return c; } let m = (a + b) * 0.5; m + d.perp() * ((c - m).dot(d.perp()) / d.norm2()) }

/// Whether the second goes on in the direction of the first.
fn smooth(x: &Cubic, y: &Cubic) -> bool { let (u, v) = (x[3] - x[2], y[1] - y[0]); u.norm() > 1e-9 * x[3].dist(x[0]) && v.norm() > 1e-9 * y[3].dist(y[0]) && u.cross(v).abs() < 1e-3 * u.norm() * v.norm() && u.dot(v) > 0.0 }

/// The arc that a Bézier curve stands for: its centre, radius, whether it runs to the left, and how far round.
fn arc_of(b: &Cubic, p: &[Point2], tol: f64) -> Option<(Point2, f64, bool, f64)> {
    let (u, v) = (b[1] - b[0], b[2] - b[3]);
    let (h, k) = (u.norm(), v.norm());
    if h < 1e-12 || k < 1e-12 || (h - k).abs() > 2e-3 * h { return None; }
    // both ends leave square to the way to the centre
    let d = b[3] - b[0];
    let left = u.cross(d) > 0.0;
    let (n, m) = if left { (u.perp(), v.perp() * -1.0) } else { (u.perp() * -1.0, v.perp()) };
    let q = n.cross(m);
    let c = if q.abs() > 1e-6 * h * k { b[0] + n * (d.cross(m) / q) } else if n.dot(m) < 0.0 { (b[0] + b[3]) * 0.5 } else { return None };
    let r = (b[0].dist(c) + b[3].dist(c)) / 2.0;
    let turn = (b[0] - c).cross(b[3] - c).atan2((b[0] - c).dot(b[3] - c));
    let turn = if left { turn.rem_euclid(TAU) } else { (-turn).rem_euclid(TAU) };
    if turn < 0.02 || turn > 0.51 * TAU || r > 1e5 { return None; }
    // the best such curve strays by this much of its radius, 0.027 % for a quarter
    let stray = (6e-4 * (turn / (TAU / 4.0)).powi(6)).max(3e-5) * r;
    let limit = stray.min(tol.max(1e-9 * r));
    ((b[0].dist(c) - b[3].dist(c)).abs() < limit && p.iter().all(|q| (q.dist(c) - r).abs() < limit)).then_some((c, r, left, turn))
}

/// Four quarters that together are an ellipse.
fn ellipse_of(l: &[Cubic], tol: f64) -> Option<Shape> {
    if l.len() != 4 || l[0][0].dist(l[3][3]) > 1e-6 { return None; }
    let c = (l[0][0] + l[2][0]) * 0.5;
    let (u, v) = (l[0][0] - c, l[1][0] - c);
    if (l[1][0] + l[3][0]).dist(c * 2.0) > 1e-4 * u.norm() { return None; }
    let (q, big) = (u.cross(v), u.norm().max(v.norm()));
    if q.abs() < 1e-6 * big * big { return None; }
    // on the circle that the ellipse is made of all of them have to be at 1
    let off = |p: Point2| { let w = p - c; let (s, t) = (w.cross(v) / q, u.cross(w) / q); (s.hypot(t) - 1.0).abs() };
    let limit = 6e-4f64.min(tol / big.max(1e-12)).max(1e-9);
    l.iter().all(|b| (0..=8).all(|i| off(on_cubic(b, f64::from(i) / 8.0)) < limit)).then(|| round(c, u, v, 0.0, TAU)).flatten()
}

/// Bézier curves that go on smoothly as one spline, exactly the same. Where two meet, the knots are set so that the speed does not jump.
pub fn one_spline(l: &[Cubic]) -> Shape {
    let (mut knots, mut poles) = (vec![0.0; 4], vec![l[0][0], l[0][1], l[0][2]]);
    let mut h = l[0][0].dist(l[0][3]).max(1e-6);
    let mut t = h;
    for w in l.windows(2) {
        let (a, b) = (w[0][3].dist(w[0][2]), w[1][1].dist(w[1][0]));
        // the pole between them lies on the line of its neighbours now and is not needed any more
        h *= b / a;
        knots.extend([t, t]);
        poles.extend([w[1][1], w[1][2]]);
        t += h;
    }
    knots.extend([t; 4]);
    poles.push(l[l.len() - 1][3]);
    // from 0 to 1, so that very unequal ones do no harm
    for k in &mut knots { *k /= t; }
    Shape::Spline { degree: 3, knots, poles, weights: vec![] }
}

// ---- rows of points ----

/// The shapes behind a row of points that lie no further than about `tol` from them: lines, arcs, and smooth curves between corners.
pub fn fit(p: &[Point2], closed: bool, tol: f64) -> Vec<Shape> {
    let mut p: Vec<Point2> = p.to_vec();
    p.dedup_by(|a, b| a.dist(*b) < 1e-9);
    if closed && p.len() > 1 && p[0].dist(p[p.len() - 1]) < 1e-9 { p.pop(); }
    if p.len() < 2 { return vec![]; }
    if closed && p.len() > 5 && let Some(s) = whole(&p, tol) { return vec![s]; }
    let mut cuts = corners(&p, closed, tol);
    if closed {
        // begins at a corner; without one anywhere
        let first = cuts.first().copied().unwrap_or(0);
        p.rotate_left(first);
        for c in &mut cuts { *c -= first; }
        p.push(p[0]);
        if cuts.is_empty() { cuts.push(0); }
        cuts.push(p.len() - 1);
    } else { cuts.insert(0, 0); cuts.push(p.len() - 1); cuts.dedup(); }
    let bare = closed && cuts.len() == 2;
    cuts.windows(2).flat_map(|w| between(&p[w[0]..=w[1]], bare, tol)).collect()
}

/// A circle or an ellipse all the way round.
fn whole(p: &[Point2], tol: f64) -> Option<Shape> {
    let n = p.len() as f64;
    let m = p.iter().fold(Vec2::ZERO, |s, q| s + *q) * (1.0 / n);
    // x² + y² = a x + b y + c, for the least sum of squares
    let (mut a, mut b) = ([[0.0; 3]; 3], [0.0; 3]);
    for q in p { let v = *q - m; let (row, z) = ([v.x, v.y, 1.0], v.norm2()); for i in 0..3 { for j in 0..3 { a[i][j] += row[i] * row[j]; } b[i] += row[i] * z; } }
    let s = solve(a, b)?;
    let c = Vec2::new(s[0] / 2.0, s[1] / 2.0);
    let r = (s[2] + c.norm2()).max(0.0).sqrt();
    // all the way round, not only a part of it
    let turn: f64 = (0..p.len()).map(|i| { let (u, v) = (p[i] - m - c, p[(i + 1) % p.len()] - m - c); u.cross(v).atan2(u.dot(v)) }).sum();
    if (turn.abs() - TAU).abs() > 1e-3 { return None; }
    // the corners between the points must not matter either: a square is no circle
    let half = |i: usize| (p[i] + p[(i + 1) % p.len()]) * 0.5;
    let good = |off: &dyn Fn(Point2) -> f64| (0..p.len()).all(|i| off(p[i]) <= tol && off(half(i)) <= 1.5 * tol);
    if r > tol * 3.0 && good(&|q| (q.dist(m + c) - r).abs()) { return Some(Shape::Circle { c: m + c, r }); }
    // the same with an ellipse about the middle of the area
    let area2: f64 = (0..p.len()).map(|i| (p[i] - m).cross(p[(i + 1) % p.len()] - m)).sum();
    if area2.abs() < 1e-12 { return None; }
    let (mut c, mut xx, mut xy, mut yy) = (Vec2::ZERO, 0.0, 0.0, 0.0);
    for i in 0..p.len() {
        let (u, v) = (p[i] - m, p[(i + 1) % p.len()] - m);
        let k = u.cross(v) / area2;
        c = c + (u + v) * (k / 3.0);
        xx += k * (u.x * u.x + u.x * v.x + v.x * v.x) / 6.0;
        yy += k * (u.y * u.y + u.y * v.y + v.y * v.y) / 6.0;
        xy += k * (2.0 * u.x * u.y + u.x * v.y + v.x * u.y + 2.0 * v.x * v.y) / 12.0;
    }
    let (xx, xy, yy) = (xx - c.x * c.x, xy - c.x * c.y, yy - c.y * c.y);
    let turn = (2.0 * xy).atan2(xx - yy) / 2.0;
    let (mean, diff) = ((xx + yy) / 2.0, ((xx - yy) / 2.0).hypot(xy));
    let (big, small) = (2.0 * (mean + diff).sqrt(), 2.0 * (mean - diff).max(0.0).sqrt());
    if small < 3.0 * tol { return None; }
    let (s, k) = turn.sin_cos();
    let (u, c) = (Vec2::new(k, s), m + c);
    let off = |q: Point2| { let w = q - c; let (x, y) = (w.dot(u) / big, u.cross(w) / small); let l = x.hypot(y); let g = (x / big).hypot(y / small); (l - 1.0).abs() * l / g.max(1e-12) };
    good(&off).then(|| round(c, u * big, u.perp() * small, 0.0, TAU)).flatten()
}
fn solve(mut a: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    for i in 0..3 {
        let k = (i..3).max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs()))?;
        if a[k][i].abs() < 1e-14 { return None; }
        a.swap(i, k);
        b.swap(i, k);
        for j in i + 1..3 { let f = a[j][i] / a[i][i]; for c in i..3 { a[j][c] -= f * a[i][c]; } b[j] -= f * b[i]; }
    }
    for i in (0..3).rev() { for j in i + 1..3 { b[i] -= a[i][j] * b[j]; } b[i] /= a[i][i]; }
    Some(b)
}

/// Where a row of points turns sharply: seen from a little way before and after, further than the noise of the points reaches.
pub fn corners(p: &[Point2], closed: bool, tol: f64) -> Vec<usize> {
    let n = p.len();
    let reach = 5.0 * tol;
    let go = |i: usize, step: isize| -> Option<Point2> {
        let mut j = i as isize;
        for _ in 0..n { j += step; if closed { j = j.rem_euclid(n as isize); } else if j < 0 || j >= n as isize { return None; } if p[j as usize].dist(p[i]) >= reach { return Some(p[j as usize]); } }
        None
    };
    let turn: Vec<f64> = (0..n).map(|i| match (go(i, -1), go(i, 1)) { (Some(a), Some(b)) => { let (u, v) = (p[i] - a, b - p[i]); u.cross(v).atan2(u.dot(v)).abs() } _ => 0.0 }).collect();
    let mut order: Vec<usize> = (0..n).filter(|i| turn[*i] > 0.65).collect();
    order.sort_by(|a, b| turn[*b].total_cmp(&turn[*a]));
    let mut out: Vec<usize> = vec![];
    let mut along = vec![0.0; n + 1];
    for i in 0..n { along[i + 1] = along[i] + p[i].dist(p[(i + 1) % n]); }
    // one corner for each turn: the sharpest place counts, its neighbours only see the same one
    for i in order {
        let near = |k: usize| { let d = (along[i] - along[k]).abs(); (if closed { d.min(along[n] - d) } else { d }) < reach * 1.2 };
        if !out.iter().any(|k| near(*k)) { out.push(i); }
    }
    out.sort_unstable();
    out
}

/// A row of points without corners. `ring` when it closes smoothly.
fn between(p: &[Point2], ring: bool, tol: f64) -> Vec<Shape> {
    if p.len() == 2 { return vec![Shape::Line { a: p[0], b: p[1] }]; }
    if !ring && let Some(s) = simple(p, tol) { return vec![s]; }
    let mut p = std::borrow::Cow::Borrowed(p);
    let mut cuts = split(&p, tol);
    // one that closes smoothly may begin in the middle of a line or an arc: it begins anew where two of them meet
    if ring && cuts.len() > 2 {
        let mut q = p.to_vec();
        q.pop();
        q.rotate_left(cuts[1]);
        q.push(q[0]);
        cuts = split(&q, tol);
        p = q.into();
    }
    let p = &p[..];
    let end = p.len() - 1;
    let l: Vec<Shape> = cuts.windows(2).filter_map(|w| real(&p[w[0]..=w[1]], tol)).collect();
    // each of them has to stand for many points, or they only follow a free curve; long steps are lines that were meant
    let long: f64 = p.windows(2).map(|w| w[0].dist(w[1])).sum();
    let polygon = p.windows(2).all(|w| w[0].dist(w[1]) > 40.0 * tol) && p.len() < 12;
    // lines with rounds between them were drawn like that, however many there are
    let size = |s: &Shape| s.piece().map_or(0.0, |g| g.length());
    let straight: f64 = l.iter().filter(|s| matches!(s, Shape::Line { .. })).map(size).sum();
    let made = joined(&l) && straight > 0.25 * long && l.iter().all(|s| size(s) > 8.0 * tol) && p.len() > 5 * l.len();
    if l.len() + 1 == cuts.len() && (polygon || made || l.len() <= 6 && p.len() > 4 * l.len() && l.iter().all(|s| s.piece().is_some_and(|g| g.length() > 0.04 * long)) && joined(&l)) { return l; }
    let mut c: Vec<Cubic> = vec![];
    let way = |a: Point2, b: Point2| (b - a).normalized().unwrap_or(Vec2::new(1.0, 0.0));
    let near = |i: usize, step: isize| { let mut j = i as isize; loop { let k = j + step; if k < 0 || k > end as isize { return p[j as usize]; } j = k; if p[j as usize].dist(p[i]) > 3.0 * tol { return p[j as usize]; } } };
    let (from, to) = if ring { let w = way(near(end, -1), near(0, 1)); (w, w * -1.0) } else { (way(p[0], near(0, 1)), way(p[end], near(end, -1))) };
    pull(p, from, to, tol, 0, &mut c);
    if c.is_empty() { return p.windows(2).map(|w| Shape::Line { a: w[0], b: w[1] }).collect(); }
    let mut out: Vec<Shape> = vec![];
    let mut run: Vec<Cubic> = vec![];
    for b in c { if run.last().is_some_and(|x| !smooth(x, &b)) { out.push(one_spline(&run)); run.clear(); } run.push(b); }
    if !run.is_empty() { out.push(one_spline(&run)); }
    out
}
/// The line or the arc through the middle of these, from the first to the last, if they are no further than `tol` from it.
fn real(p: &[Point2], tol: f64) -> Option<Shape> {
    let (a, b) = (p[0], p[p.len() - 1]);
    if p.len() == 2 { return Some(Shape::Line { a, b }); }
    let m = Sums::new(p);
    let (line, arc) = (m.line(0, p.len()), m.circle(0, p.len()));
    if let Some((c, r, e)) = arc && e < line && let Some(s) = {
        let w = p[p.len() / 2] - c;
        let mid = c + w * (r / w.norm().max(1e-300));
        circle(a, mid, b).and_then(|(c, r)| {
            let left = (mid - a).cross(b - mid) > 0.0;
            // as good as straight
            let bow = r - (r * r - a.dist(b).powi(2) / 4.0).max(0.0).sqrt();
            if bow < 0.6 * tol && (mid - a).dot(b - mid) > 0.0 { return None; }
            p.iter().all(|q| (q.dist(c) - r).abs() <= 1.6 * tol).then_some(if left { Shape::Arc { c, r, a, b } } else { Shape::Arc { c, r, a: b, b: a } })
        })
    } { return Some(s); }
    let d = b - a;
    p.iter().all(|q| (*q - a).cross(d).abs() <= 1.6 * tol * d.norm()).then_some(Shape::Line { a, b })
}

/// Sums over a row of points, so that the best line and the best circle through any part of it are known at once.
struct Sums { o: Point2, s: Vec<[f64; 8]> }
impl Sums {
    fn new(p: &[Point2]) -> Self {
        let o = p.iter().fold(Vec2::ZERO, |s, q| s + *q) * (1.0 / p.len() as f64);
        let mut s = vec![[0.0; 8]];
        for q in p { let v = *q - o; let z = v.norm2(); let l = s[s.len() - 1]; let n = [v.x, v.y, v.x * v.x, v.x * v.y, v.y * v.y, v.x * z, v.y * z, z * z]; s.push(std::array::from_fn(|i| l[i] + n[i])); }
        Self { o, s }
    }
    /// Their number, mean and spread: x, y, xx, xy, yy, xz, yz, zz.
    fn of(&self, from: usize, to: usize) -> (f64, [f64; 8]) {
        let n = (to - from) as f64;
        let d: [f64; 8] = std::array::from_fn(|i| self.s[to][i] - self.s[from][i]);
        let (x, y) = (d[0] / n, d[1] / n);
        let z = (d[2] + d[4]) / n;
        (n, [x, y, d[2] - n * x * x, d[3] - n * x * y, d[4] - n * y * y, d[5] - n * x * z, d[6] - n * y * z, d[7] - n * z * z])
    }
    /// The sum of the squares of how far they are from the best line.
    fn line(&self, from: usize, to: usize) -> f64 { let (_, d) = self.of(from, to); ((d[2] + d[4]) / 2.0 - ((d[2] - d[4]) / 2.0).hypot(d[3])).max(0.0) }
    /// The best circle, and that sum for it.
    fn circle(&self, from: usize, to: usize) -> Option<(Point2, f64, f64)> {
        if to - from < 4 { return None; }
        let (n, d) = self.of(from, to);
        let k = d[2] * d[4] - d[3] * d[3];
        if k <= 1e-12 * (d[2] + d[4]).powi(2) { return None; }
        let (a, b) = ((d[5] * d[4] - d[6] * d[3]) / k, (d[6] * d[2] - d[5] * d[3]) / k);
        let z = (d[2] + d[4]) / n + d[0] * d[0] + d[1] * d[1];
        let r2 = z - a * d[0] - b * d[1] + (a * a + b * b) / 4.0;
        if !(r2 > 0.0) || !r2.is_finite() { return None; }
        Some((self.o + Vec2::new(a / 2.0, b / 2.0), r2.sqrt(), ((d[7] - a * d[5] - b * d[6]) / (4.0 * r2)).max(0.0)))
    }
}

/// Where a row of points is best divided into lines and arcs: as few as possible, each as near as possible.
fn split(p: &[Point2], tol: f64) -> Vec<usize> {
    let n = p.len();
    let m = Sums::new(p);
    // not every point of a long row can be a place to divide it
    let step = n.div_ceil(500).max(1);
    let at: Vec<usize> = (0..n - 1).step_by(step).chain([n - 1]).collect();
    let noise = (tol / 3.0).powi(2);
    let mut best = vec![(0.0, 0usize)];
    for j in 1..at.len() {
        let mut b = (f64::INFINITY, 0);
        for i in 0..j {
            let (f, t) = (at[i], at[j] + 1);
            let k = (t - f) as f64;
            // a line and an arc cost what they are away, and something for being there
            let l = m.line(f, t);
            let mut c = if l <= k * tol * tol * 0.36 { l / noise + 25.0 } else { f64::INFINITY };
            if let Some((_, r, e)) = m.circle(f, t) && e <= k * tol * tol * 0.36 && r < 1e5 { c = c.min(e / noise + 34.0); }
            if t - f <= 2 { c = c.min(25.0); }
            if best[i].0 + c < b.0 { b = (best[i].0 + c, i); }
        }
        best.push(b);
    }
    let mut out = vec![n - 1];
    let mut j = at.len() - 1;
    while j > 0 { j = best[j].1; out.push(at[j]); }
    out.reverse();
    out
}
/// Whether lines and arcs in a row go on smoothly enough to have been drawn like that.
fn joined(l: &[Shape]) -> bool { l.len() < 2 || l.iter().filter(|s| matches!(s, Shape::Line { .. })).count() * 2 + 1 >= l.len() }

/// Bézier curves through a row of points, as few as `tol` allows. After Schneider's method from Graphics Gems.
fn pull(p: &[Point2], u: Vec2, v: Vec2, tol: f64, deep: u32, out: &mut Vec<Cubic>) {
    let end = p.len() - 1;
    let third = p[0].dist(p[end]) / 3.0;
    if p.len() == 2 { out.push([p[0], p[0] + u * third, p[1] + v * third, p[1]]); return; }
    let mut t = vec![0.0; p.len()];
    for i in 1..p.len() { t[i] = t[i - 1] + p[i].dist(p[i - 1]); }
    let all = t[end];
    for x in &mut t { *x /= all; }
    let mut worst = (0.0, end / 2);
    for _ in 0..8 {
        let b = best(p, &t, u, v);
        worst = p.iter().zip(&t).enumerate().map(|(i, (q, t))| (on_cubic(&b, *t).dist(*q), i)).fold((0.0, end / 2), |a, b| if b.0 > a.0 { b } else { a });
        if worst.0 <= tol { out.push(b); return; }
        if worst.0 > 12.0 * tol { break; }
        // a step of Newton's towards the nearest place for each point
        for (q, t) in p.iter().zip(&mut t) {
            let d = [0, 1, 2].map(|i| (b[i + 1] - b[i]) * 3.0);
            let s = 1.0 - *t;
            let (e, d1, d2) = (on_cubic(&b, *t) - *q, d[0] * (s * s) + d[1] * (2.0 * s * *t) + d[2] * (*t * *t), ((d[1] - d[0]) * s + (d[2] - d[1]) * *t) * 2.0);
            let f = d1.norm2() + e.dot(d2);
            if f.abs() > 1e-12 { *t = (*t - e.dot(d1) / f).clamp(0.0, 1.0); }
        }
    }
    let k = worst.1.clamp(1, end - 1);
    if deep > 40 { out.extend(p.windows(2).map(|w| [w[0], w[0].lerp(w[1], 1.0 / 3.0), w[0].lerp(w[1], 2.0 / 3.0), w[1]])); return; }
    // the way at the cut, over a few points to both sides
    let (mut a, mut b) = (k - 1, k + 1);
    while a > 0 && p[a].dist(p[k]) < 3.0 * tol { a -= 1; }
    while b < end && p[b].dist(p[k]) < 3.0 * tol { b += 1; }
    let w = (p[a] - p[b]).normalized().unwrap_or(u);
    pull(&p[..=k], u, w, tol, deep + 1, out);
    pull(&p[k..], w * -1.0, v, tol, deep + 1, out);
}
/// The curve with these ends and these directions that comes nearest to the points at `t`.
fn best(p: &[Point2], t: &[f64], u: Vec2, v: Vec2) -> Cubic {
    let (a, b) = (p[0], p[p.len() - 1]);
    let (mut c, mut x) = ([[0.0; 2]; 2], [0.0; 2]);
    for (q, t) in p.iter().zip(t) {
        let s = 1.0 - t;
        let n = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
        let (f, g) = (u * n[1], v * n[2]);
        c[0][0] += f.dot(f);
        c[0][1] += f.dot(g);
        c[1][1] += g.dot(g);
        let r = *q - (a * (n[0] + n[1]) + b * (n[2] + n[3]));
        x[0] += f.dot(r);
        x[1] += g.dot(r);
    }
    c[1][0] = c[0][1];
    let d = c[0][0] * c[1][1] - c[0][1] * c[1][0];
    let long = a.dist(b);
    let (mut l, mut r) = if d.abs() > 1e-14 { ((x[0] * c[1][1] - x[1] * c[0][1]) / d, (c[0][0] * x[1] - c[1][0] * x[0]) / d) } else { (0.0, 0.0) };
    if !(l > 1e-3 * long) || !(r > 1e-3 * long) { (l, r) = (long / 3.0, long / 3.0); }
    [a, a + u * l, b + v * r, b]
}
