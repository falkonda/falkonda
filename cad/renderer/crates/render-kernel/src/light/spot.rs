/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/spot.h`.

use render_math::*;

use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::light::common::*;
use crate::light::point::*;
use crate::sample::mapping::*;
use crate::types::*;

/// Transform vector to spot light's local coordinate system.
pub fn spot_light_to_local(kg: &KernelGlobals, klight: &KernelLight, ray: Float3) -> Float3 {
    let itfm = lamp_get_inverse_transform(kg, klight);
    let mut transformed_ray = safe_normalize(transform_direction(&itfm, ray));
    transformed_ray.z = -transformed_ray.z;

    transformed_ray
}

/// Compute spot light attenuation of a ray given in local coordinate system.
pub fn spot_light_attenuation(spot: &KernelSpotLight, ray: Float3) -> f32 {
    smoothstepf((ray.z - spot.cos_half_spot_angle) * spot.spot_smooth)
}

pub fn spot_light_uv(ray: Float3, half_cot_half_spot_angle: f32) -> Float2 {
    /* Ensures that the spot light projects the full image regardless of the spot angle. */
    let factor = half_cot_half_spot_angle / ray.z;

    /* NOTE: Return barycentric coordinates in the same notation as Embree and OptiX. */
    make_float2(ray.y * factor + 0.5, -(ray.x + ray.y) * factor)
}

#[inline(always)]
pub fn spot_light_sample<const IN_VOLUME_SEGMENT: bool>(
    kg: &KernelGlobals,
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
        ls.t = FLT_MAX;
        if d_sq > r_sq {
            /* Outside sphere. */
            let one_minus_cos_half_spot_spread = 1.0 - spot.cos_half_larger_spread;
            let one_minus_cos_half_angle = sin_sqr_to_one_minus_cos(r_sq / d_sq);

            if IN_VOLUME_SEGMENT || one_minus_cos_half_angle < one_minus_cos_half_spot_spread {
                /* Sample visible part of the sphere. */
                ls.D = sample_uniform_cone(-lightN, one_minus_cos_half_angle, rand, &mut cos_theta, &mut ls.pdf);
            } else {
                /* Sample spread cone. */
                ls.D = sample_uniform_cone(
                    -Float3::from(spot.dir),
                    one_minus_cos_half_spot_spread,
                    rand,
                    &mut cos_theta,
                    &mut ls.pdf,
                );

                if !ray_sphere_intersect(P, ls.D, 0.0, FLT_MAX, co, spot.radius, &mut ls.P, &mut ls.t) {
                    /* Sampled direction does not intersect with the light. */
                    return false;
                }
            }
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

        /* Attenuation. */
        let local_ray = spot_light_to_local(kg, klight, -ls.D);
        if d_sq > r_sq {
            ls.eval_fac *= spot_light_attenuation(spot, local_ray);
        }
        if !IN_VOLUME_SEGMENT && ls.eval_fac == 0.0 {
            return false;
        }

        if ls.t == FLT_MAX {
            /* Law of cosines. */
            ls.t = d * cos_theta - copysignf(safe_sqrtf(r_sq - d_sq + d_sq * sqr(cos_theta)), d_sq - r_sq);
            ls.P = P + ls.D * ls.t;
        } else {
            /* Already computed when sampling the spread cone. */
        }

        /* Remap sampled point onto the sphere to prevent precision issues with small radius. */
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

        /* Attenuation. */
        let local_ray = spot_light_to_local(kg, klight, -ls.D);
        ls.eval_fac *= spot_light_attenuation(spot, local_ray);
        if !IN_VOLUME_SEGMENT && ls.eval_fac == 0.0 {
            return false;
        }

        /* PDF. */
        let invarea = if r_sq > 0.0 { 1.0 / (r_sq * M_PI_F) } else { 1.0 };
        ls.pdf = invarea * light_pdf_area_to_solid_angle(lightN, -ls.D, ls.t);
    }

    true
}

#[inline(always)]
pub fn spot_light_pdf(spot: &KernelSpotLight, d_sq: f32, r_sq: f32, N: Float3, D: Float3, path_flag: u32) -> f32 {
    if d_sq > r_sq {
        return M_1_2PI_F / min(sin_sqr_to_one_minus_cos(r_sq / d_sq), 1.0 - spot.cos_half_larger_spread);
    }

    let has_transmission = (path_flag & PATH_RAY_MIS_HAD_TRANSMISSION) != 0;
    if has_transmission { M_1_2PI_F * 0.5 } else { pdf_cos_hemisphere(N, D) }
}

#[inline(always)]
pub fn spot_light_mnee_sample_update(
    kg: &KernelGlobals,
    klight: &KernelLight,
    ls: &mut LightSample,
    P: Float3,
    N: Float3,
    path_flag: u32,
) {
    ls.D = safe_normalize_len(ls.P - P, &mut ls.t);

    let spot = klight.spot();
    let co: Float3 = klight.co.into();
    ls.eval_fac = spot.eval_fac;

    let radius = spot.radius;
    let mut use_attenuation = true;

    if spot.is_sphere != 0 {
        let d_sq = len_squared(P - co);
        let r_sq = sqr(radius);
        let t_sq = sqr(ls.t);

        /* NOTE : preserve pdf in area measure. */
        let jacobian_solid_angle_to_area = 0.5 * fabsf(d_sq - r_sq - t_sq) / (radius * ls.t * t_sq);
        ls.pdf = spot_light_pdf(spot, d_sq, r_sq, N, ls.D, path_flag) * jacobian_solid_angle_to_area;

        ls.Ng = normalize(ls.P - co).into();

        use_attenuation = d_sq > r_sq;
    } else {
        /* NOTE : preserve pdf in area measure. */
        ls.pdf = ls.eval_fac * 4.0 * M_PI_F;

        ls.Ng = (-ls.D).into();
    }

    /* Attenuation. */
    let local_ray = spot_light_to_local(kg, klight, -ls.D);
    if use_attenuation {
        ls.eval_fac *= spot_light_attenuation(spot, local_ray);
    }
}

#[inline(always)]
pub fn spot_light_intersect(klight: &KernelLight, ray: &Ray, t: &mut f32) -> bool {
    /* One sided. */
    if dot(ray.D, ray.P - Float3::from(klight.co)) >= 0.0 {
        return false;
    }

    point_light_intersect(klight, ray, t)
}

#[inline(always)]
pub fn spot_light_eval_from_intersection(
    kg: &KernelGlobals,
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
    let d_sq = len_squared(ray_P - co);

    let mut light_eval = LightEval { eval_fac: spot.eval_fac, pdf: 0.0 };

    if spot.is_sphere != 0 {
        light_eval.pdf = spot_light_pdf(spot, d_sq, r_sq, N, ray_D, path_flag);
    } else if t != FLT_MAX {
        let lightN = normalize(ray_P - co);
        let invarea = if r_sq > 0.0 { 1.0 / (r_sq * M_PI_F) } else { 1.0 };
        light_eval.pdf = invarea * light_pdf_area_to_solid_angle(lightN, -ray_D, t);
    }

    /* Attenuation. */
    let local_ray = spot_light_to_local(kg, klight, -ray_D);
    if spot.is_sphere == 0 || d_sq > r_sq {
        light_eval.eval_fac *= spot_light_attenuation(spot, local_ray);
    }

    light_eval
}

/// Find the ray segment lit by the spot light.
#[inline(always)]
pub fn spot_light_valid_ray_segment(
    kg: &KernelGlobals,
    klight: &KernelLight,
    P: Float3,
    D: Float3,
    t_range: &mut Interval<f32>,
) -> bool {
    let spot = klight.spot();
    /* Convert to local space of the spot light. */
    let itfm = lamp_get_inverse_transform(kg, klight);
    let mut local_P = P + Float3::from(spot.dir) * spot.ray_segment_dp;
    local_P = transform_point(&itfm, local_P);
    let local_D = transform_direction(&itfm, D);
    let axis = make_float3(0.0, 0.0, -1.0);

    /* Intersect the ray with the smallest enclosing cone of the light spread. */
    ray_cone_intersect(axis, local_P, local_D, sqr(spot.cos_half_spot_angle), t_range)
}

#[inline(always)]
pub fn spot_light_tree_parameters<const IN_VOLUME_SEGMENT: bool>(
    klight: &KernelLight,
    centroid: Float3,
    P: Float3,
    bcone: &KernelBoundingCone,
    cos_theta_u: &mut f32,
    distance: &mut Float2,
    point_to_centroid: &mut Float3,
    energy: &mut f32,
) -> bool {
    let mut min_distance = 0.0;
    *point_to_centroid = safe_normalize_len(centroid - P, &mut min_distance);
    *distance = min_distance * one_float2();

    let spot = klight.spot();
    let radius = spot.radius;

    if spot.is_sphere != 0 {
        *cos_theta_u = if min_distance > radius { cos_from_sin(radius / min_distance) } else { -1.0 };

        if IN_VOLUME_SEGMENT {
            return true;
        }

        *distance = if min_distance > radius {
            min_distance * make_float2(1.0 / *cos_theta_u, 1.0)
        } else {
            one_float2() * radius / M_SQRT2_F
        };
    } else {
        let hypotenuse = sqrtf(sqr(radius) + sqr(min_distance));
        *cos_theta_u = min_distance / hypotenuse;

        if IN_VOLUME_SEGMENT {
            return true;
        }

        distance.x = hypotenuse;
    }

    /* Apply a similar scaling as in `spot_light_attenuation()` to account for spot blend. */
    {
        /* Minimum angle formed by the emitter axis and the direction to the shading point,
         * cos(theta') in the paper. */
        let cos_min_outgoing_angle =
            cosf(fmaxf(0.0, fast_acosf(dot(Float3::from(bcone.axis), -*point_to_centroid)) - fast_acosf(*cos_theta_u)));
        /* Use `cos(bcone.theta_e)` instead of `klight->spot.cos_half_spot_angle` to account for
         * non-uniform scaling. */
        *energy *= smoothstepf((cos_min_outgoing_angle - cosf(bcone.theta_e)) * spot.spot_smooth);
    }

    true
}
