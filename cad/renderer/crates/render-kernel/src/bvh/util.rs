/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/bvh/util.h`. The parts for curves and points are left out.

use render_math::*;

use crate::features::KERNEL_FEATURE_SHADOW_LINKING;
use crate::globals::KernelGlobals;
use crate::integrator::state::IntegratorShadowState;
use crate::kernel_data_fetch;
use crate::types::*;

#[inline(always)]
pub fn intersection_ray_valid(ray: &Ray) -> bool {
    /* NOTE: Due to some vectorization code  non-finite origin point might
     * cause lots of false-positive intersections which will overflow traversal
     * stack.
     * This code is a quick way to perform early output, to avoid crashes in
     * such cases.
     * From production scenes so far it seems it's enough to test first element
     * only.
     * Scene intersection may also called with empty rays for conditional trace
     * calls that evaluate to false, so filter those out.
     */
    isfinite_safe(ray.P.x) && isfinite_safe(ray.D.x) && len_squared(ray.D) != 0.0 && ray.tmin < ray.tmax
}

/// Offset intersection distance by the smallest possible amount, to skip
/// intersections at this distance. This works in cases where the ray start
/// position is unchanged and only tmin is updated, since for self
/// intersection we'll be comparing against the exact same distances.
///
/// Always returns normalized floating point value.
#[inline(always)]
pub fn intersection_t_offset(t: f32) -> f32 {
    /* This is a simplified version of `nextafterf(t, FLT_MAX)`, only dealing with
     * non-negative and finite t. */
    debug_assert!(t >= 0.0 && isfinite_safe(t));

    /* Special handling of zero, which also includes handling of denormal values:
     * always return smallest normalized value. If a denormalized zero is returned
     * it will cause false-positive intersection detection with a distance of 0.
     *
     * The check relies on the fact that comparison of denormal values with zero
     * returns true. */
    if t == 0.0 {
        return FLT_MIN;
    }

    let bits = __float_as_uint(t).wrapping_add(1);
    let result = __uint_as_float(bits);

    /* Assert that the calculated value is indeed considered to be offset from the
     * original value. */
    debug_assert!(result > t);

    result
}

/// Ray offset to avoid self intersection.
///
/// This function can be used to compute a modified ray start position for rays
/// leaving from a surface. This is from:
/// "A Fast and Robust Method for Avoiding Self-Intersection"
/// Ray Tracing Gems, chapter 6.
#[inline]
pub fn ray_offset(P: Float3, Ng: Float3) -> Float3 {
    let int_scale = 256.0;
    let origin = 1.0 / 32.0;
    let float_scale = 1.0 / 65536.0;
    let axis = |P: f32, Ng: f32| {
        let of_i = float_to_int(int_scale * Ng);
        let p_i =
            __int_as_float(__float_as_int(P).wrapping_add(if P < 0.0 { of_i.wrapping_neg() } else { of_i }));
        if fabsf(P) < origin { P + float_scale * Ng } else { p_i }
    };
    make_float3(axis(P.x, Ng.x), axis(P.y, Ng.y), axis(P.z, Ng.z))
}

/// The order `intersect_volume_stack` sorts by (`qsort` in the original, with -1, 0, 1).
#[inline(always)]
pub fn intersections_compare(a: &Intersection, b: &Intersection) -> core::cmp::Ordering {
    if a.t < b.t {
        return core::cmp::Ordering::Less;
    }
    if a.t > b.t {
        return core::cmp::Ordering::Greater;
    }
    core::cmp::Ordering::Equal
}

/// `qsort(hits, .., intersections_compare)`: the C library of the original (glibc) merges, so hits at equal distance
/// keep their order, as here.
pub fn sort_intersections(hits: &mut [Intersection]) {
    #[cfg(not(target_arch = "nvptx64"))]
    hits.sort_by(intersections_compare);
    /* `core` has no sort that keeps the order of equal ones. There are only a few hits here. */
    #[cfg(target_arch = "nvptx64")]
    for i in 1..hits.len() {
        let mut j = i;
        while j > 0 && intersections_compare(&hits[j - 1], &hits[j]).is_gt() {
            hits.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// For subsurface scattering, only sorting a small amount of intersections
/// so bubble sort is fine for CPU and GPU. Sorts by distance, together with the normals.
#[inline]
pub fn sort_intersections_and_normals(hits: &mut [Intersection], Ng: &mut [Float3], mut num_hits: u32) {
    debug_assert!(num_hits > 0);
    loop {
        let mut swapped = false;
        for j in 0..num_hits as usize - 1 {
            if hits[j].t > hits[j + 1].t {
                hits.swap(j, j + 1);
                Ng.swap(j, j + 1);
                swapped = true;
            }
        }
        num_hits -= 1;
        if !swapped {
            break;
        }
    }
}

/* Utility to quickly get flags from an intersection. */

#[inline(always)]
pub fn intersection_get_shader_flags(kg: &KernelGlobals, prim: i32, type_: i32) -> i32 {
    let shader = intersection_get_shader_from_isect_prim(kg, prim, type_);

    kernel_data_fetch!(kg, shaders, shader).flags
}

#[inline(always)]
pub fn intersection_get_shader_from_isect_prim(kg: &KernelGlobals, prim: i32, isect_type: i32) -> i32 {
    let mut shader = 0;

    if (isect_type & PRIMITIVE_TRIANGLE) != 0 {
        shader = kernel_data_fetch!(kg, tri_shader, prim) as i32;
    }

    shader & SHADER_MASK
}

#[inline(always)]
pub fn intersection_get_shader(kg: &KernelGlobals, isect: &Intersection) -> i32 {
    intersection_get_shader_from_isect_prim(kg, isect.prim, isect.type_)
}

#[inline(always)]
pub fn intersection_get_object_flags(kg: &KernelGlobals, isect: &Intersection) -> u32 {
    kernel_data_fetch!(kg, object_flag, isect.object)
}

#[inline(always)]
pub fn intersection_skip_self(self_: &RaySelfPrimitives, object: i32, prim: i32) -> bool {
    (self_.prim == prim) && (self_.object == object)
}

#[inline(always)]
pub fn intersection_skip_self_shadow(self_: &RaySelfPrimitives, object: i32, prim: i32) -> bool {
    ((self_.prim == prim) && (self_.object == object))
        || ((self_.light_prim == prim) && (self_.light_object == object))
}

#[inline(always)]
pub fn intersection_skip_self_local(self_: &RaySelfPrimitives, prim: i32) -> bool {
    self_.prim == prim
}

#[inline(always)]
pub fn ray_get_shadow_set_membership(kg: &KernelGlobals, self_: &RaySelfPrimitives) -> u64 {
    if self_.light_object != OBJECT_NONE {
        return kernel_data_fetch!(kg, objects, self_.light_object).shadow_set_membership;
    }

    LIGHT_LINK_MASK_ALL
}

#[inline(always)]
pub fn intersection_skip_shadow_link(kg: &KernelGlobals, self_: &RaySelfPrimitives, isect_object: i32) -> bool {
    if (kg.data.kernel_features & KERNEL_FEATURE_SHADOW_LINKING) == 0 {
        return false;
    }

    let set_membership = ray_get_shadow_set_membership(kg, self_);
    if set_membership == LIGHT_LINK_MASK_ALL {
        return false;
    }

    let blocker_set = kernel_data_fetch!(kg, objects, isect_object).blocker_shadow_set;
    ((1u64 << blocker_set) & set_membership) == 0
}

/// Check whether an intersection denoted by its object and primitive is to be skipped due to it
/// being already recoded.
/// The situation when primitive is already recoded happens when BVH spatial splits are used.
#[inline(always)]
pub fn intersection_skip_shadow_already_recoded(
    state: &IntegratorShadowState,
    object: i32,
    prim: i32,
    num_hits: u32,
) -> bool {
    let num_recorded_hits = min(num_hits as usize, INTEGRATOR_SHADOW_ISECT_SIZE);
    state.shadow_isect[..num_recorded_hits].iter().any(|isect| object == isect.object && prim == isect.prim)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(t: f32, prim: i32) -> Intersection {
        Intersection { t, prim, ..Default::default() }
    }

    #[test]
    fn equal_distances_keep_their_order() {
        let mut hits = [3.0, 1.0, 3.0, 0.0, 1.0, -0.0, 7.0, 3.0].map(|t| hit(t, 0));
        for (i, h) in hits.iter_mut().enumerate() {
            h.prim = i as i32;
        }
        sort_intersections(&mut hits);
        assert_eq!(hits.map(|h| h.prim), [3, 5, 1, 4, 0, 2, 7, 6]);
        sort_intersections(&mut []);
    }

    #[test]
    fn normals_go_with_their_hits() {
        let mut hits = [hit(3.0, 0), hit(2.0, 1), hit(1.0, 2), hit(0.0, 3)];
        let mut Ng = [0.0, 1.0, 2.0, 3.0].map(make_float3_f);
        sort_intersections_and_normals(&mut hits, &mut Ng, 3);
        assert_eq!(hits.map(|h| h.prim), [2, 1, 0, 3]);
        assert_eq!(Ng.map(|n| n.x), [2.0, 1.0, 0.0, 3.0]);
        sort_intersections_and_normals(&mut hits, &mut Ng, 1);
        assert_eq!(hits.map(|h| h.prim), [2, 1, 0, 3]);
    }

    #[test]
    fn next_distance() {
        assert_eq!(intersection_t_offset(0.0), FLT_MIN);
        assert_eq!(intersection_t_offset(1.0), 1.0 + FLT_EPSILON);
    }
}
