/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/geom/attribute.h`.
//!
//! We support an arbitrary number of attributes on various mesh elements. On vertices, triangles, meshes and volume
//! grids. Most of the code for attribute reading is in the primitive files.

use render_math::*;

use crate::globals::KernelGlobals;
use crate::kernel_data_fetch;
use crate::svm::types::NodeAttributeType;
use crate::types::*;
use crate::util::colorspace::rec709_to_rgb;

#[inline(always)]
pub fn is_attribute_found(desc: &AttributeDescriptor) -> bool {
    desc.offset != ATTR_STD_NOT_FOUND
}

#[inline(always)]
pub fn attribute_not_found() -> AttributeDescriptor {
    AttributeDescriptor { element: ATTR_ELEMENT_NONE, type_: 0, _pad: [0; 3], offset: ATTR_STD_NOT_FOUND }
}

/* Find attribute based on ID */

#[inline(always)]
pub fn object_attribute_map_offset(kg: &KernelGlobals, object: i32) -> u32 {
    kernel_data_fetch!(kg, objects, object).attribute_map_offset
}

#[inline]
pub fn find_attr_offset(attributes_map: &[AttributeMap], attr_offset: &mut u32, id: u64) -> bool {
    /* For SVM, find attribute by unique id. */
    let mut attr_map = &attributes_map[*attr_offset as usize];

    while attr_map.id != id {
        if attr_map.id == ATTR_STD_NONE as u64 {
            if attr_map.element == 0 {
                return false;
            }
            /* Chain jump to a different part of the table. */
            *attr_offset = attr_map.offset as u32;
        } else {
            *attr_offset += ATTR_PRIM_TYPES as u32;
        }
        attr_map = &attributes_map[*attr_offset as usize];
    }

    true
}

/// `find_attribute(attributes_map, attr_offset, prim, id)`
#[inline]
pub fn find_attribute_in(
    attributes_map: &[AttributeMap],
    mut attr_offset: u32,
    prim: i32,
    id: u64,
) -> AttributeDescriptor {
    if !find_attr_offset(attributes_map, &mut attr_offset, id) {
        return attribute_not_found();
    }

    let attr_map = &attributes_map[attr_offset as usize];

    let element = attr_map.element as AttributeElement;

    if prim == PRIM_NONE && (element & (ATTR_ELEMENT_MESH | ATTR_ELEMENT_VOXEL | ATTR_ELEMENT_OBJECT)) == 0 {
        return attribute_not_found();
    }

    /* return result */
    AttributeDescriptor {
        element,
        type_: attr_map.type_ as NodeAttributeType,
        _pad: [0; 3],
        offset: if element == ATTR_ELEMENT_NONE { ATTR_STD_NOT_FOUND } else { attr_map.offset },
    }
}

/// `find_attribute(kg, object, prim, id)`
#[inline]
pub fn find_attribute_object(kg: &KernelGlobals, object: i32, prim: i32, id: u64) -> AttributeDescriptor {
    if object == OBJECT_NONE {
        return attribute_not_found();
    }

    find_attribute_in(kg.attributes_map, object_attribute_map_offset(kg, object), prim, id)
}

/// `find_attribute(kg, sd, id)`
#[inline]
pub fn find_attribute(kg: &KernelGlobals, sd: &ShaderData, id: u64) -> AttributeDescriptor {
    find_attribute_object(kg, sd.object, sd.prim, id)
}

/// `attribute_data_fetch<T>`: the types an attribute can have.
pub trait AttributeType: Copy {
    fn attribute_data_fetch(kg: &KernelGlobals, element: AttributeElement, offset: i32) -> Self;

    /// `attribute_data_fetch_3<T>`: the values at three corners.
    #[inline(always)]
    fn attribute_data_fetch_3(
        kg: &KernelGlobals,
        element: AttributeElement,
        offset: i32,
        i0: i32,
        i1: i32,
        i2: i32,
    ) -> [Self; 3] {
        [
            Self::attribute_data_fetch(kg, element, offset + i0),
            Self::attribute_data_fetch(kg, element, offset + i1),
            Self::attribute_data_fetch(kg, element, offset + i2),
        ]
    }
}

/// Templated functions to read from the attribute data
#[inline(always)]
pub fn attribute_data_fetch<T: AttributeType>(kg: &KernelGlobals, element: AttributeElement, offset: i32) -> T {
    T::attribute_data_fetch(kg, element, offset)
}

#[inline(always)]
pub fn attribute_data_fetch_3<T: AttributeType>(
    kg: &KernelGlobals,
    element: AttributeElement,
    offset: i32,
    i0: i32,
    i1: i32,
    i2: i32,
) -> [T; 3] {
    T::attribute_data_fetch_3(kg, element, offset, i0, i1, i2)
}

impl AttributeType for f32 {
    #[inline(always)]
    fn attribute_data_fetch(kg: &KernelGlobals, _element: AttributeElement, offset: i32) -> Self {
        kernel_data_fetch!(kg, attributes_float, offset)
    }
}

impl AttributeType for Float2 {
    #[inline(always)]
    fn attribute_data_fetch(kg: &KernelGlobals, _element: AttributeElement, offset: i32) -> Self {
        kernel_data_fetch!(kg, attributes_float2, offset)
    }
}

impl AttributeType for Float3 {
    #[inline(always)]
    fn attribute_data_fetch(kg: &KernelGlobals, element: AttributeElement, offset: i32) -> Self {
        if (element & ATTR_ELEMENT_IS_NORMAL) != 0 {
            let normal = kernel_data_fetch!(kg, attributes_normal, offset);
            return normal.decode();
        }
        kernel_data_fetch!(kg, attributes_float3, offset).into()
    }

    /// Normals are decoded together, which rounds differently from decoding one.
    #[inline(always)]
    fn attribute_data_fetch_3(
        kg: &KernelGlobals,
        element: AttributeElement,
        offset: i32,
        i0: i32,
        i1: i32,
        i2: i32,
    ) -> [Self; 3] {
        if (element & ATTR_ELEMENT_IS_NORMAL) != 0 {
            let mut f = [zero_float3(); 3];
            attribute_data_fetch_normals(kg, offset, i0, i1, i2, &mut f);
            f
        } else {
            [
                kernel_data_fetch!(kg, attributes_float3, offset + i0).into(),
                kernel_data_fetch!(kg, attributes_float3, offset + i1).into(),
                kernel_data_fetch!(kg, attributes_float3, offset + i2).into(),
            ]
        }
    }
}

impl AttributeType for Float4 {
    #[inline(always)]
    fn attribute_data_fetch(kg: &KernelGlobals, element: AttributeElement, offset: i32) -> Self {
        if (element & ATTR_ELEMENT_IS_BYTE) != 0 {
            let rec709 =
                color_srgb_to_linear_v4(color_uchar4_to_float4(kernel_data_fetch!(kg, attributes_uchar4, offset)));
            return make_float4_3(rec709_to_rgb(kg, rec709.into()), rec709.w);
        }
        kernel_data_fetch!(kg, attributes_float4, offset)
    }
}

impl AttributeType for Transform {
    #[inline(always)]
    fn attribute_data_fetch(kg: &KernelGlobals, _element: AttributeElement, offset: i32) -> Self {
        Transform {
            x: kernel_data_fetch!(kg, attributes_float4, offset),
            y: kernel_data_fetch!(kg, attributes_float4, offset + 1),
            z: kernel_data_fetch!(kg, attributes_float4, offset + 2),
        }
    }
}

impl AttributeType for Quaternion {
    #[inline(always)]
    fn attribute_data_fetch(kg: &KernelGlobals, _element: AttributeElement, offset: i32) -> Self {
        kernel_data_fetch!(kg, attributes_quaternion, offset)
    }
}

/// The three packed normals as `packed_normal_decode_simd` wants them.
#[inline(always)]
fn packed_normals(kg: &KernelGlobals, offset: i32, i0: i32, i1: i32, i2: i32) -> Int4 {
    make_int4(
        kernel_data_fetch!(kg, attributes_normal, offset + i0).value as i32,
        kernel_data_fetch!(kg, attributes_normal, offset + i1).value as i32,
        kernel_data_fetch!(kg, attributes_normal, offset + i2).value as i32,
        0,
    )
}

#[inline(always)]
pub fn attribute_data_fetch_normals(kg: &KernelGlobals, offset: i32, i0: i32, i1: i32, i2: i32, N: &mut [Float3; 3]) {
    let (mut nx, mut ny, mut nz) = (zero_float4(), zero_float4(), zero_float4());
    packed_normal_decode_simd(packed_normals(kg, offset, i0, i1, i2), &mut nx, &mut ny, &mut nz);
    N[0] = make_float3(nx.x, ny.x, nz.x);
    N[1] = make_float3(nx.y, ny.y, nz.y);
    N[2] = make_float3(nx.z, ny.z, nz.z);
}

#[inline(always)]
pub fn attribute_data_interpolate_normals(
    kg: &KernelGlobals,
    offset: i32,
    i0: i32,
    i1: i32,
    i2: i32,
    u: f32,
    v: f32,
) -> Float3 {
    let (mut nx, mut ny, mut nz) = (zero_float4(), zero_float4(), zero_float4());
    packed_normal_decode_simd(packed_normals(kg, offset, i0, i1, i2), &mut nx, &mut ny, &mut nz);

    let weights = make_float4(1.0 - u - v, u, v, 0.0);
    make_float3(dot(nx, weights), dot(ny, weights), dot(nz, weights))
}

/// Transform matrix attribute on meshes
#[inline]
pub fn primitive_attribute_matrix(kg: &KernelGlobals, desc: AttributeDescriptor) -> Transform {
    attribute_data_fetch::<Transform>(kg, desc.element, desc.offset)
}
