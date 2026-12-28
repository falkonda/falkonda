/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/mix.h`.

use render_math::*;

use crate::svm::color_util::*;
use crate::svm::node_types::*;
use crate::svm::util::*;

/* Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_mix(stack: &mut SVMStack, node: &SVMNodeMix) {
    let fac: f32 = stack_load(stack, node.fac);
    let c1: Float3 = stack_load(stack, node.c1);
    let c2: Float3 = stack_load(stack, node.c2);
    let result = svm_mix_clamped_factor(node.mix_type, fac, c1, c2);

    stack_store_float3(stack, node.result_offset, result);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_mix_color(stack: &mut SVMStack, node: &SVMNodeMixColor) {
    let mut t: f32 = stack_load(stack, node.fac);
    if node.use_clamp > 0 {
        t = saturatef(t);
    }
    let a: Float3 = stack_load(stack, node.a);
    let b: Float3 = stack_load(stack, node.b);
    let mut result = svm_mix(node.blend_type, t, a, b);
    if node.use_clamp_result != 0 {
        result = saturate(result);
    }
    stack_store_float3(stack, node.result_offset, result);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_mix_float(stack: &mut SVMStack, node: &SVMNodeMixFloat) {
    let mut t: f32 = stack_load(stack, node.fac);
    if node.use_clamp > 0 {
        t = saturatef(t);
    }
    let a: f32 = stack_load(stack, node.a);
    let b: f32 = stack_load(stack, node.b);
    let result = endvalue_preserving_mix(a, b, t);

    stack_store_float(stack, node.result_offset, result);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_mix_vector(stack: &mut SVMStack, node: &SVMNodeMixVector) {
    let mut t: f32 = stack_load(stack, node.fac);
    if node.use_clamp > 0 {
        t = saturatef(t);
    }
    let a: Float3 = stack_load(stack, node.a);
    let b: Float3 = stack_load(stack, node.b);
    let result = endvalue_preserving_mix(a, b, t);
    stack_store_float3(stack, node.result_offset, result);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_mix_vector_non_uniform(stack: &mut SVMStack, node: &SVMNodeMixVectorNonUniform) {
    let mut t: Float3 = stack_load(stack, node.fac);
    if node.use_clamp > 0 {
        t = saturate(t);
    }
    let a: Float3 = stack_load(stack, node.a);
    let b: Float3 = stack_load(stack, node.b);
    let result = endvalue_preserving_mix(a, b, t);
    stack_store_float3(stack, node.result_offset, result);
}
