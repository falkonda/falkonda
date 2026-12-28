/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_float2.h`.

use crate::math_base::float_to_int;
use crate::types_base::impl_index;
use crate::types_float3::Float3;
use crate::types_int2::{Int2, make_int2};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float2 {
    pub x: f32,
    pub y: f32,
}
impl_index!(Float2, f32, 0 => x, 1 => y);

#[inline(always)]
pub const fn make_float2(x: f32, y: f32) -> Float2 {
    Float2 { x, y }
}

/// `make_float2(float)`
#[inline(always)]
pub const fn make_float2_f(f: f32) -> Float2 {
    Float2 { x: f, y: f }
}

/// `make_float2(int2)`
impl From<Int2> for Float2 {
    #[inline(always)]
    fn from(i: Int2) -> Self {
        make_float2(i.x as f32, i.y as f32)
    }
}

/// `make_float2(float3)`
impl From<Float3> for Float2 {
    #[inline(always)]
    fn from(a: Float3) -> Self {
        make_float2(a.x, a.y)
    }
}

/// `make_int2(float2)`: cuts off the fraction.
impl From<Float2> for Int2 {
    #[inline(always)]
    fn from(f: Float2) -> Self {
        make_int2(float_to_int(f.x), float_to_int(f.y))
    }
}
