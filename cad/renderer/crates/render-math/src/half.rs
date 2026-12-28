/* SPDX-FileCopyrightText: 2011-2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/half.h`: the versions without F16C, which the plain kernel and the scene code use. Infinity and NaN
//! are not handled (NaN becomes infinite), like in the original.

use crate::math_float4::{__float4_as_int4, __int4_as_float4, cast_float4};
use crate::math_int4::{cast_int4, srl};
use crate::overload::{clamp, fabs, select};
use crate::types_float3::Float3;
use crate::types_float4::{Float4, make_float4_f};
use crate::types_int4::{make_int4, make_int4_i};

/// The bits of a 16 bit float.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Half(pub u16);

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PackedHalf3 {
    pub x: Half,
    pub y: Half,
    pub z: Half,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Half4 {
    pub x: Half,
    pub y: Half,
    pub z: Half,
    pub w: Half,
}

/* Optimized fallback implementations with fast path for normal and denormal numbers. */

#[inline(always)]
pub fn half_to_float(h: Half) -> f32 {
    let c_min_normal = 1 << 23;
    let c_normal_bias = 112 << 23;
    let c_denorm_bias = 113 << 23;

    let bits = h.0 as u32;
    let s = (bits & 0x8000) << 16;
    let em = ((bits & 0x7fff) << 13) as i32;

    let as_float = |i: i32| f32::from_bits(i as u32);
    let normal = as_float(em + c_normal_bias);
    let denorm = as_float(em + c_denorm_bias) - as_float(c_denorm_bias);
    let f = if em < c_min_normal { denorm } else { normal };

    f32::from_bits(f.to_bits() | s)
}

#[inline(always)]
pub fn half4_to_float4(h: Half4) -> Float4 {
    let c_min_normal = make_int4_i(1 << 23);
    let c_normal_bias = make_int4_i(112 << 23);
    let c_denorm_bias = make_int4_i(113 << 23);

    let i = make_int4(h.x.0 as i32, h.y.0 as i32, h.z.0 as i32, h.w.0 as i32);
    let s = (i & 0x8000) << 16;
    let em = (i & 0x7fff) << 13;

    let b_isdenorm = c_min_normal.cmpgt(em);

    let normal = cast_int4(em + c_normal_bias);
    let denorm = cast_int4(em + c_denorm_bias) - cast_int4(c_denorm_bias);
    let f = select(b_isdenorm, cast_float4(denorm), cast_float4(normal));

    cast_int4(f | s)
}

#[inline(always)]
pub fn packed_half3_to_float3(h: PackedHalf3) -> Float3 {
    half4_to_float4(Half4 { x: h.x, y: h.y, z: h.z, w: Half(0) }).into()
}

#[inline(always)]
pub fn float_to_half(f: f32) -> Half {
    let c_f16max = (127 + 16) << 23;
    let c_infty_as_fp16 = 0x7c00u16;
    let c_min_normal = (127 - 14) << 23;
    let c_denorm_magic: i32 = ((127 - 15) + (23 - 10) + 1) << 23;
    let c_normal_bias = 0xfff - ((127 - 15) << 23);

    let f_i = f.to_bits();
    let sign_i = f_i & 0x80000000;
    let abs_i = (f_i ^ sign_i) as i32;

    let res = if abs_i >= c_f16max {
        /* Overflows to infinity. */
        c_infty_as_fp16
    } else if abs_i < c_min_normal {
        /* Denormal. */
        let denorm_f = f32::from_bits(abs_i as u32) + f32::from_bits(c_denorm_magic as u32);
        let denorm_i = denorm_f.to_bits() as i32 - c_denorm_magic;
        denorm_i as u16
    } else {
        /* Normal. */
        let mant_odd = ((abs_i as u32) >> 13) as i32 & 1;
        ((abs_i + c_normal_bias + mant_odd) >> 13) as u16
    };

    Half(res | (sign_i >> 16) as u16)
}

#[inline(always)]
pub fn float4_to_half4(f: Float4) -> Half4 {
    let c_f16max = make_int4_i((127 + 16) << 23);
    let c_infty_as_fp16 = make_int4_i(0x7c00);
    let c_min_normal = make_int4_i((127 - 14) << 23);
    let c_denorm_magic = make_int4_i(((127 - 15) + (23 - 10) + 1) << 23);
    let c_normal_bias = make_int4_i(0xfff - ((127 - 15) << 23));

    let abs_f = fabs(f);
    let abs_i = __float4_as_int4(abs_f);

    let b_isregular = c_f16max.cmpgt(abs_i);
    let b_isdenorm = c_min_normal.cmpgt(abs_i);

    /* Denormal. */
    let denorm_f = abs_f + __int4_as_float4(c_denorm_magic);
    let denorm_i = __float4_as_int4(denorm_f) - c_denorm_magic;

    /* Normal. */
    let mant_odd = (abs_i << (31 - 13)) >> 31;
    let normal = srl(abs_i + c_normal_bias - mant_odd, 13);

    /* Combined normal and denormal. */
    let nonspecial = select(b_isdenorm, denorm_i, normal);

    /* Combine overflow to infinity. */
    let combined = select(b_isregular, nonspecial, c_infty_as_fp16);

    let sign_i = __float4_as_int4(f ^ abs_f);
    let res = combined | (sign_i >> 16);

    Half4 { x: Half(res.x as u16), y: Half(res.y as u16), z: Half(res.z as u16), w: Half(res.w as u16) }
}

#[inline(always)]
pub fn float3_to_packed_half3(f: Float3) -> PackedHalf3 {
    let h = float4_to_half4(Float4::from(f));
    PackedHalf3 { x: h.x, y: h.y, z: h.z }
}

/* For image textures. */

#[inline(always)]
pub fn float_to_half_image(f: f32) -> Half {
    float_to_half(clamp(f, -65504.0, 65504.0))
}

#[inline(always)]
pub fn half_to_float_image(h: Half) -> f32 {
    half_to_float(h)
}

#[inline(always)]
pub fn half4_to_float4_image(h: Half4) -> Float4 {
    half4_to_float4(h)
}

/* For render display. */

#[inline(always)]
pub fn float_to_half_display(f: f32) -> Half {
    float_to_half(clamp(f, 0.0, 65504.0))
}

#[inline(always)]
pub fn float4_to_half4_display(f: Float4) -> Half4 {
    float4_to_half4(clamp(f, make_float4_f(0.0), make_float4_f(65504.0)))
}

#[inline(always)]
pub const fn half_is_finite(h: Half) -> bool {
    ((h.0 >> 10) & 0x001f) < 31
}
