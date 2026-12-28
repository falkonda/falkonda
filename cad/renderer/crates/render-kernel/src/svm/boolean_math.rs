/* SPDX-FileCopyrightText: 2026 Blender Authors
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/boolean_math.h`.

use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

pub fn svm_boolean_math(type_: NodeBooleanMathType, a_int: i32, b_int: i32) -> i32 {
    let a = a_int > 0;
    let b = b_int > 0;
    let result = match type_ {
        NODE_BOOLEAN_MATH_AND => a && b,
        NODE_BOOLEAN_MATH_OR => a || b,
        NODE_BOOLEAN_MATH_NOT => !a,
        NODE_BOOLEAN_MATH_NAND => !(a && b),
        NODE_BOOLEAN_MATH_NOR => !(a || b),
        NODE_BOOLEAN_MATH_XNOR => a == b,
        NODE_BOOLEAN_MATH_XOR => a != b,
        NODE_BOOLEAN_MATH_IMPLY => !a || b,
        NODE_BOOLEAN_MATH_NIMPLY => a && !b,
        _ => false,
    };

    if result { 1 } else { 0 }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_boolean_math(stack: &mut SVMStack, node: &SVMNodeBooleanMath) {
    let a: i32 = stack_load(stack, node.value1);
    let b: i32 = stack_load(stack, node.value2);
    let result = svm_boolean_math(node.math_type, a, b);

    if stack_valid(node.result_offset) {
        stack_store_int(stack, node.result_offset, result);
    }
}
