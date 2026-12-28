/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/integrator/shadow_catcher.h`.

use crate::globals::KernelGlobals;
use crate::integrator::state::*;
use crate::integrator::state_flow::integrator_path_is_terminated;
use crate::types::*;

/// Check whether current surface bounce is where path is to be split for the shadow catcher.
#[inline]
pub fn kernel_shadow_catcher_is_path_split_bounce(
    kg: &KernelGlobals,
    state: &IntegratorState,
    object_flag: u32,
) -> bool {
    if kg.data.integrator.has_shadow_catcher == 0 {
        return false;
    }

    /* Check the flag first, avoiding fetches form global memory. */
    if (object_flag & SD_OBJECT_SHADOW_CATCHER) == 0 {
        return false;
    }
    if (object_flag & SD_OBJECT_HOLDOUT_MASK) != 0 {
        return false;
    }

    let path_flag = state.path.flag;

    if (path_flag & PATH_RAY_TRANSPARENT_BACKGROUND) == 0 {
        /* Split only on primary rays, secondary bounces are to treat shadow catcher as a regular
         * object. */
        return false;
    }

    if (path_flag & PATH_RAY_SHADOW_CATCHER_HIT) != 0 {
        return false;
    }

    true
}

/// Check whether the current path can still split.
#[inline]
pub fn kernel_shadow_catcher_path_can_split(state: &IntegratorState) -> bool {
    if integrator_path_is_terminated(state) {
        return false;
    }

    let path_flag = state.path.flag;

    if (path_flag & PATH_RAY_SHADOW_CATCHER_HIT) != 0 {
        /* Shadow catcher was already hit and the state was split. No further split is allowed. */
        return false;
    }

    (path_flag & PATH_RAY_TRANSPARENT_BACKGROUND) != 0
}

#[inline(always)]
pub fn kernel_shadow_catcher_is_matte_path(path_flag: u32) -> bool {
    (path_flag & PATH_RAY_SHADOW_CATCHER_HIT) == 0
}

#[inline(always)]
pub fn kernel_shadow_catcher_is_object_pass(path_flag: u32) -> bool {
    (path_flag & PATH_RAY_SHADOW_CATCHER_PASS) != 0
}
