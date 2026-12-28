/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/sample/pattern.h`.
//!
//! The `path_rng_*()` functions below use a shuffled scrambled Sobol
//! sequence to generate their samples.  Sobol samplers have a property
//! that is worth being aware of when choosing how to use the sample
//! dimensions:
//!
//! 1. In general, earlier sets of dimensions are better stratified.  So
//!    prefer e.g. x,y over y,z over z,w for the things that are most
//!    important to sample well.
//! 2. As a rule of thumb, dimensions that are closer to each other are
//!    better stratified than dimensions that are far.  So prefer e.g.
//!    x,y over x,z.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::sample::sobol_burley::*;
use crate::sample::tabulated_sobol::*;
use crate::sample::util::{morton2d, nested_uniform_scramble_base4};
use crate::types::*;

#[inline(always)]
fn blue_noise_indexing(kg: &KernelGlobals, mut pixel_index: u32, sample: u32) -> Uint3 {
    if kg.data.integrator.sampling_pattern == SAMPLING_PATTERN_SOBOL_BURLEY {
        /* One sequence per pixel, using the length mask optimization. */
        return make_uint3(sample, pixel_index, kg.data.integrator.sobol_index_mask as u32);
    }
    if kg.data.integrator.sampling_pattern == SAMPLING_PATTERN_BLUE_NOISE_PURE {
        /* For blue-noise samples, we use a single sequence (seed 0) with each pixel receiving
         * a section of it.
         * The total length is expected to get very large (effectively pixel count times sample count),
         * so we don't use the length mask optimization here. */
        pixel_index = pixel_index.wrapping_mul(kg.data.integrator.blue_noise_sequence_length as u32);
        return make_uint3(sample.wrapping_add(pixel_index), 0, 0xffffffff);
    }
    if kg.data.integrator.sampling_pattern == SAMPLING_PATTERN_BLUE_NOISE_FIRST {
        /* The "first" pattern uses a 1SPP blue-noise sequence for the first sample, and a separate
         * N-1 SPP sequence for the remaining pixels. The purpose of this is to get blue-noise
         * properties during viewport navigation, which will generally use 1 SPP.
         * Unfortunately using just the first sample of a full blue-noise sequence doesn't give
         * its benefits, so we combine the two as a tradeoff between quality at 1 SPP and full SPP. */
        if sample == 0 {
            return make_uint3(pixel_index, 0x0cd0519f, 0xffffffff);
        }
        pixel_index = pixel_index.wrapping_mul(kg.data.integrator.blue_noise_sequence_length as u32);
        return make_uint3(sample.wrapping_sub(1).wrapping_add(pixel_index), 0, 0xffffffff);
    }
    debug_assert!(false, "sampling pattern {}", kg.data.integrator.sampling_pattern);
    make_uint3(0, 0, 0)
}

/* Pseudo random numbers, `rng_pixel` is a hash of the pixel (`path_rng_pixel_init`). */

#[inline]
pub fn path_rng_1D(kg: &KernelGlobals, rng_pixel: u32, sample: u32, dimension: i32) -> f32 {
    if kg.data.integrator.sampling_pattern == SAMPLING_PATTERN_TABULATED_SOBOL {
        return tabulated_sobol_sample_1D(kg, sample, rng_pixel, dimension as u32);
    }

    let index = blue_noise_indexing(kg, rng_pixel, sample);
    sobol_burley_sample_1D(index.x, dimension as u32, index.y, index.z)
}

#[inline]
pub fn path_rng_2D(kg: &KernelGlobals, rng_pixel: u32, sample: i32, dimension: i32) -> Float2 {
    if kg.data.integrator.sampling_pattern == SAMPLING_PATTERN_TABULATED_SOBOL {
        return tabulated_sobol_sample_2D(kg, sample as u32, rng_pixel, dimension as u32);
    }

    let index = blue_noise_indexing(kg, rng_pixel, sample as u32);
    sobol_burley_sample_2D(index.x, dimension as u32, index.y, index.z)
}

#[inline]
pub fn path_rng_3D(kg: &KernelGlobals, rng_pixel: u32, sample: i32, dimension: i32) -> Float3 {
    if kg.data.integrator.sampling_pattern == SAMPLING_PATTERN_TABULATED_SOBOL {
        return tabulated_sobol_sample_3D(kg, sample as u32, rng_pixel, dimension as u32);
    }

    let index = blue_noise_indexing(kg, rng_pixel, sample as u32);
    sobol_burley_sample_3D(index.x, dimension as u32, index.y, index.z)
}

#[inline]
pub fn path_rng_4D(kg: &KernelGlobals, rng_pixel: u32, sample: i32, dimension: i32) -> Float4 {
    if kg.data.integrator.sampling_pattern == SAMPLING_PATTERN_TABULATED_SOBOL {
        return tabulated_sobol_sample_4D(kg, sample as u32, rng_pixel, dimension as u32);
    }

    let index = blue_noise_indexing(kg, rng_pixel, sample as u32);
    sobol_burley_sample_4D(index.x, dimension as u32, index.y, index.z)
}

#[inline]
pub fn path_rng_pixel_init(kg: &KernelGlobals, _sample: i32, x: i32, y: i32) -> u32 {
    let pattern = kg.data.integrator.sampling_pattern;
    if pattern == SAMPLING_PATTERN_TABULATED_SOBOL || pattern == SAMPLING_PATTERN_SOBOL_BURLEY {
        /* The white-noise samplers use a random per-pixel hash to generate independent sequences. */
        return hash_iqnt2d(x as u32, y as u32) ^ kg.data.integrator.seed as u32;
    }

    /* The blue-noise samplers use a single sequence for all pixels, but offset the index within
     * the sequence for each pixel. We use a hierarchically shuffled 2D morton curve to determine
     * each pixel's offset along the sequence.
     *
     * Based on:
     * https://psychopath.io/post/2022_07_24_owen_scrambling_based_dithered_blue_noise_sampling. */
    nested_uniform_scramble_base4(morton2d(x as u32, y as u32), kg.data.integrator.seed as u32)
}

/// Splits samples into two different classes, A and B, which can be
/// compared for variance estimation.
#[inline]
pub fn sample_is_class_A(_pattern: i32, sample: i32) -> bool {
    /* This follows the approach from section 10.2.1 of "Progressive
     * Multi-Jittered Sample Sequences" by Christensen et al., but
     * implemented with efficient bit-fiddling.
     *
     * This approach also turns out to work equally well with Owen
     * scrambled and shuffled Sobol (see https://developer.blender.org/D15746#429471). */
    (popcount(sample as u32 & 0xaaaaaaaa) & 1) != 0
}
