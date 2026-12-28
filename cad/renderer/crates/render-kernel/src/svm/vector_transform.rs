/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/vector_transform.h`.

use render_math::*;

use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;

/* Vector Transform */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_vector_transform(
    kg: &KernelGlobals,
    sd: &ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeVectorTransform,
) {
    let mut in_: Float3 = stack_load(stack, node.vector_in);

    let type_ = node.transform_type;
    let from = node.convert_from;
    let to = node.convert_to;

    let is_object = sd.object != OBJECT_NONE;
    let is_normal = type_ == NODE_VECTOR_TRANSFORM_TYPE_NORMAL;
    let is_direction = type_ == NODE_VECTOR_TRANSFORM_TYPE_VECTOR;

    /* From world */
    if from == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_WORLD {
        if to == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_CAMERA {
            if is_normal {
                let tfm = kg.data.cam.cameratoworld;
                in_ = normalize(transform_direction_transposed(&tfm, in_));
            } else {
                let tfm = kg.data.cam.worldtocamera;
                in_ = if is_direction { transform_direction(&tfm, in_) } else { transform_point(&tfm, in_) };
            }
        } else if to == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_OBJECT && is_object {
            if is_normal {
                object_inverse_normal_transform(kg, sd, &mut in_);
            } else if is_direction {
                object_inverse_dir_transform(kg, sd, &mut in_);
            } else {
                object_inverse_position_transform(kg, sd, &mut in_);
            }
        }
    }
    /* From camera */
    else if from == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_CAMERA {
        if to == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_WORLD || to == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_OBJECT {
            if is_normal {
                let tfm = kg.data.cam.worldtocamera;
                in_ = normalize(transform_direction_transposed(&tfm, in_));
            } else {
                let tfm = kg.data.cam.cameratoworld;
                in_ = if is_direction { transform_direction(&tfm, in_) } else { transform_point(&tfm, in_) };
            }
        }
        if to == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_OBJECT && is_object {
            if is_normal {
                object_inverse_normal_transform(kg, sd, &mut in_);
            } else if is_direction {
                object_inverse_dir_transform(kg, sd, &mut in_);
            } else {
                object_inverse_position_transform(kg, sd, &mut in_);
            }
        }
    }
    /* From object */
    else if from == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_OBJECT {
        if (to == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_WORLD || to == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_CAMERA)
            && is_object
        {
            if is_normal {
                object_normal_transform(kg, sd, &mut in_);
            } else if is_direction {
                object_dir_transform(kg, sd, &mut in_);
            } else {
                object_position_transform(kg, sd, &mut in_);
            }
        }
        if to == NODE_VECTOR_TRANSFORM_CONVERT_SPACE_CAMERA {
            if is_normal {
                let tfm = kg.data.cam.cameratoworld;
                in_ = normalize(transform_direction_transposed(&tfm, in_));
            } else {
                let tfm = kg.data.cam.worldtocamera;
                if is_direction {
                    in_ = transform_direction(&tfm, in_);
                } else {
                    in_ = transform_point(&tfm, in_);
                }
            }
        }
    }

    /* Output */
    if stack_valid(node.vector_out_offset) {
        stack_store_float3(stack, node.vector_out_offset, in_);
    }
}
