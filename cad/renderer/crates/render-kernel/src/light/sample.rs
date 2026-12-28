/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/sample.h`.

use render_math::*;

use crate::film::light_passes::*;
use crate::geom::motion_triangle::*;
use crate::geom::object::*;
use crate::geom::shader_data::*;
use crate::geom::triangle::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::surface_shader::*;
use crate::kernel_data_fetch;
use crate::light::area::*;
use crate::light::background::*;
use crate::light::common::*;
use crate::light::distribution::*;
use crate::light::light::*;
use crate::light::point::*;
use crate::light::spot::*;
use crate::light::tree::*;
use crate::light::triangle::*;
use crate::sample::mis::*;
use crate::types::*;
use crate::util::colorspace::*;
use crate::util::differential::*;

/// Evaluate constant factors for a direct light sample.
pub fn light_sample_shader_eval_nee_constant(
    kg: &KernelGlobals,
    shader_id: i32,
    prim: i32,
    is_light: bool,
    eval: &mut Spectrum,
) -> bool {
    *eval = one_spectrum();
    let is_constant = surface_shader_constant_emission(kg, shader_id, eval);

    if is_light {
        let klight = &kernel_data_fetch!(kg, lights, prim);
        *eval *= rgb_to_spectrum(make_float3(klight.strength[0], klight.strength[1], klight.strength[2]));
    }

    is_constant
}

/// Evaluate shader on light. Not supported for background and triangle lights, that happens
/// in shade_surface and shader_background.
///
/// The original's default for the mask is `KERNEL_FEATURE_NODE_MASK_SURFACE_LIGHT`.
#[inline(never)]
pub fn light_sample_shader_eval_forward<const NODE_FEATURE_MASK: u64>(
    kg: &KernelGlobals,
    state: &IntegratorState,
    light_id: i32,
    ray_P: Float3,
    ray_D: Float3,
    t: f32,
    r_eval: &mut Spectrum,
) -> ShaderEvalResult {
    let klight = &kernel_data_fetch!(kg, lights, light_id);

    /* setup shading at emitter */
    let mut eval = zero_spectrum();

    if !surface_shader_constant_emission(kg, klight.shader_id, &mut eval) {
        /* Setup shader data and call surface_shader_eval once, better
         * for GPU coherence and compile times. */
        let mut emission_sd = ShaderData::new();

        let time = state.ray.time;
        let P = if t == FLT_MAX { -ray_D } else { ray_P + ray_D * t };
        let mut Ng = zero_float3();
        let mut uv = zero_float2();
        light_normal_uv_from_position(kg, klight, P, ray_D, &mut Ng, &mut uv);

        shader_setup_from_sample(
            kg,
            &mut emission_sd,
            P,
            Ng,
            -ray_D,
            klight.shader_id,
            klight.object_id,
            light_id,
            uv.x,
            uv.y,
            t,
            time,
            false,
            true,
        );

        /* No proper path flag, we're evaluating this for all closures. that's
         * weak but we'd have to do multiple evaluations otherwise. */
        surface_shader_eval::<NODE_FEATURE_MASK, IntegratorState>(
            kg,
            state,
            &mut emission_sd,
            &mut [],
            PATH_RAY_VISIBILITY_NONE,
            PATH_RAY_EMISSION,
            false,
        );
        if (emission_sd.runtime_flag & SR_CACHE_MISS) != 0 {
            return SHADER_EVAL_CACHE_MISS;
        }

        /* Evaluate closures. */
        eval = surface_shader_emission(&emission_sd);
    }

    eval *= rgb_to_spectrum(make_float3(klight.strength[0], klight.strength[1], klight.strength[2]));

    *r_eval = eval;

    SHADER_EVAL_OK
}

/// Early path termination of shadow rays.
#[inline(always)]
pub fn light_sample_terminate_probability(kg: &KernelGlobals, eval: Spectrum) -> f32 {
    if kg.data.integrator.light_inv_rr_threshold > 0.0 {
        reduce_max(fabs(eval)) * kg.data.integrator.light_inv_rr_threshold
    } else {
        1.0
    }
}

/// `light_sample_terminate(kg, eval, rand_terminate)`
#[inline(always)]
pub fn light_sample_terminate(kg: &KernelGlobals, eval: &mut BsdfEval, rand_terminate: f32) -> bool {
    if bsdf_eval_is_zero(eval) {
        return true;
    }

    let probability = light_sample_terminate_probability(kg, bsdf_eval_sum(eval));
    if probability < 1.0 {
        if rand_terminate >= probability {
            return true;
        }
        bsdf_eval_mul(eval, 1.0 / probability);
    }

    false
}

/// `light_sample_terminate(kg, light_eval, bsdf_eval, rand_terminate)`
#[inline(always)]
pub fn light_sample_terminate_eval(
    kg: &KernelGlobals,
    light_eval: &mut Spectrum,
    bsdf_eval: f32,
    rand_terminate: f32,
) -> bool {
    /* Same logic as above, but where bsdf_eval is already part of the throughput so
     * we only need to modify the light eval while still taking into account bsdf eval
     * for the termination probability. */
    if is_zero(*light_eval) {
        return true;
    }

    let probability = light_sample_terminate_probability(kg, *light_eval * bsdf_eval);
    if probability < 1.0 {
        if rand_terminate >= probability {
            return true;
        }
        *light_eval /= probability;
    }

    false
}

/// This function should be used to compute a modified ray start position for
/// rays leaving from a surface. The algorithm slightly distorts flat surface
/// of a triangle. Surface is lifted by amount h along normal n in the incident
/// point.
#[inline(always)]
pub fn shadow_ray_smooth_surface_offset(kg: &KernelGlobals, sd: &ShaderData, Ng: Float3) -> Float3 {
    let mut V = [zero_float3(); 3];
    let mut N = [zero_float3(); 3];

    if sd.type_ == PRIMITIVE_MOTION_TRIANGLE {
        motion_triangle_vertices_and_normals(kg, sd, &mut V, &mut N);
    } else {
        debug_assert!(sd.type_ == PRIMITIVE_TRIANGLE);
        triangle_vertices_and_normals(kg, sd, &mut V, &mut N);
    }

    let u = 1.0 - sd.u - sd.v;
    let v = sd.u;
    let w = sd.v;
    let P = V[0] * u + V[1] * v + V[2] * w; /* Local space */
    let mut n = N[0] * u + N[1] * v + N[2] * w; /* We get away without normalization */

    if (sd.object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
        object_dir_transform(kg, sd, &mut n); /* Normal x scale, to world space */
    }

    /* Parabolic approximation */
    let a = dot(N[2] - N[0], V[0] - V[2]);
    let b = dot(N[2] - N[1], V[1] - V[2]);
    let c = dot(N[1] - N[0], V[1] - V[0]);
    let mut h = a * u * (u - 1.0) + (a + b + c) * u * v + b * v * (v - 1.0);

    /* Check flipped normals */
    if dot(n, Ng) > 0.0 {
        /* Local linear envelope */
        let mut h0 = max(max(dot(V[1] - V[0], N[0]), dot(V[2] - V[0], N[0])), 0.0);
        let mut h1 = max(max(dot(V[0] - V[1], N[1]), dot(V[2] - V[1], N[1])), 0.0);
        let mut h2 = max(max(dot(V[0] - V[2], N[2]), dot(V[1] - V[2], N[2])), 0.0);
        h0 = max(dot(V[0] - P, N[0]) + h0, 0.0);
        h1 = max(dot(V[1] - P, N[1]) + h1, 0.0);
        h2 = max(dot(V[2] - P, N[2]) + h2, 0.0);
        h = max(min(min(h0, h1), h2), h * 0.5);
    } else {
        let mut h0 = max(max(dot(V[0] - V[1], N[0]), dot(V[0] - V[2], N[0])), 0.0);
        let mut h1 = max(max(dot(V[1] - V[0], N[1]), dot(V[1] - V[2], N[1])), 0.0);
        let mut h2 = max(max(dot(V[2] - V[0], N[2]), dot(V[2] - V[1], N[2])), 0.0);
        h0 = max(dot(P - V[0], N[0]) + h0, 0.0);
        h1 = max(dot(P - V[1], N[1]) + h1, 0.0);
        h2 = max(dot(P - V[2], N[2]) + h2, 0.0);
        h = min(-min(min(h0, h1), h2), h * 0.5);
    }

    n * h
}

/// Ray offset to avoid shadow terminator artifact.
///
/// `r_skip_self`: whether the shadow ray must not hit the primitive it starts on.
#[inline(always)]
pub fn shadow_ray_offset(kg: &KernelGlobals, sd: &ShaderData, L: Float3, r_skip_self: &mut bool) -> Float3 {
    let mut P = sd.P;

    if (sd.type_ & PRIMITIVE_TRIANGLE) != 0 && (sd.shader & SHADER_SMOOTH_NORMAL) != 0 {
        let offset_cutoff = kernel_data_fetch!(kg, objects, sd.object).shadow_terminator_geometry_offset;
        /* Do ray offset (heavy stuff) only for close to be terminated triangles:
         * offset_cutoff = 0.1f means that 10-20% of rays will be affected. Also
         * make a smooth transition near the threshold. */
        if offset_cutoff > 0.0 {
            let mut NL = dot(sd.N, L);
            let transmit = NL < 0.0;
            if NL < 0.0 {
                NL = -NL;
            }

            let Ng = if transmit { -sd.Ng } else { sd.Ng };
            let NgL = dot(Ng, L);

            let offset_amount = if NL < offset_cutoff {
                clamp(2.0 - (NgL + NL) / offset_cutoff, 0.0, 1.0)
            } else {
                clamp(1.0 - NgL / offset_cutoff, 0.0, 1.0)
            };

            if offset_amount > 0.0 {
                P += shadow_ray_smooth_surface_offset(kg, sd, Ng) * offset_amount;

                /* Only skip self intersections if light direction and geometric normal point in the same
                 * direction, otherwise we're meant to hit this surface. */
                *r_skip_self = NgL > 0.0;
            }
        }
    }

    P
}

#[inline(always)]
pub fn shadow_ray_setup(sd: &ShaderData, ls: &LightSample, P: Float3, ray: &mut Ray, skip_self: bool) {
    /* Setup ray. */
    ray.P = P;
    ray.tmin = 0.0;

    if ls.t == FLT_MAX {
        /* Distant light. */
        ray.D = ls.D;
        ray.tmax = ls.t;
    } else {
        /* Other lights, avoid self-intersection. */
        ray.D = ls.P - P;
        ray.D = safe_normalize_len(ray.D, &mut ray.tmax);
    }

    if (ls.shader & SHADER_CAST_SHADOW) == 0 {
        /* Result in invalid shadow ray. */
        ray.tmin = ray.tmax;
    }

    ray.dP = differential_make_compact(sd.dP);
    ray.dD = differential_zero_compact();
    ray.time = sd.time;

    /* Fill in intersection surface and light details. */
    ray.self_.object = if skip_self { sd.object } else { OBJECT_NONE };
    ray.self_.prim = if skip_self { sd.prim } else { PRIM_NONE };
    ray.self_.light_object = ls.object;
    ray.self_.light_prim = ls.prim;
}

/// Create shadow ray towards light sample.
#[inline(always)]
pub fn light_sample_to_surface_shadow_ray(kg: &KernelGlobals, sd: &ShaderData, ls: &LightSample, ray: &mut Ray) {
    let mut skip_self = true;
    let P = shadow_ray_offset(kg, sd, ls.D, &mut skip_self);
    shadow_ray_setup(sd, ls, P, ray, skip_self);
}

/// Create shadow ray towards light sample.
#[inline(always)]
pub fn light_sample_to_volume_shadow_ray(sd: &ShaderData, ls: &LightSample, P: Float3, ray: &mut Ray) {
    shadow_ray_setup(sd, ls, P, ray, false);
}

/* Multiple importance sampling weights. */

#[inline(always)]
pub fn light_sample_mis_weight_forward(kg: &KernelGlobals, forward_pdf: f32, nee_pdf: f32) -> f32 {
    if kg.data.integrator.direct_light_sampling_type == DIRECT_LIGHT_SAMPLING_FORWARD {
        return 1.0;
    }
    if kg.data.integrator.direct_light_sampling_type == DIRECT_LIGHT_SAMPLING_NEE {
        return 0.0;
    }
    power_heuristic(forward_pdf, nee_pdf)
}

#[inline(always)]
pub fn light_sample_mis_weight_nee(kg: &KernelGlobals, nee_pdf: f32, forward_pdf: f32) -> f32 {
    if kg.data.integrator.direct_light_sampling_type == DIRECT_LIGHT_SAMPLING_FORWARD {
        /* Return 0.0f to only account for the contribution in forward path tracing, unless when the
         * light can not be forward sampled, in which case return 1.0f so it converges to the same
         * result. */
        return (forward_pdf == 0.0) as u32 as f32;
    }
    if kg.data.integrator.direct_light_sampling_type == DIRECT_LIGHT_SAMPLING_NEE {
        return 1.0;
    }
    power_heuristic(nee_pdf, forward_pdf)
}

/* Next event estimation sampling.
 *
 * Sample a position on a light in the scene, from a position on a surface or
 * from a volume segment.
 *
 * Uses either a flat distribution or light tree. */

#[inline(always)]
pub fn light_sample_from_volume_segment(
    kg: &KernelGlobals,
    rand: Float3,
    time: f32,
    P: Float3,
    D: Float3,
    t: f32,
    object_receiver: i32,
    bounce: i32,
    path_flag: u32,
    ls: &mut LightSample,
) -> bool {
    let runtime_flags = SR_BSDF_HAS_TRANSMISSION;

    if kg.data.integrator.use_light_tree != 0 {
        if !light_tree_sample::<true>(kg, rand.z, P, D, t, object_receiver, runtime_flags, ls) {
            return false;
        }
    } else if !light_distribution_sample(kg, rand.z, ls) {
        return false;
    }

    /* Sample position on the selected light. */
    light_sample_emitter::<true>(kg, rand, time, P, D, object_receiver, runtime_flags, bounce, path_flag, ls)
}

pub fn light_sample_from_position(
    kg: &KernelGlobals,
    rand: Float3,
    time: f32,
    P: Float3,
    N: Float3,
    object_receiver: i32,
    runtime_flags: i32,
    bounce: i32,
    path_flag: u32,
    ls: &mut LightSample,
) -> bool {
    /* Randomly select a light. */
    if kg.data.integrator.use_light_tree != 0 {
        if !light_tree_sample::<false>(kg, rand.z, P, N, 0.0, object_receiver, runtime_flags, ls) {
            return false;
        }
    } else if !light_distribution_sample(kg, rand.z, ls) {
        return false;
    }

    /* Sample position on the selected light. */
    light_sample_emitter::<false>(kg, rand, time, P, N, object_receiver, runtime_flags, bounce, path_flag, ls)
}

/// Update light sample with new shading point position for MNEE. The position on the light is fixed
/// except for directional light.
#[inline(always)]
pub fn light_sample_update(kg: &KernelGlobals, ls: &mut LightSample, P: Float3, N: Float3, path_flag: u32) {
    let klight = &kernel_data_fetch!(kg, lights, ls.prim);

    if ls.type_ == LIGHT_POINT {
        point_light_mnee_sample_update(klight, ls, P, N, path_flag);
    } else if ls.type_ == LIGHT_SPOT {
        spot_light_mnee_sample_update(kg, klight, ls, P, N, path_flag);
    } else if ls.type_ == LIGHT_AREA {
        area_light_mnee_sample_update(klight, ls, P);
    } else {
        /* Keep previous values. */
    }

    /* Re-apply already computed selection pdf. */
    ls.pdf *= ls.pdf_selection;
}

/* Forward sampling.
 *
 * Multiple importance sampling weights for hitting surface, light or background
 * through indirect light ray.
 *
 * The BSDF or phase pdf from the previous bounce was stored in mis_ray_pdf and
 * is used for balancing with the light sampling pdf. */

#[inline(always)]
pub fn light_sample_mis_weight_forward_surface(
    kg: &KernelGlobals,
    state: &IntegratorState,
    path_visibility: PathRayVisibility,
    path_flag: u32,
    sd: &ShaderData,
) -> f32 {
    let mut has_mis = (path_flag & PATH_RAY_MIS_SKIP) == 0
        && (sd.shader_flag & if (sd.runtime_flag & SR_BACKFACING) != 0 { SD_MIS_BACK } else { SD_MIS_FRONT }) != 0;

    /* `__HAIR__` is set in the original: curves have no light sampling. */
    has_mis &= (sd.type_ & PRIMITIVE_TRIANGLE) != 0;

    if !has_mis {
        return 1.0;
    }

    let bsdf_pdf = state.path.mis_ray_pdf;
    let t = sd.ray_length;
    let mut pdf = triangle_light_pdf(kg, sd, t);

    /* Light selection pdf. */
    if kg.data.integrator.use_light_tree != 0 {
        let ray_P: Float3 = state.ray.P.into();
        let dt = state.ray.previous_dt;
        let N: Float3 = state.path.mis_origin_n.into();

        let lookup_offset = kernel_data_fetch!(kg, object_lookup_offset, sd.object);
        let prim_offset = kernel_data_fetch!(kg, object_prim_offset, sd.object);
        let triangle = kernel_data_fetch!(
            kg,
            triangle_to_tree,
            (sd.prim as u32).wrapping_sub(prim_offset).wrapping_add(lookup_offset)
        );

        pdf *= light_tree_pdf(
            kg,
            ray_P,
            N,
            dt,
            path_visibility,
            path_flag,
            sd.object,
            triangle,
            light_link_receiver_forward(kg, state),
        );
    } else {
        /* Handled in triangle_light_pdf for efficiency. */
    }

    light_sample_mis_weight_forward(kg, bsdf_pdf, pdf)
}

#[inline(always)]
pub fn light_sample_mis_weight_forward_lamp(
    kg: &KernelGlobals,
    state: &IntegratorState,
    path_visibility: PathRayVisibility,
    path_flag: u32,
    object_id: i32,
    light_sample_pdf: f32,
    P: Float3,
) -> f32 {
    if (path_flag & PATH_RAY_MIS_SKIP) != 0 {
        return 1.0;
    }

    let mis_ray_pdf = state.path.mis_ray_pdf;
    let mut pdf = light_sample_pdf;

    /* Light selection pdf. */
    if kg.data.integrator.use_light_tree != 0 {
        let N: Float3 = state.path.mis_origin_n.into();
        let dt = state.ray.previous_dt;
        pdf *= light_tree_pdf(
            kg,
            P,
            N,
            dt,
            path_visibility,
            path_flag,
            0,
            kernel_data_fetch!(kg, light_to_tree, object_id),
            light_link_receiver_forward(kg, state),
        );
    } else {
        pdf *= light_distribution_pdf_lamp(kg);
    }

    light_sample_mis_weight_forward(kg, mis_ray_pdf, pdf)
}

#[inline(always)]
pub fn light_sample_mis_weight_forward_distant(
    kg: &KernelGlobals,
    state: &IntegratorState,
    path_visibility: PathRayVisibility,
    path_flag: u32,
    object_id: i32,
    light_sample_pdf: f32,
) -> f32 {
    let ray_P: Float3 = state.ray.P.into();
    light_sample_mis_weight_forward_lamp(kg, state, path_visibility, path_flag, object_id, light_sample_pdf, ray_P)
}

#[inline(always)]
pub fn light_sample_mis_weight_forward_background(
    kg: &KernelGlobals,
    state: &IntegratorState,
    path_visibility: PathRayVisibility,
    path_flag: u32,
) -> f32 {
    /* Check if background light exists or if we should skip PDF. */
    if kg.data.background.use_mis == 0 || (path_flag & PATH_RAY_MIS_SKIP) != 0 {
        return 1.0;
    }

    let ray_P: Float3 = state.ray.P.into();
    let ray_D: Float3 = state.ray.D.into();
    let mis_ray_pdf = state.path.mis_ray_pdf;

    let mut pdf = background_light_pdf(kg, ray_P, ray_D);

    /* Light selection pdf. */
    if kg.data.integrator.use_light_tree != 0 {
        let N: Float3 = state.path.mis_origin_n.into();
        let dt = state.ray.previous_dt;
        let light = kernel_data_fetch!(kg, light_to_tree, kg.data.background.object_index);
        pdf *= light_tree_pdf(
            kg,
            ray_P,
            N,
            dt,
            path_visibility,
            path_flag,
            0,
            light,
            light_link_receiver_forward(kg, state),
        );
    } else {
        pdf *= light_distribution_pdf_lamp(kg);
    }

    light_sample_mis_weight_forward(kg, mis_ray_pdf, pdf)
}
