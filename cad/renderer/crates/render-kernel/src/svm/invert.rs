/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/invert.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::util::*;

#[inline(always)]
pub fn invert(color: f32, factor: f32) -> f32 {
    factor * (1.0 - color) + (1.0 - factor) * color
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_invert(stack: &mut SVMStack, node: &SVMNodeInvert) {
    let factor: f32 = stack_load(stack, node.fac);
    let mut color: Float3 = stack_load(stack, node.color);

    color.x = invert(color.x, factor);
    color.y = invert(color.y, factor);
    color.z = invert(color.z, factor);

    if stack_valid(node.out_offset) {
        stack_store_float3(stack, node.out_offset, color);
    }
}
