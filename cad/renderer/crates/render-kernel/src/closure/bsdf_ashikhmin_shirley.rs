/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf_ashikhmin_shirley.h`.

//!
//! ASHIKHMIN SHIRLEY BSDF
//!
//! Implementation of
//! Michael Ashikhmin and Peter Shirley: "An Anisotropic Phong BRDF Model" (2000)
//!
//! The Fresnel factor is missing to get a separable bsdf (intensity*color), as is
//! the case with all other microfacet-based BSDF implementations in Cycles.
//!
//! Other than that, the implementation directly follows the paper.

use render_math::*;

use crate::closure::bsdf_microfacet::{MicrofacetBsdf, MicrofacetFresnel};
use crate::sample::mapping::make_orthonormals_tangent;
use crate::svm::types::CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID;
use crate::types::*;

/// The closure's data is a `MicrofacetBsdf`.
pub fn bsdf_ashikhmin_shirley_setup(sc: &mut ShaderClosure) -> i32 {
    let mut bsdf: MicrofacetBsdf = sc.get();
    bsdf.alpha_x = clamp(bsdf.alpha_x, 1e-4, 1.0);
    bsdf.alpha_y = clamp(bsdf.alpha_y, 1e-4, 1.0);

    bsdf.fresnel_type = MicrofacetFresnel::NONE;
    sc.set(&bsdf);
    sc.type_ = CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID;
    SR_BSDF | SR_BSDF_HAS_EVAL
}

pub fn bsdf_ashikhmin_shirley_blur(sc: &mut ShaderClosure, roughness: f32) {
    let mut bsdf: MicrofacetBsdf = sc.get();

    bsdf.alpha_x = fmaxf(roughness, bsdf.alpha_x);
    bsdf.alpha_y = fmaxf(roughness, bsdf.alpha_y);
    sc.set(&bsdf);
}

#[inline(always)]
fn bsdf_ashikhmin_shirley_roughness_to_exponent(roughness: f32) -> f32 {
    2.0 / (roughness * roughness) - 2.0
}

#[inline(always)]
pub fn bsdf_ashikhmin_shirley_eval(sc: &ShaderClosure, wi: Float3, wo: Float3, pdf: &mut f32) -> Spectrum {
    let bsdf: MicrofacetBsdf = sc.get();
    let N = sc.N;

    let mut NdotI = dot(N, wi);
    let mut NdotO = dot(N, wo);

    let out;

    if fmaxf(bsdf.alpha_x, bsdf.alpha_y) <= 1e-4 || (NdotI < 0.0) || (NdotO < 0.0) {
        *pdf = 0.0;
        return zero_spectrum();
    }

    NdotI = fmaxf(NdotI, 1e-6);
    NdotO = fmaxf(NdotO, 1e-6);
    let H = normalize(wi + wo);
    let HdotI = fmaxf(fabsf(dot(H, wi)), 1e-6);
    let HdotN = fmaxf(dot(H, N), 1e-6);

    /* pump from original paper
     * (first derivative disc., but cancels the HdotI in the pdf nicely) */
    let pump = 1.0 / fmaxf(1e-6, HdotI * fmaxf(NdotI, NdotO));

    let n_x = bsdf_ashikhmin_shirley_roughness_to_exponent(bsdf.alpha_x);
    let n_y = bsdf_ashikhmin_shirley_roughness_to_exponent(bsdf.alpha_y);

    if n_x == n_y {
        /* isotropic */
        let e = n_x;
        let lobe = powf(HdotN, e);
        let norm = (n_x + 1.0) / (8.0 * M_PI_F);

        out = NdotO * norm * lobe * pump;
        /* this is p_h / 4(H.I)  (conversion from `wh measure` to `wi measure`, eq. 8 in paper). */
        *pdf = norm * lobe / HdotI;
    } else {
        /* anisotropic */
        let mut X = zero_float3();
        let mut Y = zero_float3();
        make_orthonormals_tangent(N, bsdf.T, &mut X, &mut Y);

        let HdotX = dot(H, X);
        let HdotY = dot(H, Y);
        let lobe = if HdotN < 1.0 {
            let e = (n_x * HdotX * HdotX + n_y * HdotY * HdotY) / (1.0 - HdotN * HdotN);
            powf(HdotN, e)
        } else {
            1.0
        };
        let norm = sqrtf((n_x + 1.0) * (n_y + 1.0)) / (8.0 * M_PI_F);

        out = NdotO * norm * lobe * pump;
        *pdf = norm * lobe / HdotI;
    }

    make_spectrum(out)
}

#[inline(always)]
fn bsdf_ashikhmin_shirley_sample_first_quadrant(
    n_x: f32,
    n_y: f32,
    rand: Float2,
    phi: &mut f32,
    cos_theta: &mut f32,
) {
    *phi = atanf(sqrtf((n_x + 1.0) / (n_y + 1.0)) * tanf(M_PI_2_F * rand.x));
    let cos_phi = cosf(*phi);
    let sin_phi = sinf(*phi);
    *cos_theta = powf(rand.y, 1.0 / (n_x * cos_phi * cos_phi + n_y * sin_phi * sin_phi + 1.0));
}

pub fn bsdf_ashikhmin_shirley_sample(
    sc: &ShaderClosure,
    Ng: Float3,
    wi: Float3,
    mut rand: Float2,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut Float2,
) -> i32 {
    let bsdf: MicrofacetBsdf = sc.get();
    *sampled_roughness = make_float2(bsdf.alpha_x, bsdf.alpha_y);
    let N = sc.N;
    let mut label = LABEL_REFLECT | LABEL_GLOSSY;

    let NdotI = dot(N, wi);
    if !(NdotI > 0.0) {
        *pdf = 0.0;
        *eval = zero_spectrum();
        return LABEL_NONE;
    }

    let n_x = bsdf_ashikhmin_shirley_roughness_to_exponent(bsdf.alpha_x);
    let n_y = bsdf_ashikhmin_shirley_roughness_to_exponent(bsdf.alpha_y);

    /* get x,y basis on the surface for anisotropy */
    let mut X = zero_float3();
    let mut Y = zero_float3();

    if n_x == n_y {
        make_orthonormals(N, &mut X, &mut Y);
    } else {
        make_orthonormals_tangent(N, bsdf.T, &mut X, &mut Y);
    }

    /* sample spherical coords for h in tangent space */
    let mut phi = 0.0;
    let mut cos_theta = 0.0;
    if n_x == n_y {
        /* isotropic sampling */
        phi = M_2PI_F * rand.x;
        cos_theta = powf(rand.y, 1.0 / (n_x + 1.0));
    } else {
        /* anisotropic sampling */
        if rand.x < 0.25 {
            /* first quadrant */
            rand.x *= 4.0;
            bsdf_ashikhmin_shirley_sample_first_quadrant(n_x, n_y, rand, &mut phi, &mut cos_theta);
        } else if rand.x < 0.5 {
            /* second quadrant */
            rand.x = 4.0 * (0.5 - rand.x);
            bsdf_ashikhmin_shirley_sample_first_quadrant(n_x, n_y, rand, &mut phi, &mut cos_theta);
            phi = M_PI_F - phi;
        } else if rand.x < 0.75 {
            /* third quadrant */
            rand.x = 4.0 * (rand.x - 0.5);
            bsdf_ashikhmin_shirley_sample_first_quadrant(n_x, n_y, rand, &mut phi, &mut cos_theta);
            phi = M_PI_F + phi;
        } else {
            /* fourth quadrant */
            rand.x = 4.0 * (1.0 - rand.x);
            bsdf_ashikhmin_shirley_sample_first_quadrant(n_x, n_y, rand, &mut phi, &mut cos_theta);
            phi = 2.0 * M_PI_F - phi;
        }
    }

    /* get half vector in tangent space */
    let h = spherical_cos_to_direction(cos_theta, phi);

    /* half vector to world space */
    let mut H = to_global(h, X, Y, N);
    let HdotI = dot(H, wi);
    if HdotI < 0.0 {
        H = -H;
    }

    /* reflect wi on H to get wo */
    *wo = -wi + (2.0 * HdotI) * H;

    /* Check hemisphere. */
    if dot(Ng, *wo) < 0.0 {
        *pdf = 0.0;
        *eval = zero_spectrum();
        return LABEL_NONE;
    }

    if fmaxf(bsdf.alpha_x, bsdf.alpha_y) <= 1e-4 {
        /* Some high number for MIS. */
        *pdf = 1e6;
        *eval = make_spectrum(1e6);
        label = LABEL_REFLECT | LABEL_SINGULAR;
    } else {
        /* leave the rest to eval */
        *eval = bsdf_ashikhmin_shirley_eval(sc, wi, *wo, pdf);
    }

    label
}
