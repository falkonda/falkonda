/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/camera.h`.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::util::*;
use crate::types::*;

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_camera(kg: &KernelGlobals, sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeCamera) {
    let tfm = &kg.data.cam.worldtocamera;
    let vector = transform_point(tfm, sd.P);
    let zdepth = vector.z;
    let distance = len(vector);

    if stack_valid(node.vector_offset) {
        stack_store_float3(stack, node.vector_offset, normalize(vector));
    }

    if stack_valid(node.zdepth_offset) {
        stack_store_float(stack, node.zdepth_offset, zdepth);
    }

    if stack_valid(node.distance_offset) {
        stack_store_float(stack, node.distance_offset, distance);
    }
}
