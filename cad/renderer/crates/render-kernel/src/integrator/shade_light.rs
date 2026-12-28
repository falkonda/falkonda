/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/shade_light.h`.

use render_math::*;

use crate::bvh::util::*;
use crate::features::*;
use crate::film::light_passes::*;
use crate::geom::object::*;
use crate::geom::shader_data::*;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::*;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::state_util::*;
use crate::integrator::surface_shader::*;
use crate::kernel_data_fetch;
use crate::light::background::*;
use crate::light::common::*;
use crate::light::light::*;
use crate::light::sample::*;
use crate::light::triangle::*;
use crate::types::*;

#[inline]
fn integrate_light_forward(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    render_buffer: &mut [f32],
) -> ShaderEvalResult {
    /* Setup light sample. */
    let mut isect = Intersection::default();
    integrator_state_read_isect(state, &mut isect);

    let ray_P: Float3 = state.ray.P.into();
    let ray_D: Float3 = state.ray.D.into();

    /* Advance ray to new start distance. */
    state.ray.tmin = intersection_t_offset(isect.t);

    let klight = &kernel_data_fetch!(kg, lights, isect.prim);
    let path_flag = state.path.flag;
    let N =
        if light_eval_from_intersection_uses_normal(klight) { state.path.mis_origin_n.into() } else { zero_float3() };

    let light_eval = light_eval_from_intersection(kg, &isect, ray_P, ray_D, N, path_flag);
    if light_eval.eval_fac == 0.0 {
        return SHADER_EVAL_EMPTY;
    }

    let path_visibility = state.path.visibility as PathRayVisibility;

    /* Use visibility flag to skip lights. */
    if !is_light_shader_visible_to_path(klight.shader_id, path_visibility, path_flag) {
        return SHADER_EVAL_EMPTY;
    }

    /* Evaluate light shader. */
    let mut shader_eval = zero_spectrum();
    let eval_result = light_sample_shader_eval_forward::<KERNEL_FEATURE_NODE_MASK_SURFACE_LIGHT>(
        kg,
        state,
        isect.prim,
        ray_P,
        ray_D,
        isect.t,
        &mut shader_eval,
    );
    if eval_result == SHADER_EVAL_CACHE_MISS {
        return SHADER_EVAL_CACHE_MISS;
    }
    let eval = shader_eval * light_eval.eval_fac;
    if is_zero(eval) {
        return SHADER_EVAL_EMPTY;
    }

    /* MIS weighting. */
    let mis_weight = light_sample_mis_weight_forward_lamp(
        kg,
        state,
        path_visibility,
        path_flag,
        isect.object,
        light_eval.pdf,
        ray_P,
    );

    /* Write to render buffer. */
    film_write_surface_emission(kg, state, eval, mis_weight, render_buffer, object_lightgroup(kg, klight.object_id));
    SHADER_EVAL_OK
}

/// Evaluate light shader at intersection in forward path tracing.
pub fn integrator_shade_light_forward(kg: &KernelGlobals, state: &mut IntegratorState, render_buffer: &mut [f32]) {
    let result = integrate_light_forward(kg, state, render_buffer);
    /* The processor loads images before it renders. */
    debug_assert!(result != SHADER_EVAL_CACHE_MISS);

    /* TODO of the original: we could get stuck in an infinite loop if there are precision issues
     * and the same light is hit again.
     *
     * As a workaround count this as a transparent bounce. It makes some sense
     * to interpret lights as transparent surfaces (and support making them opaque),
     * but this needs to be revisited. */
    let transparent_bounce = state.path.transparent_bounce as i32 + 1;
    state.path.transparent_bounce = transparent_bounce as u16;

    if transparent_bounce >= kg.data.integrator.transparent_max_bounce {
        integrator_path_terminate(kg, state, render_buffer, DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_FORWARD);
        return;
    }

    integrator_path_next(
        state,
        DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_FORWARD,
        DEVICE_KERNEL_INTEGRATOR_INTERSECT_CLOSEST,
    );
}

fn integrate_light_nee(kg: &KernelGlobals, state: &mut IntegratorShadowState) -> ShaderEvalResult {
    /* Read intersection and ray. */
    let ray_P: Float3 = state.shadow_ray.P.into();
    let ray_D: Float3 = state.shadow_ray.D.into();
    let ray_time = state.shadow_ray.time;

    let mut isect = Intersection::default();

    let is_shadow_linking = (state.shadow_path.flag & PATH_RAY_SHADOW_FOR_LIGHT_LINKING) != 0;

    if is_shadow_linking {
        /* Shadow linking stores the intersection in the shadow state,
         * so it can be used directly. This can be any type of primitive. */
        integrator_state_read_shadow_light_isect(state, &mut isect);
    } else {
        /* NEE sampling from shade_surface only does lights and triangles. Here we
         * have to recover the triangle UV from the ray, since the shadow state
         * isect is used by shadow ray intersection and we want to save memory. */
        isect.object = state.shadow_ray.self_light_object;
        isect.prim = state.shadow_ray.self_light_prim;
        isect.type_ = kernel_data_fetch!(kg, objects, isect.object).primitive_type;
        isect.t = state.shadow_ray.tmax;

        if (isect.type_ & PRIMITIVE_TRIANGLE) != 0 {
            /* Triangles. */
            let uv = triangle_light_uv(kg, isect.object, isect.prim, ray_time, ray_P, ray_D);
            isect.u = uv.x;
            isect.v = uv.y;
        } else {
            /* No NEE sampling for curves, points, etc. */
            debug_assert!(isect.type_ == PRIMITIVE_LAMP);
            isect.u = 0.0;
            isect.v = 0.0;
        }
    }

    debug_assert!(isect.object != OBJECT_NONE);
    debug_assert!(isect.prim != PRIM_NONE);

    let mut is_background = false;

    /* Setup shader data */
    let mut emission_sd = ShaderData::new();

    if isect.type_ == PRIMITIVE_LAMP {
        /* Lights. */
        let klight = &kernel_data_fetch!(kg, lights, isect.prim);
        let light_type: LightType = klight.type_;

        if light_type == LIGHT_BACKGROUND {
            /* Background light. */
            let ray_dD = background_light_clamp_dD(kg, state.shadow_ray.dD);
            shader_setup_from_background(kg, &mut emission_sd, ray_P, ray_D, ray_dD, ray_time);
            is_background = true;
        } else {
            /* Other light types.
             * Compute Ng and UV on demand so we don't have to store it in integrator state. */
            let P = if isect.t == FLT_MAX { -ray_D } else { ray_P + isect.t * ray_D };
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
                isect.object,
                isect.prim,
                uv.x,
                uv.y,
                isect.t,
                ray_time,
                false,
                true,
            );
        }
    } else {
        let ray = Ray {
            P: ray_P,
            D: ray_D,
            time: ray_time,
            dP: state.shadow_ray.dP,
            dD: state.shadow_ray.dD,
            ..Default::default()
        };

        shader_setup_from_ray(kg, &mut emission_sd, &ray, &isect);
    }

    /* Evaluate shader. */

    /* No proper path flag, we're evaluating this for all closures. that's
     * weak but we'd have to do multiple evaluations otherwise. */
    surface_shader_eval::<KERNEL_FEATURE_NODE_MASK_SURFACE_LIGHT, IntegratorShadowState>(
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

    /* Evaluate emission closures. */
    let mut eval =
        if is_background { surface_shader_background(&emission_sd) } else { surface_shader_emission(&emission_sd) };

    /* Probabilistic light termination.
     * Light threshold is only used without light tree. */
    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_TREE) == 0 {
        let mut rng_state = RNGState::default();
        path_state_rng_load(state, &mut rng_state);
        let rand_terminate = path_state_rng_light_termination(kg, &rng_state);
        let bsdf_eval_average = state.shadow_path.bsdf_eval_average;
        if light_sample_terminate_eval(kg, &mut eval, bsdf_eval_average, rand_terminate) {
            return SHADER_EVAL_EMPTY;
        }
    } else if is_zero(eval) {
        return SHADER_EVAL_EMPTY;
    }

    /* Update throughput. */
    state.shadow_path.throughput *= eval;

    SHADER_EVAL_OK
}

/// Evaluate light shader for next event estimation, after shade_surface and shade_volume and before
/// shadow ray intersection. Only when the light has non-constant emission.
pub fn integrator_shade_light_nee(kg: &KernelGlobals, state: &mut IntegratorShadowState, _render_buffer: &mut [f32]) {
    let result = integrate_light_nee(kg, state);
    /* The processor loads images before it renders. */
    debug_assert!(result != SHADER_EVAL_CACHE_MISS);

    if result == SHADER_EVAL_EMPTY {
        integrator_shadow_path_terminate(state, DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_NEE);
    } else {
        integrator_shadow_path_next(
            state,
            DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_NEE,
            DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW,
        );
    }
}
