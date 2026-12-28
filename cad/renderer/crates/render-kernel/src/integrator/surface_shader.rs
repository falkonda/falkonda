/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/surface_shader.h`.
//!
//! Closures are given as places in `sd.closure`. Left out: path guiding, with `surface_shader_bsdf_eval_pdfs` that only it
//! uses.

use render_math::*;

use crate::closure::bsdf::*;
use crate::closure::bsdf_microfacet::alpha_is_almost_specular;
use crate::closure::emissive::emissive_simple_eval;
use crate::film::light_passes::{bsdf_eval_accum, bsdf_eval_init, bsdf_eval_init_value};
use crate::globals::KernelGlobals;
use crate::integrator::state::IntegratorState;
use crate::integrator::state_util::IntegratorGenericState;
use crate::kernel_data_fetch;
use crate::svm::svm::svm_eval_nodes;
use crate::svm::types::*;
use crate::types::*;
use crate::util::colorspace::rgb_to_spectrum;

/// The closures in use.
#[inline(always)]
fn closures(sd: &ShaderData) -> &[ShaderClosure] {
    &sd.closure[..sd.num_closure as usize]
}

pub fn surface_shader_prepare_closures(
    kg: &KernelGlobals,
    state: &IntegratorState,
    sd: &mut ShaderData,
    path_visibility: PathRayVisibility,
) {
    let num_closure = sd.num_closure as usize;

    /* Filter out closures. */
    if kg.data.integrator.filter_closures != 0 {
        let filter_closures = kg.data.integrator.filter_closures;
        if (filter_closures & FILTER_CLOSURE_EMISSION) != 0 {
            sd.closure_emission_background = zero_spectrum();
        }

        if (path_visibility & PATH_RAY_VISIBILITY_CAMERA) != 0 {
            if (filter_closures & FILTER_CLOSURE_DIRECT_LIGHT) != 0 {
                sd.runtime_flag &= !SR_BSDF_HAS_EVAL;
            }
            let mut has_bsdf_closure = false;
            for sc in &mut sd.closure[..num_closure] {
                let filter_diffuse = (filter_closures & FILTER_CLOSURE_DIFFUSE) != 0;
                let filter_glossy = (filter_closures & FILTER_CLOSURE_GLOSSY) != 0;
                let filter_transmission = (filter_closures & FILTER_CLOSURE_TRANSMISSION) != 0;
                let filter_glass = filter_glossy && filter_transmission;
                if (CLOSURE_IS_BSDF_DIFFUSE(sc.type_) && filter_diffuse)
                    || (CLOSURE_IS_BSDF_GLOSSY(sc.type_) && filter_glossy)
                    || (CLOSURE_IS_BSDF_TRANSMISSION(sc.type_) && filter_transmission)
                    || (CLOSURE_IS_GLASS(sc.type_) && filter_glass)
                {
                    sc.type_ = CLOSURE_NONE_ID;
                    sc.sample_weight = 0.0;
                } else if CLOSURE_IS_BSDF_TRANSPARENT(sc.type_)
                    && (filter_closures & FILTER_CLOSURE_TRANSPARENT) != 0
                {
                    sc.type_ = CLOSURE_HOLDOUT_ID;
                    sc.sample_weight = 0.0;
                    sd.runtime_flag |= SR_HOLDOUT;
                } else if CLOSURE_IS_BSDF(sc.type_) {
                    has_bsdf_closure = true;
                }
            }
            if !has_bsdf_closure {
                sd.runtime_flag &= !SR_BSDF;
            }
        }
    }

    /* Filter glossy.
     *
     * Blurring of bsdf after bounces, for rays that have a small likelihood
     * of following this particular path (diffuse, rough glossy) */
    if kg.data.integrator.filter_glossy != FLT_MAX && (state.path.mnee & PATH_MNEE_VALID) == 0 {
        let blur_pdf = kg.data.integrator.filter_glossy * state.path.min_ray_pdf;

        if blur_pdf < 1.0 {
            let blur_roughness = sqrtf(1.0 - blur_pdf) * 0.5;

            for sc in &mut sd.closure[..num_closure] {
                if CLOSURE_IS_BSDF(sc.type_) {
                    bsdf_blur(sc, blur_roughness);
                }
            }

            /* NOTE: this is a sufficient condition. If `blur_roughness < THRESH < original_roughness`
             * then the flag was already set. */
            if !alpha_is_almost_specular(blur_roughness, blur_roughness) {
                sd.runtime_flag |= SR_BSDF_HAS_EVAL;
            }
        }
    }
}

/* BSDF */

#[inline(always)]
pub fn _surface_shader_exclude(type_: ClosureType, light_shader_flags: u32) -> bool {
    if (light_shader_flags & SHADER_EXCLUDE_ANY as u32) == 0 {
        return false;
    }
    if (light_shader_flags & SHADER_EXCLUDE_DIFFUSE as u32) != 0 && CLOSURE_IS_BSDF_DIFFUSE(type_) {
        return true;
    }
    if (light_shader_flags & SHADER_EXCLUDE_GLOSSY as u32) != 0 && CLOSURE_IS_BSDF_GLOSSY(type_) {
        return true;
    }
    if (light_shader_flags & SHADER_EXCLUDE_TRANSMIT as u32) != 0 && CLOSURE_IS_BSDF_TRANSMISSION(type_) {
        return true;
    }
    /* Glass closures are both glossy and transmissive, so only exclude them if both are filtered. */
    let exclude_glass = (SHADER_EXCLUDE_TRANSMIT | SHADER_EXCLUDE_GLOSSY) as u32;
    (light_shader_flags & exclude_glass) == exclude_glass && CLOSURE_IS_GLASS(type_)
}

/// `skip_sc` is the place of the closure that is already in the sums.
#[inline]
fn _surface_shader_bsdf_eval_mis(
    kg: &KernelGlobals,
    sd: &ShaderData,
    wo: Float3,
    skip_sc: Option<usize>,
    result_eval: &mut BsdfEval,
    mut sum_pdf: f32,
    mut sum_sample_weight: f32,
    light_shader_flags: u32,
    mut sum_pdf_roughness_squared: f32,
    r_avg_roughness_squared: &mut f32,
) -> f32 {
    /* This is the veach one-sample model with balance heuristic,
     * some PDF factors drop out when using balance heuristic weighting. */
    for (i, sc) in closures(sd).iter().enumerate() {
        if Some(i) == skip_sc {
            continue;
        }

        if CLOSURE_IS_BSDF_OR_BSSRDF(sc.type_) {
            if CLOSURE_IS_BSDF(sc.type_) {
                let mut bsdf_pdf = 0.0;
                let eval = bsdf_eval(kg, sd, sc, wo, &mut bsdf_pdf);

                if bsdf_pdf != 0.0 {
                    if !_surface_shader_exclude(sc.type_, light_shader_flags) {
                        bsdf_eval_accum(result_eval, sc, wo, eval * sc.weight);
                    }

                    let weight = bsdf_pdf * sc.sample_weight;
                    sum_pdf += weight;

                    /* See #bsdf_widen_dD for the motivation for this weighted average roughness. */
                    sum_pdf_roughness_squared += weight * bsdf_get_specular_roughness_squared(sc);
                }
            }

            sum_sample_weight += sc.sample_weight;
        }
    }

    *r_avg_roughness_squared = if sum_pdf > 0.0 { sum_pdf_roughness_squared / sum_pdf } else { 0.0 };

    if sum_sample_weight > 0.0 { sum_pdf / sum_sample_weight } else { 0.0 }
}

/// Returns the pdf. The original's parameter `state` is for path guiding only.
pub fn surface_shader_bsdf_eval(
    kg: &KernelGlobals,
    sd: &ShaderData,
    wo: Float3,
    bsdf_eval: &mut BsdfEval,
    light_shader_flags: u32,
    r_avg_roughness_squared: &mut f32,
) -> f32 {
    bsdf_eval_init_value(bsdf_eval, zero_spectrum());

    let mut pdf = _surface_shader_bsdf_eval_mis(
        kg,
        sd,
        wo,
        None,
        bsdf_eval,
        0.0,
        0.0,
        light_shader_flags,
        0.0,
        r_avg_roughness_squared,
    );

    /* If the light does not use MIS, then it is only sampled via NEE, so the probability of hitting
     * the light using BSDF sampling is zero. */
    if (light_shader_flags & SHADER_USE_MIS as u32) == 0 {
        pdf = 0.0;
    }

    pdf
}

/// Randomly sample a BSSRDF or BSDF proportional to ShaderClosure.sample_weight. Returns its place in `sd.closure`.
#[inline]
pub fn surface_shader_bsdf_bssrdf_pick(sd: &ShaderData, rand_bsdf: &mut Float3) -> usize {
    let mut sampled = 0;

    if sd.num_closure > 1 {
        /* Pick a BSDF or based on sample weights. */
        let mut sum = 0.0;

        for sc in closures(sd) {
            if CLOSURE_IS_BSDF_OR_BSSRDF(sc.type_) {
                sum += sc.sample_weight;
            }
        }

        let r = rand_bsdf.z * sum;
        let mut partial_sum = 0.0;

        for (i, sc) in closures(sd).iter().enumerate() {
            if CLOSURE_IS_BSDF_OR_BSSRDF(sc.type_) {
                let next_sum = partial_sum + sc.sample_weight;

                if r < next_sum {
                    sampled = i;

                    /* Rescale to reuse for direction sample, to better preserve stratification. */
                    rand_bsdf.z = (r - partial_sum) / sc.sample_weight;
                    break;
                }

                partial_sum = next_sum;
            }
        }
    }

    sampled
}

/// Return weight for picked BSSRDF.
#[inline]
pub fn surface_shader_bssrdf_sample_weight(sd: &ShaderData, bssrdf_sc: &ShaderClosure) -> Spectrum {
    let mut weight = bssrdf_sc.weight;

    if sd.num_closure > 1 {
        let mut sum = 0.0;
        for sc in closures(sd) {
            if CLOSURE_IS_BSDF_OR_BSSRDF(sc.type_) {
                sum += sc.sample_weight;
            }
        }
        weight *= sum / bssrdf_sc.sample_weight;
    }

    weight
}

/// Sample direction for picked BSDF, and return evaluation and pdf for all
/// BSDFs combined using MIS. `sc` is the place of the picked closure, returns a `ClosureLabel`.
pub fn surface_shader_bsdf_sample_closure(
    kg: &KernelGlobals,
    sd: &ShaderData,
    sc: usize,
    rand_bsdf: Float3,
    bsdf_eval: &mut BsdfEval,
    wo: &mut Float3,
    pdf: &mut f32,
    sampled_roughness: &mut Float2,
    eta: &mut f32,
    r_avg_roughness_squared: &mut f32,
) -> i32 {
    let skip_sc = Some(sc);
    let sc = &sd.closure[sc];

    /* BSSRDF should already have been handled elsewhere. */
    debug_assert!(CLOSURE_IS_BSDF(sc.type_));

    let mut eval = zero_spectrum();

    *pdf = 0.0;
    let label = bsdf_sample(kg, sd, sc, rand_bsdf, &mut eval, wo, pdf, sampled_roughness, eta);

    if *pdf != 0.0 {
        bsdf_eval_init(bsdf_eval, sc, *wo, eval * sc.weight);

        let sweight = sc.sample_weight;
        let roughness_squared = bsdf_get_specular_roughness_squared(sc);

        if sd.num_closure > 1 {
            let weight = *pdf * sweight;
            *pdf = _surface_shader_bsdf_eval_mis(
                kg,
                sd,
                *wo,
                skip_sc,
                bsdf_eval,
                weight,
                sweight,
                0,
                weight * roughness_squared,
                r_avg_roughness_squared,
            );
        } else {
            *r_avg_roughness_squared = roughness_squared;
        }
    } else {
        bsdf_eval_init_value(bsdf_eval, zero_spectrum());
        *r_avg_roughness_squared = 0.0;
    }

    label
}

pub fn surface_shader_average_roughness(sd: &ShaderData) -> f32 {
    let mut roughness = 0.0;
    let mut sum_weight = 0.0;

    for sc in closures(sd) {
        if CLOSURE_IS_BSDF(sc.type_) {
            /* `sqrt()` once to undo the squaring from multiplying roughness on the
             * two axes, and once for the squared roughness convention. */
            let value = bsdf_get_roughness_pass_squared(sc);
            if value >= 0.0 {
                let weight = fabsf(average(sc.weight));
                roughness += weight * sqrtf(sqrtf(value));
                sum_weight += weight;
            }
        }
    }

    if sum_weight > 0.0 { roughness / sum_weight } else { 1.0 }
}

pub fn surface_shader_transparency(sd: &ShaderData) -> Spectrum {
    if (sd.shader_flag & SD_HAS_ONLY_VOLUME) != 0 {
        return one_spectrum();
    }
    if (sd.runtime_flag & (SR_TRANSPARENT | SR_RAY_PORTAL)) != 0 {
        return sd.closure_transparent_extinction;
    }
    zero_spectrum()
}

pub fn surface_shader_alpha(sd: &ShaderData) -> Spectrum {
    let alpha = one_spectrum() - surface_shader_transparency(sd);

    saturate(alpha)
}

pub fn surface_shader_diffuse(kg: &KernelGlobals, sd: &ShaderData) -> Spectrum {
    let mut eval = zero_spectrum();

    for sc in closures(sd) {
        if CLOSURE_IS_BSDF_DIFFUSE(sc.type_) || CLOSURE_IS_BSSRDF(sc.type_) {
            eval += closure_albedo(kg, sd, sc, true, true);
        }
    }

    eval
}

pub fn surface_shader_glossy(kg: &KernelGlobals, sd: &ShaderData) -> Spectrum {
    let mut eval = zero_spectrum();

    for sc in closures(sd) {
        if CLOSURE_IS_BSDF_GLOSSY(sc.type_) || CLOSURE_IS_GLASS(sc.type_) {
            eval += closure_albedo(kg, sd, sc, true, false);
        }
    }

    eval
}

pub fn surface_shader_transmission(kg: &KernelGlobals, sd: &ShaderData) -> Spectrum {
    let mut eval = zero_spectrum();

    for sc in closures(sd) {
        if CLOSURE_IS_BSDF_TRANSMISSION(sc.type_) || CLOSURE_IS_GLASS(sc.type_) {
            eval += closure_albedo(kg, sd, sc, false, true);
        }
    }

    eval
}

pub fn surface_shader_average_normal(sd: &ShaderData) -> Float3 {
    let mut N = zero_float3();

    for sc in closures(sd) {
        if CLOSURE_IS_BSDF_OR_BSSRDF(sc.type_) {
            N += sc.N * fabsf(average(sc.weight));
        }
    }

    if is_zero(N) { sd.N } else { normalize(N) }
}

pub fn surface_shader_ao(sd: &ShaderData, ao_factor: f32, N_: &mut Float3) -> Spectrum {
    let mut eval = zero_spectrum();
    let mut N = zero_float3();

    for sc in closures(sd) {
        if CLOSURE_IS_BSDF_DIFFUSE(sc.type_) {
            eval += sc.weight * ao_factor;
            N += sc.N * fabsf(average(sc.weight));
        }
    }

    *N_ = if is_zero(N) { sd.N } else { normalize(N) };
    eval
}

pub fn surface_shader_bssrdf_normal(sd: &ShaderData) -> Float3 {
    let mut N = zero_float3();

    for sc in closures(sd) {
        if CLOSURE_IS_BSSRDF(sc.type_) {
            let avg_weight = fabsf(average(sc.weight));

            N += sc.N * avg_weight;
        }
    }

    if is_zero(N) { sd.N } else { normalize(N) }
}

/// Constant emission optimization
pub fn surface_shader_constant_emission(kg: &KernelGlobals, shader: i32, eval: &mut Spectrum) -> bool {
    let shader_index = shader & SHADER_MASK;
    let kernel_shader = &kernel_data_fetch!(kg, shaders, shader_index);
    let shader_flag = kernel_shader.flags;

    if (shader_flag & SD_HAS_CONSTANT_EMISSION) != 0 {
        let emission_rgb = make_float3(
            kernel_shader.constant_emission[0],
            kernel_shader.constant_emission[1],
            kernel_shader.constant_emission[2],
        );
        *eval = rgb_to_spectrum(emission_rgb);

        return true;
    }

    false
}

/* Background */

pub fn surface_shader_background(sd: &ShaderData) -> Spectrum {
    if (sd.runtime_flag & SR_EMISSION) != 0 {
        return sd.closure_emission_background;
    }
    zero_spectrum()
}

/* Emission */

pub fn surface_shader_emission(sd: &ShaderData) -> Spectrum {
    if (sd.runtime_flag & SR_EMISSION) != 0 {
        return emissive_simple_eval(sd.Ng, sd.wi) * sd.closure_emission_background;
    }
    zero_spectrum()
}

/* Holdout */

pub fn surface_shader_apply_holdout(sd: &mut ShaderData) -> Spectrum {
    let mut weight = zero_spectrum();

    /* For objects marked as holdout, preserve transparency and remove all other
     * closures, replacing them with a holdout weight. */
    if (sd.object_flag & SD_OBJECT_HOLDOUT_MASK) != 0 {
        if (sd.runtime_flag & SR_TRANSPARENT) != 0 && (sd.shader_flag & SD_HAS_ONLY_VOLUME) == 0 {
            weight = one_spectrum() - sd.closure_transparent_extinction;

            let num_closure = sd.num_closure as usize;
            for sc in &mut sd.closure[..num_closure] {
                if !CLOSURE_IS_BSDF_TRANSPARENT(sc.type_) {
                    sc.type_ = NBUILTIN_CLOSURES;
                }
            }

            sd.runtime_flag &= !SR_CLOSURE_FLAG | SR_TRANSPARENT | SR_BSDF;
        } else {
            weight = one_spectrum();
        }
    } else {
        for sc in closures(sd) {
            if CLOSURE_IS_HOLDOUT(sc.type_) {
                weight += sc.weight;
            }
        }
    }

    weight
}

/// Surface Evaluation. `use_caustics_storage` is false where the original leaves it out.
pub fn surface_shader_eval<const NODE_FEATURE_MASK: u64, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    sd: &mut ShaderData,
    buffer: &mut [f32],
    path_visibility: PathRayVisibility,
    path_flag: u32,
    use_caustics_storage: bool,
) {
    /* Initialize additional RNG for BSDFs and image textures. */
    sd.lcg_state = state.integrator_state_lcg_init(0xb4bc3953);

    /* If path is being terminated, we are tracing a shadow ray or evaluating
     * emission, then we don't need to store closures. The emission and shadow
     * shader data also do not have a closure array to save GPU memory. */
    let max_closures = if (path_visibility & PATH_RAY_VISIBILITY_SHADOW) != 0
        || (path_flag & (PATH_RAY_TERMINATE | PATH_RAY_EMISSION)) != 0
    {
        0
    } else if use_caustics_storage {
        CAUSTICS_MAX_CLOSURE as i32
    } else {
        kg.data.max_closures as i32
    };

    sd.num_closure = 0;
    sd.num_closure_left = max_closures;
    sd.closure_transparent_extinction = zero_spectrum();

    svm_eval_nodes::<NODE_FEATURE_MASK, SHADER_TYPE_SURFACE, State>(
        kg,
        state,
        sd,
        buffer,
        path_visibility,
        path_flag,
    );
}
