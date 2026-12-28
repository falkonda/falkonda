/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/subsurface_random_walk.h`.
//!
//! Random walk subsurface scattering.
//!
//! "Practical and Controllable Subsurface Scattering for Production Path
//! Tracing". Matt Jen-Yuan Chiang, Peter Kutz, Brent Burley. SIGGRAPH 2016.
//!
//! Support for anisotropy from:
//! "Path Traced Subsurface Scattering using Anisotropic Phase Functions
//! and Non-Exponential Free Flights".
//! Magnus Wrenninge, Ryusuke Villemin, Christophe Hery.
//! <https://graphics.pixar.com/library/PathTracedSubsurface/>

#![allow(clippy::excessive_precision)]

use render_math::*;

use crate::bvh::bvh::*;
use crate::closure::volume::*;
use crate::closure::volume_util::*;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::*;
use crate::integrator::state::*;
use crate::types::*;
use crate::util::differential::*;

/// `subsurface_random_walk_remap` for one channel.
pub fn subsurface_random_walk_remap(albedo: f32, d: f32, g: f32, sigma_t: &mut f32, alpha: &mut f32) {
    /* Compute attenuation and scattering coefficients from albedo. */
    let g2 = g * g;
    let g3 = g2 * g;
    let g4 = g3 * g;
    let g5 = g4 * g;
    let g6 = g5 * g;
    let g7 = g6 * g;

    let A = 1.8260523782
        + -1.28451056436 * g
        + -1.79904629312 * g2
        + 9.19393289202 * g3
        + -22.8215585862 * g4
        + 32.0234874259 * g5
        + -23.6264803333 * g6
        + 7.21067002658 * g7;
    let B = 4.98511194385
        + 0.127355959438
            * expf(
                31.1491581433 * g
                    + -201.847017512 * g2
                    + 841.576016723 * g3
                    + -2018.09288505 * g4
                    + 2731.71560286 * g5
                    + -1935.41424244 * g6
                    + 559.009054474 * g7,
            );
    let C = 1.09686102424
        + -0.394704063468 * g
        + 1.05258115941 * g2
        + -8.83963712726 * g3
        + 28.8643230661 * g4
        + -46.8802913581 * g5
        + 38.5402837518 * g6
        + -12.7181042538 * g7;
    let D = 0.496310210422
        + 0.360146581622 * g
        + -2.15139309747 * g2
        + 17.8896899217 * g3
        + -55.2984010333 * g4
        + 82.065982243 * g5
        + -58.5106008578 * g6
        + 15.8478295021 * g7;
    let E = 4.23190299701
        + 0.00310603949088
            * expf(
                76.7316253952 * g
                    + -594.356773233 * g2
                    + 2448.8834203 * g3
                    + -5576.68528998 * g4
                    + 7116.60171912 * g5
                    + -4763.54467887 * g6
                    + 1303.5318055 * g7,
            );
    let F = 2.40602999408
        + -2.51814844609 * g
        + 9.18494908356 * g2
        + -79.2191708682 * g3
        + 259.082868209 * g4
        + -403.613804597 * g5
        + 302.85712436 * g6
        + -87.4370473567 * g7;

    let blend = powf(albedo, 0.25);

    *alpha = (1.0 - blend) * A * powf(atanf(B * albedo), C) + blend * D * powf(atanf(E * albedo), F);
    *alpha = clamp(*alpha, 0.0, 0.999999); // because of numerical precision

    let sigma_t_prime = 1.0 / fmaxf(d, 1e-16);
    *sigma_t = sigma_t_prime / (1.0 - g);
}

/// `subsurface_random_walk_remap` for a spectrum.
///
/// Mapping from subsurface color and anisotropy to single scatter albedo, taken from
/// "A Hitchhiker's Guide to Multiple Scattering" by Eugene d'Eon, v0.3.2 Eq (53.7),
/// <https://eugenedeon.com/hitchhikers>
pub fn subsurface_random_walk_remap_van_de_hulst(
    color: Spectrum,
    radius: Spectrum,
    g: f32,
    sigma_t: &mut Spectrum,
    alpha: &mut Spectrum,
) {
    let s_sq = sqr(4.20863 * color - sqrt(9.59217 + 41.6808 * color + 17.7126 * sqr(color)) + 4.09712);
    *alpha = safe_divide(1.0 - s_sq, 1.0 - g * s_sq);

    /* Clamp to avoid numerical issues. */
    *alpha = clamp(*alpha, zero_spectrum(), make_spectrum(0.999999));

    *sigma_t = reciprocal(max(radius, make_spectrum(1e-16)));
}

pub fn subsurface_random_walk_coefficients(
    albedo: Spectrum,
    radius: Spectrum,
    anisotropy: f32,
    van_de_hulst: bool,
    sigma_t: &mut Spectrum,
    alpha: &mut Spectrum,
    throughput: &mut Spectrum,
) {
    if van_de_hulst {
        subsurface_random_walk_remap_van_de_hulst(albedo, radius, anisotropy, sigma_t, alpha);
    } else {
        for i in 0..3 {
            subsurface_random_walk_remap(albedo[i], radius[i], anisotropy, &mut sigma_t[i], &mut alpha[i]);
        }
    }

    /* Throughput already contains closure weight at this point, which includes the
     * albedo, as well as closure mixing and Fresnel weights. Divide out the albedo
     * which will be added through scattering. */
    *throughput = safe_divide_color(*throughput, albedo, 0.0);

    /* With low albedo values (like 0.025) we get diffusion_length 1.0 and
     * infinite phase functions. To avoid a sharp discontinuity as we go from
     * such values to 0.0, increase alpha and reduce the throughput to compensate. */
    let min_alpha = 0.2;
    for i in 0..3 {
        if alpha[i] < min_alpha {
            throughput[i] *= alpha[i] / min_alpha;
            alpha[i] = min_alpha;
        }
    }
}

/* References for Dwivedi sampling:
 *
 * [1] "A Zero-variance-based Sampling Scheme for Monte Carlo Subsurface Scattering"
 * by Jaroslav Křivánek and Eugene d'Eon (SIGGRAPH 2014)
 * https://cgg.mff.cuni.cz/~jaroslav/papers/2014-zerovar/
 *
 * [2] "Improving the Dwivedi Sampling Scheme"
 * by Johannes Meng, Johannes Hanika, and Carsten Dachsbacher (EGSR 2016)
 * https://cg.ivd.kit.edu/1951.php
 *
 * [3] "Zero-Variance Theory for Efficient Subsurface Scattering"
 * by Eugene d'Eon and Jaroslav Křivánek (SIGGRAPH 2020)
 * https://iliyan.com/publications/RenderingCourse2020
 */

#[inline(always)]
pub fn eval_phase_dwivedi(v: f32, phase_log: f32, cos_theta: f32) -> f32 {
    /* Eq. 9 from [2] using precomputed log((v + 1) / (v - 1)) */
    1.0 / ((v - cos_theta) * phase_log)
}

#[inline(always)]
pub fn sample_phase_dwivedi(v: f32, phase_log: f32, rand: f32) -> f32 {
    /* Based on Eq. 10 from [2]: `v - (v + 1) * pow((v - 1) / (v + 1), rand)`
     * Since we're already pre-computing `phase_log = log((v + 1) / (v - 1))` for the evaluation,
     * we can implement the power function like this. */
    v - (v + 1.0) * expf(-rand * phase_log)
}

#[inline(always)]
pub fn diffusion_length_dwivedi(alpha: f32) -> f32 {
    /* Eq. 67 from [3] */
    1.0 / sqrtf(1.0 - powf(alpha, 2.44294 - 0.0215813 * alpha + 0.578637 / alpha))
}

#[inline(always)]
pub fn direction_from_cosine(D: Float3, cos_theta: f32, randv: f32) -> Float3 {
    let phi = M_2PI_F * randv;
    let dir = spherical_cos_to_direction(cos_theta, phi);

    let mut T = zero_float3();
    let mut B = zero_float3();
    make_orthonormals(D, &mut T, &mut B);
    to_global(dir, T, B, D)
}

#[inline(always)]
pub fn subsurface_random_walk_pdf(
    sigma_t: Spectrum,
    t: f32,
    hit: bool,
    transmittance: Option<&mut Spectrum>,
) -> Spectrum {
    let T = volume_color_transmittance(sigma_t, t);
    if let Some(transmittance) = transmittance {
        *transmittance = T;
    }
    if hit { T } else { sigma_t * T }
}

/// The value represents the cutoff level of the similarity code.
const SUBSURFACE_RANDOM_WALK_SIMILARITY_LEVEL: i32 = 9;

#[inline]
pub fn subsurface_random_walk(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    mut rng_state: RNGState,
    ray: &mut Ray,
    ss_isect: &mut LocalIntersection,
) -> bool {
    let P: Float3 = state.ray.P.into();
    let D: Float3 = state.ray.D.into();
    let ray_dP = state.ray.dP;
    let time = state.ray.time;
    let N: Float3 = state.subsurface.N.into();
    let object = state.isect.object;
    let prim = state.isect.prim;

    /* Setup ray. */
    ray.P = P;
    ray.D = D;
    ray.tmin = 0.0;
    ray.tmax = FLT_MAX;
    ray.time = time;
    ray.dP = ray_dP;
    ray.dD = differential_zero_compact();
    ray.self_.object = object;
    ray.self_.prim = prim;
    ray.self_.light_object = OBJECT_NONE;
    ray.self_.light_prim = PRIM_NONE;

    /* Convert subsurface to volume coefficients.
     * The single-scattering albedo is named alpha to avoid confusion with the surface albedo. */
    let albedo = state.subsurface.albedo;
    let radius: Spectrum = state.subsurface.radius.into();
    let mut anisotropy = state.subsurface.anisotropy;

    let van_de_hulst = if anisotropy >= 1.0 {
        /* Legacy random walk was mapped from (-1, 1) to (1, 3) when stored in integrator state.
         * Remap to the original value. */
        anisotropy -= 2.0;
        /* Legacy mapping doesn't support negative range, use Van de Hulst instead. */
        anisotropy < 0.0
    } else {
        /* Use Van de Hulst mapping for the new random walk model. */
        true
    };

    let mut sigma_t = zero_spectrum();
    let mut alpha = zero_spectrum();
    let mut throughput: Spectrum = state.path.throughput.into();
    subsurface_random_walk_coefficients(
        albedo,
        radius,
        anisotropy,
        van_de_hulst,
        &mut sigma_t,
        &mut alpha,
        &mut throughput,
    );
    let sigma_s = sigma_t * alpha;

    /* Theoretically it should be better to use the exact alpha for the channel we're sampling at
     * each bounce, but in practice there doesn't seem to be a noticeable difference in exchange
     * for making the code significantly more complex and slower (if direction sampling depends on
     * the sampled channel, we need to compute its PDF per-channel and consider it for MIS later on).
     *
     * Since the strength of the guided sampling increases as alpha gets lower, using a value that
     * is too low results in fireflies while one that's too high just gives a bit more noise.
     * Therefore, the code here uses the highest of the three albedos to be safe. */
    let diffusion_length = diffusion_length_dwivedi(reduce_max(alpha));

    if diffusion_length == 1.0 {
        /* With specific values of alpha the length might become 1, which in asymptotic makes phase to
         * be infinite. After first bounce it will cause throughput to be 0. Do early output, avoiding
         * numerical issues and extra unneeded work. */
        return false;
    }

    /* Precompute term for phase sampling. */
    let phase_log = logf((diffusion_length + 1.0) / (diffusion_length - 1.0));

    /* Modify state for RNGs, decorrelated from other paths. */
    path_state_rng_scramble(&mut rng_state, 0xdeadbeef_u32 as i32);

    /* Random walk until we hit the surface again. */
    let mut hit = false;
    let mut have_opposite_interface = false;
    let mut opposite_distance = 0.0;

    /* Our heuristic, a compromise between guiding and classic. */
    let guided_fraction = 1.0 - fmaxf(0.5, powf(fabsf(anisotropy), 0.125));

    let sigma_s_star = sigma_s * (1.0 - anisotropy);
    let sigma_t_star = sigma_t - sigma_s + sigma_s_star;
    let sigma_t_org = sigma_t;
    let sigma_s_org = sigma_s;
    let anisotropy_org = anisotropy;
    let guided_fraction_org = guided_fraction;

    for bounce in 0..BSSRDF_MAX_BOUNCES {
        /* Advance random number offset. */
        rng_state.rng_offset = rng_state.rng_offset.wrapping_add(PRNG_BOUNCE_NUM as u32);

        // shadow with local variables according to depth
        let (anisotropy, guided_fraction, sigma_t, sigma_s) = if bounce <= SUBSURFACE_RANDOM_WALK_SIMILARITY_LEVEL {
            (anisotropy_org, guided_fraction_org, sigma_t_org, sigma_s_org)
        } else {
            // back to isotropic heuristic from Blender
            (0.0, 0.75, sigma_t_star, sigma_s_star)
        };

        /* Sample color channel, use MIS with balance heuristic. */
        let mut rchannel = path_state_rng_1D(kg, &rng_state, PRNG_SUBSURFACE_COLOR_CHANNEL);
        let mut channel_pdf = zero_spectrum();
        let channel = volume_sample_channel(alpha, throughput, &mut rchannel, &mut channel_pdf);
        let mut sample_sigma_t = volume_channel_get(sigma_t, channel);
        let randt = path_state_rng_1D(kg, &rng_state, PRNG_SUBSURFACE_SCATTER_DISTANCE);

        /* We need the result of the ray-cast to compute the full guided PDF, so just remember the
         * relevant terms to avoid recomputing them later. */
        let mut backward_fraction = 0.0;
        let mut forward_pdf_factor = 0.0;
        let mut forward_stretching = 1.0;
        let mut backward_pdf_factor = 0.0;
        let mut backward_stretching = 1.0;

        /* For the initial ray, we already know the direction, so just do classic distance sampling. */
        if bounce > 0 {
            /* Decide whether we should use guided or classic sampling. */
            let guided = path_state_rng_1D(kg, &rng_state, PRNG_SUBSURFACE_GUIDE_STRATEGY) < guided_fraction;

            /* Determine if we want to sample away from the incoming interface.
             * This only happens if we found a nearby opposite interface, and the probability for it
             * depends on how close we are to it already.
             * This probability term comes from the recorded presentation of [3]. */
            let mut guide_backward = false;
            if have_opposite_interface {
                /* Compute distance of the random walk between the tangent plane at the starting point
                 * and the assumed opposite interface (the parallel plane that contains the point we
                 * found in our ray query for the opposite side). */
                let x = clamp(dot(ray.P - P, -N), 0.0, opposite_distance);
                backward_fraction = 1.0 / (1.0 + expf((opposite_distance - 2.0 * x) / diffusion_length));
                guide_backward = path_state_rng_1D(kg, &rng_state, PRNG_SUBSURFACE_GUIDE_DIRECTION) < backward_fraction;
            }

            /* Sample scattering direction. */
            let rand_scatter = path_state_rng_2D(kg, &rng_state, PRNG_SUBSURFACE_BSDF);
            let mut cos_theta;
            let mut hg_pdf = 0.0;
            if guided {
                cos_theta = sample_phase_dwivedi(diffusion_length, phase_log, rand_scatter.x);
                /* The backwards guiding distribution is just mirrored along `sd->N`, so swapping the
                 * sign here is enough to sample from that instead. */
                if guide_backward {
                    cos_theta = -cos_theta;
                }
                let newD = direction_from_cosine(N, cos_theta, rand_scatter.y);
                hg_pdf = phase_henyey_greenstein(dot(ray.D, newD), anisotropy);
                ray.D = newD;
            } else {
                let newD = phase_henyey_greenstein_sample(ray.D, anisotropy, rand_scatter, &mut hg_pdf);
                cos_theta = dot(newD, N);
                ray.D = newD;
            }

            /* Compute PDF factor caused by phase sampling (as the ratio of guided / classic).
             * Since phase sampling is channel-independent, we can get away with applying a factor
             * to the guided PDF, which implicitly means pulling out the classic PDF term and letting
             * it cancel with an equivalent term in the numerator of the full estimator.
             * For the backward PDF, we again reuse the same probability distribution with a sign swap.
             */
            forward_pdf_factor = M_1_2PI_F * eval_phase_dwivedi(diffusion_length, phase_log, cos_theta) / hg_pdf;
            backward_pdf_factor = M_1_2PI_F * eval_phase_dwivedi(diffusion_length, phase_log, -cos_theta) / hg_pdf;

            /* Prepare distance sampling.
             * For the backwards case, this also needs the sign swapped since now directions against
             * `sd->N` (and therefore with negative cos_theta) are preferred. */
            forward_stretching = 1.0 - cos_theta / diffusion_length;
            backward_stretching = 1.0 + cos_theta / diffusion_length;
            if guided {
                sample_sigma_t *= if guide_backward { backward_stretching } else { forward_stretching };
            }
        }

        /* Sample distance along ray. */
        let mut t = -logf(1.0 - randt) / sample_sigma_t;

        /* On the first bounce, we use the ray-cast to check if the opposite side is nearby.
         * If yes, we will later use backwards guided sampling in order to have a decent
         * chance of connecting to it. */
        if bounce == 0 {
            ray.tmax = max(t, 10.0 / (reduce_min(sigma_t)));
        } else {
            ray.tmax = t;
            /* After the first bounce the object can intersect the same surface again */
            ray.self_.object = OBJECT_NONE;
            ray.self_.prim = PRIM_NONE;
        }
        scene_intersect_local::<true>(kg, ray, ss_isect, object, None, 1);
        hit = ss_isect.num_hits > 0;

        if hit {
            ray.tmax = ss_isect.hits[0].t;
        }

        if bounce == 0 {
            /* Check if we hit the opposite side. */
            if hit {
                have_opposite_interface = true;
                opposite_distance = dot(ray.P + ray.tmax * ray.D - P, -N);
            }
            /* Apart from the opposite side check, we were supposed to only trace up to distance t,
             * so check if there would have been a hit in that case. */
            hit = ray.tmax < t;
        }

        /* Use the distance to the exit point for the throughput update if we found one. */
        if hit {
            t = ray.tmax;
        }

        /* Advance to new scatter location. */
        ray.P += t * ray.D;

        let mut transmittance = zero_spectrum();
        let mut pdf = subsurface_random_walk_pdf(sigma_t, t, hit, Some(&mut transmittance));
        if bounce > 0 {
            /* Compute PDF just like we do for classic sampling, but with the stretched sigma_t. */
            let mut guided_pdf = subsurface_random_walk_pdf(forward_stretching * sigma_t, t, hit, None);

            if have_opposite_interface {
                /* First step of MIS: Depending on geometry we might have two methods for guided
                 * sampling, so perform MIS between them. */
                let back_pdf = subsurface_random_walk_pdf(backward_stretching * sigma_t, t, hit, None);
                guided_pdf = mix(guided_pdf * forward_pdf_factor, back_pdf * backward_pdf_factor, backward_fraction);
            } else {
                /* Just include phase sampling factor otherwise. */
                guided_pdf *= forward_pdf_factor;
            }

            /* Now we apply the MIS balance heuristic between the classic and guided sampling. */
            pdf = mix(pdf, guided_pdf, guided_fraction);
        }

        /* Finally, we're applying MIS again to combine the three color channels.
         * Altogether, the MIS computation combines up to nine different estimators:
         * {classic, guided, backward_guided} x {r, g, b} */
        throughput *= (if hit { transmittance } else { sigma_s * transmittance }) / dot(channel_pdf, pdf);

        if hit {
            /* If we hit the surface, we are done. */
            break;
        }
        if reduce_max(throughput) < VOLUME_THROUGHPUT_EPSILON {
            /* Avoid unnecessary work and precision issue when throughput gets really small. */
            break;
        }
    }

    if hit {
        debug_assert!(isfinite_safe(throughput));

        state.path.throughput = throughput.into();
    }

    hit
}
