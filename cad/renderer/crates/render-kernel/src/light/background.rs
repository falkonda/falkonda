/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/light/background.h`.

use render_math::*;

use crate::camera::projection::*;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::light::area::*;
use crate::light::common::*;
use crate::sample::mapping::*;

/* Background Light */

/// Clamp the ray differential so the background is not evaluated coarser than the importance map.
/// At lower mip levels a sharp feature like the sun becomes bigger and blurred. This is not
/// accounted for in the higher resolution importance map where the sun remains smaller, leading
/// to noise. The blurring may also make shadows too soft and clamping reduces that bias.
#[inline(always)]
pub fn background_light_clamp_dD(kg: &KernelGlobals, dD: f32) -> f32 {
    min(dD, kg.data.background.map_dD)
}

pub fn background_map_sample(kg: &KernelGlobals, rand: Float2, pdf: &mut f32) -> Float3 {
    /* for the following, the CDF values are actually a pair of floats, with the
     * function value as X and the actual CDF as Y.  The last entry's function
     * value is the CDF total. */
    let res_x = kg.data.background.map_res_x;
    let res_y = kg.data.background.map_res_y;
    let cdf_width = res_x + 1;

    /* This is basically std::lower_bound as used by PBRT. */
    let mut first = 0;
    let mut count = res_y;

    while count > 0 {
        let step = count >> 1;
        let middle = first + step;

        if kernel_data_fetch!(kg, light_background_marginal_cdf, middle).y < rand.y {
            first = middle + 1;
            count -= step + 1;
        } else {
            count = step;
        }
    }

    let index_v = max(0, first - 1);
    debug_assert!(index_v >= 0 && index_v < res_y);

    let cdf_v = kernel_data_fetch!(kg, light_background_marginal_cdf, index_v);
    let cdf_next_v = kernel_data_fetch!(kg, light_background_marginal_cdf, index_v + 1);
    let cdf_last_v = kernel_data_fetch!(kg, light_background_marginal_cdf, res_y);

    /* importance-sampled V direction */
    let dv = inverse_lerp(cdf_v.y, cdf_next_v.y, rand.y);
    let v = (index_v as f32 + dv) / res_y as f32;

    /* This is basically std::lower_bound as used by PBRT. */
    first = 0;
    count = res_x;
    while count > 0 {
        let step = count >> 1;
        let middle = first + step;

        if kernel_data_fetch!(kg, light_background_conditional_cdf, index_v * cdf_width + middle).y < rand.x {
            first = middle + 1;
            count -= step + 1;
        } else {
            count = step;
        }
    }

    let index_u = max(0, first - 1);
    debug_assert!(index_u >= 0 && index_u < res_x);

    let cdf_u = kernel_data_fetch!(kg, light_background_conditional_cdf, index_v * cdf_width + index_u);
    let cdf_next_u = kernel_data_fetch!(kg, light_background_conditional_cdf, index_v * cdf_width + index_u + 1);
    let cdf_last_u = kernel_data_fetch!(kg, light_background_conditional_cdf, index_v * cdf_width + res_x);

    /* importance-sampled U direction */
    let du = inverse_lerp(cdf_u.y, cdf_next_u.y, rand.x);
    let u = (index_u as f32 + du) / res_x as f32;

    /* compute pdf */
    let sin_theta = sinf(M_PI_F * v);
    let denom = (M_2PI_F * M_PI_F * sin_theta) * cdf_last_u.x * cdf_last_v.x;

    if sin_theta == 0.0 || denom == 0.0 {
        *pdf = 0.0;
    } else {
        *pdf = (cdf_u.x * cdf_v.x) / denom;
    }

    /* compute direction */
    equirectangular_to_direction(u, v)
}

pub fn background_map_pdf(kg: &KernelGlobals, direction: Float3) -> f32 {
    let uv = direction_to_equirectangular(direction);
    let res_x = kg.data.background.map_res_x;
    let res_y = kg.data.background.map_res_y;
    let cdf_width = res_x + 1;

    let sin_theta = sinf(uv.y * M_PI_F);

    if sin_theta == 0.0 {
        return 0.0;
    }

    let index_u = clamp(float_to_int(uv.x * res_x as f32), 0, res_x - 1);
    let index_v = clamp(float_to_int(uv.y * res_y as f32), 0, res_y - 1);

    /* pdfs in V direction */
    let cdf_last_u = kernel_data_fetch!(kg, light_background_conditional_cdf, index_v * cdf_width + res_x);
    let cdf_last_v = kernel_data_fetch!(kg, light_background_marginal_cdf, res_y);

    let denom = (M_2PI_F * M_PI_F * sin_theta) * cdf_last_u.x * cdf_last_v.x;

    if denom == 0.0 {
        return 0.0;
    }

    /* pdfs in U direction */
    let cdf_u = kernel_data_fetch!(kg, light_background_conditional_cdf, index_v * cdf_width + index_u);
    let cdf_v = kernel_data_fetch!(kg, light_background_marginal_cdf, index_v);

    (cdf_u.x * cdf_v.x) / denom
}

#[inline(always)]
pub fn background_portal_data_fetch_and_check_side(
    kg: &KernelGlobals,
    P: Float3,
    index: i32,
    lightpos: &mut Float3,
    dir: &mut Float3,
) -> bool {
    let portal = kg.data.integrator.portal_offset + index;
    let klight = &kernel_data_fetch!(kg, lights, portal);

    *lightpos = klight.co.into();
    *dir = klight.area().dir.into();

    /* Check whether portal is on the right side. */
    dot(*dir, P - *lightpos) > 1e-4
}

#[inline(always)]
pub fn background_portal_pdf(
    kg: &KernelGlobals,
    P: Float3,
    direction: Float3,
    ignore_portal: i32,
    mut is_possible: Option<&mut bool>,
) -> f32 {
    let mut portal_pdf = 0.0;

    let mut num_possible = 0;
    for p in 0..kg.data.integrator.num_portals {
        if p == ignore_portal {
            continue;
        }

        let mut lightpos = zero_float3();
        let mut dir = zero_float3();
        if !background_portal_data_fetch_and_check_side(kg, P, p, &mut lightpos, &mut dir) {
            continue;
        }

        /* There's a portal that could be sampled from this position. */
        if let Some(is_possible) = is_possible.as_deref_mut() {
            *is_possible = true;
        }
        num_possible += 1;

        let portal = kg.data.integrator.portal_offset + p;
        let klight = &kernel_data_fetch!(kg, lights, portal);
        let area = klight.area();

        let axis_u: Float3 = area.axis_u.into();
        let len_u = area.len_u;
        let axis_v: Float3 = area.axis_v.into();
        let len_v = area.len_v;
        let inv_extent_u = axis_u / len_u;
        let inv_extent_v = axis_v / len_v;

        let is_round = area.invarea < 0.0;

        if ray_quad_intersect(P, direction, 1e-4, FLT_MAX, lightpos, inv_extent_u, inv_extent_v, dir, is_round)
            .is_none()
        {
            continue;
        }

        if is_round {
            let mut t = 0.0;
            let D = normalize_len(lightpos - P, &mut t);
            portal_pdf += fabsf(area.invarea) * light_pdf_area_to_solid_angle(dir, -D, t);
        } else {
            portal_pdf += area_light_rect_sample(P, &mut lightpos, axis_u, len_u, axis_v, len_v, zero_float2(), false);
        }
    }

    if ignore_portal >= 0 {
        /* We have skipped a portal that could be sampled as well. */
        num_possible += 1;
    }

    if num_possible > 0 { portal_pdf / num_possible as f32 } else { 0.0 }
}

pub fn background_num_possible_portals(kg: &KernelGlobals, P: Float3) -> i32 {
    let mut num_possible_portals = 0;
    for p in 0..kg.data.integrator.num_portals {
        let mut lightpos = zero_float3();
        let mut dir = zero_float3();
        if background_portal_data_fetch_and_check_side(kg, P, p, &mut lightpos, &mut dir) {
            num_possible_portals += 1;
        }
    }
    num_possible_portals
}

pub fn background_portal_sample(
    kg: &KernelGlobals,
    P: Float3,
    mut rand: Float2,
    num_possible: i32,
    sampled_portal: &mut i32,
    pdf: &mut f32,
) -> Float3 {
    /* Pick a portal, then re-normalize rand.y. */
    rand.y *= num_possible as f32;
    let mut portal = rand.y as i32;
    rand.y -= portal as f32;

    /* TODO(sergey): Some smarter way of finding portal to sample
     * is welcome.
     */
    for p in 0..kg.data.integrator.num_portals {
        /* Search for the sampled portal. */
        let mut lightpos = zero_float3();
        let mut dir = zero_float3();
        if !background_portal_data_fetch_and_check_side(kg, P, p, &mut lightpos, &mut dir) {
            continue;
        }

        if portal == 0 {
            /* p is the portal to be sampled. */
            let portal = kg.data.integrator.portal_offset + p;
            let klight = &kernel_data_fetch!(kg, lights, portal);
            let area = klight.area();
            let axis_u: Float3 = area.axis_u.into();
            let axis_v: Float3 = area.axis_v.into();
            let len_u = area.len_u;
            let len_v = area.len_v;
            let is_round = area.invarea < 0.0;

            let D;
            if is_round {
                lightpos += ellipse_sample(axis_u * len_u * 0.5, axis_v * len_v * 0.5, rand);
                let mut t = 0.0;
                D = normalize_len(lightpos - P, &mut t);
                *pdf = fabsf(area.invarea) * light_pdf_area_to_solid_angle(dir, -D, t);
            } else {
                *pdf = area_light_rect_sample(P, &mut lightpos, axis_u, len_u, axis_v, len_v, rand, true);
                D = normalize(lightpos - P);
            }

            *pdf /= num_possible as f32;
            *sampled_portal = p;
            return D;
        }

        portal -= 1;
    }

    zero_float3()
}

#[inline(always)]
pub fn background_sun_sample(kg: &KernelGlobals, rand: Float2, pdf: &mut f32) -> Float3 {
    let N: Float3 = kg.data.background.sun.into();
    let angle = kg.data.background.sun.w;
    let mut unused = 0.0;
    sample_uniform_cone(N, one_minus_cos(angle), rand, &mut unused, pdf)
}

#[inline(always)]
pub fn background_sun_pdf(kg: &KernelGlobals, D: Float3) -> f32 {
    let N: Float3 = kg.data.background.sun.into();
    let angle = kg.data.background.sun.w;
    pdf_uniform_cone(N, D, angle)
}

#[inline(always)]
pub fn background_light_sample(kg: &KernelGlobals, P: Float3, mut rand: Float2, pdf: &mut f32) -> Float3 {
    let mut portal_method_pdf = kg.data.background.portal_weight;
    let mut sun_method_pdf = kg.data.background.sun_weight;
    let mut map_method_pdf = kg.data.background.map_weight;

    let mut num_portals = 0;
    if portal_method_pdf > 0.0 {
        /* Check if there are portals in the scene which we can sample. */
        num_portals = background_num_possible_portals(kg, P);
        if num_portals == 0 {
            portal_method_pdf = 0.0;
        }
    }

    let mut pdf_fac = portal_method_pdf + sun_method_pdf + map_method_pdf;
    if pdf_fac == 0.0 {
        /* Use uniform as a fallback if we can't use any strategy. */
        *pdf = 1.0 / M_4PI_F;
        return sample_uniform_sphere(rand);
    }

    pdf_fac = 1.0 / pdf_fac;
    portal_method_pdf *= pdf_fac;
    sun_method_pdf *= pdf_fac;
    map_method_pdf *= pdf_fac;

    /* We have 100% in total and split it between the three categories.
     * Therefore, we pick portals if rand.x is between 0 and portal_method_pdf,
     * sun if rand.x is between portal_method_pdf and (portal_method_pdf + sun_method_pdf)
     * and map if rand.x is between (portal_method_pdf + sun_method_pdf) and 1. */
    let sun_method_cdf = portal_method_pdf + sun_method_pdf;

    let method;
    let D;
    if rand.x < portal_method_pdf {
        method = 0;
        /* Rescale rand.x. */
        if portal_method_pdf != 1.0 {
            rand.x /= portal_method_pdf;
        }

        /* Sample a portal. */
        let mut portal = 0;
        D = background_portal_sample(kg, P, rand, num_portals, &mut portal, pdf);
        if num_portals > 1 {
            /* Ignore the chosen portal, its pdf is already included. */
            *pdf += background_portal_pdf(kg, P, D, portal, None);
        }

        /* Skip MIS if this is the only method. */
        if portal_method_pdf == 1.0 {
            return D;
        }
        *pdf *= portal_method_pdf;
    } else if rand.x < sun_method_cdf {
        method = 1;
        /* Rescale rand.x. */
        if sun_method_pdf != 1.0 {
            rand.x = (rand.x - portal_method_pdf) / sun_method_pdf;
        }

        D = background_sun_sample(kg, rand, pdf);

        /* Skip MIS if this is the only method. */
        if sun_method_pdf == 1.0 {
            return D;
        }
        *pdf *= sun_method_pdf;
    } else {
        method = 2;
        /* Rescale rand.x. */
        if map_method_pdf != 1.0 {
            rand.x = (rand.x - sun_method_cdf) / map_method_pdf;
        }

        D = background_map_sample(kg, rand, pdf);

        /* Skip MIS if this is the only method. */
        if map_method_pdf == 1.0 {
            return D;
        }
        *pdf *= map_method_pdf;
    }

    /* MIS weighting. */
    if method != 0 && portal_method_pdf != 0.0 {
        *pdf += portal_method_pdf * background_portal_pdf(kg, P, D, -1, None);
    }
    if method != 1 && sun_method_pdf != 0.0 {
        *pdf += sun_method_pdf * background_sun_pdf(kg, D);
    }
    if method != 2 && map_method_pdf != 0.0 {
        *pdf += map_method_pdf * background_map_pdf(kg, D);
    }
    D
}

pub fn background_light_pdf(kg: &KernelGlobals, P: Float3, direction: Float3) -> f32 {
    let mut portal_method_pdf = kg.data.background.portal_weight;
    let mut sun_method_pdf = kg.data.background.sun_weight;
    let mut map_method_pdf = kg.data.background.map_weight;

    let mut portal_pdf = 0.0;
    /* Portals are a special case here since we need to compute their pdf in order
     * to find out if we can sample them. */
    if portal_method_pdf > 0.0 {
        /* Evaluate PDF of sampling this direction by portal sampling. */
        let mut is_possible = false;
        portal_pdf = background_portal_pdf(kg, P, direction, -1, Some(&mut is_possible));
        if !is_possible {
            /* Portal sampling is not possible here because all portals point to the wrong side.
             * If other methods can be used instead, do so, otherwise uniform sampling is used as a
             * fallback. */
            portal_method_pdf = 0.0;
        }
    }

    let mut pdf_fac = portal_method_pdf + sun_method_pdf + map_method_pdf;
    if pdf_fac == 0.0 {
        /* Use uniform as a fallback if we can't use any strategy. */
        return 1.0 / M_4PI_F;
    }

    pdf_fac = 1.0 / pdf_fac;
    portal_method_pdf *= pdf_fac;
    sun_method_pdf *= pdf_fac;
    map_method_pdf *= pdf_fac;

    let mut pdf = portal_pdf * portal_method_pdf;
    if sun_method_pdf != 0.0 {
        pdf += background_sun_pdf(kg, direction) * sun_method_pdf;
    }
    if map_method_pdf != 0.0 {
        pdf += background_map_pdf(kg, direction) * map_method_pdf;
    }

    pdf
}

#[inline(always)]
pub fn background_light_tree_parameters<const IN_VOLUME_SEGMENT: bool>(
    centroid: Float3,
    t: f32,
    cos_theta_u: &mut f32,
    distance: &mut Float2,
    point_to_centroid: &mut Float3,
    theta_d: &mut f32,
) -> bool {
    if IN_VOLUME_SEGMENT {
        if t == FLT_MAX {
            /* In world volumes, distant lights can contribute to the lighting of the volume with
             * specific configurations of procedurally generated volumes. Use a ray length of 1.0 in this
             * case to give the distant light some weight, but one that isn't too high for a typical
             * world volume use case. */
            *theta_d = 1.0;
        } else {
            *theta_d = t;
        }
    }

    /* Cover the whole sphere */
    *cos_theta_u = -1.0;

    *distance = make_float2(1.0, 1.0);
    *point_to_centroid = -centroid;

    true
}
