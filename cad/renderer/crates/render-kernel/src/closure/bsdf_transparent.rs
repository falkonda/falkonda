/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_transparent.h`.

use render_math::*;

use crate::closure::alloc::closure_alloc;
use crate::svm::types::{CLOSURE_BSDF_TRANSPARENT_ID, CLOSURE_WEIGHT_CUTOFF};
use crate::types::*;

pub fn bsdf_transparent_setup(sd: &mut ShaderData, weight: Spectrum, path_flag: u32) {
    /* Check cutoff weight. */
    let sample_weight = fabsf(average(weight));
    if !(sample_weight >= CLOSURE_WEIGHT_CUTOFF) {
        return;
    }

    sd.closure_transparent_extinction += weight;

    if (sd.runtime_flag & SR_TRANSPARENT) != 0 {
        /* Add weight to existing transparent BSDF. */
        let num_closure = sd.num_closure as usize;
        for sc in &mut sd.closure[..num_closure] {
            if sc.type_ == CLOSURE_BSDF_TRANSPARENT_ID {
                sc.weight += weight;
                sc.sample_weight += sample_weight;
                break;
            }
        }
    } else {
        sd.runtime_flag |= SR_BSDF | SR_TRANSPARENT;

        if (path_flag & PATH_RAY_TERMINATE) != 0 {
            /* In this case the number of closures is set to zero to disable
             * all others, but we still want to get transparency so increase
             * the number just for this. */
            sd.num_closure_left = 1;
        }

        /* Create new transparent BSDF. */
        if let Some(bsdf) = closure_alloc(sd, CLOSURE_BSDF_TRANSPARENT_ID, weight) {
            sd.closure[bsdf].sample_weight = sample_weight;
            sd.closure[bsdf].N = sd.N;
        } else if (path_flag & PATH_RAY_TERMINATE) != 0 {
            sd.num_closure_left = 0;
        }
    }
}

pub fn bsdf_transparent_eval(_sc: &ShaderClosure, _wi: Float3, _wo: Float3, pdf: &mut f32) -> Spectrum {
    *pdf = 0.0;
    zero_spectrum()
}

pub fn bsdf_transparent_sample(
    _sc: &ShaderClosure,
    _Ng: Float3,
    wi: Float3,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    // only one direction is possible
    *wo = -wi;
    /* Some high number for MIS. */
    *pdf = 1e6;
    *eval = one_spectrum() * 1e6;
    LABEL_TRANSMIT | LABEL_TRANSPARENT
}
