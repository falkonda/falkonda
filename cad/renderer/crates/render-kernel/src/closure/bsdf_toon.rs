/* SPDX-FileCopyrightText: 2009-2010 Sony Pictures Imageworks Inc., et al. All Rights Reserved.
 * SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: BSD-3-Clause
 *
 * Adapted code from Open Shading Language.
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_toon.h`.

use render_math::*;

use crate::closure::closure_struct;
use crate::sample::mapping::sample_uniform_cone;
use crate::svm::types::{CLOSURE_BSDF_DIFFUSE_TOON_ID, CLOSURE_BSDF_GLOSSY_TOON_ID};
use crate::types::*;

closure_struct! {
    ClosureData;
    pub struct ToonBsdf {
        pub size: f32,
        pub smooth: f32,
    }
}

#[inline(always)]
fn bsdf_toon_setup_common(sc: &mut ShaderClosure) -> i32 {
    let mut bsdf: ToonBsdf = sc.get();
    bsdf.size = clamp(bsdf.size, 1e-5, 1.0) * M_PI_2_F;
    bsdf.smooth = saturatef(bsdf.smooth) * M_PI_2_F;
    sc.set(&bsdf);

    SR_BSDF | SR_BSDF_HAS_EVAL
}

/* DIFFUSE TOON */

pub fn bsdf_diffuse_toon_setup(sc: &mut ShaderClosure) -> i32 {
    sc.type_ = CLOSURE_BSDF_DIFFUSE_TOON_ID;
    bsdf_toon_setup_common(sc)
}

pub fn bsdf_toon_get_intensity(max_angle: f32, smooth: f32, angle: f32) -> f32 {
    if angle < max_angle {
        1.0
    } else if angle < (max_angle + smooth) && smooth != 0.0 {
        1.0 - (angle - max_angle) / smooth
    } else {
        0.0
    }
}

pub fn bsdf_toon_get_sample_angle(max_angle: f32, smooth: f32) -> f32 {
    fminf(max_angle + smooth, M_PI_2_F)
}

pub fn bsdf_diffuse_toon_eval(sc: &ShaderClosure, _wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    let bsdf: ToonBsdf = sc.get();
    let max_angle = bsdf.size;
    let smooth = bsdf.smooth;
    let cosNO = dot(sc.N, wo);

    if cosNO >= 0.0 {
        let angle = safe_acosf(fmaxf(cosNO, 0.0));
        let sample_angle = bsdf_toon_get_sample_angle(max_angle, smooth);

        if angle < sample_angle {
            let eval = bsdf_toon_get_intensity(max_angle, smooth, angle);
            *pdf = M_1_2PI_F / one_minus_cos(sample_angle);
            return make_spectrum(*pdf * eval);
        }
    }

    *pdf = 0.0;
    zero_spectrum()
}

pub fn bsdf_diffuse_toon_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    _wi: Float3,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let bsdf: ToonBsdf = sc.get();
    let max_angle = bsdf.size;
    let smooth = bsdf.smooth;
    let sample_angle = bsdf_toon_get_sample_angle(max_angle, smooth);

    let mut cosNO = 0.0;
    *wo = sample_uniform_cone(sc.N, one_minus_cos(sample_angle), rand, &mut cosNO, pdf);

    if dot(Ng, *wo) > 0.0 {
        let angle = acosf(cosNO);
        *eval = make_spectrum(*pdf * bsdf_toon_get_intensity(max_angle, smooth, angle));
        return LABEL_REFLECT | LABEL_DIFFUSE;
    }

    *pdf = 0.0;
    *eval = zero_spectrum();
    LABEL_NONE
}

/* GLOSSY TOON */

pub fn bsdf_glossy_toon_setup(sc: &mut ShaderClosure) -> i32 {
    sc.type_ = CLOSURE_BSDF_GLOSSY_TOON_ID;
    bsdf_toon_setup_common(sc)
}

pub fn bsdf_glossy_toon_eval(sc: &ShaderClosure, wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    let bsdf: ToonBsdf = sc.get();
    let max_angle = bsdf.size;
    let smooth = bsdf.smooth;
    let cosNI = dot(sc.N, wi);
    let cosNO = dot(sc.N, wo);

    if cosNI > 0.0 && cosNO > 0.0 {
        /* reflect the view vector */
        let R = (2.0 * cosNI) * sc.N - wi;
        let cosRO = dot(R, wo);

        let angle = safe_acosf(fmaxf(cosRO, 0.0));
        let sample_angle = bsdf_toon_get_sample_angle(max_angle, smooth);

        if angle < sample_angle {
            let eval = bsdf_toon_get_intensity(max_angle, smooth, angle);
            *pdf = M_1_2PI_F / one_minus_cos(sample_angle);
            return make_spectrum(*pdf * eval);
        }
    }
    *pdf = 0.0;
    zero_spectrum()
}

pub fn bsdf_glossy_toon_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
) -> i32 {
    let bsdf: ToonBsdf = sc.get();
    let max_angle = bsdf.size;
    let smooth = bsdf.smooth;
    let cosNI = dot(sc.N, wi);

    if cosNI > 0.0 {
        /* reflect the view vector */
        let R = (2.0 * cosNI) * sc.N - wi;

        let sample_angle = bsdf_toon_get_sample_angle(max_angle, smooth);

        let mut cosRO = 0.0;
        *wo = sample_uniform_cone(R, one_minus_cos(sample_angle), rand, &mut cosRO, pdf);

        /* make sure the direction we chose is still in the right hemisphere */
        if dot(Ng, *wo) > 0.0 && dot(sc.N, *wo) > 0.0 {
            let angle = acosf(cosRO);
            *eval = make_spectrum(*pdf * bsdf_toon_get_intensity(max_angle, smooth, angle));
            return LABEL_GLOSSY | LABEL_REFLECT;
        }
    }

    *pdf = 0.0;
    *eval = zero_spectrum();
    LABEL_NONE
}
