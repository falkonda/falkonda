/* SPDX-FileCopyrightText: 2025 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/types_rgbe.h`.

use crate::math_base::{ldexpf, or_mask, power_of_2, roundf};
use crate::math_fast::floor_log2f;
use crate::math_float3::{round, zero_float3};
use crate::overload::{fabs, max, min, reduce_max};
use crate::types_float3::{Float3, make_float3};

/// RGBE format represents an RGB value with 4 bytes.
///
/// Our implementation is mostly based on GL_EXT_texture_shared_exponent, but uses 8 bits for RGB
/// each, and adds 3 sign bits to represent negative values. The memory layout is as follows:
///
/// ```text
///        xxxxxxxx  xxxxxxxx  xxxxxxxx  xxx  xxxxx
///          m(R)      m(G)      m(B)    sgn   exp
///
/// Each float component is interpreted as
///                sgn          exp - bias
///        f = (-1)    * 0.m * 2
///
/// We choose a bias of 15, so that the largest representable value is
///        RGBE_MAX = 0.11111111 * 2^(31 - 15) = 65280,
/// and the smallest positive representable value is
///        RGBE_MIN = 0.00000001 * 2^(0 - 15) = 1.1920929e-7
/// ```
#[repr(C, align(4))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rgbe {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub e: u8,
}

impl Rgbe {
    /// The four bytes as one float, for storage in a render buffer.
    #[inline(always)]
    pub const fn f(self) -> f32 {
        f32::from_bits(u32::from_le_bytes([self.r, self.g, self.b, self.e]))
    }

    /// `RGBE(float)`
    #[inline(always)]
    pub const fn from_f(f: f32) -> Rgbe {
        let [r, g, b, e] = f.to_bits().to_le_bytes();
        Rgbe { r, g, b, e }
    }
}

pub const RGBE_EXP_BIAS: i32 = 15;
pub const RGBE_MANTISSA_BITS: i32 = 8;
pub const RGBE_EXPONENT_BITS: i32 = 5;
pub const RGBE_MAX: f32 = 65280.0;

#[inline]
pub fn rgb_to_rgbe(rgb: Float3) -> Rgbe {
    let max_v = min(reduce_max(fabs(rgb)), RGBE_MAX);
    if max_v < ldexpf(0.5, -RGBE_EXP_BIAS - RGBE_MANTISSA_BITS) {
        return Rgbe::from_f(0.0);
    }

    let mut e = max(-RGBE_EXP_BIAS - 1, floor_log2f(max_v)) + 1;
    let mut v = ldexpf(1.0, RGBE_MANTISSA_BITS - e);

    /* The original implementation by Greg Ward uses `floor`, causing systematic bias when
     * accumulated in a buffer.
     * We use `round` instead, but need to deal with overflow. */
    if crate::math_base::float_to_int(roundf(max_v * v)) == power_of_2(RGBE_MANTISSA_BITS) {
        e += 1;
        v *= 0.5;
    }

    /* Get sign bits. */
    let sign_bits =
        ((rgb.x.to_bits() >> 31) << 7) | ((rgb.y.to_bits() >> 31) << 6) | ((rgb.z.to_bits() >> 31) << 5);

    let rgb = min(round(fabs(rgb) * v), make_float3(255.0, 255.0, 255.0));
    Rgbe {
        r: crate::math_base::float_to_int(rgb.x) as u8,
        g: crate::math_base::float_to_int(rgb.y) as u8,
        b: crate::math_base::float_to_int(rgb.z) as u8,
        e: (((e + RGBE_EXP_BIAS) as u32 & 0x1F) | sign_bits) as u8,
    }
}

#[inline(always)]
pub fn rgbe_to_rgb(rgbe: Rgbe) -> Float3 {
    if rgbe.f() == 0.0 {
        return zero_float3();
    }

    let e = (rgbe.e & 0x1F) as i32;
    let f = ldexpf(1.0, e - (RGBE_EXP_BIAS + RGBE_MANTISSA_BITS));
    let mut result = make_float3(rgbe.r as f32, rgbe.g as f32, rgbe.b as f32) * f;

    /* Set sign bits. */
    result.x = or_mask(result.x, (rgbe.e as u32 & 0x80) << 24);
    result.y = or_mask(result.y, (rgbe.e as u32 & 0x40) << 25);
    result.z = or_mask(result.z, (rgbe.e as u32 & 0x20) << 26);
    result
}
