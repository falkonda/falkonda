//! Words lie on a face as on a sheet of paper: `x` runs along their lines and `y` up from line to line, both measured on
//! the face, which may be flat or round.
use crate::place::flat;
use kern_math::{Frame, Point2, Vec3};
use kern_occt::show::Sits;
use kern_script::kernel::{Profile, Seg2};
use std::f64::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sheet { Flat(Frame), Round(Round) }

/// A face that comes from turning a line about an axis. It is measured from the direction `e`, which is square to the axis `d`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    o: Vec3,
    d: Vec3,
    e: Vec3,
    rise: Rise,
    /// Where on its rising line `y`, or for a lying one `x`, begins.
    from: f64,
    hollow: bool,
    /// The axis lies, and the lines of a text run along it instead of around it.
    lying: bool,
    /// Turned half round, because it would stand on its head here.
    over: bool,
}

/// What is turned: a straight line, `r` from the axis at height 0, or a circle whose middle is `m` from the axis at height `h`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rise { Line { r: f64, dr: f64, dh: f64 }, Arc { m: f64, h: f64, r: f64 } }

/// The space over a piece of a round face: `profile` turned about the line through `o` by `angle`.
#[derive(Clone, Debug, PartialEq)]
pub struct Under {
    pub profile: Profile,
    pub o: Vec3,
    pub axis: Vec3,
    pub angle: f64,
    /// How far a straight wall around the letter must reach down and up to pass through all of it.
    pub span: (f64, f64),
}

/// A face that turns away from a letter by more than 60 degrees cannot carry it.
const TURN: f64 = 0.5;

impl Rise {
    /// Distance from the axis and height after the way `t`, and the direction there.
    fn at(&self, t: f64) -> ([f64; 2], [f64; 2]) {
        match *self {
            Rise::Line { r, dr, dh } => ([r + dr * t, dh * t], [dr, dh]),
            Rise::Arc { m, h, r } => { let (s, c) = (t / r).sin_cos(); ([m + r * c, h + r * s], [-s, c]) }
        }
    }
    /// The way from `from` to the place nearest to a point, and how far the point is off the line, away from the axis or the middle.
    fn find(&self, rho: f64, high: f64, from: f64) -> (f64, f64) {
        match *self {
            Rise::Line { r, dr, dh } => ((rho - r) * dr + high * dh - from, (rho - r) * dh - high * dr),
            Rise::Arc { m, h, r } => { let a = (high - h).atan2(rho - m) - from / r; ((a - TAU * (a / TAU).round()) * r, (rho - m).hypot(high - h) - r) }
        }
    }
    fn ball(&self) -> bool { matches!(self, Rise::Arc { m, .. } if *m == 0.0) }
}

impl Round {
    /// Out of the axis after an angle, and the direction around it there.
    fn turned(&self, a: f64) -> (Vec3, Vec3) { let ((s, c), w) = (a.sin_cos(), self.d.cross(self.e)); (self.e * c + w * s, w * c - self.e * s) }
    /// Whether the lines of a text run the way in which angles grow.
    fn hand(&self) -> f64 { if self.hollow == self.lying { 1.0 } else { -1.0 } }
    fn out(&self) -> f64 { if self.hollow { -1.0 } else { 1.0 } }
    /// From a place on the sheet to the ways around and along, or back.
    fn ways(&self, p: Point2) -> Point2 { let k = if self.over { -1.0 } else { 1.0 }; if self.lying { Point2::new(p.y * k, p.x * k) } else { Point2::new(p.x * k, p.y * k) } }

    fn angle(&self, w: Point2) -> Option<f64> {
        let rho = self.rise.at(self.from + w.y).0[0];
        // on the very top of a ball every direction is the same
        if rho.abs() < 1e-6 && self.rise.ball() { return Some(0.0); }
        (rho >= 1e-6).then(|| self.hand() * w.x / rho)
    }

    fn frame(&self, p: Point2) -> Option<Frame> {
        let w = self.ways(p);
        let (e, side) = self.turned(self.angle(w)?);
        let ([rho, h], [dr, dh]) = self.rise.at(self.from + w.y);
        let x = if self.lying { e * dr + self.d * dh } else { side * self.hand() };
        Frame::new(self.o + self.d * h + e * rho, (e * dh - self.d * dr) * self.out(), if self.over { -x } else { x })
    }

    /// Angle, way along, how far off the surface and how far from the axis a point is.
    fn split(&self, q: Vec3) -> (f64, f64, f64, f64) {
        let v = q - self.o;
        let h = v.dot(self.d);
        let r = v - self.d * h;
        let rho = r.norm();
        let (t, off) = self.rise.find(rho, h, self.from);
        (r.dot(self.d.cross(self.e)).atan2(r.dot(self.e)), t, off, rho)
    }

    fn about(&self, at: Point2) -> Option<Self> {
        let f = self.frame(at)?;
        if self.rise.ball() { return Some(self.ball(&f)); }
        let w = self.ways(at);
        Some(Self { e: self.turned(self.angle(w)?).0, from: self.from + w.y, over: self.over != (f.y().z < -0.7), ..*self })
    }

    /// A ball has no axis of its own. This one stands square to a place, which so comes to lie on the equator.
    fn ball(&self, f: &Frame) -> Self {
        let Rise::Arc { h, r, .. } = self.rise else { return *self };
        Self { o: self.o + self.d * h, d: f.y(), e: f.z() * self.out(), rise: Rise::Arc { m: 0.0, h: 0.0, r }, from: 0.0, hollow: self.hollow, lying: false, over: false }
    }

    /// The profile of the space between two heights over the face, for a piece of its rising line, seen after the angle `a`.
    fn slab(&self, (t0, t1): (f64, f64), a: f64, lo: f64, hi: f64, near: f64) -> Option<Profile> {
        let (in_, out) = if self.hollow { (-hi, -lo) } else { (lo, hi) };
        let at = |t: f64, off: f64| { let ([rho, h], [dr, dh]) = self.rise.at(self.from + t); Point2::new(rho + off * dh, h - off * dr) };
        let c = [at(t0, in_), at(t0, out), at(t1, out), at(t1, in_)];
        if c.iter().any(|p| p.x < near) { return None; }
        let run = |a: Point2, b: Point2, ccw: bool| match self.rise { Rise::Line { .. } => Seg2::Line { a, b }, Rise::Arc { m, h, .. } => Seg2::Arc { a, b, center: Point2::new(m, h), ccw } };
        if let Rise::Arc { r, .. } = self.rise { if r + in_ < 1e-3 * r || t1 - t0 > 5.5 * r { return None; } }
        let e = self.turned(a).0;
        Some(Profile { frame: Frame::new(self.o, e.cross(self.d), e)?, outer: vec![Seg2::Line { a: c[0], b: c[1] }, run(c[1], c[2], true), Seg2::Line { a: c[2], b: c[3] }, run(c[3], c[0], false)], holes: vec![] })
    }
}

impl Sheet {
    /// None for a face that is neither flat nor round. `hollow` says that it bends towards the outside, like the wall of a hole.
    pub fn of(sits: &Sits, hollow: bool) -> Option<Self> {
        let round = |o: Vec3, axis: Vec3, rise: &dyn Fn(Vec3, f64) -> Rise| {
            let lying = axis.z.abs() < 0.7;
            let way = if !lying { axis.z } else if axis.x.abs() > 1e-9 { axis.x } else { axis.y };
            let d = if way < 0.0 { -axis } else { axis };
            // measured from the front, or from the top where it lies; a hole shows its far wall there
            let to = if lying { Vec3::Z } else { -Vec3::Y };
            let e = (to - d * to.dot(d)).normalized().or_else(|| d.any_perp())?;
            let foot = o - d * o.dot(d);
            let rise = rise(d, o.dot(d));
            let far = hollow && !matches!(rise, Rise::Arc { m, .. } if m != 0.0);
            Some(Sheet::Round(Round { o: foot, d, e: if far { -e } else { e }, rise, from: 0.0, hollow, lying, over: false }))
        };
        match *sits {
            Sits::Plane { o, n } => Some(Sheet::Flat(flat(o, n))),
            Sits::Cylinder { o, axis, r } => round(o, axis, &|_, _| Rise::Line { r, dr: 0.0, dh: 1.0 }),
            Sits::Cone { tip, axis, half } => round(tip, axis, &|d, h| { let k = if axis.dot(d) > 0.0 { 1.0 } else { -1.0 }; Rise::Line { r: -k * h * half.tan(), dr: k * half.sin(), dh: half.cos() } }),
            Sits::Sphere { o, r } => round(o, Vec3::Z, &|_, h| Rise::Arc { m: 0.0, h, r }),
            Sits::Torus { o, axis, major, minor } => round(o, axis, &|_, h| Rise::Arc { m: major, h, r: minor }),
            Sits::Other => None,
        }
    }

    /// The place `p` of the sheet, with `z` out of the material.
    pub fn frame(&self, p: Point2) -> Option<Frame> { match self { Sheet::Flat(f) => Some(f.with_origin(f.to_world(Vec3::new(p.x, p.y, 0.0)))), Sheet::Round(r) => r.frame(p) } }

    /// The same sheet with its middle at a place, and so that it can be read there without standing on one's head.
    pub fn about(&self, at: Point2) -> Option<Self> { match self { Sheet::Flat(_) => self.frame(at).map(Sheet::Flat), Sheet::Round(r) => r.about(at).map(Sheet::Round) } }

    /// `d` deep in the material under a place.
    pub fn below(&self, p: Point2, d: f64) -> Option<Vec3> { let f = self.frame(p)?; Some(f.origin() - f.z() * d) }

    /// Whether what stands there would run into the other end of the text, once around the face.
    pub fn laps(&self, p: Point2) -> bool {
        let Sheet::Round(r) = self else { return false };
        let w = r.ways(p);
        r.angle(w).is_none_or(|a| a.abs() > 0.97 * PI) || matches!(r.rise, Rise::Arc { r, .. } if w.y.abs() > 0.97 * PI * r)
    }

    /// The way once around the face at a place, and whether the lines of a text run that way. None on a flat face.
    pub fn girth(&self, p: Point2) -> Option<(f64, bool)> {
        let Sheet::Round(r) = self else { return None };
        let rho = r.rise.at(r.from + r.ways(p).y).0[0];
        (rho >= 1e-6).then_some((TAU * rho, !r.lying))
    }

    /// The same place, counted so that it is less than half a turn from another one.
    pub fn near(&self, p: Point2, to: Point2) -> Point2 {
        let (Some((g, across)), Some((h, _))) = (self.girth(p), self.girth(to)) else { return p };
        let by = |v: f64, m: f64| v - (v / g - m / h).round() * g;
        if across { Point2::new(by(p.x, to.x), p.y) } else { Point2::new(p.x, by(p.y, to.y)) }
    }

    /// Where something put down at `p` is meant to be: in line with a quarter turn of the face or with its middle `mid` if
    /// that is nearer than `near`, else at whole millimetres. Says for both ways whether it is in line.
    pub fn snap(&self, p: Point2, mid: Point2, near: f64) -> (Point2, [bool; 2]) {
        let whole = |v: f64, marks: &[f64]| match marks.iter().copied().filter(|m| (m - v).abs() < near).min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())) { Some(m) => (m, true), None => (v.round(), false) };
        let Some((girth, across)) = self.girth(p) else { let (x, y) = (whole(p.x, &[mid.x]), whole(p.y, &[mid.y])); return (Point2::new(x.0, y.0), [x.1, y.1]) };
        let turn = |v: f64| whole(v, &[(v / girth * 4.0).round() * girth / 4.0]);
        // a ball and a ring are at their widest at 0
        let zero = matches!(self, Sheet::Round(Round { rise: Rise::Arc { .. }, .. }));
        let along = |v: f64, m: f64| if zero { whole(v, &[m, 0.0]) } else { whole(v, &[m]) };
        let (x, y) = if across { (turn(p.x), along(p.y, mid.y)) } else { (along(p.x, mid.x), turn(p.y)) };
        (Point2::new(x.0, y.0), [x.1, y.1])
    }

    /// A line on the face through a place, `long` to both sides, along `x` or up `y`.
    pub fn through(&self, p: Point2, up: bool, long: f64) -> Vec<Vec3> {
        (-24..=24).filter_map(|i| { let t = long * i as f64 / 24.0; self.frame(if up { Point2::new(p.x, p.y + t) } else { Point2::new(p.x + t, p.y) }) }).map(|f| f.origin()).collect()
    }

    /// The place of the sheet that is nearest to a point.
    pub fn find(&self, q: Vec3) -> Point2 {
        match self {
            Sheet::Flat(f) => { let p = f.to_local(q); Point2::new(p.x, p.y) }
            Sheet::Round(r) => { let (a, t, ..) = r.split(q); r.ways(Point2::new(a * r.rise.at(r.from + t).0[0] * r.hand(), t)) }
        }
    }

    /// How high a point is over the face, out of the material.
    pub fn off(&self, q: Vec3) -> f64 { match self { Sheet::Flat(f) => f.to_local(q).z, Sheet::Round(r) => r.split(q).2 * r.out() } }

    /// The direction out of the material at the place that is nearest to a point.
    pub fn out(&self, q: Vec3) -> Vec3 {
        match self {
            Sheet::Flat(f) => f.z(),
            Sheet::Round(r) => { let (a, t, ..) = r.split(q); let (_, [dr, dh]) = r.rise.at(r.from + t); (r.turned(a).0 * dh - r.d * dr) * r.out() }
        }
    }

    /// Where the straight line through a place of the letter that stands at `f` is `h` over the face, counted along `f.z()`.
    pub fn over(&self, f: &Frame, p: Point2, h: f64) -> Option<f64> {
        let mut z = h;
        for _ in 0..40 {
            let q = f.to_world(Vec3::new(p.x, p.y, z));
            let (e, k) = (self.off(q) - h, self.out(q).dot(f.z()));
            if k < TURN { return None; }
            if e.abs() < 1e-10 { return Some(z); }
            z -= e / k;
        }
        None
    }

    /// The space from `lo` to `hi` over the face, as wide as the letter with these points that stands at `f`. None if the
    /// letter is too large for this face.
    pub fn under(&self, f: &Frame, points: &[Point2], lo: f64, hi: f64) -> Option<Under> {
        let Sheet::Round(r) = self else { return None };
        let (a, t, ..) = r.split(f.origin());
        let r = if r.rise.ball() { r.ball(f) } else { Round { e: r.turned(a).0, from: r.from + t, ..*r } };
        let (mut a, mut t, mut z, mut near) = ([f64::INFINITY, f64::NEG_INFINITY], [f64::INFINITY, f64::NEG_INFINITY], [f64::INFINITY, f64::NEG_INFINITY], f64::INFINITY);
        let grow = |r: &mut [f64; 2], v: f64| { r[0] = r[0].min(v); r[1] = r[1].max(v); };
        for p in points {
            for h in [lo, hi] {
                let up = self.over(f, *p, h)?;
                let (w, along, _, rho) = r.split(f.to_world(Vec3::new(p.x, p.y, up)));
                grow(&mut a, w); grow(&mut t, along); grow(&mut z, up);
                near = near.min(rho);
            }
        }
        if !near.is_finite() || near < 1e-6 { return None; }
        let mut room = 0.2 + 0.1 * ((a[1] - a[0]) * near).max(t[1] - t[0]);
        for _ in 0..8 {
            let (from, to) = (a[0] - room / near, a[1] + room / near);
            if to - from < 1.75 * PI && let Some(profile) = r.slab((t[0] - room, t[1] + room), from, lo, hi, near * 0.2) { return Some(Under { profile, o: r.o, axis: r.d, angle: to - from, span: (z[0] - room, z[1] + room) }); }
            room /= 2.0;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(x: f64, y: f64, z: f64) -> Vec3 { Vec3::new(x, y, z) }
    fn p(x: f64, y: f64) -> Point2 { Point2::new(x, y) }
    fn near(a: Vec3, b: Vec3) { assert!(a.dist(b) < 1e-9, "{a:?} instead of {b:?}"); }
    fn all() -> Vec<(Sits, bool)> {
        let tilt = v(1.0, 2.0, 3.0).normalized().unwrap();
        let mut out = vec![];
        for axis in [Vec3::Z, -Vec3::Z, Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, tilt, -tilt, v(3.0, 0.0, 1.0).normalized().unwrap()] {
            for hollow in [false, true] {
                out.push((Sits::Cylinder { o: v(3.0, -4.0, 5.0), axis, r: 12.0 }, hollow));
                out.push((Sits::Cone { tip: v(3.0, -4.0, 5.0) - axis * 60.0, axis, half: 0.4 }, hollow));
                out.push((Sits::Torus { o: v(3.0, -4.0, 5.0), axis, major: 30.0, minor: 8.0 }, hollow));
            }
        }
        for hollow in [false, true] { out.push((Sits::Sphere { o: v(3.0, -4.0, 5.0), r: 15.0 }, hollow)); }
        out
    }
    /// How far a point is off a surface, worked out in another way.
    fn off(s: &Sits, q: Vec3) -> f64 {
        match *s {
            Sits::Plane { o, n } => (q - o).dot(n),
            Sits::Cylinder { o, axis, r } => (q - o).cross(axis).norm() - r,
            Sits::Cone { tip, axis, half } => { let a = axis.angle(q - tip); (a - half).sin() * q.dist(tip) }
            Sits::Sphere { o, r } => q.dist(o) - r,
            Sits::Torus { o, axis, major, minor } => { let u = q - o; let h = u.dot(axis); ((u - axis * h).norm() - major).hypot(h) - minor }
            Sits::Other => 0.0,
        }
    }

    #[test]
    fn places_are_found_again_on_every_face() {
        for (s, hollow) in all() {
            let sheet = Sheet::of(&s, hollow).unwrap();
            // half way up a cone, where it is as wide as the others
            let mid = if let Sits::Cone { .. } = s { let m = sheet.find(v(3.0, -4.0, 5.0)); if sheet.girth(m).unwrap().1 { p(0.0, m.y) } else { p(m.x, 0.0) } } else { p(0.0, 0.0) };
            for (x, y) in [(0.0, 0.0), (7.0, 3.0), (-9.0, 5.0), (4.0, -8.0)] {
                let at = p(mid.x + x, mid.y + y);
                let f = sheet.frame(at).unwrap();
                let sign = if hollow { -1.0 } else { 1.0 };
                assert!(off(&s, f.origin()).abs() < 1e-9, "{s:?}");
                assert!((off(&s, f.origin() + f.z() * 0.5) * sign - 0.5).abs() < 1e-9, "{s:?} {hollow}");
                assert!((sheet.off(f.origin() + f.z() * 0.5) - 0.5).abs() < 1e-9 && sheet.out(f.origin()).dist(f.z()) < 1e-9);
                assert!(sheet.find(f.origin()).dist(at) < 1e-9, "{s:?}");
                // a small step on the sheet is the same step on the face
                for (d, w) in [(p(1e-4, 0.0), f.x()), (p(0.0, 1e-4), f.y())] {
                    let q = sheet.about(at).unwrap();
                    let (m, n) = (q.frame(p(0.0, 0.0)).unwrap(), q.frame(d).unwrap());
                    assert!(m.origin().dist(f.origin()) < 1e-9 && m.z().dist(f.z()) < 1e-9);
                    let k = if m.x().dot(f.x()) > 0.0 { 1.0 } else { -1.0 };
                    assert!(((n.origin() - m.origin()) * (1e4 * k)).dist(w) < 1e-4, "{s:?} {d:?}");
                }
            }
        }
    }

    #[test]
    fn words_stand_upright_where_they_are_read() {
        let at = |s: Sits, hollow: bool, q: Vec3| { let k = Sheet::of(&s, hollow).unwrap(); let f = k.about(k.find(q)).unwrap().frame(p(0.0, 0.0)).unwrap(); (f.x(), f.y(), f.z()) };
        let tube = |axis: Vec3| Sits::Cylinder { o: Vec3::ZERO, axis, r: 10.0 };
        // the same as on the flat faces around it
        for (axis, hollow, q, want) in [
            (Vec3::Z, false, v(0.0, -10.0, 4.0), (Vec3::X, Vec3::Z, -Vec3::Y)), (Vec3::Z, false, v(10.0, 0.0, 4.0), (Vec3::Y, Vec3::Z, Vec3::X)), (-Vec3::Z, false, v(0.0, 10.0, 4.0), (-Vec3::X, Vec3::Z, Vec3::Y)),
            (Vec3::Z, true, v(0.0, 10.0, 4.0), (Vec3::X, Vec3::Z, -Vec3::Y)), (Vec3::Z, true, v(-10.0, 0.0, 4.0), (Vec3::Y, Vec3::Z, Vec3::X)),
            (Vec3::X, false, v(4.0, 0.0, 10.0), (Vec3::X, Vec3::Y, Vec3::Z)), (-Vec3::X, false, v(4.0, -10.0, 0.0), (Vec3::X, Vec3::Z, -Vec3::Y)), (Vec3::X, false, v(4.0, 10.0, 0.0), (-Vec3::X, Vec3::Z, Vec3::Y)), (Vec3::X, false, v(4.0, 0.0, -10.0), (Vec3::X, -Vec3::Y, -Vec3::Z)),
            (Vec3::X, true, v(4.0, 0.0, -10.0), (Vec3::X, Vec3::Y, Vec3::Z)),
        ] { let f = at(tube(axis), hollow, q); near(f.0, want.0); near(f.1, want.1); near(f.2, want.2); }
        // on top of a ring and inside of it
        let ring = Sits::Torus { o: Vec3::ZERO, axis: Vec3::Z, major: 30.0, minor: 8.0 };
        let f = at(ring, false, v(0.0, -30.0, 8.0));
        near(f.0, Vec3::X); near(f.1, Vec3::Y);
        near(at(ring, false, v(0.0, 22.0, 0.0)).1, Vec3::Z);
        // the very top of a ball
        let ball = Sits::Sphere { o: v(1.0, 2.0, 3.0), r: 10.0 };
        near(at(ball, false, v(1.0, 2.0, 13.0)).2, Vec3::Z);
        assert!(at(ball, false, v(1.0, -8.0, 3.0)).1.dist(Vec3::Z) < 1e-9);
    }

    #[test]
    fn a_text_falls_into_line() {
        let s = Sheet::of(&Sits::Cylinder { o: v(0.0, 0.0, 5.0), axis: Vec3::Z, r: 20.0 }, false).unwrap();
        let quarter = 10.0 * PI;
        assert_eq!(s.girth(p(3.0, 4.0)), Some((40.0 * PI, true)));
        // to the right of the shaft, half way up
        assert_eq!(s.snap(p(quarter + 0.7, 14.2), p(0.0, 15.0), 1.0), (p(quarter, 15.0), [true, true]));
        assert_eq!(s.snap(p(-2.0 * quarter - 0.7, 11.2), p(0.0, 15.0), 1.0), (p(-2.0 * quarter, 11.0), [true, false]));
        assert_eq!(s.snap(p(7.4, 11.2), p(0.0, 15.0), 1.0), (p(7.0, 11.0), [false, false]));
        for q in s.through(p(quarter, 15.0), true, 10.0) { near(v(20.0, 0.0, q.z), q); }
        for q in s.through(p(quarter, 15.0), false, 10.0) { assert!((q.z - 15.0).abs() < 1e-9 && (q.x.hypot(q.y) - 20.0).abs() < 1e-9); }
        // a lying one is turned around its other way
        let s = Sheet::of(&Sits::Cylinder { o: Vec3::ZERO, axis: Vec3::X, r: 20.0 }, false).unwrap();
        assert_eq!(s.girth(p(3.0, 4.0)), Some((40.0 * PI, false)));
        assert_eq!(s.snap(p(14.2, quarter - 0.5), p(15.0, 0.0), 1.0), (p(15.0, quarter), [true, true]));
        let ball = Sheet::of(&Sits::Sphere { o: Vec3::ZERO, r: 20.0 }, false).unwrap();
        assert_eq!(ball.snap(p(0.4, -0.6), p(0.0, 9.0), 1.0), (p(0.0, 0.0), [true, true]));
        let flat = Sheet::Flat(Frame::WORLD);
        assert_eq!((flat.girth(p(1.0, 1.0)), flat.snap(p(4.6, 7.2), p(5.0, 0.0), 1.0)), (None, (p(5.0, 7.0), [true, false])));
    }

    #[test]
    fn letters_keep_their_distance_around_a_curve() {
        let s = Sheet::of(&Sits::Cylinder { o: Vec3::ZERO, axis: Vec3::Z, r: 10.0 }, false).unwrap().about(p(3.0, 5.0)).unwrap();
        let (a, b) = (s.frame(p(-5.0, 0.0)).unwrap(), s.frame(p(5.0, 0.0)).unwrap());
        assert!((a.origin().dist(b.origin()) - 20.0 * 0.5f64.sin()).abs() < 1e-9 && (a.z().angle(b.z()) - 1.0).abs() < 1e-9);
        assert!((a.origin().z - 5.0).abs() < 1e-9);
        // two lines on a cone stay below each other, wherever they are
        let cone = Sheet::of(&Sits::Cone { tip: v(0.0, 0.0, 40.0), axis: -Vec3::Z, half: 0.5 }, false).unwrap();
        let s = cone.about(cone.find(v(15.0, 5.0, 8.0))).unwrap();
        let turn = |q: Vec3| q.y.atan2(q.x);
        assert!((turn(s.frame(p(0.0, 0.0)).unwrap().origin()) - turn(s.frame(p(0.0, -8.0)).unwrap().origin())).abs() < 1e-9);
        assert!(cone.frame(p(0.0, 60.0)).is_none(), "past the tip");
        // over the top of a ball too
        let ball = Sheet::of(&Sits::Sphere { o: Vec3::ZERO, r: 20.0 }, false).unwrap();
        let s = ball.about(ball.find(v(0.0, 0.0, 20.0))).unwrap();
        for (x, y) in [(6.0, 0.0), (-6.0, 0.0), (0.0, 6.0), (0.0, -6.0)] { assert!((s.frame(p(x, y)).unwrap().z().angle(Vec3::Z) - 0.3).abs() < 1e-9); }
    }

    #[test]
    fn the_space_under_a_letter_holds_all_of_it() {
        let letter: Vec<Point2> = [(-2.0, -3.0), (2.0, -3.0), (2.0, 3.0), (-2.0, 3.0), (0.0, 3.0), (0.0, 0.0)].map(|q| p(q.0, q.1)).to_vec();
        for (s, hollow) in all() {
            let sheet = Sheet::of(&s, hollow).unwrap();
            let mid = if let Sits::Cone { .. } = s { sheet.find(v(3.0, -4.0, 5.0)) } else { p(0.0, 0.0) };
            for place in [p(mid.x, mid.y), p(mid.x + 30.0, mid.y + 2.0)] {
                let f = sheet.about(place).unwrap().frame(p(1.0, 1.0)).unwrap();
                let u = sheet.under(&f, &letter, -0.4, 0.3).unwrap_or_else(|| panic!("{s:?}"));
                // a closed profile beside the axis, and counter-clockwise
                let ends: Vec<(Point2, Point2)> = u.profile.outer.iter().map(|s| match s { Seg2::Line { a, b } | Seg2::Arc { a, b, .. } => (*a, *b), _ => panic!() }).collect();
                assert!((0..4).all(|i| ends[i].1 == ends[(i + 1) % 4].0 && ends[i].0.x > 0.0));
                assert!(ends.iter().map(|(a, b)| a.cross(*b)).sum::<f64>() > 0.0);
                assert!(u.angle > 0.0 && u.profile.frame.y().dist(u.axis) < 1e-9);
                for q in &letter {
                    for h in [-0.4, 0.3] {
                        let z = sheet.over(&f, *q, h).unwrap();
                        assert!(z > u.span.0 && z < u.span.1);
                        let w = f.to_world(v(q.x, q.y, z));
                        assert!((off(&s, w) * if hollow { -1.0 } else { 1.0 } - h).abs() < 1e-9);
                        // between the two ends of the turn
                        let l = u.profile.frame.to_local(w);
                        let turn = (-l.z).atan2(l.x).rem_euclid(TAU);
                        assert!(turn > 0.0 && turn < u.angle, "{turn} of {}", u.angle);
                        let (rho, high) = (l.x.hypot(l.z), l.y);
                        let (lo, hi) = ends.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |r, e| (r.0.min(e.0.y), r.1.max(e.0.y)));
                        assert!(rho > 0.0 && high > lo - 1.0 && high < hi + 1.0);
                    }
                }
            }
        }
        // a letter as wide as the pin itself does not fit on it
        let pin = Sheet::of(&Sits::Cylinder { o: Vec3::ZERO, axis: Vec3::Z, r: 2.0 }, false).unwrap();
        let f = pin.frame(p(0.0, 0.0)).unwrap();
        assert!(pin.under(&f, &letter, -0.4, 0.3).is_none());
        // nor one that stands out further than the bore is wide
        let bore = Sheet::of(&Sits::Cylinder { o: Vec3::ZERO, axis: Vec3::Z, r: 5.0 }, true).unwrap();
        assert!(bore.under(&bore.frame(p(0.0, 0.0)).unwrap(), &letter, -0.1, 5.0).is_none());
    }
}
