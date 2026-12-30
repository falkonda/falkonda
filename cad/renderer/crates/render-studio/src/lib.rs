/* SPDX-License-Identifier: Apache-2.0 */

//! Studio pictures of machine parts for a CAD program, with the path tracer of Blender (Cycles) in Rust.
//!
//! Put bodies, materials, lamps and a camera into a [`Scene`]. It is a plain value.

mod camera;
mod card;
mod clean;
mod engine;
mod error;
mod export;
mod exr;
mod label;
mod light;
mod look;
mod material;
mod picture;
mod place;
mod plan;
mod png;
mod render;
mod run;
mod scene;
mod shaders;
mod shape;
mod steady;
mod studio;
mod view;

pub use camera::{Camera, Focus, Lens};
pub use card::{CardState, card_cleaned, card_state, use_card};
pub use clean::cleaning_time;
pub use error::{Error, Result};
pub use label::{Label, LabelPicture};
pub use light::{Backdrop, Floor, Lamp, LampKind, Light, Surroundings};
pub use look::{Curve, Look};
pub use material::{Brushed, Bump, BumpKind, Grain, Material, Weave, WeaveKind, Wood, srgb};
pub use picture::Picture;
pub use place::{Bounds, Place, Vec3};
pub use render::{Bench, Render, Settings, render, render_with, write_cycles_xml};
pub use scene::{Body, BodyId, LampId, MaterialId, Scene, Unit};
pub use shape::Shape;
pub use steady::Steady;
pub use view::{Activity, Progress, View, ViewOptions};

#[cfg(test)]
extern crate self as render_studio;
#[cfg(test)]
mod tests;
