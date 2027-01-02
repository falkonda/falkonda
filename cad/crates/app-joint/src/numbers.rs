//! The numbers of a joint: what motion they stand for, and how they are read off two connectors.
//!
//! Inside the crate angles are in radians. The motion of a joint runs: offset along z, then the shifts, then the turns, then the start
//! angle and the flip. A ball that nobody limits keeps its whole rotation as a quaternion instead, because three angles have places
//! where they fail.

use crate::assembly::Assembly;
use crate::model::{Joint, JointId, Kind, Unit};
use crate::pose::{DEG, Rt, Twist, wrap};
use kern_math::Vec3;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

impl Unit {
    /// How much of what the user sees is one of what is counted with inside.
    pub(crate) fn factor(self) -> f64 { match self { Self::Mm => 1.0, Self::Degrees => DEG } }
}

impl Kind {
    /// Where the numbers `q` bring the second side, and the small motion that each of them makes there, in the order they are applied.
    /// Both as seen from the first connector, after its offset. `ball` is the rotation of a ball that has no angles.
    pub(crate) fn moves(&self, q: &[f64; 3], ball: Option<[f64; 4]>, ax: &mut [Twist; 3]) -> Rt {
        let shift = |x, y, z| Rt { t: Vec3::new(x, y, z), ..Rt::HOME };
        match *self {
            Self::Rigid => Rt::HOME,
            Self::Turning => { ax[0] = Twist::turn(Vec3::Z, Vec3::ZERO); Rt::turn_z(q[0].sin_cos()) }
            Self::Sliding => { ax[0] = Twist::slide(Vec3::Z); shift(0.0, 0.0, q[0]) }
            Self::Cylinder => {
                (ax[0], ax[1]) = (Twist::slide(Vec3::Z), Twist::turn(Vec3::Z, Vec3::ZERO));
                Rt { t: Vec3::new(0.0, 0.0, q[0]), ..Rt::turn_z(q[1].sin_cos()) }
            }
            Self::Flat => {
                let t = Vec3::new(q[0], q[1], 0.0);
                *ax = [Twist::slide(Vec3::X), Twist::slide(Vec3::Y), Twist::turn(Vec3::Z, t)];
                Rt { t, ..Rt::turn_z(q[2].sin_cos()) }
            }
            Self::Slot => {
                let t = Vec3::new(q[0], 0.0, 0.0);
                (ax[0], ax[1]) = (Twist::slide(Vec3::X), Twist::turn(Vec3::Z, t));
                Rt { t, ..Rt::turn_z(q[1].sin_cos()) }
            }
            Self::Screw { pitch } => {
                ax[0] = Twist { w: Vec3::Z, m: Vec3::Z * (pitch / TAU) };
                Rt { t: Vec3::new(0.0, 0.0, q[0] * pitch / TAU), ..Rt::turn_z(q[0].sin_cos()) }
            }
            Self::Ball => {
                let about = |w| Twist { w, m: Vec3::ZERO };
                if let Some(b) = ball { *ax = [Vec3::X, Vec3::Y, Vec3::Z].map(about); return Rt::from_quat(b, Vec3::ZERO); }
                let (rx, ry) = (Rt::turn_x(q[0].sin_cos()), Rt::turn_y(q[1].sin_cos()));
                let xy = rx.of(&ry);
                *ax = [Vec3::X, rx.y, xy.z].map(about);
                xy.of(&Rt::turn_z(q[2].sin_cos()))
            }
        }
    }

    /// The numbers that come nearest to the motion `e`, as seen from the first connector after its offset. Of all that differ by full
    /// turns, those next to `near`.
    pub(crate) fn read(&self, e: &Rt, near: &[f64; 3]) -> [f64; 3] {
        // of all turns about z the one that comes nearest to the rotation
        let turn = |near: f64| {
            let (s, c) = (e.x.y - e.y.x, e.x.x + e.y.y);
            if s.abs().max(c.abs()) < 1e-12 { near } else { near + wrap(s.atan2(c) - near) }
        };
        match *self {
            Self::Rigid => [0.0; 3],
            Self::Turning => [turn(near[0]), 0.0, 0.0],
            Self::Sliding => [e.t.z, 0.0, 0.0],
            Self::Cylinder => [e.t.z, turn(near[1]), 0.0],
            Self::Flat => [e.t.x, e.t.y, turn(near[2])],
            Self::Slot => [e.t.x, turn(near[1]), 0.0],
            // the shift tells how many full turns there are
            Self::Screw { pitch } => [turn(if pitch.abs() > 1e-6 { e.t.z * TAU / pitch } else { near[0] }), 0.0, 0.0],
            Self::Ball => {
                let c = e.x.x.hypot(e.y.x);
                let b = e.z.x.atan2(c);
                if c < 1e-9 {
                    // the first and the last axis are in one line: only both together count
                    let sum = e.x.y.atan2(e.y.y);
                    let a = if b > 0.0 { sum - near[2] } else { near[2] - sum };
                    return [near[0] + wrap(a - near[0]), b, near[2]];
                }
                let (a, g) = ((-e.z.y).atan2(e.z.z), (-e.y.x).atan2(e.x.x));
                // the same rotation the other way round the middle axis
                let one = [near[0] + wrap(a - near[0]), b, near[2] + wrap(g - near[2])];
                let other = [near[0] + wrap(a + PI - near[0]), if b > 0.0 { PI - b } else { -PI - b }, near[2] + wrap(g + PI - near[2])];
                let far = |q: &[f64; 3]| q.iter().zip(near).map(|(a, b)| (a - b).abs()).sum::<f64>();
                if near[1].abs() > FRAC_PI_2 && far(&other) < far(&one) { other } else { one }
            }
        }
    }
}

impl Joint {
    /// The motion between both sides as it stands, seen from the first connector after its offset. `rel` is the second connector as
    /// seen from the first.
    pub(crate) fn moved(&self, rel: &Rt) -> Rt {
        let e = rel.of(&self.seat().inverse());
        Rt { t: rel.t - Vec3::new(0.0, 0.0, self.offset), ..e }
    }
    /// Its numbers as they are used inside.
    pub(crate) fn inner(&self) -> [f64; 3] {
        let mut q = [0.0; 3];
        for ((q, v), (unit, _)) in q.iter_mut().zip(self.values()).zip(self.kind.values()) { *q = v.now / unit.factor(); }
        q
    }
}

impl Assembly {
    /// The second connector of a joint as seen from the first, as things stand.
    pub(crate) fn between(&self, j: &Joint) -> Rt {
        let at = |c: &crate::model::Connector| Rt::from(&self.world(c.on)).of(&c.rt());
        at(&j.a).inverse().of(&at(&j.b))
    }

    /// Counts from here: wherever its parts stand now is 0. For whoever has put them there on purpose, with the joint to match.
    pub fn count_anew(&mut self, id: JointId) { self.touch(); if let Some(i) = self.joint_index(id) { for v in &mut self.joints[i].values { v.now = 0.0; } } }

    /// Reads the numbers of a joint off the places of its parts.
    pub(crate) fn read_values(&mut self, id: JointId) {
        let Some(i) = self.joint_index(id) else { return };
        let j = &self.joints[i];
        // full turns that nobody has seen are not guessed: next to the limits, or to nothing
        let mut near = j.inner();
        for ((q, v), (unit, _)) in near.iter_mut().zip(j.values()).zip(j.kind.values()) {
            let mid = match (v.lo, v.hi) { (Some(a), Some(b)) => (a + b) / 2.0, (Some(a), None) => a + 180.0, (None, Some(b)) => b - 180.0, _ => *q * unit.factor() };
            if *unit == Unit::Degrees { *q = mid / DEG; }
        }
        let q = j.kind.read(&j.moved(&self.between(j)), &near);
        self.write_values(i, &q);
    }
    pub(crate) fn write_values(&mut self, i: usize, q: &[f64; 3]) {
        let kind = self.joints[i].kind;
        for ((v, q), (unit, _)) in self.joints[i].values.iter_mut().zip(q).zip(kind.values()) {
            // what stands at a limit or at a number that was typed says exactly that number
            let now = q * unit.factor();
            let same = |o: Option<f64>| o.filter(|o| (o - now).abs() <= 1e-10 * o.abs().max(1.0));
            v.now = same(v.drive).or(same(v.lo)).or(same(v.hi)).unwrap_or(now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{CompId, Connector, Value};
    use crate::pose::Place;

    const KINDS: [Kind; 8] = [Kind::Rigid, Kind::Turning, Kind::Sliding, Kind::Cylinder, Kind::Flat, Kind::Ball, Kind::Screw { pitch: 1.25 }, Kind::Slot];

    #[test]
    fn numbers_are_read_back() {
        for kind in KINDS {
            for q in [[0.3, -0.7, 1.1], [-2.9, 1.2, 3.0], [9.0, 0.2, -7.5], [0.0, FRAC_PI_2, 0.4]] {
                for (flip, start, offset) in [(false, 0.0, 0.0), (true, 30.0, -4.0), (true, 180.0, 0.0)] {
                    let c = Connector::new(CompId::GROUND, Vec3::ZERO, Vec3::Z, Vec3::X);
                    let j = Joint { id: JointId(1), name: String::new(), kind, a: c, b: c, flip, offset, start, values: [Value::default(); 3], went: Default::default(), on: true };
                    let mut q = q;
                    q[kind.free()..].fill(0.0);
                    let mut ax = [Twist::NONE; 3];
                    let e = kind.moves(&q, None, &mut ax);
                    let rel = Rt { t: Vec3::new(0.0, 0.0, offset), ..Rt::HOME }.of(&e).of(&j.seat());
                    let near = q.map(|v| v + 0.4);
                    let back = kind.read(&j.moved(&rel), &near);
                    // a ball at its worst angle may split the turn another way, but it is the same rotation
                    let same = kind.moves(&back, None, &mut ax).inverse().of(&e);
                    assert!(same.rotation().norm() < 1e-13 && same.t.norm() < 1e-13, "{kind:?} {q:?} {back:?}");
                    if kind != Kind::Ball { assert!(back.iter().zip(&q).all(|(a, b)| (a - b).abs() < 1e-12), "{kind:?} {q:?} {back:?}"); }
                }
            }
        }
    }

    /// Each small motion against a real one, one after the other as they are applied.
    #[test]
    fn small_motions_are_right() {
        let q = [0.3, -0.7, 1.1];
        let ball = Place::turned(Vec3::ZERO, Vec3::new(1.0, 2.0, 3.0), 50.0).unwrap().turn;
        for (kind, ball) in KINDS.into_iter().map(|k| (k, None)).chain([(Kind::Ball, Some(ball))]) {
            let mut ax = [Twist::NONE; 3];
            let e = kind.moves(&q, ball, &mut ax);
            let (h, p) = (1e-6, Vec3::new(3.0, 5.0, -7.0));
            for k in 0..kind.free() {
                let mut q = q;
                q[k] += h;
                let turned = ball.map(|b| crate::pose::mul(Place::turned(Vec3::ZERO, [Vec3::X, Vec3::Y, Vec3::Z][k], h * DEG).unwrap().turn, b));
                let go = (kind.moves(&q, turned, &mut [Twist::NONE; 3]).point(p) - e.point(p)) / h;
                assert!(go.dist(ax[k].at(e.point(p))) < 2e-5, "{kind:?} {k}: {go:?} {:?}", ax[k].at(e.point(p)));
            }
        }
    }
}
