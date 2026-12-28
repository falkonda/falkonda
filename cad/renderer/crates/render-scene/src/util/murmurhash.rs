/* SPDX-FileCopyrightText: 2018-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/murmurhash.h` and `util/murmurhash.cpp`.
//!
//! This is taken from alShaders/Cryptomatte/MurmurHash3.h:
//!
//! MurmurHash3 was written by Austin Appleby, and is placed in the public
//! domain. The author hereby disclaims copyright to this source code.

/// Finalization mix - force all bits of a hash block to avalanche
fn mm_hash_fmix32(mut h: u32) -> u32 {
    h ^= h >> 16;
    h = h.wrapping_mul(0x85ebca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2ae35);
    h ^= h >> 16;
    h
}

pub fn util_murmur_hash3(key: &[u8], seed: u32) -> u32 {
    const C1: u32 = 0xcc9e2d51;
    const C2: u32 = 0x1b873593;
    let mix = |k: u32| k.wrapping_mul(C1).rotate_left(15).wrapping_mul(C2);

    let mut h1 = seed;

    let mut blocks = key.chunks_exact(4);
    for block in &mut blocks {
        h1 ^= mix(u32::from_ne_bytes([block[0], block[1], block[2], block[3]]));
        h1 = h1.rotate_left(13);
        h1 = h1.wrapping_mul(5).wrapping_add(0xe6546b64);
    }

    let tail = blocks.remainder();
    if !tail.is_empty() {
        h1 ^= mix(tail.iter().rev().fold(0, |k, &byte| k << 8 | byte as u32));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Values of the original's program `MurmurHash3_x86_32` for these texts are published by its author.
    #[test]
    fn known_values() {
        assert_eq!(util_murmur_hash3(b"", 0), 0);
        assert_eq!(util_murmur_hash3(b"", 1), 0x514e28b7);
        assert_eq!(util_murmur_hash3(b"\0\0\0\0", 0), 0x2362f9de);
        assert_eq!(util_murmur_hash3(&[0x21, 0x43, 0x65, 0x87], 0), 0xf55b516b);
        assert_eq!(util_murmur_hash3(&[0x21, 0x43, 0x65], 0), 0x7e4a8634);
        assert_eq!(util_murmur_hash3(&[0x21, 0x43], 0), 0xa0f7b07a);
        assert_eq!(util_murmur_hash3(&[0x21], 0), 0x72661cf4);
    }

    #[test]
    fn hash_as_a_number() {
        assert_eq!(util_hash_to_float(0), f32::MIN_POSITIVE);
        assert_eq!(util_hash_to_float(!0).to_bits(), 0xff7fffff);
        assert_eq!(util_hash_to_float(0x3f800000), 1.0);
    }
}
