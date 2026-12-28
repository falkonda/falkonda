/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `util/math_intersect.h`.

#![allow(non_snake_case, clippy::too_many_arguments)]

use crate::lanes::F32x4;
use crate::math_base::*;
use crate::math_float3::*;
use crate::overload::*;
use crate::types_float2::{Float2, make_float2};
use crate::types_float3::{Float3, make_float3};
use crate::types_float4::make_float4_3;

/* Ray Intersection */

#[inline]
pub fn ray_sphere_intersect(
    ray_P: Float3,
    ray_D: Float3,
    ray_tmin: f32,
    ray_tmax: f32,
    sphere_P: Float3,
    sphere_radius: f32,
    isect_P: &mut Float3,
    isect_t: &mut f32,
) -> bool {
    let d_vec = sphere_P - ray_P;
    let r_sq = sphere_radius * sphere_radius;
    let d_sq = dot(d_vec, d_vec);
    let d_cos_theta = dot(d_vec, ray_D);

    if d_sq > r_sq && d_cos_theta < 0.0 {
        /* Ray origin outside sphere and points away from sphere. */
        return false;
    }

    let d_sin_theta_sq = len_squared(d_vec - d_cos_theta * ray_D);

    if d_sin_theta_sq > r_sq {
        /* Closest point on ray outside sphere. */
        return false;
    }

    /* Law of cosines. */
    let t = d_cos_theta - copysignf(sqrtf(r_sq - d_sin_theta_sq), d_sq - r_sq);

    if t > ray_tmin && t < ray_tmax {
        *isect_t = t;
        *isect_P = ray_P + ray_D * t;
        return true;
    }

    false
}

#[inline]
pub fn ray_aligned_disk_intersect(
    ray_P: Float3,
    ray_D: Float3,
    ray_tmin: f32,
    ray_tmax: f32,
    disk_P: Float3,
    disk_radius: f32,
    isect_P: &mut Float3,
    isect_t: &mut f32,
) -> bool {
    /* Aligned disk normal. */
    let mut disk_t = 0.0;
    let disk_N = normalize_len(ray_P - disk_P, &mut disk_t);
    let div = dot(ray_D, disk_N);
    if div == 0.0 {
        return false;
    }
    /* Compute t to intersection point. */
    let t = -disk_t / div;
    if !(t > ray_tmin && t < ray_tmax) {
        return false;
    }
    /* Test if within radius. */
    let P = ray_P + ray_D * t;
    if len_squared(P - disk_P) > disk_radius * disk_radius {
        return false;
    }
    *isect_P = P;
    *isect_t = t;
    true
}

#[inline]
pub fn ray_disk_intersect(
    ray_P: Float3,
    ray_D: Float3,
    ray_tmin: f32,
    ray_tmax: f32,
    disk_P: Float3,
    disk_N: Float3,
    disk_radius: f32,
    isect_P: &mut Float3,
    isect_t: &mut f32,
) -> bool {
    let vp = ray_P - disk_P;
    let dp = dot(vp, disk_N);
    let cos_angle = dot(disk_N, -ray_D);
    if dp * cos_angle > 0.0 {
        /* front of light */
        let t = dp / cos_angle;
        if t < 0.0 {
            /* Ray points away from the light. */
            return false;
        }
        let P = ray_P + t * ray_D;
        let T = P - disk_P;

        if dot(T, T) < sqr(disk_radius) && (t > ray_tmin && t < ray_tmax) {
            *isect_P = ray_P + t * ray_D;
            *isect_t = t;
            return true;
        }
    }
    false
}

/// Custom rcp, cross and dot implementations that match Embree bit for bit.
///
/// The processor's rough reciprocal, improved once. Its bits differ between processor makers, also in the original.
#[inline(always)]
pub fn ray_triangle_reciprocal(x: f32) -> f32 {
    #[cfg(target_arch = "x86_64")]
    {
        use core::arch::x86_64::{_mm_cvtss_f32, _mm_rcp_ss, _mm_set_ss};
        /* SAFETY: needs SSE only, which every x86-64 processor has. There is no safe way to this instruction, and
         * without it the hit points of all triangles would differ from the original. */
        let r = unsafe { _mm_cvtss_f32(_mm_rcp_ss(_mm_set_ss(x))) };
        r * (2.0 - r * x)
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        1.0 / x
    }
}

/// Adds in another order than `dot`: `x + (y + z)`.
#[inline(always)]
pub fn ray_triangle_dot(a: Float3, b: Float3) -> f32 {
    a.x * b.x + (a.y * b.y + a.z * b.z)
}

#[inline(always)]
pub fn ray_triangle_cross(a: Float3, b: Float3) -> Float3 {
    make_float3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
}

#[inline(always)]
pub fn ray_triangle_intersect(
    ray_P: Float3,
    ray_D: Float3,
    ray_tmin: f32,
    ray_tmax: f32,
    tri_a: Float3,
    tri_b: Float3,
    tri_c: Float3,
    isect_u: &mut f32,
    isect_v: &mut f32,
    isect_t: &mut f32,
) -> bool {
    /* This implementation matches the Plücker coordinates triangle intersection
     * in Embree. */

    /* Calculate vertices relative to ray origin. */
    let v0 = tri_a - ray_P;
    let v1 = tri_b - ray_P;
    let v2 = tri_c - ray_P;

    /* The triangle edges `e0 = v2 - v0, e1 = v0 - v1, e2 = v1 - v2` and the edge tests `U = dot(cross(e0, v2 + v0), ray_D)`
     * and so on, all three at once: `ex` holds the x of e0, e1 and e2. Every number is made by the same operations in the same
     * order as in the original, which does one edge after the other. */
    let [tox, toy, toz] = F32x4::transpose([v0.into(), v1.into(), v2.into()]);
    let [fromx, fromy, fromz] = [tox.zxy(), toy.zxy(), toz.zxy()];
    let [ex, ey, ez] = [fromx.sub(tox), fromy.sub(toy), fromz.sub(toz)];
    let [sx, sy, sz] = [fromx.add(tox), fromy.add(toy), fromz.add(toz)];
    let x = ey.mul(sz).sub(ez.mul(sy)).mul(F32x4::splat(ray_D.x));
    let y = ez.mul(sx).sub(ex.mul(sz)).mul(F32x4::splat(ray_D.y));
    let z = ex.mul(sy).sub(ey.mul(sx)).mul(F32x4::splat(ray_D.z));
    let edges = x.add(y.add(z));
    let (U, V, W) = (edges.x(), edges.y(), edges.z());

    let UVW = U + V + W;
    let eps = FLT_EPSILON * fabsf(UVW);
    let minUVW = min(U, min(V, W));
    let maxUVW = max(U, max(V, W));

    if !(minUVW >= -eps || maxUVW <= eps) {
        return false;
    }

    /* Calculate geometry normal and denominator. */
    let (e0, e1) = (v2 - v0, v0 - v1);
    let Ng1 = ray_triangle_cross(e1, e0);
    let Ng = Ng1 + Ng1;
    let den = dot(Ng, ray_D);
    /* Avoid division by 0. */
    if den == 0.0 {
        return false;
    }

    /* Perform depth test. */
    let T = dot(v0, Ng);
    let t = T / den;
    if !(t >= ray_tmin && t <= ray_tmax) {
        return false;
    }

    let rcp_uvw = if fabsf(UVW) < 1e-18 { 0.0 } else { ray_triangle_reciprocal(UVW) };
    *isect_u = min(U * rcp_uvw, 1.0);
    *isect_v = min(V * rcp_uvw, 1.0);
    *isect_t = t;
    true
}

#[inline(always)]
pub fn ray_triangle_uv(ray_P: Float3, ray_D: Float3, tri_a: Float3, tri_b: Float3, tri_c: Float3) -> Float2 {
    /* Matches ray_triangle-intersect, for an intersection known to exist. */

    /* Calculate vertices relative to ray origin. */
    let v0 = tri_a - ray_P;
    let v1 = tri_b - ray_P;
    let v2 = tri_c - ray_P;

    /* Calculate triangle edges. */
    let e0 = v2 - v0;
    let e1 = v0 - v1;
    let e2 = v1 - v2;

    /* Compute barycentric coordinates. */
    let U = ray_triangle_dot(ray_triangle_cross(e0, v2 + v0), ray_D);
    let V = ray_triangle_dot(ray_triangle_cross(e1, v0 + v1), ray_D);
    let W = ray_triangle_dot(ray_triangle_cross(e2, v1 + v2), ray_D);
    let UVW = U + V + W;

    let rcp_uvw = if fabsf(UVW) < 1e-18 { 0.0 } else { ray_triangle_reciprocal(UVW) };
    make_float2(clamp(U * rcp_uvw, 0.0, 1.0), clamp(V * rcp_uvw, 0.0, 1.0))
}

#[inline(always)]
pub fn ray_triangle_intersect_self(ray_P: Float3, ray_D: Float3, verts: &[Float3; 3]) -> bool {
    /* Matches logic in ray_triangle_intersect, self intersection test to validate
     * if a ray is going to hit self or might incorrectly hit a neighboring triangle. */

    /* Calculate vertices relative to ray origin. */
    let v0 = verts[0] - ray_P;
    let v1 = verts[1] - ray_P;
    let v2 = verts[2] - ray_P;

    /* Calculate triangle edges. */
    let e0 = v2 - v0;
    let e1 = v0 - v1;
    let e2 = v1 - v2;

    /* Perform edge tests. */
    let U = ray_triangle_dot(ray_triangle_cross(v2 + v0, e0), ray_D);
    let V = ray_triangle_dot(ray_triangle_cross(v0 + v1, e1), ray_D);
    let W = ray_triangle_dot(ray_triangle_cross(v1 + v2, e2), ray_D);

    let eps = FLT_EPSILON * fabsf(U + V + W);
    let minUVW = min(U, min(V, W));
    let maxUVW = max(U, max(V, W));

    /* Note the extended epsilon compared to ray_triangle_intersect, to account
     * for intersections with neighboring triangles that have an epsilon. */
    minUVW >= eps || maxUVW <= -eps
}

/// Where a ray meets a quad; `u` and `v` in the notation of Embree and OptiX.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct QuadIsect {
    pub P: Float3,
    pub t: f32,
    pub u: f32,
    pub v: f32,
}

/// Tests for an intersection between a ray and a quad defined by
/// its midpoint, normal and sides.
/// If ellipse is true, hits outside the ellipse that's enclosed by the
/// quad are rejected.
///
/// The original takes four pointers that may be null; here the results come back together.
#[inline]
pub fn ray_quad_intersect(
    ray_P: Float3,
    ray_D: Float3,
    ray_tmin: f32,
    ray_tmax: f32,
    quad_P: Float3,
    inv_quad_u: Float3,
    inv_quad_v: Float3,
    quad_n: Float3,
    ellipse: bool,
) -> Option<QuadIsect> {
    /* Perform intersection test. */
    let t = -(dot(ray_P, quad_n) - dot(quad_P, quad_n)) / dot(ray_D, quad_n);
    if !(t > ray_tmin && t < ray_tmax) {
        return None;
    }
    let hit = ray_P + t * ray_D;
    let inplane = hit - quad_P;
    let u = dot(inplane, inv_quad_u);
    if u < -0.5 || u > 0.5 {
        return None;
    }
    let v = dot(inplane, inv_quad_v);
    if v < -0.5 || v > 0.5 {
        return None;
    }
    if ellipse && (u * u + v * v > 0.25) {
        return None;
    }
    Some(QuadIsect { P: hit, t, u: v + 0.5, v: -u - v })
}

/// Find the ray segment that lies in the same side as the normal `N` of the plane.
/// `P` is the vector pointing from any point on the plane to the ray origin.
#[inline]
pub fn ray_plane_intersect(N: Float3, P: Float3, ray_D: Float3, t_range: &mut Interval<f32>) -> bool {
    let DN = dot(ray_D, N);

    /* Distance from P to the plane. */
    let t = -dot(P, N) / DN;

    /* Limit the range to the positive side. */
    if DN > 0.0 {
        t_range.min = fmaxf(t_range.min, t);
    } else {
        t_range.max = fminf(t_range.max, t);
    }

    !t_range.is_empty()
}

/// Find the ray segment inside an axis-aligned bounding box.
#[inline]
pub fn ray_aabb_intersect(
    bbox_min: Float3,
    bbox_max: Float3,
    ray_P: Float3,
    ray_D: Float3,
    t_range: &mut Interval<f32>,
) -> bool {
    let inv_ray_D = reciprocal(ray_D);

    /* Absolute distances to lower and upper box coordinates; */
    let t_lower = (bbox_min - ray_P) * inv_ray_D;
    let t_upper = (bbox_max - ray_P) * inv_ray_D;

    /* The four t-intervals (for x-/y-/z-slabs, and ray p(t)). */
    let tmins = make_float4_3(min(t_lower, t_upper), t_range.min);
    let tmaxes = make_float4_3(max(t_lower, t_upper), t_range.max);

    /* Max of mins and min of maxes. */
    let tmin = reduce_max(tmins);
    let tmax = reduce_min(tmaxes);

    *t_range = Interval { min: tmin, max: tmax };

    !t_range.is_empty()
}

/// Find the segment of a ray defined by P + D * t that lies inside a cylinder defined by
/// (x / len_u)^2 + (y / len_v)^2 = 1.
#[inline(always)]
pub fn ray_infinite_cylinder_intersect(
    P: Float3,
    D: Float3,
    len_u: f32,
    len_v: f32,
    t_range: &mut Interval<f32>,
) -> bool {
    /* Convert to a 2D problem. */
    let inv_len = 1.0 / make_float2(len_u, len_v);
    let mut P_proj = Float2::from(P) * inv_len;
    let D_proj = Float2::from(D) * inv_len;

    /* Solve quadratic equation a*t^2 + 2b*t + c = 0. */
    let a = dot(D_proj, D_proj);
    let mut b = dot(P_proj, D_proj);

    /* Move ray origin closer to the cylinder to prevent precision issue when the ray is far away. */
    let t_mid = -b / a;
    P_proj += D_proj * t_mid;

    /* Recompute b from the shifted origin. */
    b = dot(P_proj, D_proj);
    let c = dot(P_proj, P_proj) - 1.0;

    let mut tmin = 0.0;
    let mut tmax = 0.0;
    let valid = solve_quadratic(a, 2.0 * b, c, &mut tmin, &mut tmax);

    *t_range = intervals_intersection(t_range, &Interval { min: tmin + t_mid, max: tmax + t_mid });

    valid && !t_range.is_empty()
}

/// Find the ray segment inside a single-sided cone.
///
/// - `axis`: a unit-length direction around which the cone has a circular symmetry
/// - `P`: the vector pointing from the cone apex to the ray origin
/// - `D`: the direction of the ray, does not need to have unit-length
/// - `cos_angle_sq`: `sqr(cos(half_aperture_of_the_cone))`
/// - `t_range`: the ray segment that lies inside the cone
///
/// Returns whether the intersection exists and is in the provided range.
///
/// See <https://www.geometrictools.com/Documentation/IntersectionLineCone.pdf> for illustration
#[inline(always)]
pub fn ray_cone_intersect(
    axis: Float3,
    P: Float3,
    mut D: Float3,
    cos_angle_sq: f32,
    t_range: &mut Interval<f32>,
) -> bool {
    if cos_angle_sq < 1e-4 {
        /* The cone is nearly a plane. */
        return ray_plane_intersect(axis, P, D, t_range);
    }

    let inv_len = inversesqrtf(len_squared(D));
    D *= inv_len;

    let AD = dot(axis, D);
    let AP = dot(axis, P);

    let a = sqr(AD) - cos_angle_sq;
    let b = 2.0 * (AD * AP - cos_angle_sq * dot(D, P));
    let c = sqr(AP) - cos_angle_sq * dot(P, P);

    let mut tmin = 0.0;
    let mut tmax = FLT_MAX;
    let mut valid = solve_quadratic(a, b, c, &mut tmin, &mut tmax);

    /* Check if the intersections are in the same hemisphere as the cone. */
    let tmin_valid = AP + tmin * AD > 0.0;
    let tmax_valid = AP + tmax * AD > 0.0;

    valid &= tmin_valid || tmax_valid;

    if !tmax_valid {
        tmax = tmin;
        tmin = 0.0;
    } else if !tmin_valid {
        tmin = tmax;
        tmax = FLT_MAX;
    }

    *t_range = intervals_intersection(t_range, &Interval { min: tmin * inv_len, max: tmax * inv_len });

    valid && !t_range.is_empty()
}
