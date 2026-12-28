/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/motion_triangle_intersect.h`.
//!
//! Ray intersection. We simply compute the vertex positions at the given ray time and do a ray intersection with the
//! resulting triangle.

use render_math::*;

use crate::geom::geom_intersect::local_intersect_get_record_index;
use crate::geom::motion_triangle::motion_triangle_vertices;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

#[inline(always)]
pub fn motion_triangle_intersect(
    kg: &KernelGlobals,
    isect: &mut Intersection,
    P: Float3,
    dir: Float3,
    tmin: f32,
    tmax: f32,
    time: f32,
    visibility: u32,
    object: i32,
    prim: i32,
    prim_addr: i32,
) -> bool {
    /* Get vertex locations for intersection. */
    let mut verts = [zero_float3(); 3];
    motion_triangle_vertices(kg, object, prim, time, &mut verts);
    /* Ray-triangle intersection, unoptimized. */
    let (mut t, mut u, mut v) = (0.0, 0.0, 0.0);
    if ray_triangle_intersect(P, dir, tmin, tmax, verts[0], verts[1], verts[2], &mut u, &mut v, &mut t) {
        /* Visibility flag test. we do it here under the assumption that most triangles are culled by
         * node flags. */
        if (kernel_data_fetch!(kg, prim_visibility, prim_addr) & visibility) != 0 {
            isect.t = t;
            isect.u = u;
            isect.v = v;
            isect.prim = prim;
            isect.object = object;
            isect.type_ = PRIMITIVE_MOTION_TRIANGLE;
            return true;
        }
    }
    false
}

/// Special ray intersection routines for local intersections. In that case we
/// only want to intersect with primitives in the same object, and if case of
/// multiple hits we pick a single random primitive as the intersection point.
/// Returns whether traversal should be stopped.
#[inline(always)]
pub fn motion_triangle_intersect_local(
    kg: &KernelGlobals,
    local_isect: &mut LocalIntersection,
    P: Float3,
    dir: Float3,
    time: f32,
    object: i32,
    prim: i32,
    tmin: f32,
    tmax: f32,
    lcg_state: Option<&mut u32>,
    max_hits: i32,
) -> bool {
    /* Get vertex locations for intersection. */
    let mut verts = [zero_float3(); 3];
    motion_triangle_vertices(kg, object, prim, time, &mut verts);
    /* Ray-triangle intersection, unoptimized. */
    let (mut t, mut u, mut v) = (0.0, 0.0, 0.0);
    if !ray_triangle_intersect(P, dir, tmin, tmax, verts[0], verts[1], verts[2], &mut u, &mut v, &mut t) {
        return false;
    }

    /* If no actual hit information is requested, just return here. */
    if max_hits == 0 {
        return true;
    }

    let hit_index = local_intersect_get_record_index(local_isect, t, lcg_state, max_hits);
    if hit_index == -1 {
        return false;
    }

    /* Record intersection. */
    let isect = &mut local_isect.hits[hit_index as usize];
    isect.t = t;
    isect.u = u;
    isect.v = v;
    isect.prim = prim;
    isect.object = object;
    isect.type_ = PRIMITIVE_MOTION_TRIANGLE;

    /* Record geometric normal. */
    local_isect.Ng[hit_index as usize] = normalize(cross(verts[1] - verts[0], verts[2] - verts[0]));

    false
}
