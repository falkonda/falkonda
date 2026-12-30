/* SPDX-License-Identifier: Apache-2.0 */

//! Lamps, and what is around the parts.

use std::path::PathBuf;

use crate::error::{Result, color, finite, within};
use crate::material::check_direction;
use crate::place::Vec3;

/// A lamp. Places and sizes are in the unit of the scene, angles in radians, power in watts of light (not of electricity: a
/// bright LED bulb gives about 5). Lamps are not seen themselves, but reflections of them are.
///
/// The light of a real lamp gets weaker with distance, so large scenes need strong ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub kind: LampKind,
    pub color: [f64; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LampKind {
    /// A shining rectangle or, if `round`, an ellipse. The larger, the softer the shadows.
    Area { place: Vec3, target: Vec3, width: f64, height: f64, round: bool, power: f64 },
    /// Light from one direction everywhere. `toward` is where it shines to, `strength` in watts for a square metre: 3 is
    /// good to begin with. `size` is how large the sun looks, 0.0093 for the real one.
    Sun { toward: Vec3, size: f64, strength: f64 },
    /// A cone of light. `opening` is that of the whole cone, `soft` how much of it fades out, from 0 to 1.
    Spot { place: Vec3, target: Vec3, opening: f64, soft: f64, radius: f64, power: f64 },
    /// A shining ball.
    Point { place: Vec3, radius: f64, power: f64 },
}

impl Lamp {
    /// A white lamp.
    pub fn new(kind: LampKind) -> Self {
        Lamp { kind, color: [1.0; 3] }
    }

    pub(crate) fn check(&self) -> Result<()> {
        color("the colour of a lamp", self.color, 1.0)?;
        let place = |place: &Vec3| finite("the place of a lamp", place);
        let aim = |from: Vec3, to: Vec3| {
            finite("the target of a lamp", &to)?;
            check_direction("a lamp whose target is its place", crate::place::sub(to, from))
        };
        let power = |power| within("the power of a lamp", power, 0.0, 1e12);
        match self.kind {
            LampKind::Area { place: from, target, width, height, power: watts, .. } => {
                place(&from)?;
                aim(from, target)?;
                within("the width of a lamp", width, 1e-9, 1e9)?;
                within("the height of a lamp", height, 1e-9, 1e9)?;
                power(watts)
            }
            LampKind::Sun { toward, size, strength } => {
                check_direction("the sun", toward)?;
                within("the size of the sun", size, 0.0, 3.0)?;
                power(strength)
            }
            LampKind::Spot { place: from, target, opening, soft, radius, power: watts } => {
                place(&from)?;
                aim(from, target)?;
                within("the opening of a spot", opening, 1e-3, 3.1)?;
                within("the soft part of a spot", soft, 0.0, 1.0)?;
                within("the radius of a lamp", radius, 0.0, 1e9)?;
                power(watts)
            }
            LampKind::Point { place: from, radius, power: watts } => {
                place(&from)?;
                within("the radius of a lamp", radius, 0.0, 1e9)?;
                power(watts)
            }
        }
    }
}

/// What is around the parts: the light that comes from there, what is seen behind them, and what they stand on.
#[derive(Clone, Debug, PartialEq)]
pub struct Surroundings {
    pub light: Light,
    /// 1 is as it is meant.
    pub strength: f64,
    /// Turns the light around the z axis, in radians, counterclockwise from above.
    pub turn: f64,
    pub backdrop: Backdrop,
    pub floor: Floor,
    /// How high the floor lies, in the unit of the scene. `None`: right under the lowest part, wherever that is. With a height it
    /// stays there while parts are lifted off it; it only goes further down for a part that would reach through it.
    pub floor_height: Option<f64>,
}

/// Where the light comes from besides the lamps. The studios fit themselves to the size and the place of the parts, so that
/// a screw and a gearbox are lit in the same way.
#[derive(Clone, Debug, PartialEq)]
pub enum Light {
    /// The same from everywhere. Black for none.
    Color([f64; 3]),
    /// Blue sky with the sun `height` above the horizon, in radians. `haze` is 1 for clear air, up to 10.
    Sky { height: f64, sun: bool, haze: f64 },
    /// A picture of all directions around (equirectangular, `.hdr`, `.exr` or others), up is z.
    Picture(PathBuf),
    /// A light studio with a large lamp above and strips at the sides: soft shadows, clear reflections. For everything.
    Softbox,
    /// A dark studio: narrow lamps from behind draw the edges of the parts. For polished metal and glass.
    Dark,
    /// Sun through a large window and light from the sky: warm, with clear shadows.
    Daylight,
}

/// What is seen where there is no part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Backdrop {
    /// That of the studio, or the sky, the picture or the colour that the light comes from.
    Own,
    /// A colour, whatever the light is. The floor fades into it.
    Color([f64; 3]),
    /// Nothing: the picture is clear there, to be laid over something else.
    Clear,
}

/// What the parts stand on: a level under the lowest of them, or where [`Surroundings::floor_height`] says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Floor {
    None,
    /// The studio's own; a light grey one where there is no studio.
    Own,
    /// `roughness` 0 is a mirror, 1 is paper.
    Color { color: [f64; 3], roughness: f64 },
    /// Only the shadow of the parts, on the backdrop.
    Shadow,
}

impl Default for Surroundings {
    fn default() -> Self {
        Surroundings::studio(Light::Softbox)
    }
}

impl Surroundings {
    /// One of the studios, with its own floor and backdrop.
    pub fn studio(light: Light) -> Self {
        Surroundings { light, strength: 1.0, turn: 0.0, backdrop: Backdrop::Own, floor: Floor::Own, floor_height: None }
    }

    /// Only the shadow of the parts, on nothing: for pictures that are laid over something else.
    pub fn cut_out(self) -> Self {
        Surroundings { backdrop: Backdrop::Clear, floor: Floor::Shadow, ..self }
    }

    pub(crate) fn check(&self) -> Result<()> {
        within("the strength of the surroundings", self.strength, 0.0, 1e6)?;
        finite("the turn of the surroundings", &[self.turn])?;
        finite("the height of the floor", &[self.floor_height.unwrap_or(0.0)])?;
        match &self.light {
            Light::Color(light) => color("the colour of the surroundings", *light, 1e6)?,
            Light::Sky { height, haze, .. } => {
                within("the height of the sun", *height, -1.6, 1.6)?;
                within("haze", *haze, 0.0, 10.0)?;
            }
            Light::Picture(file) if file.to_str().is_none() => {
                return Err(crate::Error::File(format!("the name of {} cannot be read", file.display())));
            }
            _ => {}
        }
        if let Backdrop::Color(backdrop) = self.backdrop {
            color("the colour of the backdrop", backdrop, 1e3)?;
        }
        if let Floor::Color { color: floor, roughness } = self.floor {
            color("the colour of the floor", floor, 1.0)?;
            within("the roughness of the floor", roughness, 0.0, 1.0)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrong_lamps_and_surroundings_are_refused() {
        let zero = [0.0; 3];
        let z = [0.0, 0.0, 1.0];
        let area = |target, width, power| LampKind::Area { place: zero, target, width, height: 1.0, round: false, power };
        assert_eq!(Lamp::new(area(z, 1.0, 1.0)).check(), Ok(()));
        for kind in [
            area(zero, 1.0, 1.0),
            area([f64::NAN; 3], 1.0, 1.0),
            area(z, 0.0, 1.0),
            area(z, 1.0, -1.0),
            LampKind::Sun { toward: zero, size: 0.0, strength: 1.0 },
            LampKind::Spot { place: zero, target: z, opening: 4.0, soft: 0.0, radius: 0.0, power: 1.0 },
            LampKind::Point { place: zero, radius: f64::INFINITY, power: 1.0 },
        ] {
            assert!(Lamp::new(kind).check().is_err(), "{kind:?}");
        }
        let ok = Surroundings::default();
        assert_eq!(ok.check(), Ok(()));
        assert_eq!(ok.clone().cut_out().check(), Ok(()));
        for wrong in [
            Surroundings { strength: -1.0, ..ok.clone() },
            Surroundings { turn: f64::NAN, ..ok.clone() },
            Surroundings { light: Light::Color([-1.0; 3]), ..ok.clone() },
            Surroundings { light: Light::Sky { height: 2.0, sun: true, haze: 1.0 }, ..ok.clone() },
            Surroundings { floor: Floor::Color { color: [2.0; 3], roughness: 0.5 }, ..ok.clone() },
            Surroundings { backdrop: Backdrop::Color([f64::NAN; 3]), ..ok.clone() },
        ] {
            assert!(wrong.check().is_err(), "{wrong:?}");
        }
    }
}
