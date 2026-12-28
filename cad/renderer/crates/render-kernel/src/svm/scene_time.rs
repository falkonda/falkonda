/* SPDX-FileCopyrightText: 2026 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/scene_time.h`.

use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::util::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_scene_time(kg: &KernelGlobals, stack: &mut SVMStack, node: &SVMNodeSceneTime) {
    if stack_valid(node.seconds_out) {
        stack_store_float(stack, node.seconds_out, kg.data.scene_time.time);
    }

    if stack_valid(node.frame_out) {
        stack_store_float(stack, node.frame_out, kg.data.scene_time.frame);
    }
}
