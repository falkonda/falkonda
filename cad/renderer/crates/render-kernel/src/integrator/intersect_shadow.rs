/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/intersect_shadow.h`.

use render_math::*;

use crate::bvh::bvh::{scene_intersect_shadow, scene_intersect_shadow_all};
use crate::bvh::util::sort_intersections;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::state_util::*;
use crate::types::*;

/// Visibility for the shadow ray.
#[inline(always)]
fn integrate_intersect_shadow_visibility(state: &IntegratorShadowState) -> u32 {
    SHADOW_CATCHER_PATH_VISIBILITY(state.shadow_path.flag, PATH_RAY_VISIBILITY_SHADOW)
}

fn integrate_intersect_shadow_opaque(
    kg: &KernelGlobals,
    state: &mut IntegratorShadowState,
    ray: &Ray,
    visibility: u32,
) -> bool {
    /* Mask which will pick only opaque visibility bits from the `visibility`.
     * Calculate the mask at compile time: the visibility will either be a high bits for the shadow
     * catcher objects, or lower bits for the regular objects (there is no need to check the path
     * state here again). */
    const OPAQUE_MASK: u32 =
        SHADOW_CATCHER_VISIBILITY_SHIFT(PATH_RAY_VISIBILITY_SHADOW_OPAQUE) | PATH_RAY_VISIBILITY_SHADOW_OPAQUE;

    let opaque_hit = scene_intersect_shadow(kg, ray, visibility & OPAQUE_MASK);

    /* Only record the number of hits if nothing was hit, so that the shadow shading kernel does not
     * consider any intersections. There is no need to write anything to the state if the hit is
     * opaque because in this case the path is terminated. */
    if !opaque_hit {
        state.shadow_path.packed_num_hits = 0;
    }

    opaque_hit
}

#[inline(always)]
fn integrate_shadow_max_transparent_hits(kg: &KernelGlobals, state: &IntegratorShadowState) -> i32 {
    let transparent_max_bounce = kg.data.integrator.transparent_max_bounce;
    let transparent_bounce = state.shadow_path.transparent_bounce as i32;

    max(transparent_max_bounce - transparent_bounce, 0)
}

fn integrate_intersect_shadow_transparent(
    kg: &KernelGlobals,
    state: &mut IntegratorShadowState,
    ray: &Ray,
    visibility: u32,
) -> bool {
    /* Limit the number hits to the max transparent bounces allowed and the size that we
     * have available in the integrator state. */
    let max_transparent_hits = integrate_shadow_max_transparent_hits(kg, state) as u32;
    let mut num_hits = 0;
    let mut throughput = one_float3();
    scene_intersect_shadow_all(kg, state, ray, visibility, max_transparent_hits, &mut num_hits, &mut throughput);

    let opaque_hit = is_zero(throughput);

    /* Computed throughput from baked shadow transparency, where we can bypass recording
     * intersections and shader evaluation.
     * The hypothesis here is that the majority of the shadow rays do not hit anything, and the
     * kernel is memory-bound. Try to avoid unnecessary access and writes to the global memory. */
    if !isequal(throughput, one_float3()) {
        state.shadow_path.throughput = (Float3::from(state.shadow_path.throughput) * throughput).into();
    }

    if !opaque_hit {
        let num_recorded_hits = min(num_hits as usize, INTEGRATOR_SHADOW_ISECT_SIZE);
        sort_intersections(&mut state.shadow_isect[..num_recorded_hits]);

        state.shadow_path.packed_num_hits = num_hits as u16;
    } else {
        state.shadow_path.packed_num_hits = 0;
    }

    opaque_hit
}

pub fn integrator_intersect_shadow(kg: &KernelGlobals, state: &mut IntegratorShadowState) {
    /* Read ray from integrator state into local memory. */
    let mut ray = Ray::default();
    integrator_state_read_shadow_ray(state, &mut ray);
    integrator_state_read_shadow_ray_self(state, &mut ray);
    /* Compute visibility. */
    let visibility = integrate_intersect_shadow_visibility(state);

    let opaque_hit = if kg.data.integrator.transparent_shadows != 0 {
        integrate_intersect_shadow_transparent(kg, state, &ray, visibility)
    } else {
        integrate_intersect_shadow_opaque(kg, state, &ray, visibility)
    };

    if opaque_hit {
        /* Hit an opaque surface, shadow path ends here. */
        integrator_shadow_path_terminate(state, DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW);
        return;
    }

    /* Hit nothing or transparent surfaces, continue to shadow kernel
     * for shading and render buffer output. */
    integrator_shadow_path_next(
        state,
        DEVICE_KERNEL_INTEGRATOR_INTERSECT_SHADOW,
        DEVICE_KERNEL_INTEGRATOR_SHADE_SHADOW,
    );
}
