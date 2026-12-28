/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/sample/tabulated_sobol.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::sample::util::*;
use crate::types::*;

pub fn tabulated_sobol_shuffled_sample_index(kg: &KernelGlobals, mut sample: u32, dimension: u32, seed: u32) -> u32 {
    let sample_count = kg.data.integrator.tabulated_sobol_sequence_size as u32;
    debug_assert!(sample_count.is_power_of_two());

    /* Shuffle the pattern order and sample index to decorrelate
     * dimensions and make the most of the finite patterns we have.
     * The funky sample mask stuff is to ensure that we only shuffle
     * *within* the current sample pattern, which is necessary to avoid
     * early repeat pattern use. */
    let pattern_i = hash_shuffle_uint(dimension, NUM_TAB_SOBOL_PATTERNS as u32, seed);
    /* sample_count and NUM_TAB_SOBOL_PATTERNS are powers of two, so use bitmasks. */
    let sample_mask = sample_count.wrapping_sub(1);
    let sample_shuffled = nested_uniform_scramble(sample, hash_wang_seeded_uint(dimension, seed));
    sample = (sample & !sample_mask) | (sample_shuffled & sample_mask);

    pattern_i.wrapping_mul(sample_count).wrapping_add(sample)
        & sample_count.wrapping_mul(NUM_TAB_SOBOL_PATTERNS as u32).wrapping_sub(1)
}

/// What the four functions below share: the entries of the table, and the
/// limited Cranley-Patterson rotation when using scrambling distance.
#[inline(always)]
fn tabulated_sobol_sample<const N: usize>(kg: &KernelGlobals, sample: u32, rng_hash: u32, dimension: u32) -> [f32; N] {
    /* One seed for each of x, y, z, w. */
    const JITTER_SEED: [u32; 4] = [0, 0xca0e1151, 0xbf604c5a, 0x99634d1d];

    let mut seed = rng_hash;

    /* Use the same sample sequence seed for all pixels when using
     * scrambling distance. */
    if kg.data.integrator.scrambling_distance < 1.0 {
        seed = kg.data.integrator.seed as u32;
    }

    /* Fetch the sample. */
    let index = tabulated_sobol_shuffled_sample_index(kg, sample, dimension, seed);
    let at = index.wrapping_mul(NUM_TAB_SOBOL_DIMENSIONS as u32) as usize;
    let mut result: [f32; N] = core::array::from_fn(|i| kernel_data_fetch!(kg, sample_pattern_lut, at + i));

    /* Do limited Cranley-Patterson rotation when using scrambling distance. */
    if kg.data.integrator.scrambling_distance < 1.0 {
        for (x, jitter_seed) in result.iter_mut().zip(JITTER_SEED) {
            let jitter = hash_wang_seeded_float(dimension, rng_hash ^ jitter_seed)
                * kg.data.integrator.scrambling_distance;
            *x += jitter;
            *x -= floorf(*x);
        }
    }

    result
}

pub fn tabulated_sobol_sample_1D(kg: &KernelGlobals, sample: u32, rng_hash: u32, dimension: u32) -> f32 {
    let [x] = tabulated_sobol_sample(kg, sample, rng_hash, dimension);
    x
}

pub fn tabulated_sobol_sample_2D(kg: &KernelGlobals, sample: u32, rng_hash: u32, dimension: u32) -> Float2 {
    let [x, y] = tabulated_sobol_sample(kg, sample, rng_hash, dimension);
    make_float2(x, y)
}

pub fn tabulated_sobol_sample_3D(kg: &KernelGlobals, sample: u32, rng_hash: u32, dimension: u32) -> Float3 {
    let [x, y, z] = tabulated_sobol_sample(kg, sample, rng_hash, dimension);
    make_float3(x, y, z)
}

pub fn tabulated_sobol_sample_4D(kg: &KernelGlobals, sample: u32, rng_hash: u32, dimension: u32) -> Float4 {
    let [x, y, z, w] = tabulated_sobol_sample(kg, sample, rng_hash, dimension);
    make_float4(x, y, z, w)
}
