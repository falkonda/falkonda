/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/normal.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::util::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_normal(stack: &mut SVMStack, node: &SVMNodeNormal) {
    let normal: Float3 = stack_load(stack, node.in_normal);

    let mut direction = make_float3(node.direction_x, node.direction_y, node.direction_z);
    direction = normalize(direction);

    if stack_valid(node.out_normal_offset) {
        stack_store_float3(stack, node.out_normal_offset, direction);
    }

    if stack_valid(node.out_dot_offset) {
        stack_store_float(stack, node.out_dot_offset, dot(direction, normalize(normal)));
    }
}
