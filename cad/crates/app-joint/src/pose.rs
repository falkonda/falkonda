//! Where things are: rotations, shifts and the small motions between them.

use kern_math::{Frame, Point3, Transform, Vec3};
use std::f64::consts::{PI, TAU};

/// Degrees in one radian.
pub const DEG: f64 = 180.0 / PI;

/// Where a component sits: it is turned first and then shifted. Nothing is stretched and nothing is mirrored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The rotation as a unit quaternion: w, x, y, z.
    pub turn: [f64; 4],
    /// Where the origin of the component is, in mm.
    pub at: Vec3,
}

impl Default for Place { fn default() -> Self { Self::HOME } }

impl Place {
    /// Not turned and not shifted.
    pub const HOME: Self = Self { turn: [1.0, 0.0, 0.0, 0.0], at: Vec3::ZERO };

    /// Shifted only.
    pub fn shift(x: f64, y: f64, z: f64) -> Self { Self { at: Vec3::new(x, y, z), ..Self::HOME } }

    /// Turned by some degrees about the line through `about` along `axis`, by the right hand. `None` if the axis has no direction.
    pub fn turned(about: Point3, axis: Vec3, degrees: f64) -> Option<Self> {
        let k = axis.normalized()?;
        let (s, c) = (degrees / DEG / 2.0).sin_cos();
        let q = Self { turn: [c, k.x * s, k.y * s, k.z * s], at: Vec3::ZERO };
        Some(Self { at: about - q.point(about), ..q })
    }

    /// The place that brings the axes of the world onto this frame.
    pub fn from_frame(f: &Frame) -> Self { Self::from(&Rt::from_frame(f)) }

    /// `None` if the transform also stretches or mirrors.
    pub fn from_transform(t: &Transform) -> Option<Self> {
        let r = Rt { x: t.direction(Vec3::X), y: t.direction(Vec3::Y), z: t.direction(Vec3::Z), t: t.point(Vec3::ZERO) };
        ((t.scale() - 1.0).abs() < 1e-9 && !t.is_mirrored() && r.is_finite()).then(|| Self::from(&r))
    }

    /// The same for everything that works with a [`Transform`].
    pub fn transform(&self) -> Transform { self.frame().map_or(Transform::IDENTITY, |f| Transform::from_frame(&f)) }

    /// Its axes and its origin. `None` only if it holds something that is no number.
    pub fn frame(&self) -> Option<Frame> { let r = Rt::from(self); Frame::new(r.t, r.z, r.x) }

    pub fn point(&self, p: Point3) -> Point3 { Rt::from(self).point(p) }
    pub fn dir(&self, v: Vec3) -> Vec3 { Rt::from(self).dir(v) }
    /// This one first, then `next`.
    pub fn then(&self, next: &Self) -> Self { let r = Rt::from(next); Self { turn: unit(mul(next.turn, self.turn)), at: r.point(self.at) } }
    pub fn inverse(&self) -> Self {
        let [w, x, y, z] = self.turn;
        let q = Self { turn: [w, -x, -y, -z], at: Vec3::ZERO };
        Self { at: -q.point(self.at), ..q }
    }

    /// How far this one is turned against another, in degrees from 0 to 180.
    pub fn angle_to(&self, o: &Self) -> f64 { rotation(mul(o.turn, conj(self.turn))).norm() * DEG }

    pub(crate) fn is_finite(&self) -> bool { self.at.is_finite() && self.turn.iter().all(|v| v.is_finite()) }
    /// A real rotation, its length brought to one if it was off by rounding.
    pub(crate) fn is_rotation(&self) -> bool { (self.turn.iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-6 }
}

// ---- quaternions ----

/// First `b`, then `a`.
pub fn mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    [
        a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3],
        a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1],
        a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0],
    ]
}
pub fn conj([w, x, y, z]: [f64; 4]) -> [f64; 4] { [w, -x, -y, -z] }
pub fn unit(q: [f64; 4]) -> [f64; 4] {
    let l = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    if l > 0.0 && l.is_finite() { q.map(|v| v / l) } else { Place::HOME.turn }
}
/// The rotation as an axis whose length is the angle, at most half a turn.
pub fn rotation(q: [f64; 4]) -> Vec3 {
    let [w, x, y, z] = if q[0] < 0.0 { q.map(|v| -v) } else { q };
    let v = Vec3::new(x, y, z);
    let s = v.norm();
    if s < 1e-12 { v * 2.0 } else { v * (2.0 * s.atan2(w) / s) }
}

/// An angle brought to between minus and plus half a turn.
pub fn wrap(a: f64) -> f64 { a - TAU * (a / TAU).round() }

// ---- the same as a matrix, for much arithmetic ----

/// A rotation given by where the three axes go, and a shift.
#[derive(Clone, Copy, Debug)]
pub struct Rt {
    pub x: Vec3,
    pub y: Vec3,
    pub z: Vec3,
    pub t: Vec3,
}

impl Rt {
    pub const HOME: Self = Self { x: Vec3::X, y: Vec3::Y, z: Vec3::Z, t: Vec3::ZERO };

    pub fn from_frame(f: &Frame) -> Self { Self { x: f.x(), y: f.y(), z: f.z(), t: f.origin() } }

    /// A turn about the z axis, given by the sine and the cosine.
    #[inline]
    pub fn turn_z((s, c): (f64, f64)) -> Self { Self { x: Vec3::new(c, s, 0.0), y: Vec3::new(-s, c, 0.0), ..Self::HOME } }
    #[inline]
    pub fn turn_x((s, c): (f64, f64)) -> Self { Self { y: Vec3::new(0.0, c, s), z: Vec3::new(0.0, -s, c), ..Self::HOME } }
    #[inline]
    pub fn turn_y((s, c): (f64, f64)) -> Self { Self { x: Vec3::new(c, 0.0, -s), z: Vec3::new(s, 0.0, c), ..Self::HOME } }

    #[inline]
    pub fn dir(&self, v: Vec3) -> Vec3 { self.x * v.x + self.y * v.y + self.z * v.z }
    #[inline]
    pub fn point(&self, p: Vec3) -> Vec3 { self.dir(p) + self.t }
    /// A direction seen from inside.
    #[inline]
    pub fn back(&self, v: Vec3) -> Vec3 { Vec3::new(self.x.dot(v), self.y.dot(v), self.z.dot(v)) }
    /// A point seen from inside.
    #[inline]
    pub fn local(&self, p: Vec3) -> Vec3 { self.back(p - self.t) }
    /// The place `o`, given inside this one, as seen from outside.
    #[inline]
    pub fn of(&self, o: &Self) -> Self { Self { x: self.dir(o.x), y: self.dir(o.y), z: self.dir(o.z), t: self.point(o.t) } }
    #[inline]
    pub fn inverse(&self) -> Self {
        let r = Self { x: Vec3::new(self.x.x, self.y.x, self.z.x), y: Vec3::new(self.x.y, self.y.y, self.z.y), z: Vec3::new(self.x.z, self.y.z, self.z.z), t: Vec3::ZERO };
        Self { t: -r.dir(self.t), ..r }
    }
    /// A small motion that is known inside this place, as seen from outside.
    #[inline]
    pub fn motion(&self, a: &Twist) -> Twist { let w = self.dir(a.w); Twist { w, m: self.dir(a.m) + self.t.cross(w) } }

    /// The rotation as an axis whose length is the angle.
    pub fn rotation(&self) -> Vec3 {
        // half the difference to the other way round is the axis times the sine: exact for small angles
        let v = Vec3::new(self.y.z - self.z.y, self.z.x - self.x.z, self.x.y - self.y.x) * 0.5;
        let s = v.norm();
        if s < 1e-3 && self.x.x + self.y.y + self.z.z > 2.0 { return v * (1.0 + s * s / 6.0 + 3.0 * s.powi(4) / 40.0); }
        rotation(self.quat())
    }
    pub fn quat(&self) -> [f64; 4] {
        let (a, b, c) = (self.x.x, self.y.y, self.z.z);
        // the largest of the four comes first, so nothing is lost
        let q = if a + b + c > 0.0 { [1.0 + a + b + c, self.y.z - self.z.y, self.z.x - self.x.z, self.x.y - self.y.x] }
            else if a > b && a > c { [self.y.z - self.z.y, 1.0 + a - b - c, self.x.y + self.y.x, self.x.z + self.z.x] }
            else if b > c { [self.z.x - self.x.z, self.x.y + self.y.x, 1.0 - a + b - c, self.y.z + self.z.y] }
            else { [self.x.y - self.y.x, self.x.z + self.z.x, self.y.z + self.z.y, 1.0 - a - b + c] };
        unit(q)
    }
    pub fn from_quat([w, x, y, z]: [f64; 4], t: Vec3) -> Self {
        // scaled by the length, so a quaternion that is a little off still gives a true rotation
        let s = 2.0 / (w * w + x * x + y * y + z * z);
        Self {
            x: Vec3::new(1.0 - s * (y * y + z * z), s * (x * y + w * z), s * (x * z - w * y)),
            y: Vec3::new(s * (x * y - w * z), 1.0 - s * (x * x + z * z), s * (y * z + w * x)),
            z: Vec3::new(s * (x * z + w * y), s * (y * z - w * x), 1.0 - s * (x * x + y * y)),
            t,
        }
    }
    pub fn is_finite(&self) -> bool { self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.t.is_finite() }
}
impl From<&Place> for Rt { fn from(p: &Place) -> Self { Self::from_quat(p.turn, p.at) } }
impl From<&Rt> for Place { fn from(r: &Rt) -> Self { Self { turn: r.quat(), at: r.t } } }

/// A small motion of a whole body: a point `p` goes with `w × p + m`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Twist {
    pub w: Vec3,
    pub m: Vec3,
}

impl Twist {
    pub const NONE: Self = Self { w: Vec3::ZERO, m: Vec3::ZERO };
    /// Turning about the line through `o` along `w`.
    #[inline]
    pub fn turn(w: Vec3, o: Vec3) -> Self { Self { w, m: o.cross(w) } }
    #[inline]
    pub fn slide(m: Vec3) -> Self { Self { w: Vec3::ZERO, m } }
    #[inline]
    pub fn at(&self, p: Vec3) -> Vec3 { self.w.cross(p) + self.m }
    #[inline]
    pub fn times(&self, f: f64) -> Self { Self { w: self.w * f, m: self.m * f } }
    #[inline]
    pub fn plus(&self, o: &Self) -> Self { Self { w: self.w + o.w, m: self.m + o.m } }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3, e: f64) { assert!(a.dist(b) < e, "{a:?} is not {b:?}"); }

    #[test]
    fn both_forms_agree() {
        let a = Place::turned(Vec3::new(1.0, 2.0, 3.0), Vec3::new(1.0, -2.0, 0.5), 77.0).unwrap();
        let b = Place { at: Vec3::new(-4.0, 5.0, 60.0), ..Place::turned(Vec3::ZERO, Vec3::new(0.0, 1.0, 1.0), 200.0).unwrap() };
        let p = Vec3::new(11.0, -7.0, 3.0);
        near(a.then(&b).point(p), b.point(a.point(p)), 1e-13);
        near(Rt::from(&b).of(&Rt::from(&a)).point(p), b.point(a.point(p)), 1e-13);
        near(a.inverse().point(a.point(p)), p, 1e-13);
        near(Rt::from(&b).inverse().point(b.point(p)), p, 1e-13);
        near(Rt::from(&b).local(b.point(p)), p, 1e-13);
        near(a.transform().point(p), a.point(p), 1e-13);
        near(Place::from_transform(&b.transform()).unwrap().point(p), b.point(p), 1e-13);
        near(a.point(Vec3::new(1.0, 2.0, 3.0)), Vec3::new(1.0, 2.0, 3.0), 1e-14);
        assert!((a.then(&b).angle_to(&b) - 77.0).abs() < 1e-10);
        assert!(Place::from_transform(&Transform::scaling(Vec3::ZERO, 2.0).unwrap()).is_none());
        assert!(Place::from_transform(&Transform::mirror(Vec3::ZERO, Vec3::X).unwrap()).is_none());
        assert!(Place::turned(Vec3::ZERO, Vec3::ZERO, 5.0).is_none());
    }

    #[test]
    fn rotations_there_and_back() {
        for d in [0.0, 1e-9, 1e-5, 0.05, 0.1, 1.0, 60.0, 119.0, 179.0, 179.999_999] {
            for v in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(1.0, -2.0, 3.0)] {
                let p = Place::turned(Vec3::ZERO, v, d).unwrap();
                let r = Rt::from(&p);
                near(r.rotation() * DEG, v.normalized().unwrap() * d, 1e-12 * d.max(1.0));
                assert!(Place::from(&r).angle_to(&p) < 1e-13);
            }
        }
        near(Rt::turn_x(0.3_f64.sin_cos()).rotation(), Vec3::X * 0.3, 1e-15);
        near(Rt::turn_y(0.3_f64.sin_cos()).rotation(), Vec3::Y * 0.3, 1e-15);
        near(Rt::turn_z(0.3_f64.sin_cos()).rotation(), Vec3::Z * 0.3, 1e-15);
        assert!((wrap(7.0) - (7.0 - TAU)).abs() < 1e-15 && (wrap(-4.0) - (TAU - 4.0)).abs() < 1e-15);
    }

    #[test]
    fn small_motions() {
        let (o, k, p) = (Vec3::new(3.0, 1.0, -2.0), Vec3::new(1.0, 2.0, 2.0) / 3.0, Vec3::new(7.0, 8.0, 9.0));
        let (h, r) = (1e-6, Rt::from(&Place::turned(Vec3::new(1.0, 0.0, 4.0), Vec3::new(3.0, 1.0, 1.0), 33.0).unwrap()));
        let go = (Place::turned(o, k, h * DEG).unwrap().point(p) - p) / h;
        near(Twist::turn(k, o).at(p), go, 1e-4);
        near(r.motion(&Twist::turn(k, o)).at(r.point(p)), r.dir(Twist::turn(k, o).at(p)), 1e-13);
        near(r.motion(&Twist::slide(k)).at(r.point(p)), r.dir(k), 1e-14);
    }
}
