//! Lines in space: around an axis, flat and wider with every turn, or through places. They are kept as they are, exactly, so that what is
//! led along them is exact as well.
use ecad_say::say;
use super::{Fault, Mend, Run, at, mm, no};
use crate::Did;
use crate::fault::Do;
use app_doc::Step;
use super::formula::{Lost, follow};
use app_doc::steps::{Bow, Curve, RUNS};
use app_doc::sums::evaluate;
use kern_math::{Frame, Vec3};
use kern_script::kernel::{Nurbs, Path, Seg3, wound};
use std::f64::consts::TAU;
use std::sync::Arc;

/// A line in space, and how a shape stands at its beginning.
#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub path: Path,
    /// What is up for a shape that is put at the beginning.
    pub up: Vec3,
    /// What is to the right there, where that is not to the right of the way.
    pub out: Option<Vec3>,
}

/// More turns than this take too long.
const MOST: f64 = 400.0;

impl Way {
    /// A flat place at the beginning, square to the way: as somebody sees it who looks along the way, or away from the axis of a helix.
    pub fn square(&self) -> Option<Frame> {
        let (o, d) = super::path_end(&self.path, false);
        let up = if self.up.cross(d).norm() > 1e-3 { self.up } else if d.cross(Vec3::Y).norm() > 1e-3 { Vec3::Y } else { Vec3::X };
        let y = (up - d * up.dot(d)).normalized()?;
        let x = d.cross(y);
        let x = if self.out.is_some_and(|o| o.dot(x) < 0.0) { -x } else { x };
        Frame::new(o, x.cross(y), x)
    }
}

/// The same way from its other end. What gets wider as it goes round has to begin where it does.
pub fn backwards(p: &Path) -> Option<Path> {
    let segs = p.segs.iter().rev().map(|s| Some(match s.clone() {
        Seg3::Line { a, b } => Seg3::Line { a: b, b: a },
        Seg3::Arc { a, mid, b } => Seg3::Arc { a: b, mid, b: a },
        Seg3::Spline(mut p) => { p.reverse(); Seg3::Spline(p) }
        Seg3::Through(mut p) => { p.reverse(); Seg3::Through(p) }
        Seg3::Nurbs(c) => Seg3::Nurbs(c.reversed()),
        Seg3::Helix { frame, r, pitch, turns, grow } => {
            if grow != 0.0 { return None; }
            let (o, z) = (frame.origin() + frame.z() * (pitch * turns), -frame.z());
            Seg3::Helix { frame: Frame::new(o, z, super::path_end(p, true).0 - o)?, r, pitch, turns, grow }
        }
    })).collect::<Option<_>>()?;
    Some(Path { segs })
}

/// Where a helix begins, with the plane through its axis: away from the axis is right, and along it is up. And what that plane faces at the
/// end. `None` for every other way, also for a helix that gets wider: what goes along that always stands square to it.
pub fn upright(p: &Path) -> Option<(Frame, Vec3)> {
    let [Seg3::Helix { frame, grow, .. }] = p.segs[..] else { return None };
    if grow != 0.0 { return None; }
    let (z, a, b) = (frame.z(), super::path_end(p, false).0, super::path_end(p, true).0);
    let out = |q: Vec3| { let d = q - frame.origin(); (d - z * d.dot(z)).normalized() };
    let (x, last) = (out(a)?, out(b)?);
    Some((Frame::new(a, x.cross(z), x)?, z.cross(last)))
}

/// How long a way is.
pub fn length(p: &Path) -> f64 {
    // straight from place to place it is too short, and by a quarter of that with twice as many places
    let sum = |k: usize| p.segs.iter().map(|s| places(s, k).windows(2).map(|p| p[0].dist(p[1])).sum::<f64>()).sum::<f64>();
    let (a, b) = (sum(4), sum(8));
    b + (b - a) / 3.0
}

/// Places along a way, close enough that the eye takes them for the line itself.
pub fn seen(p: &Path) -> Vec<Vec3> {
    let mut out: Vec<Vec3> = vec![];
    for s in &p.segs {
        let more = places(s, 3);
        let skip = usize::from(out.last().zip(more.first()).is_some_and(|(a, b)| a.dist(*b) < 1e-6));
        out.extend(&more[skip..]);
    }
    out
}
/// Places along one piece, `m` times as many as the eye needs.
fn places(s: &Seg3, m: usize) -> Vec<Vec3> {
    match s {
        Seg3::Line { a, b } => vec![*a, *b],
        Seg3::Arc { a, mid, b } => {
            let (c, x, y, w) = round(*a, *mid, *b);
            let r = x.norm();
            let n = (w / TAU * 48.0).ceil().max(2.0) as usize * m;
            if r > 1e6 { vec![*a, *mid, *b] } else { (0..=n).map(|i| { let (s, k) = (w * i as f64 / n as f64).sin_cos(); c + x * k + y * s }).collect() }
        }
        Seg3::Spline(p) | Seg3::Through(p) => p.clone(),
        Seg3::Nurbs(c) => c.points(12 * m),
        Seg3::Helix { frame, r, pitch, turns, grow } => { let n = (turns * 32.0).ceil().max(2.0) as usize * m; (0..=n).map(|i| frame.to_world(wound(*r, *pitch, *grow, TAU * turns * i as f64 / n as f64)[0])).collect() }
    }
}

/// The arc from `a` through `mid` to `b`: its centre, from there to `a` and square to that, and how far it turns.
pub fn round(a: Vec3, mid: Vec3, b: Vec3) -> (Vec3, Vec3, Vec3, f64) {
    let (u, v) = (mid - a, b - a);
    let n = u.cross(v);
    let c = a + (n.cross(u) * v.norm2() + v.cross(n) * u.norm2()) / (2.0 * n.norm2());
    let x = a - c;
    let y = n.normalized().unwrap_or(Vec3::Z).cross(x);
    (c, x, y, y.dot(b - c).atan2(x.dot(b - c)).rem_euclid(TAU))
}

/// A helix or a spiral as one smooth line, as its own frame sees it, never more than `formula::OFF` beside it. `None` if that takes too much.
pub fn coil(r: f64, pitch: f64, turns: f64, grow: f64) -> Option<Nurbs<Vec3>> {
    // a line of the third degree with the right places is off by the fourth derivative times h^4 / 384
    let wide = r.max(r + grow * turns) + 4.0 * grow.abs() / TAU;
    let h = (super::formula::OFF * 200.0 / wide).powf(0.25).min(0.4);
    let n = (TAU * turns / h).ceil().max(4.0);
    if n > super::formula::MOST as f64 { return None; }
    let n = n as usize;
    let h = TAU * turns / n as f64;
    let at = |i: usize| wound(r, pitch, grow, h * i as f64);
    let p: Vec<Vec3> = (0..=n).map(|i| at(i)[0]).collect();
    let h = vec![h; n];
    let d = super::formula::clamped(&p, &h, [at(0)[1], at(n)[1]]);
    Some(curve(&p, &h, &d, 0, n))
}

/// The speeds at the places of the smoothest line through them, where each span takes as long as it is straight. At its two ends it may
/// have to go in a given direction.
fn speeds(p: &[Vec3], h: &[f64], closed: bool, ends: [Option<Vec3>; 2]) -> Vec<Vec3> {
    let n = p.len();
    let mut d = vec![Vec3::ZERO; n];
    if let Some(e) = ends[0] { d[0] = e; }
    if let Some(e) = ends[1] { d[n - 1] = e; }
    // Each place counts more for itself than its neighbours do together, so going over them again and again soon ends.
    for _ in 0..200 {
        let mut most: f64 = 0.0;
        for i in 0..n {
            if i == 0 && ends[0].is_some() || i + 1 == n && ends[1].is_some() { continue; }
            let (mut sum, mut own) = (Vec3::ZERO, 0.0);
            if i + 1 < n || closed { let (j, l) = ((i + 1) % n, h[i]); sum = sum + (p[j] - p[i]) * (3.0 / (l * l)) - d[j] / l; own += 2.0 / l; }
            if i > 0 || closed { let k = (i + n - 1) % n; let l = h[k]; sum = sum + (p[i] - p[k]) * (3.0 / (l * l)) - d[k] / l; own += 2.0 / l; }
            let new = sum / own;
            most = most.max(new.dist(d[i]));
            d[i] = new;
        }
        if most < 1e-15 { break; }
    }
    d
}

/// Some spans of that line as one curve. Its bend goes on over every place, so each of them is a single knot.
pub(super) fn curve(p: &[Vec3], h: &[f64], d: &[Vec3], from: usize, to: usize) -> Nurbs<Vec3> {
    let n = p.len();
    let mut ends = vec![0.0];
    for i in from..to { ends.push(ends[i - from] + h[i]); }
    let knots: Vec<f64> = [ends[0]; 3].into_iter().chain(ends.iter().copied()).chain([ends[to - from]; 3]).collect();
    let poles = (0..to - from + 3).map(|k| {
        // a pole is what a span near it makes of the three knots that follow
        let s = k.saturating_sub(1).min(to - from - 1);
        let (i, j) = (from + s, (from + s + 1) % n);
        let mut q = [p[i], p[i] + d[i] * (h[i] / 3.0), p[j] - d[j] * (h[i] / 3.0), p[j]];
        for (m, t) in knots[k + 1..k + 4].iter().enumerate() { let t = (t - ends[s]) / h[i]; for a in 0..3 - m { q[a] = q[a] * (1.0 - t) + q[a + 1] * t; } }
        q[0]
    }).collect();
    Nurbs { degree: 3, knots, poles, weights: vec![] }
}

/// The smoothest line through places. One that closes is of two halves.
fn through(p: &[Vec3], closed: bool) -> Path {
    if let [a, b] = *p { return Path { segs: vec![Seg3::Line { a, b }] }; }
    let n = p.len();
    let spans = if closed { n } else { n - 1 };
    let h: Vec<f64> = (0..spans).map(|i| p[i].dist(p[(i + 1) % n])).collect();
    let d = speeds(p, &h, closed, [None; 2]);
    Path { segs: if closed { vec![Seg3::Nurbs(curve(p, &h, &d, 0, n / 2)), Seg3::Nurbs(curve(p, &h, &d, n / 2, n))] } else { vec![Seg3::Nurbs(curve(p, &h, &d, 0, spans))] } }
}

/// A line of straight and smooth pieces, with a radius for each point. A smooth run leaves a straight piece beside it in its direction.
/// If the corners are too round for the pieces between them it tells by how much all of them have to be smaller.
fn route(p: &[Vec3], closed: bool, plain: &[bool], r: &[f64]) -> Result<Path, f64> {
    let n = p.len();
    let legs = plain.len();
    if plain.iter().all(|s| !s) { return Ok(through(p, closed)); }
    if plain.iter().all(|s| *s) { return straight(p, closed, r); }
    if closed {
        // it begins where a smooth run ends, so that nothing goes on over the beginning
        let i = (0..n).find(|i| plain[*i] && !plain[(i + n - 1) % n]).unwrap_or(0);
        let turned = |k: usize| (i + k) % n;
        let q: Vec<Vec3> = (0..=n).map(|k| p[turned(k)]).collect();
        let (l, w): (Vec<bool>, Vec<f64>) = ((0..n).map(|k| plain[turned(k)]).collect(), (0..=n).map(|k| if k == 0 || k == n { 0.0 } else { r[turned(k)] }).collect());
        return mixed(&q, &l, &w, Some((q[1] - q[0]).normalized().unwrap_or(Vec3::Z)));
    }
    debug_assert_eq!(legs + 1, n);
    mixed(p, plain, r, None)
}
/// The same for one that is open. `after` is the direction it has to end in.
fn mixed(p: &[Vec3], plain: &[bool], r: &[f64], after: Option<Vec3>) -> Result<Path, f64> {
    let mut segs = vec![];
    let mut small = f64::INFINITY;
    let mut i = 0;
    while i < plain.len() {
        let k = (i..plain.len()).find(|k| plain[*k] != plain[i]).unwrap_or(plain.len());
        let q = &p[i..=k];
        if plain[i] {
            // its two ends go over smoothly, or are the ends of all
            match straight(q, false, &r[i..=k]) { Ok(w) => segs.extend(w.segs), Err(f) => small = small.min(f) }
        } else {
            let h: Vec<f64> = q.windows(2).map(|w| w[0].dist(w[1])).collect();
            let dir = |a: usize| (p[a + 1] - p[a]).normalized();
            let ends = [if i > 0 { dir(i - 1) } else { None }, if k < plain.len() { dir(k) } else { after }];
            segs.push(Seg3::Nurbs(curve(q, &h, &speeds(q, &h, false, ends), 0, h.len())));
        }
        i = k;
    }
    if small < 1.0 { Err(small) } else { Ok(Path { segs }) }
}

/// The straight pieces with corners of these radii between them, or how much smaller all radii have to be.
fn straight(p: &[Vec3], closed: bool, r: &[f64]) -> Result<Path, f64> {
    let n = p.len();
    let legs = if closed { n } else { n - 1 };
    let dir = |i: usize| (p[(i + 1) % n] - p[i]).normalized().unwrap_or(Vec3::Z);
    // how much of both neighbours a corner takes
    let take: Vec<f64> = (0..n).map(|i| if !closed && (i == 0 || i + 1 == n) || r[i] <= 0.0 { 0.0 } else { r[i] * (dir((i + n - 1) % n).angle(dir(i)) / 2.0).tan().max(0.0) }).collect();
    let most = (0..legs).map(|i| p[i].dist(p[(i + 1) % n]) / (take[i] + take[(i + 1) % n]).max(1e-12)).fold(f64::INFINITY, f64::min);
    if most < 1.0 - 1e-10 { return Err(most); }
    let line = |v: &mut Vec<Seg3>, a: Vec3, b: Vec3| if a.dist(b) > 1e-7 { v.push(Seg3::Line { a, b }); };
    let mut v = vec![];
    // a closed one with round corners begins in the middle of a piece
    let (o, mut last) = if closed && take[0] > 0.0 { let m = p[0] + dir(0) * ((p[0].dist(p[1]) + take[0] - take[1]) / 2.0); (Some(m), m) } else { (None, p[0]) };
    for k in 1..=legs {
        let i = k % n;
        let t = take[i];
        if t < 1e-7 { line(&mut v, last, p[i]); last = p[i]; continue; }
        let (u, w) = (dir((i + n - 1) % n), dir(i));
        let (a, b) = (p[i] - u * t, p[i] + w * t);
        line(&mut v, last, a);
        // from the corner to the centre, and to the arc
        let half = u.angle(w) / 2.0;
        let mid = p[i] + (w - u).normalized().unwrap_or(Vec3::ZERO) * (r[i] / half.cos() - r[i]);
        v.push(Seg3::Arc { a, mid, b });
        last = b;
    }
    if let Some(m) = o { line(&mut v, last, m); }
    Ok(Path { segs: v })
}

impl Run<'_> {
    pub(super) fn curve(&mut self, s: &Step, c: &Curve) -> Do<()> {
        let on = self.frame(&c.on)?;
        let way = match c.how {
            Bow::Helix | Bow::Spiral => {
                let flat = c.how == Bow::Spiral;
                let d = self.size(s.id, "d", &c.d, 20.0)?;
                let (pitch, turns, grow) = if flat {
                    let gap = self.size(s.id, "pitch", &c.pitch, 5.0)?;
                    (0.0, self.size(s.id, "n", &c.n, 4.0)?, gap)
                } else {
                    let h = self.size(s.id, "h", &c.h, 30.0)?;
                    let (pitch, n) = if c.counted { let n = self.size(s.id, "n", &c.n, 4.0)?; (h / n, n) } else { let p = self.size(s.id, "pitch", &c.pitch, 5.0)?; (p, h / p) };
                    let d2 = match &c.d2 { Some(x) => self.size(s.id, "d2", x, d)?, None => d };
                    (pitch, n, (d2 - d) / 2.0 / n)
                };
                if turns > MOST {
                    let f = Fault::new(say!("It would go round {turns:.0} times. {MOST:.0} is the most"));
                    return Err(if flat || c.counted { f.fix(say!("Use 20 turns"), Mend::Set(at(s.id, "n"), 20.0)) } else { let p = pitch * turns / 20.0; f.fix(say!("Use {} for one turn", mm(p)), Mend::Set(at(s.id, "pitch"), p)) }.into());
                }
                let up = if c.flip { -on.z() } else { on.z() };
                let (sin, cos) = self.num(&c.turn)?.to_radians().sin_cos();
                let x = on.x() * cos + on.y() * sin;
                let o = on.to_world(Vec3::new(self.num(&c.x)?, self.num(&c.y)?, 0.0));
                // a winding to the left goes against its own axis
                let (z, pitch) = if c.left { (-up, -pitch) } else { (up, pitch) };
                let frame = Frame::new(o, z, x).ok_or_else(|| Fault::new(say!("It has no axis")))?;
                Way { path: Path { segs: vec![Seg3::Helix { frame, r: d / 2.0, pitch, turns, grow }] }, up: on.z(), out: Some(x) }
            }
            Bow::Net => return self.lines_net(s, c, on),
            Bow::Through => {
                let p = self.stops(c, &on)?;
                let least = if c.closed { 3 } else { 2 };
                if p.len() < least { return no(say!("It needs at least {least} points")); }
                for i in 0..if c.closed { p.len() } else { p.len() - 1 } {
                    let j = (i + 1) % p.len();
                    if p[i].dist(p[j]) < 1e-5 { return Err(Fault::new(say!("Points {} and {} are at the same place", i + 1, j + 1)).at(p[i]).into()); }
                }
                let r = self.num(&c.r)?.max(0.0);
                let all = c.stops.iter().enumerate().map(|(i, s)| Ok(match &s.round { Some(r) if c.is_corner(i) => self.num(r)?.max(0.0), _ => r })).collect::<Do<Vec<f64>>>()?;
                let plain: Vec<bool> = (0..c.legs()).map(|i| c.is_straight(i)).collect();
                let path = route(&p, c.closed, &plain, &all).map_err(|by| {
                    // one number mends it only where all corners have the same
                    let k = if all.iter().all(|q| *q == r) { (r * by * 100.0 + 1e-6).floor() / 100.0 } else { 0.0 };
                    let f = Fault::new(say!("The corners are too round for the pieces between them"));
                    if k > 0.0 { f.fix(say!("Use {}", mm(k)), Mend::Set(at(s.id, "r"), k)) } else { f }
                })?;
                Way { path, up: on.z(), out: None }
            }
            Bow::Formula => Way { path: self.formula(s, c, &on)?, up: on.z(), out: None },
        };
        self.did = Did { frame: Some(on), way: Some(way.path.clone()), ..Did::default() };
        self.trails.insert(s.id, Arc::new(vec![(0, seen(&way.path))]));
        self.ways.insert(s.id, Arc::new(way));
        Ok(())
    }

    /// Where the points of a line in space are.
    fn stops(&self, c: &Curve, on: &Frame) -> Do<Vec<Vec3>> {
        c.stops.iter().enumerate().map(|(i, q)| {
            let by = Vec3::new(self.num(&q.x)?, self.num(&q.y)?, self.num(&q.z)?);
            Ok(match &q.tie {
                Some(t) => self.tied(t).ok_or_else(|| Fault::new(say!("What point {} holds on to is gone", i + 1)))? + on.dir_to_world(by),
                None => on.to_world(by),
            })
        }).collect()
    }
    /// Straight lines between points, any two of them.
    fn lines_net(&mut self, s: &Step, c: &Curve, on: Frame) -> Do<()> {
        let p = self.stops(c, &on)?;
        let mut all = vec![];
        for r in &c.rods {
            let (Some(a), Some(b)) = (p.get(r.a as usize), p.get(r.b as usize)) else { continue };
            if a.dist(*b) < 1e-5 { return Err(Fault::new(say!("Points {} and {} are at the same place", r.a + 1, r.b + 1)).at(*a).into()); }
            all.push((r.id, *a, *b));
        }
        if all.is_empty() { return no(say!("It has no line yet. Click two points")); }
        self.did = Did { frame: Some(on), ..Did::default() };
        self.trails.insert(s.id, Arc::new(all.iter().map(|l| (l.0, vec![l.1, l.2])).collect()));
        self.nets.insert(s.id, Arc::new(all));
        Ok(())
    }

    /// The line that the sums of a formula describe.
    fn formula(&self, s: &Step, c: &Curve, on: &Frame) -> Do<Path> {
        let (a, b) = (self.num(&c.low)?, self.num(&c.high)?);
        if (b - a).abs() < 1e-9 { return no(say!("It begins and ends at the same t. Give it a way to run")); }
        let laws = s.laws();
        let one = |t: f64| -> Result<Vec3, (&'static str, String)> {
            let mut p = [0.0; 3];
            for ((name, n), v) in laws.iter().zip(&mut p) { *v = evaluate(&n.0, &|n| if n == RUNS { Some(t) } else { self.v.get(n) }).map_err(|e| (*name, e.into()))?; }
            Ok(on.to_world(Vec3::new(p[0], p[1], p[2])))
        };
        // what is wrong everywhere is wrong with the sum, and not with a place on the curve
        if let [Err(x), Err(y), Err(z)] = [a, a + (b - a) * 0.37, b].map(one) && x == y && y == z { return no(format!("{}: {}", x.0, x.1)); }
        let number = app_doc::sums::number;
        let f = |t: f64| one(t).map_err(|(name, e)| say!("{name} does not work at t = {}: {e}", number(t)));
        follow(&f, a, b, &|| self.how.cancel.is_cancelled()).map_err(|e| match e {
            Lost::Stopped => super::Stop::Cancelled,
            Lost::Sum(e) => Fault::new(e).into(),
            Lost::Still => Fault::new(say!("It stays at one place, whatever t is")).into(),
            Lost::Far(t) => Fault::new(say!("It runs away at t = {}", number(t))).into(),
            Lost::Jumps(t, p) => Fault::new(say!("It jumps at t = {}", number(t))).at(p).into(),
            Lost::Fine => Fault::new(say!("It has too much detail to be made. Let t run less far")).into(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_through_places_is_smooth_and_meets_them() {
        let p = [Vec3::ZERO, Vec3::new(10.0, 3.0, 5.0), Vec3::new(12.0, 20.0, -4.0), Vec3::new(-5.0, 8.0, 9.0)];
        for closed in [false, true] {
            let w = through(&p, closed);
            let all: Vec<&Nurbs<Vec3>> = w.segs.iter().map(|s| if let Seg3::Nurbs(c) = s { c } else { panic!() }).collect();
            assert!(all.iter().all(|c| c.wrong().is_none()));
            let mut on = vec![];
            // the bend is the same before and after each place
            let e = 1e-4;
            for c in &all {
                let mut k = c.knots.clone();
                k.dedup();
                on.extend(k.iter().map(|k| c.at(*k)));
                for t in &k[1..k.len() - 1] {
                    let bend = |a: f64| (c.at(a + e) - c.at(a) * 2.0 + c.at(a - e)) / (e * e);
                    assert!(bend(t - 2.0 * e).dist(bend(t + 2.0 * e)) < 1e-2, "{closed} {t}");
                }
            }
            assert!(p.iter().all(|p| on.iter().any(|q| p.dist(*q) < 1e-9)));
            if closed { let (a, b) = (all[0], all[1]); assert!((a.ahead() - a.poles[0]).normalized().unwrap().dist((b.poles[b.poles.len() - 1] - b.poles[b.poles.len() - 2]).normalized().unwrap()) < 1e-9); }
        }
    }

    /// Where each piece begins and ends, and which way it goes there.
    fn joints(w: &Path) -> Vec<[Vec3; 4]> {
        w.segs.iter().map(|s| match s {
            Seg3::Line { a, b } => { let d = (*b - *a).normalized().unwrap(); [*a, d, *b, d] }
            Seg3::Arc { a, mid, b } => { let (c, x, y, w) = round(*a, *mid, *b); [*a, y.normalized().unwrap(), *b, (y * w.cos() - x * w.sin()).normalized().unwrap()].map(|v| v + c * 0.0) }
            Seg3::Nurbs(c) => { let n = c.poles.len(); [c.poles[0], (c.poles[1] - c.poles[0]).normalized().unwrap(), c.poles[n - 1], (c.poles[n - 1] - c.poles[n - 2]).normalized().unwrap()] }
            _ => panic!("{s:?}"),
        }).collect()
    }

    #[test]
    fn straight_and_smooth_pieces_go_over_into_each_other() {
        let p = [Vec3::ZERO, Vec3::new(30.0, 0.0, 0.0), Vec3::new(50.0, 20.0, 10.0), Vec3::new(50.0, 50.0, 30.0), Vec3::new(20.0, 60.0, 30.0), Vec3::new(0.0, 40.0, 0.0)];
        // every way to mix them, open and closed
        for closed in [false, true] {
            let legs = if closed { 6 } else { 5 };
            for m in 0..1u32 << legs {
                let plain: Vec<bool> = (0..legs).map(|i| m >> i & 1 == 1).collect();
                let w = route(&p, closed, &plain, &[2.0, 3.0, 2.0, 4.0, 1.0, 2.0]).unwrap();
                let j = joints(&w);
                for k in 0..j.len() {
                    if k + 1 == j.len() && !closed { break; }
                    let (a, b) = (j[k], j[(k + 1) % j.len()]);
                    assert!(a[2].dist(b[0]) < 1e-9 && a[3].dist(b[1]) < 1e-9, "{closed} {plain:?} {k}: {a:?} {b:?}");
                }
                if !closed { assert!(j[0][0].dist(p[0]) < 1e-12 && j[j.len() - 1][2].dist(p[5]) < 1e-12); }
                // it goes through each point that is no round corner
                let n = p.len();
                let s: Vec<Vec3> = w.segs.iter().flat_map(|s| if let Seg3::Nurbs(c) = s { let mut k = c.knots.clone(); k.dedup(); k.iter().map(|t| c.at(*t)).collect() } else { places(s, 1) }).collect();
                for i in 0..n {
                    let corner = (closed || i > 0 && i + 1 < n) && plain[(i + n - 1) % n] && plain[i];
                    let d = s.iter().map(|q| q.dist(p[i])).fold(f64::INFINITY, f64::min);
                    assert_eq!(d < 1e-9, !corner, "{closed} {plain:?} {i}: {d}");
                }
            }
        }
        // the piece of 30 between two corners is too short for these
        let by = route(&p, false, &[true, true, false, false, false], &[0.0, 200.0, 0.0, 0.0, 0.0, 0.0]).unwrap_err();
        assert!(by < 1.0 && route(&p, false, &[true, true, false, false, false], &[0.0, 200.0 * by * 0.999, 0.0, 0.0, 0.0, 0.0]).is_ok());
    }

    #[test]
    fn a_coil_is_as_exact_as_a_formula() {
        for (r, pitch, turns, grow) in [(10.0, 5.0, 3.5, 0.0), (200.0, -30.0, 0.1, 0.0), (20.0, 0.0, 6.0, -3.0), (0.5, 1.0, 40.0, 2.0)] {
            let c = coil(r, pitch, turns, grow).unwrap();
            assert!(c.wrong().is_none());
            let all = TAU * turns;
            let off = (0..=5000).map(|i| { let t = all * i as f64 / 5000.0; c.at(c.domain().0 + t).dist(wound(r, pitch, grow, t)[0]) }).fold(0.0, f64::max);
            assert!(off < super::super::formula::OFF, "{off} at {r}");
        }
        assert!(coil(1000.0, 5.0, 400.0, 0.0).is_none());
    }

    #[test]
    fn round_corners_take_what_they_need() {
        let p = [Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 20.0), Vec3::new(10.0, 30.0, 20.0)];
        let w = straight(&p, false, &[4.0; 4]).unwrap();
        assert_eq!(w.segs.len(), 5);
        assert_eq!(straight(&p, false, &[0.0; 4]).unwrap().segs.len(), 3);
        assert!((straight(&p, false, &[10.5; 4]).unwrap_err() * 10.5 - 10.0).abs() < 1e-9);
        let l = length(&w);
        assert!((l - (60.0 - 16.0 + 4.0 * std::f64::consts::PI)).abs() < 1e-6, "{l}");
        let coil = Path { segs: vec![Seg3::Helix { frame: Frame::WORLD, r: 10.0, pitch: 5.0, turns: 3.5, grow: 0.0 }] };
        assert!((length(&coil) - 3.5 * (20.0 * std::f64::consts::PI).hypot(5.0)).abs() < 1e-6);
        let ring = straight(&p, true, &[2.0; 4]).unwrap();
        let s = seen(&ring);
        assert!(s[0].dist(s[s.len() - 1]) < 1e-9 && ring.segs.len() == 9);
    }
}
