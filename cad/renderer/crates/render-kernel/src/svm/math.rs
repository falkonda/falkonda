/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/math.h`.

use render_math::*;

use crate::svm::math_util::*;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_math(stack: &mut SVMStack, node: &SVMNodeMath) {
    let a: f32 = stack_load(stack, node.value1);
    let b: f32 = stack_load(stack, node.value2);
    let c: f32 = stack_load(stack, node.value3);
    let result = svm_math(node.math_type, a, b, c);

    stack_store_float(stack, node.result_offset, result);
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_vector_math<T>(stack: &mut SVMStack, node: &SVMNodeVectorMath)
where
    T: VectorMath + StackLoad<SVMInputFloat3> + StackStore,
    T::Scalar: StackLoad<SVMInputFloat> + StackStore,
{
    let a: T = stack_load(stack, node.a);
    let b: T = stack_load(stack, node.b);
    let c: T = stack_load(stack, node.c);
    let param1: T::Scalar = stack_load(stack, node.param1);

    let mut value: T::Scalar = make_zero();
    let mut vector: T = make_zero();
    svm_vector_math(&mut value, &mut vector, node.math_type, a, b, c, param1);

    if stack_valid(node.value_offset) {
        stack_store(stack, node.value_offset, value);
    }
    if stack_valid(node.vector_offset) {
        stack_store(stack, node.vector_offset, vector);
    }
}
