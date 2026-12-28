/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/shade_volume.h`.

use crate::globals::KernelGlobals;
use crate::integrator::state::*;

/// `state_split`: see `integrator_intersect_closest`.
pub fn integrator_shade_volume(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    state_split: Option<&mut IntegratorState>,
    render_buffer: &mut [f32],
) {
    unimplemented!("integrator_shade_volume")
}
pub fn integrator_shade_volume_ray_marching(
    kg: &KernelGlobals,
    state: &mut IntegratorState,
    state_split: Option<&mut IntegratorState>,
    render_buffer: &mut [f32],
) {
    unimplemented!("integrator_shade_volume_ray_marching")
}
