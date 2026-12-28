/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/checker.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::util::*;

/* Checker */

pub fn svm_checker(mut p: Float3) -> f32 {
    /* avoid precision issues on unit coordinates */
    p.x = (p.x + 0.000001) * 0.999999;
    p.y = (p.y + 0.000001) * 0.999999;
    p.z = (p.z + 0.000001) * 0.999999;

    let xi = abs(float_to_int(floorf(p.x)));
    let yi = abs(float_to_int(floorf(p.y)));
    let zi = abs(float_to_int(floorf(p.z)));

    if (xi % 2 == yi % 2) as i32 == zi % 2 { 1.0 } else { 0.0 }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_checker(stack: &mut SVMStack, node: &SVMNodeTexChecker) {
    let co = stack_load_float3(stack, node.co);
    let color1: Float3 = stack_load(stack, node.color1);
    let color2: Float3 = stack_load(stack, node.color2);
    let scale: f32 = stack_load(stack, node.scale);

    let f = svm_checker(co * scale);

    if stack_valid(node.color_offset) {
        stack_store_float3(stack, node.color_offset, if f == 1.0 { color1 } else { color2 });
    }
    if stack_valid(node.fac_offset) {
        stack_store_float(stack, node.fac_offset, f);
    }
}
