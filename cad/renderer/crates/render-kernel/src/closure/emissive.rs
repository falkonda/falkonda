/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/emissive.h`.

use render_math::*;

use crate::types::*;

/* BACKGROUND CLOSURE */

pub fn background_setup(sd: &mut ShaderData, weight: Spectrum) {
    if (sd.runtime_flag & SR_EMISSION) != 0 {
        sd.closure_emission_background += weight;
    } else {
        sd.runtime_flag |= SR_EMISSION;
        sd.closure_emission_background = weight;
    }
}

/* EMISSION CLOSURE */

pub fn emission_setup(sd: &mut ShaderData, weight: Spectrum) {
    if (sd.runtime_flag & SR_EMISSION) != 0 {
        sd.closure_emission_background += weight;
    } else {
        sd.runtime_flag |= SR_EMISSION;
        sd.closure_emission_background = weight;
    }
}

/// return the probability distribution function in the direction I,
/// given the parameters and the light's surface normal.  This MUST match
/// the PDF computed by sample().
pub fn emissive_pdf(Ng: Float3, wi: Float3) -> f32 {
    let cosNI = fabsf(dot(Ng, wi));
    if cosNI > 0.0 { 1.0 } else { 0.0 }
}

pub fn emissive_simple_eval(Ng: Float3, wi: Float3) -> Spectrum {
    let res = emissive_pdf(Ng, wi);

    make_spectrum(res)
}
