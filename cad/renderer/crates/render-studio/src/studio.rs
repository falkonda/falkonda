/* SPDX-License-Identifier: Apache-2.0 */

//! The ready light studios. Everything is counted in the radius of the ball around the parts, and light in the square of it,
//! so that a screw and a gearbox look the same.

use crate::light::Light;
use crate::place::Vec3;
use crate::shaders::Around;

/// A lamp of a studio. Places are counted from the middle of the parts.
pub(crate) struct StudioLamp {
    pub place: Vec3,
    pub target: Vec3,
    pub size: (f64, f64),
    pub round: bool,
    /// Watts for a radius of one metre.
    pub power: f64,
    pub color: [f64; 3],
}

pub(crate) struct StudioSet {
    pub lamps: Vec<StudioLamp>,
    pub around: Around,
    pub around_strength: f64,
    /// What the camera sees behind everything, and the colour of the floor.
    pub backdrop: [f64; 3],
    pub floor: [f64; 3],
    pub floor_roughness: f64,
}

const WARM: [f64; 3] = [1.0, 0.93, 0.84];
const COOL: [f64; 3] = [0.86, 0.93, 1.0];
const WHITE: [f64; 3] = [1.0; 3];

fn area(place: Vec3, target: Vec3, size: (f64, f64), power: f64, color: [f64; 3]) -> StudioLamp {
    StudioLamp { place, target, size, round: false, power, color }
}

/// `None` for light that is no studio.
pub(crate) fn studio(light: &Light) -> Option<StudioSet> {
    let middle = [0.0; 3];
    match light {
        Light::Softbox => Some(StudioSet {
            lamps: vec![
                /* The large one above, a little behind: it draws the upper sides and the soft shadow in front. */
                area([-0.8, 1.6, 4.2], middle, (4.4, 3.4), 190.0, WHITE),
                /* A strip at the left, a long light edge in every round part. */
                area([-4.6, -1.6, 1.9], [0.0, 0.0, 0.1], (0.9, 5.0), 62.0, WARM),
                /* A weak large one from the right, so that no side is black. */
                area([4.6, -2.6, 2.4], middle, (3.0, 3.0), 34.0, COOL),
                /* From behind, for the edges. */
                area([2.2, 4.8, 2.2], [0.0, 0.0, 0.1], (3.2, 0.7), 46.0, WHITE),
            ],
            around: Around::Bands(vec![
                (-1.0, [0.30; 3]),
                (-0.05, [0.34; 3]),
                (0.10, [0.10, 0.10, 0.105]),
                (0.35, [0.16, 0.16, 0.17]),
                (0.8, [0.42, 0.43, 0.45]),
                (1.0, [0.55, 0.56, 0.58]),
            ]),
            around_strength: 1.0,
            backdrop: [0.60, 0.605, 0.615],
            floor: [0.62, 0.62, 0.62],
            floor_roughness: 0.45,
        }),
        Light::Dark => Some(StudioSet {
            lamps: vec![
                /* Two long strips from behind, left and right: they draw the outline. */
                area([-3.4, 3.4, 1.9], middle, (0.8, 5.6), 95.0, COOL),
                area([3.8, 2.6, 1.7], middle, (0.8, 5.6), 80.0, WARM),
                /* A narrow one above, for the shape of the upper sides. */
                area([0.0, 0.6, 4.4], middle, (4.2, 0.9), 60.0, WHITE),
                /* A trace of light from the front. */
                area([-2.6, -4.6, 2.6], middle, (2.2, 2.2), 11.0, WHITE),
            ],
            around: Around::Bands(vec![(-1.0, [0.006; 3]), (0.0, [0.010; 3]), (1.0, [0.030, 0.031, 0.034])]),
            around_strength: 1.0,
            backdrop: [0.014, 0.0145, 0.0155],
            floor: [0.022, 0.022, 0.0235],
            floor_roughness: 0.28,
        }),
        Light::Daylight => Some(StudioSet {
            lamps: vec![
                /* The window: small and far, so that shadows have an edge. */
                area([-4.4, 2.0, 4.6], middle, (1.0, 1.0), 330.0, [1.0, 0.90, 0.76]),
                /* The sky through it. */
                area([-3.8, 0.4, 3.4], middle, (3.8, 3.0), 62.0, [0.78, 0.89, 1.0]),
            ],
            around: Around::Bands(vec![
                (-1.0, [0.42, 0.40, 0.37]),
                (-0.02, [0.46, 0.44, 0.41]),
                (0.12, [0.30, 0.30, 0.30]),
                (0.6, [0.40, 0.42, 0.45]),
                (1.0, [0.52, 0.56, 0.62]),
            ]),
            around_strength: 0.8,
            backdrop: [0.74, 0.725, 0.70],
            floor: [0.72, 0.70, 0.67],
            floor_roughness: 0.6,
        }),
        Light::Color(_) | Light::Sky { .. } | Light::Picture(_) => None,
    }
}
