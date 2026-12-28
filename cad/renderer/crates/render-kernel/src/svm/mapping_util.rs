/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/mapping_util.h`.

use render_math::*;

use crate::generic::Float3Type;
use crate::svm::types::*;

pub fn svm_mapping<T>(type_: NodeMappingType, vector: T, location: Float3, rotation: Float3, scale: Float3) -> T
where
    T: Float3Type
        + core::ops::Mul<Float3, Output = T>
        + core::ops::Sub<Float3, Output = T>
        + SafeDivide<Float3, Output = T>
        + SafeNormalize<Output = T>,
{
    let rotationTransform = euler_to_transform(rotation);
    match type_ {
        NODE_MAPPING_TYPE_POINT => transform_direction(&rotationTransform, vector * scale) + location,
        NODE_MAPPING_TYPE_TEXTURE => {
            safe_divide(transform_direction_transposed(&rotationTransform, vector - location), scale)
        }
        NODE_MAPPING_TYPE_VECTOR => transform_direction(&rotationTransform, vector * scale),
        NODE_MAPPING_TYPE_NORMAL => safe_normalize(transform_direction(&rotationTransform, safe_divide(vector, scale))),
        _ => T::from_val(zero_float3()),
    }
}
