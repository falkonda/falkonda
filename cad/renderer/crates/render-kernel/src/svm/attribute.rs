/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/attribute.h`.

use render_math::*;

use crate::generic::{Float3Type, ScalarType};
use crate::geom::attribute::*;
use crate::geom::object::*;
use crate::geom::primitive::*;
use crate::geom::volume::*;
use crate::globals::KernelGlobals;
use crate::svm::geometry::bump_offset_apply;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;

/* Attribute Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_attr_init(kg: &KernelGlobals, sd: &ShaderData, node: &SVMNodeAttr) -> AttributeDescriptor {
    let mut desc;
    if sd.object != OBJECT_NONE {
        desc = find_attribute(kg, sd, node.attr as u64);
        if !is_attribute_found(&desc) {
            desc = attribute_not_found();
            desc.type_ = node.output_type as NodeAttributeType;
        }
    } else {
        /* background */
        desc = attribute_not_found();
        desc.type_ = node.output_type as NodeAttributeType;
    }

    desc
}

/// The value types an attribute of a surface goes through: `Float3` and `Dual3`.
pub trait AttrFloat3:
    Float3Type<Scalar: SurfaceAttributeType + StackStore>
    + SurfaceAttributeType
    + StackStore
    + Average<Output = Self::Scalar>
{
    /// `make_float3(f2)`, and the first component.
    fn float2_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> (Self, Self::Scalar);
    /// `make_float3(f4)`, and the fourth component.
    fn float4_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> (Self, Self::Scalar);
    /// Conversion from quaternion to RGB is not well defined.
    /// Follow the same logic as what it was when quaternions were stored as float4.
    fn quaternion_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> (Self, Self::Scalar);
}

impl AttrFloat3 for Float3 {
    fn float2_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> (Float3, f32) {
        let f: Float2 = primitive_surface_attribute(kg, sd, desc);
        (f.into(), f.x)
    }
    fn float4_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> (Float3, f32) {
        let f: Float4 = primitive_surface_attribute(kg, sd, desc);
        (f.into(), f.w)
    }
    fn quaternion_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> (Float3, f32) {
        let q: Quaternion = primitive_surface_attribute(kg, sd, desc);
        let f = Float4::from(q);
        (f.into(), f.w)
    }
}

impl AttrFloat3 for Dual3 {
    fn float2_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> (Dual3, Dual1) {
        let f: Dual2 = primitive_surface_attribute(kg, sd, desc);
        (f.into(), f.x())
    }
    fn float4_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> (Dual3, Dual1) {
        let f: Dual4 = primitive_surface_attribute(kg, sd, desc);
        (f.into(), f.w())
    }
    fn quaternion_attribute(kg: &KernelGlobals, sd: &ShaderData, desc: AttributeDescriptor) -> (Dual3, Dual1) {
        let q: Dual<Quaternion> = primitive_surface_attribute(kg, sd, desc);
        /* Use make_float4, which is used for the non-dual case and swizzles components. */
        let w = Dual1::new(Float4::from(q.val).w, Float4::from(q.dx).w, Float4::from(q.dy).w);
        (Dual3::new(q.val.into(), q.dx.into(), q.dy.into()), w)
    }
}

/* Store attribute to the stack. Float3Type is float3 or dual3. */
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_attr_store<T: AttrFloat3>(type_: NodeAttributeOutputType, stack: &mut SVMStack, out_offset: u32, f: T) {
    if type_ == NODE_ATTR_OUTPUT_FLOAT3 {
        stack_store(stack, out_offset, f);
    } else {
        stack_store(stack, out_offset, average(f));
    }
}

/* Core surface attribute evaluation, returning Float3Type = float3 or dual3.
 * Fetches the attribute, applies output type conversion (float3 or scalar-as-float3),
 * and computes derivatives when Float3Type is a dual type. */
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_attr_surface_eval<T: AttrFloat3>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    stack: &SVMStack,
    node: &SVMNodeAttr,
    type_: NodeAttributeOutputType,
    desc: AttributeDescriptor,
) -> T {
    /* Gaussian splats are not ported and refused before the render. */

    let scalar = |f: f32| T::from_scalar(<T::Scalar as ScalarType>::from_val(f));

    /* Spherical harmonics attribute can not be currently accessed.
     * It is stored as PackedSphericalHarmonics that does not have a float or float3 representation.
     */
    if desc.type_ == NODE_ATTR_SPHERICAL_HARMONICS_REST {
        let value = if type_ == NODE_ATTR_OUTPUT_FLOAT_ALPHA { 1.0 } else { 0.0 };
        return scalar(value);
    }

    if sd.type_ == PRIMITIVE_LAMP && node.attr as u64 == ATTR_STD_UV as u64 {
        return T::new(
            make_float3(1.0 - sd.u - sd.v, sd.u, 0.0),
            make_float3(-sd.du.dx - sd.dv.dx, sd.du.dx, 0.0),
            make_float3(-sd.du.dy - sd.dv.dy, sd.du.dy, 0.0),
        );
    }

    if node.attr as u64 == ATTR_STD_GENERATED as u64 && !is_attribute_found(&desc) {
        let mut f: T = shading_position(sd);
        object_inverse_position_transform_if_object(kg, sd, &mut f);
        return f;
    }

    if !is_attribute_found(&desc) {
        if type_ == NODE_ATTR_OUTPUT_FLOAT_ALPHA {
            return scalar(stack_load(stack, node.missing_alpha));
        }
        return T::from_val(stack_load(stack, node.missing));
    }

    /* Surface attribute fetch with output type conversion. */
    if desc.type_ == NODE_ATTR_FLOAT {
        let f: T::Scalar = primitive_surface_attribute(kg, sd, desc);
        if type_ == NODE_ATTR_OUTPUT_FLOAT_ALPHA {
            return scalar(1.0);
        }
        return T::from_scalar(f);
    }
    if desc.type_ == NODE_ATTR_FLOAT2 {
        let (f, x) = T::float2_attribute(kg, sd, desc);
        if type_ == NODE_ATTR_OUTPUT_FLOAT {
            return T::from_scalar(x);
        }
        if type_ == NODE_ATTR_OUTPUT_FLOAT_ALPHA {
            return scalar(1.0);
        }
        return f;
    }
    if desc.type_ == NODE_ATTR_FLOAT4 || desc.type_ == NODE_ATTR_RGBA {
        let (f, w) = T::float4_attribute(kg, sd, desc);
        if type_ == NODE_ATTR_OUTPUT_FLOAT {
            return T::from_scalar(average(f));
        }
        if type_ == NODE_ATTR_OUTPUT_FLOAT_ALPHA {
            return T::from_scalar(w);
        }
        return f;
    }
    if desc.type_ == NODE_ATTR_QUATERNION {
        let (f, w) = T::quaternion_attribute(kg, sd, desc);
        if type_ == NODE_ATTR_OUTPUT_FLOAT {
            return T::from_scalar(average(f));
        }
        if type_ == NODE_ATTR_OUTPUT_FLOAT_ALPHA {
            return T::from_scalar(w);
        }
        return f;
    }

    let f: T = primitive_surface_attribute(kg, sd, desc);
    if type_ == NODE_ATTR_OUTPUT_FLOAT {
        return T::from_scalar(average(f));
    }
    if type_ == NODE_ATTR_OUTPUT_FLOAT_ALPHA {
        return scalar(1.0);
    }
    f
}

/* Surface attribute node. */
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_attr_surface(kg: &KernelGlobals, sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeAttr) {
    let type_ = node.output_type;
    let desc = svm_node_attr_init(kg, sd, node);
    let data: Float3 = svm_node_attr_surface_eval(kg, sd, stack, node, type_, desc);
    svm_node_attr_store(type_, stack, node.out_offset as u32, data);
}

/* Evaluate surface attributes with derivatives and optional bump offset.
 * Used for derivative tracking and bump mapping. */
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_attr_derivative(kg: &KernelGlobals, sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeAttr) {
    let type_ = node.output_type;
    let desc = svm_node_attr_init(kg, sd, node);
    let mut data: Dual3 = svm_node_attr_surface_eval(kg, sd, stack, node, type_, desc);

    data = bump_offset_apply(data, node.bump_offset, node.bump_filter_width);

    if node.store_derivatives != 0 {
        svm_node_attr_store(type_, stack, node.out_offset as u32, data);
    } else {
        svm_node_attr_store(type_, stack, node.out_offset as u32, data.val);
    }
}

/* Volume attribute node. Volumes have no derivatives or bump. */
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_attr_volume(kg: &KernelGlobals, sd: &mut ShaderData, stack: &mut SVMStack, node: &SVMNodeAttr) {
    debug_assert!(primitive_is_volume_attribute(sd));

    let type_ = node.output_type;
    let desc = svm_node_attr_init(kg, sd, node);

    if !is_attribute_found(&desc) {
        if type_ == NODE_ATTR_OUTPUT_FLOAT {
            let missing: Float3 = stack_load(stack, node.missing);
            stack_store_float(stack, node.out_offset, average(missing));
        } else if type_ == NODE_ATTR_OUTPUT_FLOAT3 {
            let missing: Float3 = stack_load(stack, node.missing);
            stack_store_float3(stack, node.out_offset, missing);
        } else {
            let f: f32 = stack_load(stack, node.missing_alpha);
            stack_store_float(stack, node.out_offset, f);
        }
        return;
    }

    let stochastic_sample = __float_as_uint(node.bump_filter_width) != 0;
    let value = volume_attribute_float4(kg, sd, desc, stochastic_sample);

    if type_ == NODE_ATTR_OUTPUT_FLOAT {
        stack_store_float(stack, node.out_offset, volume_attribute_value::<f32>(value));
    } else if type_ == NODE_ATTR_OUTPUT_FLOAT3 {
        stack_store_float3(stack, node.out_offset, volume_attribute_value::<Float3>(value));
    } else {
        stack_store_float(stack, node.out_offset, volume_attribute_alpha(value));
    }
}
