//! The camera: where it stands, how it turns, moves and zooms, and how places and pixels belong together.
use crate::mesh::Ray;
use kern_math::{Aabb3, Point3, Vec3};

/// Nearly without perspective: for looking straight at a face.
pub const FLAT: f64 = 0.9 * std::f64::consts::PI / 180.0;
/// The usual opening.
pub const DEEP: f64 = 22.0 * std::f64::consts::PI / 180.0;

/// Looks at `t`. `h` is half the height of what is seen there, in mm. `yaw` and `pitch` say from where it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam { pub yaw: f64, pub pitch: f64, pub h: f64, pub t: Point3, pub fov: f64 }

impl Default for Cam { fn default() -> Self { Self { yaw: -58f64.to_radians(), pitch: 30f64.to_radians(), h: 110.0, t: Point3::ZERO, fov: DEEP } } }

/// The camera worked out for a picture of `w` by `h` pixels.
#[derive(Clone, Copy, Debug)]
pub struct Eye { pub cam: Cam, /** Right, up and towards the viewer. */ pub x: Vec3, pub y: Vec3, pub z: Vec3, pub at: Point3, pub dist: f64, pub near: f64, pub far: f64, pub reach: f64, pub tan: f64, pub w: f64, pub high: f64 }

impl Cam {
    /// `bounds` is everything that stands on the stage: it decides how deep the picture has to reach.
    pub fn eye(&self, w: f64, high: f64, bounds: Aabb3) -> Eye {
        let ((sy, cy), (sp, cp)) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        let (z, x) = (Vec3::new(cp * cy, cp * sy, sp), Vec3::new(-sy, cy, 0.0));
        let tan = (self.fov / 2.0).tan();
        let dist = self.h / tan;
        let reach = if bounds.is_empty() { 60.0 } else { corners(bounds).map(|p| p.dist(self.t)).fold(0.0, f64::max) * 1.25 + 60.0 };
        Eye { cam: *self, x, y: z.cross(x), z, at: self.t + z * dist, dist, near: (dist - reach).max(dist * 0.03), far: dist + reach, reach, tan, w: w.max(1.0), high: high.max(1.0) }
    }

    /// Turns around `pivot`, which stays where it is on the screen. `dx`, `dy` in pixels.
    pub fn orbit(&mut self, dx: f64, dy: f64, pivot: Point3) {
        let e = Aabb3::from_points([]);
        let a = self.eye(1.0, 1.0, e);
        let d = self.t - pivot;
        let (u, v, w) = (d.dot(a.x), d.dot(a.y), d.dot(a.z));
        self.yaw -= dx * 0.0062;
        self.pitch = (self.pitch + dy * 0.0062).clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
        let b = self.eye(1.0, 1.0, e);
        self.t = pivot + b.x * u + b.y * v + b.z * w;
        if self.fov < DEEP { self.fov = (self.fov * 1.16).min(DEEP); }
    }
    pub fn pan(&mut self, dx: f64, dy: f64, eye: &Eye) { let k = 2.0 * self.h / eye.high; self.t += eye.y * (dy * k) - eye.x * (dx * k); }
    /// Shows `k` times as much; what is at pixel `x`, `y` stays there.
    pub fn zoom(&mut self, k: f64, x: f64, y: f64, eye: &Eye) {
        let h = (self.h * k).clamp(0.6, 6000.0);
        let r = 1.0 - h / self.h;
        self.t += eye.x * ((x / eye.w * 2.0 - 1.0) * self.h * eye.w / eye.high * r) + eye.y * ((1.0 - y / eye.high * 2.0) * self.h * r);
        self.h = h;
    }

    /// Looks along `d` from outside, turned to the nearest quarter.
    pub fn facing(&self, d: Vec3) -> (f64, f64) {
        use std::f64::consts::FRAC_PI_2 as Q;
        let n = d.normalized().unwrap_or(Vec3::Z);
        let yaw = if n.z.abs() > 0.999 { ((self.yaw + Q) / Q).round() * Q - Q } else { n.y.atan2(n.x) };
        (yaw, n.z.clamp(-1.0, 1.0).asin())
    }

    /// Everything of `b` in view, from the given side. `free` is what panels cover: left, top, right, bottom in pixels.
    pub fn fit(&self, b: Aabb3, w: f64, high: f64, free: [f64; 4], pad: f64) -> Cam {
        if b.is_empty() { return *self; }
        let c = b.center();
        let e = Cam { h: 100.0, t: c, fov: FLAT, ..*self }.eye(1.0, 1.0, b);
        let (x, y) = corners(b).map(|p| ((p - c).dot(e.x).abs(), (p - c).dot(e.y).abs())).fold((0.0, 0.0), |a: (f64, f64), v| (a.0.max(v.0), a.1.max(v.1)));
        let (fw, fh) = ((w - free[0] - free[2]).max(80.0) / high, (high - free[1] - free[3]).max(80.0) / high);
        let h = (y / fh).max(x / fw).max(1.0) * pad;
        Cam { h, t: c + (e.y * (free[1] - free[3]) - e.x * (free[0] - free[2])) * (h / high), ..*self }
    }

    /// On the way from here to `to`, `t` from 0 to 1. Turns the short way round.
    pub fn toward(&self, to: &Cam, t: f64) -> Cam {
        let k = if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (2.0 - 2.0 * t).powi(3) / 2.0 };
        let turn = (to.yaw - self.yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        Cam { yaw: self.yaw + turn * k, pitch: self.pitch + (to.pitch - self.pitch) * k, h: self.h * (to.h / self.h).powf(k), t: self.t.lerp(to.t, k), fov: self.fov * (to.fov / self.fov).powf(k) }
    }
}

pub fn corners(b: Aabb3) -> impl Iterator<Item = Point3> { (0..8).map(move |i| Point3::new(if i & 1 > 0 { b.max.x } else { b.min.x }, if i & 2 > 0 { b.max.y } else { b.min.y }, if i & 4 > 0 { b.max.z } else { b.min.z })) }

impl Eye {
    /// Column by column, depth from 0 to 1.
    pub fn matrix(&self) -> [f32; 16] {
        let (fy, a, b) = (1.0 / self.tan, -self.far / (self.far - self.near), -self.far * self.near / (self.far - self.near));
        let fx = fy * self.high / self.w;
        let (x, y, z) = (self.x, self.y, self.z);
        let d = (-x.dot(self.at), -y.dot(self.at), -z.dot(self.at));
        [fx * x.x, fy * y.x, a * z.x, -z.x, fx * x.y, fy * y.y, a * z.y, -z.y, fx * x.z, fy * y.z, a * z.z, -z.z, fx * d.0, fy * d.1, a * d.2 + b, -d.2].map(|v| v as f32)
    }
    /// The pixel of a place, and how far it is from the eye.
    pub fn project(&self, p: Point3) -> (f64, f64, f64) {
        let d = p - self.at;
        let w = -d.dot(self.z);
        let k = self.high / (2.0 * self.tan * w);
        (self.w / 2.0 + d.dot(self.x) * k, self.high / 2.0 - d.dot(self.y) * k, w)
    }
    pub fn ray(&self, x: f64, y: f64) -> Ray {
        let (u, v) = ((x / self.w * 2.0 - 1.0) * self.tan * self.w / self.high, (1.0 - y / self.high * 2.0) * self.tan);
        let d = self.x * u + self.y * v - self.z;
        Ray { o: self.at, d: d / d.norm() }
    }
    /// Millimetres in a pixel at a place.
    pub fn pixel(&self, p: Point3) -> f64 { 2.0 * self.tan * -(p - self.at).dot(self.z) / self.high }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn unit() -> Aabb3 { Aabb3::from_points([Point3::new(-50.0, -30.0, 0.0), Point3::new(50.0, 30.0, 20.0)]) }

    #[test]
    fn places_and_pixels_belong_together() {
        let e = Cam::default().eye(800.0, 600.0, unit());
        for p in [Point3::new(10.0, 5.0, 3.0), Point3::new(-40.0, 20.0, 15.0)] {
            let (x, y, w) = e.project(p);
            let r = e.ray(x, y);
            assert!((r.o + r.d * ((p - r.o).dot(r.d))).dist(p) < 1e-9 && w > 0.0);
            let m = e.matrix();
            let f = |i: usize| m[i] as f64 * p.x + m[4 + i] as f64 * p.y + m[8 + i] as f64 * p.z + m[12 + i] as f64;
            assert!(((f(0) / f(3) + 1.0) * 400.0 - x).abs() < 0.01 && ((1.0 - f(1) / f(3)) * 300.0 - y).abs() < 0.01);
            assert!((0.0..1.0).contains(&(f(2) / f(3))));
        }
    }

    #[test]
    fn turning_keeps_the_pivot_and_zooming_the_pointer() {
        let (mut c, p) = (Cam::default(), Point3::new(20.0, 10.0, 5.0));
        let a = c.eye(800.0, 600.0, unit()).project(p);
        c.orbit(120.0, -40.0, p);
        let b = c.eye(800.0, 600.0, unit()).project(p);
        assert!((a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6);
        let e = c.eye(800.0, 600.0, unit());
        c.fov = FLAT;
        let flat = c.eye(800.0, 600.0, unit());
        let q = c.t + flat.x * 12.0 - flat.y * 7.0;
        let (x, y, _) = flat.project(q);
        c.zoom(0.5, x, y, &flat);
        let n = c.eye(800.0, 600.0, unit()).project(q);
        assert!((n.0 - x).abs() < 0.5 && (n.1 - y).abs() < 0.5, "{n:?} {x} {y}");
        assert!(e.near < e.far);
    }

    #[test]
    fn a_fit_shows_everything() {
        let c = Cam::default().fit(unit(), 900.0, 600.0, [0.0, 0.0, 120.0, 0.0], 1.1);
        let e = c.eye(900.0, 600.0, unit());
        for p in corners(unit()) { let (x, y, _) = e.project(p); assert!(x > 0.0 && x < 780.0 && y > 0.0 && y < 600.0, "{x} {y}"); }
    }
}
