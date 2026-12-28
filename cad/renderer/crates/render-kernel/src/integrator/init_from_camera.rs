/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/init_from_camera.h`.
//!
//! The original can start a camera ray again after an image tile was missing (`tile == nullptr`, `r_cache_miss`). That
//! does not happen here: only cameras written in OSL read images, and all images are in memory.

use render_math::*;

use crate::camera::camera::camera_sample;
use crate::features::*;
use crate::film::adaptive_sampling::film_need_sample_pixel;
use crate::film::light_passes::film_write_sample;
use crate::globals::KernelGlobals;
use crate::integrator::path_state::*;
use crate::integrator::state::*;
use crate::integrator::state_flow::*;
use crate::integrator::state_util::*;
use crate::sample::pattern::*;
use crate::types::*;

#[inline]
pub fn integrate_camera_sample(
    kg: &KernelGlobals,
    sample: i32,
    x: i32,
    y: i32,
    rng_pixel: u32,
    ray: &mut Ray,
    r_cache_miss: &mut i32,
) -> Spectrum {
    /* Filter sampling. */
    let rand_filter =
        if sample == 0 { make_float2(0.5, 0.5) } else { path_rng_2D(kg, rng_pixel, sample, PRNG_FILTER as i32) };

    /* Motion blur (time) and depth of field (lens) sampling. (time, lens_x, lens_y) */
    let use_motionblur = kg.data.cam.shuttertime != -1.0;
    let use_dof = kg.data.cam.aperturesize > 0.0;
    let use_custom_cam = kg.data.cam.type_ == CAMERA_CUSTOM;
    let rand_time_lens = if use_motionblur || use_dof || use_custom_cam {
        path_rng_3D(kg, rng_pixel, sample, PRNG_LENS_TIME as i32)
    } else {
        zero_float3()
    };

    /* We use x for time and y,z for lens because in practice with Sobol
     * sampling this seems to give better convergence when an object is
     * both motion blurred and out of focus, without significantly harming
     * convergence for focal blur alone.  This is a little surprising,
     * because one would expect using x,y for lens (the 2d part) would be
     * best, since x,y are the best stratified.  Since it's not entirely
     * clear why this is, this is probably worth revisiting at some point
     * to investigate further. */
    let rand_time = rand_time_lens.x;
    let rand_lens = make_float2(rand_time_lens.y, rand_time_lens.z);

    /* Generate camera ray. */
    camera_sample(kg, x, y, rand_filter, rand_time, rand_lens, ray, r_cache_miss)
}

/// Return false to indicate that this pixel is finished.
/// Used by CPU implementation to not attempt to sample pixel for multiple samples once its known
/// that the pixel did converge.
pub fn integrator_init_from_camera(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    tile: &KernelWorkTile,
    render_buffer: &mut [f32],
    x: i32,
    y: i32,
    scheduled_sample: i32,
) -> bool {
    /* Initialize path state to give basic buffer access and allow early outputs. */
    path_state_init(state, tile, x, y);

    /* Check whether the pixel has converged and should not be sampled anymore. */
    if !film_need_sample_pixel(kg, state, render_buffer) {
        return false;
    }

    /* Count the sample and get an effective sample for this pixel. */
    let sample = film_write_sample(kg, state, render_buffer, scheduled_sample, tile.sample_offset as i32);

    /* Initialize random number seed for path. */
    let rng_pixel = path_rng_pixel_init(kg, sample, x, y);

    /* Generate camera ray. */
    let mut ray = Ray::default();
    let mut cache_miss = 0;
    let T = integrate_camera_sample(kg, sample, x, y, rng_pixel, &mut ray, &mut cache_miss);
    debug_assert!(cache_miss == 0);

    if is_zero(T) {
        return true;
    }

    /* Write camera ray to state. */
    integrator_state_write_ray(state, &ray);

    /* (Re-)initialize path state for path integration. */
    path_state_init_integrator(kg, state, sample, rng_pixel, T);

    /* Check for the volume feature should not strictly be needed, but is safer in case
     * there is a bug updating cam.is_inside_volume when a volume is removed. */
    let is_inside_volume =
        kg.data.cam.is_inside_volume != 0 && (kg.data.kernel_features & KERNEL_FEATURE_VOLUME) != 0;

    /* Continue with intersect_closest kernel, optionally initializing volume
     * stack before that if the camera may be inside a volume. */
    if is_inside_volume {
        integrator_path_init(state, DEVICE_KERNEL_INTEGRATOR_INTERSECT_VOLUME_STACK);
    } else {
        integrator_path_init(state, DEVICE_KERNEL_INTEGRATOR_INTERSECT_CLOSEST);
    }

    true
}
