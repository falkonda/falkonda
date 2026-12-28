/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/area.h`.

use render_math::*;

use crate::light::common::*;
use crate::types::*;

/// Importance sampling.
///
/// An Area-Preserving Parametrization for Spherical Rectangles.
/// Carlos Urena et al.
///
/// NOTE: `light_p` is modified when `sample_coord` is true.
#[inline(always)]
pub fn area_light_rect_sample(
    P: Float3,
    light_p: &mut Float3,
    axis_u: Float3,
    len_u: f32,
    axis_v: Float3,
    len_v: f32,
    rand: Float2,
    sample_coord: bool,
) -> f32 {
    /* Compute local reference system R. */
    let x = axis_u;
    let y = axis_v;
    let mut z = cross(x, y);
    /* Compute rectangle coords in local reference system. */
    let dir = *light_p - P;
    let mut z0 = dot(dir, z);
    /* Flip 'z' to make it point against Q. */
    if z0 > 0.0 {
        z *= -1.0;
        z0 *= -1.0;
    }
    let xc = dot(dir, x);
    let yc = dot(dir, y);
    let x0 = xc - 0.5 * len_u;
    let x1 = xc + 0.5 * len_u;
    let y0 = yc - 0.5 * len_v;
    let y1 = yc + 0.5 * len_v;
    /* Compute predefined constants. */
    let mut nz = make_float4(-y0, x1, y1, -x0);
    nz /= sqrt(nz * nz + z0 * z0);
    /* The original paper uses `acos()` to compute the internal angles here, and then computes the
     * solid angle as their sum minus 2*pi. However, for very small rectangles, this results in
     * excessive cancellation error since the sum will be almost 2*pi as well.
     * This can be avoided by using that `asin(x) = pi/2 - acos(x)`. */
    let g0 = safe_asinf(-nz.x * nz.y);
    let g1 = safe_asinf(-nz.y * nz.z);
    let g2 = safe_asinf(-nz.z * nz.w);
    let g3 = safe_asinf(-nz.w * nz.x);
    let S = -(g0 + g1 + g2 + g3);

    if sample_coord {
        /* Compute predefined constants. */
        let b0 = nz.x;
        let b1 = nz.z;
        let b0sq = b0 * b0;
        /* Compute cu.
         * In the original paper, an additional constant k is involved here. However, just like above,
         * it causes cancellation issues. The same `asin()` terms from above can be used instead, and
         * the extra +pi that would remain in the expression for au can be removed by flipping the sign
         * of cos(au) and sin(au), which also cancels if we flip the sign of b1 in the fu term. */
        let au = rand.x * S + g2 + g3;
        let fu = safe_divide(cosf(au) * b0 + b1, sinf(au));
        let mut cu = copysignf(1.0 / sqrtf(fu * fu + b0sq), fu);
        cu = clamp(cu, -1.0, 1.0);
        /* Compute xu. */
        let mut xu = -(cu * z0) / max(sqrtf(1.0 - cu * cu), 1e-7);
        xu = clamp(xu, x0, x1);
        /* Compute yv. */
        let d2 = sqr(xu) + sqr(z0);
        let h0 = y0 / sqrtf(d2 + sqr(y0));
        let h1 = y1 / sqrtf(d2 + sqr(y1));
        let hv = h0 + rand.y * (h1 - h0);
        let hv2 = hv * hv;
        let yv = if hv2 < 1.0 - 1e-6 { hv * sqrtf(d2 / (1.0 - hv2)) } else { y1 };

        /* Transform (xu, yv, z0) to world coords. */
        *light_p = P + xu * x + yv * y + z0 * z;
    }

    /* return pdf */
    if S < 1e-5 || reduce_min(sqr(nz)) > 0.99999 {
        /* The solid angle is too small to be computed accurately in single precision.
         * As a fallback, approximate it using the planar sampling PDF,
         * for such tiny lights the difference is irrelevant.
         *
         * A threshold of 1e-5 was found to be the smallest option that avoids structured
         * artifacts at all tested parameter combinations. The additional check of nz is
         * needed for the case where the light is viewed from grazing angles, see e.g. #98930.
         */
        let t = len(dir);
        return safe_divide(-t * t * t, z0 * len_u * len_v);
    }
    1.0 / S
}

/* Light spread. */

pub fn area_light_spread_attenuation(D: Float3, lightNg: Float3, tan_half_spread: f32, normalize_spread: f32) -> f32 {
    /* Model a soft-box grid, computing the ratio of light not hidden by the
     * slats of the grid at a given angle. (see D10594). */
    let tan_a = tan_angle(-D, lightNg);

    if tan_half_spread == 0.0 {
        /* The factor M_PI_F comes from integrating the radiance over the hemisphere */
        return if tan_a > 1e-5 { 0.0 } else { M_PI_F };
    }

    max((tan_half_spread - tan_a) * normalize_spread, 0.0)
}

/// Compute the minimal rectangle, circle or ellipse that covers the valid sample region, to reduce
/// noise with low spread.
pub fn area_light_spread_clamp_light(
    P: Float3,
    lightNg: Float3,
    lightP: &mut Float3,
    axis_u: &mut Float3,
    len_u: &mut f32,
    axis_v: &mut Float3,
    len_v: &mut f32,
    tan_half_spread: f32,
    sample_rectangle: &mut bool,
) -> bool {
    /* Distance from shading point to area light plane and the closest point on that plane. */
    let t = dot(lightNg, P - *lightP);
    let closest_P = P - t * lightNg;

    /* Radius of circle on area light that actually affects the shading point. */
    let r_spread = t * tan_half_spread;

    /* Local uv coordinates of closest point. */
    let spread_u = dot(*axis_u, closest_P - *lightP);
    let spread_v = dot(*axis_v, closest_P - *lightP);

    let is_round = !(*sample_rectangle) && (*len_u == *len_v);

    /* Whether we should sample the spread circle. */
    let mut sample_spread = r_spread == 0.0;
    if is_round && !sample_spread {
        /* Distance between the centers of the disk light and the valid region circle. */
        let dist = len(make_float2(spread_u, spread_v));

        /* Radius of the disk light. */
        let r = *len_u * 0.5;

        if dist >= r + r_spread {
            /* Two circles are outside each other or touch externally. */
            return false;
        }

        sample_spread = (dist <= fabsf(r - r_spread)) && (r_spread < r);
        if dist > fabsf(r - r_spread) {
            /* Two circles intersect. Find the smallest rectangle that covers the intersection */
            let len_u_ = r + r_spread - dist;
            let len_v_ = if fabsf(sqr(r) - sqr(r_spread)) >= sqr(dist) {
                2.0 * fminf(r, r_spread)
            } else {
                sqrtf(sqr(2.0 * r_spread) - sqr(dist + (sqr(r_spread) - sqr(r)) / dist))
            };

            let rect_area = len_u_ * len_v_;
            let circle_area = M_PI_F * sqr(r);
            let spread_area = M_PI_F * sqr(r_spread);

            /* Sample the shape with minimal area. */
            if rect_area < fminf(circle_area, spread_area) {
                *sample_rectangle = true;
                *axis_u = normalize(*lightP - closest_P);
                *axis_v = rotate_around_axis(*axis_u, lightNg, M_PI_2_F);
                *len_u = len_u_;
                *len_v = len_v_;
                *lightP = 0.5 * (*lightP + closest_P + *axis_u * (r_spread - r));
                return true;
            }

            sample_spread = spread_area < circle_area;
        }
    } else if !is_round && !sample_spread {
        /* Compute rectangle encompassing the circle that affects the shading point,
         * clamped to the bounds of the area light. */
        let min_u = max(spread_u - r_spread, -*len_u * 0.5);
        let max_u = min(spread_u + r_spread, *len_u * 0.5);
        let min_v = max(spread_v - r_spread, -*len_v * 0.5);
        let max_v = min(spread_v + r_spread, *len_v * 0.5);

        /* Skip if rectangle is empty. */
        if min_u >= max_u || min_v >= max_v {
            return false;
        }

        let rect_len_u = max_u - min_u;
        let rect_len_v = max_v - min_v;

        let rect_area = rect_len_u * rect_len_v;
        let ellipse_area = if *sample_rectangle { FLT_MAX } else { M_PI_4_F * (*len_u) * (*len_v) };
        let spread_area = M_PI_F * sqr(r_spread);

        /* Sample the shape with minimal area. */
        /* NOTE: we don't switch to spread circle sampling for rectangle light because rectangle light
         * supports solid angle sampling, which has less variance than sampling the area. If ellipse
         * area light also supports solid angle sampling, `*sample_rectangle ||` could be deleted. */
        if *sample_rectangle || rect_area < fminf(ellipse_area, spread_area) {
            *sample_rectangle = true;

            /* Compute new area light center position and axes from rectangle in local
             * uv coordinates. */
            let new_center_u = 0.5 * (min_u + max_u);
            let new_center_v = 0.5 * (min_v + max_v);

            *len_u = rect_len_u;
            *len_v = rect_len_v;
            *lightP = *lightP + *axis_u * new_center_u + *axis_v * new_center_v;
            return true;
        }
        *sample_rectangle = false;
        sample_spread = spread_area < ellipse_area;
    }

    if sample_spread {
        *sample_rectangle = false;
        *lightP = *lightP + *axis_u * spread_u + *axis_v * spread_v;
        *len_u = r_spread * 2.0;
        *len_v = r_spread * 2.0;
        return true;
    }

    /* Don't clamp. */
    true
}

#[inline(always)]
pub fn area_light_is_ellipse(light: &KernelAreaLight) -> bool {
    light.invarea < 0.0
}

/* Common API. */

/// Compute `eval_fac` and `pdf`. Also sample a new position on the light if `sample_coord`.
#[inline(always)]
pub fn area_light_eval<const IN_VOLUME_SEGMENT: bool>(
    klight: &KernelLight,
    ray_P: Float3,
    light_P: &mut Float3,
    ls: &mut LightSample,
    rand: Float2,
    sample_coord: bool,
) -> bool {
    let area = klight.area();
    let mut axis_u: Float3 = area.axis_u.into();
    let mut axis_v: Float3 = area.axis_v.into();
    let mut len_u = area.len_u;
    let mut len_v = area.len_v;

    let Ng: Float3 = area.dir.into();
    let invarea = fabsf(area.invarea);
    let mut sample_rectangle = area.invarea > 0.0;

    let mut light_P_new = *light_P;

    if IN_VOLUME_SEGMENT {
        light_P_new += if sample_rectangle {
            rectangle_sample(axis_u * len_u * 0.5, axis_v * len_v * 0.5, rand)
        } else {
            ellipse_sample(axis_u * len_u * 0.5, axis_v * len_v * 0.5, rand)
        };
        ls.pdf = invarea;
    } else {
        if area.normalize_spread > 0.0
            && !area_light_spread_clamp_light(
                ray_P,
                Ng,
                &mut light_P_new,
                &mut axis_u,
                &mut len_u,
                &mut axis_v,
                &mut len_v,
                area.tan_half_spread,
                &mut sample_rectangle,
            )
        {
            return false;
        }

        if sample_rectangle {
            ls.pdf = area_light_rect_sample(ray_P, &mut light_P_new, axis_u, len_u, axis_v, len_v, rand, sample_coord);
        } else if area.tan_half_spread == 0.0 {
            ls.pdf = 1.0;
        } else {
            if sample_coord {
                light_P_new += ellipse_sample(axis_u * len_u * 0.5, axis_v * len_v * 0.5, rand);
            }
            ls.pdf = 4.0 * M_1_PI_F / (len_u * len_v);
        }
    }

    if sample_coord {
        *light_P = light_P_new;
        ls.D = safe_normalize_len(*light_P - ray_P, &mut ls.t);
    }

    /* Convert radiant flux to radiance. */
    ls.eval_fac = M_1_PI_F * invarea;

    if area.normalize_spread > 0.0 {
        /* Area Light spread angle attenuation */
        ls.eval_fac *= area_light_spread_attenuation(ls.D, Ng, area.tan_half_spread, area.normalize_spread);
    }

    if IN_VOLUME_SEGMENT || (!sample_rectangle && area.tan_half_spread > 0.0) {
        ls.pdf *= light_pdf_area_to_solid_angle(Ng, -ls.D, ls.t);
    }

    IN_VOLUME_SEGMENT || ls.eval_fac > 0.0
}

#[inline(always)]
pub fn area_light_sample<const IN_VOLUME_SEGMENT: bool>(
    klight: &KernelLight,
    rand: Float2,
    P: Float3,
    ls: &mut LightSample,
) -> bool {
    let area = klight.area();
    ls.P = klight.co.into();
    ls.Ng = area.dir;

    if !IN_VOLUME_SEGMENT && dot(ls.P - P, ls.Ng.into()) > 0.0 {
        return false;
    }

    let mut ls_P = ls.P;
    let valid = area_light_eval::<IN_VOLUME_SEGMENT>(klight, P, &mut ls_P, ls, rand, true);
    ls.P = ls_P;
    if !valid {
        return false;
    }

    let inplane = ls.P - Float3::from(klight.co);
    let light_u = dot(inplane, area.axis_u.into());
    let light_v = dot(inplane, area.axis_v.into());

    if !IN_VOLUME_SEGMENT && area.normalize_spread > 0.0 {
        let is_ellipse = area_light_is_ellipse(area);

        /* Check whether the sampled point lies outside of the area light.
         * For very small area lights, numerical issues can cause this to be
         * slightly off since the sampling logic clamps the result right at the border,
         * so allow for a small margin of error. */
        let len_u_epsilon = (0.5 + 1e-7) * area.len_u + 1e-6;
        let len_v_epsilon = (0.5 + 1e-7) * area.len_v + 1e-6;
        if is_ellipse && (sqr(light_u / len_u_epsilon) + sqr(light_v / len_v_epsilon) > 1.0) {
            return false;
        }
        if !is_ellipse && (fabsf(light_u) > len_u_epsilon || fabsf(light_v) > len_v_epsilon) {
            return false;
        }
    }

    true
}

#[inline(always)]
pub fn area_light_mnee_sample_update(klight: &KernelLight, ls: &mut LightSample, P: Float3) {
    let mut ls_P = ls.P;
    if klight.area().tan_half_spread == 0.0 {
        /* Update position on the light to keep the direction fixed. */
        area_light_eval::<false>(klight, P, &mut ls_P, ls, zero_float2(), true);
        ls.P = ls_P;
    } else {
        ls.D = safe_normalize_len(ls.P - P, &mut ls.t);
        area_light_eval::<false>(klight, P, &mut ls_P, ls, zero_float2(), false);
        /* Convert pdf to be in area measure. */
        ls.pdf /= light_pdf_area_to_solid_angle(ls.Ng.into(), -ls.D, ls.t);
    }
}

#[inline(always)]
pub fn area_light_intersect(klight: &KernelLight, ray: &Ray, t: &mut f32) -> bool {
    /* Area light. */
    let area = klight.area();
    let invarea = fabsf(area.invarea);
    let is_ellipse = area_light_is_ellipse(area);
    if invarea == 0.0 {
        return false;
    }

    let inv_extent_u = Float3::from(area.axis_u) / area.len_u;
    let inv_extent_v = Float3::from(area.axis_v) / area.len_v;
    let Ng: Float3 = area.dir.into();

    /* One sided. */
    if dot(ray.D, Ng) >= 0.0 {
        return false;
    }

    let light_P: Float3 = klight.co.into();

    match ray_quad_intersect(ray.P, ray.D, ray.tmin, ray.tmax, light_P, inv_extent_u, inv_extent_v, Ng, is_ellipse) {
        Some(isect) => {
            *t = isect.t;
            true
        }
        None => false,
    }
}

#[inline(always)]
pub fn area_light_uv(klight: &KernelLight, P: Float3) -> Float2 {
    /* Compute uv when we already know there is an intersection, to avoid the need
     * of storing this in the integrate state. */
    let area = klight.area();
    let inv_extent_u = Float3::from(area.axis_u) / area.len_u;
    let inv_extent_v = Float3::from(area.axis_v) / area.len_v;
    let light_P: Float3 = klight.co.into();

    let inplane = P - light_P;
    let u = clamp(dot(inplane, inv_extent_u), -0.5, 0.5);
    let v = clamp(dot(inplane, inv_extent_v), -0.5, 0.5);

    /* NOTE: Return barycentric coordinates in the same notation as Embree and OptiX. */
    make_float2(v + 0.5, -u - v)
}

#[inline(always)]
pub fn area_light_eval_from_intersection(klight: &KernelLight, ray_P: Float3, ray_D: Float3, t: f32) -> LightEval {
    let mut ls = LightSample { t, P: ray_P + ray_D * t, D: ray_D, Ng: klight.area().dir, ..Default::default() };

    let mut light_P: Float3 = klight.co.into();
    if !area_light_eval::<false>(klight, ray_P, &mut light_P, &mut ls, zero_float2(), false) {
        return LightEval::default();
    }

    LightEval { eval_fac: ls.eval_fac, pdf: ls.pdf }
}

/// Returns the maximal distance between the light center and the boundary.
#[inline(always)]
pub fn area_light_max_extent(light: &KernelAreaLight) -> f32 {
    0.5 * if area_light_is_ellipse(light) {
        fmaxf(light.len_u, light.len_v)
    } else {
        len(make_float2(light.len_u, light.len_v))
    }
}

/// Find the ray segment lit by the area light.
#[inline(always)]
pub fn area_light_valid_ray_segment(
    light: &KernelAreaLight,
    mut P: Float3,
    mut D: Float3,
    t_range: &mut Interval<f32>,
) -> bool {
    let valid;
    let tan_half_spread = light.tan_half_spread;
    let mut axis: Float3 = light.dir.into();

    let angle_almost_zero = tan_half_spread < 1e-5;
    if angle_almost_zero {
        /* Map to local coordinate of the light. Do not use `itfm` in `KernelLight` as there might be
         * additional scaling in the light size. */
        let tfm = make_transform_rows(light.axis_u.into(), light.axis_v.into(), axis);
        P = transform_point(&tfm, P);
        D = transform_direction(&tfm, D);
        axis = make_float3(0.0, 0.0, 1.0);

        let half_len_u = 0.5 * light.len_u;
        let half_len_v = 0.5 * light.len_v;
        if area_light_is_ellipse(light) {
            valid = ray_infinite_cylinder_intersect(P, D, half_len_u, half_len_v, t_range);
        } else {
            let bbox_min = make_float3(-half_len_u, -half_len_v, 0.0);
            let bbox_max = make_float3(half_len_u, half_len_v, FLT_MAX);
            valid = ray_aabb_intersect(bbox_min, bbox_max, P, D, t_range);
        }
    } else {
        /* Conservative estimation with the smallest possible cone covering the whole spread. */
        let apex_to_point = P + area_light_max_extent(light) / tan_half_spread * axis;
        let cos_angle_sq = 1.0 / (1.0 + sqr(tan_half_spread));

        valid = ray_cone_intersect(axis, apex_to_point, D, cos_angle_sq, t_range);
    }

    /* Limit the range to the positive side of the area light. */
    valid && ray_plane_intersect(axis, P, D, t_range)
}

#[inline(always)]
pub fn area_light_tree_parameters<const IN_VOLUME_SEGMENT: bool>(
    klight: &KernelLight,
    centroid: Float3,
    P: Float3,
    N: Float3,
    bcone_axis: Float3,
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

    let area = klight.area();
    let extentu = Float3::from(area.axis_u) * area.len_u;
    let extentv = Float3::from(area.axis_v) * area.len_v;
    for i in 0..4_i32 {
        let corner = ((i & 1) as f32 - 0.5) * extentu + 0.5 * ((i & 2) - 1) as f32 * extentv + centroid;
        let mut distance_point_to_corner = 0.0;
        let point_to_corner = safe_normalize_len(corner - P, &mut distance_point_to_corner);
        *cos_theta_u = fminf(*cos_theta_u, dot(*point_to_centroid, point_to_corner));
        if !IN_VOLUME_SEGMENT {
            distance.x = fmaxf(distance.x, distance_point_to_corner);
        }
    }

    let front_facing = dot(bcone_axis, *point_to_centroid) < 0.0;
    let shape_above_surface = dot(N, centroid - P) + fabsf(dot(N, extentu)) + fabsf(dot(N, extentv)) > 0.0;

    front_facing && shape_above_surface
}
