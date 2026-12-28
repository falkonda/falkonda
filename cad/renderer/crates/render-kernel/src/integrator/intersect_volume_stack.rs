/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/intersect_volume_stack.h`.
//!
//! The variant for the processor, which finds all volume surfaces along the ray at once (`__VOLUME_RECORD_ALL__`).

use render_math::*;

use crate::bvh::bvh::scene_intersect_volume_all;
use crate::bvh::util::sort_intersections;
use crate::geom::shader_data::shader_setup_from_ray;
use crate::globals::KernelGlobals;
use crate::integrator::intersect_closest::integrator_intersect_next_kernel_after_shadow_catcher_volume;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::state_util::*;
use crate::integrator::volume_stack::volume_stack_enter_exit;
use crate::types::*;

pub fn integrator_volume_stack_update_for_subsurface(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    from_P: Float3,
    to_P: Float3,
) {
    let mut stack_sd = ShaderData::new();

    debug_assert!(kg.data.integrator.use_volumes != 0);

    let mut volume_ray = Ray::default();
    volume_ray.P = from_P;
    volume_ray.D = safe_normalize_len(to_P - from_P, &mut volume_ray.tmax);
    volume_ray.tmin = 0.0;
    volume_ray.self_.object = state.isect.object;
    volume_ray.self_.prim = state.isect.prim;
    volume_ray.self_.light_object = OBJECT_NONE;
    volume_ray.self_.light_prim = PRIM_NONE;
    let volume_stack_size = kg.data.volume_stack_size as usize;

    let path_flag = state.path.flag;
    let visibility = SHADOW_CATCHER_PATH_VISIBILITY(path_flag, PATH_RAY_VISIBILITY_ALL);

    let mut hits = [Intersection::default(); 2 * MAX_VOLUME_STACK_SIZE];
    let num_hits = scene_intersect_volume_all(kg, &volume_ray, &mut hits[..2 * volume_stack_size], visibility);
    let hits = &mut hits[..num_hits as usize];
    sort_intersections(hits);

    for isect in hits.iter() {
        /* Ignore self, SSS itself already enters and exits the object. */
        if isect.object == volume_ray.self_.object {
            continue;
        }
        shader_setup_from_ray(kg, &mut stack_sd, &volume_ray, isect);
        volume_stack_enter_exit(kg, state, &stack_sd);
    }
}

fn integrator_volume_stack_init(kg: &KernelGlobals, state: &mut IntegratorState) {
    let mut stack_sd = ShaderData::new();

    let mut volume_ray = Ray::default();
    integrator_state_read_ray(state, &mut volume_ray);

    /* Trace ray in random direction. Any direction works, Z up is a guess to get the
     * fewest hits. */
    volume_ray.D = make_float3(0.0, 0.0, 1.0);
    volume_ray.tmin = 0.0;
    volume_ray.tmax = FLT_MAX;
    volume_ray.self_.object = OBJECT_NONE;
    volume_ray.self_.prim = PRIM_NONE;
    volume_ray.self_.light_object = OBJECT_NONE;
    volume_ray.self_.light_prim = PRIM_NONE;

    let mut stack_index = 0;
    let mut enclosed_index = 0;

    let path_flag = state.path.flag;
    let visibility = SHADOW_CATCHER_PATH_VISIBILITY(path_flag, PATH_RAY_VISIBILITY_CAMERA);

    /* Initialize volume stack with background volume For shadow catcher the
     * background volume is always assumed to be CG. */
    if kg.data.background.volume_shader != SHADER_NONE && (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) == 0 {
        state.volume_stack[stack_index].object = kg.data.background.object_index;
        state.volume_stack[stack_index].shader = kg.data.background.volume_shader;
        stack_index += 1;
    }

    let volume_stack_size = kg.data.volume_stack_size as usize;

    let mut hits = [Intersection::default(); 2 * MAX_VOLUME_STACK_SIZE];
    let num_hits = scene_intersect_volume_all(kg, &volume_ray, &mut hits[..2 * volume_stack_size], visibility);
    let hits = &mut hits[..num_hits as usize];
    sort_intersections(hits);

    /* The original has room for MAX_VOLUME_STACK_SIZE of them only, and would write beyond it if a ray entered more. */
    let mut enclosed_volumes = [0i32; 2 * MAX_VOLUME_STACK_SIZE];

    for isect in hits.iter() {
        shader_setup_from_ray(kg, &mut stack_sd, &volume_ray, isect);
        if (stack_sd.runtime_flag & SR_BACKFACING) != 0 {
            /* If ray exited the volume and never entered to that volume
             * it means that camera is inside such a volume. */
            let mut need_add = !enclosed_volumes[..enclosed_index].contains(&stack_sd.object);
            /* Don't add intersections twice. */
            need_add &= state.volume_stack[..stack_index].iter().all(|entry| entry.object != stack_sd.object);
            if need_add && stack_index + 1 < volume_stack_size {
                let new_entry = VolumeStack { object: stack_sd.object, shader: stack_sd.shader };
                integrator_state_write_volume_stack(state, stack_index as i32, new_entry);
                stack_index += 1;
            }
        } else {
            /* If ray from camera enters the volume, this volume shouldn't
             * be added to the stack on exit. */
            enclosed_volumes[enclosed_index] = stack_sd.object;
            enclosed_index += 1;
        }
    }

    /* Write terminator. */
    let new_entry = VolumeStack { object: OBJECT_NONE, shader: SHADER_NONE };
    integrator_state_write_volume_stack(state, stack_index as i32, new_entry);
}

pub fn integrator_intersect_volume_stack(kg: &KernelGlobals, state: &mut IntegratorState) {
    integrator_volume_stack_init(kg, state);

    if (state.path.flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0 {
        /* Volume stack re-init for shadow catcher, continue with shading of hit. */
        integrator_intersect_next_kernel_after_shadow_catcher_volume::<DEVICE_KERNEL_INTEGRATOR_INTERSECT_VOLUME_STACK>(
            kg, state,
        );
    } else {
        /* Volume stack init for camera rays, continue with intersection of camera ray. */
        integrator_path_next(
            state,
            DEVICE_KERNEL_INTEGRATOR_INTERSECT_VOLUME_STACK,
            DEVICE_KERNEL_INTEGRATOR_INTERSECT_CLOSEST,
        );
    }
}
