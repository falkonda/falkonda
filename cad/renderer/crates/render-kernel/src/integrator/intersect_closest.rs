/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/intersect_closest.h`.
//!
//! `state_split` is the state for the other half when the path splits at a shadow catcher (`state + 1` of the original);
//! `None` when the scene has none or when this is the other half already.
//!
//! Without path guiding `guiding_record_continuation_probability` does nothing, so it is left out.

use render_math::*;

use crate::bvh::bvh::scene_intersect;
use crate::bvh::util::*;
use crate::film::light_passes::film_write_shadow_catcher_bounce_data;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::*;
use crate::integrator::shadow_catcher::kernel_shadow_catcher_is_path_split_bounce;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::state_util::*;
use crate::kernel_data_fetch;
use crate::light::light::lights_intersect;
use crate::types::*;

#[inline(always)]
fn integrator_intersect_skip_lights(kg: &KernelGlobals, state: &IntegratorState) -> bool {
    /* When direct lighting is disabled for baking, we skip light sampling in
     * integrate_surface_direct_light for the first bounce. Therefore, in order
     * for MIS to be consistent, we also need to skip evaluating lights here. */
    (kg.data.integrator.filter_closures & FILTER_CLOSURE_DIRECT_LIGHT) != 0 && state.path.bounce == 1
}

#[inline(always)]
fn integrator_intersect_terminate(kg: &KernelGlobals, state: &mut IntegratorState, shader_flags: i32) -> bool {
    /* Optional AO bounce termination.
     * We continue evaluating emissive/transparent surfaces and volumes, similar
     * to direct lighting. Only if we know there are none can we terminate the
     * path immediately. */
    if path_state_ao_bounce(kg, state) {
        if (shader_flags & (SD_HAS_TRANSPARENT_SHADOW | SD_HAS_EMISSION)) != 0 {
            state.path.flag |= PATH_RAY_TERMINATE_AFTER_TRANSPARENT;
        } else if !integrator_state_volume_stack_is_empty(kg, state) {
            state.path.flag |= PATH_RAY_TERMINATE_AFTER_VOLUME;
        } else {
            return true;
        }
    }

    /* Load random number state. */
    let mut rng_state = RNGState::default();
    path_state_rng_load(state, &mut rng_state);

    /* We perform path termination in this kernel to avoid launching shade_surface
     * and evaluating the shader when not needed. Only for emission and transparent
     * surfaces in front of emission do we need to evaluate the shader, since we
     * perform MIS as part of indirect rays. */
    let path_flag = state.path.flag;
    let continuation_probability = path_state_continuation_probability(kg, state, path_flag);
    state.path.continuation_probability = continuation_probability;

    if continuation_probability != 1.0 {
        let terminate = path_state_rng_1D(kg, &rng_state, PRNG_TERMINATE);

        if continuation_probability == 0.0 || terminate >= continuation_probability {
            if (shader_flags & SD_HAS_EMISSION) != 0 {
                /* Mark path to be terminated right after shader evaluation on the surface. */
                state.path.flag |= PATH_RAY_TERMINATE_ON_NEXT_SURFACE;
            } else if !integrator_state_volume_stack_is_empty(kg, state) {
                state.path.flag |= PATH_RAY_TERMINATE_IN_NEXT_VOLUME;
            } else {
                return true;
            }
        }
    }

    false
}

/// The kernel that shades a surface. All callers of the original choose it in the same way.
#[inline(always)]
fn surface_kernel(kg: &KernelGlobals, isect: &Intersection, shader_flags: i32) -> DeviceKernel {
    let object_flags = intersection_get_object_flags(kg, isect);
    let use_caustics =
        kg.data.integrator.use_caustics != 0 && (object_flags & SD_OBJECT_CAUSTICS_RECEIVER) != 0;
    let use_raytrace_kernel = (shader_flags & SD_HAS_RAYTRACE) != 0;

    if use_caustics {
        DEVICE_KERNEL_INTEGRATOR_INTERSECT_MNEE
    } else if use_raytrace_kernel {
        DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE_RAYTRACE
    } else {
        DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE
    }
}

/// Split path if a shadow catcher was hit.
#[inline(always)]
fn integrator_split_shadow_catcher(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    state_split: Option<&mut IntegratorState>,
    isect: &Intersection,
    render_buffer: &mut [f32],
) {
    /* Test if we hit a shadow catcher object, and potentially split the path to continue tracing two
     * paths from here. */
    let object_flags = intersection_get_object_flags(kg, isect);
    if !kernel_shadow_catcher_is_path_split_bounce(kg, state, object_flags) {
        return;
    }

    film_write_shadow_catcher_bounce_data(kg, state, render_buffer);

    /* Mark state as having done a shadow catcher split so that it stops contributing to
     * the shadow catcher matte pass, but keeps contributing to the combined pass. */
    state.path.flag |= PATH_RAY_SHADOW_CATCHER_HIT;

    /* Copy current state to new state. */
    let to_state = state_split.expect("a scene with a shadow catcher needs a second state for each path");
    integrator_state_shadow_catcher_split(kg, state, to_state);
    let state = to_state;

    /* Initialize new state.
     *
     * Note that the splitting leaves kernel and sorting counters as-is, so use INIT semantic for
     * the matte path. */

    /* Mark current state so that it will only track contribution of shadow catcher objects ignoring
     * non-catcher objects. */
    state.path.flag |= PATH_RAY_SHADOW_CATCHER_PASS;

    if kg.data.film.pass_background != PASS_UNUSED && kg.data.background.transparent == 0 {
        /* If using background pass, schedule background shading kernel so that we have a background
         * to alpha-over on. The background kernel will then continue the path afterwards. */
        state.path.flag |= PATH_RAY_SHADOW_CATCHER_BACKGROUND;
        integrator_path_init(state, DEVICE_KERNEL_INTEGRATOR_SHADE_BACKGROUND);
        return;
    }

    if !integrator_state_volume_stack_is_empty(kg, state) {
        /* Volume stack is not empty. Re-init the volume stack to exclude any non-shadow catcher
         * objects from it, and then continue shading volume and shadow catcher surface after. */
        integrator_path_init(state, DEVICE_KERNEL_INTEGRATOR_INTERSECT_VOLUME_STACK);
        return;
    }

    /* Continue with shading shadow catcher surface. */
    let shader = intersection_get_shader(kg, isect);
    let flags = kernel_data_fetch!(kg, shaders, shader).flags;
    integrator_path_init_sorted(kg, state, surface_kernel(kg, isect, flags), shader as u32);
}

/// Schedule next kernel to be executed after updating volume stack for shadow catcher.
#[inline(always)]
pub fn integrator_intersect_next_kernel_after_shadow_catcher_volume<const CURRENT_KERNEL: DeviceKernel>(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
) {
    /* Continue with shading shadow catcher surface. Same as integrator_split_shadow_catcher, but
     * using NEXT instead of INIT. */
    let mut isect = Intersection::default();
    integrator_state_read_isect(state, &mut isect);

    let shader = intersection_get_shader(kg, &isect);
    let shader_flags = kernel_data_fetch!(kg, shaders, shader).flags;
    integrator_path_next_sorted(kg, state, CURRENT_KERNEL, surface_kernel(kg, &isect, shader_flags), shader as u32);
}

/// Schedule next kernel to be executed after executing background shader for shadow catcher.
#[inline(always)]
pub fn integrator_intersect_next_kernel_after_shadow_catcher_background<const CURRENT_KERNEL: DeviceKernel>(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
) {
    /* Same logic as integrator_split_shadow_catcher, but using NEXT instead of INIT. */
    if !integrator_state_volume_stack_is_empty(kg, state) {
        /* Volume stack is not empty. Re-init the volume stack to exclude any non-shadow catcher
         * objects from it, and then continue shading volume and shadow catcher surface after. */
        integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_INTERSECT_VOLUME_STACK);
        return;
    }

    /* Continue with shading shadow catcher surface. */
    integrator_intersect_next_kernel_after_shadow_catcher_volume::<CURRENT_KERNEL>(kg, state);
}

/// Schedule next kernel to be executed after intersect closest.
#[inline(always)]
fn integrator_intersect_next_kernel<const CURRENT_KERNEL: DeviceKernel>(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    state_split: Option<&mut IntegratorState>,
    isect: &Intersection,
    render_buffer: &mut [f32],
    hit: bool,
) {
    /* Continue with volume kernel if we are inside a volume, regardless if we hit anything. */
    if !integrator_state_volume_stack_is_empty(kg, state) {
        let hit_surface = hit && (isect.type_ & PRIMITIVE_LAMP) == 0;
        let shader = if hit_surface { intersection_get_shader(kg, isect) } else { SHADER_NONE };
        let flags = if hit_surface { kernel_data_fetch!(kg, shaders, shader).flags } else { 0 };

        if !integrator_intersect_terminate(kg, state, flags) {
            if kg.data.integrator.volume_ray_marching != 0 {
                integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_SHADE_VOLUME_RAY_MARCHING);
            } else {
                integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_SHADE_VOLUME);
            }
        } else {
            integrator_path_terminate(kg, state, render_buffer, CURRENT_KERNEL);
        }
        return;
    }

    if hit {
        /* Hit a surface, continue with light or surface kernel. */
        if (isect.type_ & PRIMITIVE_LAMP) != 0 {
            integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_FORWARD);
        } else {
            /* Hit a surface, continue with surface kernel unless terminated. */
            let shader = intersection_get_shader(kg, isect);
            let flags = kernel_data_fetch!(kg, shaders, shader).flags;

            if !integrator_intersect_terminate(kg, state, flags) {
                integrator_path_next_sorted(
                    kg,
                    state,
                    CURRENT_KERNEL,
                    surface_kernel(kg, isect, flags),
                    shader as u32,
                );

                /* Handle shadow catcher. */
                integrator_split_shadow_catcher(kg, state, state_split, isect, render_buffer);
            } else {
                integrator_path_terminate(kg, state, render_buffer, CURRENT_KERNEL);
            }
        }
    } else {
        /* Nothing hit, continue with background kernel. */
        if integrator_intersect_skip_lights(kg, state) {
            integrator_path_terminate(kg, state, render_buffer, CURRENT_KERNEL);
        } else {
            integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_SHADE_BACKGROUND);
        }
    }
}

/// Schedule next kernel to be executed after shade volume.
///
/// The logic here matches integrator_intersect_next_kernel, except that
/// volume shading and termination testing have already been done.
#[inline(always)]
pub fn integrator_intersect_next_kernel_after_volume<const CURRENT_KERNEL: DeviceKernel>(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    state_split: Option<&mut IntegratorState>,
    isect: &Intersection,
    render_buffer: &mut [f32],
) {
    if isect.prim != PRIM_NONE {
        /* Hit a surface, continue with light or surface kernel. */
        if (isect.type_ & PRIMITIVE_LAMP) != 0 {
            integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_SHADE_LIGHT_FORWARD);
            return;
        }

        /* Hit a surface, continue with surface kernel unless terminated. */
        let shader = intersection_get_shader(kg, isect);
        let shader_flags = kernel_data_fetch!(kg, shaders, shader).flags;
        integrator_path_next_sorted(
            kg,
            state,
            CURRENT_KERNEL,
            surface_kernel(kg, isect, shader_flags),
            shader as u32,
        );

        /* Handle shadow catcher. */
        integrator_split_shadow_catcher(kg, state, state_split, isect, render_buffer);
        return;
    }
    /* Nothing hit, continue with background kernel. */
    if integrator_intersect_skip_lights(kg, state) {
        integrator_path_terminate(kg, state, render_buffer, CURRENT_KERNEL);
    } else {
        integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_SHADE_BACKGROUND);
    }
}

pub fn integrator_intersect_closest(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    state_split: Option<&mut IntegratorState>,
    render_buffer: &mut [f32],
) {
    /* Read ray from integrator state into local memory. */
    let mut ray = Ray::default();
    integrator_state_read_ray(state, &mut ray);
    debug_assert!(ray.tmax != 0.0);

    let visibility = path_state_ray_visibility(state);
    let last_isect_prim = state.isect.prim;
    let last_isect_object = state.isect.object;

    /* Trick to use short AO rays to approximate indirect light at the end of the path. */
    if path_state_ao_bounce(kg, state) {
        ray.tmax = kg.data.integrator.ao_bounces_distance;

        if last_isect_object != OBJECT_NONE {
            let object_ao_distance = kernel_data_fetch!(kg, objects, last_isect_object).ao_distance;
            if object_ao_distance != 0.0 {
                ray.tmax = object_ao_distance;
            }
        }
    }

    /* Scene Intersection. */
    let mut isect = Intersection {
        t: ray.tmax,
        u: 0.0,
        v: 0.0,
        object: OBJECT_NONE,
        prim: PRIM_NONE,
        type_: PRIMITIVE_NONE,
    };
    ray.self_.object = last_isect_object;
    ray.self_.prim = last_isect_prim;
    ray.self_.light_object = OBJECT_NONE;
    ray.self_.light_prim = PRIM_NONE;
    let mut hit = scene_intersect(kg, &ray, visibility, &mut isect);

    if !hit {
        isect.prim = PRIM_NONE;
    }

    /* Setup mnee flag to signal last intersection with a caster */
    let path_visibility = state.path.visibility as PathRayVisibility;
    let path_flag = state.path.flag;

    /* Path culling logic for MNEE (removes fireflies at the cost of bias) */
    if kg.data.integrator.use_caustics != 0 {
        /* The following firefly removal mechanism works by culling light connections when
         * a ray comes from a caustic caster directly after bouncing off a different caustic
         * receiver */
        let mut from_caustic_caster = false;
        let mut from_caustic_receiver = false;
        if (path_visibility & PATH_RAY_VISIBILITY_CAMERA) == 0 && last_isect_object != OBJECT_NONE {
            let object_flags = kernel_data_fetch!(kg, object_flag, last_isect_object);
            from_caustic_receiver = (object_flags & SD_OBJECT_CAUSTICS_RECEIVER) != 0;
            from_caustic_caster = (object_flags & SD_OBJECT_CAUSTICS_CASTER) != 0;
        }

        let has_receiver_ancestor = (state.path.mnee & PATH_MNEE_RECEIVER_ANCESTOR) != 0;
        state.path.mnee &= !PATH_MNEE_CULL_LIGHT_CONNECTION;
        if from_caustic_caster && has_receiver_ancestor {
            state.path.mnee |= PATH_MNEE_CULL_LIGHT_CONNECTION;
        }
        if from_caustic_receiver {
            state.path.mnee |= PATH_MNEE_RECEIVER_ANCESTOR;
        }
    }

    /* Light intersection for MIS. */
    if kg.data.integrator.use_light_mis != 0 && !integrator_intersect_skip_lights(kg, state) {
        /* NOTE: if we make lights visible to camera rays, we'll need to initialize
         * these in the path_state_init. */
        let last_type = state.isect.type_;
        hit |= lights_intersect(
            kg,
            state,
            &ray,
            &mut isect,
            last_isect_prim,
            last_isect_object,
            last_type,
            path_visibility,
            path_flag,
        );
    }

    /* Write intersection result into global integrator state memory. */
    integrator_state_write_isect(state, &isect);

    /* Setup up next kernel to be executed. */
    integrator_intersect_next_kernel::<DEVICE_KERNEL_INTEGRATOR_INTERSECT_CLOSEST>(
        kg,
        state,
        state_split,
        &isect,
        render_buffer,
        hit,
    );
}
