/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_float3.h`.

use crate::math_base::float_to_int_nearest;
use crate::types_base::impl_index;
use crate::types_float2::Float2;
use crate::types_float4::Float4;
use crate::types_int3::Int3;
use crate::types_int4::{Int4, make_int4};

/// 16 bytes, 16-aligned, like the original's SSE type. `w` is computed along by lane-wise operations, exactly as the
/// original does, but takes no part in `==`, `dot`, `len` and the like.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
pub struct Float3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}
impl_index!(Float3, f32, 0 => x, 1 => y, 2 => z);

#[inline(always)]
pub const fn make_float3(x: f32, y: f32, z: f32) -> Float3 {
    Float3 { x, y, z, w: 0.0 }
}

/// `make_float3(float)`: fills all four lanes, like the original.
#[inline(always)]
pub const fn make_float3_f(f: f32) -> Float3 {
    Float3 { x: f, y: f, z: f, w: f }
}

/// `make_float3(float2, float)`
#[inline(always)]
pub const fn make_float3_2(a: Float2, b: f32) -> Float3 {
    make_float3(a.x, a.y, b)
}

/// `make_float3(float2)`: z is 0.
impl From<Float2> for Float3 {
    #[inline(always)]
    fn from(a: Float2) -> Self {
        make_float3(a.x, a.y, 0.0)
    }
}

/// `make_float3(int3)`
impl From<Int3> for Float3 {
    #[inline(always)]
    fn from(i: Int3) -> Self {
        Float3 { x: i.x as f32, y: i.y as f32, z: i.z as f32, w: i.w as f32 }
    }
}

/// `make_float3(float4)`: drops w.
impl From<Float4> for Float3 {
    #[inline(always)]
    fn from(a: Float4) -> Self {
        make_float3(a.x, a.y, a.z)
    }
}

/// `make_int4(float3)`: rounds to the nearest whole number (even on ties), does not cut off. The original is so.
impl From<Float3> for Int4 {
    #[inline(always)]
    fn from(f: Float3) -> Self {
        make_int4(
            float_to_int_nearest(f.x),
            float_to_int_nearest(f.y),
            float_to_int_nearest(f.z),
            float_to_int_nearest(f.w),
        )
    }
}

/// `make_int3(float3)`: rounds to the nearest whole number (even on ties), does not cut off. The original is so.
impl From<Float3> for Int3 {
    #[inline(always)]
    fn from(f: Float3) -> Self {
        Int3 {
            x: float_to_int_nearest(f.x),
            y: float_to_int_nearest(f.y),
            z: float_to_int_nearest(f.z),
            w: float_to_int_nearest(f.w),
        }
    }
}

/// Smaller float3 for storage. For calculations convert it with `Float3::from` or `.into()`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PackedFloat3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
impl_index!(PackedFloat3, f32, 0 => x, 1 => y, 2 => z);

impl From<Float3> for PackedFloat3 {
    #[inline(always)]
    fn from(a: Float3) -> Self {
        PackedFloat3 { x: a.x, y: a.y, z: a.z }
    }
}

impl From<PackedFloat3> for Float3 {
    #[inline(always)]
    fn from(a: PackedFloat3) -> Self {
        make_float3(a.x, a.y, a.z)
    }
}
