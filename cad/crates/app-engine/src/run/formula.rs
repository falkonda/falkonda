//! A curve that sums describe, as smooth lines that stay within a tenth of a thousandth of a millimetre of it. The sums may have corners,
//! turn back in a point, run fast here and slow there, or stand still for a while: only the shape counts.
use ecad_say::Said;
use super::curve::curve as spans;
use kern_math::Vec3;
use kern_script::kernel::{Path, Seg3};

/// How far the lines may be from the sums.
pub const OFF: f64 = 1e-4;
/// A line that needs more places than this has more to it than a machine could make.
pub const MOST: usize = 4000;
/// Nothing is made this far out.
const FAR: f64 = 1e5;

/// Why a curve cannot be followed, and where.
#[derive(Clone, Debug, PartialEq)]
pub enum Lost { Sum(Said), Still, Far(f64), Jumps(f64, Vec3), Fine, Stopped }

type At<'a> = dyn Fn(f64) -> Result<Vec3, Said> + 'a;

/// A place on the curve and the `t` that leads there.
#[derive(Clone, Copy, Debug)]
struct Spot { t: f64, p: Vec3 }

struct Trace<'a> { f: &'a At<'a>, stop: &'a dyn Fn() -> bool, /** How long it is, roughly. */ long: f64, wide: f64 }

/// The curve from `a` to `b`, and whether it comes back to where it began.
pub fn follow(f: &At<'_>, a: f64, b: f64, stop: &dyn Fn() -> bool) -> Result<Path, Lost> {
    let mut q = Trace { f, stop, long: 0.0, wide: (b - a).abs() };
    // not in even steps of a round number, which a curve that repeats itself could hide behind
    let n = 67;
    let mut l = (0..=n).map(|i| q.spot(if i == n { b } else { a + (b - a) * i as f64 / n as f64 })).collect::<Result<Vec<_>, _>>()?;
    q.long = l.windows(2).map(|w| w[0].p.dist(w[1].p)).sum();
    if q.long < 1e-6 { return Err(Lost::Still); }
    let breaks = q.bends(&mut l)?;
    q.long = l.windows(2).map(|w| w[0].p.dist(w[1].p)).sum();
    let (first, last) = (l[0], l[l.len() - 1]);
    let closed = first.p.dist(last.p) < (q.long * 1e-7).max(1e-6);
    let last = if closed { Spot { p: first.p, ..last } } else { last };
    let ring = closed && breaks.is_empty();
    let from = std::iter::once(first).chain(breaks.iter().map(|b| b.1));
    let to = breaks.iter().map(|b| b.0).chain([last]);
    let mut segs = vec![];
    for (a, b) in from.zip(to) { q.piece(&l, a, b, ring, &mut segs)?; }
    if segs.is_empty() { return Err(Lost::Still); }
    Ok(Path { segs })
}

impl Trace<'_> {
    fn spot(&self, t: f64) -> Result<Spot, Lost> {
        let p = (self.f)(t).map_err(Lost::Sum)?;
        if p.norm() > FAR { return Err(Lost::Far(t)); }
        Ok(Spot { t, p })
    }

    /// Puts places in between until the way from each to the next hardly turns. Where it always does is a corner.
    fn bends(&self, l: &mut Vec<Spot>) -> Result<Vec<(Spot, Spot)>, Lost> {
        let (tiny, small) = (self.long * 1e-9, self.long * 1e-5);
        let mut wild: Vec<(f64, f64)> = vec![];
        let mut stands: Vec<(Spot, Spot)> = vec![];
        for _ in 0..80 {
            if (self.stop)() { return Err(Lost::Stopped); }
            if l.len() > MOST * 4 { return Err(Lost::Fine); }
            let mids = l.windows(2).map(|w| self.spot((w[0].t + w[1].t) / 2.0)).collect::<Result<Vec<_>, _>>()?;
            let mut split = vec![false; mids.len()];
            for (i, m) in mids.iter().enumerate() {
                let (u, v) = (l[i].p.dist(m.p), m.p.dist(l[i + 1].p));
                // most of the way within half the time is a jump, or a very hasty curve
                if u.min(v) < 0.02 * (u + v) && u + v > small {
                    if (l[i + 1].t - l[i].t).abs() < self.wide * 1e-11 { return Err(Lost::Jumps(((l[i].t + l[i + 1].t) * 5e5).round() / 1e6, m.p)); }
                    split[i] = true;
                }
            }
            // all places in a row. Where it stands still they are one, from its first to its last moment, with the span before and after it.
            let mut row: Vec<(Spot, Spot, usize, usize)> = vec![];
            for (i, s) in (0..l.len() + mids.len()).map(|k| (k, if k % 2 == 0 { l[k / 2] } else { mids[k / 2] })) {
                let (before, after) = (i.saturating_sub(1) / 2, (i / 2).min(mids.len() - 1));
                match row.last_mut() { Some(g) if g.0.p.dist(s.p) < tiny => (g.1, g.3) = (s, after), _ => row.push((s, s, before, after)) }
            }
            (wild, stands) = (vec![], vec![]);
            for w in row.windows(3) {
                let (u, v) = (w[1].0.p - w[0].1.p, w[2].0.p - w[1].1.p);
                if u.angle(v) <= 0.4 { continue; }
                if u.norm() + v.norm() < small { if w[1].0.t == w[1].1.t { wild.push((w[0].1.t, w[2].0.t)); } else { stands.push((w[1].0, w[1].1)); } }
                if u.norm() >= small / 2.0 { split[w[1].2] = true; }
                if v.norm() >= small / 2.0 { split[w[1].3] = true; }
            }
            if !split.contains(&true) { break; }
            let mut all = Vec::with_capacity(l.len() * 2);
            for (i, s) in l.iter().enumerate() { all.push(*s); if split.get(i) == Some(&true) { all.push(mids[i]); } }
            *l = all;
        }
        let mut out = stands;
        for (a, b) in wild {
            let c = self.corner(a, b)?;
            if [l[0], l[l.len() - 1]].iter().chain(out.iter().flat_map(|q| [&q.0, &q.1])).all(|q| q.t != c.t && (q.p.dist(c.p) > small || (q.t - c.t).abs() > self.wide * 1e-3)) { out.push((c, c)); }
        }
        let up = l[l.len() - 1].t > l[0].t;
        out.sort_by(|a, b| if up { a.0.t.total_cmp(&b.0.t) } else { b.0.t.total_cmp(&a.0.t) });
        Ok(out)
    }

    /// The corner that lies between these two: always into the half that turns most.
    fn corner(&self, a: f64, b: f64) -> Result<Spot, Lost> {
        let mut s = (0..5).map(|i| self.spot(a + (b - a) * i as f64 / 4.0)).collect::<Result<Vec<_>, _>>()?;
        for _ in 0..60 {
            if s[0].p.dist(s[2].p) + s[2].p.dist(s[4].p) < self.long * 1e-10 || (s[4].t - s[0].t).abs() < self.wide * 1e-13 { break; }
            let turn = |i: usize| { let (u, v) = (s[i].p - s[i - 1].p, s[i + 1].p - s[i].p); if u.norm() > 0.0 && v.norm() > 0.0 { u.angle(v) } else { 0.0 } };
            let k = (1..4).max_by(|a, b| turn(*a).total_cmp(&turn(*b))).unwrap_or(2);
            let (x, y, z) = (s[k - 1], s[k], s[k + 1]);
            s = vec![x, self.spot((x.t + y.t) / 2.0)?, y, self.spot((y.t + z.t) / 2.0)?, z];
        }
        // people put corners at round numbers
        let (t, w) = (s[2].t, (s[4].t - s[0].t).abs());
        for d in 0..7 { let k = 10f64.powi(d); let r = (t * k).round() / k; if (r - t).abs() <= w { return self.spot(r); } }
        Ok(s[2])
    }

    /// Which way it goes from here towards `to`, right at the beginning.
    fn way(&self, from: Spot, to: f64) -> Result<Vec3, Lost> {
        let mut d = to - from.t;
        let long = self.spot(to)?.p.dist(from.p);
        let mut near = None;
        // short, but long enough to have a direction
        for _ in 0..40 { let q = self.spot(from.t + d)?.p - from.p; if q.norm() < long * 1e-4 || q.norm() < self.long * 1e-8 { break; } near = Some((d, q)); d /= 2.0; }
        let Some((d, q)) = near else { return Ok(Vec3::ZERO) };
        let (u, v) = (q.normalized().unwrap_or(Vec3::ZERO), (self.spot(from.t + d / 2.0)?.p - from.p).normalized().unwrap_or(Vec3::ZERO));
        if v == Vec3::ZERO { return Ok(u); }
        Ok((v * 2.0 - u).normalized().unwrap_or(v))
    }

    /// One smooth piece, or two where it goes all the way round.
    fn piece(&self, l: &[Spot], a: Spot, b: Spot, ring: bool, out: &mut Vec<Seg3>) -> Result<(), Lost> {
        let up = b.t > a.t;
        let mut s = vec![a];
        // what lies on a corner already, or where nothing moved, adds nothing
        let gap = self.long * 2e-5;
        for q in l { if (if up { q.t > a.t && q.t < b.t } else { q.t < a.t && q.t > b.t }) && q.p.dist(s[s.len() - 1].p) > gap { s.push(*q); } }
        while s.len() > 1 && s[s.len() - 1].p.dist(b.p) <= gap { s.pop(); }
        s.push(b);
        // few to begin with: one wherever it has turned by a good part of a right angle
        let (mut kept, mut turned) = (vec![a], 0.0);
        for w in s.windows(3) {
            turned += (w[1].p - w[0].p).angle(w[2].p - w[1].p);
            if turned > 0.5 { kept.push(w[1]); turned = 0.0; }
        }
        if kept.len() < 4 && s.len() > 4 { kept = (0..4).map(|i| s[i * (s.len() - 1) / 4]).collect(); }
        kept.push(b);
        let whole = s;
        let mut s = kept;
        // at least one place between the ends, or nobody knows whether it goes anywhere
        if s.len() == 2 { let m = self.spot((a.t + b.t) / 2.0)?; if a.p.dist(b.p) < 1e-7 { if m.p.dist(a.p) < 1e-6 { return Ok(()); } } s.insert(1, m); }
        if let Some(d) = (b.p - a.p).normalized() && whole.iter().all(|q| { let v = q.p - a.p; (v - d * v.dot(d)).norm() < 1e-7 }) && whole.windows(2).all(|w| (w[1].p - w[0].p).dot(d) >= 0.0) { out.push(Seg3::Line { a: a.p, b: b.p }); return Ok(()); }
        let mut ends = [self.way(a, s[1].t)?, -self.way(b, s[s.len() - 2].t)?];
        if ring && ends[0].angle(ends[1]) < 1e-3 { let m = (ends[0] + ends[1]).normalized().unwrap_or(ends[0]); ends = [m, m]; }
        for _ in 0..40 {
            if (self.stop)() { return Err(Lost::Stopped); }
            if s.len() > MOST { return Err(Lost::Fine); }
            let p: Vec<Vec3> = s.iter().map(|q| q.p).collect();
            let h: Vec<f64> = p.windows(2).map(|w| w[0].dist(w[1])).collect();
            let d = clamped(&p, &h, ends);
            let mut seen = Vec::with_capacity(h.len());
            for i in 0..h.len() {
                let mut worst: f64 = 0.0;
                let mut mid = s[i];
                for k in 1..4 {
                    let q = self.spot(s[i].t + (s[i + 1].t - s[i].t) * k as f64 / 4.0)?;
                    if k == 2 { mid = q; }
                    worst = worst.max(beside(q.p, [p[i], p[i] + d[i] * (h[i] / 3.0), p[i + 1] - d[i + 1] * (h[i] / 3.0), p[i + 1]]));
                }
                seen.push((worst, mid));
            }
            if seen.iter().all(|q| q.0 <= OFF) {
                let n = h.len();
                let half = if ring && n > 1 { n / 2 } else { n };
                out.push(Seg3::Nurbs(spans(&p, &h, &d, 0, half)));
                if half < n { out.push(Seg3::Nurbs(spans(&p, &h, &d, half, n))); }
                return Ok(());
            }
            // a span next to one half as long is worse than among its like, so whatever is nearly too far off goes along
            let mut all = Vec::with_capacity(s.len() * 2);
            for (i, (worst, mid)) in seen.iter().enumerate() { all.push(s[i]); if *worst > OFF / 3.0 && mid.p.dist(p[i]).min(mid.p.dist(p[i + 1])) > OFF / 100.0 { all.push(*mid); } }
            // nothing is left to split, and it still does not fit
            if all.len() + 1 == s.len() { return Err(Lost::Fine); }
            all.push(b);
            s = all;
        }
        Err(Lost::Fine)
    }
}

/// The speeds at the places of the line through them whose bend goes on over each, and that begins and ends as told.
pub fn clamped(p: &[Vec3], h: &[f64], ends: [Vec3; 2]) -> Vec<Vec3> {
    let n = p.len();
    let mut d = vec![ends[0]; n];
    d[n - 1] = ends[1];
    // each speed hangs on its two neighbours only: once forwards, once backwards
    let mut c = vec![0.0; n];
    for i in 1..n - 1 {
        let (l, r) = (1.0 / h[i - 1], 1.0 / h[i]);
        let sum = ((p[i + 1] - p[i]) * (r * r) + (p[i] - p[i - 1]) * (l * l)) * 3.0;
        let k = 2.0 * (l + r) - l * c[i - 1];
        c[i] = r / k;
        d[i] = (sum - d[i - 1] * l) / k;
    }
    for i in (1..n - 1).rev() { d[i] = d[i] - d[i + 1] * c[i]; }
    d
}

/// How far a place is from a short curve with these poles.
fn beside(q: Vec3, [a, b, c, d]: [Vec3; 4]) -> f64 {
    let at = |t: f64| { let s = 1.0 - t; a * (s * s * s) + b * (3.0 * s * s * t) + c * (3.0 * s * t * t) + d * (t * t * t) };
    let speed = |t: f64| { let s = 1.0 - t; ((b - a) * (s * s) + (c - b) * (2.0 * s * t) + (d - c) * (t * t)) * 3.0 };
    let l = d - a;
    let mut t = if l.norm2() > 0.0 { ((q - a).dot(l) / l.norm2()).clamp(0.0, 1.0) } else { 0.5 };
    let mut best = at(t).dist(q);
    for _ in 0..8 {
        let v = speed(t);
        if v.norm2() == 0.0 { break; }
        t = (t + (q - at(t)).dot(v) / v.norm2()).clamp(0.0, 1.0);
        let now = at(t).dist(q);
        if best - now < 1e-12 { best = best.min(now); break; }
        best = now;
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    /// Follows it, and checks every line against the sums at many places that the program did not look at.
    #[track_caller]
    fn good(f: impl Fn(f64) -> [f64; 3], a: f64, b: f64) -> (usize, usize, f64) {
        let at = |t: f64| { let p = f(t); Ok(Vec3::new(p[0], p[1], p[2])) };
        let w = follow(&at, a, b, &|| false).unwrap();
        let mut all: Vec<Vec3> = vec![];
        let mut last: Option<Vec3> = None;
        let mut knots = 0;
        for s in &w.segs {
            let p = match s { Seg3::Line { a, b } => vec![*a, *b], Seg3::Nurbs(c) => { assert!(c.wrong().is_none(), "{:?}", c.wrong()); knots += c.poles.len(); c.points(40) } _ => panic!() };
            if let Some(q) = last { assert!(q.dist(p[0]) < 1e-9, "a gap of {}", q.dist(p[0])); }
            last = p.last().copied();
            all.extend(p);
        }
        assert!(all[0].dist(at(a).unwrap()) < 1e-6 && all[all.len() - 1].dist(at(b).unwrap()) < 1e-5);
        // the way back and forth between both, as they go along together
        let mut k = 0;
        for i in 0..=3331 {
            let q = at(a + (b - a) * i as f64 / 3331.0).unwrap();
            let near = |k: usize| { let (u, v) = (all[k], all[k + 1]); let d = v - u; let t = if d.norm2() > 0.0 { ((q - u).dot(d) / d.norm2()).clamp(0.0, 1.0) } else { 0.0 }; q.dist(u + d * t) };
            let best = (k..(k + 4000).min(all.len() - 1)).min_by(|x, y| near(*x).total_cmp(&near(*y))).unwrap();
            assert!(near(best) < 6e-4, "{} away at {i}", near(best));
            k = best.saturating_sub(200);
        }
        (w.segs.len(), knots, super::super::curve::length(&w))
    }

    #[test]
    fn smooth_ones() {
        let (n, k, l) = good(|t| [20.0 * t.cos(), 20.0 * t.sin(), 0.0], 0.0, TAU);
        assert!(n == 2 && k < 100 && (l - 40.0 * PI).abs() < 1e-3, "{n} {k} {l}");
        let (n, _, l) = good(|t| [10.0 * t.cos(), 10.0 * t.sin(), 3.0 * t], 0.0, 20.0);
        assert!(n == 1 && (l - 20.0 * 10f64.hypot(3.0)).abs() < 1e-3, "{n} {l}");
        // backwards as well
        assert_eq!(good(|t| [t, t * t / 20.0, 0.0], 30.0, -30.0).0, 1);
        good(|t| [(30.0 + 5.0 * (12.0 * t).cos()) * t.cos(), (30.0 + 5.0 * (12.0 * t).cos()) * t.sin(), 5.0 * (12.0 * t).sin()], 0.0, TAU);
        // fast here and slow there, and a beginning with no speed or with far too much
        good(|t| [t.powi(3), t.powi(3) * 0.5, t.powi(6) * 0.01], 0.0, 3.0);
        good(|t| [t, 10.0 * t.sqrt(), 0.0], 0.0, 40.0);
        good(|t| [t.exp(), t, 0.0], -5.0, 5.0);
        // a straight one stays straight
        assert_eq!(good(|t| [t, 2.0 * t, 5.0 - t], 0.0, 9.0), (1, 0, 9.0 * 6f64.sqrt()));
    }

    #[test]
    fn corners_and_points() {
        assert_eq!(good(|t| [t, (t - 0.3).abs() * 10.0, 0.0], -3.0, 4.0).0, 2);
        assert_eq!(good(|t| [t, (t * 1.7).sin().abs() * 10.0, 0.0], 0.0, 9.0).0, 5);
        // an arch after the other, and it stands still between them
        let (n, _, l) = good(|t| [5.0 * (t - t.sin()), 5.0 * (1.0 - t.cos()), 0.0], 0.0, 3.0 * TAU);
        assert!(n == 3 && (l - 120.0).abs() < 2e-3, "{n} {l}");
        // a star with four points, closed
        let (n, _, l) = good(|t| [30.0 * t.cos().powi(3), 30.0 * t.sin().powi(3), 0.0], 0.0, TAU);
        assert!(n == 4 && (l - 180.0).abs() < 2e-3, "{n} {l}");
        // it waits in a corner and goes on another way
        assert_eq!(good(|t| [t.min(2.0) * 10.0, (t - 5.0).max(0.0) * 7.0, 0.0], 0.0, 9.0).0, 2);
        // there and back the same way
        assert_eq!(good(|t| [10.0 - t.abs(), 0.0, 0.0], -5.0, 5.0).0, 2);
    }

    #[test]
    fn what_cannot_be_followed() {
        let no = |f: &dyn Fn(f64) -> [f64; 3], a: f64, b: f64| follow(&|t| { let p = f(t); Ok(Vec3::new(p[0], p[1], p[2])) }, a, b, &|| false).unwrap_err();
        assert_eq!(no(&|_| [1.0, 2.0, 3.0], 0.0, 1.0), Lost::Still);
        assert!(matches!(no(&|t| [t, t.floor(), 0.0], 0.5, 1.7), Lost::Jumps(t, _) if t == 1.0));
        assert!(matches!(no(&|t| [t, 1.0 / (t - 0.5), 0.0], 0.0, 1.2), Lost::Far(_) | Lost::Jumps(..)));
        assert_eq!(no(&|t| [t, (t * 1e5).sin() * 10.0, 0.0], 0.0, 100.0), Lost::Fine);
        assert_eq!(follow(&|_| Err("no".into()), 0.0, 1.0, &|| false).unwrap_err(), Lost::Sum("no".into()));
        assert_eq!(follow(&|t| Ok(Vec3::new(t, t * t, 0.0)), 0.0, 1.0, &|| true).unwrap_err(), Lost::Stopped);
    }
}
