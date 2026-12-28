/* SPDX-License-Identifier: Apache-2.0 */

//! Where a body stands: turned, moved, mirrored or scaled. And the few calculations with three numbers that the crate needs.

use crate::error::{Error, Result, finite};

pub type Vec3 = [f64; 3];

pub(crate) fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub(crate) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn scale(a: Vec3, k: f64) -> Vec3 {
    a.map(|v| v * k)
}
pub(crate) fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub(crate) fn length(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}
/// `None` if there is no direction in it.
pub(crate) fn unit(a: Vec3) -> Option<Vec3> {
    let n = length(a);
    (n > 1e-300 && n.is_finite()).then(|| scale(a, 1.0 / n))
}
/// Some direction at a right angle to `a`, always the same one.
pub(crate) fn across(a: Vec3) -> Vec3 {
    let side = if a[2].abs() < 0.999 * length(a) { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    unit(cross(side, a)).unwrap_or([1.0, 0.0, 0.0])
}

/// Where a body stands: three rows of four numbers, `place * (x, y, z, 1)`. The last number of each row is the move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place(pub [[f64; 4]; 3]);

impl Default for Place {
    fn default() -> Self {
        Place::ORIGIN
    }
}

impl Place {
    /// As the shape was given.
    pub const ORIGIN: Place = Place([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0]]);

    pub fn moved(by: Vec3) -> Self {
        Place(std::array::from_fn(|i| std::array::from_fn(|k| if k == 3 { by[i] } else { (i == k) as u8 as f64 })))
    }

    pub fn scaled(by: f64) -> Self {
        Place(std::array::from_fn(|i| std::array::from_fn(|k| if i == k { by } else { 0.0 })))
    }

    /// Turned by `angle` (in radians, counterclockwise seen against `axis`) around an axis through the origin.
    pub fn turned(axis: Vec3, angle: f64) -> Self {
        let Some([x, y, z]) = unit(axis) else { return Place::ORIGIN };
        let (s, c) = angle.sin_cos();
        let k = 1.0 - c;
        Place([
            [x * x * k + c, x * y * k - z * s, x * z * k + y * s, 0.0],
            [y * x * k + z * s, y * y * k + c, y * z * k - x * s, 0.0],
            [z * x * k - y * s, z * y * k + x * s, z * z * k + c, 0.0],
        ])
    }

    /// `self` first, then `next`.
    pub fn then(self, next: Place) -> Self {
        let (a, b) = (next.0, self.0);
        Place(std::array::from_fn(|i| {
            std::array::from_fn(|k| (0..3).map(|j| a[i][j] * b[j][k]).sum::<f64>() + if k == 3 { a[i][3] } else { 0.0 })
        }))
    }

    pub fn point(&self, p: Vec3) -> Vec3 {
        self.0.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
    }

    /// How much larger a volume becomes; negative if it is mirrored.
    pub fn volume(&self) -> f64 {
        let column = |k: usize| self.0.map(|r| r[k]);
        dot(column(0), cross(column(1), column(2)))
    }

    /// Whether each axis stays an axis, so that a box around the shape stays the box around the body.
    pub(crate) fn keeps_boxes(&self) -> bool {
        self.0.iter().all(|r| r[..3].iter().filter(|v| **v != 0.0).count() <= 1)
    }

    pub(crate) fn check(&self) -> Result<()> {
        finite("the place of a body", self.0.as_flattened())?;
        if self.volume().abs() < 1e-30 {
            return Err(Error::Number("the place squeezes the body flat".into()));
        }
        Ok(())
    }
}

/// The smallest box around something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub(crate) const NOTHING: Bounds = Bounds { min: [f64::INFINITY; 3], max: [f64::NEG_INFINITY; 3] };

    pub(crate) fn grow(&mut self, p: Vec3) {
        for k in 0..3 {
            self.min[k] = self.min[k].min(p[k]);
            self.max[k] = self.max[k].max(p[k]);
        }
    }

    pub(crate) fn join(&mut self, other: &Bounds) {
        if other.is_empty() {
            return;
        }
        self.grow(other.min);
        self.grow(other.max);
    }

    pub(crate) fn is_empty(&self) -> bool {
        !(self.min[0] <= self.max[0])
    }

    pub fn center(&self) -> Vec3 {
        scale(add(self.min, self.max), 0.5)
    }

    /// Half the diagonal.
    pub fn radius(&self) -> f64 {
        0.5 * length(sub(self.max, self.min))
    }

    pub fn corners(&self) -> [Vec3; 8] {
        std::array::from_fn(|i| std::array::from_fn(|k| if i >> k & 1 == 1 { self.max[k] } else { self.min[k] }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        length(sub(a, b)) < 1e-12
    }

    #[test]
    fn places() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let place = Place::turned([0.0, 0.0, 2.0], quarter).then(Place::moved([10.0, 0.0, 0.0]));
        assert!(near(place.point([1.0, 0.0, 0.0]), [10.0, 1.0, 0.0]));
        assert!(near(place.point([0.0, 1.0, 5.0]), [9.0, 0.0, 5.0]));
        assert!((place.volume() - 1.0).abs() < 1e-12);
        assert!(near(Place::moved([10.0, 0.0, 0.0]).then(Place::scaled(2.0)).point([1.0, 1.0, 1.0]), [22.0, 2.0, 2.0]));
        assert!(Place::moved([3.0, 2.0, 1.0]).keeps_boxes() && !Place::turned([0.0, 1.0, 0.0], 0.3).keeps_boxes());
        assert!(Place([[f64::NAN; 4]; 3]).check().is_err());
        assert!(Place::scaled(0.0).check().is_err());
        assert!(Place::scaled(-1.0).check().is_ok());
    }

    #[test]
    fn a_direction_across() {
        for a in [[0.0, 0.0, 1.0], [0.0, 0.0, -3.0], [1.0, 2.0, 3.0], [0.0, 1.0, 0.0]] {
            let b = across(a);
            assert!(dot(a, b).abs() < 1e-12 && (length(b) - 1.0).abs() < 1e-12);
        }
    }
}
