/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_diffuse.h`.

use render_math::*;

use crate::closure::alloc::bsdf_alloc;
use crate::sample::mapping::sample_cos_hemisphere;
use crate::svm::types::{CLOSURE_BSDF_DIFFUSE_ID, CLOSURE_BSDF_TRANSLUCENT_ID};
use crate::types::*;

/* DIFFUSE */

pub fn bsdf_diffuse_setup(sd: &mut ShaderData, N: Float3, weight: Spectrum) {
    if let Some(bsdf) = bsdf_alloc(sd, weight) {
        sd.closure[bsdf].N = N;
        sd.closure[bsdf].type_ = CLOSURE_BSDF_DIFFUSE_ID;
        sd.runtime_flag |= SR_BSDF | SR_BSDF_HAS_EVAL;
    }
}

pub fn bsdf_diffuse_eval(sc: &ShaderClosure, _wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    let N = sc.N;

    let cosNO = fmaxf(dot(N, wo), 0.0) * M_1_PI_F;
    *pdf = cosNO;
    make_spectrum(cosNO)
}

pub fn bsdf_diffuse_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    _wi: Float3,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let N = sc.N;

    // distribution over the hemisphere
    sample_cos_hemisphere(N, rand, wo, pdf);

    if dot(Ng, *wo) > 0.0 {
        *eval = make_spectrum(*pdf);
    } else {
        *pdf = 0.0;
        *eval = zero_spectrum();
    }
    LABEL_REFLECT | LABEL_DIFFUSE
}

/* TRANSLUCENT */

pub fn bsdf_translucent_setup(sd: &mut ShaderData, N: Float3, weight: Spectrum) {
    if let Some(bsdf) = bsdf_alloc(sd, weight) {
        sd.closure[bsdf].N = N;
        sd.closure[bsdf].type_ = CLOSURE_BSDF_TRANSLUCENT_ID;
        sd.runtime_flag |= SR_BSDF | SR_BSDF_HAS_EVAL | SR_BSDF_HAS_TRANSMISSION;
    }
}

pub fn bsdf_translucent_eval(sc: &ShaderClosure, _wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    let N = sc.N;

    let cosNO = fmaxf(-dot(N, wo), 0.0) * M_1_PI_F;
    *pdf = cosNO;
    make_spectrum(cosNO)
}

pub fn bsdf_translucent_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    _wi: Float3,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let N = sc.N;

    // we are viewing the surface from the right side - send a ray out with cosine
    // distribution over the hemisphere
    sample_cos_hemisphere(-N, rand, wo, pdf);
    if dot(Ng, *wo) < 0.0 {
        *eval = make_spectrum(*pdf);
    } else {
        *pdf = 0.0;
        *eval = zero_spectrum();
    }
    LABEL_TRANSMIT | LABEL_DIFFUSE
}
