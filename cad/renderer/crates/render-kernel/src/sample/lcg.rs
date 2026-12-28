/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/sample/lcg.h`.

use render_math::*;

/* Linear Congruential Generator */

#[inline(always)]
pub fn lcg_step_uint(rng: &mut u32) -> u32 {
    /* implicit mod 2^32 */
    *rng = 1103515245u32.wrapping_mul(*rng).wrapping_add(12345);
    *rng
}

#[inline(always)]
pub fn lcg_step_float(rng: &mut u32) -> f32 {
    /* implicit mod 2^32 */
    *rng = 1103515245u32.wrapping_mul(*rng).wrapping_add(12345);
    *rng as f32 * (1.0 / 0xFFFFFFFFu32 as f32)
}

#[inline(always)]
pub fn lcg_step_float3(rng: &mut u32) -> Float3 {
    let rand_x = lcg_step_float(rng);
    let rand_y = lcg_step_float(rng);
    let rand_z = lcg_step_float(rng);
    make_float3(rand_x, rand_y, rand_z)
}

#[inline(always)]
pub fn lcg_init(seed: u32) -> u32 {
    let mut rng = seed;
    lcg_step_uint(&mut rng);
    rng
}

#[inline(always)]
pub fn lcg_state_init(rng_hash: u32, rng_offset: u32, sample: u32, scramble: u32) -> u32 {
    hash_uint3(rng_hash ^ scramble, rng_offset, sample)
}
