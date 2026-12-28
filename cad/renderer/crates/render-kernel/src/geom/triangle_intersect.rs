/* SPDX-FileCopyrightText: 2014-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/triangle_intersect.h`.
//!
//! Triangle/Ray intersections.

use render_math::*;

use crate::geom::geom_intersect::local_intersect_get_record_index;
use crate::geom::object::*;
use crate::geom::triangle::*;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

#[inline(always)]
pub fn triangle_intersect(
    kg: &KernelGlobals,
    isect: &mut Intersection,
    P: Float3,
    dir: Float3,
    tmin: f32,
    tmax: f32,
    visibility: u32,
    object: i32,
    prim: i32,
    prim_addr: i32,
) -> bool {
    let position_offset = kernel_data_fetch!(kg, objects, object).position_offset;
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, prim);
    let [tri_a, tri_b, tri_c] = tri_verts_fetch(kg, position_offset, tri_vindex);

    let (mut t, mut u, mut v) = (0.0, 0.0, 0.0);
    if ray_triangle_intersect(P, dir, tmin, tmax, tri_a, tri_b, tri_c, &mut u, &mut v, &mut t) {
        /* Visibility flag test. we do it here under the assumption that most triangles are culled by
         * node flags. */
        if (kernel_data_fetch!(kg, prim_visibility, prim_addr) & visibility) != 0 {
            isect.object = object;
            isect.prim = prim;
            isect.type_ = PRIMITIVE_TRIANGLE;
            isect.u = u;
            isect.v = v;
            isect.t = t;
            return true;
        }
    }
    false
}

/// Special ray intersection routines for subsurface scattering. In that case we
/// only want to intersect with primitives in the same object, and if case of
/// multiple hits we pick a single random primitive as the intersection point.
/// Returns whether traversal should be stopped.
#[inline(always)]
pub fn triangle_intersect_local(
    kg: &KernelGlobals,
    local_isect: &mut LocalIntersection,
    P: Float3,
    dir: Float3,
    object: i32,
    prim: i32,
    tmin: f32,
    tmax: f32,
    lcg_state: Option<&mut u32>,
    max_hits: i32,
) -> bool {
    let position_offset = kernel_data_fetch!(kg, objects, object).position_offset;
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, prim);
    let [tri_a, tri_b, tri_c] = tri_verts_fetch(kg, position_offset, tri_vindex);

    let (mut t, mut u, mut v) = (0.0, 0.0, 0.0);
    if !ray_triangle_intersect(P, dir, tmin, tmax, tri_a, tri_b, tri_c, &mut u, &mut v, &mut t) {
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
    isect.prim = prim;
    isect.object = object;
    isect.type_ = PRIMITIVE_TRIANGLE;
    isect.u = u;
    isect.v = v;
    isect.t = t;

    /* Record geometric normal. */
    local_isect.Ng[hit_index as usize] = normalize(cross(tri_b - tri_a, tri_c - tri_a));

    false
}

/// Use the barycentric coordinates to get the intersection location
#[inline(always)]
pub fn triangle_point_from_uv(kg: &KernelGlobals, sd: &ShaderData, isect_prim: i32, u: f32, v: f32) -> Float3 {
    let position_offset = kernel_data_fetch!(kg, objects, sd.object).position_offset;
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, isect_prim);
    let verts = tri_verts_fetch(kg, position_offset, tri_vindex);

    triangle_point_from_uv_and_verts(kg, sd, u, v, &verts)
}

/// Use the barycentric coordinates to get the intersection location,
/// but with vertex coordinates specified.
#[inline(always)]
pub fn triangle_point_from_uv_and_verts(
    kg: &KernelGlobals,
    sd: &ShaderData,
    u: f32,
    v: f32,
    verts: &[Float3; 3],
) -> Float3 {
    /* This appears to give slightly better precision than interpolating with w = (1 - u - v). */
    let mut P = verts[0] + u * (verts[1] - verts[0]) + v * (verts[2] - verts[0]);

    if (sd.object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
        let tfm = object_get_transform(kg, sd);
        P = transform_point(&tfm, P);
    }

    P
}

#[inline(always)]
pub fn triangle_shader_setup(kg: &KernelGlobals, sd: &mut ShaderData) {
    sd.shader = kernel_data_fetch!(kg, tri_shader, sd.prim) as i32;

    sd.P = triangle_point_from_uv(kg, sd, sd.prim, sd.u, sd.v);

    /* Normals. */
    let Ng = triangle_normal(kg, sd);
    sd.Ng = Ng;
    sd.N = Ng;

    /* Smooth normal. */
    if (sd.shader & SHADER_SMOOTH_NORMAL) != 0 {
        sd.N = triangle_smooth_normal(kg, Ng, sd.object, sd.object_flag as i32, sd.prim, sd.u, sd.v);
    }

    /* dPdu/dPdv */
    triangle_dPdudv(kg, sd.object, sd.prim, &mut sd.dPdu, &mut sd.dPdv);
}
