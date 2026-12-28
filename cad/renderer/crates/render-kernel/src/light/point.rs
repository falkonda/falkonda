/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/point.h`.

use render_math::*;

use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::light::common::*;
use crate::sample::mapping::*;
use crate::types::*;

#[inline(always)]
pub fn point_light_sample(
    klight: &KernelLight,
    rand: Float2,
    P: Float3,
    N: Float3,
    runtime_flags: i32,
    ls: &mut LightSample,
) -> bool {
    let spot = klight.spot();
    let co: Float3 = klight.co.into();
    let r_sq = sqr(spot.radius);

    let mut lightN = P - co;
    let d_sq = len_squared(lightN);
    let d = sqrtf(d_sq);
    lightN /= d;

    ls.eval_fac = spot.eval_fac;

    if spot.is_sphere != 0 {
        /* Spherical light geometry. */
        let mut cos_theta = 0.0;
        if d_sq > r_sq {
            /* Outside sphere. */
            let one_minus_cos = sin_sqr_to_one_minus_cos(r_sq / d_sq);
            ls.D = sample_uniform_cone(-lightN, one_minus_cos, rand, &mut cos_theta, &mut ls.pdf);
        } else {
            /* Inside sphere. */
            let has_transmission = (runtime_flags & SR_BSDF_HAS_TRANSMISSION) != 0;
            if has_transmission {
                ls.D = sample_uniform_sphere(rand);
                ls.pdf = M_1_2PI_F * 0.5;
            } else {
                sample_cos_hemisphere(N, rand, &mut ls.D, &mut ls.pdf);
            }
            cos_theta = -dot(ls.D, lightN);
        }

        /* Law of cosines. */
        ls.t = d * cos_theta - copysignf(safe_sqrtf(r_sq - d_sq + d_sq * sqr(cos_theta)), d_sq - r_sq);

        /* Remap sampled point onto the sphere to prevent precision issues with small radius. */
        ls.P = P + ls.D * ls.t;
        ls.Ng = normalize(ls.P - co).into();
        ls.P = Float3::from(ls.Ng) * spot.radius + co;
    } else {
        /* Point light with ad-hoc radius based on oriented disk. */
        ls.P = co;
        if r_sq > 0.0 {
            ls.P += disk_light_sample(lightN, rand) * spot.radius;
        }

        ls.D = safe_normalize_len(ls.P - P, &mut ls.t);
        ls.Ng = (-ls.D).into();

        /* PDF. */
        let invarea = if r_sq > 0.0 { 1.0 / (r_sq * M_PI_F) } else { 1.0 };
        ls.pdf = invarea * light_pdf_area_to_solid_angle(lightN, -ls.D, ls.t);
    }

    true
}

#[inline(always)]
pub fn sphere_light_pdf(d_sq: f32, r_sq: f32, N: Float3, D: Float3, path_flag: u32) -> f32 {
    if d_sq > r_sq {
        return M_1_2PI_F / sin_sqr_to_one_minus_cos(r_sq / d_sq);
    }

    let has_transmission = (path_flag & PATH_RAY_MIS_HAD_TRANSMISSION) != 0;
    if has_transmission { M_1_2PI_F * 0.5 } else { pdf_cos_hemisphere(N, D) }
}

#[inline(always)]
pub fn point_light_uv(kg: &KernelGlobals, klight: &KernelLight, Ng: Float3) -> Float2 {
    /* Texture coordinates. */
    let itfm = lamp_get_inverse_transform(kg, klight);
    let uv = map_to_sphere(transform_direction(&itfm, Ng));
    /* NOTE: Return barycentric coordinates in the same notation as Embree and OptiX. */
    make_float2(uv.y, 1.0 - uv.x - uv.y)
}

#[inline(always)]
pub fn point_light_mnee_sample_update(
    klight: &KernelLight,
    ls: &mut LightSample,
    P: Float3,
    N: Float3,
    path_flag: u32,
) {
    ls.D = safe_normalize_len(ls.P - P, &mut ls.t);

    let spot = klight.spot();
    let radius = spot.radius;

    if spot.is_sphere != 0 {
        let d_sq = len_squared(P - Float3::from(klight.co));
        let r_sq = sqr(radius);
        let t_sq = sqr(ls.t);

        /* NOTE : preserve pdf in area measure. */
        let jacobian_solid_angle_to_area = 0.5 * fabsf(d_sq - r_sq - t_sq) / (radius * ls.t * t_sq);
        ls.pdf = sphere_light_pdf(d_sq, r_sq, N, ls.D, path_flag) * jacobian_solid_angle_to_area;

        ls.Ng = normalize(ls.P - Float3::from(klight.co)).into();
    } else {
        /* NOTE : preserve pdf in area measure. */
        ls.pdf = ls.eval_fac * 4.0 * M_PI_F;

        ls.Ng = (-ls.D).into();
    }
}

#[inline(always)]
pub fn point_light_intersect(klight: &KernelLight, ray: &Ray, t: &mut f32) -> bool {
    let spot = klight.spot();
    let co: Float3 = klight.co.into();
    let radius = spot.radius;
    if radius == 0.0 {
        return false;
    }

    let mut P = zero_float3();
    if spot.is_sphere != 0 {
        return ray_sphere_intersect(ray.P, ray.D, ray.tmin, ray.tmax, co, radius, &mut P, t);
    }

    let diskN = normalize(ray.P - co);
    ray_disk_intersect(ray.P, ray.D, ray.tmin, ray.tmax, co, diskN, radius, &mut P, t)
}

#[inline(always)]
pub fn point_light_eval_from_intersection(
    klight: &KernelLight,
    ray_P: Float3,
    ray_D: Float3,
    t: f32,
    N: Float3,
    path_flag: u32,
) -> LightEval {
    let spot = klight.spot();
    let co: Float3 = klight.co.into();
    let r_sq = sqr(spot.radius);

    let mut light_eval = LightEval { eval_fac: spot.eval_fac, pdf: 0.0 };

    if spot.is_sphere != 0 {
        let d_sq = len_squared(ray_P - co);
        light_eval.pdf = sphere_light_pdf(d_sq, r_sq, N, ray_D, path_flag);
    } else if t != FLT_MAX {
        let lightN = normalize(ray_P - co);
        let invarea = if r_sq > 0.0 { 1.0 / (r_sq * M_PI_F) } else { 1.0 };
        light_eval.pdf = invarea * light_pdf_area_to_solid_angle(lightN, -ray_D, t);
    }

    light_eval
}

#[inline(always)]
pub fn point_light_tree_parameters<const IN_VOLUME_SEGMENT: bool>(
    klight: &KernelLight,
    centroid: Float3,
    P: Float3,
    cos_theta_u: &mut f32,
    distance: &mut Float2,
    point_to_centroid: &mut Float3,
) -> bool {
    let mut min_distance = 0.0;
    *point_to_centroid = safe_normalize_len(centroid - P, &mut min_distance);
    *distance = min_distance * one_float2();

    if IN_VOLUME_SEGMENT {
        *cos_theta_u = 1.0; /* Any value in [-1, 1], irrelevant since theta = 0 */
        return true;
    }

    let spot = klight.spot();
    let radius = spot.radius;

    if spot.is_sphere != 0 {
        if min_distance > radius {
            /* Equivalent to a disk light with the same angular span. */
            *cos_theta_u = cos_from_sin(radius / min_distance);
            distance.x = min_distance / *cos_theta_u;
        } else {
            /* Similar to background light. */
            *cos_theta_u = -1.0;
            /* HACK: pack radiance scaling in the distance. */
            *distance = one_float2() * radius / M_SQRT2_F;
        }
    } else {
        let hypotenuse = sqrtf(sqr(radius) + sqr(min_distance));
        *cos_theta_u = min_distance / hypotenuse;

        distance.x = hypotenuse;
    }

    true
}
