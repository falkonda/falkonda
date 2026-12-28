/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/subsurface.h`.

use render_math::*;

use crate::bvh::util::*;
use crate::closure::bsdf_diffuse::*;
use crate::closure::bsdf_microfacet::*;
use crate::closure::bssrdf::*;
use crate::features::*;
use crate::globals::KernelGlobals;
use crate::integrator::intersect_volume_stack::*;
use crate::integrator::path_state::*;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::state_util::*;
use crate::integrator::subsurface_disk::*;
use crate::integrator::subsurface_random_walk::*;
use crate::integrator::surface_shader::*;
use crate::kernel_data_fetch;
use crate::sample::mapping::*;
use crate::svm::types::*;
use crate::types::*;
use crate::util::differential::*;

/// `sc` is the closure that holds `bssrdf`.
#[inline]
pub fn subsurface_entry_bounce(
    kg: &KernelGlobals,
    sc: &ShaderClosure,
    bssrdf: &Bssrdf,
    sd: &ShaderData,
    rng_state: &RNGState,
    wo: &mut Float3,
) -> bool {
    let mut rand_bsdf = path_state_rng_2D(kg, rng_state, PRNG_SUBSURFACE_BSDF);

    if sc.type_ == CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID {
        /* CLOSURE_BSSRDF_RANDOM_WALK_SKIN_ID has a 50% chance to sample a diffuse entry bounce.
         * Also, for the refractive entry, it uses a fixed roughness of 1.0. */
        if rand_bsdf.x < 0.5 {
            rand_bsdf.x *= 2.0;
            let mut pdf = 0.0;
            sample_cos_hemisphere(-sc.N, rand_bsdf, wo, &mut pdf);
            return true;
        }
        rand_bsdf.x = 2.0 * (rand_bsdf.x - 0.5);
    }

    let cos_NI = dot(sc.N, sd.wi);
    if cos_NI <= 0.0 {
        return false;
    }

    let mut X = zero_float3();
    let mut Y = zero_float3();
    let Z = sc.N;
    make_orthonormals(Z, &mut X, &mut Y);

    let alpha = bssrdf.alpha;
    let neta = 1.0 / bssrdf.ior;

    /* Sample microfacet normal by transforming to/from local coordinates. */
    let local_I = make_float3(dot(X, sd.wi), dot(Y, sd.wi), cos_NI);
    let local_H = microfacet_ggx_sample_vndf(local_I, alpha, alpha, rand_bsdf);
    let H = to_global(local_H, X, Y, Z);

    let cos_HI = dot(H, sd.wi);
    let arg = 1.0 - (sqr(neta) * (1.0 - sqr(cos_HI)));
    /* We clamp subsurface IOR to be above 1, so there should never be TIR. */
    debug_assert!(arg >= 0.0);

    let dnp = max(sqrtf(arg), 1e-7);
    let nK = (neta * cos_HI) - dnp;
    *wo = -(neta * sd.wi) + (nK * H);
    true
    /* NOTE: For a proper refractive GGX interface, we should be computing lambdaI and lambdaO
     * and multiplying the throughput by BSDF/pdf, which for VNDF sampling works out to
     * `(1 + lambdaI) / (1 + lambdaI + lambdaO)`.
     * However, this causes darkening due to the single-scattering approximation, which we'd
     * then have to correct with a lookup table.
     * Since we only really care about the directional distribution here, it's much easier to
     * just skip all that instead. */
}

/// `sc` is the place of the closure in `sd`. Returns a `ClosureLabel`.
pub fn subsurface_bounce(kg: &KernelGlobals, state: &mut IntegratorState, sd: &ShaderData, sc: usize) -> i32 {
    let sc = &sd.closure[sc];

    /* Setup path state for intersect_subsurface kernel. */
    let bssrdf: Bssrdf = sc.get();

    /* Setup ray into surface. */
    state.ray.P = sd.P.into();
    state.ray.tmin = 0.0;
    state.ray.tmax = FLT_MAX;
    state.ray.dP = differential_make_compact(sd.dP);
    state.ray.dD = differential_zero_compact();

    /* Advance random number offset for bounce. */
    state.path.rng_offset = state.path.rng_offset.wrapping_add(PRNG_BOUNCE_NUM as u16);

    /* Compute weight, optionally including Fresnel from entry point. */
    let weight = surface_shader_bssrdf_sample_weight(sd, sc);
    state.path.throughput *= weight;

    let path_visibility = state.path.visibility as PathRayVisibility & !PATH_RAY_VISIBILITY_CAMERA;
    let mut path_flag = state.path.flag;
    if sc.type_ == CLOSURE_BSSRDF_BURLEY_ID {
        /* We should never have two consecutive BSSRDF bounces, the second one should
         * be converted to a diffuse BSDF to avoid this. */
        debug_assert!((state.path.flag & PATH_RAY_DIFFUSE_ANCESTOR) == 0);

        path_flag |= PATH_RAY_SUBSURFACE_DISK;
        state.subsurface.N = sd.Ng.into();
    } else {
        path_flag |= PATH_RAY_SUBSURFACE_RANDOM_WALK;

        /* Sample entry bounce into the material. */
        let mut rng_state = RNGState::default();
        path_state_rng_load(state, &mut rng_state);
        let mut wo = zero_float3();
        if !subsurface_entry_bounce(kg, sc, &bssrdf, sd, &rng_state, &mut wo) || dot(sd.Ng, wo) >= 0.0 {
            /* Sampling failed, give up on this bounce. */
            return LABEL_NONE;
        }
        state.ray.D = wo.into();
        state.subsurface.N = sd.N.into();
    }

    if (sd.runtime_flag & SR_BACKFACING) != 0 {
        path_flag |= PATH_RAY_SUBSURFACE_BACKFACING;
    }

    state.path.visibility = path_visibility as u8;
    state.path.flag = path_flag;

    if (kg.data.kernel_features & KERNEL_FEATURE_LIGHT_PASSES) != 0 && state.path.bounce == 0 {
        state.path.pass_diffuse_weight = one_spectrum();
        state.path.pass_glossy_weight = zero_spectrum();
    }

    /* Pass BSSRDF parameters. */
    state.subsurface.albedo = bssrdf.albedo;
    state.subsurface.radius = bssrdf.radius.into();
    /* Encode the bssrdf type in anisotropy. */
    state.subsurface.anisotropy =
        if sc.type_ == CLOSURE_BSSRDF_RANDOM_WALK_ID { bssrdf.anisotropy } else { bssrdf.anisotropy + 2.0 };

    LABEL_SUBSURFACE_SCATTER
}

pub fn subsurface_shader_data_setup(kg: &KernelGlobals, sd: &mut ShaderData) {
    /* Get bump mapped normal from shader evaluation at exit point. */
    let mut N = sd.N;
    if (sd.shader_flag & SD_HAS_BSSRDF_BUMP) != 0 {
        N = surface_shader_bssrdf_normal(sd);
    }

    /* Setup diffuse BSDF at the exit point. This replaces shader_eval_surface. */
    sd.runtime_flag &= !SR_CLOSURE_FLAG;
    sd.num_closure = 0;
    sd.num_closure_left = kg.data.max_closures as i32;

    let weight = one_spectrum();
    bsdf_diffuse_setup(sd, N, weight);
}

/// Returns false if the path ends.
#[inline]
pub fn subsurface_scatter(kg: &KernelGlobals, state: &mut IntegratorState) -> bool {
    let mut rng_state = RNGState::default();
    path_state_rng_load(state, &mut rng_state);

    let mut ray = Ray::default();
    let mut ss_isect = LocalIntersection::default();

    if (state.path.flag & PATH_RAY_SUBSURFACE_RANDOM_WALK) != 0 {
        if !subsurface_random_walk(kg, state, rng_state, &mut ray, &mut ss_isect) {
            return false;
        }
    } else if !subsurface_disk(kg, state, rng_state, &mut ray, &mut ss_isect) {
        return false;
    }

    /* Update volume stack if needed. */
    if kg.data.integrator.use_volumes != 0 {
        let object = ss_isect.hits[0].object;
        let object_flag = kernel_data_fetch!(kg, object_flag, object);

        if (object_flag & SD_OBJECT_INTERSECTS_VOLUME) != 0 {
            let P: Float3 = state.ray.P.into();

            integrator_volume_stack_update_for_subsurface(kg, state, P, ray.P);
        }
    }

    /* Pretend ray is coming from the outside towards the exit point. This ensures
     * correct front/back facing normals.
     * TODO of the original: find a more elegant solution? */
    ray.P += ray.D * ray.tmax * 2.0;
    ray.D = -ray.D;

    integrator_state_write_isect(state, &ss_isect.hits[0]);
    integrator_state_write_ray(state, &ray);

    /* Advance random number offset for bounce. */
    state.path.rng_offset = state.path.rng_offset.wrapping_add(PRNG_BOUNCE_NUM as u16);

    let shader = intersection_get_shader(kg, &ss_isect.hits[0]);
    let shader_flags = kernel_data_fetch!(kg, shaders, shader).flags;
    let object_flags = intersection_get_object_flags(kg, &ss_isect.hits[0]);
    let use_caustics = kg.data.integrator.use_caustics != 0 && (object_flags & SD_OBJECT_CAUSTICS_RECEIVER) != 0;
    let use_raytrace_kernel = (shader_flags & SD_HAS_RAYTRACE) != 0;

    if use_caustics {
        integrator_path_next(
            state,
            DEVICE_KERNEL_INTEGRATOR_INTERSECT_SUBSURFACE,
            DEVICE_KERNEL_INTEGRATOR_INTERSECT_MNEE,
        );
    } else if use_raytrace_kernel {
        integrator_path_next_sorted(
            kg,
            state,
            DEVICE_KERNEL_INTEGRATOR_INTERSECT_SUBSURFACE,
            DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE_RAYTRACE,
            shader as u32,
        );
    } else {
        integrator_path_next_sorted(
            kg,
            state,
            DEVICE_KERNEL_INTEGRATOR_INTERSECT_SUBSURFACE,
            DEVICE_KERNEL_INTEGRATOR_SHADE_SURFACE,
            shader as u32,
        );
    }

    true
}
