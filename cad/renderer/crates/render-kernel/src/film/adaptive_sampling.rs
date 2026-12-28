/* SPDX-FileCopyrightText: 2019-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/film/adaptive_sampling.h`.

use render_math::*;

use crate::film::write::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::types::*;

/// Check whether the pixel has converged and should not be sampled anymore.
#[inline(always)]
pub fn film_need_sample_pixel(kg: &KernelGlobals, state: &IntegratorState, render_buffer: &[f32]) -> bool {
    if kg.data.film.pass_adaptive_aux_buffer == PASS_UNUSED {
        return true;
    }

    let render_buffer_offset = state.path.render_pixel_index as usize * kg.data.film.pass_stride as usize;

    let aux_w_offset = (kg.data.film.pass_adaptive_aux_buffer + 3) as usize;
    render_buffer[render_buffer_offset + aux_w_offset] == 0.0
}

/// Determines whether to continue sampling a given pixel or if it has sufficiently converged.
pub fn film_adaptive_sampling_convergence_check(
    kg: &KernelGlobals,
    render_buffer: &mut [f32],
    x: i32,
    y: i32,
    threshold: f32,
    reset: i32,
    offset: i32,
    stride: i32,
) -> bool {
    debug_assert!(kg.data.film.pass_adaptive_aux_buffer != PASS_UNUSED);
    debug_assert!(kg.data.film.pass_sample_count != PASS_UNUSED);

    let buffer = film_pass_pixel_render_buffer_xy(kg, x, y, offset, stride, render_buffer);

    /* TODO(Stefan): Is this better in linear, sRGB or something else? */

    let A = kernel_read_pass_float4(&buffer[kg.data.film.pass_adaptive_aux_buffer as usize..]);
    if reset == 0 && A.w != 0.0 {
        /* If the pixel was considered converged, its state will not change in this kernel. Early
         * output before doing any math.
         *
         * TODO(sergey): On a GPU it might be better to keep thread alive for better coherency? */
        return true;
    }

    let I = kernel_read_pass_float4(&buffer[kg.data.film.pass_combined as usize..]);

    let sample = buffer[kg.data.film.pass_sample_count as usize].to_bits() as f32;
    let intensity_scale = kg.data.film.exposure / sample;

    /* The per pixel error as seen in section 2.1 of
     * "A hierarchical automatic stopping condition for Monte Carlo global illumination" */
    let error_difference = (fabsf(I.x - A.x) + fabsf(I.y - A.y) + fabsf(I.z - A.z)) * intensity_scale;
    let intensity = (I.x + I.y + I.z) * intensity_scale;

    /* Anything with R+G+B > 1 is highly exposed - even in sRGB it's a range that
     * some displays aren't even able to display without significant losses in
     * detalization. Everything with R+G+B > 3 is overexposed and should receive
     * even less samples. Filmic-like curves need maximum sampling rate at
     * intensity near 0.1-0.2, so threshold of 1 for R+G+B leaves an additional
     * fstop in case it is needed for compositing.
     */
    let error_normalize = if intensity < 1.0 { sqrtf(intensity) } else { intensity };

    /* A small epsilon is added to the divisor to prevent division by zero. */
    let error = error_difference / (0.0001 + error_normalize);
    let did_converge = error < threshold;

    let aux_w_offset = (kg.data.film.pass_adaptive_aux_buffer + 3) as usize;
    buffer[aux_w_offset] = did_converge as i32 as f32;

    did_converge
}

/* This is a simple box filter in two passes.
 * When a pixel demands more adaptive samples, let its neighboring pixels draw more samples too. */

/// One line of pixels, `step` pixels apart from each other. `first` is the index of the first one.
#[inline(always)]
fn film_adaptive_sampling_filter(kg: &KernelGlobals, render_buffer: &mut [f32], first: i32, count: i32, step: i32) {
    debug_assert!(kg.data.film.pass_adaptive_aux_buffer != PASS_UNUSED);

    let aux_w_offset = (kg.data.film.pass_adaptive_aux_buffer + 3) as usize;
    let at = |index: i32| index as usize * kg.data.film.pass_stride as usize + aux_w_offset;

    let mut prev = false;
    for i in 0..count {
        let index = first + i * step;

        if render_buffer[at(index)] == 0.0 {
            if i > 0 && !prev {
                render_buffer[at(index - step)] = 0.0;
            }
            prev = true;
        } else {
            if prev {
                render_buffer[at(index)] = 0.0;
            }
            prev = false;
        }
    }
}

pub fn film_adaptive_sampling_filter_x(
    kg: &KernelGlobals,
    render_buffer: &mut [f32],
    y: i32,
    start_x: i32,
    width: i32,
    offset: i32,
    stride: i32,
) {
    film_adaptive_sampling_filter(kg, render_buffer, offset + start_x + y * stride, width, 1);
}

pub fn film_adaptive_sampling_filter_y(
    kg: &KernelGlobals,
    render_buffer: &mut [f32],
    x: i32,
    start_y: i32,
    height: i32,
    offset: i32,
    stride: i32,
) {
    film_adaptive_sampling_filter(kg, render_buffer, offset + x + start_y * stride, height, stride);
}
