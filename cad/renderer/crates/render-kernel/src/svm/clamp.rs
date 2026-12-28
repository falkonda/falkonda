/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/clamp.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* Clamp Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_clamp(stack: &mut SVMStack, node: &SVMNodeClamp) {
    let value: f32 = stack_load(stack, node.value);
    let min: f32 = stack_load(stack, node.min);
    let max: f32 = stack_load(stack, node.max);

    if node.clamp_type == NODE_CLAMP_RANGE && (min > max) {
        stack_store_float(stack, node.result_offset, clamp(value, max, min));
    } else {
        stack_store_float(stack, node.result_offset, clamp(value, min, max));
    }
}
