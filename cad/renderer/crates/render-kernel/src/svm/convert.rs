/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/convert.h`.

use render_math::*;

use crate::generic::{Float3Type, ScalarType};
use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::util::colorspace::*;

/* Conversion Nodes */

/// `svm_node_convert<FloatType, Float3Type>`: `T` is `Float3` or `Dual3`.
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_convert<T>(kg: &KernelGlobals, stack: &mut SVMStack, node: &SVMNodeConvert)
where
    T: Float3Type + StackLoad<u32> + StackStore + Dot<Float3, Output = T::Scalar> + Average<Output = T::Scalar>,
    T::Scalar: StackLoad<u32> + StackStore,
{
    match node.convert_type {
        NODE_CONVERT_FI => {
            /* TODO(weizhen): should actually store 0 for int, but none of the nodes that we compute
             * derivatives for has int inputs, so seems fine. */
            let f = stack_load_float(stack, node.from_offset);
            stack_store_int(stack, node.to_offset, float_to_int(f));
        }
        NODE_CONVERT_FV => {
            let f: T::Scalar = stack_load(stack, node.from_offset);
            stack_store(stack, node.to_offset, T::from_scalar(f));
        }
        NODE_CONVERT_CF => {
            let f: T = stack_load(stack, node.from_offset);
            stack_store(stack, node.to_offset, linear_rgb_to_gray(kg, f));
        }
        NODE_CONVERT_CI => {
            let f = stack_load_float3(stack, node.from_offset);
            let i = float_to_int(linear_rgb_to_gray(kg, f));
            stack_store_int(stack, node.to_offset, i);
        }
        NODE_CONVERT_VF => {
            let f: T = stack_load(stack, node.from_offset);
            stack_store(stack, node.to_offset, average(f));
        }
        NODE_CONVERT_VI => {
            let f = stack_load_float3(stack, node.from_offset);
            let i = float_to_int(average(f));
            stack_store_int(stack, node.to_offset, i);
        }
        NODE_CONVERT_IF => {
            let f = stack_load_int(stack, node.from_offset) as f32;
            stack_store(stack, node.to_offset, T::Scalar::from_val(f));
        }
        NODE_CONVERT_IV => {
            let f = stack_load_int(stack, node.from_offset) as f32;
            stack_store(stack, node.to_offset, T::from_val(make_float3(f, f, f)));
        }
        _ => {
            debug_assert!(false);
        }
    }
}
