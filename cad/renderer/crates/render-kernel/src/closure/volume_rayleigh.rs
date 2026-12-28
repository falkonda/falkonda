/* SPDX-FileCopyrightText: 2011-2024 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/volume_rayleigh.h`.

use render_math::*;

use crate::closure::volume_util::*;
use crate::svm::types::CLOSURE_VOLUME_RAYLEIGH_ID;
use crate::types::*;

/* RAYLEIGH CLOSURE */

/// This closure has no data of its own.
pub fn volume_rayleigh_setup(volume: &mut ShaderClosure) -> i32 {
    volume.type_ = CLOSURE_VOLUME_RAYLEIGH_ID;
    SR_SCATTER
}

pub fn volume_rayleigh_eval(sd: &ShaderData, wo: Float3, pdf: &mut f32) -> Spectrum {
    /* note that wi points towards the viewer */
    let cos_theta = dot(-sd.wi, wo);
    *pdf = phase_rayleigh(cos_theta);

    make_spectrum(*pdf)
}

pub fn volume_rayleigh_sample(
    sd: &ShaderData,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    /* note that wi points towards the viewer and so is used negated */
    *wo = phase_rayleigh_sample(-sd.wi, rand, pdf);
    *eval = make_spectrum(*pdf); /* perfect importance sampling */

    LABEL_VOLUME_SCATTER
}
