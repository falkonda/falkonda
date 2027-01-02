//! The camera: where it stands, how it turns, moves and zooms, and how places and pixels belong together.
use crate::mesh::Ray;
use kern_math::{Aabb3, Point3, Vec3};

/// Nearly without perspective: for looking straight at a face.
pub const FLAT: f64 = 0.9 * std::f64::consts::PI / 180.0;
/// The usual opening.
pub const DEEP: f64 = 22.0 * std::f64::consts::PI / 180.0;

/// Looks at `t`. `h` is half the height of what is seen there, in mm. `yaw` and `pitch` say from where it looks.
/// `roll` leans the picture over to the right, as a 3D mouse can do it; with it at 0 the ground is level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam { pub yaw: f64, pub pitch: f64, pub h: f64, pub t: Point3, pub fov: f64, pub roll: f64 }

impl Default for Cam { fn default() -> Self { Self { yaw: -58f64.to_radians(), pitch: 30f64.to_radians(), h: 110.0, t: Point3::ZERO, fov: DEEP, roll: 0.0 } } }

/// The camera worked out for a picture of `w` by `h` pixels.
#[derive(Clone, Copy, Debug)]
pub struct Eye { pub cam: Cam, /** Right, up and towards the viewer. */ pub x: Vec3, pub y: Vec3, pub z: Vec3, pub at: Point3, pub dist: f64, pub near: f64, pub far: f64, pub reach: f64, pub tan: f64, pub w: f64, pub high: f64 }

impl Cam {
    /// `bounds` is everything that stands on the stage: it decides how deep the picture has to reach.
    pub fn eye(&self, w: f64, high: f64, bounds: Aabb3) -> Eye {
        let ((sy, cy), (sp, cp)) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        let (z, x) = (Vec3::new(cp * cy, cp * sy, sp), Vec3::new(-sy, cy, 0.0));
        let mut y = z.cross(x);
        let x = if self.roll == 0.0 { x } else { let (s, c) = self.roll.sin_cos(); let over = x * c + y * s; y = y * c - x * s; over };
        let tan = (self.fov / 2.0).tan();
        let dist = self.h / tan;
        let reach = if bounds.is_empty() { 60.0 } else { corners(bounds).map(|p| p.dist(self.t)).fold(0.0, f64::max) * 1.25 + 60.0 };
        Eye { cam: *self, x, y, z, at: self.t + z * dist, dist, near: (dist - reach).max(dist * 0.03), far: dist + reach, reach, tan, w: w.max(1.0), high: high.max(1.0) }
    }

    /// Turns around `pivot`, which stays where it is on the screen. `dx`, `dy` in pixels.
    pub fn orbit(&mut self, dx: f64, dy: f64, pivot: Point3) {
        // leaned over there is no ground to keep level, so it turns the way the hand goes
        if self.roll != 0.0 { return self.turn([dy * 0.0062, dx * 0.0062, 0.0], pivot, true); }
        self.turn([dy * 0.0062, dx * 0.0062, 0.0], pivot, false);
    }
    /// Turns what is seen around the right of the picture, its up and the way towards the viewer, right-handed, in radians. `pivot` stays where it is
    /// on the screen. With `free` it can lean over and go past the top; without, the ground stays level and the third one does nothing.
    pub fn turn(&mut self, by: [f64; 3], pivot: Point3, free: bool) {
        let e = Aabb3::from_points([]);
        let a = self.eye(1.0, 1.0, e);
        let d = self.t - pivot;
        let (u, v, w) = (d.dot(a.x), d.dot(a.y), d.dot(a.z));
        if free { self.lean(&a, by); } else {
            self.roll = 0.0;
            self.yaw -= by[1];
            self.pitch = (self.pitch + by[0]).clamp(-std::f64::consts::FRAC_PI_2, std::f64::consts::FRAC_PI_2);
        }
        let b = self.eye(1.0, 1.0, e);
        self.t = pivot + b.x * u + b.y * v + b.z * w;
        if self.fov < DEEP { self.fov = (self.fov * 1.16).min(DEEP); }
    }
    /// Turns the three directions of the picture the other way, and reads off them how it stands then.
    fn lean(&mut self, a: &Eye, by: [f64; 3]) {
        let w = a.x * by[0] + a.y * by[1] + a.z * by[2];
        let angle = w.norm();
        if angle < 1e-12 { return; }
        let (k, (s, c)) = (w / -angle, angle.sin_cos());
        let round = |v: Vec3| v * c + k.cross(v) * s + k * (k.dot(v) * (1.0 - c));
        let (x, z) = (round(a.x), round(a.z));
        self.pitch = z.z.clamp(-1.0, 1.0).asin();
        // straight from above every way round looks the same, so it keeps the one it had
        if z.x.hypot(z.y) > 1e-9 { self.yaw = z.y.atan2(z.x); }
        let (sy, cy) = self.yaw.sin_cos();
        let level = Vec3::new(-sy, cy, 0.0);
        self.roll = x.dot(z.cross(level)).atan2(x.dot(level));
    }
    pub fn pan(&mut self, dx: f64, dy: f64, eye: &Eye) { let k = 2.0 * self.h / eye.high; self.t += eye.y * (dy * k) - eye.x * (dx * k); }
    /// Makes what is seen `1 / k` times as large. This place of the part stays exactly where it is on the screen, however deep it lies.
    pub fn grow(&mut self, k: f64, about: Point3) {
        let h = (self.h * k).clamp(0.6, 6000.0);
        self.t = about + (self.t - about) * (h / self.h);
        self.h = h;
    }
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
        let short = |a: f64, b: f64| (b - a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        let turn = short(self.yaw, to.yaw);
        Cam { yaw: self.yaw + turn * k, pitch: self.pitch + (to.pitch - self.pitch) * k, h: self.h * (to.h / self.h).powf(k), t: self.t.lerp(to.t, k), fov: self.fov * (to.fov / self.fov).powf(k), roll: if t >= 1.0 { to.roll } else { self.roll + short(self.roll, to.roll) * k } }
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
    fn it_turns_freely_and_comes_back() {
        let p = Point3::new(20.0, 10.0, 5.0);
        // level, both ways of turning agree, however often, as long as it stays away from the top
        let (mut a, mut b) = (Cam::default(), Cam::default());
        a.orbit(40.0, 25.0, p);
        b.turn([25.0 * 0.0062, 40.0 * 0.0062, 0.3], p, false);
        assert_eq!(a, b);
        // leaned over by a quarter: what was up is at the side, and the pivot stays
        let mut c = Cam::default();
        let (was, e) = (c.eye(800.0, 600.0, unit()).project(p), c.eye(1.0, 1.0, unit()));
        c.turn([0.0, 0.0, std::f64::consts::FRAC_PI_2], p, true);
        let f = c.eye(1.0, 1.0, unit());
        // what is seen leans to the left, so its up is what was to the right of the picture
        assert!((f.x - -e.y).norm() < 1e-9 || (f.x - e.y).norm() < 1e-9, "{f:?}");
        assert!((f.y - e.x).norm() < 1e-9, "{f:?}");
        let now = c.eye(800.0, 600.0, unit()).project(p);
        assert!((was.0 - now.0).abs() < 1e-6 && (was.1 - now.1).abs() < 1e-6);
        // thousands of steps every way, over the top and through the bottom: always three directions at right angles, and back again it is as it was
        let mut c = Cam::default();
        let mut s = 7u64;
        let mut way = vec![];
        for _ in 0..3000 { s ^= s << 13; s ^= s >> 7; s ^= s << 17; let r = |k: u32| ((s >> k & 1023) as f64 / 1023.0 - 0.5) * 0.3; let by = [r(0), r(10), r(20)]; c.turn(by, p, true); way.push(by); let e = c.eye(1.0, 1.0, unit()); assert!(e.x.cross(e.y).dist(e.z) < 1e-9 && c.yaw.is_finite() && c.roll.is_finite()); }
        for by in way.iter().rev() { c.turn(by.map(|v| -v), p, true); }
        let (e, d) = (c.eye(1.0, 1.0, unit()), Cam::default().eye(1.0, 1.0, unit()));
        assert!(e.x.dist(d.x) < 1e-6 && e.y.dist(d.y) < 1e-6 && e.at.dist(d.at) < 1e-3, "{e:?} {d:?}");
        // turning what is seen to the left moves what is in front of the pivot to the right, and tilting it nearer moves it down
        let at = |by: [f64; 3], free: bool| { let mut c = Cam::default(); let front = p + c.eye(1.0, 1.0, unit()).z * 10.0; let a = c.eye(800.0, 600.0, unit()).project(front); c.turn(by, p, free); let b = c.eye(800.0, 600.0, unit()).project(front); (b.0 - a.0, b.1 - a.1) };
        for free in [false, true] { assert!(at([0.0, 0.1, 0.0], free).0 > 1.0 && at([0.1, 0.0, 0.0], free).1 > 1.0); }
        // on the way to a level view it gets level
        let mut c = Cam::default();
        c.turn([0.4, 0.2, 2.9], p, true);
        assert_eq!(c.toward(&Cam::default(), 1.0).roll, 0.0);
    }

    #[test]
    fn a_fit_shows_everything() {
        let c = Cam::default().fit(unit(), 900.0, 600.0, [0.0, 0.0, 120.0, 0.0], 1.1);
        let e = c.eye(900.0, 600.0, unit());
        for p in corners(unit()) { let (x, y, _) = e.project(p); assert!(x > 0.0 && x < 780.0 && y > 0.0 && y < 600.0, "{x} {y}"); }
    }
}
