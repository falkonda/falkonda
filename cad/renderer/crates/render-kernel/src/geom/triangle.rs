/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/triangle.h`.
//!
//! Basic triangle with 3 vertices is used to represent mesh surfaces.

use core::ops::{Add, Mul, Sub};

use render_math::*;

use crate::geom::attribute::*;
use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::types::*;

/// Evaluate a quantity at barycentric coordinates u, v, given the values at three triangle
/// vertices.
#[inline(always)]
pub fn triangle_interpolate<T>(u: f32, v: f32, f0: T, f1: T, f2: T) -> T
where
    T: Copy + Add<Output = T>,
    f32: Mul<T, Output = T>,
{
    (1.0 - u - v) * f0 + u * f1 + v * f2
}

/// The three corners of a triangle. `position_offset` is that of the object. In the original every function reads them
/// itself.
#[inline(always)]
pub(crate) fn tri_verts_fetch(kg: &KernelGlobals, position_offset: i32, tri_vindex: Uint3) -> [Float3; 3] {
    let position_offset = position_offset as usize;
    [
        kg.tri_verts[position_offset + tri_vindex.x as usize].into(),
        kg.tri_verts[position_offset + tri_vindex.y as usize].into(),
        kg.tri_verts[position_offset + tri_vindex.z as usize].into(),
    ]
}

/// Normal on triangle.
#[inline(always)]
pub fn triangle_normal(kg: &KernelGlobals, sd: &ShaderData) -> Float3 {
    /* load triangle vertices */
    let position_offset = kernel_data_fetch!(kg, objects, sd.object).position_offset;
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, sd.prim);
    let [v0, v1, v2] = tri_verts_fetch(kg, position_offset, tri_vindex);

    /* return normal */
    if object_negative_scale_applied(sd.object_flag) {
        return normalize(cross(v2 - v0, v1 - v0));
    }
    normalize(cross(v1 - v0, v2 - v0))
}

/// Face normal of undisplaced triangle, from vertex positions stored as attribute.
#[inline]
pub fn triangle_face_normal_undisplaced(kg: &KernelGlobals, sd: &ShaderData, position_attr_offset: i32) -> Float3 {
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, sd.prim);
    let fetch = |i: u32| attribute_data_fetch::<Float3>(kg, ATTR_ELEMENT_VERTEX, position_attr_offset + i as i32);
    let v0 = fetch(tri_vindex.x);
    let v1 = fetch(tri_vindex.y);
    let v2 = fetch(tri_vindex.z);

    if object_negative_scale_applied(sd.object_flag) {
        return normalize(cross(v2 - v0, v1 - v0));
    }
    normalize(cross(v1 - v0, v2 - v0))
}

/// Point and normal on triangle.
#[inline]
pub fn triangle_point_normal(
    kg: &KernelGlobals,
    object: i32,
    prim: i32,
    u: f32,
    v: f32,
    P: &mut Float3,
    Ng: &mut Float3,
    shader: &mut i32,
) {
    /* load triangle vertices */
    let position_offset = kernel_data_fetch!(kg, objects, object).position_offset;
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, prim);
    let [v0, v1, v2] = tri_verts_fetch(kg, position_offset, tri_vindex);

    /* compute point */
    let w = 1.0 - u - v;
    *P = w * v0 + u * v1 + v * v2;
    /* get object flags */
    let object_flag = kernel_data_fetch!(kg, object_flag, object);
    /* compute normal */
    if object_negative_scale_applied(object_flag) {
        *Ng = normalize(cross(v2 - v0, v1 - v0));
    } else {
        *Ng = normalize(cross(v1 - v0, v2 - v0));
    }
    /* shader */
    *shader = kernel_data_fetch!(kg, tri_shader, prim) as i32;
}

/// Triangle vertex locations
#[inline]
pub fn triangle_vertices(kg: &KernelGlobals, object: i32, prim: i32, P: &mut [Float3; 3]) {
    let position_offset = kernel_data_fetch!(kg, objects, object).position_offset;
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, prim);
    *P = tri_verts_fetch(kg, position_offset, tri_vindex);
}

/// Where the three normals of a triangle are: at its corners or at its vertices.
#[inline(always)]
fn normal_indices(kg: &KernelGlobals, object_flag: u32, prim: i32) -> (i32, i32, i32) {
    if (object_flag & SD_OBJECT_HAS_CORNER_NORMALS) != 0 {
        (prim * 3, prim * 3 + 1, prim * 3 + 2)
    } else {
        let tri_vindex = kernel_data_fetch!(kg, tri_vindex, prim);
        (tri_vindex.x as i32, tri_vindex.y as i32, tri_vindex.z as i32)
    }
}

/// Triangle vertex locations and vertex normals
#[inline]
pub fn triangle_vertices_and_normals(kg: &KernelGlobals, sd: &ShaderData, P: &mut [Float3; 3], N: &mut [Float3; 3]) {
    let position_offset = kernel_data_fetch!(kg, objects, sd.object).position_offset;
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, sd.prim);
    *P = tri_verts_fetch(kg, position_offset, tri_vindex);

    let normal_offset = kernel_data_fetch!(kg, objects, sd.object).mesh_volume().normal_offset;
    let (i0, i1, i2) = normal_indices(kg, sd.object_flag, sd.prim);

    attribute_data_fetch_normals(kg, normal_offset, i0, i1, i2, N);
}

/// Interpolate smooth vertex normal from vertices
#[inline]
pub fn triangle_smooth_normal(
    kg: &KernelGlobals,
    Ng: Float3,
    object: i32,
    object_flag: i32,
    prim: i32,
    u: f32,
    v: f32,
) -> Float3 {
    let normal_offset = kernel_data_fetch!(kg, objects, object).mesh_volume().normal_offset;
    let (i0, i1, i2) = normal_indices(kg, object_flag as u32, prim);

    let N = safe_normalize(attribute_data_interpolate_normals(kg, normal_offset, i0, i1, i2, u, v));
    if is_zero(N) { Ng } else { N }
}

/// `triangle_smooth_normal(kg, Ng, object, object_flag, prim, u, v, du, dv, N_x, N_y)`: Compute triangle normals at the hit
/// position, and offsetted positions in x and y direction for bump mapping.
#[inline]
pub fn triangle_smooth_normal_d(
    kg: &KernelGlobals,
    Ng: Float3,
    object: i32,
    object_flag: i32,
    prim: i32,
    u: f32,
    v: f32,
    du: differential,
    dv: differential,
    N_x: &mut Float3,
    N_y: &mut Float3,
) -> Float3 {
    let normal_offset = kernel_data_fetch!(kg, objects, object).mesh_volume().normal_offset;
    let (i0, i1, i2) = normal_indices(kg, object_flag as u32, prim);

    let mut n = [zero_float3(); 3];
    attribute_data_fetch_normals(kg, normal_offset, i0, i1, i2, &mut n);

    let N = safe_normalize(triangle_interpolate(u, v, n[0], n[1], n[2]));
    *N_x = safe_normalize(triangle_interpolate(u + du.dx, v + dv.dx, n[0], n[1], n[2]));
    *N_y = safe_normalize(triangle_interpolate(u + du.dy, v + dv.dy, n[0], n[1], n[2]));

    *N_x = if is_zero(*N_x) { Ng } else { *N_x };
    *N_y = if is_zero(*N_y) { Ng } else { *N_y };
    if is_zero(N) { Ng } else { N }
}

/// Special variation for normal mapping, where we want to match the unnormalized object
/// space interpolation as assumed by normal map baking exactly. An exact match avoids
/// discontinuities across UV seams.
#[inline]
pub fn triangle_smooth_normal_unnormalized_object_space(kg: &KernelGlobals, sd: &ShaderData) -> Float3 {
    let normal_offset = kernel_data_fetch!(kg, objects, sd.object).mesh_volume().normal_offset;
    let (i0, i1, i2) = normal_indices(kg, sd.object_flag, sd.prim);

    let mut n = [zero_float3(); 3];
    attribute_data_fetch_normals(kg, normal_offset, i0, i1, i2, &mut n);

    if (sd.object_flag & SD_OBJECT_TRANSFORM_APPLIED) != 0 {
        object_inverse_normal_transform(kg, sd, &mut n[0]);
        object_inverse_normal_transform(kg, sd, &mut n[1]);
        object_inverse_normal_transform(kg, sd, &mut n[2]);
    }

    let N = safe_normalize(triangle_interpolate(sd.u, sd.v, n[0], n[1], n[2]));
    if is_zero(N) { sd.Ng } else { N }
}

/// Ray differentials on triangle
#[inline]
pub fn triangle_dPdudv(kg: &KernelGlobals, object: i32, prim: i32, dPdu: &mut Float3, dPdv: &mut Float3) {
    /* fetch triangle vertex coordinates */
    let position_offset = kernel_data_fetch!(kg, objects, object).position_offset;
    let tri_vindex = kernel_data_fetch!(kg, tri_vindex, prim);
    let [p0, p1, p2] = tri_verts_fetch(kg, position_offset, tri_vindex);

    /* compute derivatives of P w.r.t. uv */
    *dPdu = p1 - p0;
    *dPdv = p2 - p0;
}

/// Partial derivative of f w.r.t. x, namely ∂f/∂x.
/// f is a function of barycentric coordinates u, v, given by
///       f(u, v) = f1 * u + f2 * v + f0 * (1 - u - v),
/// the derivatives are
///           ∂f/∂u = (f1 - f0), ∂f/∂v = (f2 - f0).
/// The partial derivative in x is
///    ∂f/∂x = ∂f/∂u * ∂u/∂x + ∂f/∂v * ∂v/∂x
///          = (f1 - f0) * du.dx + (f2 - f0) * dv.dx.
#[inline(always)]
pub fn triangle_attribute_dfdx<T>(du: &differential, dv: &differential, f0: T, f1: T, f2: T) -> T
where
    T: Copy + Add<Output = T> + Sub<Output = T>,
    f32: Mul<T, Output = T>,
{
    du.dx * f1 + dv.dx * f2 - (du.dx + dv.dx) * f0
}

/// Partial derivative of f w.r.t. in x, namely ∂f/∂y, similarly computed as ∂f/∂x above.
#[inline(always)]
pub fn triangle_attribute_dfdy<T>(du: &differential, dv: &differential, f0: T, f1: T, f2: T) -> T
where
    T: Copy + Add<Output = T> + Sub<Output = T>,
    f32: Mul<T, Output = T>,
{
    du.dy * f1 + dv.dy * f2 - (du.dy + dv.dy) * f0
}

/// The values at the three corners of the triangle, for attributes of vertices and corners.
#[inline(always)]
fn triangle_attribute_corners<T: AttributeType>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    desc: AttributeDescriptor,
) -> [T; 3] {
    let (i0, i1, i2) = if (desc.element & ATTR_ELEMENT_VERTEX) != 0 {
        let tri_vindex = kernel_data_fetch!(kg, tri_vindex, sd.prim);
        (tri_vindex.x as i32, tri_vindex.y as i32, tri_vindex.z as i32)
    } else {
        /* Corner attributes. */
        let tri = sd.prim * 3;
        (tri, tri + 1, tri + 2)
    };

    attribute_data_fetch_3::<T>(kg, desc.element, desc.offset, i0, i1, i2)
}

/// Read attributes on various triangle elements. `triangle_attribute<T>` for a plain type (float, float3, etc.).
#[inline]
pub fn triangle_attribute<T>(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> T
where
    T: AttributeType + MakeZero + Add<Output = T>,
    f32: Mul<T, Output = T>,
{
    if (desc.element & (ATTR_ELEMENT_VERTEX | ATTR_ELEMENT_CORNER)) != 0 {
        let f = triangle_attribute_corners::<T>(kg, sd, desc);
        return triangle_interpolate(sd.u, sd.v, f[0], f[1], f[2]);
    }

    if (desc.element & ATTR_ELEMENT_FACE) != 0 {
        return attribute_data_fetch::<T>(kg, desc.element, desc.offset + sd.prim);
    }
    make_zero::<T>()
}

/// `triangle_attribute<T>` for a dual type (dual1, dual3, etc.), which includes derivatives.
#[inline]
pub fn triangle_attribute_dual<T>(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> Dual<T>
where
    T: AttributeType + MakeZero + Default + Add<Output = T> + Sub<Output = T>,
    f32: Mul<T, Output = T>,
{
    if (desc.element & (ATTR_ELEMENT_VERTEX | ATTR_ELEMENT_CORNER)) != 0 {
        let f = triangle_attribute_corners::<T>(kg, sd, desc);
        return Dual {
            val: triangle_interpolate(sd.u, sd.v, f[0], f[1], f[2]),
            dx: triangle_attribute_dfdx(&sd.du, &sd.dv, f[0], f[1], f[2]),
            dy: triangle_attribute_dfdy(&sd.du, &sd.dv, f[0], f[1], f[2]),
        };
    }

    if (desc.element & ATTR_ELEMENT_FACE) != 0 {
        return Dual::from_val(attribute_data_fetch::<T>(kg, desc.element, desc.offset + sd.prim));
    }
    make_zero::<Dual<T>>()
}
