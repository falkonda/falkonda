/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/film/denoising_passes.h`.

use render_math::*;

use crate::camera::camera::*;
use crate::closure::bsdf::*;
use crate::film::write::*;
use crate::geom::primitive::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::surface_shader::surface_shader_alpha;
use crate::svm::types::*;
use crate::types::*;

/// Where the camera looks: the third column of `cameratoworld`.
#[inline(always)]
fn camera_direction(kg: &KernelGlobals) -> Float3 {
    let cameratoworld = &kg.data.cam.cameratoworld;
    make_float3(cameratoworld.x.z, cameratoworld.y.z, cameratoworld.z.z)
}

#[inline(always)]
pub fn denoising_depth_compute(
    kg: &KernelGlobals,
    state: &IntegratorState,
    sd: &ShaderData,
    denoising_feature_throughput: Spectrum,
    follow_reflections: bool,
) -> f32 {
    let mut depth;
    let d = sd.ray_length - state.ray.tmin;
    if follow_reflections {
        /* Write the ray length minus tmin. */
        depth = d;
    } else {
        /* Write the camera z depth. */
        let prev_P = sd.P + sd.wi * d;
        let prev_depth = camera_z_depth(kg, prev_P);
        let new_depth = camera_z_depth(kg, sd.P);
        depth = new_depth - prev_depth;
    }

    /* Include nearclip distance for the first bounce only to make sure that the depth value will
     * never be lower than the near clip plane. OIDN expects the denoising depth to be in the range
     * [near, far]. For orthographic cameras this is skipped, as `nearclip = -farclip / 2` is used
     * and OIDN does not accept negative near clip planes.*/
    if state.path.bounce == 0
        && state.path.transparent_bounce == 0
        && state.path.volume_bounds_bounce == 0
        && kg.data.cam.nearclip > 0.0
    {
        if follow_reflections && kg.data.cam.type_ == CAMERA_PERSPECTIVE {
            /* Depth is a ray length here, so add the ray length from the camera to the near clip plane
             * rather than the near clip z-depth. */
            let camD = camera_direction(kg);
            depth += kg.data.cam.nearclip / dot(-sd.wi, camD);
        } else {
            depth += kg.data.cam.nearclip;
        }
    }

    ensure_finite(depth * average(denoising_feature_throughput))
}

pub fn film_write_denoising_features_surface(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    path_flag: u32,
    sd: &ShaderData,
    render_buffer: &mut [f32],
) {
    if (path_flag & PATH_RAY_DENOISING_FEATURES) == 0 {
        return;
    }

    /* Don't write denoising passes for paths that were split off for shadow catchers
     * to avoid double-counting. */
    if (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0 {
        return;
    }

    let film = &kg.data.film;
    let use_albedo_roughness_weighting =
        (film.denoising_pass_options_flag & DENOISING_PASS_USE_ALBEDO_ROUGHNESS_WEIGHTING) != 0;

    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);

    let mut normal = zero_float3();
    let mut diffuse_albedo = zero_spectrum();
    let mut specular_albedo = zero_spectrum();
    let mut transparent_albedo = zero_spectrum();
    let mut specular_roughness = 0.0f32;
    let mut sum_weight = 0.0f32;
    let mut sum_nonspecular_weight = 0.0f32;

    for sc in &sd.closure[..sd.num_closure as usize] {
        if !CLOSURE_IS_BSDF_OR_BSSRDF(sc.type_) {
            continue;
        }

        /* Transparency always passes through. */
        if CLOSURE_IS_BSDF_TRANSPARENT(sc.type_) {
            transparent_albedo += sc.weight;
            continue;
        }

        let albedo = closure_albedo(kg, sd, sc, true, true);
        let closure_weight = average(albedo);

        /* All closures contribute to the normal feature, but only diffuse-like ones to the albedo.
         * (The original treats far-field hair, CLOSURE_BSDF_HAIR_HUANG_ID, in its own way: there is no hair here.) */
        normal += sc.N * closure_weight;

        /* bsdf_get_specular_roughness_squared returns GGX alpha squared (alpha_x*alpha_y). Use sqrtf
         * to get GGX alpha. */
        let roughness = sqrtf(bsdf_get_specular_roughness_squared(sc));

        /* Transition smoothly from specular to diffuse between 0.0 and 0.15 roughness. */
        let diffuse_weight = smoothstep(0.0, 0.15, roughness);

        if use_albedo_roughness_weighting {
            diffuse_albedo += albedo * diffuse_weight;
            specular_albedo += albedo * (1.0 - diffuse_weight);
        } else if CLOSURE_IS_BSDF_DIFFUSE(sc.type_) || CLOSURE_IS_BSSRDF(sc.type_) {
            diffuse_albedo += albedo;
        } else if CLOSURE_IS_BSDF_GLOSSY(sc.type_) || CLOSURE_IS_GLASS(sc.type_) {
            specular_albedo += albedo;
        }
        /* Apply sqrtf again to convert GGX alpha to perceptual roughness. */
        specular_roughness += sqrtf(roughness) * closure_weight;

        sum_weight += closure_weight;
        sum_nonspecular_weight += closure_weight * diffuse_weight;
    }

    /* Fraction of non-transparent closures, for smooth blending at transparent surfaces. */
    let transparent_weight = average(transparent_albedo);
    let total_weight = sum_weight + transparent_weight;

    /* Blend between writing features at this bounce vs. deferring to the next bounce based
     * on the proportion of diffuse closures. Smoothly transition between 0.0 and 0.5 diffuse
     * fraction. */
    let mut feature_weight = 0.0;
    if sum_weight > 0.0 {
        normal /= sum_weight;
        specular_roughness /= sum_weight;

        feature_weight = smoothstep(0.0, 0.5, sum_nonspecular_weight / sum_weight);
    }

    let deferred_feature_weight = 1.0 - feature_weight;

    /* Whether to defer features to the next bounce for individual passes. */
    let follow_reflections = (film.denoising_pass_options_flag & DENOISING_PASS_FOLLOW_REFLECTIONS) != 0;
    if !follow_reflections {
        feature_weight = 1.0;
    }

    let is_first_bounce = state.path.bounce == 0;

    let denoising_feature_throughput: Spectrum = state.path.denoising_feature_throughput.into();

    if is_first_bounce || follow_reflections {
        if film.pass_denoising_depth != PASS_UNUSED {
            let denoising_depth =
                denoising_depth_compute(kg, state, sd, denoising_feature_throughput, follow_reflections);
            film_write_pass_float(&mut buffer[film.pass_denoising_depth as usize..], denoising_depth);
        }

        if film.pass_denoising_normal != PASS_UNUSED && feature_weight > 0.0 {
            /* Transform normal into camera space. */
            let worldtocamera = &kg.data.cam.worldtocamera;
            let mut denoising_normal = transform_direction(worldtocamera, normal);
            let opaque_fraction = if total_weight > 0.0 { sum_weight / total_weight } else { 1.0 };

            denoising_normal = ensure_finite(
                denoising_normal * opaque_fraction * feature_weight * average(denoising_feature_throughput),
            );
            film_write_pass_float3(&mut buffer[film.pass_denoising_normal as usize..], denoising_normal);
        }

        if film.pass_denoising_albedo != PASS_UNUSED && feature_weight > 0.0 {
            let denoising_albedo = ensure_finite(diffuse_albedo * feature_weight * denoising_feature_throughput);
            film_write_pass_spectrum(&mut buffer[film.pass_denoising_albedo as usize..], denoising_albedo);
        }
    }

    if is_first_bounce {
        if film.pass_denoising_roughness != PASS_UNUSED {
            let denoising_roughness = ensure_finite(specular_roughness * average(denoising_feature_throughput));
            film_write_pass_float(&mut buffer[film.pass_denoising_roughness as usize..], denoising_roughness);
        }

        if film.pass_denoising_specular_albedo != PASS_UNUSED {
            let denoising_specular_albedo = ensure_finite(specular_albedo * denoising_feature_throughput);
            film_write_pass_spectrum(
                &mut buffer[film.pass_denoising_specular_albedo as usize..],
                denoising_specular_albedo,
            );
        }
        if film.pass_denoising_backward_motion != PASS_UNUSED
            /* Only write motion for a single hit, using the same logic as film_write_data_passes
             * (which also sets PATH_RAY_SINGLE_PASS_DONE afterwards). */
            && (path_flag & PATH_RAY_SINGLE_PASS_DONE) == 0
            && ((sd.runtime_flag & (SR_TRANSPARENT | SR_RAY_PORTAL)) == 0
                || film.pass_alpha_threshold == 0.0
                || average(surface_shader_alpha(sd)) >= film.pass_alpha_threshold)
        {
            let backward_motion = primitive_motion_vector_backward_depth_delta(kg, sd);
            film_write_pass_float3(&mut buffer[film.pass_denoising_backward_motion as usize..], backward_motion);
        }
    } else if state.path.bounce == 1
        && (path_flag & PATH_RAY_REFLECT) != 0
        && film.pass_denoising_specular_motion != PASS_UNUSED
    {
        let reflector_P: Float3 = state.ray.P.into();
        let reflector_N: Float3 = state.path.mis_origin_n.into();

        let denoising_specular_motion = primitive_motion_vector_reflection(kg, reflector_P, reflector_N, sd);
        let pass = film.pass_denoising_specular_motion as usize;
        film_write_pass_float(&mut buffer[pass..], denoising_specular_motion.x);
        film_write_pass_float(&mut buffer[pass + 1..], denoising_specular_motion.y);
    }

    /* Portion deferred to the next bounce. Specularity uses the feature weight, transparent
     * always passes through. */
    let mut deferred_albedo = specular_albedo * deferred_feature_weight + transparent_albedo;

    /* When not following reflections, but the specular motion pass is enabled, still need to
     * continue to the first bounce, but with no weight for the albedo pass. */
    if !follow_reflections && film.pass_denoising_specular_motion == PASS_UNUSED {
        deferred_albedo = transparent_albedo;
    }
    if reduce_max(fabs(deferred_albedo)) > 1e-4 {
        if !follow_reflections {
            deferred_albedo = transparent_albedo;
        }
        state.path.denoising_feature_throughput = (denoising_feature_throughput * deferred_albedo).into();
    } else {
        state.path.flag &= !PATH_RAY_DENOISING_FEATURES;
    }
}

pub fn film_write_denoising_features_surface_volume(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    path_flag: u32,
    sd: &ShaderData,
    render_buffer: &mut [f32],
) {
    /* Don't write denoising passes for paths that were split off for shadow catchers
     * to avoid double-counting. */
    if (path_flag & PATH_RAY_DENOISING_FEATURES) == 0 || (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0 {
        return;
    }

    let film = &kg.data.film;
    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);

    let follow_reflections = (film.denoising_pass_options_flag & DENOISING_PASS_FOLLOW_REFLECTIONS) != 0;
    let is_first_bounce = state.path.bounce == 0;

    if (is_first_bounce || follow_reflections) && film.pass_denoising_depth != PASS_UNUSED {
        let denoising_feature_throughput = state.path.denoising_feature_throughput.into();

        let denoising_depth = denoising_depth_compute(kg, state, sd, denoising_feature_throughput, follow_reflections);
        film_write_pass_float(&mut buffer[film.pass_denoising_depth as usize..], denoising_depth);
    }
}

pub fn film_write_denoising_features_volume(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    albedo: Spectrum,
    scatter: bool,
    render_buffer: &mut [f32],
) {
    let film = &kg.data.film;
    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);

    let denoising_feature_throughput: Spectrum = state.path.denoising_feature_throughput.into();

    if scatter && film.pass_denoising_normal != PASS_UNUSED {
        /* Assume scatter is sufficiently diffuse to stop writing denoising features. */
        state.path.flag &= !PATH_RAY_DENOISING_FEATURES;

        /* Write view direction as normal. */
        let denoising_normal = make_float3(0.0, 0.0, -1.0);
        film_write_pass_float3(&mut buffer[film.pass_denoising_normal as usize..], denoising_normal);
    }

    if film.pass_denoising_albedo != PASS_UNUSED {
        /* Write albedo. */
        let denoising_albedo = ensure_finite(denoising_feature_throughput * albedo);
        film_write_pass_spectrum(&mut buffer[film.pass_denoising_albedo as usize..], denoising_albedo);
    }
}

pub fn film_write_denoising_features_background(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    path_flag: u32,
    render_buffer: &mut [f32],
) {
    /* Don't write denoising passes for paths that were split off for shadow catchers
     * to avoid double-counting. */
    if (path_flag & PATH_RAY_DENOISING_FEATURES) == 0 || (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0 {
        return;
    }

    /* Do not write default background denoising data for secondary paths. */
    if state.path.bounce != 0 {
        return;
    }

    let film = &kg.data.film;
    let cam = &kg.data.cam;
    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);

    if film.pass_denoising_depth != PASS_UNUSED {
        let denoising_feature_throughput: Spectrum = state.path.denoising_feature_throughput.into();

        /* Transparent surfaces and volumes keep `bounce == 0` and the first of them already wrote the
         * near clip distance as part of their depth segment. */
        let wrote_first_segment = state.path.transparent_bounce != 0 || state.path.volume_bounds_bounce != 0;

        /* Add nearclip only when the depth is measured from the camera and nothing was written yet.
         * Skip it for orthographic cameras (nearclip < 0.0f), when cliplength is FLT_MAX (to avoid
         * numerical issues), or once the first segment already covered the near clip distance. */
        let mut farclip_depth = if cam.nearclip < 0.0 || cam.cliplength == FLT_MAX || wrote_first_segment {
            cam.cliplength
        } else {
            cam.nearclip + cam.cliplength
        };

        if cam.cliplength == FLT_MAX {
            film_overwrite_pass_float(&mut buffer[film.pass_denoising_depth as usize..], farclip_depth);
        } else {
            /* No shading point at the background, so use the ray directly. Transparent surfaces and
             * volume boundaries keep `bounce == 0` and only advance `tmin`, leaving the ray origin and
             * direction unchanged, so `ray_P` is still the camera near clip point. */
            let ray_P: Float3 = state.ray.P.into();
            let ray_D: Float3 = state.ray.D.into();

            /* Only cover the distance not already written for this path, so the accumulated value stays
             * within [near, far]. A ray reaching the background directly has not written any depth. */
            if wrote_first_segment {
                let prev_P = ray_P + ray_D * state.ray.tmin;
                farclip_depth -= camera_z_depth(kg, prev_P) - camera_z_depth(kg, ray_P);
            }

            /* Convert the camera z distance to a ray length if necessary. */
            let follow_reflections = (film.denoising_pass_options_flag & DENOISING_PASS_FOLLOW_REFLECTIONS) != 0;
            if follow_reflections && cam.type_ == CAMERA_PERSPECTIVE {
                let camD = camera_direction(kg);
                farclip_depth = farclip_depth / dot(ray_D, camD);
            }

            farclip_depth = ensure_finite(farclip_depth * average(denoising_feature_throughput));
            film_write_pass_float(&mut buffer[film.pass_denoising_depth as usize..], farclip_depth);
        }
    }

    if film.pass_denoising_backward_motion != PASS_UNUSED && (path_flag & PATH_RAY_SINGLE_PASS_DONE) == 0 {
        let speed = camera_motion_vector_direction(kg, state.ray.P.into(), state.ray.D.into());
        let backward_motion = make_float3(speed.x, speed.y, 0.0);
        film_write_pass_float3(&mut buffer[film.pass_denoising_backward_motion as usize..], backward_motion);
    }

    /* 'pass_denoising_albedo' is written by 'film_write_emission_or_background_pass' */
}
