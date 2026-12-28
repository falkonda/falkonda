/* SPDX-FileCopyrightText: 2025 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/film/volume_guiding_denoise.h`: denoise volume scattering probability guiding buffers.

use render_math::*;

use crate::film::write::*;
use crate::globals::KernelGlobals;
use crate::types::*;

const RADIUS: i32 = 5;
const FILTER_WIDTH: usize = (RADIUS * 2 + 1) as usize;

/// sigma = 1.5 with integral according to
/// https://lisyarus.github.io/blog/posts/blur-coefficients-generator.html
/// https://bartwronski.com/2021/10/31/practical-gaussian-filter-binomial-filter-and-small-sigma-gaussians/
#[allow(clippy::excessive_precision)]
const GAUSSIAN_PARAMS: [f32; FILTER_WIDTH] = [
    0.0012273699895602,
    0.0084674212370284,
    0.0379843612914121,
    0.1108921888487800,
    0.2108379677336155,
    0.2611813817992076,
    0.2108379677336155,
    0.1108921888487800,
    0.0379843612914121,
    0.0084674212370284,
    0.0012273699895602,
];

/* Two-pass Gaussian filter. */

pub fn volume_guiding_filter_x(
    kg: &KernelGlobals,
    render_buffer: &mut [f32],
    y: i32,
    center_x: i32,
    min_x: i32,
    max_x: i32,
    offset: i32,
    stride: i32,
) {
    let film = &kg.data.film;
    debug_assert!(film.pass_volume_scatter != PASS_UNUSED);
    debug_assert!(film.pass_sample_count != PASS_UNUSED);

    /* Apply Gaussian filter in x direction. */
    let mut scatter = zero_float3();
    let mut transmit = zero_float3();
    for dx in 0..FILTER_WIDTH as i32 {
        let x = center_x + dx - RADIUS;
        if x < min_x || x >= max_x {
            /* Ignore boundary pixels. */
            continue;
        }

        let buffer = film_pass_pixel_render_buffer_xy(kg, x, y, offset, stride, render_buffer);

        let weight = GAUSSIAN_PARAMS[dx as usize] / buffer[film.pass_sample_count as usize].to_bits() as f32;

        scatter += kernel_read_pass_float3(&buffer[film.pass_volume_scatter as usize..]) * weight;
        transmit += kernel_read_pass_float3(&buffer[film.pass_volume_transmit as usize..]) * weight;
    }

    /* Write to the buffer. */
    let buffer = film_pass_pixel_render_buffer_xy(kg, center_x, y, offset, stride, render_buffer);
    film_overwrite_pass_rgbe(&mut buffer[film.pass_volume_scatter_denoised as usize..], scatter);
    film_overwrite_pass_rgbe(&mut buffer[film.pass_volume_transmit_denoised as usize..], transmit);
}

pub fn volume_guiding_filter_y(
    kg: &KernelGlobals,
    render_buffer: &mut [f32],
    x: i32,
    min_y: i32,
    max_y: i32,
    offset: i32,
    stride: i32,
) {
    let film = &kg.data.film;
    debug_assert!(film.pass_volume_scatter != PASS_UNUSED);

    /* Store neighboring values to avoid overwriting. */
    let mut scatter_neighbors = [zero_float3(); FILTER_WIDTH];
    let mut transmit_neighbors = [zero_float3(); FILTER_WIDTH];

    /* Initialize neighbors. */
    for i in 0..FILTER_WIDTH as i32 {
        let y = min_y + i;
        /* Out-of-boundary neighbors are initialized with zero. */
        if !(i >= RADIUS || y < min_y || y >= max_y) {
            let buffer = film_pass_pixel_render_buffer_xy(kg, x, y, offset, stride, render_buffer);
            scatter_neighbors[i as usize] =
                kernel_read_pass_rgbe(&buffer[film.pass_volume_scatter_denoised as usize..]);
            transmit_neighbors[i as usize] =
                kernel_read_pass_rgbe(&buffer[film.pass_volume_transmit_denoised as usize..]);
        }
    }

    /* Apply Gaussian filter in y direction. */
    let mut index = RADIUS as usize;
    for y in min_y..max_y {
        /* Fetch the furthest neighbor to the right. */
        let next_y = y + RADIUS;
        if next_y < min_y || next_y >= max_y {
            scatter_neighbors[index] = zero_float3();
            transmit_neighbors[index] = zero_float3();
        } else {
            let buffer = film_pass_pixel_render_buffer_xy(kg, x, next_y, offset, stride, render_buffer);
            scatter_neighbors[index] = kernel_read_pass_rgbe(&buffer[film.pass_volume_scatter_denoised as usize..]);
            transmit_neighbors[index] = kernel_read_pass_rgbe(&buffer[film.pass_volume_transmit_denoised as usize..]);
        }

        /* Slide the kernel to the right. */
        index = (index + 1) % FILTER_WIDTH;

        /* Apply convolution. */
        let mut scatter = zero_float3();
        let mut transmit = zero_float3();
        for i in 0..FILTER_WIDTH {
            scatter += GAUSSIAN_PARAMS[i] * scatter_neighbors[(index + i) % FILTER_WIDTH];
            transmit += GAUSSIAN_PARAMS[i] * transmit_neighbors[(index + i) % FILTER_WIDTH];
        }

        /* Write to the buffers. */
        let buffer = film_pass_pixel_render_buffer_xy(kg, x, y, offset, stride, render_buffer);
        film_overwrite_pass_rgbe(&mut buffer[film.pass_volume_scatter_denoised as usize..], fabs(scatter));
        film_overwrite_pass_rgbe(&mut buffer[film.pass_volume_transmit_denoised as usize..], fabs(transmit));
    }
}
