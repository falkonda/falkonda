/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/mapping.h`.

use render_math::*;

use crate::generic::Float3Type;
use crate::svm::mapping_util::*;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* Mapping Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_mapping<T>(stack: &mut SVMStack, node: &SVMNodeMapping)
where
    T: Float3Type
        + StackLoad<SVMInputFloat3>
        + StackStore
        + core::ops::Mul<Float3, Output = T>
        + core::ops::Sub<Float3, Output = T>
        + SafeDivide<Float3, Output = T>
        + SafeNormalize<Output = T>,
{
    let location: Float3 = stack_load(stack, node.location);
    let rotation: Float3 = stack_load(stack, node.rotation);
    let scale: Float3 = stack_load(stack, node.scale);
    let vector: T = stack_load(stack, node.vector);

    let result = svm_mapping(node.mapping_type, vector, location, rotation, scale);
    stack_store(stack, node.result_offset, result);
}

/* Texture Mapping */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_texture_mapping<T: Float3Type + StackLoad<u32> + StackStore>(
    stack: &mut SVMStack,
    node: &SVMNodeTextureMapping,
) {
    let v: T = stack_load(stack, node.vec_offset);
    let tfm: Transform = node.tfm.into();
    let r = transform_point(&tfm, v);
    stack_store(stack, node.out_offset, r);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_min_max(stack: &mut SVMStack, node: &SVMNodeMinMax) {
    let v = stack_load_float3(stack, node.vec_offset);
    let mn: Float3 = node.mn.into();
    let mx: Float3 = node.mx.into();

    let r = min(max(mn, v), mx);
    stack_store_float3(stack, node.out_offset, r);
}
