/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/motion_triangle.h`.
//!
//! These are stored as regular triangles, plus extra positions and normals at times other than the frame center.
//! Computing the triangle vertex positions or normals at a given ray time is a matter of interpolation of the two steps
//! between which the ray time lies.
//!
//! The extra positions are stored as additional motion steps in ATTR_STD_POSITION, normals in ATTR_STD_VERTEX_NORMAL or
//! ATTR_STD_CORNER_NORMAL.

use render_math::*;

use crate::geom::attribute::*;
use crate::geom::triangle::*;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

/* Time interpolation of vertex positions and normals */

#[inline(always)]
fn motion_triangle_verts_for_step(
    kg: &KernelGlobals,
    tri_vindex: Uint3,
    mut offset: i32,
    numverts: i32,
    numsteps: i32,
    mut step: i32,
    verts: &mut [Float3; 3],
) {
    let center_step = (numsteps - 1) / 2;
    if step == center_step {
        /* Center step: first in the array. */
    } else {
        /* Non-center step, stored after center with center index skipped. */
        if step < center_step {
            step += 1;
        }
        offset += step * numverts;
    }

    *verts = tri_verts_fetch(kg, offset, tri_vindex);
}

#[inline(always)]
fn motion_triangle_normals_for_step(
    kg: &KernelGlobals,
    object: i32,
    object_flag: i32,
    prim: i32,
    tri_vindex: Uint3,
    mut offset: i32,
    numsteps: i32,
    mut step: i32,
    normals: &mut [Float3; 3],
) {
    let corner_normals = (object_flag as u32 & SD_OBJECT_HAS_CORNER_NORMALS) != 0;
    let center_step = (numsteps - 1) / 2;
    if step == center_step {
        /* Center step: first in the array. */
    } else {
        /* Non-center step: stored after center with center index skipped. */
        let stride = if corner_normals {
            kernel_data_fetch!(kg, objects, object).mesh_volume().num_prims * 3
        } else {
            kernel_data_fetch!(kg, objects, object).numverts
        };
        if step < center_step {
            step += 1;
        }
        offset += step * stride;
    }

    let (i0, i1, i2) = if corner_normals {
        (prim * 3, prim * 3 + 1, prim * 3 + 2)
    } else {
        (tri_vindex.x as i32, tri_vindex.y as i32, tri_vindex.z as i32)
    };

    attribute_data_fetch_normals(kg, offset, i0, i1, i2, normals);
}

/// What `motion_triangle_compute_info` finds out: the corners, the number of steps, the step before `time` and how far
/// `time` lies between it and the next.
#[derive(Clone, Copy)]
pub(crate) struct MotionTriangleInfo {
    pub tri_vindex: Uint3,
    pub numsteps: i32,
    pub step: i32,
    pub t: f32,
}

#[inline(always)]
pub(crate) fn motion_triangle_compute_info(
    kg: &KernelGlobals,
    object: i32,
    time: f32,
    prim: i32,
) -> MotionTriangleInfo {
    /* Get object motion info. */
    let numsteps = kernel_data_fetch!(kg, objects, object).num_geom_steps as i32;

    /* Figure out which steps we need to fetch and their interpolation factor. */
    let maxstep = numsteps - 1;
    let step = min(float_to_int(time * maxstep as f32), maxstep - 1);
    let t = time * maxstep as f32 - step as f32;

    /* Get triangle indices. */
    MotionTriangleInfo { tri_vindex: kernel_data_fetch!(kg, tri_vindex, prim), numsteps, step, t }
}

/// `motion_triangle_vertices(kg, object, tri_vindex, numsteps, numverts, step, t, verts)`
#[inline(always)]
pub fn motion_triangle_vertices_step(
    kg: &KernelGlobals,
    object: i32,
    tri_vindex: Uint3,
    numsteps: i32,
    numverts: i32,
    step: i32,
    t: f32,
    verts: &mut [Float3; 3],
) {
    /* Fetch vertex coordinates. */
    let offset = kernel_data_fetch!(kg, objects, object).position_offset;
    let mut next_verts = [zero_float3(); 3];
    motion_triangle_verts_for_step(kg, tri_vindex, offset, numverts, numsteps, step, verts);
    motion_triangle_verts_for_step(kg, tri_vindex, offset, numverts, numsteps, step + 1, &mut next_verts);

    /* Interpolate between steps. */
    verts[0] = (1.0 - t) * verts[0] + t * next_verts[0];
    verts[1] = (1.0 - t) * verts[1] + t * next_verts[1];
    verts[2] = (1.0 - t) * verts[2] + t * next_verts[2];
}

/// `motion_triangle_vertices(kg, object, prim, time, verts)`
#[inline(always)]
pub fn motion_triangle_vertices(kg: &KernelGlobals, object: i32, prim: i32, time: f32, verts: &mut [Float3; 3]) {
    let MotionTriangleInfo { tri_vindex, numsteps, step, t } = motion_triangle_compute_info(kg, object, time, prim);

    let numverts = kernel_data_fetch!(kg, objects, object).numverts;
    motion_triangle_vertices_step(kg, object, tri_vindex, numsteps, numverts, step, t, verts);
}

#[inline(always)]
fn motion_triangle_normals(
    kg: &KernelGlobals,
    object: i32,
    prim: i32,
    tri_vindex: Uint3,
    numsteps: i32,
    step: i32,
    t: f32,
    normals: &mut [Float3; 3],
) {
    /* Fetch normals. */
    let object_flag = kernel_data_fetch!(kg, object_flag, object) as i32;
    let offset = kernel_data_fetch!(kg, objects, object).mesh_volume().normal_offset;
    let mut next_normals = [zero_float3(); 3];
    motion_triangle_normals_for_step(kg, object, object_flag, prim, tri_vindex, offset, numsteps, step, normals);
    motion_triangle_normals_for_step(
        kg,
        object,
        object_flag,
        prim,
        tri_vindex,
        offset,
        numsteps,
        step + 1,
        &mut next_normals,
    );

    /* Interpolate between steps. */
    normals[0] = normalize((1.0 - t) * normals[0] + t * next_normals[0]);
    normals[1] = normalize((1.0 - t) * normals[1] + t * next_normals[1]);
    normals[2] = normalize((1.0 - t) * normals[2] + t * next_normals[2]);
}

#[inline]
pub fn motion_triangle_vertices_and_normals(
    kg: &KernelGlobals,
    sd: &ShaderData,
    verts: &mut [Float3; 3],
    normals: &mut [Float3; 3],
) {
    let object = sd.object;
    let MotionTriangleInfo { tri_vindex, numsteps, step, t } =
        motion_triangle_compute_info(kg, object, sd.time, sd.prim);

    let numverts = kernel_data_fetch!(kg, objects, object).numverts;
    motion_triangle_vertices_step(kg, object, tri_vindex, numsteps, numverts, step, t, verts);
    motion_triangle_normals(kg, object, sd.prim, tri_vindex, numsteps, step, t, normals);
}

/// `motion_triangle_smooth_normal(kg, Ng, object, prim, tri_vindex, numsteps, step, t, u, v)`
#[inline]
pub fn motion_triangle_smooth_normal_step(
    kg: &KernelGlobals,
    Ng: Float3,
    object: i32,
    prim: i32,
    tri_vindex: Uint3,
    numsteps: i32,
    step: i32,
    t: f32,
    u: f32,
    v: f32,
) -> Float3 {
    let mut normals = [zero_float3(); 3];
    motion_triangle_normals(kg, object, prim, tri_vindex, numsteps, step, t, &mut normals);

    /* Interpolate between normals. */
    let w = 1.0 - u - v;
    let N = safe_normalize(w * normals[0] + u * normals[1] + v * normals[2]);

    if is_zero(N) { Ng } else { N }
}

/// `motion_triangle_smooth_normal(kg, Ng, object, prim, u, v, time)`
#[inline]
pub fn motion_triangle_smooth_normal(
    kg: &KernelGlobals,
    Ng: Float3,
    object: i32,
    prim: i32,
    u: f32,
    v: f32,
    time: f32,
) -> Float3 {
    let MotionTriangleInfo { tri_vindex, numsteps, step, t } = motion_triangle_compute_info(kg, object, time, prim);

    motion_triangle_smooth_normal_step(kg, Ng, object, prim, tri_vindex, numsteps, step, t, u, v)
}

/// `motion_triangle_smooth_normal(kg, Ng, object, prim, time, u, v, du, dv, N_x, N_y)`: Compute motion triangle normals
/// at the hit position, and offsetted positions in x and y direction for bump mapping.
#[inline]
pub fn motion_triangle_smooth_normal_d(
    kg: &KernelGlobals,
    Ng: Float3,
    object: i32,
    prim: i32,
    time: f32,
    u: f32,
    v: f32,
    du: differential,
    dv: differential,
    N_x: &mut Float3,
    N_y: &mut Float3,
) -> Float3 {
    let MotionTriangleInfo { tri_vindex, numsteps, step, t } = motion_triangle_compute_info(kg, object, time, prim);

    let mut n = [zero_float3(); 3];
    motion_triangle_normals(kg, object, prim, tri_vindex, numsteps, step, t, &mut n);

    let N = safe_normalize(triangle_interpolate(u, v, n[0], n[1], n[2]));
    *N_x = safe_normalize(triangle_interpolate(u + du.dx, v + dv.dx, n[0], n[1], n[2]));
    *N_y = safe_normalize(triangle_interpolate(u + du.dy, v + dv.dy, n[0], n[1], n[2]));

    *N_x = if is_zero(*N_x) { Ng } else { *N_x };
    *N_y = if is_zero(*N_y) { Ng } else { *N_y };
    if is_zero(N) { Ng } else { N }
}
