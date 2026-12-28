/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/sepcomb_color.h`.

use render_math::*;

use crate::svm::color_util::*;
use crate::svm::node_types::*;
use crate::svm::util::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_combine_color(stack: &mut SVMStack, node: &SVMNodeCombineColor) {
    let r: f32 = stack_load(stack, node.red);
    let g: f32 = stack_load(stack, node.green);
    let b: f32 = stack_load(stack, node.blue);

    /* Combine, and convert back to RGB */
    let color = svm_combine_color(node.color_type, make_float3(r, g, b));

    if stack_valid(node.color_offset) {
        stack_store_float3(stack, node.color_offset, color);
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_separate_color(stack: &mut SVMStack, node: &SVMNodeSeparateColor) {
    let mut color: Float3 = stack_load(stack, node.color);

    /* Convert color space */
    color = svm_separate_color(node.color_type, color);

    if stack_valid(node.red_offset) {
        stack_store_float(stack, node.red_offset, color.x);
    }
    if stack_valid(node.green_offset) {
        stack_store_float(stack, node.green_offset, color.y);
    }
    if stack_valid(node.blue_offset) {
        stack_store_float(stack, node.blue_offset, color.z);
    }
}
