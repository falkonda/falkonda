/* SPDX-FileCopyrightText: 2011-2023 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/shadow_linking.h`.

use crate::features::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::types::*;

/// Check whether special shadow rays for shadow linking are needed in the current scene
/// configuration.
#[inline(always)]
pub fn shadow_linking_scene_need_shadow_ray(kg: &KernelGlobals) -> bool {
    /* The distant lights might be using shadow linking, and they are not counted as
     * kernel_data.integrator.use_light_mis.
     * So there is a potential to avoid extra rays from being traced, but it requires more granular
     * flags set in the integrator. */
    (kg.data.kernel_features & KERNEL_FEATURE_SHADOW_LINKING) != 0
}

/* Shadow linking re-used the main path intersection to store information about the light to which
 * the extra ray is to be traced (this intersection communicates light between the shadow blocker
 * intersection and shading kernels).
 * These utilities makes a copy of the fields from the main intersection which are needed by the
 * intersect_closest kernel after the surface bounce. */

#[inline(always)]
pub fn shadow_linking_store_last_primitives(state: &mut IntegratorState) {
    state.shadow_link.last_isect_prim = state.isect.prim;
    state.shadow_link.last_isect_object = state.isect.object;
}

#[inline(always)]
pub fn shadow_linking_restore_last_primitives(state: &mut IntegratorState) {
    state.isect.prim = state.shadow_link.last_isect_prim;
    state.isect.object = state.shadow_link.last_isect_object;
}

/// Schedule shadow linking intersection kernel if it is needed.
/// Returns true if the shadow linking specific kernel has been scheduled, false otherwise.
#[inline]
pub fn shadow_linking_schedule_intersection_kernel<const CURRENT_KERNEL: DeviceKernel>(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
) -> bool {
    if !shadow_linking_scene_need_shadow_ray(kg) {
        return false;
    }

    integrator_path_next(state, CURRENT_KERNEL, DEVICE_KERNEL_INTEGRATOR_INTERSECT_DEDICATED_LIGHT);

    true
}
