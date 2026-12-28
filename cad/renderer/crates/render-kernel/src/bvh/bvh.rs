/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/bvh/bvh.h`.
//!
//! BVH2: Bounding volume hierarchy for ray tracing. Originally based on "Understanding the Efficiency of Ray Traversal
//! on GPUs", the code has been extended and modified to support more primitives.
//!
//! Scenes with curves need other traversals. They are refused (`support.rs`), so none of these functions meets one.

use render_math::*;

use crate::bvh::intersect_filter::*;
use crate::bvh::local::bvh_intersect_local;
use crate::bvh::shadow_all::bvh_intersect_shadow_all;
use crate::bvh::traversal::bvh_intersect;
use crate::bvh::types::*;
use crate::bvh::util::intersection_ray_valid;
use crate::bvh::volume_all::bvh_intersect_volume_all;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::types::*;

/// Transparent shadow BVH traversal, recording multiple intersections in `state.shadow_isect`.
#[inline]
pub fn scene_intersect_shadow_all(
    kg: &KernelGlobals,
    state: &mut IntegratorShadowState,
    ray: &Ray,
    visibility: u32,
    max_transparent_hits: u32,
    num_recorded_hits: &mut u32,
    throughput: &mut Float3,
) {
    debug_assert!(kg.data.bvh.have_curves == 0);

    if !intersection_ray_valid(ray) {
        *num_recorded_hits = 0;
        *throughput = one_float3();
        return;
    }

    let mut payload = BVHShadowAllPayload {
        base: BVHPayload { ray_self: ray.self_, ray_visibility: visibility },
        state,
        max_transparent_hits: max_transparent_hits as u16,
        num_transparent_hits: 0,
        max_record_isect_t: ray.tmax,
        record_isect_index: 0,
        num_recorded_hits: 0,
        throughput: one_float3(),
    };

    if kg.data.bvh.have_motion != 0 {
        bvh_intersect_shadow_all::<{ BVH_MOTION | BVH_POINTCLOUD }>(kg, ray, &mut payload);
    } else {
        bvh_intersect_shadow_all::<BVH_POINTCLOUD>(kg, ray, &mut payload);
    }

    *num_recorded_hits = payload.num_recorded_hits as u32;
    *throughput = payload.throughput;
}

/// Regular BVH traversal: the closest hit, or any if `visibility` has `PATH_RAY_VISIBILITY_SHADOW_OPAQUE`.
#[inline]
pub fn scene_intersect(kg: &KernelGlobals, ray: &Ray, visibility: u32, isect: &mut Intersection) -> bool {
    debug_assert!(kg.data.bvh.have_curves == 0);

    if !intersection_ray_valid(ray) {
        return false;
    }

    if kg.data.bvh.have_motion != 0 {
        return bvh_intersect::<{ BVH_MOTION | BVH_POINTCLOUD }>(kg, ray, isect, visibility);
    }

    bvh_intersect::<BVH_POINTCLOUD>(kg, ray, isect, visibility)
}

#[inline]
pub fn scene_intersect_shadow(kg: &KernelGlobals, ray: &Ray, visibility: u32) -> bool {
    let mut isect = Intersection::default();
    scene_intersect(kg, ray, visibility, &mut isect)
}

/// Single object BVH traversal, for SSS/AO/bevel. `lcg_state` picks which hits stay when there are more than
/// `max_hits`; without it the closest hit is kept.
///
/// With `max_hits` 0 it only says whether there is a hit. The original then takes no `local_isect`; here it is one that
/// nobody reads. `SINGLE_HIT` changes nothing in BVH2.
#[inline]
pub fn scene_intersect_local<const SINGLE_HIT: bool>(
    kg: &KernelGlobals,
    ray: &Ray,
    local_isect: &mut LocalIntersection,
    local_object: i32,
    lcg_state: Option<&mut u32>,
    max_hits: i32,
) -> bool {
    if !intersection_ray_valid(ray) {
        local_isect.num_hits = 0;
        return false;
    }

    if kg.data.bvh.have_motion != 0 {
        return bvh_intersect_local::<{ BVH_MOTION | BVH_HAIR }>(
            kg,
            ray,
            local_isect,
            local_object,
            lcg_state,
            max_hits,
        );
    }
    bvh_intersect_local::<BVH_HAIR>(kg, ray, local_isect, local_object, lcg_state, max_hits)
}

/// Volume BVH traversal, for initializing or updating the volume stack: the `scene_intersect_volume` that the original uses
/// on processors. Records all intersections, up to `isect.len()` (`max_hits`), and returns their number.
#[inline]
pub fn scene_intersect_volume_all(kg: &KernelGlobals, ray: &Ray, isect: &mut [Intersection], visibility: u32) -> u32 {
    if !intersection_ray_valid(ray) {
        return 0;
    }

    if kg.data.bvh.have_motion != 0 {
        return bvh_intersect_volume_all::<{ BVH_MOTION | BVH_HAIR }>(kg, ray, isect, visibility);
    }

    bvh_intersect_volume_all::<BVH_HAIR>(kg, ray, isect, visibility)
}
