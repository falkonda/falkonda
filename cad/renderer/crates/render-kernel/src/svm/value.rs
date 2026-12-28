/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/value.h`.

use crate::generic::{Float3Type, ScalarType};
use crate::svm::node_types::*;
use crate::svm::util::*;

/* Value Nodes */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_value_f<T: ScalarType + StackStore>(stack: &mut SVMStack, node: &SVMNodeValueF) {
    /* Derivative of a constant is zero. */
    stack_store(stack, node.out_offset, T::from_val(node.value));
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_value_v<T: Float3Type + StackStore>(stack: &mut SVMStack, node: &SVMNodeValueV) {
    /* Derivative of a constant is zero. */
    stack_store(stack, node.out_offset, T::from_val(node.value.into()));
}
