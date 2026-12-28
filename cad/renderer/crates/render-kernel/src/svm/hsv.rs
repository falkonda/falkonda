/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/hsv.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::util::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_hsv(stack: &mut SVMStack, node: &SVMNodeHSV) {
    let fac: f32 = stack_load(stack, node.fac);
    let in_color: Float3 = stack_load(stack, node.color);
    let mut color = in_color;

    let hue: f32 = stack_load(stack, node.hue);
    let sat: f32 = stack_load(stack, node.sat);
    let val: f32 = stack_load(stack, node.val);

    color = rgb_to_hsv(color);

    color.x = fractf(color.x + hue + 0.5);
    color.y = saturatef(color.y * sat);
    color.z *= val;

    color = hsv_to_rgb(color);

    color.x = fac * color.x + (1.0 - fac) * in_color.x;
    color.y = fac * color.y + (1.0 - fac) * in_color.y;
    color.z = fac * color.z + (1.0 - fac) * in_color.z;

    /* Clamp color to prevent negative values caused by over saturation. */
    color.x = max(color.x, 0.0);
    color.y = max(color.y, 0.0);
    color.z = max(color.z, 0.0);

    if stack_valid(node.out_color_offset) {
        stack_store_float3(stack, node.out_color_offset, color);
    }
}
