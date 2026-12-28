/* SPDX-FileCopyrightText: 2011-2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_quaternion.h`.

/// Stored as (w, x, y, z), unlike the quaternions inside `DecomposedTransform`, which are `Float4(x, y, z, w)`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quaternion {
    pub w: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[inline(always)]
pub const fn make_quaternion(w: f32, x: f32, y: f32, z: f32) -> Quaternion {
    Quaternion { w, x, y, z }
}

#[inline(always)]
pub const fn identity_quaternion() -> Quaternion {
    make_quaternion(1.0, 0.0, 0.0, 0.0)
}
