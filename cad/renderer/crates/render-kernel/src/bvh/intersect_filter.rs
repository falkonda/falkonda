/* SPDX-FileCopyrightText: 2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/bvh/intersect_filter.h`.
//!
//! Intersection and filtering functions for hardware ray-trace style of API.
//!
//! Filter functions are invoked for an intersection to give BVH traversal hints whether
//! traversal is to continue. Returning true from filter functions means the intersection is
//! filtered (ignored) and the traversal is to continue.
//!
//! The constant `PERFORM_INTERSECTION_TESTS` controls whether checks that are typically are performed during
//! intersection are to be done in the filter function. Intersection checks that are done by the
//! hardware do not perform self-intersection and shadow-linking checks: they are done in the
//! filter function instead. BVH2 does them itself, before the intersection.
//!
//! What the original does for curves (`enabled_primitive_types`, baked transparency) is left out.

use render_math::*;

use crate::bvh::util::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::IntegratorShadowState;
use crate::integrator::state_util::integrator_state_write_shadow_isect;
use crate::kernel_data_fetch;
use crate::types::*;

pub type IntersectionTest = u32;
pub const ISECT_TEST_NONE: IntersectionTest = 0;
pub const ISECT_TEST_VISIBILITY_FLAG: IntersectionTest = 1 << 0;
pub const ISECT_TEST_SHADOW_LINKING: IntersectionTest = 1 << 1;
pub const ISECT_TEST_SELF_SHADOW: IntersectionTest = 1 << 2;
pub const ISECT_TEST_ALL: IntersectionTest =
    ISECT_TEST_VISIBILITY_FLAG | ISECT_TEST_SHADOW_LINKING | ISECT_TEST_SELF_SHADOW;

#[derive(Clone, Copy, Debug)]
pub struct BVHPayload {
    /// Primitives for the self-intersections.
    pub ray_self: RaySelfPrimitives,

    /// Ray visibility flags and time.
    pub ray_visibility: u32,
}

pub struct BVHShadowAllPayload<'s> {
    pub base: BVHPayload,

    pub state: &'s mut IntegratorShadowState,

    /// The maximum number of transparent intersections to consider: if there are more intersections
    /// than this value, all light is considered blocked.
    pub max_transparent_hits: u16,
    /// The number of transparent intersections tested during BVH traversal. It might be higher than
    /// the number of recorded intersections.
    pub num_transparent_hits: u16,

    /// Maximum intersection distance t for intersections that are to be recorded.
    /// If intersection's distance exceeds this value, it is not recoded.
    pub max_record_isect_t: f32,

    /// An index within the shadow_isect array at which the next intersection will be recorded.
    pub record_isect_index: u16,

    /// The number of intersections that has been attempted to be recorded.
    /// It might be higher than the shadow_isect size, indicating that more invocations of the
    /// intersection kernel are needed. It is different from the num_transparent_hits as it does not
    /// include transparent curve intersections that are handled by accumulating throughput in the
    /// filter function.
    pub num_recorded_hits: u16,

    /// Accumulated throughput of transparent curve intersections: one, or zero when the light is blocked.
    pub throughput: Float3,
}

/// Filter intersection with possibly transparent surface.
///
/// Designed to be used from the any-hit type of traversal:
/// - If an opaque surface is hit, returns false, stopping traversal. The scene intersection
///   function will consider the shadow ray to be blocked.
/// - If a transparent surface is hit, the intersection is recorded into the shadow_isect array in
///   the state. The closest N intersections are recorded.
#[inline(always)]
pub fn bvh_shadow_all_anyhit_filter<const PERFORM_INTERSECTION_TESTS: IntersectionTest>(
    kg: &KernelGlobals,
    payload: &mut BVHShadowAllPayload,
    ray_self: &RaySelfPrimitives,
    ray_visibility: u32,
    isect: &Intersection,
) -> bool {
    if (PERFORM_INTERSECTION_TESTS & ISECT_TEST_VISIBILITY_FLAG) != 0
        && (kernel_data_fetch!(kg, objects, isect.object).visibility & ray_visibility) == 0
    {
        return true;
    }

    if (PERFORM_INTERSECTION_TESTS & ISECT_TEST_SHADOW_LINKING) != 0
        && intersection_skip_shadow_link(kg, ray_self, isect.object)
    {
        return true;
    }

    if (PERFORM_INTERSECTION_TESTS & ISECT_TEST_SELF_SHADOW) != 0
        && intersection_skip_self_shadow(ray_self, isect.object, isect.prim)
    {
        return true;
    }

    /* Detect if this surface has a shader with transparent shadows. */
    let shader_flags = intersection_get_shader_flags(kg, isect.prim, isect.type_);
    if (shader_flags & SD_HAS_TRANSPARENT_SHADOW) == 0 {
        /* No transparent shadows for the shader, all light is blocked, and we can stop immediately. */
        payload.throughput = zero_float3();
        return false;
    }

    let mut num_recorded_hits = payload.num_recorded_hits as u32;

    /* If the intersection is already recorded, ignore it completely: don't update throughput as it
     * has already been updated. But also don't count it for num_hits as that could result in a
     * situation when the same ray will be considered transparent when spatial split is off and be
     * opaque when spatial split is on. */
    if intersection_skip_shadow_already_recoded(payload.state, isect.object, isect.prim, num_recorded_hits) {
        return true;
    }

    /* Only count transparent bounces, volume bounds bounces are counted when shading. */
    if (shader_flags & SD_HAS_ONLY_VOLUME) == 0 {
        payload.num_transparent_hits = payload.num_transparent_hits.wrapping_add(1);
    }
    if payload.num_transparent_hits > payload.max_transparent_hits {
        /* The maximum number of intersections has been reached, consider that all light has been
         * blocked. */
        payload.throughput = zero_float3();
        return false;
    }

    /* Always increase the number of recorded hits, even beyond the maximum, so that we can detect
     * this and trace another ray if needed. */
    num_recorded_hits += 1;
    payload.num_recorded_hits = num_recorded_hits as u16;

    let max_record_hits = INTEGRATOR_SHADOW_ISECT_SIZE as u32;
    if num_recorded_hits <= max_record_hits || isect.t < payload.max_record_isect_t {
        integrator_state_write_shadow_isect(payload.state, isect, payload.record_isect_index as i32);

        if num_recorded_hits >= max_record_hits {
            /* If the maximum number of hits is reached, find the furthest intersection to replace it
             * with the next closer one. We want the N closest intersections. */
            let mut record_isect_index = 0;
            let mut tmax_hits = payload.state.shadow_isect[0].t;
            for (i, isect) in payload.state.shadow_isect.iter().enumerate().skip(1) {
                let isect_t = isect.t;
                if isect_t > tmax_hits {
                    record_isect_index = i;
                    tmax_hits = isect_t;
                }
            }
            payload.max_record_isect_t = tmax_hits;
            payload.record_isect_index = record_isect_index as u16;
        } else {
            payload.record_isect_index = num_recorded_hits as u16;
        }
    }

    true
}

/// Filter intersection to intersections with only primitives with volume shader.
///
/// Expected to be called only on a triangle primitive. The caller is to filter out intersections
/// with non-triangle primitives.
///
/// Returns false if the primitive is not to be filtered out (accepted), true if the primitive is to
/// be ignored.
#[inline(always)]
pub fn bvh_volume_anyhit_triangle_filter<const DO_VISIBILITY_CHECK: bool>(
    kg: &KernelGlobals,
    object: i32,
    prim: i32,
    ray_self: &RaySelfPrimitives,
    ray_visibility: u32,
) -> bool {
    if DO_VISIBILITY_CHECK && (kernel_data_fetch!(kg, objects, object).visibility & ray_visibility) == 0 {
        return true;
    }

    if (kernel_data_fetch!(kg, object_flag, object) & SD_OBJECT_HAS_VOLUME) == 0 {
        return true;
    }

    if intersection_skip_self(ray_self, object, prim) {
        return true;
    }

    let shader = kernel_data_fetch!(kg, tri_shader, prim) as i32;
    let shader_flag = kernel_data_fetch!(kg, shaders, shader & SHADER_MASK).flags;
    (shader_flag & SD_HAS_VOLUME) == 0
}
