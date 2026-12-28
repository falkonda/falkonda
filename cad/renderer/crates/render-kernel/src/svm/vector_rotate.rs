/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/vector_rotate.h`.

use render_math::*;

use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;

/* Vector Rotate */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_vector_rotate(stack: &mut SVMStack, node: &SVMNodeVectorRotate) {
    if stack_valid(node.result_offset) {
        let vector: Float3 = stack_load(stack, node.vector);
        let center: Float3 = stack_load(stack, node.center);
        let result;

        if node.rotate_type == NODE_VECTOR_ROTATE_TYPE_EULER_XYZ {
            let rotation: Float3 = stack_load(stack, node.rotation); // Default XYZ.
            let rotationTransform = euler_to_transform(rotation);
            if node.invert != 0 {
                result = transform_direction_transposed(&rotationTransform, vector - center) + center;
            } else {
                result = transform_direction(&rotationTransform, vector - center) + center;
            }
        } else {
            let axis: Float3;
            let axis_length;
            match node.rotate_type {
                NODE_VECTOR_ROTATE_TYPE_AXIS_X => {
                    axis = make_float3(1.0, 0.0, 0.0);
                    axis_length = 1.0;
                }
                NODE_VECTOR_ROTATE_TYPE_AXIS_Y => {
                    axis = make_float3(0.0, 1.0, 0.0);
                    axis_length = 1.0;
                }
                NODE_VECTOR_ROTATE_TYPE_AXIS_Z => {
                    axis = make_float3(0.0, 0.0, 1.0);
                    axis_length = 1.0;
                }
                _ => {
                    axis = stack_load(stack, node.axis);
                    axis_length = len(axis);
                }
            }
            let mut angle: f32 = stack_load(stack, node.angle);
            angle = if node.invert != 0 { -angle } else { angle };
            result = if axis_length != 0.0 {
                rotate_around_axis(vector - center, axis / axis_length, angle) + center
            } else {
                vector
            };
        }

        stack_store_float3(stack, node.result_offset, result);
    }
}
