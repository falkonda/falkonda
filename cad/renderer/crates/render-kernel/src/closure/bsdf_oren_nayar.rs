/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_oren_nayar.h`.

//!
//! NOTE: This implements the improved Oren-Nayar model by Yasuhiro Fujii
//! (<https://mimosa-pudica.net/improved-oren-nayar.html>), plus an
//! energy-preserving multi-scattering term based on the OpenPBR specification
//! (<https://academysoftwarefoundation.github.io/OpenPBR>).

use render_math::*;

use crate::closure::alloc::bsdf_alloc;
use crate::closure::bsdf_diffuse::{bsdf_diffuse_setup, bsdf_translucent_setup};
use crate::closure::closure_struct;
use crate::sample::mapping::sample_cos_hemisphere;
use crate::svm::types::{CLOSURE_BSDF_OREN_NAYAR_ID, CLOSURE_BSDF_ROUGH_TRANSLUCENT_ID};
use crate::types::*;

closure_struct! {
    ;
    pub struct OrenNayarParam {
        pub roughness: f32,
        pub a: f32,
        pub b: f32,
        pub multiscatter_term: Spectrum,
    }
}

closure_struct! {
    ClosureData;
    pub struct OrenNayarBsdf {
        pub param: OrenNayarParam,
    }
}

/// Above certain roughness threshold we switch to Oren Nayar model.
#[inline(always)]
pub fn diffuse_roughness_is_almost_zero(alpha: f32) -> bool {
    alpha < 1e-5
}

#[inline(always)]
pub fn bsdf_oren_nayar_G(cosTheta: f32) -> f32 {
    if cosTheta < 1e-6 {
        /* The tan(theta) term starts to act up at low cosTheta, so fall back to Taylor expansion. */
        return (M_PI_2_F - 2.0 / 3.0) - cosTheta;
    }
    let sinTheta = sin_from_cos(cosTheta);
    let theta = safe_acosf(cosTheta);
    sinTheta * (theta - 2.0 / 3.0 - sinTheta * cosTheta)
        + 2.0 / 3.0 * (sinTheta / cosTheta) * (1.0 - sqr(sinTheta) * sinTheta)
}

pub fn bsdf_oren_nayar_get_intensity(bsdf: &OrenNayarBsdf, n: Float3, v: Float3, l: Float3) -> Spectrum {
    let param = bsdf.param;
    let nl = max(dot(n, l), 0.0);
    if param.b <= 0.0 {
        return make_spectrum(nl * M_1_PI_F);
    }
    let nv = max(dot(n, v), 0.0);
    let mut t = dot(l, v) - nl * nv;

    if t > 0.0 {
        t /= max(nl, nv) + FLT_MIN;
    }

    let single_scatter = param.a + param.b * t;

    let El = param.a * M_PI_F + param.b * bsdf_oren_nayar_G(nl);
    let multi_scatter = param.multiscatter_term * (1.0 - El);

    nl * (make_spectrum(single_scatter) + multi_scatter)
}

#[inline(always)]
pub fn bsdf_oren_nayar_param(color: Spectrum, nv: f32, roughness: f32) -> OrenNayarParam {
    let sigma = saturatef(roughness);
    let a = 1.0 / (M_PI_F + sigma * (M_PI_2_F - 2.0 / 3.0));
    let b = sigma * a;

    /* Compute energy compensation term (except for (1.0f - El) factor since it depends on wo). */
    let albedo = saturate(color);
    let Eavg = a * M_PI_F + ((M_2PI_F - 5.6) / 3.0) * b;
    let Ems = M_1_PI_F * albedo * (Eavg / (1.0 - Eavg)) / (one_spectrum() - albedo * (1.0 - Eavg));
    let Ev = a * M_PI_F + b * bsdf_oren_nayar_G(max(nv, 0.0));

    OrenNayarParam { roughness, a, b, multiscatter_term: Ems * (1.0 - Ev) }
}

pub fn bsdf_oren_nayar_setup(sd: &mut ShaderData, N: Float3, weight: Spectrum, roughness: f32, color: Spectrum) {
    if let Some(bsdf) = bsdf_alloc(sd, weight) {
        let sc = &mut sd.closure[bsdf];
        sc.N = N;
        sc.type_ = CLOSURE_BSDF_OREN_NAYAR_ID;
        sc.set(&OrenNayarBsdf { param: bsdf_oren_nayar_param(color, dot(sc.N, sd.wi), roughness) });
        sd.runtime_flag |= SR_BSDF | SR_BSDF_HAS_EVAL;
    }
}

pub fn bsdf_oren_nayar_eval(sc: &ShaderClosure, wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    let bsdf: OrenNayarBsdf = sc.get();
    let cosNO = dot(sc.N, wo);
    if cosNO > 0.0 {
        *pdf = cosNO * M_1_PI_F;
        return bsdf_oren_nayar_get_intensity(&bsdf, sc.N, wi, wo);
    }
    *pdf = 0.0;
    zero_spectrum()
}

pub fn bsdf_oren_nayar_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut Float2,
    eta: &mut f32,
) -> i32 {
    let bsdf: OrenNayarBsdf = sc.get();

    sample_cos_hemisphere(sc.N, rand, wo, pdf);

    if dot(Ng, *wo) > 0.0 {
        *eval = bsdf_oren_nayar_get_intensity(&bsdf, sc.N, wi, *wo);
    } else {
        *pdf = 0.0;
        *eval = zero_spectrum();
    }

    *sampled_roughness = one_float2();
    *eta = 1.0;

    LABEL_REFLECT | LABEL_DIFFUSE
}

/* ---------------------------------------------------------------------------------------- */
/* Subsurface in thin-walled mode
 *
 * An infinitesimally thin sheet of dense scattering material, following OpenPBR spec
 * https://academysoftwarefoundation.github.io/OpenPBR/#model/thin-walledcase
 *
 * It is approximated by a diffuse lobe and a translucent lobe, the respective weights of both
 * lobes are given by subsurface anisotropy, with specifies the relative amount of backward and
 * forward scattering. */

pub fn bsdf_thin_subsurface_setup(
    sd: &mut ShaderData,
    N: Float3,
    weight: Spectrum,
    anisotropy: f32,
    roughness: f32,
    color: Spectrum,
) {
    let reflection_weight = saturatef(0.5 * (1.0 - anisotropy)) * weight;
    let transmission_weight = saturatef(0.5 * (1.0 + anisotropy)) * weight;
    if is_zero(reflection_weight) && is_zero(transmission_weight) {
        return;
    }

    if sd.num_closure_left == 0 {
        return;
    }

    if diffuse_roughness_is_almost_zero(roughness) {
        bsdf_diffuse_setup(sd, N, reflection_weight);
        bsdf_translucent_setup(sd, N, transmission_weight);
        return;
    }

    let param = bsdf_oren_nayar_param(color, dot(N, sd.wi), roughness);

    /* Reflection. */
    if let Some(bsdf) = bsdf_alloc(sd, reflection_weight) {
        let sc = &mut sd.closure[bsdf];
        sc.type_ = CLOSURE_BSDF_OREN_NAYAR_ID;
        sc.N = N;
        sc.set(&OrenNayarBsdf { param });
        sd.runtime_flag |= SR_BSDF | SR_BSDF_HAS_EVAL;
    }

    /* Transmission. */
    if let Some(bsdf) = bsdf_alloc(sd, transmission_weight) {
        let sc = &mut sd.closure[bsdf];
        sc.type_ = CLOSURE_BSDF_ROUGH_TRANSLUCENT_ID;
        sc.N = -N;
        sc.set(&OrenNayarBsdf { param });
        sd.runtime_flag |= SR_BSDF | SR_BSDF_HAS_EVAL | SR_BSDF_HAS_TRANSMISSION;
    }
}

pub fn bsdf_rough_translucent_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut Float2,
    eta: &mut f32,
) -> i32 {
    bsdf_oren_nayar_sample(sc, -Ng, reflect(wi, sc.N), rand, eval, wo, pdf, sampled_roughness, eta);
    LABEL_TRANSMIT | LABEL_DIFFUSE
}

pub fn bsdf_rough_translucent_eval(sc: &ShaderClosure, wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    bsdf_oren_nayar_eval(sc, reflect(wi, sc.N), wo, pdf)
}
