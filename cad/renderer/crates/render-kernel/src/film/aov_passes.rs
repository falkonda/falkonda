/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/film/aov_passes.h`.

use render_math::*;

use crate::film::write::*;
use crate::globals::KernelGlobals;
use crate::integrator::state_util::IntegratorGenericState;

/// Only a shader on a path (`state.as_path()`) writes passes.
#[inline]
pub fn film_write_aov_pass_value<State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    render_buffer: &mut [f32],
    aov_id: i32,
    value: f32,
) {
    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);
    film_write_pass_float(&mut buffer[(kg.data.film.pass_aov_value + aov_id) as usize..], value);
}

#[inline]
pub fn film_write_aov_pass_color<State: IntegratorGenericState>(
    kg: &KernelGlobals,
    state: &State,
    render_buffer: &mut [f32],
    aov_id: i32,
    color: Float3,
) {
    let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);
    film_write_pass_float4(&mut buffer[(kg.data.film.pass_aov_color + aov_id) as usize..], make_float4_3(color, 1.0));
}
