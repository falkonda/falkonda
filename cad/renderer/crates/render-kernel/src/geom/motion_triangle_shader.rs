/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/motion_triangle_shader.h`.

use render_math::*;

use crate::geom::motion_triangle::*;
use crate::geom::object::object_negative_scale_applied;
use crate::geom::triangle_intersect::triangle_point_from_uv_and_verts;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

/// Setup of motion triangle specific parts of ShaderData, moved into this one
/// function to more easily share computation of interpolated positions and
/// normals
#[inline(never)]
pub fn motion_triangle_shader_setup(kg: &KernelGlobals, sd: &mut ShaderData) {
    /* Get shader. */
    sd.shader = kernel_data_fetch!(kg, tri_shader, sd.prim) as i32;

    /* Compute motion info. */
    let MotionTriangleInfo { tri_vindex, numsteps, step, t } =
        motion_triangle_compute_info(kg, sd.object, sd.time, sd.prim);

    let mut verts = [zero_float3(); 3];
    let numverts = kernel_data_fetch!(kg, objects, sd.object).numverts;
    motion_triangle_vertices_step(kg, sd.object, tri_vindex, numsteps, numverts, step, t, &mut verts);

    /* Compute refined position. */
    sd.P = triangle_point_from_uv_and_verts(kg, sd, sd.u, sd.v, &verts);
    /* Compute face normal. */
    let Ng = if object_negative_scale_applied(sd.object_flag) {
        normalize(cross(verts[2] - verts[0], verts[1] - verts[0]))
    } else {
        normalize(cross(verts[1] - verts[0], verts[2] - verts[0]))
    };
    sd.Ng = Ng;
    sd.N = Ng;
    /* Compute derivatives of P w.r.t. uv. */
    sd.dPdu = verts[1] - verts[0];
    sd.dPdv = verts[2] - verts[0];
    /* Compute smooth normal. */
    if (sd.shader & SHADER_SMOOTH_NORMAL) != 0 {
        sd.N = motion_triangle_smooth_normal_step(
            kg, Ng, sd.object, sd.prim, tri_vindex, numsteps, step, t, sd.u, sd.v,
        );
    }
}
