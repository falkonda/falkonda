/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/triangle.h`.

use render_math::*;

use crate::geom::motion_triangle::*;
use crate::geom::object::*;
use crate::geom::triangle::*;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::light::common::*;
use crate::types::*;

/// returns true if the triangle is has motion blur or an instancing transform applied
#[inline(always)]
pub fn triangle_world_space_vertices(
    kg: &KernelGlobals,
    object: i32,
    prim: i32,
    time: f32,
    V: &mut [Float3; 3],
) -> bool {
    let mut has_motion = false;
    let object_flag = kernel_data_fetch!(kg, object_flag, object);

    if (object_flag & SD_OBJECT_HAS_VERTEX_MOTION) != 0 && time >= 0.0 {
        motion_triangle_vertices(kg, object, prim, time, V);
        has_motion = true;
    } else {
        triangle_vertices(kg, object, prim, V);
    }

    if (object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
        let object_time = if time >= 0.0 { time } else { 0.5 };
        let tfm = object_fetch_transform_motion_test(kg, object, object_time, None);
        V[0] = transform_point(&tfm, V[0]);
        V[1] = transform_point(&tfm, V[1]);
        V[2] = transform_point(&tfm, V[2]);
        has_motion = true;
    }
    has_motion
}

#[inline(always)]
pub fn triangle_light_pdf_area_sampling(Ng: Float3, I: Float3, t: f32) -> f32 {
    let cos_pi = fabsf(dot(Ng, I));

    if cos_pi == 0.0 {
        return 0.0;
    }

    t * t / cos_pi
}

#[inline(always)]
pub fn triangle_light_pdf(kg: &KernelGlobals, sd: &ShaderData, t: f32) -> f32 {
    /* A naive heuristic to decide between costly solid angle sampling
     * and simple area sampling, comparing the distance to the triangle plane
     * to the length of the edges of the triangle. */

    let mut V = [zero_float3(); 3];
    let has_motion = triangle_world_space_vertices(kg, sd.object, sd.prim, sd.time, &mut V);

    let e0 = V[1] - V[0];
    let e1 = V[2] - V[0];
    let e2 = V[2] - V[1];
    let longest_edge_squared = max(len_squared(e0), max(len_squared(e1), len_squared(e2)));
    let N = cross(e0, e1);
    let distance_to_plane = fabsf(dot(N, sd.wi * t)) / dot(N, N);
    let area = 0.5 * len(N);

    let mut pdf;

    if longest_edge_squared > distance_to_plane * distance_to_plane {
        /* sd contains the point on the light source
         * calculate Px, the point that we're shading */
        let Px = sd.P + sd.wi * t;

        let A = safe_normalize(V[0] - Px);
        let B = safe_normalize(V[1] - Px);
        let C = safe_normalize(V[2] - Px);

        let solid_angle = 2.0 * fast_atan2f(fabsf(dot(A, cross(B, C))), 1.0 + dot(B, C) + dot(A, C) + dot(A, B));

        /* distribution_pdf_triangles is calculated over triangle area, but we're not sampling over
         * its area */
        if solid_angle == 0.0 {
            return 0.0;
        }
        pdf = 1.0 / solid_angle;
    } else {
        if area == 0.0 {
            return 0.0;
        }

        pdf = triangle_light_pdf_area_sampling(sd.Ng, sd.wi, t) / area;
    }

    /* Belongs in distribution.h but can reuse computations here. */
    if kg.data.integrator.use_light_tree == 0 {
        let mut distribution_area = area;

        if has_motion && area != 0.0 {
            /* For motion blur need area of triangle at fixed time as used in the CDF. */
            triangle_world_space_vertices(kg, sd.object, sd.prim, -1.0, &mut V);
            distribution_area = triangle_area(V[0], V[1], V[2]);
        }

        pdf *= distribution_area * kg.data.integrator.distribution_pdf_triangles;
    }

    pdf
}

#[inline(always)]
pub fn triangle_light_sample<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    prim: i32,
    object: i32,
    rand: Float2,
    time: f32,
    ls: &mut LightSample,
    P: Float3,
) -> bool {
    /* A naive heuristic to decide between costly solid angle sampling
     * and simple area sampling, comparing the distance to the triangle plane
     * to the length of the edges of the triangle. */

    let mut V = [zero_float3(); 3];
    let has_motion = triangle_world_space_vertices(kg, object, prim, time, &mut V);

    let e0 = V[1] - V[0];
    let e1 = V[2] - V[0];
    let e2 = V[2] - V[1];
    let longest_edge_squared = max(len_squared(e0), max(len_squared(e1), len_squared(e2)));
    let mut N0 = cross(e0, e1);
    /* Flip normal if necessary. */
    let object_flag = kernel_data_fetch!(kg, object_flag, object);
    if (object_flag & SD_OBJECT_NEGATIVE_SCALE) != 0 {
        N0 = -N0;
    }

    /* Do not draw samples from the side without MIS. */
    ls.shader = kernel_data_fetch!(kg, tri_shader, prim) as i32;
    let distance_to_plane = dot(N0, V[0] - P) / dot(N0, N0);
    let ls_shader_flag = kernel_data_fetch!(kg, shaders, ls.shader & SHADER_MASK).flags;
    if !IN_VOLUME_SEGMENT && (ls_shader_flag & if distance_to_plane > 0.0 { SD_MIS_BACK } else { SD_MIS_FRONT }) == 0 {
        return false;
    }

    let mut Nl = 0.0;
    ls.Ng = safe_normalize_len(N0, &mut Nl).into();
    let area = 0.5 * Nl;

    ls.eval_fac = 1.0;
    ls.object = object;
    ls.prim = prim;
    ls.shader |= SHADER_USE_MIS;
    ls.type_ = LIGHT_TRIANGLE;
    ls.group = object_lightgroup(kg, object);

    if !IN_VOLUME_SEGMENT && (longest_edge_squared > distance_to_plane * distance_to_plane) {
        /* A modified version of James Arvo, "Stratified Sampling of Spherical Triangles"
         * http://www.graphics.cornell.edu/pubs/1995/Arv95c.pdf */

        /* Project the triangle to the unit sphere and calculate the three unit vector that spans the
         * spherical triangle. */
        let A = safe_normalize(V[0] - P);
        let B = safe_normalize(V[1] - P);
        let C = safe_normalize(V[2] - P);

        let cos_a = dot(B, C);
        let cos_b = dot(A, C);
        let cos_c = dot(A, B);

        let mixed_product = fabsf(dot(A, cross(B, C)));

        /* The area of the spherical triangle is equal to the subtended solid angle. */
        let solid_angle = 2.0 * fast_atan2f(mixed_product, 1.0 + cos_a + cos_b + cos_c);

        /* Compute the angle at A. */
        let cos_alpha = dot(safe_normalize(cross(A, B)), safe_normalize(cross(A, C)));
        let sin_alpha = sin_from_cos(cos_alpha);
        let alpha = safe_acosf(cos_alpha);

        /* Select a random sub-area of the spherical triangle and calculate the third vertex C_ of that
         * new triangle. */
        let A_hat = rand.x * solid_angle;
        let mut sin_phi = 0.0;
        let mut cos_phi = 0.0;
        fast_sincosf(A_hat - alpha, &mut sin_phi, &mut cos_phi);
        let u = cos_phi - cos_alpha;
        let v = sin_phi + sin_alpha * cos_c;
        let num = (v * cos_phi - u * sin_phi) * cos_alpha - v;
        let den = (v * sin_phi + u * cos_phi) * sin_alpha;
        let q = if den == 0.0 { 1.0 } else { num / den };

        let U = safe_normalize(C - cos_b * A);
        let C_ = safe_normalize(q * A + sin_from_cos(q) * U);

        /* Finally, select a random point along the edge of the new triangle
         * That point on the spherical triangle is the sampled ray direction */
        let z = 1.0 - rand.y * (1.0 - dot(C_, B));
        ls.D = z * B + sin_from_cos(z) * safe_normalize(C_ - dot(C_, B) * B);

        /* calculate intersection with the planar triangle */
        let mut unused_u = 0.0;
        let mut unused_v = 0.0;
        if !ray_triangle_intersect(P, ls.D, 0.0, FLT_MAX, V[0], V[1], V[2], &mut unused_u, &mut unused_v, &mut ls.t) {
            ls.pdf = 0.0;
            return false;
        }

        ls.P = P + ls.D * ls.t;

        /* distribution_pdf_triangles is calculated over triangle area, but we're sampling over solid
         * angle */
        if solid_angle == 0.0 {
            ls.pdf = 0.0;
            return false;
        }
        ls.pdf = 1.0 / solid_angle;
    } else {
        if area == 0.0 {
            return false;
        }

        /* compute random point in triangle. From Eric Heitz's "A Low-Distortion Map Between Triangle
         * and Square" */
        let mut u = rand.x;
        let mut v = rand.y;
        if v > u {
            u *= 0.5;
            v -= u;
        } else {
            v *= 0.5;
            u -= v;
        }

        let t = 1.0 - u - v;
        ls.P = t * V[0] + u * V[1] + v * V[2];
        /* compute incoming direction, distance and pdf */
        ls.D = normalize_len(ls.P - P, &mut ls.t);
        ls.pdf = triangle_light_pdf_area_sampling(ls.Ng.into(), -ls.D, ls.t) / area;
    }

    /* Belongs in distribution.h but can reuse computations here. */
    if kg.data.integrator.use_light_tree == 0 {
        let mut distribution_area = area;

        if has_motion && area != 0.0 {
            /* For motion blur need area of triangle at fixed time as used in the CDF. */
            triangle_world_space_vertices(kg, object, prim, -1.0, &mut V);
            distribution_area = triangle_area(V[0], V[1], V[2]);
        }

        ls.pdf_selection = distribution_area * kg.data.integrator.distribution_pdf_triangles;
    }

    ls.pdf > 0.0
}

/// Find the ray segment lit by the triangle light.
#[inline(always)]
pub fn triangle_light_valid_ray_segment(
    kg: &KernelGlobals,
    P: Float3,
    D: Float3,
    t_range: &mut Interval<f32>,
    ls: &LightSample,
) -> bool {
    let shader_flag = kernel_data_fetch!(kg, shaders, ls.shader & SHADER_MASK).flags;
    const SD_MIS_BOTH: i32 = SD_MIS_BACK | SD_MIS_FRONT;
    if (shader_flag & SD_MIS_BOTH) == SD_MIS_BOTH {
        /* Both sides are sampled, the complete ray segment is visible. */
        return true;
    }

    /* Only one side is sampled, intersect the ray and the triangle light plane to find the visible
     * ray segment. Flip normal if Emission Sampling is set to back. */
    let N: Float3 = ls.Ng.into();
    ray_plane_intersect(if (shader_flag & SD_MIS_BACK) != 0 { -N } else { N }, P, D, t_range)
}

#[inline(always)]
pub fn triangle_light_tree_parameters<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
    kemitter: &KernelLightTreeEmitter,
    centroid: Float3,
    P: Float3,
    N: Float3,
    bcone: &KernelBoundingCone,
    cos_theta_u: &mut f32,
    distance: &mut Float2,
    point_to_centroid: &mut Float3,
) -> bool {
    /* TODO: a cheap substitute for minimal distance between point and primitive. Does it worth the
     * overhead to compute the accurate minimal distance? */
    let mut min_distance = 0.0;
    *point_to_centroid = safe_normalize_len(centroid - P, &mut min_distance);
    *distance = make_float2(min_distance, min_distance);

    *cos_theta_u = FLT_MAX;

    let mut vertices = [zero_float3(); 3];
    triangle_vertices(kg, kemitter.object_id, kemitter.triangle().id, &mut vertices);

    let mut shape_above_surface = false;
    for corner in vertices {
        let mut distance_point_to_corner = 0.0;
        let point_to_corner = safe_normalize_len(corner - P, &mut distance_point_to_corner);
        *cos_theta_u = fminf(*cos_theta_u, dot(*point_to_centroid, point_to_corner));
        shape_above_surface |= dot(point_to_corner, N) > 0.0;
        if !IN_VOLUME_SEGMENT {
            distance.x = fmaxf(distance.x, distance_point_to_corner);
        }
    }

    let front_facing = bcone.theta_o != 0.0 || dot(Float3::from(bcone.axis), *point_to_centroid) < 0.0;

    front_facing && shape_above_surface
}

pub fn triangle_light_uv(
    kg: &KernelGlobals,
    object: i32,
    prim: i32,
    time: f32,
    ray_P: Float3,
    ray_D: Float3,
) -> Float2 {
    let mut V = [zero_float3(); 3];
    triangle_world_space_vertices(kg, object, prim, time, &mut V);
    ray_triangle_uv(ray_P, ray_D, V[0], V[1], V[2])
}
