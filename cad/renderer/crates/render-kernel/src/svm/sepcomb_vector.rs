/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/sepcomb_vector.h`.

use render_math::*;

use crate::generic::{Float3Type, ScalarType};
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* Vector combine / separate, used for the RGB and XYZ nodes */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_combine_vector<T: Float3Type>(stack: &mut SVMStack, node: &SVMNodeCombineVector)
where
    T::Scalar: StackLoad<SVMInputFloat>,
{
    let value: T::Scalar = stack_load(stack, node.in_);

    if stack_valid(node.out_offset) {
        let out = node.out_offset as u32 + node.vector_index as u32;
        stack_store_float(stack, out, value.val());
        if T::IS_DUAL {
            stack_store_float(stack, out + 3, value.dx());
            stack_store_float(stack, out + 6, value.dy());
        }
    }
}

/// Stores one component of a vector, with its derivatives if there are any.
#[inline(always)]
fn store_component<T: Float3Type>(stack: &mut SVMStack, out_offset: SVMStackOffset, vector: T, index: i32) {
    let component = |v: Float3| match index {
        0 => v.x,
        1 => v.y,
        _ => v.z,
    };
    if T::IS_DUAL {
        let (dx, dy) = (component(vector.dx()), component(vector.dy()));
        stack_store(stack, out_offset, Dual1::new(component(vector.val()), dx, dy));
    } else {
        stack_store(stack, out_offset, component(vector.val()));
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_separate_vector<T: Float3Type + StackLoad<SVMInputFloat3>>(
    stack: &mut SVMStack,
    node: &SVMNodeSeparateVector,
) {
    let vector: T = stack_load(stack, node.vector);

    if stack_valid(node.out_offset) {
        store_component(stack, node.out_offset, vector, node.vector_index as i32);
    }
}

pub fn svm_node_get_vector_component<T: Float3Type + StackLoad<SVMInputFloat3>>(
    stack: &mut SVMStack,
    node: &SVMNodeGetVectorComponent,
) {
    let vector: T = stack_load(stack, node.vector);
    let index: i32 = stack_load(stack, node.index);

    if stack_valid(node.out_offset) {
        if !(0..=2).contains(&index) {
            store_component(stack, node.out_offset, T::from_val(zero_float3()), 0);
        } else {
            store_component(stack, node.out_offset, vector, index);
        }
    }
}
