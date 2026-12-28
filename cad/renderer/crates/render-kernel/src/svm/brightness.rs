/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/brightness.h`.

use render_math::*;

use crate::svm::color_util::*;
use crate::svm::node_types::*;
use crate::svm::util::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_brightness(stack: &mut SVMStack, node: &SVMNodeBrightContrast) {
    let mut color: Float3 = stack_load(stack, node.color);
    let brightness: f32 = stack_load(stack, node.bright);
    let contrast: f32 = stack_load(stack, node.contrast);

    color = svm_brightness_contrast(color, brightness, contrast);

    if stack_valid(node.out_offset) {
        stack_store_float3(stack, node.out_offset, color);
    }
}
