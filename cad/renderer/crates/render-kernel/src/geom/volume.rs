/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/volume.h`.
//!
//! Volumes are just regions inside meshes with the mesh surface as boundaries. There isn't as much data to access as for
//! surfaces, there is only a position to do lookups in 3D voxel or procedural textures.
//!
//! 3D voxel textures can be assigned as attributes per mesh, which means the same shader can be used for volume objects
//! with different densities, etc.

use render_math::*;

use crate::geom::attribute::*;
use crate::geom::object::*;
use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::svm::types::*;
use crate::types::*;
use crate::types_image::*;
use crate::util::image_3d::kernel_image_interp_3d;

/// Return position normalized to 0..1 in mesh bounds. `T` is `Float3` or `Dual3`.
#[inline]
pub fn volume_normalized_position<T: Transformable>(kg: &KernelGlobals, sd: &ShaderData, mut P: T) -> T {
    let desc = find_attribute(kg, sd, ATTR_STD_GENERATED_TRANSFORM as u64);

    object_inverse_position_transform_if_object(kg, sd, &mut P);

    if is_attribute_found(&desc) {
        let tfm = primitive_attribute_matrix(kg, desc);
        P = transform_point(&tfm, P);
    }

    P
}

/// `volume_attribute_value<T>`
pub trait VolumeAttributeType: Copy {
    fn volume_attribute_value(value: Float4) -> Self;
}

#[inline(always)]
pub fn volume_attribute_value<T: VolumeAttributeType>(value: Float4) -> T {
    T::volume_attribute_value(value)
}

impl VolumeAttributeType for f32 {
    #[inline(always)]
    fn volume_attribute_value(value: Float4) -> Self {
        average(Float3::from(value))
    }
}

impl VolumeAttributeType for Float2 {
    #[inline(always)]
    fn volume_attribute_value(value: Float4) -> Self {
        make_float2(value.x, value.y)
    }
}

impl VolumeAttributeType for Float3 {
    #[inline(always)]
    fn volume_attribute_value(value: Float4) -> Self {
        value.into()
    }
}

impl VolumeAttributeType for Float4 {
    #[inline(always)]
    fn volume_attribute_value(value: Float4) -> Self {
        value
    }
}

impl VolumeAttributeType for Quaternion {
    #[inline(always)]
    fn volume_attribute_value(value: Float4) -> Self {
        /* Attribute sampling code uses float4 as an intermediate format, and quaternion in stored as
         * make_float4(q.w, q.x, q.y, q.z). */
        make_quaternion(value.x, value.y, value.z, value.w)
    }
}

#[inline(always)]
pub fn volume_attribute_alpha(value: Float4) -> f32 {
    value.w
}

#[inline]
pub fn volume_attribute_float4(
    kg: &KernelGlobals,
    sd: &mut ShaderData,
    desc: AttributeDescriptor,
    stochastic: bool,
) -> Float4 {
    if (desc.element & (ATTR_ELEMENT_OBJECT | ATTR_ELEMENT_MESH)) != 0 {
        match desc.type_ {
            NODE_ATTR_FLOAT => {
                let f = kernel_data_fetch!(kg, attributes_float, desc.offset);
                return make_float4(f, f, f, 1.0);
            }
            NODE_ATTR_FLOAT2 => {
                let f = kernel_data_fetch!(kg, attributes_float2, desc.offset);
                return make_float4(f.x, f.y, 0.0, 1.0);
            }
            NODE_ATTR_FLOAT3 => {
                let f = kernel_data_fetch!(kg, attributes_float3, desc.offset);
                return make_float4(f.x, f.y, f.z, 1.0);
            }
            NODE_ATTR_FLOAT4 | NODE_ATTR_RGBA => return kernel_data_fetch!(kg, attributes_float4, desc.offset),
            NODE_ATTR_QUATERNION => return kernel_data_fetch!(kg, attributes_quaternion, desc.offset).into(),
            NODE_ATTR_SPHERICAL_HARMONICS_REST => return make_float4(0.0, 0.0, 0.0, 1.0),
            NODE_ATTR_MATRIX => return zero_float4(),
            _ => {}
        }
    }
    if (desc.element & ATTR_ELEMENT_VOXEL) != 0 {
        /* todo: optimize this so we don't have to transform both here and in
         * kernel_image_interp_3d when possible. Also could optimize for the
         * common case where transform is translation/scale only. */
        let mut P = sd.P;
        object_inverse_position_transform(kg, sd, &mut P);
        let interp =
            if (sd.shader_flag & SD_VOLUME_CUBIC) != 0 { INTERPOLATION_CUBIC } else { INTERPOLATION_NONE };
        let value = kernel_image_interp_3d(kg, sd, desc.offset, P, interp, stochastic);
        if value.w > 1e-6 && value.w != 1.0 {
            /* For RGBA colors, un-premultiply after interpolation. */
            return make_float4_3(Float3::from(value) / value.w, value.w);
        }
        return value;
    }
    zero_float4()
}
