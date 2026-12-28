/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_ashikhmin_velvet.h`.

use render_math::*;

use crate::closure::closure_struct;
use crate::sample::mapping::sample_uniform_hemisphere;
use crate::svm::types::CLOSURE_BSDF_ASHIKHMIN_VELVET_ID;
use crate::types::*;

closure_struct! {
    ClosureData;
    pub struct VelvetBsdf {
        pub sigma: f32,
        pub invsigma2: f32,
    }
}

pub fn bsdf_ashikhmin_velvet_setup(sc: &mut ShaderClosure) -> i32 {
    let mut bsdf: VelvetBsdf = sc.get();
    let sigma = fmaxf(bsdf.sigma, 0.01);
    bsdf.invsigma2 = 1.0 / (sigma * sigma);
    sc.set(&bsdf);

    sc.type_ = CLOSURE_BSDF_ASHIKHMIN_VELVET_ID;

    SR_BSDF | SR_BSDF_HAS_EVAL
}

pub fn bsdf_ashikhmin_velvet_eval(sc: &ShaderClosure, wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    let bsdf: VelvetBsdf = sc.get();
    let m_invsigma2 = bsdf.invsigma2;
    let N = sc.N;

    let cosNI = dot(N, wi);
    let cosNO = dot(N, wo);
    if !(cosNI > 0.0 && cosNO > 0.0) {
        *pdf = 0.0;
        return zero_spectrum();
    }

    let H = normalize(wi + wo);

    let cosNH = dot(N, H);
    let cosHI = fabsf(dot(wi, H));

    if !(fabsf(cosNH) < 1.0 - 1e-5 && cosHI > 1e-5) {
        *pdf = 0.0;
        return zero_spectrum();
    }
    let mut cosNHdivHI = cosNH / cosHI;
    cosNHdivHI = fmaxf(cosNHdivHI, 1e-5);

    let fac1 = 2.0 * fabsf(cosNHdivHI * cosNI);
    let fac2 = 2.0 * fabsf(cosNHdivHI * cosNO);

    let sinNH2 = 1.0 - cosNH * cosNH;
    let sinNH4 = sinNH2 * sinNH2;
    let cotangent2 = (cosNH * cosNH) / sinNH2;

    let D = expf(-cotangent2 * m_invsigma2) * m_invsigma2 * M_1_PI_F / sinNH4;
    let G = fminf(1.0, fminf(fac1, fac2)); // TODO of the original: derive G from D analytically

    let out = 0.25 * (D * G) / cosNI;

    *pdf = 0.5 * M_1_PI_F;
    make_spectrum(out)
}

pub fn bsdf_ashikhmin_velvet_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let bsdf: VelvetBsdf = sc.get();
    let m_invsigma2 = bsdf.invsigma2;
    let N = sc.N;

    // we are viewing the surface from above - send a ray out with uniform
    // distribution over the hemisphere
    sample_uniform_hemisphere(N, rand, wo, pdf);

    if !(dot(Ng, *wo) > 0.0) {
        *pdf = 0.0;
        *eval = zero_spectrum();
        return LABEL_NONE;
    }

    let H = normalize(wi + *wo);

    let cosNI = dot(N, wi);
    let cosNO = dot(N, *wo);
    let cosHI = fabsf(dot(wi, H));
    let cosNH = dot(N, H);

    if !(cosNI > 1e-5 && fabsf(cosNH) < 1.0 - 1e-5 && cosHI > 1e-5) {
        *pdf = 0.0;
        *eval = zero_spectrum();
        return LABEL_NONE;
    }

    let mut cosNHdivHI = cosNH / cosHI;
    cosNHdivHI = fmaxf(cosNHdivHI, 1e-5);

    let fac1 = 2.0 * fabsf(cosNHdivHI * cosNI);
    let fac2 = 2.0 * fabsf(cosNHdivHI * cosNO);

    let sinNH2 = 1.0 - cosNH * cosNH;
    let sinNH4 = sinNH2 * sinNH2;
    let cotangent2 = (cosNH * cosNH) / sinNH2;

    let D = expf(-cotangent2 * m_invsigma2) * m_invsigma2 * M_1_PI_F / sinNH4;
    let G = fminf(1.0, fminf(fac1, fac2)); // TODO of the original: derive G from D analytically

    let power = 0.25 * (D * G) / cosNI;

    *eval = make_spectrum(power);

    LABEL_REFLECT | LABEL_DIFFUSE
}
