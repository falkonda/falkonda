/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/sample/util.h`.

use render_math::*;

/// Performs base-2 Owen scrambling on a reversed-bit unsigned integer.
///
/// This is equivalent to the Laine-Karras permutation, but much higher
/// quality.  See https://psychopath.io/post/2021_01_30_building_a_better_lk_hash
#[inline]
pub const fn reversed_bit_owen(mut n: u32, seed: u32) -> u32 {
    n ^= n.wrapping_mul(0x3d20adea);
    n = n.wrapping_add(seed);
    n = n.wrapping_mul((seed >> 16) | 1);
    n ^= n.wrapping_mul(0x05526c56);
    n ^= n.wrapping_mul(0x53a22864);

    n
}

/// Performs base-4 Owen scrambling on a reversed-bit unsigned integer.
///
/// See https://psychopath.io/post/2022_08_14_a_fast_hash_for_base_4_owen_scrambling
#[inline]
pub const fn reversed_bit_owen_base4(mut n: u32, seed: u32) -> u32 {
    n ^= n.wrapping_mul(0x3d20adea);
    n ^= (n >> 1) & (n << 1) & 0x55555555;
    n = n.wrapping_add(seed);
    n = n.wrapping_mul((seed >> 16) | 1);
    n ^= (n >> 1) & (n << 1) & 0x55555555;
    n ^= n.wrapping_mul(0x05526c56);
    n ^= n.wrapping_mul(0x53a22864);

    n
}

/// Performs base-2 Owen scrambling on an unsigned integer.
#[inline]
pub const fn nested_uniform_scramble(i: u32, seed: u32) -> u32 {
    reverse_integer_bits(reversed_bit_owen(reverse_integer_bits(i), seed))
}

/// Performs base-4 Owen scrambling on an unsigned integer.
#[inline]
pub const fn nested_uniform_scramble_base4(i: u32, seed: u32) -> u32 {
    reverse_integer_bits(reversed_bit_owen_base4(reverse_integer_bits(i), seed))
}

#[inline]
pub const fn expand_bits(mut x: u32) -> u32 {
    x &= 0x0000ffff;
    x = (x ^ (x << 8)) & 0x00ff00ff;
    x = (x ^ (x << 4)) & 0x0f0f0f0f;
    x = (x ^ (x << 2)) & 0x33333333;
    x = (x ^ (x << 1)) & 0x55555555;
    x
}

#[inline]
pub const fn morton2d(x: u32, y: u32) -> u32 {
    (expand_bits(x) << 1) | expand_bits(y)
}
