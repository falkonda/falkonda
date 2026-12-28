/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/white_noise.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::util::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_tex_white_noise(stack: &mut SVMStack, node: &SVMNodeTexWhiteNoise) {
    let vector: Float3 = stack_load(stack, node.vector);
    let w: f32 = stack_load(stack, node.w);

    if stack_valid(node.color_offset) {
        let color = match node.dimensions {
            1 => hash_float_to_float3(w),
            2 => hash_float2_to_float3(make_float2(vector.x, vector.y)),
            3 => hash_float3_to_float3(vector),
            4 => hash_float4_to_float3(make_float4_3(vector, w)),
            _ => {
                debug_assert!(false);
                make_float3(1.0, 0.0, 1.0)
            }
        };
        stack_store_float3(stack, node.color_offset, color);
    }

    if stack_valid(node.value_offset) {
        let value = match node.dimensions {
            1 => hash_float_to_float(w),
            2 => hash_float2_to_float(make_float2(vector.x, vector.y)),
            3 => hash_float3_to_float(vector),
            4 => hash_float4_to_float(make_float4_3(vector, w)),
            _ => {
                debug_assert!(false);
                0.0
            }
        };
        stack_store_float(stack, node.value_offset, value);
    }
}
