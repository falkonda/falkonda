/* SPDX-FileCopyrightText: 2009-2025 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2025 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_burley.h`.
//!
//! The original has this only when it is built with OSL, and only OSL shaders make this closure.

use render_math::*;

use crate::closure::bsdf_util::schlick_fresnel;
use crate::closure::closure_struct;
use crate::sample::mapping::sample_cos_hemisphere;
use crate::svm::types::CLOSURE_BSDF_BURLEY_ID;
use crate::types::*;

closure_struct! {
    ClosureData;
    pub struct BurleyBsdf {
        pub roughness: f32,
    }
}

pub fn bsdf_burley_get_intensity(roughness: f32, n: Float3, v: Float3, l: Float3) -> Spectrum {
    let NdotL = dot(n, l);
    let NdotV = dot(n, v);
    let fl = schlick_fresnel(NdotL);
    let fv = schlick_fresnel(NdotV);
    let LdotH = dot(l, normalize(l + v));
    let F90 = 0.5 + (2.0 * roughness * LdotH * LdotH);
    make_spectrum(M_1_PI_F * NdotL * mix(1.0f32, F90, fl) * mix(1.0f32, F90, fv))
}

pub fn bsdf_burley_setup(sc: &mut ShaderClosure, roughness: f32) -> i32 {
    sc.type_ = CLOSURE_BSDF_BURLEY_ID;
    sc.set(&BurleyBsdf { roughness: saturatef(roughness) });
    SR_BSDF | SR_BSDF_HAS_EVAL
}

pub fn bsdf_burley_eval(sc: &ShaderClosure, wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    let bsdf: BurleyBsdf = sc.get();

    let cosNO = dot(sc.N, wo);
    if cosNO > 0.0 {
        *pdf = cosNO * M_1_PI_F;
        return bsdf_burley_get_intensity(bsdf.roughness, sc.N, wi, wo);
    }
    *pdf = 0.0;
    zero_spectrum()
}

pub fn bsdf_burley_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let bsdf: BurleyBsdf = sc.get();
    let N = sc.N;

    // distribution over the hemisphere
    sample_cos_hemisphere(N, rand, wo, pdf);

    if dot(Ng, *wo) > 0.0 {
        *eval = bsdf_burley_get_intensity(bsdf.roughness, sc.N, wi, *wo);
    } else {
        *pdf = 0.0;
        *eval = zero_spectrum();
    }
    LABEL_REFLECT | LABEL_DIFFUSE
}
