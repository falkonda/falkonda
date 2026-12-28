/* SPDX-FileCopyrightText: 2018-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/murmurhash.cpp`, used for cryptomatte.
//!
//! MurmurHash3 was written by Austin Appleby, and is placed in the public
//! domain. The author hereby disclaims copyright to this source code.

/// Finalization mix - force all bits of a hash block to avalanche
#[inline(always)]
fn mm_hash_fmix32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85ebca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2ae35);
    h ^= h >> 16;
    h
}

pub fn util_murmur_hash3(key: &[u8], seed: u32) -> u32 {
    let mut h1 = seed;

    const C1: u32 = 0xcc9e2d51;
    const C2: u32 = 0x1b873593;

    let mut blocks = key.chunks_exact(4);
    for b in &mut blocks {
        let mut k1 = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);

        k1 = k1.wrapping_mul(C1);
        k1 = k1.rotate_left(15);
        k1 = k1.wrapping_mul(C2);

        h1 ^= k1;
        h1 = h1.rotate_left(13);
        h1 = h1.wrapping_mul(5).wrapping_add(0xe6546b64);
    }

    let tail = blocks.remainder();
    if !tail.is_empty() {
        let mut k1 = 0u32;
        for (i, &b) in tail.iter().enumerate() {
            k1 ^= (b as u32) << (8 * i);
        }
        k1 = k1.wrapping_mul(C1);
        k1 = k1.rotate_left(15);
        k1 = k1.wrapping_mul(C2);
        h1 ^= k1;
    }

    h1 ^= key.len() as u32;
    mm_hash_fmix32(h1)
}

/// This is taken from the cryptomatte specification 1.0
pub fn util_hash_to_float(hash: u32) -> f32 {
    let mantissa = hash & ((1 << 23) - 1);
    let exponent = ((hash >> 23) & ((1 << 8) - 1)).clamp(1, 254) << 23;
    let sign = (hash >> 31) << 31;
    f32::from_bits(sign | exponent | mantissa)
}
