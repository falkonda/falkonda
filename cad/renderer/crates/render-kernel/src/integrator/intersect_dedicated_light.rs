/* SPDX-FileCopyrightText: 2011-2023 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/intersect_dedicated_light.h`.

use crate::bvh::bvh::*;
use crate::bvh::util::*;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::*;
use crate::integrator::shade_surface::*;
use crate::integrator::shadow_linking::*;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::state_util::*;
use crate::kernel_data_fetch;
use crate::light::light::*;
use crate::sample::lcg::*;
use crate::types::*;

const SHADOW_LINK_MAX_INTERSECTION_COUNT: i32 = 1024;

/// Intersect mesh objects.
///
/// Returns the total number of emissive surfaces hit, and the intersection contains a random
/// intersected emitter to which the dedicated shadow ray is to eb traced.
///
/// NOTE: Sets the ray tmax to the maximum intersection distance (past which no lights are to be
/// considered for shadow linking).
fn shadow_linking_pick_mesh_intersection(
    kg: &KernelGlobals,
    state: &IntegratorState,
    ray: &mut Ray,
    object_receiver: i32,
    linked_isect: &mut Intersection,
    lcg_state: &mut u32,
    mut num_hits: i32,
) -> i32 {
    /* The tmin will be offset, so store its current value and restore later on, allowing a separate
     * light intersection loop starting from the actual ray origin. */
    let old_tmin = ray.tmin;

    let visibility = path_state_ray_visibility(state);

    let mut transparent_bounce = state.path.transparent_bounce as i32;
    let mut volume_bounds_bounce = state.path.volume_bounds_bounce as i32;

    /* TODO of the original: Replace the look with sequential calls to the kernel, similar to the
     * transparent shadow intersection kernel. */
    for _ in 0..SHADOW_LINK_MAX_INTERSECTION_COUNT {
        let mut current_isect = Intersection { object: OBJECT_NONE, prim: PRIM_NONE, ..Default::default() };

        let hit = scene_intersect(kg, ray, visibility as u32, &mut current_isect);
        if !hit {
            break;
        }

        /* Only record primitives that potentially have emission. */
        let shader = intersection_get_shader(kg, &current_isect);
        let shader_flags = kernel_data_fetch!(kg, shaders, shader).flags;
        if light_link_object_match(kg, object_receiver, current_isect.object) && (shader_flags & SD_HAS_EMISSION) != 0 {
            let set_membership = kernel_data_fetch!(kg, objects, current_isect.object).shadow_set_membership;
            if set_membership != LIGHT_LINK_MASK_ALL {
                num_hits += 1;

                if (linked_isect.prim == PRIM_NONE) || (lcg_step_float(lcg_state) < 1.0 / num_hits as f32) {
                    *linked_isect = current_isect;
                }
            }
        }

        /* Contribution from the lights past the default opaque blocker is accumulated
         * using the main path. */
        if (shader_flags & (SD_HAS_ONLY_VOLUME | SD_HAS_TRANSPARENT_SHADOW)) == 0 {
            let blocker_set = kernel_data_fetch!(kg, objects, current_isect.object).blocker_shadow_set;
            if blocker_set == 0 {
                ray.tmax = current_isect.t;
                break;
            }
        } else {
            /* Lights past the maximum allowed transparency bounce do not contribute any light, so
             * consider them as fully blocked and only consider lights prior to this intersection.  */
            if (shader_flags & SD_HAS_ONLY_VOLUME) != 0 {
                volume_bounds_bounce += 1;
                if volume_bounds_bounce >= VOLUME_BOUNDS_MAX as i32 {
                    ray.tmax = current_isect.t;
                    break;
                }
            } else {
                debug_assert!((shader_flags & SD_HAS_TRANSPARENT_SHADOW) != 0);
                transparent_bounce += 1;
                if transparent_bounce >= kg.data.integrator.transparent_max_bounce {
                    ray.tmax = current_isect.t;
                    break;
                }
            }
        }

        /* Move the ray forward. */
        ray.tmin = intersection_t_offset(current_isect.t);
    }

    ray.tmin = old_tmin;

    num_hits
}

/// Pick a light for tracing a shadow ray for the shadow linking.
/// Picks a random light which is intersected by the given ray, and stores the intersection result.
/// If no lights were hit false is returned.
///
/// NOTE: Sets the ray tmax to the maximum intersection distance (past which no lights are to be
/// considered for shadow linking).
fn shadow_linking_pick_light_intersection(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    ray: &mut Ray,
    linked_isect: &mut Intersection,
) -> bool {
    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;

    let last_type = state.isect.type_;

    let object_receiver = light_link_receiver_forward(kg, state);

    let mut lcg_state =
        lcg_state_init(state.path.rng_pixel, state.path.rng_offset as u32, state.path.sample, 0x68bc21eb);

    /* Indicate that no intersection has been picked yet. */
    linked_isect.prim = PRIM_NONE;

    let mut num_hits = 0;

    num_hits =
        shadow_linking_pick_mesh_intersection(kg, state, ray, object_receiver, linked_isect, &mut lcg_state, num_hits);

    num_hits = lights_intersect_shadow_linked(
        kg,
        ray,
        linked_isect,
        ray.self_.prim,
        ray.self_.object,
        last_type,
        path_visibility,
        path_flag,
        object_receiver,
        &mut lcg_state,
        num_hits,
    );

    if num_hits == 0 {
        return false;
    }

    state.shadow_link.dedicated_light_weight = num_hits as u16;

    true
}

/// Check whether a special shadow ray is needed to calculate direct light contribution which comes
/// from emitters which are behind objects which are blocking light for the main path, but are
/// excluded from blocking light via shadow linking.
///
/// If a special ray is needed a blocked light kernel is scheduled and true is returned, otherwise
/// false is returned.
fn shadow_linking_intersect(kg: &KernelGlobals, state: &mut IntegratorState) -> bool {
    /* Verify that the kernel is only scheduled if it is actually needed. */
    debug_assert!(shadow_linking_scene_need_shadow_ray(kg));

    /* Read ray from integrator state into local memory. */
    let mut ray = Ray::default();
    integrator_state_read_ray(state, &mut ray);

    ray.self_.prim = state.isect.prim;
    ray.self_.object = state.isect.object;
    ray.self_.light_object = OBJECT_NONE;
    ray.self_.light_prim = PRIM_NONE;

    let mut isect = Intersection::default();
    if !shadow_linking_pick_light_intersection(kg, state, &mut ray, &mut isect) {
        /* No light is hit, no need in the extra shadow ray for the direct light. */
        return false;
    }

    /* Make a copy of primitives needed by the main path self-intersection check before writing the
     * new intersection. Those primitives will be restored before the main path is returned to the
     * intersect_closest state. */
    shadow_linking_store_last_primitives(state);

    /* Write intersection result into global integrator state memory, so that the
     * shade_dedicated_light kernel can use it for calculation of the light sample. */
    integrator_state_write_isect(state, &isect);

    integrator_path_next(
        state,
        DEVICE_KERNEL_INTEGRATOR_INTERSECT_DEDICATED_LIGHT,
        DEVICE_KERNEL_INTEGRATOR_SHADE_DEDICATED_LIGHT,
    );

    true
}

pub fn integrator_intersect_dedicated_light(kg: &KernelGlobals, state: &mut IntegratorState) {
    if shadow_linking_intersect(kg, state) {
        return;
    }

    integrator_shade_surface_next_kernel::<DEVICE_KERNEL_INTEGRATOR_INTERSECT_DEDICATED_LIGHT>(state);
}
