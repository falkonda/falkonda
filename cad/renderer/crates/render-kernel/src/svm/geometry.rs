/* SPDX-FileCopyrightText: 2011-2022 Blender Foundation
 *
 * SPDX-License-Identifier: Apache-2.0
 *
 * Changed: ported to Rust. */

//! Port of `kernel/svm/geometry.h`.

use render_math::*;

use crate::generic::Float3Type;
use crate::geom::object::*;
use crate::geom::primitive::*;
use crate::globals::KernelGlobals;
use crate::svm::node_types::*;
use crate::svm::types::*;
use crate::svm::util::*;
use crate::types::*;

/* Geometry Node */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_geometry_eval<T: PrimitiveTangent>(kg: &KernelGlobals, sd: &ShaderData, type_: NodeGeometry) -> T {
    match type_ {
        NODE_GEOM_P => shading_position(sd),
        NODE_GEOM_N => T::from_val(sd.N),
        NODE_GEOM_T => primitive_tangent(kg, sd),
        NODE_GEOM_I => shading_incoming(sd),
        NODE_GEOM_Ng => T::from_val(sd.Ng),
        NODE_GEOM_uv => T::new(
            make_float3(1.0 - sd.u - sd.v, sd.u, 0.0),
            make_float3(-sd.du.dx - sd.dv.dx, sd.du.dx, 0.0),
            make_float3(-sd.du.dy - sd.dv.dy, sd.du.dy, 0.0),
        ),
        _ => T::from_val(make_float3(0.0, 0.0, 0.0)),
    }
}

/// First-order bump offset of `data`: what the nodes with derivatives do before they store their result.
#[inline(always)]
pub fn bump_offset_apply<T: Float3Type>(data: T, bump_offset: NodeBumpOffset, bump_filter_width: f32) -> T {
    if bump_offset == NODE_BUMP_OFFSET_DX {
        T::new(data.val() + data.dx() * bump_filter_width, data.dx(), data.dy())
    } else if bump_offset == NODE_BUMP_OFFSET_DY {
        T::new(data.val() + data.dy() * bump_filter_width, data.dx(), data.dy())
    } else {
        data
    }
}

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_geometry<T: PrimitiveTangent + StackStore>(
    kg: &KernelGlobals,
    sd: &ShaderData,
    stack: &mut SVMStack,
    node: &SVMNodeGeometry,
) {
    let mut data: T = svm_node_geometry_eval(kg, sd, node.geom_type);
    if T::IS_DUAL {
        /* Apply first-order bump offset. */
        data = bump_offset_apply(data, node.bump_offset, node.bump_filter_width);

        if node.store_derivatives != 0 {
            stack_store(stack, node.out_offset, data);
        } else {
            stack_store(stack, node.out_offset, data.val());
        }
    } else {
        stack_store(stack, node.out_offset, data);
    }
}

/* Object Info */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_object_info(kg: &KernelGlobals, sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeObjectInfo) {
    let data = match node.info_type {
        NODE_INFO_OB_LOCATION => {
            stack_store_float3(stack, node.out_offset, object_location(kg, sd));
            return;
        }
        NODE_INFO_OB_COLOR => {
            stack_store_float3(stack, node.out_offset, object_color(kg, sd.object));
            return;
        }
        NODE_INFO_OB_ALPHA => object_alpha(kg, sd.object),
        NODE_INFO_OB_INDEX => object_pass_id(kg, sd.object),
        NODE_INFO_MAT_INDEX => shader_pass_id(kg, sd) as f32,
        NODE_INFO_OB_RANDOM => object_random_number(kg, sd.object),
        _ => 0.0,
    };

    stack_store_float(stack, node.out_offset, data);
}

/* Particle Info */

#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_particle_info(kg: &KernelGlobals, sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeParticleInfo) {
    match node.info_type {
        NODE_INFO_PAR_INDEX => {
            let particle_id = object_particle_id(kg, sd.object);
            stack_store_float(stack, node.out_offset, particle_index(kg, particle_id) as f32);
        }
        NODE_INFO_PAR_RANDOM => {
            let particle_id = object_particle_id(kg, sd.object);
            let random = hash_uint2_to_float(particle_index(kg, particle_id), 0);
            stack_store_float(stack, node.out_offset, random);
        }
        NODE_INFO_PAR_AGE => {
            let particle_id = object_particle_id(kg, sd.object);
            stack_store_float(stack, node.out_offset, particle_age(kg, particle_id));
        }
        NODE_INFO_PAR_LIFETIME => {
            let particle_id = object_particle_id(kg, sd.object);
            stack_store_float(stack, node.out_offset, particle_lifetime(kg, particle_id));
        }
        NODE_INFO_PAR_LOCATION => {
            let particle_id = object_particle_id(kg, sd.object);
            stack_store_float3(stack, node.out_offset, particle_location(kg, particle_id));
        }
        NODE_INFO_PAR_SIZE => {
            let particle_id = object_particle_id(kg, sd.object);
            stack_store_float(stack, node.out_offset, particle_size(kg, particle_id));
        }
        NODE_INFO_PAR_VELOCITY => {
            let particle_id = object_particle_id(kg, sd.object);
            stack_store_float3(stack, node.out_offset, particle_velocity(kg, particle_id));
        }
        NODE_INFO_PAR_ANGULAR_VELOCITY => {
            let particle_id = object_particle_id(kg, sd.object);
            stack_store_float3(stack, node.out_offset, particle_angular_velocity(kg, particle_id));
        }
        _ => {}
    }
}

/* Hair Info */

/// Hair curves are not ported and refused before the render (`support.rs`). On every other surface the node gives what
/// it gives here: no strand, thickness 0, no tangent.
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_hair_info(sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodeHairInfo) {
    assert!(sd.type_ & PRIMITIVE_CURVE == 0, "hair curves are not ported");
    match node.info_type {
        NODE_INFO_CURVE_IS_STRAND => stack_store_float(stack, node.out_offset, 0.0),
        NODE_INFO_CURVE_INTERCEPT => {} /* handled as attribute */
        NODE_INFO_CURVE_LENGTH => {}    /* handled as attribute */
        NODE_INFO_CURVE_RANDOM => {}    /* handled as attribute */
        NODE_INFO_CURVE_THICKNESS => stack_store_float(stack, node.out_offset, 0.0),
        NODE_INFO_CURVE_TANGENT_NORMAL => stack_store_float3(stack, node.out_offset, zero_float3()),
        _ => {}
    }
}

/* Point Info */

/// Point clouds are not ported and refused before the render, as hair curves are.
#[cfg_attr(target_arch = "nvptx64", inline(never))]
pub fn svm_node_point_info(sd: &ShaderData, stack: &mut SVMStack, node: &SVMNodePointInfo) {
    assert!(sd.type_ & PRIMITIVE_ANY_POINT == 0, "point clouds are not ported");
    match node.info_type {
        NODE_INFO_POINT_POSITION => stack_store_float3(stack, node.out_offset, zero_float3()),
        NODE_INFO_POINT_RADIUS => stack_store_float(stack, node.out_offset, 0.0),
        NODE_INFO_POINT_RANDOM => {} /* handled as attribute */
        _ => {}
    }
}
