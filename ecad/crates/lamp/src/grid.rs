//! A net of places that follows the lights: circles and spokes around the middle of a round lamp, columns and rows on
//! any other board. All lengths are in millimetres, y goes down.

use ecad_geom::Vec2;
use std::f64::consts::TAU;

/// How the places lie.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Frame {
    /// Around this point: the first number is the distance from it, the second the angle, counterclockwise from the
    /// right.
    Round(Vec2),
    /// The first number goes right, the second down.
    Flat,
}

impl Frame {
    pub fn at(self, [u, v]: [f64; 2]) -> Vec2 {
        match self {
            Frame::Round(middle) => middle + Vec2::new(u * v.cos(), -u * v.sin()),
            Frame::Flat => Vec2::new(u, v),
        }
    }

    pub fn of(self, p: Vec2) -> [f64; 2] {
        match self {
            Frame::Round(middle) => {
                let d = p - middle;
                [d.length(), (-d.y).atan2(d.x).rem_euclid(TAU)]
            }
            Frame::Flat => [p.x, p.y],
        }
    }
}

#[derive(Clone, Debug)]
pub struct Grid {
    pub frame: Frame,
    from: [f64; 2],
    pub step: [f64; 2],
    pub count: [usize; 2],
}

impl Grid {
    /// Covers a box, or a disc as far as its furthest corner, in steps of about `step`.
    pub fn new(frame: Frame, min: Vec2, max: Vec2, step: f64) -> Grid {
        match frame {
            Frame::Round(middle) => {
                let far = (max.x - middle.x).max(middle.x - min.x).max(max.y - middle.y).max(middle.y - min.y);
                // A multiple of many numbers, so that lights that share a circle lie on spokes.
                let around = ((TAU * far / step / 360.0).ceil() * 360.0).max(360.0);
                Grid { frame, from: [step / 2.0, 0.0], step: [step, TAU / around], count: [(far / step).ceil() as usize, around as usize] }
            }
            Frame::Flat => {
                let size = max - min;
                Grid { frame, from: [min.x, min.y], step: [step; 2], count: [(size.x / step).ceil() as usize + 1, (size.y / step).ceil() as usize + 1] }
            }
        }
    }

    pub fn len(&self) -> usize {
        self.count[0] * self.count[1]
    }

    pub fn is_round(&self) -> bool {
        matches!(self.frame, Frame::Round(_))
    }

    pub fn place(&self, i: usize) -> [f64; 2] {
        let (u, v) = (i / self.count[1], i % self.count[1]);
        [self.from[0] + u as f64 * self.step[0], self.from[1] + v as f64 * self.step[1]]
    }

    pub fn at(&self, i: usize) -> Vec2 {
        self.frame.at(self.place(i))
    }

    pub fn nearest(&self, p: Vec2) -> usize {
        let [u, v] = self.frame.of(p);
        let near = |x: f64, k: usize| ((x - self.from[k]) / self.step[k]).round().max(0.0) as usize;
        let u = near(u, 0).min(self.count[0] - 1);
        let v = if self.is_round() { near(v, 1) % self.count[1] } else { near(v, 1).min(self.count[1] - 1) };
        u * self.count[1] + v
    }

    /// The next place in one of four ways, 0 and 1 outwards and inwards, 2 and 3 around, and how far it is.
    pub fn next(&self, i: usize, way: usize) -> Option<(usize, f64)> {
        let (n, m) = (self.count[0], self.count[1]);
        let (u, v) = (i / m, i % m);
        match way {
            0 => (u + 1 < n).then(|| (i + m, self.step[0])),
            1 => (u > 0).then(|| (i - m, self.step[0])),
            _ => {
                let long = if self.is_round() { self.step[1] * (self.from[0] + u as f64 * self.step[0]) } else { self.step[1] };
                let to = match (way, self.is_round()) {
                    (2, true) => (v + 1) % m,
                    (_, true) => (v + m - 1) % m,
                    (2, false) if v + 1 < m => v + 1,
                    (3, false) if v > 0 => v - 1,
                    _ => return None,
                };
                Some((u * m + to, long))
            }
        }
    }

    /// All places in a circle around a point, and maybe some more beside them.
    pub fn around(&self, p: Vec2, far: f64, mut each: impl FnMut(usize)) {
        let [u, v] = self.frame.of(p);
        let (n, m) = (self.count[0] as i64, self.count[1] as i64);
        let steps = |x: f64, k: usize| (x - self.from[k]) / self.step[k];
        let (u0, u1) = (steps(u - far, 0).floor().max(0.0) as i64, (steps(u + far, 0).ceil() as i64).min(n - 1));
        let half = if !self.is_round() { far } else if far >= u { TAU / 2.0 } else { (far / u).asin() };
        let (v0, v1) = (steps(v - half, 1).floor() as i64, steps(v + half, 1).ceil() as i64);
        let (v0, v1) = if self.is_round() { (v0, v1.min(v0 + m - 1)) } else { (v0.max(0), v1.min(m - 1)) };
        for u in u0..=u1 {
            for v in v0..=v1 {
                each((u * m + v.rem_euclid(m)) as usize);
            }
        }
    }
}
