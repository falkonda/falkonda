/* SPDX-FileCopyrightText: 2011-2023 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/shade_dedicated_light.h`.

use render_math::*;

use crate::features::*;
use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::integrator::shade_surface::*;
use crate::integrator::shadow_linking::*;
use crate::integrator::state::*;
use crate::integrator::state_util::*;
use crate::kernel_data_fetch;
use crate::light::common::*;
use crate::light::light::*;
use crate::light::sample::*;
use crate::light::sun::*;
use crate::types::*;

#[inline]
fn shadow_linking_light_eval_from_intersection(
    kg: &KernelGlobals,
    isect: &Intersection,
    ray: &Ray,
    N: Float3,
    path_flag: u32,
) -> LightEval {
    let klight = &kernel_data_fetch!(kg, lights, isect.prim);
    let type_: LightType = klight.type_;

    if type_ == LIGHT_SUN {
        sun_light_eval_from_intersection(klight, ray.D)
    } else {
        light_eval_from_intersection(kg, isect, ray.P, ray.D, N, path_flag)
    }
}

#[inline]
fn shadow_linking_light_sample_mis_weight(
    kg: &KernelGlobals,
    state: &IntegratorState,
    path_visibility: PathRayVisibility,
    path_flag: u32,
    light_id: i32,
    object_id: i32,
    light_sample_pdf: f32,
    P: Float3,
) -> f32 {
    if kernel_data_fetch!(kg, lights, light_id).type_ == LIGHT_SUN {
        return light_sample_mis_weight_forward_distant(
            kg,
            state,
            path_visibility,
            path_flag,
            object_id,
            light_sample_pdf,
        );
    }

    light_sample_mis_weight_forward_lamp(kg, state, path_visibility, path_flag, object_id, light_sample_pdf, P)
}

/// Setup ray for the shadow path.
/// Expects that the current state of the ray is the one calculated by the surface bounce, and the
/// intersection corresponds to a point on an emitter.
fn shadow_linking_setup_ray_from_intersection(state: &IntegratorState, ray: &mut Ray, isect: &Intersection) {
    /* The ray->tmin follows the value configured at the surface bounce.
     * it is the same for the continued main path and for this shadow ray. There is no need to push
     * it forward here. */

    ray.tmax = isect.t;

    /* Use the same self intersection primitives as the main path.
     * Those are copied to the dedicated storage from the main intersection after the surface bounce,
     * but before the main intersection is re-used to find light to trace a ray to. */
    ray.self_.object = state.shadow_link.last_isect_object;
    ray.self_.prim = state.shadow_link.last_isect_prim;

    ray.self_.light_object = isect.object;
    ray.self_.light_prim = isect.prim;
}

fn shadow_linking_shade_light(
    kg: &KernelGlobals,
    state: &IntegratorState,
    ray: &Ray,
    isect: &Intersection,
    light_weight: &mut f32,
    light_group: &mut i32,
    shader_id: &mut i32,
) -> bool {
    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;
    let N: Float3 = state.path.mis_origin_n.into();
    let light_eval = shadow_linking_light_eval_from_intersection(kg, isect, ray, N, path_flag);
    if light_eval.eval_fac == 0.0 {
        /* No light to be sampled, so no direct light contribution either. */
        return false;
    }

    let klight = &kernel_data_fetch!(kg, lights, isect.prim);

    if !is_light_shader_visible_to_path(klight.shader_id, path_visibility, path_flag) {
        return false;
    }

    /* MIS weighting. */
    let mis_weight = shadow_linking_light_sample_mis_weight(
        kg,
        state,
        path_visibility,
        path_flag,
        isect.prim,
        isect.object,
        light_eval.pdf,
        ray.P,
    );

    *light_weight = light_eval.eval_fac * mis_weight * state.shadow_link.dedicated_light_weight as f32;
    *light_group = object_lightgroup(kg, klight.object_id);
    *shader_id = klight.shader_id;

    true
}

fn shadow_linking_shade_surface_emission(
    kg: &KernelGlobals,
    state: &IntegratorState,
    light_weight: &mut f32,
    light_group: &mut i32,
    shader_id: &mut i32,
) -> bool {
    let mut emission_sd = ShaderData::new();

    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;

    integrate_surface_shader_setup(kg, state, &mut emission_sd);

    if (emission_sd.shader_flag & SD_HAS_ONLY_VOLUME) != 0 {
        return false;
    }

    let mis_weight = light_sample_mis_weight_forward_surface(kg, state, path_visibility, path_flag, &emission_sd);

    *light_weight = mis_weight * state.shadow_link.dedicated_light_weight as f32;
    *light_group = object_lightgroup(kg, emission_sd.object);
    *shader_id = emission_sd.shader;

    true
}

fn shadow_linking_shade(kg: &KernelGlobals, state: &mut IntegratorState) {
    /* Read intersection from integrator state into local memory. */
    let mut isect = Intersection::default();
    integrator_state_read_isect(state, &mut isect);

    /* Read ray from integrator state into local memory. */
    let mut ray = Ray::default();
    integrator_state_read_ray(state, &mut ray);

    let mut light_weight = 0.0;
    let mut light_group = LIGHTGROUP_NONE;
    let mut shader_id = SHADER_NONE;

    if isect.type_ == PRIMITIVE_LAMP {
        if !shadow_linking_shade_light(kg, state, &ray, &isect, &mut light_weight, &mut light_group, &mut shader_id) {
            return;
        }
    } else if !shadow_linking_shade_surface_emission(kg, state, &mut light_weight, &mut light_group, &mut shader_id) {
        return;
    }

    /* Evaluate constant part of light shader, rest will optionally be done in another kernel. */
    let mut light_eval = zero_spectrum();
    let is_constant_light_shader = light_sample_shader_eval_nee_constant(
        kg,
        shader_id,
        isect.prim,
        isect.type_ == PRIMITIVE_LAMP,
        &mut light_eval,
    );
    light_eval *= light_weight;

    if is_zero(light_eval) {
        return;
    }

    shadow_linking_setup_ray_from_intersection(state, &mut ray, &isect);

    /* Branch off shadow kernel. */
    integrate_direct_light_shadow_init_common(kg, state, &ray, light_eval, light_group, 0, is_constant_light_shader);
    let IntegratorState { path, shadow: shadow_state, .. } = state;

    if !is_constant_light_shader {
        integrator_state_write_shadow_light_isect(shadow_state, &isect);
    }

    /* The light is accumulated from the shade_surface kernel, which will make the clamping decision
     * based on the actual value of the bounce. For the dedicated shadow ray we want to follow the
     * main path clamping rules, which subtracts one from the bounds before accumulation. */
    shadow_state.shadow_path.bounce = shadow_state.shadow_path.bounce.wrapping_sub(1);

    /* No need to update the volume stack as the surface bounce already performed enter-exit check.
     */

    let shadow_flag = path.flag;

    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_PASSES) != 0 {
        /* The diffuse and glossy pass weights are written into the main path as part of the path
         * configuration at a surface bounce. */
        shadow_state.shadow_path.pass_diffuse_weight = path.pass_diffuse_weight;
        shadow_state.shadow_path.pass_glossy_weight = path.pass_glossy_weight;
    }

    shadow_state.shadow_path.visibility = path.visibility;
    shadow_state.shadow_path.flag = shadow_flag | PATH_RAY_SHADOW_FOR_LIGHT_LINKING;
}

pub fn integrator_shade_dedicated_light(kg: &KernelGlobals, state: &mut IntegratorState, _render_buffer: &mut [f32]) {
    shadow_linking_shade(kg, state);

    /* Restore self-intersection check primitives in the main state before returning to the
     * intersect_closest() state. */
    shadow_linking_restore_last_primitives(state);

    integrator_shade_surface_next_kernel::<DEVICE_KERNEL_INTEGRATOR_SHADE_DEDICATED_LIGHT>(state);
}
