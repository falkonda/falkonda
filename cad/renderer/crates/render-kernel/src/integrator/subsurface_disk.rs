/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/subsurface_disk.h`.
//!
//! BSSRDF using disk based importance sampling.
//!
//! BSSRDF Importance Sampling, SIGGRAPH 2013
//! <http://library.imageworks.com/pdfs/imageworks-library-BSSRDF-sampling.pdf>

use render_math::*;

use crate::bvh::bvh::*;
use crate::bvh::util::*;
use crate::closure::bssrdf::*;
use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::*;
use crate::integrator::state::*;
use crate::kernel_data_fetch;
use crate::sample::lcg::*;
use crate::types::*;
use crate::util::differential::*;

#[inline]
pub fn subsurface_disk_eval(radius: Spectrum, disk_r: f32, r: f32) -> Spectrum {
    let eval = bssrdf_eval(radius, r);
    let pdf = bssrdf_pdf(radius, disk_r);
    if pdf > 0.0 { eval / pdf } else { zero_spectrum() }
}

/// Subsurface scattering step, from a point on the surface to other
/// nearby points on the same object.
#[inline]
pub fn subsurface_disk(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    rng_state: RNGState,
    ray: &mut Ray,
    ss_isect: &mut LocalIntersection,
) -> bool {
    let mut rand_disk = path_state_rng_2D(kg, &rng_state, PRNG_SUBSURFACE_DISK);

    /* Read shading point info from integrator state. */
    let P: Float3 = state.ray.P.into();
    let ray_dP = state.ray.dP;
    let time = state.ray.time;
    let Ng: Float3 = state.subsurface.N.into();
    let object = state.isect.object;
    let path_flag = state.path.flag;

    /* Read subsurface scattering parameters. */
    let radius: Spectrum = state.subsurface.radius.into();

    /* Pick random axis in local frame and point on disk. */
    let mut disk_N = Ng;
    let mut disk_T = zero_float3();
    let mut disk_B = zero_float3();
    let pick_pdf_N;
    let pick_pdf_T;
    let pick_pdf_B;

    make_orthonormals(disk_N, &mut disk_T, &mut disk_B);

    if rand_disk.y < 0.5 {
        pick_pdf_N = 0.5;
        pick_pdf_T = 0.25;
        pick_pdf_B = 0.25;
        rand_disk.y *= 2.0;
    } else if rand_disk.y < 0.75 {
        core::mem::swap(&mut disk_N, &mut disk_T);
        pick_pdf_N = 0.25;
        pick_pdf_T = 0.5;
        pick_pdf_B = 0.25;
        rand_disk.y = (rand_disk.y - 0.5) * 4.0;
    } else {
        core::mem::swap(&mut disk_N, &mut disk_B);
        pick_pdf_N = 0.25;
        pick_pdf_T = 0.25;
        pick_pdf_B = 0.5;
        rand_disk.y = (rand_disk.y - 0.75) * 4.0;
    }

    /* Sample point on disk. */
    let phi = M_2PI_F * rand_disk.y;
    let mut disk_height = 0.0;
    let mut disk_r = 0.0;

    bssrdf_sample(radius, rand_disk.x, &mut disk_r, &mut disk_height);

    let disk_P = to_global2(polar_to_cartesian(disk_r, phi), disk_T, disk_B);

    /* Create ray. */
    ray.P = P + disk_N * disk_height + disk_P;
    ray.D = -disk_N;
    ray.tmin = 0.0;
    ray.tmax = 2.0 * disk_height;
    ray.dP = ray_dP;
    ray.dD = differential_zero_compact();
    ray.time = time;
    ray.self_.object = OBJECT_NONE;
    ray.self_.prim = PRIM_NONE;
    ray.self_.light_object = OBJECT_NONE;
    ray.self_.light_prim = PRIM_NONE;

    /* Intersect with the same object. if multiple intersections are found it
     * will use at most BSSRDF_MAX_HITS hits, a random subset of all hits. */
    let mut lcg_state = lcg_state_init(rng_state.rng_pixel, rng_state.rng_offset, rng_state.sample as u32, 0x68bc21eb);
    let max_hits = BSSRDF_MAX_HITS as i32;

    scene_intersect_local::<false>(kg, ray, ss_isect, object, Some(&mut lcg_state), max_hits);
    let num_eval_hits = min(ss_isect.num_hits, max_hits);
    if num_eval_hits == 0 {
        return false;
    }

    /* Sort for consistent renders between CPU and GPU, independent of the BVH
     * traversal algorithm. */
    sort_intersections_and_normals(&mut ss_isect.hits, &mut ss_isect.Ng, num_eval_hits as u32);

    let mut weights = [zero_spectrum(); BSSRDF_MAX_HITS];
    let mut sum_weights = 0.0;

    for hit in 0..num_eval_hits as usize {
        /* Get geometric normal. */
        let object = ss_isect.hits[hit].object;
        let object_flag = kernel_data_fetch!(kg, object_flag, object);
        let mut hit_Ng = ss_isect.Ng[hit];
        if (path_flag & PATH_RAY_SUBSURFACE_BACKFACING) != 0 {
            hit_Ng = -hit_Ng;
        }
        if object_negative_scale_applied(object_flag) {
            hit_Ng = -hit_Ng;
        }

        if (object_flag & SD_OBJECT_TRANSFORM_APPLIED) == 0 {
            /* Transform normal to world space. */
            let mut itfm = Transform::default();
            object_fetch_transform_motion_test(kg, object, time, Some(&mut itfm));
            hit_Ng = normalize(transform_direction_transposed(&itfm, hit_Ng));
        }

        /* Quickly retrieve P and Ng without setting up ShaderData. */
        let hit_P = ray.P + ray.D * ss_isect.hits[hit].t;

        /* Probability densities for local frame axes. */
        let pdf_N = pick_pdf_N * fabsf(dot(disk_N, hit_Ng));
        let pdf_T = pick_pdf_T * fabsf(dot(disk_T, hit_Ng));
        let pdf_B = pick_pdf_B * fabsf(dot(disk_B, hit_Ng));

        /* Multiple importance sample between 3 axes, power heuristic
         * found to be slightly better than balance heuristic. pdf_N
         * in the MIS weight and denominator cancelled out. */
        let mut w = pdf_N / (sqr(pdf_N) + sqr(pdf_T) + sqr(pdf_B));
        if ss_isect.num_hits > max_hits {
            w *= ss_isect.num_hits as f32 / max_hits as f32;
        }

        /* Real distance to sampled point. */
        let r = len(hit_P - P);

        /* Evaluate profiles. */
        let weight = subsurface_disk_eval(radius, disk_r, r) * w;

        /* Store result. */
        ss_isect.Ng[hit] = hit_Ng;
        weights[hit] = weight;
        sum_weights += average(fabs(weight));
    }

    if sum_weights == 0.0 {
        return false;
    }

    /* Use importance resampling, sampling one of the hits proportional to weight. */
    let rand_resample = path_state_rng_1D(kg, &rng_state, PRNG_SUBSURFACE_DISK_RESAMPLE);
    let r = rand_resample * sum_weights;
    let mut partial_sum = 0.0;

    for hit in 0..num_eval_hits as usize {
        let weight = weights[hit];
        let sample_weight = average(fabs(weight));
        let next_sum = partial_sum + sample_weight;

        if r < next_sum {
            /* Return exit point. */
            let resampled_weight = weight * sum_weights / sample_weight;
            state.path.throughput *= resampled_weight;
            ss_isect.hits[0] = ss_isect.hits[hit];
            ss_isect.Ng[0] = ss_isect.Ng[hit];

            ray.P = ray.P + ray.D * ss_isect.hits[hit].t;
            ray.D = ss_isect.Ng[hit];
            ray.tmin = 0.0;
            ray.tmax = 1.0;

            return true;
        }

        partial_sum = next_sum;
    }

    false
}
