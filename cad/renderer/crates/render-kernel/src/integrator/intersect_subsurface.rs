/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/intersect_subsurface.h`.

use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::state_flow::integrator_path_terminate;
use crate::integrator::subsurface::subsurface_scatter;
use crate::types::*;

pub fn integrator_intersect_subsurface(kg: &KernelGlobals, state: &mut IntegratorState) {
    if subsurface_scatter(kg, state) {
        return;
    }

    integrator_path_terminate(kg, state, &mut [], DEVICE_KERNEL_INTEGRATOR_INTERSECT_SUBSURFACE);
}
