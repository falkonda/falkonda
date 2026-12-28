/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/shade_background.h`.
//!
//! Without the parts that start again after an image tile was missing: here all images are in memory, so no shader
//! ever gives SHADER_EVAL_CACHE_MISS.

use render_math::*;

use crate::features::*;
use crate::film::data_passes::*;
use crate::film::denoising_passes::*;
use crate::film::light_passes::*;
use crate::geom::object::object_lightgroup;
use crate::geom::shader_data::shader_setup_from_background;
use crate::globals::KernelGlobals;
use crate::integrator::intersect_closest::integrator_intersect_next_kernel_after_shadow_catcher_background;
use crate::integrator::path_state::path_state_ao_bounce;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::surface_shader::*;
use crate::kernel_data_fetch;
use crate::light::background::background_light_clamp_dD;
use crate::light::common::is_light_shader_visible_to_path;
use crate::light::light::*;
use crate::light::sample::*;
use crate::light::sun::sun_light_eval_from_intersection;
use crate::types::*;

/// The number of the first lamp to look at. The original keeps it in `isect.prim` when an image tile was missing, but it
/// also reads it when none was: behind a shadow catcher `prim` is then the triangle of the catcher, and the lamps with
/// smaller numbers are left out. Kept, see docs/DIFFERENCES.md.
#[inline]
fn integrator_shade_background_cache_miss_get_resume_offset(state: &IntegratorState) -> i32 {
    /* Abuse prim field that is not used by shade_background. */
    let resume_offset = state.isect.prim;
    if resume_offset == PRIM_NONE { 0 } else { resume_offset }
}

pub fn integrator_eval_background_shader(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    render_buffer: &mut [f32],
    result: &mut ShaderEvalResult,
) -> Spectrum {
    let shader = kg.data.background.surface_shader;
    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;

    /* Use visibility flag to skip lights. */
    if !is_light_shader_visible_to_path(shader, path_visibility, path_flag) {
        *result = SHADER_EVAL_EMPTY;
        return zero_spectrum();
    }

    /* Use fast constant background color if available. */
    let mut L = zero_spectrum();
    if surface_shader_constant_emission(kg, shader, &mut L) {
        *result = SHADER_EVAL_OK;
        return L;
    }

    /* Evaluate background shader. */

    let mut emission_sd = ShaderData::new();

    /* Clamp indirect evaluations to the importance map. Camera rays are not affected
     * by the importance map and don't involve NEE, so don't need this. */
    let mut ray_dD = state.ray.dD;
    if (path_visibility & PATH_RAY_VISIBILITY_CAMERA) == 0 {
        ray_dD = background_light_clamp_dD(kg, ray_dD);
    }

    shader_setup_from_background(
        kg,
        &mut emission_sd,
        state.ray.P.into(),
        state.ray.D.into(),
        ray_dD,
        state.ray.time,
    );

    surface_shader_eval::<KERNEL_FEATURE_NODE_MASK_SURFACE_BACKGROUND, _>(
        kg,
        state,
        &mut emission_sd,
        render_buffer,
        path_visibility,
        path_flag | PATH_RAY_EMISSION,
        false,
    );
    debug_assert!((emission_sd.runtime_flag & SR_CACHE_MISS) == 0);

    *result = SHADER_EVAL_OK;
    surface_shader_background(&emission_sd)
}

/// Something behind this path was already connected to the light through a caustic, so the background is left out.
#[inline]
fn background_resolved_with_mnee(kg: &KernelGlobals, state: &IntegratorState) -> bool {
    if (state.path.mnee as PathRayMNEE & PATH_MNEE_CULL_LIGHT_CONNECTION) != 0 && kg.data.background.use_mis != 0 {
        for lamp in 0..kg.data.integrator.num_lights {
            /* This path should have been resolved with mnee, it will
             * generate a firefly for small lights since it is improbable. */
            let klight = &kernel_data_fetch!(kg, lights, lamp);
            if klight.type_ == LIGHT_BACKGROUND && klight.use_caustics != 0 {
                return true;
            }
        }
    }
    false
}

#[inline]
fn integrate_background(kg: &KernelGlobals, state: &mut IntegratorState, render_buffer: &mut [f32]) {
    /* Accumulate transparency for transparent background. We can skip background
     * shader evaluation unless a background pass is used. */
    let mut eval_background = true;
    let mut transparent = 0.0;

    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;
    let is_transparent_background_ray =
        kg.data.background.transparent != 0 && (path_flag & PATH_RAY_TRANSPARENT_BACKGROUND) != 0;

    if is_transparent_background_ray {
        transparent = average(Spectrum::from(state.path.throughput));

        eval_background = (kg.data.film.light_pass_flag & PASSMASK(PASS_BACKGROUND)) != 0;
    }

    if background_resolved_with_mnee(kg, state) {
        eval_background = false;
    }

    /* Evaluate background shader. */
    let mut L = zero_spectrum();

    if eval_background {
        let mut result = SHADER_EVAL_EMPTY;
        L = integrator_eval_background_shader(kg, state, render_buffer, &mut result);

        /* When using the ao bounces approximation, adjust background
         * shader intensity with ao factor. */
        if path_state_ao_bounce(kg, state) {
            L *= kg.data.integrator.ao_bounces_factor;
        }

        /* Background MIS weights. */
        let mis_weight = light_sample_mis_weight_forward_background(kg, state, path_visibility, path_flag);

        L *= mis_weight;
    }

    /* Write to render buffer. */
    film_write_background(kg, state, L, transparent, is_transparent_background_ray, render_buffer);
    film_write_data_passes_background(kg, state, path_flag, render_buffer);

    film_write_denoising_features_background(kg, state, path_flag, render_buffer);
}

#[inline]
fn integrate_sun_lights(kg: &KernelGlobals, state: &mut IntegratorState, render_buffer: &mut [f32]) {
    let mut lamp_offset = -1;

    for lamp in 0..kg.data.integrator.num_lights {
        let klight = &kernel_data_fetch!(kg, lights, lamp);

        if klight.type_ != LIGHT_SUN || (klight.shader_id & SHADER_USE_MIS) == 0 {
            continue;
        }

        let ray_D: Float3 = state.ray.D.into();
        let light_eval = sun_light_eval_from_intersection(klight, ray_D);
        if light_eval.eval_fac == 0.0 {
            continue;
        }

        if lamp_offset < 0 {
            lamp_offset = integrator_shade_background_cache_miss_get_resume_offset(state);
        }
        if lamp < lamp_offset {
            continue;
        }

        /* Use visibility flag to skip lights. */
        let path_visibility = state.path.visibility as PathRayVisibility;
        let path_flag = state.path.flag;
        if !is_light_shader_visible_to_path(klight.shader_id, path_visibility, path_flag) {
            continue;
        }

        if (path_visibility & PATH_RAY_VISIBILITY_CAMERA) == 0
            && !light_link_object_match(kg, light_link_receiver_forward(kg, state), klight.object_id)
        {
            continue;
        }
        if kernel_data_fetch!(kg, objects, klight.object_id).shadow_set_membership != LIGHT_LINK_MASK_ALL {
            continue;
        }

        if (state.path.mnee as PathRayMNEE & PATH_MNEE_CULL_LIGHT_CONNECTION) != 0 {
            /* This path should have been resolved with mnee, it will
             * generate a firefly for small lights since it is improbable. */
            if klight.use_caustics != 0 {
                continue;
            }
        }

        /* Evaluate light shader. */
        let mut shader_eval = zero_spectrum();
        light_sample_shader_eval_forward::<KERNEL_FEATURE_NODE_MASK_SURFACE_BACKGROUND>(
            kg,
            state,
            lamp,
            zero_float3(),
            ray_D,
            FLT_MAX,
            &mut shader_eval,
        );

        let eval = shader_eval * light_eval.eval_fac;
        if is_zero(eval) {
            continue;
        }

        /* MIS weighting. */
        let mis_weight = light_sample_mis_weight_forward_distant(
            kg,
            state,
            path_visibility,
            path_flag,
            klight.object_id,
            light_eval.pdf,
        );

        /* Write to render buffer. */
        film_write_surface_emission(kg, state, eval, mis_weight, render_buffer, object_lightgroup(kg, klight.object_id));
    }
}

pub fn integrator_shade_background(kg: &KernelGlobals, state: &mut IntegratorState, render_buffer: &mut [f32]) {
    /* TODO: unify these in a single loop to only have a single shader evaluation call. */
    integrate_sun_lights(kg, state, render_buffer);
    integrate_background(kg, state, render_buffer);

    if (state.path.flag & PATH_RAY_SHADOW_CATCHER_BACKGROUND) != 0 {
        /* Special case for shadow catcher where we want to fill the background pass
         * behind the shadow catcher but also continue tracing the path. */
        state.path.flag &= !PATH_RAY_SHADOW_CATCHER_BACKGROUND;
        integrator_intersect_next_kernel_after_shadow_catcher_background::<DEVICE_KERNEL_INTEGRATOR_SHADE_BACKGROUND>(
            kg, state,
        );
        return;
    }

    integrator_path_terminate(kg, state, render_buffer, DEVICE_KERNEL_INTEGRATOR_SHADE_BACKGROUND);
}
