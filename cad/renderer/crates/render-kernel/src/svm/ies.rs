/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/ies.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::util::*;
use crate::util::ies::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_ies(kg: &KernelGlobals, stack: &mut SVMStack, node: &SVMNodeIES) {
    let mut vector = stack_load_float3(stack, node.vector_offset);
    let strength: f32 = stack_load(stack, node.strength);

    vector = normalize(vector);
    let v_angle = safe_acosf(-vector.z);
    let h_angle = atan2f(vector.x, vector.y) + M_PI_F;

    let fac = strength * kernel_ies_interp(kg, node.slot as i32, h_angle, v_angle);

    if stack_valid(node.fac_offset) {
        stack_store_float(stack, node.fac_offset, fac);
    }
}
