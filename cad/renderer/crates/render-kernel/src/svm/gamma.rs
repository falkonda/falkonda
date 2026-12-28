/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/gamma.h`.

use render_math::*;

use crate::svm::math_util::*;
use crate::svm::node_types::*;
use crate::svm::util::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_gamma(stack: &mut SVMStack, node: &SVMNodeGamma) {
    let mut color: Float3 = stack_load(stack, node.color);
    let gamma: f32 = stack_load(stack, node.gamma);

    color = svm_math_gamma_color(color, gamma);

    if stack_valid(node.out_offset) {
        stack_store_float3(stack, node.out_offset, color);
    }
}
