/* SPDX-License-Identifier: Apache-2.0 */

//! Objects, triangles, attributes, and what the shader knows about a hit (`kernel/geom`).
//!
//! Left out: curves, points, Gaussian splats.

pub mod attribute;
pub mod geom_intersect;
pub mod motion_triangle;
pub mod motion_triangle_intersect;
pub mod motion_triangle_shader;
pub mod object;
pub mod primitive;
pub mod shader_data;
pub mod triangle;
pub mod triangle_intersect;
pub mod volume;
