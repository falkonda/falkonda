/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/aov.h`.

use render_math::*;

use crate::features::*;
use crate::film::aov_passes::*;
use crate::globals::KernelGlobals;
use crate::integrator::state_util::IntegratorGenericState;
use crate::svm::node_types::*;
use crate::svm::util::*;
use crate::types::*;

/// A `render_buffer` that is a null pointer in the original is an empty slice.
#[inline(always)]
pub fn svm_node_aov_check(path_flag: u32, render_buffer: &[f32]) -> bool {
    let is_primary = (path_flag & PATH_RAY_TRANSPARENT_BACKGROUND) != 0 && (path_flag & PATH_RAY_SINGLE_PASS_DONE) == 0;

    !render_buffer.is_empty() && is_primary
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_aov_color<const NODE_FEATURE_MASK: u64, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    state: &State,
    stack: &SVMStack,
    node: &SVMNodeAOVColor,
    render_buffer: &mut [f32],
) {
    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_AOV) {
        /* Don't write AOV on texture cache miss, we'll try again when the texture exists. */
        if (sd.runtime_flag & SR_CACHE_MISS) != 0 {
            return;
        }

        let val: Float3 = stack_load(stack, node.color);
        film_write_aov_pass_color(kg, state, render_buffer, node.aov_offset, val);
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_aov_value<const NODE_FEATURE_MASK: u64, State: IntegratorGenericState>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    state: &State,
    stack: &SVMStack,
    node: &SVMNodeAOVValue,
    render_buffer: &mut [f32],
) {
    if node_feature(NODE_FEATURE_MASK, KERNEL_FEATURE_NODE_AOV) {
        /* Don't write AOV on texture cache miss, we'll try again when the texture exists. */
        if (sd.runtime_flag & SR_CACHE_MISS) != 0 {
            return;
        }

        let val: f32 = stack_load(stack, node.value);
        film_write_aov_pass_value(kg, state, render_buffer, node.aov_offset, val);
    }
}
