/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/state_flow.h`.
//!
//! What the processor does: the next kernel is noted in the state, `integrator_megakernel` runs it. The functions for
//! missing image tiles do not exist, because the processor never misses one.

use render_math::*;

use crate::film::write::*;
use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::types::*;

/* Control Flow */

#[inline(always)]
pub fn integrator_path_is_terminated(state: &IntegratorState) -> bool {
    state.path.queued_kernel == 0
}

#[inline(always)]
pub fn integrator_shadow_path_is_terminated(state: &IntegratorShadowState) -> bool {
    state.shadow_path.queued_kernel == 0
}

/// Write the majorant optical depth of the primary ray, for guiding the sampling of volumes.
pub fn write_optical_depth(kg: &KernelGlobals, state: &IntegratorState, render_buffer: &mut [f32]) {
    if render_buffer.is_empty() {
        return;
    }

    if (state.path.flag & PATH_RAY_VOLUME_PRIMARY_TRANSMIT) != 0 {
        /* Write optical depth. */
        debug_assert!(kg.data.film.pass_volume_majorant != PASS_UNUSED);
        let optical_depth = state.path.optical_depth;
        let buffer = film_pass_pixel_render_buffer(kg, state, render_buffer);
        film_write_pass_float(&mut buffer[kg.data.film.pass_volume_majorant as usize..], optical_depth);
        film_write_pass_float(&mut buffer[kg.data.film.pass_volume_majorant_sample_count as usize..], 1.0);
    }
}

#[inline(always)]
pub fn integrator_path_init(state: &mut IntegratorState, next_kernel: DeviceKernel) {
    state.path.queued_kernel = next_kernel as u16;
}

#[inline(always)]
pub fn integrator_path_init_sorted(
    _kg: &KernelGlobals,
    state: &mut IntegratorState,
    next_kernel: DeviceKernel,
    _key: u32,
) {
    state.path.queued_kernel = next_kernel as u16;
}

#[inline(always)]
pub fn integrator_path_next(state: &mut IntegratorState, _current_kernel: DeviceKernel, next_kernel: DeviceKernel) {
    state.path.queued_kernel = next_kernel as u16;
}

#[inline(always)]
pub fn integrator_path_terminate(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    render_buffer: &mut [f32],
    _current_kernel: DeviceKernel,
) {
    write_optical_depth(kg, state, render_buffer);
    state.path.queued_kernel = 0;
}

#[inline(always)]
pub fn integrator_path_next_sorted(
    _kg: &KernelGlobals,
    state: &mut IntegratorState,
    _current_kernel: DeviceKernel,
    next_kernel: DeviceKernel,
    _key: u32,
) {
    state.path.queued_kernel = next_kernel as u16;
}

/// Starts the shadow (or ambient occlusion) path of `state` and returns it. While the caller holds it, `state` is
/// borrowed: write what depends on `state` through copies made before, or use `state.shadow` and `state.ao` directly.
#[inline(always)]
pub fn integrator_shadow_path_init<'s>(
    _kg: &KernelGlobals,
    state: &'s mut IntegratorState,
    next_kernel: DeviceKernel,
    is_ao: bool,
) -> &'s mut IntegratorShadowState {
    let shadow_state = if is_ao { &mut state.ao } else { &mut state.shadow };
    shadow_state.shadow_path.queued_kernel = next_kernel as u16;
    shadow_state
}

#[inline(always)]
pub fn integrator_shadow_path_next(
    state: &mut IntegratorShadowState,
    _current_kernel: DeviceKernel,
    next_kernel: DeviceKernel,
) {
    state.shadow_path.queued_kernel = next_kernel as u16;
}

#[inline(always)]
pub fn integrator_shadow_path_terminate(state: &mut IntegratorShadowState, _current_kernel: DeviceKernel) {
    state.shadow_path.queued_kernel = 0;
}
