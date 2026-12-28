/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_float4.h`.

use crate::math_base::float_to_int_nearest;
use crate::types_base::impl_index;
use crate::types_float3::Float3;
use crate::types_int4::{Int4, make_int4};

#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Float4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}
impl_index!(Float4, f32, 0 => x, 1 => y, 2 => z, 3 => w);

#[inline(always)]
pub const fn make_float4(x: f32, y: f32, z: f32, w: f32) -> Float4 {
    Float4 { x, y, z, w }
}

/// `make_float4(float)`
#[inline(always)]
pub const fn make_float4_f(f: f32) -> Float4 {
    Float4 { x: f, y: f, z: f, w: f }
}

/// `make_float4(float3, float)`
#[inline(always)]
pub const fn make_float4_3(a: Float3, b: f32) -> Float4 {
    make_float4(a.x, a.y, a.z, b)
}

#[inline(always)]
pub const fn make_homogeneous(a: Float3) -> Float4 {
    make_float4(a.x, a.y, a.z, 1.0)
}

/// `make_float4(float3)`: w is 1, like the original.
impl From<Float3> for Float4 {
    #[inline(always)]
    fn from(a: Float3) -> Self {
        make_float4(a.x, a.y, a.z, 1.0)
    }
}

/// `make_float4(int4)`
impl From<Int4> for Float4 {
    #[inline(always)]
    fn from(i: Int4) -> Self {
        make_float4(i.x as f32, i.y as f32, i.z as f32, i.w as f32)
    }
}

/// `make_int4(float4)`: rounds to the nearest whole number (even on ties), does not cut off. The original is so.
impl From<Float4> for Int4 {
    #[inline(always)]
    fn from(f: Float4) -> Self {
        make_int4(
            float_to_int_nearest(f.x),
            float_to_int_nearest(f.y),
            float_to_int_nearest(f.z),
            float_to_int_nearest(f.w),
        )
    }
}

/// Float4 without alignment requirement, for storage only.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PackedFloat4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl From<Float4> for PackedFloat4 {
    #[inline(always)]
    fn from(a: Float4) -> Self {
        PackedFloat4 { x: a.x, y: a.y, z: a.z, w: a.w }
    }
}

impl From<PackedFloat4> for Float4 {
    #[inline(always)]
    fn from(a: PackedFloat4) -> Self {
        make_float4(a.x, a.y, a.z, a.w)
    }
}
