/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/distribution.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::light::common::*;

/* Simple CDF based sampling over all lights in the scene, without taking into
 * account shading position or normal. */

/// `light_distribution_sample(kg, rand)`: the index of the chosen light.
pub fn light_distribution_sample_index(kg: &KernelGlobals, rand: f32) -> i32 {
    /* This is basically std::upper_bound as used by PBRT, to find a point light or
     * triangle to emit from, proportional to area. a good improvement would be to
     * also sample proportional to power, though it's not so well defined with
     * arbitrary shaders. */
    let mut first = 0;
    let mut len = kg.data.integrator.num_distribution + 1;

    loop {
        let half_len = len >> 1;
        let middle = first + half_len;

        if rand < kernel_data_fetch!(kg, light_distribution, middle).totarea {
            len = half_len;
        } else {
            first = middle + 1;
            len = len - half_len - 1;
        }
        if len <= 0 {
            break;
        }
    }

    /* Clamping should not be needed but float rounding errors seem to
     * make this fail on rare occasions. */
    clamp(first - 1, 0, kg.data.integrator.num_distribution - 1)
}

/// `light_distribution_sample(kg, rand, ls)`
pub fn light_distribution_sample(kg: &KernelGlobals, rand: f32, ls: &mut LightSample) -> bool {
    /* Sample light index from distribution. */
    ls.emitter_id = light_distribution_sample_index(kg, rand);
    ls.pdf_selection = kg.data.integrator.distribution_pdf_lights;
    true
}

#[inline(always)]
pub fn light_distribution_pdf_lamp(kg: &KernelGlobals) -> f32 {
    kg.data.integrator.distribution_pdf_lights
}
