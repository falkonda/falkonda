/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/film/write.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::integrator::state_util::IntegratorGenericState;
use crate::util::colorspace::spectrum_to_rgb;

/// Get pointer to pixel in render buffer: the part of the buffer that begins at the pixel of the path.
/// `film_pass_pixel_render_buffer_shadow` is the same with an `IntegratorShadowState`.
#[inline(always)]
pub fn film_pass_pixel_render_buffer<'b, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    render_buffer: &'b mut [f32],
) -> &'b mut [f32] {
    let render_pixel_index = state.render_pixel_index();
    let render_buffer_offset = render_pixel_index as usize * kg.data.film.pass_stride as usize;
    &mut render_buffer[render_buffer_offset..]
}

/// The same for pixel (x, y).
#[inline(always)]
pub fn film_pass_pixel_render_buffer_xy<'b>(
    kg: &KernelGlobals,
    x: i32,
    y: i32,
    offset: i32,
    stride: i32,
    render_buffer: &'b mut [f32],
) -> &'b mut [f32] {
    let render_pixel_index = offset + x + y * stride;
    &mut render_buffer[render_pixel_index as usize * kg.data.film.pass_stride as usize..]
}

/* Accumulate in passes. `buffer` begins at the pass. */

#[inline(always)]
pub fn film_write_pass_float(buffer: &mut [f32], value: f32) {
    buffer[0] += value;
}

#[inline(always)]
pub fn film_write_pass_float3(buffer: &mut [f32], value: Float3) {
    let buffer = &mut buffer[..3];
    buffer[0] += value.x;
    buffer[1] += value.y;
    buffer[2] += value.z;
}

#[inline(always)]
pub fn film_write_pass_spectrum(buffer: &mut [f32], value: Spectrum) {
    film_write_pass_float3(buffer, spectrum_to_rgb(value));
}

#[inline(always)]
pub fn film_write_pass_float4(buffer: &mut [f32], value: Float4) {
    let buffer = &mut buffer[..4];
    buffer[0] += value.x;
    buffer[1] += value.y;
    buffer[2] += value.z;
    buffer[3] += value.w;
}

#[inline(always)]
pub fn film_overwrite_pass_rgbe(buffer: &mut [f32], value: Float3) {
    buffer[0] = rgb_to_rgbe(value).f();
}

/* Overwrite for passes that only write on sample 0. This assumes only a single thread will write
 * to this pixel and no atomics are needed. */

#[inline(always)]
pub fn film_overwrite_pass_float(buffer: &mut [f32], value: f32) {
    buffer[0] = value;
}

#[inline(always)]
pub fn film_overwrite_pass_float3(buffer: &mut [f32], value: Float3) {
    let buffer = &mut buffer[..3];
    buffer[0] = value.x;
    buffer[1] = value.y;
    buffer[2] = value.z;
}

/* Read back from passes. */

#[inline(always)]
pub fn kernel_read_pass_float(buffer: &[f32]) -> f32 {
    buffer[0]
}

#[inline(always)]
pub fn kernel_read_pass_float3(buffer: &[f32]) -> Float3 {
    make_float3(buffer[0], buffer[1], buffer[2])
}

#[inline(always)]
pub fn kernel_read_pass_float4(buffer: &[f32]) -> Float4 {
    make_float4(buffer[0], buffer[1], buffer[2], buffer[3])
}

#[inline(always)]
pub fn kernel_read_pass_rgbe(buffer: &[f32]) -> Float3 {
    rgbe_to_rgb(Rgbe::from_f(buffer[0]))
}
