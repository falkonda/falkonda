/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/closure/bsdf.h`.
//!
//! `sc` is always `&sd.closure[i]`. The functions that sample or evaluate only read `sd`, so both borrows live side by
//! side; `bsdf_blur` changes a closure and gets it alone.
//!
//! Left out: hair, and the closures that only OSL makes (diffuse and phong ramp).

use render_math::*;

use crate::closure::bsdf_ashikhmin_shirley::*;
use crate::closure::bsdf_ashikhmin_velvet::*;
use crate::closure::bsdf_burley::*;
use crate::closure::bsdf_diffuse::*;
use crate::closure::bsdf_microfacet::*;
use crate::closure::bsdf_oren_nayar::*;
use crate::closure::bsdf_ray_portal::*;
use crate::closure::bsdf_sheen::*;
use crate::closure::bsdf_toon::*;
use crate::closure::bsdf_transparent::*;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::svm::types::*;
use crate::types::*;

/// Returns the square of the roughness of the closure if it has roughness,
/// 0 for singular closures and 1 otherwise.
#[inline(always)]
pub fn bsdf_get_specular_roughness_squared(sc: &ShaderClosure) -> f32 {
    if CLOSURE_IS_BSDF_SINGULAR(sc.type_) {
        return 0.0;
    }

    if CLOSURE_IS_BSDF_MICROFACET(sc.type_) {
        let bsdf: MicrofacetBsdf = sc.get();
        return bsdf.alpha_x * bsdf.alpha_y;
    }

    1.0
}

#[inline(always)]
pub fn bsdf_get_roughness_pass_squared(sc: &ShaderClosure) -> f32 {
    if sc.type_ == CLOSURE_BSDF_OREN_NAYAR_ID || sc.type_ == CLOSURE_BSDF_ROUGH_TRANSLUCENT_ID {
        let bsdf: OrenNayarBsdf = sc.get();
        return sqr(sqr(bsdf.param.roughness));
    }

    /* For the Principled BSDF, we want the Roughness pass to return the value that
     * was set in the node. However, this value doesn't affect all closures (e.g.
     * diffuse), so skip those that don't really have a concept of roughness. */
    if CLOSURE_IS_BSDF_DIFFUSE(sc.type_) {
        return -1.0;
    }

    bsdf_get_specular_roughness_squared(sc)
}

/// Widen the compact ray differential dD after a non-specular bounce so that
/// texture mip selection on subsequent hits reflects the BSDF lobe's angular
/// spread. This significantly save memory, and is needed to make image cache
/// memory usage scale with render tile size rather than overall resolution.
///
/// This must be done consistently between next event estimation and forward
/// sampling for both to converge to the same result for MIS. This is not just
/// a theoretical concern, but can otherwise lead to seams.
///
/// To achieve that, the sampled roughness is computed as a MIS weighted
/// average. This makes it so directions with high contribution from sharp
/// BSDFs have a lower roughness, as they will have a high MIS weight.
///
/// The amount of widening is scaled by Filter Glossy, which is the setting
/// to control how much caustics are blurred out. For accurate caustics
/// image texture lookups and bump ray differentials must be small enough
/// to capture detail at secondary bounces.
#[inline(always)]
pub fn bsdf_widen_dD(kg: &KernelGlobals, prev_dD: f32, avg_roughness_squared: f32) -> f32 {
    if !(avg_roughness_squared > 0.0) {
        return prev_dD;
    }

    let scale = kg.data.integrator.differential_widen_scale;
    max(prev_dD, scale * sqrtf(avg_roughness_squared))
}

/// An additional term to smooth illumination on grazing angles when using bump mapping
/// based on "A Microfacet-Based Shadowing Function to Solve the Bump Terminator Problem"
/// by Alejandro Conty Estevez, Pascal Lecocq, and Clifford Stein. It preserves detail
/// close to the shadow terminator, and doesn't "wash out" intermediate bumps using a
/// Cook-Torrance GGX function for shading.
#[inline(always)]
pub fn bump_shadowing_term(sd: &ShaderData, sc: &ShaderClosure, I: Float3, is_eval: bool) -> f32 {
    if isequal(sc.N, sd.N) {
        return 1.0;
    }

    /* Smoothing doesn't apply to curve geometry. */
    if (sd.type_ & PRIMITIVE_CURVE as i32) != 0 {
        return 1.0;
    }

    /* In order to avoid artifacts at the shadow terminator when using smooth normals,
     * the BSDF evaluation functions allow for light leaking through the actual geometry
     * and only checks that the directions are in the correct hemisphere w.r.t. the
     * shading normal.
     * However, when using bump/normal mapping, this can lead to light leaking not just
     * "around" the shadow terminator, but to the rear side of supposedly opaque geometry.
     * In order to detect this case, we can ensure that the direction is also valid w.r.t.
     * the smoothed (but non-bump-mapped) normal `sd->N` (or `Ns` for short below).
     *
     * `dot(Ns, I) * dot(Ns, N)` tells us if I and N are on the same side of the smoothed geometry.
     * If incoming(I) and normal(N) are on the same side we reject refractions, `dot(N, I) < 0`.
     * If they are on different sides we reject reflections, `dot(N, I) > 0`. */
    let cosNsI = dot(sd.N, I);
    let cosNsN = dot(sd.N, sc.N);
    let cosNI = dot(sc.N, I);
    let is_diffuse = CLOSURE_IS_BSDF_DIFFUSE(sc.type_);
    if cosNsI * cosNsN * cosNI < 0.0 && (is_eval || is_diffuse) {
        return 0.0;
    }

    /* The above test applies to all closures, but the softening only applies to diffuse ones. */
    if !is_diffuse {
        return 1.0;
    }

    /* When bump map correction is not used do skip the smoothing. */
    if (sd.shader_flag & SD_USE_BUMP_MAP_CORRECTION) == 0 {
        return 1.0;
    }

    /* Get absolute incoming and shader normal deviation from smoothed normal, then clamp. */
    let cos_i = fabsf(cosNsI);
    let cos_d = fabsf(cosNsN);
    if cos_d >= 1.0 || cos_i >= 1.0 {
        return 1.0;
    }
    if cos_i < 1e-6 {
        return 0.0;
    }

    /* Get GGX shading values for final smoothing. */
    let tan2_d = 1.0 / sqr(cos_d) - 1.0;
    let bump_alpha2 = saturatef(0.125 * tan2_d);

    /* Return smoothed value to avoid discontinuity at perpendicular angle. */
    bsdf_G1::<{ MicrofacetType::GGX }>(bump_alpha2, cos_i)
}

#[inline(always)]
pub fn shift_cos_in(mut cos_in: f32, frequency_multiplier: f32) -> f32 {
    /* Shadow terminator workaround, taken from Appleseed.
     * SPDX-License-Identifier: MIT
     * Copyright (c) 2019 Francois Beaune, The appleseedhq Organization */
    cos_in = min(cos_in, 1.0);

    let angle = fast_acosf(cos_in);
    max(cosf(angle * frequency_multiplier), 0.0) / cos_in
}

#[inline(always)]
pub fn bsdf_is_transmission(sc: &ShaderClosure, wo: Float3) -> bool {
    dot(sc.N, wo) < 0.0
}

/// Returns a `ClosureLabel`.
#[inline]
pub fn bsdf_sample(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    rand: Float3,
    eval: &mut Spectrum,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut Float2,
    eta: &mut f32,
) -> i32 {
    /* For curves use the smooth normal, particularly for ribbons the geometric
     * normal gives too much darkening otherwise. */
    *eval = zero_spectrum();
    *pdf = 0.0;
    let mut label;
    let Ng = if (sd.type_ & PRIMITIVE_CURVE as i32) != 0 { sc.N } else { sd.Ng };
    let rand_xy = Float2::from(rand);

    match sc.type_ {
        CLOSURE_BSDF_DIFFUSE_ID => {
            label = bsdf_diffuse_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf);
            *sampled_roughness = one_float2();
            *eta = 1.0;
        }
        CLOSURE_BSDF_OREN_NAYAR_ID => {
            label = bsdf_oren_nayar_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf, sampled_roughness, eta);
        }
        CLOSURE_BSDF_ROUGH_TRANSLUCENT_ID => {
            label = bsdf_rough_translucent_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf, sampled_roughness, eta);
        }
        CLOSURE_BSDF_BURLEY_ID => {
            label = bsdf_burley_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf);
            *sampled_roughness = one_float2();
            *eta = 1.0;
        }
        CLOSURE_BSDF_TRANSLUCENT_ID => {
            label = bsdf_translucent_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf);
            *sampled_roughness = one_float2();
            *eta = 1.0;
        }
        CLOSURE_BSDF_TRANSPARENT_ID => {
            label = bsdf_transparent_sample(sc, Ng, sd.wi, eval, wo, pdf);
            *sampled_roughness = zero_float2();
            *eta = 1.0;
        }
        CLOSURE_BSDF_RAY_PORTAL_ID => {
            /* ray portals are not handled by the BSDF code, we should never get here */
            debug_assert!(false);
            label = LABEL_NONE;
        }
        CLOSURE_BSDF_MICROFACET_GGX_ID
        | CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID => {
            label = bsdf_microfacet_ggx_sample(kg, sd, sc, Ng, sd.wi, rand, eval, wo, pdf, sampled_roughness, eta);
        }
        CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID => {
            label = bsdf_thin_glass_transmission_sample(
                kg,
                sd,
                sc,
                Ng,
                sd.wi,
                rand,
                eval,
                wo,
                pdf,
                sampled_roughness,
                eta,
            );
        }
        CLOSURE_BSDF_MICROFACET_BECKMANN_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID => {
            label =
                bsdf_microfacet_beckmann_sample(kg, sd, sc, Ng, sd.wi, rand, eval, wo, pdf, sampled_roughness, eta);
        }
        CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID => {
            label = bsdf_ashikhmin_shirley_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf, sampled_roughness);
            *eta = 1.0;
        }
        CLOSURE_BSDF_ASHIKHMIN_VELVET_ID => {
            label = bsdf_ashikhmin_velvet_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf);
            *sampled_roughness = one_float2();
            *eta = 1.0;
        }
        CLOSURE_BSDF_DIFFUSE_TOON_ID => {
            label = bsdf_diffuse_toon_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf);
            *sampled_roughness = one_float2();
            *eta = 1.0;
        }
        CLOSURE_BSDF_GLOSSY_TOON_ID => {
            label = bsdf_glossy_toon_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf);
            // double check if this is valid
            *sampled_roughness = one_float2();
            *eta = 1.0;
        }
        CLOSURE_BSDF_SHEEN_ID => {
            label = bsdf_sheen_sample(sc, Ng, sd.wi, rand_xy, eval, wo, pdf);
            *sampled_roughness = one_float2();
            *eta = 1.0;
        }
        _ => label = LABEL_NONE,
    }

    /* Test if BSDF sample should be treated as transparent for background. */
    if (label & LABEL_TRANSMIT) != 0 {
        let threshold_squared = kg.data.background.transparent_roughness_squared_threshold;

        if threshold_squared >= 0.0
            && (label & LABEL_DIFFUSE) == 0
            && bsdf_get_specular_roughness_squared(sc) <= threshold_squared
        {
            label |= LABEL_TRANSMIT_TRANSPARENT;
        }
    } else if label != LABEL_NONE {
        /* Shadow terminator offset. */
        let frequency_multiplier = kernel_data_fetch!(kg, objects, sd.object).shadow_terminator_shading_offset;
        if frequency_multiplier > 1.0 {
            let cosNO = dot(*wo, sc.N);
            *eval *= shift_cos_in(cosNO, frequency_multiplier);
        }
        *eval *= bump_shadowing_term(sd, sc, *wo, false);
    }

    label
}

#[inline]
pub fn bsdf_roughness_eta(sc: &ShaderClosure, wo: Float3, roughness: &mut Float2, eta: &mut f32) {
    match sc.type_ {
        CLOSURE_BSDF_TRANSPARENT_ID | CLOSURE_BSDF_RAY_PORTAL_ID => {
            *roughness = zero_float2();
            *eta = 1.0;
        }
        CLOSURE_BSDF_MICROFACET_GGX_ID
        | CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID
        | CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID => {
            let bsdf: MicrofacetBsdf = sc.get();
            *roughness = make_float2(bsdf.alpha_x, bsdf.alpha_y);
            *eta = if bsdf_is_transmission(sc, wo) { bsdf.ior } else { 1.0 };
        }
        CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID => {
            let bsdf: MicrofacetBsdf = sc.get();
            *roughness = make_float2(bsdf.alpha_x, bsdf.alpha_y);
            *eta = 1.0;
        }
        CLOSURE_BSDF_SHEEN_ID => {
            let alpha = sc.get::<SheenBsdf>().roughness;
            *roughness = make_float2(alpha, alpha);
            *eta = 1.0;
        }
        /* Diffuse, Oren-Nayar, Burley, translucent, velvet and toon, and whatever has no roughness. */
        _ => {
            *roughness = one_float2();
            *eta = 1.0;
        }
    }
}

#[inline]
pub fn bsdf_label(kg: &KernelGlobals, sc: &ShaderClosure, wo: Float3) -> i32 {
    /* For curves use the smooth normal, particularly for ribbons the geometric
     * normal gives too much darkening otherwise. */
    let mut label = match sc.type_ {
        CLOSURE_BSDF_DIFFUSE_ID
        | CLOSURE_BSSRDF_BURLEY_ID
        | CLOSURE_BSSRDF_RANDOM_WALK_ID
        | CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID
        | CLOSURE_BSSRDF_RANDOM_WALK_LEGACY_ID => LABEL_REFLECT | LABEL_DIFFUSE,
        CLOSURE_BSDF_OREN_NAYAR_ID | CLOSURE_BSDF_BURLEY_ID => LABEL_REFLECT | LABEL_DIFFUSE,
        CLOSURE_BSDF_TRANSLUCENT_ID | CLOSURE_BSDF_ROUGH_TRANSLUCENT_ID => LABEL_TRANSMIT | LABEL_DIFFUSE,
        CLOSURE_BSDF_TRANSPARENT_ID => LABEL_TRANSMIT | LABEL_TRANSPARENT,
        CLOSURE_BSDF_RAY_PORTAL_ID => LABEL_TRANSMIT | LABEL_RAY_PORTAL,
        CLOSURE_BSDF_MICROFACET_GGX_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_ID
        | CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID => {
            let bsdf: MicrofacetBsdf = sc.get();
            (if bsdf_is_transmission(sc, wo) { LABEL_TRANSMIT } else { LABEL_REFLECT })
                | (if bsdf_microfacet_eval_flag(&bsdf) != 0 { LABEL_GLOSSY } else { LABEL_SINGULAR })
        }
        CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID => LABEL_TRANSMIT | LABEL_GLOSSY,
        CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID => LABEL_REFLECT | LABEL_GLOSSY,
        CLOSURE_BSDF_ASHIKHMIN_VELVET_ID => LABEL_REFLECT | LABEL_DIFFUSE,
        CLOSURE_BSDF_DIFFUSE_TOON_ID => LABEL_REFLECT | LABEL_DIFFUSE,
        CLOSURE_BSDF_GLOSSY_TOON_ID => LABEL_REFLECT | LABEL_GLOSSY,
        CLOSURE_BSDF_SHEEN_ID => LABEL_REFLECT | LABEL_DIFFUSE,
        _ => LABEL_NONE,
    };

    /* Test if BSDF sample should be treated as transparent for background. */
    if (label & LABEL_TRANSMIT) != 0 {
        let threshold_squared = kg.data.background.transparent_roughness_squared_threshold;

        if threshold_squared >= 0.0 && bsdf_get_specular_roughness_squared(sc) <= threshold_squared {
            label |= LABEL_TRANSMIT_TRANSPARENT;
        }
    }
    label
}

pub fn bsdf_eval(kg: &KernelGlobals, sd: &ShaderData, sc: &ShaderClosure, wo: Float3, pdf: &mut f32) -> Spectrum {
    *pdf = 0.0;

    let bump_shadowing = bump_shadowing_term(sd, sc, wo, true);
    if bump_shadowing == 0.0 {
        return zero_spectrum();
    }

    let mut eval = match sc.type_ {
        CLOSURE_BSDF_DIFFUSE_ID => bsdf_diffuse_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_OREN_NAYAR_ID => bsdf_oren_nayar_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_ROUGH_TRANSLUCENT_ID => bsdf_rough_translucent_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_BURLEY_ID => bsdf_burley_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_TRANSLUCENT_ID => bsdf_translucent_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_TRANSPARENT_ID => bsdf_transparent_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_RAY_PORTAL_ID => bsdf_ray_portal_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_MICROFACET_GGX_ID
        | CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID => bsdf_microfacet_ggx_eval(kg, sd, sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID => bsdf_thin_glass_transmission_eval(kg, sd, sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_MICROFACET_BECKMANN_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID => bsdf_microfacet_beckmann_eval(kg, sd, sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID => bsdf_ashikhmin_shirley_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_ASHIKHMIN_VELVET_ID => bsdf_ashikhmin_velvet_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_DIFFUSE_TOON_ID => bsdf_diffuse_toon_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_GLOSSY_TOON_ID => bsdf_glossy_toon_eval(sc, sd.wi, wo, pdf),
        CLOSURE_BSDF_SHEEN_ID => bsdf_sheen_eval(sc, sd.wi, wo, pdf),
        _ => zero_spectrum(),
    };

    eval *= bump_shadowing;

    /* Shadow terminator offset. */
    let frequency_multiplier = kernel_data_fetch!(kg, objects, sd.object).shadow_terminator_shading_offset;
    if frequency_multiplier > 1.0 {
        let cosNO = dot(wo, sc.N);
        if cosNO >= 0.0 {
            eval *= shift_cos_in(cosNO, frequency_multiplier);
        }
    }

    eval
}

pub fn bsdf_blur(sc: &mut ShaderClosure, roughness: f32) {
    /* TODO: do we want to blur volume closures? */
    match sc.type_ {
        CLOSURE_BSDF_MICROFACET_GGX_ID
        | CLOSURE_BSDF_MICROFACET_GGX_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_GGX_GLASS_ID
        | CLOSURE_BSDF_THIN_GLASS_TRANSMISSION_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_REFRACTION_ID
        | CLOSURE_BSDF_MICROFACET_BECKMANN_GLASS_ID => {
            /* TODO: Recompute energy preservation after blur? */
            bsdf_microfacet_blur(sc, roughness);
        }
        CLOSURE_BSDF_ASHIKHMIN_SHIRLEY_ID => bsdf_ashikhmin_shirley_blur(sc, roughness),
        _ => {}
    }
}

#[inline(always)]
pub fn bsdf_albedo(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    reflection: bool,
    transmission: bool,
) -> Spectrum {
    /* Some closures include additional components such as Fresnel terms that cause their albedo to
     * be below 1. The point of this function is to return a best-effort estimation of their albedo,
     * meaning the amount of reflected/refracted light that would be expected when illuminated by a
     * uniform white background.
     * This is used for the denoising albedo pass and diffuse/glossy/transmission color passes.
     * NOTE: This should always match the sample_weight of the closure - as in, if there's an albedo
     * adjustment in here, the sample_weight should also be reduced accordingly.
     * TODO(lukas): Consider calling this function to determine the sample_weight? Would be a bit of
     * extra overhead though. */
    if CLOSURE_IS_BSDF_MICROFACET(sc.type_) {
        return bsdf_microfacet_estimate_albedo(kg, sd, sd.wi, sc, reflection, transmission);
    }
    one_spectrum()
}

#[inline(always)]
pub fn closure_albedo(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: &ShaderClosure,
    reflection: bool,
    transmission: bool,
) -> Spectrum {
    sc.weight * bsdf_albedo(kg, sd, sc, reflection, transmission)
}

/// Compute albedo used for layering this BSDF on top of another. The albedo is usually the
/// reflection albedo.
#[inline(always)]
pub fn closure_layer_albedo(kg: &KernelGlobals, sd: &ShaderData, sc: &ShaderClosure) -> Spectrum {
    /* Use `reduce_max()` to keep compatibility, need to check OSL and OpenPBR spec if we should
     * remove tint for some closures. */
    sc.weight * reduce_max(bsdf_albedo(kg, sd, sc, true, false))
}
