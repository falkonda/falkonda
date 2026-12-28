/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/hash.h`.

use crate::lanes::I32x4;
use crate::math_base::__float_as_uint;
use crate::types_float2::{Float2, make_float2};
use crate::types_float3::{Float3, make_float3};
use crate::types_float4::{Float4, make_float4};
use crate::types_int2::{Int2, make_int2_i};
use crate::types_int3::{Int3, make_int3, make_int3_i};
use crate::types_int4::{Int4, make_int4_i};
use core::num::Wrapping;

/// [0, uint_max] -> [0.0, 1.0)
#[inline(always)]
pub fn uint_to_float_excl(n: u32) -> f32 {
    /* NOTE: we divide by 4294967808 instead of 2^32 because the latter
     * leads to a [0.0, 1.0] mapping instead of [0.0, 1.0) due to floating
     * point rounding error. 4294967808 unfortunately leaves (precisely)
     * one unused ULP between the max number this outputs and 1.0, but
     * that's the best you can do with this construction. */
    n as f32 * (1.0 / 4294967808.0)
}

/// [0, uint_max] -> [0.0, 1.0]
#[inline(always)]
pub fn uint_to_float_incl(n: u32) -> f32 {
    n as f32 * (1.0 / 0xFFFFFFFFu32 as f32)
}

/* PCG 2D, 3D and 4D hash functions,
 * from "Hash Functions for GPU Rendering" JCGT 2020
 * https://jcgt.org/published/0009/03/02/
 *
 * Slightly modified to only use signed integers,
 * so that they can also be implemented in OSL. */

/// `v * 1664525 + 1013904223`
#[inline(always)]
fn pcg(v: i32) -> i32 {
    v.wrapping_mul(1664525).wrapping_add(1013904223)
}

/// `a += b * c`
#[inline(always)]
fn add_mul(a: &mut i32, b: i32, c: i32) {
    *a = a.wrapping_add(b.wrapping_mul(c));
}

#[inline(always)]
pub fn hash_pcg2d_i(mut v: Int2) -> Int2 {
    v.x = pcg(v.x);
    v.y = pcg(v.y);
    add_mul(&mut v.x, v.y, 1664525);
    add_mul(&mut v.y, v.x, 1664525);
    v = v ^ (v >> 16);
    add_mul(&mut v.x, v.y, 1664525);
    add_mul(&mut v.y, v.x, 1664525);
    v & make_int2_i(0x7FFFFFFF)
}

#[inline(always)]
pub fn hash_pcg3d_i(mut v: Int3) -> Int3 {
    v.x = pcg(v.x);
    v.y = pcg(v.y);
    v.z = pcg(v.z);
    add_mul(&mut v.x, v.y, v.z);
    add_mul(&mut v.y, v.z, v.x);
    add_mul(&mut v.z, v.x, v.y);
    v = v ^ (v >> 16);
    add_mul(&mut v.x, v.y, v.z);
    add_mul(&mut v.y, v.z, v.x);
    add_mul(&mut v.z, v.x, v.y);
    v & make_int3_i(0x7FFFFFFF)
}

#[inline(always)]
pub fn hash_pcg4d_i(mut v: Int4) -> Int4 {
    v.x = pcg(v.x);
    v.y = pcg(v.y);
    v.z = pcg(v.z);
    v.w = pcg(v.w);
    add_mul(&mut v.x, v.y, v.w);
    add_mul(&mut v.y, v.z, v.x);
    add_mul(&mut v.z, v.x, v.y);
    add_mul(&mut v.w, v.y, v.z);
    v = v ^ (v >> 16);
    add_mul(&mut v.x, v.y, v.w);
    add_mul(&mut v.y, v.z, v.x);
    add_mul(&mut v.z, v.x, v.y);
    add_mul(&mut v.w, v.y, v.z);
    v & make_int4_i(0x7FFFFFFF)
}

/* ***** Jenkins Lookup3 Hash Functions ***** */

/* Source: http://burtleburtle.net/bob/c/lookup3.c */

/// Bits turned round to the left, for one number or four.
trait Rot: Copy {
    fn rot(self, k: i32) -> Self;
}

impl Rot for Wrapping<u32> {
    #[inline(always)]
    fn rot(self, k: i32) -> Self {
        Wrapping(self.0.rotate_left(k as u32))
    }
}

impl Rot for I32x4 {
    #[inline(always)]
    fn rot(self, k: i32) -> Self {
        self.shl(k).or(self.srl(32 - k))
    }
}

macro_rules! mix {
    ($a:ident, $b:ident, $c:ident) => {
        $a -= $c;
        $a ^= $c.rot(4);
        $c += $b;
        $b -= $a;
        $b ^= $a.rot(6);
        $a += $c;
        $c -= $b;
        $c ^= $b.rot(8);
        $b += $a;
        $a -= $c;
        $a ^= $c.rot(16);
        $c += $b;
        $b -= $a;
        $b ^= $a.rot(19);
        $a += $c;
        $c -= $b;
        $c ^= $b.rot(4);
        $b += $a;
    };
}

macro_rules! final_ {
    ($a:ident, $b:ident, $c:ident) => {
        $c ^= $b;
        $c -= $b.rot(14);
        $a ^= $c;
        $a -= $c.rot(11);
        $b ^= $a;
        $b -= $a.rot(25);
        $c ^= $b;
        $c -= $b.rot(16);
        $a ^= $c;
        $a -= $c.rot(4);
        $b ^= $a;
        $b -= $a.rot(14);
        $c ^= $b;
        $c -= $b.rot(24);
    };
}

#[inline(always)]
const fn init(n: u32) -> u32 {
    0xdeadbeefu32.wrapping_add(n << 2).wrapping_add(13)
}

#[inline(always)]
pub fn hash_uint(kx: u32) -> u32 {
    let mut a = Wrapping(init(1));
    let mut b = a;
    let mut c = a;

    a += kx;
    final_!(a, b, c);

    c.0
}

#[inline(always)]
pub fn hash_uint2(kx: u32, ky: u32) -> u32 {
    let mut a = Wrapping(init(2));
    let mut b = a;
    let mut c = a;

    b += ky;
    a += kx;
    final_!(a, b, c);

    c.0
}

#[inline(always)]
pub fn hash_uint3(kx: u32, ky: u32, kz: u32) -> u32 {
    let mut a = Wrapping(init(3));
    let mut b = a;
    let mut c = a;

    c += kz;
    b += ky;
    a += kx;
    final_!(a, b, c);

    c.0
}

#[inline(always)]
pub fn hash_uint4(kx: u32, ky: u32, kz: u32, kw: u32) -> u32 {
    let mut a = Wrapping(init(4));
    let mut b = a;
    let mut c = a;

    a += kx;
    b += ky;
    c += kz;
    mix!(a, b, c);

    a += kw;
    final_!(a, b, c);

    c.0
}

/* Hashing uint or uint[234] into a float in the range [0, 1]. */

#[inline(always)]
pub fn hash_uint_to_float(kx: u32) -> f32 {
    uint_to_float_incl(hash_uint(kx))
}

#[inline(always)]
pub fn hash_uint2_to_float(kx: u32, ky: u32) -> f32 {
    uint_to_float_incl(hash_uint2(kx, ky))
}

#[inline(always)]
pub fn hash_uint3_to_float(kx: u32, ky: u32, kz: u32) -> f32 {
    uint_to_float_incl(hash_uint3(kx, ky, kz))
}

#[inline(always)]
pub fn hash_uint4_to_float(kx: u32, ky: u32, kz: u32, kw: u32) -> f32 {
    uint_to_float_incl(hash_uint4(kx, ky, kz, kw))
}

/* Hashing float or float[234] into a float in the range [0, 1]. */

#[inline(always)]
pub fn hash_float_to_float(k: f32) -> f32 {
    hash_uint_to_float(__float_as_uint(k))
}

#[inline(always)]
pub fn hash_float2_to_float(k: Float2) -> f32 {
    hash_uint2_to_float(__float_as_uint(k.x), __float_as_uint(k.y))
}

#[inline(always)]
pub fn hash_float3_to_float(k: Float3) -> f32 {
    hash_uint3_to_float(__float_as_uint(k.x), __float_as_uint(k.y), __float_as_uint(k.z))
}

#[inline(always)]
pub fn hash_float4_to_float(k: Float4) -> f32 {
    hash_uint4_to_float(__float_as_uint(k.x), __float_as_uint(k.y), __float_as_uint(k.z), __float_as_uint(k.w))
}

/* Hashing int[234] into float[234] of components in the range [0, 1].
 * These are based on PCG 2D/3D/4D. */

const INT_TO_01: f32 = 1.0 / 0x7FFFFFFFu32 as f32;

#[inline(always)]
pub fn hash_int2_to_float2(k: Int2) -> Float2 {
    let h = hash_pcg2d_i(k);
    make_float2(h.x as f32, h.y as f32) * INT_TO_01
}

#[inline(always)]
pub fn hash_int3_to_float3(k: Int3) -> Float3 {
    let h = hash_pcg3d_i(k);
    make_float3(h.x as f32, h.y as f32, h.z as f32) * INT_TO_01
}

#[inline(always)]
pub fn hash_int4_to_float4(k: Int4) -> Float4 {
    let h = hash_pcg4d_i(k);
    Float4::from(h) * INT_TO_01
}

#[inline(always)]
pub fn hash_int2_to_float3(k: Int2) -> Float3 {
    hash_int3_to_float3(make_int3(k.x, k.y, 0))
}

#[inline(always)]
pub fn hash_int4_to_float3(k: Int4) -> Float3 {
    hash_int4_to_float4(k).into()
}

/* Hashing int[234] / float[234] into float[234] of components in the range [0, 1].
 *
 * Note that while using a more modern hash (e.g. PCG) would be faster, the current
 * behavior has to be kept to match what is possible in OSL (OSL lacks bit casts and unsigned
 * integers). */

#[inline(always)]
pub fn hash_float2_to_float2(k: Float2) -> Float2 {
    make_float2(hash_float2_to_float(k), hash_float3_to_float(make_float3(k.x, k.y, 1.0)))
}

#[inline(always)]
pub fn hash_float3_to_float3(k: Float3) -> Float3 {
    make_float3(
        hash_float3_to_float(k),
        hash_float4_to_float(make_float4(k.x, k.y, k.z, 1.0)),
        hash_float4_to_float(make_float4(k.x, k.y, k.z, 2.0)),
    )
}

#[inline(always)]
pub fn hash_float4_to_float4(k: Float4) -> Float4 {
    make_float4(
        hash_float4_to_float(k),
        hash_float4_to_float(make_float4(k.w, k.x, k.y, k.z)),
        hash_float4_to_float(make_float4(k.z, k.w, k.x, k.y)),
        hash_float4_to_float(make_float4(k.y, k.z, k.w, k.x)),
    )
}

/* Hashing float or float[234] into float3 of components in range [0, 1]. */

#[inline(always)]
pub fn hash_float_to_float3(k: f32) -> Float3 {
    make_float3(
        hash_float_to_float(k),
        hash_float2_to_float(make_float2(k, 1.0)),
        hash_float2_to_float(make_float2(k, 2.0)),
    )
}

#[inline(always)]
pub fn hash_float2_to_float3(k: Float2) -> Float3 {
    make_float3(
        hash_float2_to_float(k),
        hash_float3_to_float(make_float3(k.x, k.y, 1.0)),
        hash_float3_to_float(make_float3(k.x, k.y, 2.0)),
    )
}

#[inline(always)]
pub fn hash_float4_to_float3(k: Float4) -> Float3 {
    make_float3(
        hash_float4_to_float(k),
        hash_float4_to_float(make_float4(k.z, k.x, k.w, k.y)),
        hash_float4_to_float(make_float4(k.w, k.z, k.y, k.x)),
    )
}

/* Hashing float or float[234] into float2 of components in range [0, 1]. */

#[inline(always)]
pub fn hash_float_to_float2(k: f32) -> Float2 {
    make_float2(hash_float_to_float(k), hash_float2_to_float(make_float2(k, 1.0)))
}

#[inline(always)]
pub fn hash_float3_to_float2(k: Float3) -> Float2 {
    make_float2(
        hash_float3_to_float(make_float3(k.x, k.y, k.z)),
        hash_float3_to_float(make_float3(k.z, k.x, k.y)),
    )
}

#[inline(always)]
pub fn hash_float4_to_float2(k: Float4) -> Float2 {
    make_float2(
        hash_float4_to_float(make_float4(k.x, k.y, k.z, k.w)),
        hash_float4_to_float(make_float4(k.z, k.x, k.w, k.y)),
    )
}

/* Four at a time. */

#[inline(always)]
pub fn hash_int4(kx: I32x4) -> I32x4 {
    let mut a = I32x4::splat(init(1) as i32);
    let mut b = a;
    let mut c = a;

    a += kx;
    final_!(a, b, c);

    c
}

#[inline(always)]
pub fn hash_int4_2(kx: I32x4, ky: I32x4) -> I32x4 {
    let mut a = I32x4::splat(init(2) as i32);
    let mut b = a;
    let mut c = a;

    b += ky;
    a += kx;
    final_!(a, b, c);

    c
}

#[inline(always)]
pub fn hash_int4_3(kx: I32x4, ky: I32x4, kz: I32x4) -> I32x4 {
    let mut a = I32x4::splat(init(3) as i32);
    let mut b = a;
    let mut c = a;

    c += kz;
    b += ky;
    a += kx;
    final_!(a, b, c);

    c
}

#[inline(always)]
pub fn hash_int4_4(kx: I32x4, ky: I32x4, kz: I32x4, kw: I32x4) -> I32x4 {
    let mut a = I32x4::splat(init(4) as i32);
    let mut b = a;
    let mut c = a;

    a += kx;
    b += ky;
    c += kz;
    mix!(a, b, c);

    a += kw;
    final_!(a, b, c);

    c
}

/* ***** Hash Prospector Hash Functions *****
 *
 * These are based on the high-quality 32-bit hash/mixing functions from
 * https://github.com/skeeto/hash-prospector
 */

#[inline(always)]
pub const fn hash_hp_uint(mut i: u32) -> u32 {
    /* The actual mixing function from Hash Prospector. */
    i ^= i >> 16;
    i = i.wrapping_mul(0x21f0aaad);
    i ^= i >> 15;
    i = i.wrapping_mul(0xd35a2d97);
    i ^= i >> 15;

    /* The xor is just to make input zero not map to output zero.
     * The number is randomly selected and isn't special. */
    i ^ 0xe6fe3beb
}

/// Seedable version of hash_hp_uint() above.
#[inline(always)]
pub const fn hash_hp_seeded_uint(i: u32, mut seed: u32) -> u32 {
    /* Manipulate the seed so it doesn't interact poorly with n when they
     * are both e.g. incrementing.  This isn't fool-proof, but is good
     * enough for practical use. */
    seed ^= seed << 19;

    hash_hp_uint(i ^ seed)
}

/// Outputs [0.0, 1.0).
#[inline(always)]
pub fn hash_hp_float(i: u32) -> f32 {
    uint_to_float_excl(hash_hp_uint(i))
}

/// Outputs [0.0, 1.0).
#[inline(always)]
pub fn hash_hp_seeded_float(i: u32, seed: u32) -> f32 {
    uint_to_float_excl(hash_hp_seeded_uint(i, seed))
}

/* ***** Modified Wang Hash Functions *****
 *
 * These are based on a bespoke modified version of the Wang hash, and
 * can serve as a faster hash when quality isn't critical.
 *
 * The original Wang hash is documented here:
 * https://www.burtleburtle.net/bob/hash/integer.html
 */

#[inline(always)]
pub const fn hash_wang_seeded_uint(mut i: u32, seed: u32) -> u32 {
    i = (i ^ 61) ^ seed;
    i = i.wrapping_add(i << 3);
    i ^= i >> 4;
    i.wrapping_mul(0x27d4eb2d)
}

/// Outputs [0.0, 1.0).
#[inline(always)]
pub fn hash_wang_seeded_float(i: u32, seed: u32) -> f32 {
    uint_to_float_excl(hash_wang_seeded_uint(i, seed))
}

/// Index Shuffling Hash Function
///
/// This function takes an index, the length of the thing the index points
/// into, and returns a shuffled index.  For example, if you pass indices
/// 0 through 19 to this function with a length parameter of 20, it will
/// return the indices in a shuffled order with no repeats.  Indices
/// larger than the length parameter will simply repeat the same shuffled
/// pattern over and over.
///
/// This is useful for iterating over an array in random shuffled order
/// without having to shuffle the array itself.
///
/// Passing different seeds results in different random shuffles.
///
/// This function runs in average O(1) time.
///
/// See <https://andrew-helmer.github.io/permute/> for details on how this
/// works.
#[inline(always)]
pub const fn hash_shuffle_uint(mut i: u32, length: u32, seed: u32) -> u32 {
    i %= length;
    let mask = 1u32.wrapping_shl(32 - (length - 1).leading_zeros()).wrapping_sub(1);

    loop {
        i ^= seed;
        i = i.wrapping_mul(0xe170893d);
        i ^= seed >> 16;
        i ^= (i & mask) >> 4;
        i ^= seed >> 8;
        i = i.wrapping_mul(0x0929eb3f);
        i ^= seed >> 23;
        i ^= (i & mask) >> 1;
        i = i.wrapping_mul(1 | seed >> 27);
        i = i.wrapping_mul(0x6935fa69);
        i ^= (i & mask) >> 11;
        i = i.wrapping_mul(0x74dcb303);
        i ^= (i & mask) >> 2;
        i = i.wrapping_mul(0x9e501cc3);
        i ^= (i & mask) >> 2;
        i = i.wrapping_mul(0xc860a3df);
        i &= mask;
        i ^= i >> 5;
        if i < length {
            return i;
        }
    }
}

/// 2D hash recommended from "Hash Functions for GPU Rendering" JCGT Vol. 9, No. 3, 2020
/// See <https://www.shadertoy.com/view/4tXyWN> and <https://www.shadertoy.com/view/XlGcRh>
/// <http://www.jcgt.org/published/0009/03/02/paper.pdf>
#[inline(always)]
pub const fn hash_iqnt2d(x: u32, y: u32) -> u32 {
    let qx = 1103515245u32.wrapping_mul((x >> 1) ^ y);
    let qy = 1103515245u32.wrapping_mul((y >> 1) ^ x);
    1103515245u32.wrapping_mul(qx ^ (qy >> 3))
}

/* ********** */

/// Stops at a zero byte. Bytes above 127 count as negative numbers, like C's `char` on x86.
pub fn hash_string(str: &[u8]) -> u32 {
    let mut i = 0u32;
    for &b in str {
        if b == 0 {
            break;
        }
        i = i.wrapping_mul(37).wrapping_add(b as i8 as u32);
    }
    i
}
