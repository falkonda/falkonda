/* SPDX-FileCopyrightText: 2023 Blender Authors
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_ray_portal.h`.

use render_math::*;

use crate::closure::alloc::closure_alloc;
use crate::closure::closure_struct;
use crate::svm::types::{CLOSURE_BSDF_RAY_PORTAL_ID, CLOSURE_WEIGHT_CUTOFF};
use crate::types::*;

closure_struct! {
    ClosureData;
    pub struct RayPortalClosure {
        pub P: Float3,
        pub D: Float3,
    }
}

pub fn bsdf_ray_portal_setup(sd: &mut ShaderData, weight: Spectrum, position: Float3, mut direction: Float3) {
    /* Check cutoff weight. */
    let sample_weight = fabsf(average(weight));
    if !(sample_weight >= CLOSURE_WEIGHT_CUTOFF) {
        return;
    }

    sd.closure_transparent_extinction += weight;

    if let Some(pc) = closure_alloc(sd, CLOSURE_BSDF_RAY_PORTAL_ID, weight) {
        sd.runtime_flag |= SR_BSDF | SR_RAY_PORTAL;
        if is_zero(direction) {
            direction = -sd.wi;
        }
        let N = sd.N;
        let sc = &mut sd.closure[pc];
        sc.sample_weight = sample_weight;
        sc.N = N;
        sc.set(&RayPortalClosure { P: position, D: safe_normalize(direction) });
    }
}

pub fn bsdf_ray_portal_eval(_sc: &ShaderClosure, _wi: Float3, _wo: Float3, pdf: &mut f32) -> Spectrum {
    *pdf = 0.0;
    zero_spectrum()
}
