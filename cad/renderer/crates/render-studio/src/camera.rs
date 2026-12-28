/* SPDX-License-Identifier: Apache-2.0 */

//! Where the picture is taken from.

use crate::error::{Error, Result, finite, within};
use crate::place::*;

/// Lengths are in the unit of the scene, angles in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: Vec3,
    /// What is in the middle of the picture.
    pub target: Vec3,
    /// What is up in the picture; it need not be at a right angle to the direction of view.
    pub up: Vec3,
    pub lens: Lens,
    /// What is sharp. `None`: everything.
    pub focus: Option<Focus>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lens {
    /// Opening from the lower to the upper edge of the picture. A lens of 85 mm, as for portraits and products, has 0.28.
    Perspective { opening: f64 },
    /// Without perspective, as on a drawing: how high the picture is in the scene. What lies behind `eye` is seen too.
    Orthographic { height: f64 },
}

/// Depth of field: only what is as far away as `point` is sharp.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    pub point: Vec3,
    /// The number on the ring of a lens: 2.8 has much blur, 16 little. That of a camera with a sensor 24 mm high at the
    /// real size of the scene, so small parts need large numbers, as in a macro photograph.
    pub f_stop: f64,
}

/// Height of the sensor that f-stops belong to, in metres.
pub(crate) const SENSOR: f64 = 0.024;

impl Default for Camera {
    fn default() -> Self {
        Camera {
            eye: [300.0, -400.0, 250.0],
            target: [0.0; 3],
            up: [0.0, 0.0, 1.0],
            lens: Lens::Perspective { opening: 0.4 },
            focus: None,
        }
    }
}

impl Camera {
    pub fn look_at(eye: Vec3, target: Vec3) -> Self {
        Camera { eye, target, ..Default::default() }
    }

    /// Shows all of `bounds` seen from `side` (a direction from the parts to the camera, `[1.0, -1.0, 0.7]` for example) in
    /// a picture of this width divided by height. `margin` is what stays free around it, 0.1 for a tenth of the picture.
    pub fn fit(bounds: Bounds, side: Vec3, lens: Lens, aspect: f64, margin: f64) -> Self {
        Self::fit_points(bounds, &mut |see| bounds.corners().into_iter().for_each(see), side, lens, aspect, margin)
    }

    /// The same for the points themselves, which leave less empty around them than their box does. `points` gives them all.
    pub(crate) fn fit_points(
        bounds: Bounds,
        points: &mut dyn FnMut(&mut dyn FnMut(Vec3)),
        side: Vec3,
        lens: Lens,
        aspect: f64,
        margin: f64,
    ) -> Self {
        let mut camera = Camera { target: bounds.center(), lens, ..Default::default() };
        let back = unit(side).unwrap_or([0.0, 0.0, 1.0]);
        camera.eye = add(camera.target, back);
        if bounds.is_empty() {
            return camera;
        }
        let aspect = if aspect > 0.0 { aspect } else { 1.0 };
        let free = (1.0 - margin).clamp(0.05, 1.0);
        let [x, y, _] = camera.axes();
        let tan = match lens {
            Lens::Orthographic { .. } => 0.0,
            Lens::Perspective { opening } => (opening * 0.5).tan() * free,
        };
        /* How far it goes to the right, left, up and down; what is nearer to the camera sticks out further. */
        let mut most = [f64::MIN; 4];
        let start = camera.target;
        points(&mut |p| {
            let p = sub(p, start);
            let (across, up, near) = (dot(p, x), dot(p, y), dot(p, back));
            let (wide, high) = (near * tan * aspect, near * tan);
            for (most, now) in most.iter_mut().zip([wide + across, wide - across, high + up, high - up]) {
                *most = most.max(now);
            }
        });
        if most.contains(&f64::MIN) {
            return camera;
        }
        let [right, left, above, below] = most;
        /* The camera also moves sideways, so that as much is free on one side as on the other. */
        camera.target = add(start, add(scale(x, (right - left) * 0.5), scale(y, (above - below) * 0.5)));
        let (wide, high) = ((right + left) * 0.5, (above + below) * 0.5);
        let away = match lens {
            Lens::Orthographic { .. } => {
                camera.lens = Lens::Orthographic { height: 2.0 * (wide / aspect).max(high).max(1e-9) / free };
                bounds.radius().max(1e-9) * 2.0
            }
            Lens::Perspective { .. } => (wide / (tan * aspect)).max(high / tan).max(1e-9),
        };
        camera.eye = add(camera.target, scale(back, away));
        camera
    }

    /// To the right, up in the picture, and towards the camera.
    pub(crate) fn axes(&self) -> [Vec3; 3] {
        let back = unit(sub(self.eye, self.target)).unwrap_or([0.0, 0.0, 1.0]);
        /* Looking along `up` there is no right or wrong way round, only a steady one. */
        let right = cross(self.up, back);
        let right = if length(right) > 1e-9 * length(self.up) { unit(right) } else { None };
        let right = right.unwrap_or_else(|| unit(cross([0.0, 1.0, 0.0], back)).unwrap_or([1.0, 0.0, 0.0]));
        [right, cross(back, right), back]
    }

    pub(crate) fn check(&self) -> Result<()> {
        finite("the place of the camera", &self.eye)?;
        finite("the target of the camera", &self.target)?;
        finite("the upward direction of the camera", &self.up)?;
        if length(sub(self.eye, self.target)) < 1e-12 {
            return Err(Error::Number("the camera stands on what it looks at".into()));
        }
        if length(self.up) < 1e-12 {
            return Err(Error::Number("the upward direction of the camera has no direction".into()));
        }
        match self.lens {
            Lens::Perspective { opening } => within("the opening of the lens", opening, 1e-4, 3.1)?,
            Lens::Orthographic { height } => within("the height of the picture", height, 1e-9, 1e9)?,
        }
        if let Some(focus) = &self.focus {
            finite("the sharp point", &focus.point)?;
            within("the f-stop", focus.f_stop, 0.01, 1e6)?;
            if dot(sub(self.eye, focus.point), self.axes()[2]) <= 0.0 && matches!(self.lens, Lens::Perspective { .. }) {
                return Err(Error::Number("the sharp point lies behind the camera".into()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a point is in the picture: both from -1 to 1.
    fn seen(camera: &Camera, aspect: f64, p: Vec3) -> (f64, f64) {
        let [x, y, z] = camera.axes();
        let d = sub(p, camera.eye);
        let half = match camera.lens {
            Lens::Perspective { opening } => (opening * 0.5).tan() * -dot(d, z),
            Lens::Orthographic { height } => height * 0.5,
        };
        (dot(d, x) / half / aspect, dot(d, y) / half)
    }

    #[test]
    fn everything_is_in_the_picture_and_fills_it() {
        let bounds = Bounds { min: [-50.0, 10.0, 0.0], max: [50.0, 90.0, 15.0] };
        for lens in [Lens::Perspective { opening: 0.5 }, Lens::Orthographic { height: 1.0 }] {
            for side in [[1.0, -1.0, 0.7], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0], [0.1, 0.2, -3.0]] {
                for aspect in [1.6, 0.5] {
                    let camera = Camera::fit(bounds, side, lens, aspect, 0.1);
                    camera.check().unwrap();
                    let most = bounds.corners().map(|p| seen(&camera, aspect, p)).iter().fold(0.0f64, |m, p| m.max(p.0.abs()).max(p.1.abs()));
                    assert!((most - 0.9).abs() < 1e-6, "{lens:?} {side:?} {aspect}: {most}");
                }
            }
        }
    }

    #[test]
    fn axes_are_right_handed_even_straight_down() {
        for eye in [[0.0, 0.0, 5.0], [0.0, 0.0, -5.0], [3.0, 4.0, 5.0]] {
            let [x, y, z] = Camera::look_at(eye, [0.0; 3]).axes();
            assert!(length(sub(cross(x, y), z)) < 1e-12 && (length(x) - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn wrong_cameras_are_refused() {
        let ok = Camera::default();
        let wrong = [
            Camera { eye: ok.target, ..ok },
            Camera { eye: [f64::NAN; 3], ..ok },
            Camera { up: [0.0; 3], ..ok },
            Camera { lens: Lens::Perspective { opening: 0.0 }, ..ok },
            Camera { lens: Lens::Orthographic { height: -1.0 }, ..ok },
            Camera { focus: Some(Focus { point: [0.0; 3], f_stop: 0.0 }), ..ok },
            Camera { focus: Some(Focus { point: [600.0, -800.0, 500.0], f_stop: 8.0 }), ..ok },
        ];
        assert_eq!(ok.check(), Ok(()));
        assert!(wrong.iter().all(|camera| camera.check().is_err()));
    }
}
